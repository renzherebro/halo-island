//! Looks for a newer stable release on GitHub and downloads it. install.rs checks and installs it.
//! The download is saved as %APPDATA%\HaloIsland\halo-island.download until checked.
//! Result of the last check: %APPDATA%\HaloIsland\update.txt
use semver::Version;
use serde::Deserialize;
use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
// A plain release file, not the GitHub API, which allows only 60 anonymous calls an hour
// per internet address. "latest" skips drafts and pre-releases.
const LATEST: &str = "https://github.com/renzherebro/halo-island/releases/latest/download/update.json";
const DOWNLOADS: &str = "https://github.com/renzherebro/halo-island/releases/download/";
const ASSET: &str = "halo-island.exe";
// Not named .exe, so nothing can run it before it has been checked.
const SAVED: &str = "halo-island.download";
/// A connection that sends nothing for this long has failed.
const STALL: Duration = Duration::from_secs(30);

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

// ---- download ----

#[derive(Debug, Clone, PartialEq)]
pub enum State {
    Running,
    Done,
    Failed(String),
}

/// One download attempt, shared between its thread and the window.
pub struct Job {
    pub total: u64,
    received: AtomicU64,
    cancel: AtomicBool,
    state: Mutex<State>,
}

impl Job {
    /// A finished attempt that only carries an error for the update page.
    pub fn failed(why: String) -> Arc<Job> {
        Arc::new(Job {
            total: 0,
            received: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            state: Mutex::new(State::Failed(why)),
        })
    }
    fn new(total: u64) -> Job {
        Job {
            total,
            received: AtomicU64::new(0),
            cancel: AtomicBool::new(false),
            state: Mutex::new(State::Running),
        }
    }
    pub fn received(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
    pub fn state(&self) -> State {
        self.state.lock().map_or(State::Running, |s| s.clone())
    }
    /// The thread stops shortly afterwards and removes the partial file.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
    fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
}

/// Whole percent, never above 100.
pub fn percent(received: u64, total: u64) -> u32 {
    (received.min(total) as u128 * 100 / total.max(1) as u128) as u32
}

pub fn megabytes(bytes: u64) -> String {
    format!("{:.1} MB", bytes as f64 / 1_048_576.0)
}

/// Waits for a Windows operation, giving up when cancelled or stalled.
macro_rules! wait {
    ($op:expr, $job:expr) => {{
        let op = $op;
        let started = Instant::now();
        while op.Status().map_err(network)? == AsyncStatus::Started {
            if $job.cancelled() || started.elapsed() > STALL {
                let _ = op.Cancel();
                return Err("the connection stopped responding".to_string());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        op.get().map_err(network)?
    }};
}

fn network(e: windows::core::Error) -> String {
    format!("could not download: {}", e.message())
}

fn receive(release: &Download, job: &Job, file: &mut std::fs::File) -> Result<(), String> {
    use windows::core::HSTRING;
    use windows::Foundation::{AsyncStatus, Uri};
    use windows::Storage::Streams::{Buffer, DataReader, InputStreamOptions};
    use windows::Web::Http::{HttpClient, HttpCompletionOption};

    let client = HttpClient::new().map_err(network)?;
    let headers = client.DefaultRequestHeaders().map_err(network)?;
    let agent = HSTRING::from(format!("HaloIsland/{CURRENT}"));
    headers.UserAgent().map_err(network)?.TryParseAdd(&agent).map_err(network)?;
    let uri = Uri::CreateUri(&HSTRING::from(release.url.as_str())).map_err(network)?;
    // Headers only, so the body can be read piece by piece.
    let response = wait!(
        client
            .GetWithOptionAsync(&uri, HttpCompletionOption::ResponseHeadersRead)
            .map_err(network)?,
        job
    );
    let status = response.StatusCode().map_err(network)?.0;
    if status != 200 {
        return Err(format!("GitHub answered {status}"));
    }
    let content = response.Content().map_err(network)?;
    let stream = wait!(content.ReadAsInputStreamAsync().map_err(network)?, job);
    let buffer = Buffer::Create(64 * 1024).map_err(network)?;
    let mut received = 0u64;
    loop {
        if job.cancelled() {
            return Err("cancelled".into());
        }
        let part = wait!(
            stream
                .ReadAsync(&buffer, 64 * 1024, InputStreamOptions::Partial)
                .map_err(network)?,
            job
        );
        let length = part.Length().map_err(network)? as usize;
        if length == 0 {
            break;
        }
        received += length as u64;
        if received > release.size {
            return Err("the file is larger than expected".into());
        }
        let mut bytes = vec![0; length];
        DataReader::FromBuffer(&part)
            .and_then(|r| r.ReadBytes(&mut bytes))
            .map_err(network)?;
        file.write_all(&bytes).map_err(|e| format!("could not save: {e}"))?;
        job.received.store(received, Ordering::Relaxed);
    }
    if received != release.size {
        return Err("the download was incomplete".into());
    }
    file.sync_all().map_err(|e| format!("could not save: {e}"))
}

fn save(release: &Download, job: &Job) -> Result<(), String> {
    // A cancelled attempt may still be finishing: only one uses the file at a time.
    static FILE: Mutex<()> = Mutex::new(());
    let _only = FILE.lock().unwrap_or_else(|e| e.into_inner());
    if job.cancelled() {
        return Err("cancelled".into());
    }
    let dir = crate::settings::folder().ok_or("no folder to save in")?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("could not save: {e}"))?;
    let path: PathBuf = dir.join(SAVED);
    let mut file = std::fs::File::create(&path).map_err(|e| format!("could not save: {e}"))?;
    let mut result = receive(release, job, &mut file);
    drop(file);
    if result.is_ok() && !job.cancelled() {
        // The SHA-256 check happens here, before anything is renamed or run.
        result = crate::install::prepare(&path, &release.sha256);
    }
    if job.cancelled() {
        result = Err("cancelled".into());
    }
    // On success the checked copy is already beside the program.
    let _ = std::fs::remove_file(&path);
    result
}

/// Downloads on its own thread. The returned job reports progress and can be cancelled.
pub fn start_download(release: Download) -> Arc<Job> {
    let job = Arc::new(Job::new(release.size));
    let shared = job.clone();
    std::thread::spawn(move || {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let state = match save(&release, &shared) {
            Ok(()) => State::Done,
            Err(e) => State::Failed(e),
        };
        if let Ok(mut slot) = shared.state.lock() {
            *slot = state;
        }
    });
    job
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

/// Why the latest check failed, for the Updates page; empty after a good one.
static LAST_ERROR: Mutex<String> = Mutex::new(String::new());

pub fn last_error() -> String {
    LAST_ERROR.lock().map_or_else(|_| String::new(), |e| e.clone())
}

fn record(result: &Result<Option<Release>, String>) {
    if let Ok(mut last) = LAST_ERROR.lock() {
        *last = result.as_ref().err().map_or("", |e| explain(e)).to_string();
    }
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

pub type CheckSlot = Arc<Mutex<Option<Result<Option<Release>, String>>>>;

/// A check asked for by the user: no delay, and the answer includes failures.
pub fn check_now() -> CheckSlot {
    let slot = CheckSlot::default();
    let out = slot.clone();
    std::thread::spawn(move || {
        use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let result = check();
        record(&result);
        if let Ok(mut out) = out.lock() {
            *out = Some(result);
        }
    });
    slot
}

/// Technical reasons as plain sentences. Messages that are already plain pass through.
pub fn explain(why: &str) -> &str {
    let has = |part: &str| why.contains(part);
    if has("could not connect") || has("could not download") || has("stopped responding") {
        "No internet, or GitHub could not be reached."
    } else if has("answered 403") || has("answered 429") {
        "GitHub is busy. Please try again later."
    } else if has("answered") {
        "GitHub is not available right now."
    } else if has("no update information") {
        "The latest release has no update information."
    } else if has("unexpected reply") || has("is not a version") {
        "The update information could not be read."
    } else if has("could not save") {
        "Could not save. Check your free disk space."
    } else if has("incomplete") || has("larger than expected") {
        "The download was damaged. Please try again."
    } else {
        why
    }
}

/// history.txt with this version added, or None when it is already the latest entry.
fn with_version(text: &str, version: &str, date: &str) -> Option<String> {
    let latest = text.lines().last().and_then(|l| l.split('\t').next());
    (latest != Some(version)).then(|| format!("{}{version}\t{date}\n", text))
}

/// Records the running version once it is known to work, and returns the newest entries first.
pub fn history(date: &str) -> Vec<String> {
    let Some(path) = crate::settings::folder().map(|f| f.join("history.txt")) else {
        return Vec::new();
    };
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    if let Some(longer) = with_version(&text, CURRENT, date) {
        text = longer;
        let _ = std::fs::write(&path, &text);
    }
    text.lines().rev().take(5).map(|l| l.replace('\t', "   installed ")).collect()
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
    fn history_adds_each_new_version_once() {
        let one = with_version("", "0.8.0", "2027-01-02").unwrap();
        assert!(with_version(&one, "0.8.0", "2027-01-03").is_none());
        assert_eq!(with_version(&one, "0.9.0", "2027-02-01").unwrap().lines().count(), 2);
        assert_eq!(explain("could not connect: x"), "No internet, or GitHub could not be reached.");
        assert_eq!(explain("Cannot write to the app's folder."), "Cannot write to the app's folder.");
    }

    #[test]
    fn progress_stays_within_bounds() {
        assert_eq!(percent(0, 200), 0);
        assert_eq!(percent(199, 200), 99);
        assert_eq!(percent(300, 200), 100);
        assert_eq!(percent(5, 0), 0);
        assert_eq!(megabytes(984_064), "0.9 MB");
    }

    #[test]
    fn download_needs_a_valid_hash() {
        let download = |hash: &str| newer_release(&json("v1.0.0", hash), "0.7.0").unwrap().unwrap().download;
        assert_eq!(download(&"A".repeat(64)).unwrap().url, format!("{DOWNLOADS}v1.0.0/{ASSET}"));
        assert!(download("1234").is_none());
        assert!(download("").is_none());
    }
}
