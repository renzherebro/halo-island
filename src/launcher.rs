//! Quick Launcher logic: Start Menu index, icons, search, favourites and recents. No drawing.
use crate::settings::Config;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, ShellExecuteW, SIIGBF_ICONONLY};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub const ICON: usize = 48;
pub const ROWS: usize = 5;
pub const SHORTCUTS: [&str; 4] = ["Off", "Ctrl+Alt+Space", "Ctrl+Shift+Space", "Alt+Shift+A"];

#[derive(Clone)]
pub struct App {
    pub name: String,
    pub path: String,
    pub icon: Option<Arc<Vec<u8>>>,
}

#[derive(Default)]
pub struct Launcher {
    apps: Arc<Mutex<Vec<App>>>,
    rev: Arc<AtomicU64>,
    scanned: Option<Instant>,
    pub query: String,
    pub selected: usize,
    pub message: String,
}

impl Launcher {
    /// Rescans in the background at most every ten minutes.
    pub fn refresh(&mut self) {
        if self.scanned.is_some_and(|t| t.elapsed() < Duration::from_secs(600)) {
            return;
        }
        self.scanned = Some(Instant::now());
        let (apps, rev) = (self.apps.clone(), self.rev.clone());
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            let mut found = Vec::new();
            for root in ["APPDATA", "ProgramData"] {
                if let Some(base) = std::env::var_os(root) {
                    walk(&PathBuf::from(base).join("Microsoft\\Windows\\Start Menu\\Programs"), &mut found, 0);
                }
            }
            found.sort_by_key(|a| a.name.to_lowercase());
            found.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
            // Names first so search works at once, icons afterwards.
            if let Ok(mut list) = apps.lock() {
                *list = found.clone();
            }
            rev.fetch_add(1, Ordering::Relaxed);
            for app in &mut found {
                app.icon = icon(&app.path).map(Arc::new);
            }
            if let Ok(mut list) = apps.lock() {
                *list = found;
            }
            rev.fetch_add(1, Ordering::Relaxed);
        });
    }

    /// With no query: favourites, then recents. Otherwise matches, prefix matches first.
    pub fn results(&self, cfg: &Config) -> Vec<App> {
        let Ok(apps) = self.apps.lock() else { return Vec::new() };
        let query = self.query.trim().to_lowercase();
        if query.is_empty() {
            let recent = cfg.launcher_recent.iter().filter(|p| !cfg.launcher_pins.contains(p));
            return cfg.launcher_pins.iter().chain(recent)
                .filter_map(|p| apps.iter().find(|a| &a.path == p).cloned())
                .collect();
        }
        let mut hits: Vec<&App> = apps.iter().filter(|a| a.name.to_lowercase().contains(&query)).collect();
        hits.sort_by_key(|a| !a.name.to_lowercase().starts_with(&query));
        hits.into_iter().take(30).cloned().collect()
    }

    /// First row on screen, so the selection stays visible.
    pub fn first(&self) -> usize {
        self.selected.saturating_sub(ROWS - 1)
    }

    pub fn step(&mut self, down: bool, count: usize) {
        self.selected = if down { (self.selected + 1).min(count.saturating_sub(1)) } else { self.selected.saturating_sub(1) };
    }

    pub fn reset(&mut self) {
        self.query.clear();
        self.message.clear();
        self.selected = 0;
    }

    pub fn stamp(&self) -> (u64, &str, usize, &str) {
        (self.rev.load(Ordering::Relaxed), &self.query, self.selected, &self.message)
    }
}

pub fn launch(path: &str) -> bool {
    let target = HSTRING::from(path);
    let result = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(target.as_ptr()), None, None, SW_SHOWNORMAL) };
    result.0 as isize > 32
}

fn walk(dir: &Path, out: &mut Vec<App>, depth: u8) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() && depth < 4 {
            walk(&path, out, depth + 1);
        } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")) {
            let name = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
            if !name.to_lowercase().contains("uninstall") {
                out.push(App { name, path: path.to_string_lossy().into_owned(), icon: None });
            }
        }
    }
}

/// The shell icon as premultiplied BGRA, ICON x ICON.
fn icon(path: &str) -> Option<Vec<u8>> {
    let path = HSTRING::from(path);
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(PCWSTR(path.as_ptr()), None).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: ICON as i32, cy: ICON as i32 }, SIIGBF_ICONONLY).ok()?;
        let dc = CreateCompatibleDC(None);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: ICON as i32,
            biHeight: -(ICON as i32),
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut pixels = vec![0u8; ICON * ICON * 4];
        let lines = GetDIBits(dc, bitmap, 0, ICON as u32, Some(pixels.as_mut_ptr().cast()), &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap);
        (lines == ICON as i32).then_some(pixels)
    }
}
