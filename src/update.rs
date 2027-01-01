//! Looks for a newer stable release on GitHub. Stage 1: check and record only;
//! nothing is downloaded or installed.
//! Result of the last check: %APPDATA%\HaloIsland\update.txt
use semver::Version;
use serde::Deserialize;
use std::time::Duration;

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const LATEST: &str = "https://api.github.com/repos/renzherebro/halo-island/releases/latest";
const DOWNLOADS: &str = "https://github.com/renzherebro/halo-island/releases/download/";
const ASSET: &str = "halo-island.exe";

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

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    assets: Vec<ApiAsset>,
}

#[derive(Deserialize)]
struct ApiAsset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// Returns the release only when it is stable and newer than `current`.
fn newer_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let api: ApiRelease = serde_json::from_str(json).map_err(|e| format!("unexpected reply: {e}"))?;
    let tag = api.tag_name.trim().trim_start_matches(['v', 'V']);
    let version = Version::parse(tag).map_err(|_| format!("tag {} is not a version", api.tag_name))?;
    let current = Version::parse(current).map_err(|e| e.to_string())?;
    if api.draft || api.prerelease || !version.pre.is_empty() || version.cmp_precedence(&current).is_le() {
        return Ok(None);
    }
    let download = api.assets.into_iter().find(|a| a.name == ASSET).and_then(|a| {
        let sha256 = a.digest?.strip_prefix("sha256:")?.to_ascii_lowercase();
        let valid = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
        (valid && a.size > 0 && a.browser_download_url.starts_with(DOWNLOADS))
            .then_some(Download { url: a.browser_download_url, size: a.size, sha256 })
    });
    Ok(Some(Release { version, notes: api.body.unwrap_or_default(), download }))
}

// ---- network ----

fn fetch() -> Result<String, String> {
    use windows::core::HSTRING;
    use windows::Foundation::Uri;
    use windows::Web::Http::HttpClient;

    let request = || -> windows::core::Result<(i32, String)> {
        let client = HttpClient::new()?;
        let headers = client.DefaultRequestHeaders()?;
        // GitHub rejects requests without a User-Agent.
        headers.UserAgent()?.TryParseAdd(&HSTRING::from(format!("HaloIsland/{CURRENT}")))?;
        headers.Accept()?.TryParseAdd(&HSTRING::from("application/vnd.github+json"))?;
        let response = client.GetAsync(&Uri::CreateUri(&HSTRING::from(LATEST))?)?.get()?;
        let status = response.StatusCode()?.0;
        Ok((status, response.Content()?.ReadAsStringAsync()?.get()?.to_string()))
    };
    match request() {
        Ok((200, body)) => Ok(body),
        Ok((404, _)) => Err("no stable release found".into()),
        Ok((403 | 429, _)) => Err("GitHub rate limit reached, try again later".into()),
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
                None => "no verifiable halo-island.exe attached yet".into(),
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
pub fn check_at_launch() {
    std::thread::spawn(|| {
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
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn json(tag: &str, pre: bool, assets: &str) -> String {
        format!(r#"{{"tag_name":"{tag}","body":"Notes","prerelease":{pre},"assets":[{assets}]}}"#)
    }

    fn exe(url: &str, digest: &str) -> String {
        format!(r#"{{"name":"halo-island.exe","browser_download_url":"{url}","size":10,"digest":"{digest}"}}"#)
    }

    #[test]
    fn versions_compare_by_number() {
        let found = |tag, current| newer_release(&json(tag, false, ""), current).unwrap().is_some();
        assert!(found("v0.7.10", "0.7.9"));
        assert!(found("v1.0.0", "0.7.0"));
        assert!(!found("v0.7.0", "0.7.0"));
        assert!(!found("v0.6.9", "0.7.0"));
        assert!(!found("v0.7.0+build2", "0.7.0"));
        assert!(!found("v0.8.0-beta.1", "0.7.0"));
        assert!(newer_release(&json("v0.8.0", true, ""), "0.7.0").unwrap().is_none());
        assert!(newer_release(&json("latest", false, ""), "0.7.0").is_err());
    }

    #[test]
    fn only_a_verifiable_exe_can_be_downloaded() {
        let good = format!("{DOWNLOADS}v1.0.0/halo-island.exe");
        let hash = format!("sha256:{}", "a".repeat(64));
        let download = |asset: String| newer_release(&json("v1.0.0", false, &asset), "0.7.0").unwrap().unwrap().download;
        assert!(download(exe(&good, &hash)).is_some());
        assert!(download(exe(&good, "")).is_none());
        assert!(download(exe(&good, "sha256:1234")).is_none());
        assert!(download(exe("https://example.com/halo-island.exe", &hash)).is_none());
    }
}
