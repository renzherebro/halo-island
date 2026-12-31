//! Clock, battery, CPU, RAM and fullscreen detection.
use windows::Win32::Foundation::{FILETIME, HWND, RECT, SYSTEMTIME};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows::Win32::System::Threading::GetSystemTimes;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Default, Clone)]
pub struct Stats {
    pub time: SYSTEMTIME,
    /// (percent, on AC power)
    pub battery: Option<(u8, bool)>,
    pub cpu: u32,
    pub ram: u32,
    /// (used, total) bytes
    pub memory: (u64, u64),
    pub cpu_name: String,
    pub threads: usize,
    pub gpu_label: String,
    pub gpu_now: crate::gpu::Reading,
    /// Estimated current CPU clock.
    pub cpu_mhz: Option<u32>,
    /// CPU, RAM and GPU usage over the last 60 samples.
    pub history: [Vec<f32>; 3],
    pub samples: u64,
}

/// Driver handles and previous counters; these stay on the sampling thread.
#[derive(Default)]
pub struct Probes {
    previous: (u64, u64),
    gpu: Option<crate::gpu::Gpu>,
    clock: Option<crate::cpu::Clock>,
}

impl Stats {
    pub fn gpu_name(&self) -> &str {
        if self.gpu_label.is_empty() {
            "Detecting..."
        } else {
            &self.gpu_label
        }
    }

    pub fn sample(&mut self, probes: &mut Probes) {
        unsafe {
            self.time = GetLocalTime();
            let mut p = SYSTEM_POWER_STATUS::default();
            if GetSystemPowerStatus(&mut p).is_ok() {
                self.battery = (p.BatteryFlag & 128 == 0 && p.BatteryLifePercent <= 100)
                    .then_some((p.BatteryLifePercent, p.ACLineStatus == 1));
            }
            let mut m = MEMORYSTATUSEX {
                dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
                ..Default::default()
            };
            if GlobalMemoryStatusEx(&mut m).is_ok() {
                self.ram = m.dwMemoryLoad;
                self.memory = (m.ullTotalPhys - m.ullAvailPhys, m.ullTotalPhys);
            }
            let (mut i, mut k, mut u) = (
                FILETIME::default(),
                FILETIME::default(),
                FILETIME::default(),
            );
            if GetSystemTimes(Some(&mut i), Some(&mut k), Some(&mut u)).is_ok() {
                let n = |f: FILETIME| ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64;
                let (idle, total) = (n(i), n(k) + n(u));
                let (di, dt) = (
                    idle.saturating_sub(probes.previous.0),
                    total.saturating_sub(probes.previous.1),
                );
                if dt > 0 {
                    self.cpu = (100 * dt.saturating_sub(di) / dt) as u32;
                }
                probes.previous = (idle, total);
            }
            if self.samples == 0 {
                self.cpu_name = crate::gpu::cpu_name();
                self.threads = std::thread::available_parallelism().map_or(0, |n| n.get());
                probes.gpu = crate::gpu::Gpu::open();
                self.gpu_label = probes
                    .gpu
                    .as_ref()
                    .map_or("No NVIDIA GPU".into(), |g| g.name.clone());
                probes.clock = crate::cpu::Clock::open();
            }
            if let Some(g) = &probes.gpu {
                self.gpu_now = g.read();
            }
            self.cpu_mhz = probes.clock.as_ref().and_then(|c| c.mhz());
            let now = [
                (self.samples > 0).then_some(self.cpu as f32),
                Some(self.ram as f32),
                self.gpu_now.usage.map(|u| u as f32),
            ];
            for (h, v) in self.history.iter_mut().zip(now) {
                if let Some(v) = v {
                    h.push(v);
                }
                if h.len() > 60 {
                    h.remove(0);
                }
            }
            self.samples += 1;
        }
    }
}

/// The display covered by a fullscreen foreground window, if any (as an HMONITOR number).
pub fn fullscreen_on(own: HWND) -> Option<isize> {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() || fg == own || fg == GetShellWindow() {
            return None;
        }
        let mut name = [0u16; 64];
        let n = GetClassNameW(fg, &mut name).max(0) as usize;
        let class = String::from_utf16_lossy(&name[..n]);
        if matches!(
            class.as_str(),
            "Progman" | "WorkerW" | "Shell_TrayWnd" | "HaloIsland"
        ) {
            return None;
        }
        // A maximised window with a title bar is not fullscreen (auto-hidden taskbar case).
        let style = GetWindowLongW(fg, GWL_STYLE) as u32;
        if IsZoomed(fg).as_bool() && style & WS_CAPTION.0 == WS_CAPTION.0 {
            return None;
        }
        let monitor = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let mut r = RECT::default();
        if !GetMonitorInfoW(monitor, &mut info).as_bool() || GetWindowRect(fg, &mut r).is_err() {
            return None;
        }
        let m = info.rcMonitor;
        (r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom)
            .then_some(monitor.0 as isize)
    }
}
