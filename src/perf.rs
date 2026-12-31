//! Real startup and resource measurements, written to %APPDATA%\HaloIsland\performance.txt
use std::io::Write;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

fn ticks(f: FILETIME) -> u64 {
    ((f.dwHighDateTime as u64) << 32) | f.dwLowDateTime as u64
}

/// (milliseconds since Windows created this process, CPU milliseconds used)
fn times() -> (u64, u64) {
    let (mut c, mut e, mut k, mut u) = Default::default();
    unsafe {
        if GetProcessTimes(GetCurrentProcess(), &mut c, &mut e, &mut k, &mut u).is_err() {
            return (0, 0);
        }
        let now = ticks(GetSystemTimeAsFileTime());
        (
            now.saturating_sub(ticks(c)) / 10_000,
            (ticks(k) + ticks(u)) / 10_000,
        )
    }
}

fn memory_mb() -> f32 {
    let mut m = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
    unsafe {
        let _ = GetProcessMemoryInfo(GetCurrentProcess(), &mut m, size);
    }
    m.WorkingSetSize as f32 / 1_048_576.0
}

#[derive(Default)]
pub struct Log {
    lines: Vec<String>,
    cpu_at_10s: Option<u64>,
    done: bool,
}

impl Log {
    pub fn mark(&mut self, what: &str) {
        self.lines
            .push(format!("{what}: {} ms after launch", times().0));
    }

    /// Records usage at 10 s, then the background average up to 70 s, then saves once.
    pub fn sample(&mut self) {
        if self.done {
            return;
        }
        let (age, cpu) = times();
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
        match self.cpu_at_10s {
            None if age >= 10_000 => {
                self.cpu_at_10s = Some(cpu);
                self.lines.push(format!(
                    "At 10 s: {:.1} MB working set, {cpu} ms of CPU used",
                    memory_mb()
                ));
            }
            Some(before) if age >= 70_000 => {
                let share = cpu.saturating_sub(before) as f32 / 60_000.0 / cores * 100.0;
                self.lines.push(format!(
                    "At 70 s: {:.1} MB working set, average CPU {share:.2}% over the last minute",
                    memory_mb()
                ));
                self.done = true;
                self.save();
            }
            _ => {}
        }
    }

    pub fn save(&self) {
        let Some(dir) = crate::settings::folder() else {
            return;
        };
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::File::create(dir.join("performance.txt")) {
            for l in &self.lines {
                let _ = writeln!(f, "{l}");
            }
        }
    }
}
