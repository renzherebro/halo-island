//! Looks for a newer stable release on GitHub. Nothing is downloaded or installed yet.
//! Result of the last check: %APPDATA%\HaloIsland\update.txt
use semver::Version;
use serde::Deserialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
// A plain release file, not the GitHub API, which allows only 60 anonymous calls an hour
// per internet address. "latest" skips drafts and pre-releases.
const LATEST: &str = "https://github.com/renzherebro/halo-island/releases/latest/download/update.json";
const DOWNLOADS: &str = "https://github.com/renzherebro/halo-island/releases/download/";
const ASSET: &str = "halo-island.exe";
pub const PAGE: &str = "https://github.com/renzherebro/halo-island/releases/latest";

#[derive(Debug, Clone, PartialEq)]
pub struct Download {
    pub url: String,
    pub size: u64,
    /// SHA-256 as 64 lowercase hex digits, as published by GitHub.
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: Version,
    pub notes: String,
    /// None when the release has no verifiable .exe (yet): never install then.
    pub download: Option<Download>,
}

/// update.json, written by .github/workflows/build.yml.
#[derive(Deserialize)]
struct Manifest {
    tag: String,
    #[serde(default)]
    notes: String,
    sha256: String,
    size: u64,
}

/// Returns the release only when it is stable and newer than `current`.
fn newer_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let m: Manifest = serde_json::from_str(json.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("unexpected reply: {e}"))?;
    let version = Version::parse(m.tag.trim_start_matches(['v', 'V']))
        .map_err(|_| format!("tag {} is not a version", m.tag))?;
    let current = Version::parse(current).map_err(|e| e.to_string())?;
    if !version.pre.is_empty() || version.cmp_precedence(&current).is_le() {
        return Ok(None);
    }
    // The tag parsed as a version, so it cannot change the shape of the address.
    let sha256 = m.sha256.to_ascii_lowercase();
    let valid = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    let download = (valid && m.size > 0).then(|| Download {
        url: format!("{DOWNLOADS}{}/{ASSET}", m.tag),
        size: m.size,
        sha256,
    });
    Ok(Some(Release { version, notes: m.notes, download }))
}

/// Release notes as short plain-text lines: Markdown marks removed, long lines wrapped.
pub fn note_lines(notes: &str, width: usize, max: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in notes.lines() {
        let line = raw.trim().trim_start_matches('#').trim().replace("**", "").replace('`', "");
        let line = match line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            Some(item) => format!("\u{2022} {item}"),
            None => line,
        };
        let mut current = String::new();
        for word in line.split_whitespace() {
            if !current.is_empty() && current.chars().count() + 1 + word.chars().count() > width {
                out.push(std::mem::take(&mut current));
            }
            if !current.is_empty() {
                current.push(' ');
            }
            current.push_str(word);
        }
        if !current.is_empty() {
            out.push(current);
        }
    }
    if out.len() > max {
        out.truncate(max);
        if let Some(last) = out.last_mut() {
            last.push_str(" \u{2026}");
        }
    }
    out
}

// ---- network ----

fn fetch() -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Foundation::Uri;
    use windows::Storage::Streams::DataReader;
    use windows::Web::Http::HttpClient;

    let request = || -> windows::core::Result<(i32, String)> {
        let client = HttpClient::new()?;
        let headers = client.DefaultRequestHeaders()?;
        // Identify the app to GitHub.
        headers.UserAgent()?.TryParseAdd(&HSTRING::from(format!("HaloIsland/{CURRENT}")))?;
        let response = client.GetAsync(&Uri::CreateUri(&HSTRING::from(LATEST))?)?.get()?;
        let status = response.StatusCode()?.0;
        // Decoded here as UTF-8: the file is served without a charset, which garbled emoji.
        let buffer = response.Content()?.ReadAsBufferAsync()?.get()?;
        let mut bytes = vec![0; buffer.Length()? as usize];
        DataReader::FromBuffer(&buffer)?.ReadBytes(&mut bytes)?;
        Ok((status, String::from_utf8_lossy(&bytes).into_owned()))
    };
    match request() {
        Ok((200, body)) => Ok(body),
        Ok((404, _)) => Err("the latest release has no update information yet".into()),
        Ok((status, _)) => Err(format!("GitHub answered {status}")),
        Err(e) => Err(format!("could not connect: {e}")),
    }
}

fn check() -> Result<Option<Release>, String> {
    newer_release(&fetch()?, CURRENT)
}

fn record(result: &Result<Option<Release>, String>) {
    let text = match result {
        Ok(None) => format!("Installed {CURRENT}. Up to date.\n"),
        Ok(Some(r)) => {
            let file = match &r.download {
                Some(d) => format!("{} ({} bytes)\nSHA-256 {}", d.url, d.size, d.sha256),
                None => "no verifiable download listed".into(),
            };
            format!("Installed {CURRENT}. Version {} is available.\n{file}\n\n{}\n", r.version, r.notes)
        }
        Err(e) => format!("Installed {CURRENT}. Check failed: {e}\n"),
    };
    // Best effort: a failed write must never affect the app.
    if let Some(dir) = crate::settings::folder() {
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("update.txt"), text);
    }
}

/// Runs entirely on its own thread, so startup is never delayed.
/// The returned slot is filled if a newer release is found.
pub fn check_at_launch() -> Arc<Mutex<Option<Release>>> {
    let found = Arc::new(Mutex::new(None));
    let slot = found.clone();
    std::thread::spawn(move || {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        // Right after sign-in the network is often not up yet: wait, then retry once.
        std::thread::sleep(Duration::from_secs(5));
        let mut result = check();
        if result.is_err() {
            record(&result);
            std::thread::sleep(Duration::from_secs(60));
            result = check();
        }
        record(&result);
        if let (Ok(release), Ok(mut slot)) = (result, slot.lock()) {
            *slot = release;
        }
    });
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(tag: &str, sha256: &str) -> String {
        format!(r#"{{"tag":"{tag}","notes":"Notes","sha256":"{sha256}","size":10}}"#)
    }

    #[test]
    fn versions_compare_by_number() {
        let hash = "a".repeat(64);
        let found = |tag, current| newer_release(&json(tag, &hash), current).unwrap().is_some();
        assert!(found("v0.7.10", "0.7.9"));
        assert!(found("v0.8.0", "0.7.9-test"));
        assert!(!found("v0.7.0", "0.7.0"));
        assert!(!found("v0.6.9", "0.7.0"));
        assert!(!found("v0.8.0-beta.1", "0.7.0"));
        assert!(newer_release(&json("latest", &hash), "0.7.0").is_err());
    }

    #[test]
    fn notes_become_short_plain_lines() {
        assert_eq!(note_lines("## \u{1F4E5} New\n\n- **Faster** start", 40, 6), ["\u{1F4E5} New", "\u{2022} Faster start"]);
        assert_eq!(note_lines("one two three four", 9, 2), ["one two", "three \u{2026}"]);
    }

    #[test]
    fn download_needs_a_valid_hash() {
        let download = |hash: &str| newer_release(&json("v1.0.0", hash), "0.7.0").unwrap().unwrap().download;
        assert_eq!(download(&"A".repeat(64)).unwrap().url, format!("{DOWNLOADS}v1.0.0/{ASSET}"));
        assert!(download("1234").is_none());
        assert!(download("").is_none());
    }
}
