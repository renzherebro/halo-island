//! Current CPU clock: base clock x the "% Processor Performance" counter.
use windows::core::{w, PCWSTR};
use windows::Win32::System::Performance::*;
use windows::Win32::System::Registry::*;

pub struct Clock {
    query: isize,
    counter: isize,
    base_mhz: u32,
}

impl Clock {
    pub fn open() -> Option<Clock> {
        unsafe {
            let (mut base, mut size) = (0u32, 4u32);
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!("HARDWARE\\DESCRIPTION\\System\\CentralProcessor\\0"),
                w!("~MHz"),
                RRF_RT_REG_DWORD,
                None,
                Some((&mut base as *mut u32).cast()),
                Some(&mut size),
            )
            .ok()
            .ok()?;
            let (mut query, mut counter) = (0, 0);
            if PdhOpenQueryW(PCWSTR::null(), 0, &mut query) != 0 {
                return None;
            }
            let path = w!("\\Processor Information(_Total)\\% Processor Performance");
            if PdhAddEnglishCounterW(query, path, 0, &mut counter) != 0 {
                PdhCloseQuery(query);
                return None;
            }
            PdhCollectQueryData(query);
            Some(Clock {
                query,
                counter,
                base_mhz: base,
            })
        }
    }

    pub fn mhz(&self) -> Option<u32> {
        unsafe {
            let mut value = PDH_FMT_COUNTERVALUE::default();
            if PdhCollectQueryData(self.query) != 0
                || PdhGetFormattedCounterValue(self.counter, PDH_FMT_DOUBLE, None, &mut value) != 0
            {
                return None;
            }
            Some((self.base_mhz as f64 * value.Anonymous.doubleValue / 100.0) as u32)
        }
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        unsafe {
            PdhCloseQuery(self.query);
        }
    }
}
