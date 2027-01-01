//! Installs a downloaded update: check SHA-256, swap the .exe, restart, roll back on failure.
//!
//! The running app stages the new file as <exe>.new, copies itself to
//! %APPDATA%\HaloIsland\halo-updater.exe, starts that copy and quits. The copy keeps the old
//! program as <exe>.old, moves the new one into place and starts it. The new program must
//! remove update.pending within a minute, otherwise the old one is put back.
//! Every release from now on must keep calling `started`, or it will be rolled back.
use sha2::{Digest, Sha256};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const FLAG: &str = "--apply-update";
const HELPER: &str = "halo-updater.exe";
const PENDING: &str = "update.pending";
const ERROR: &str = "update-error.txt";

fn folder() -> Result<PathBuf, String> {
    crate::settings::folder().ok_or_else(|| "APPDATA is not set".to_string())
}

/// <exe>.new: beside the program, so the final rename stays on one drive.
fn staged(target: &Path) -> PathBuf {
    target.with_extension("exe.new")
}

/// <exe>.old: the previous program.
fn backup(target: &Path) -> PathBuf {
    target.with_extension("exe.old")
}

fn verify(path: &Path, sha256: &str) -> Result<(), String> {
    let bytes = std::fs::read(path).map_err(|e| format!("Could not read the update: {e}"))?;
    if format!("{:x}", Sha256::digest(&bytes)).eq_ignore_ascii_case(sha256) {
        Ok(())
    } else {
        Err("The download failed the SHA-256 check.".into())
    }
}

/// Antivirus scanners often hold a new file for a moment.
fn retry<T>(mut action: impl FnMut() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..20 {
        if let Ok(value) = action() {
            return Ok(value);
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    action()
}

/// Called on the download thread while the app is still running, so a bad file or a folder
/// that cannot be written to is reported without closing anything.
pub fn prepare(download: &Path, sha256: &str) -> Result<(), String> {
    verify(download, sha256)?;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let new = staged(&exe);
    std::fs::copy(download, &new).map_err(|_| "Cannot write to the app's folder.".to_string())?;
    verify(&new, sha256)?;
    let helper = folder()?.join(HELPER);
    retry(|| std::fs::copy(&exe, &helper)).map_err(|e| format!("Could not start the updater: {e}"))?;
    Ok(())
}

/// Starts the updater. On success the caller must quit at once.
pub fn launch(sha256: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = folder()?;
    Command::new(dir.join(HELPER))
        .arg(FLAG)
        .arg(std::process::id().to_string())
        .arg(&exe)
        .arg(sha256)
        .current_dir(&dir)
        .spawn()
        .map(drop)
        .map_err(|e| format!("Could not start the updater: {e}"))
}

/// The reason the last install failed, returned once.
pub fn take_error() -> Option<String> {
    let path = folder().ok()?.join(ERROR);
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    Some(text)
}

/// Called once the app has run for a few seconds.
pub fn started() {
    let Ok(dir) = folder() else { return };
    // Removing this file tells the waiting updater that the new version works.
    if std::fs::remove_file(dir.join(PENDING)).is_ok() {
        return;
    }
    // A normal launch: clear leftovers. The .old backup is kept.
    let _ = std::fs::remove_file(dir.join(HELPER));
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(staged(&exe));
    }
}

/// True when this process was started as the updater; the app itself must then not start.
pub fn run_if_helper() -> bool {
    let args: Vec<OsString> = std::env::args_os().collect();
    if args.len() != 5 || args[1].to_str() != Some(FLAG) {
        return false;
    }
    let pid = args[2].to_str().and_then(|p| p.parse::<u32>().ok());
    if let (Some(pid), Some(sha256), Ok(dir)) = (pid, args[4].to_str(), folder()) {
        apply(pid, Path::new(&args[3]), sha256, &dir);
    }
    true
}

fn apply(pid: u32, target: &Path, sha256: &str, dir: &Path) {
    let report = |why: &str| {
        let _ = std::fs::write(dir.join(ERROR), why);
    };
    if !wait_for_exit(pid) {
        report("Halo Island did not close. Nothing changed.");
        return;
    }
    if swap(target, sha256).is_err() {
        let _ = std::fs::remove_file(staged(target));
        report("Could not install. Your version was kept.");
        let _ = start(target);
        return;
    }
    let pending = dir.join(PENDING);
    let worked = std::fs::write(&pending, b"waiting").is_ok() && run_new(target, &pending);
    if !worked {
        let _ = std::fs::remove_file(&pending);
        match restore(target) {
            Ok(()) => report("New version did not start. Old one restored."),
            Err(_) => report("Update failed. The old copy is the .old file."),
        }
        let _ = start(target);
    }
}

fn start(target: &Path) -> std::io::Result<std::process::Child> {
    let mut command = Command::new(target);
    if let Some(folder) = target.parent() {
        command.current_dir(folder);
    }
    command.spawn()
}

/// Starts the new program and waits for it to confirm.
fn run_new(target: &Path, pending: &Path) -> bool {
    let Ok(mut child) = retry(|| start(target)) else {
        return false;
    };
    let began = Instant::now();
    let mut exited: Option<Instant> = None;
    while began.elapsed() < Duration::from_secs(60) {
        if !pending.exists() {
            return true;
        }
        if exited.is_none() && !matches!(child.try_wait(), Ok(None)) {
            exited = Some(Instant::now());
        }
        // It may have left because another copy of it was already running: give that one time.
        if exited.is_some_and(|at| at.elapsed() > Duration::from_secs(10)) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let _ = child.kill();
    let _ = child.wait();
    false
}

/// The program file is never missing: it is copied aside, then replaced in one rename.
fn swap(target: &Path, sha256: &str) -> Result<(), String> {
    let new = staged(target);
    verify(&new, sha256)?;
    retry(|| std::fs::copy(target, backup(target))).map_err(|e| e.to_string())?;
    retry(|| std::fs::rename(&new, target)).map_err(|e| e.to_string())
}

/// Puts the previous program back and keeps the backup.
fn restore(target: &Path) -> std::io::Result<()> {
    let temp = staged(target);
    retry(|| std::fs::copy(backup(target), &temp))?;
    retry(|| std::fs::rename(&temp, target))
}

fn wait_for_exit(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};
    unsafe {
        // No such process: it has already gone.
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) else {
            return true;
        };
        let gone = WaitForSingleObject(process, 30_000) == WAIT_OBJECT_0;
        let _ = CloseHandle(process);
        gone
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // SHA-256 of "abc".
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn program(name: &str, new: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("halo-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("halo-island.exe");
        std::fs::write(&target, "old").unwrap();
        std::fs::write(staged(&target), new).unwrap();
        target
    }

    fn read(path: &Path) -> String {
        std::fs::read_to_string(path).unwrap()
    }

    #[test]
    fn swap_keeps_a_backup_and_restore_returns_it() {
        let target = program("swap", "abc");
        swap(&target, ABC).unwrap();
        assert_eq!(read(&target), "abc");
        assert_eq!(read(&backup(&target)), "old");
        restore(&target).unwrap();
        assert_eq!(read(&target), "old");
        assert_eq!(read(&backup(&target)), "old");
        std::fs::remove_dir_all(target.parent().unwrap()).unwrap();
    }

    #[test]
    fn a_wrong_hash_changes_nothing() {
        let target = program("hash", "tampered");
        assert!(swap(&target, ABC).is_err());
        assert_eq!(read(&target), "old");
        assert!(!backup(&target).exists());
        std::fs::remove_dir_all(target.parent().unwrap()).unwrap();
    }
}
