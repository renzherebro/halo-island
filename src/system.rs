//! Clock, battery, CPU, RAM and fullscreen detection.
use windows::Win32::Foundation::{FILETIME, HWND, RECT, SYSTEMTIME};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default)]
pub struct Stats {
    pub time: SYSTEMTIME,
    /// (percent, on AC power)
    pub battery: Option<(u8, bool)>,
    pub cpu: u32,
    pub ram: u32,
    previous: (u64, u64),
}

impl Stats {
    pub fn sample(&mut self) {
        unsafe {
            self.time = GetLocalTime();
            let mut p = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut p).is_ok() {
                self.battery = (p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100)
                    .then_some((p.BatteryLifePercent, p.ACLineStatus == 1));
            }
            let mut m = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m).is_ok() { self.ram = m.dwMemoryLoad; }
            let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
                let n = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                let (idle, total) = (n(i), n(k) + n(u));
                let (di, dt) = (idle.saturating_sub(self.previous.0), total.saturating_sub(self.previous.1));
                if dt > 0 { self.cpu = (100 * dt.saturating_sub(di) / dt) as u32; }
                self.previous = (idle, total);
            }
        }
    }
}

/// True when the foreground window covers the whole primary monitor.
pub fn fullscreen_app(own: HWND) -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == own || fg == GetShellWindow() { return false; }
        let mut name = [0u16; 64];
        let n = GetClassNameW(fg, &mut name).max(0) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") { return false; }
        // A maximised window with a title bar is not fullscreen (auto-hidden taskbar case).
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if IsZoomed(fg).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 { return false; }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut r = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() { return false; }
        let m = info.rcMonitor;
        info.dwFlags & 1 != 0 && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}
