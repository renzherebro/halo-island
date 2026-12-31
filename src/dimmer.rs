//! Software dimming: a click-through black window per display.
//! The windows belong to this process, so Windows removes them even after a crash.
use crate::monitors::Monitor;
use std::collections::HashMap;
use windows::core::w;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetStockObject, BLACK_BRUSH, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;

/// The darkest overlay still leaves the screen readable.
const MAX_ALPHA: f32 = 215.0;

pub fn alpha_for(percent: u8) -> f32 {
    MAX_ALPHA * (100 - percent.min(100)) as f32 / 100.0
}

struct Overlay {
    hwnd: HWND,
    rect: RECT,
    alpha: f32,
    target: f32,
}

#[derive(Default)]
pub struct Dimmer {
    overlays: HashMap<String, Overlay>,
    registered: bool,
}

unsafe extern "system" fn overlay_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

impl Dimmer {
    unsafe fn create(&mut self, rect: RECT) -> windows::core::Result<HWND> {
        let instance = GetModuleHandleW(None)?;
        let class = w!("HaloIslandDimmer");
        if !self.registered {
            let wc = WNDCLASSW {
                lpfnWndProc: Some(overlay_proc),
                hInstance: instance.into(),
                lpszClassName: class,
                hbrBackground: HBRUSH(GetStockObject(BLACK_BRUSH).0),
                ..Default::default()
            };
            RegisterClassW(&wc);
            self.registered = true;
        }
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!(""),
            WS_POPUP,
            rect.left,
            rect.top,
            rect.right - rect.left,
            rect.bottom - rect.top,
            None,
            None,
            instance,
            None,
        )?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 0, LWA_ALPHA)?;
        // Keeps screenshots undimmed (Windows 10 2004 and later; harmless to fail earlier).
        let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
        Ok(hwnd)
    }

    /// Sets how dark each listed display should be; absent or 100% removes its overlay.
    pub fn apply(&mut self, monitors: &[Monitor], levels: &HashMap<String, u8>) {
        for (device, o) in &mut self.overlays {
            o.target = 0.0;
            if let (Some(&p), Some(m)) = (
                levels.get(device),
                monitors.iter().find(|m| &m.device == device),
            ) {
                o.target = alpha_for(p);
                if o.rect != m.rect {
                    o.rect = m.rect;
                    unsafe {
                        let _ = SetWindowPos(
                            o.hwnd,
                            None,
                            m.rect.left,
                            m.rect.top,
                            m.rect.right - m.rect.left,
                            m.rect.bottom - m.rect.top,
                            SWP_NOACTIVATE | SWP_NOZORDER,
                        );
                    }
                }
            }
        }
        for m in monitors {
            let target = levels.get(&m.device).map_or(0.0, |&p| alpha_for(p));
            if target > 0.0 && !self.overlays.contains_key(&m.device) {
                // On failure nothing is dimmed; the next call tries again.
                if let Ok(hwnd) = unsafe { self.create(m.rect) } {
                    unsafe {
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                    }
                    self.overlays.insert(
                        m.device.clone(),
                        Overlay {
                            hwnd,
                            rect: m.rect,
                            alpha: 0.0,
                            target,
                        },
                    );
                }
            }
        }
    }

    /// Fades towards the targets; returns true while still changing.
    pub fn step(&mut self, dt: f32) -> bool {
        let mut moving = false;
        self.overlays.retain(|_, o| unsafe {
            if (o.target - o.alpha).abs() > 0.5 {
                o.alpha += (o.target - o.alpha) * (dt * 14.0).min(1.0);
                moving = true;
            } else {
                o.alpha = o.target;
            }
            let _ =
                SetLayeredWindowAttributes(o.hwnd, COLORREF(0), o.alpha.round() as u8, LWA_ALPHA);
            let keep = o.alpha > 0.0 || o.target > 0.0;
            if !keep {
                let _ = DestroyWindow(o.hwnd);
            }
            keep
        });
        moving
    }

    /// Puts every overlay directly underneath the island.
    pub fn restack(&self, island: HWND) {
        for o in self.overlays.values() {
            unsafe {
                let _ = SetWindowPos(
                    o.hwnd,
                    island,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn clear(&mut self) {
        for (_, o) in self.overlays.drain() {
            unsafe {
                let _ = DestroyWindow(o.hwnd);
            }
        }
    }
}

impl Drop for Dimmer {
    fn drop(&mut self) {
        self.clear();
    }
}
