//! Saved settings: %APPDATA%\HaloIsland\config.json
use std::path::PathBuf;

fn path() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("HaloIsland").join("config.json"))
}

/// Theme index; a missing or damaged file gives the default.
pub fn load() -> usize {
    path().and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|s| s.split(':').nth(1)?.trim().trim_end_matches('}').trim().parse().ok())
        .filter(|&n| n < 6).unwrap_or(0)
}

pub fn save(theme: usize) {
    let Some(p) = path() else { return };
    if let Some(dir) = p.parent() { let _ = std::fs::create_dir_all(dir); }
    let _ = std::fs::write(p, format!("{{\"theme\": {theme}}}"));
}
