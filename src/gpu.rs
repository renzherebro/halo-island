//! NVIDIA monitoring through nvml.dll, which ships with the driver.
use std::ffi::c_void;
use windows::core::{s, w};
use windows::Win32::System::LibraryLoader::*;

type Dev = *mut c_void;
type Get = unsafe extern "C" fn(Dev, *mut u32) -> i32;
type GetKind = unsafe extern "C" fn(Dev, u32, *mut u32) -> i32;

#[repr(C)]
#[derive(Default)]
struct Util {
    gpu: u32,
    memory: u32,
}
#[repr(C)]
#[derive(Default)]
struct Memory {
    total: u64,
    free: u64,
    used: u64,
}

pub struct Gpu {
    dev: Dev,
    pub name: String,
    util: unsafe extern "C" fn(Dev, *mut Util) -> i32,
    memory: unsafe extern "C" fn(Dev, *mut Memory) -> i32,
    temp: GetKind,
    clock: GetKind,
    power: Get,
}

#[derive(Default, Clone)]
pub struct Reading {
    pub usage: Option<u32>,
    pub temp: Option<u32>,
    pub memory: Option<(u64, u64)>,
    pub clock: Option<u32>,
    pub watts: Option<u32>,
}

impl Gpu {
    /// None when there is no NVIDIA driver.
    pub fn open() -> Option<Gpu> {
        unsafe {
            let lib = LoadLibraryExW(w!("nvml.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).ok()?;
            macro_rules! f {
                ($n:literal) => {
                    std::mem::transmute(GetProcAddress(lib, s!($n))?)
                };
            }
            let init: unsafe extern "C" fn() -> i32 = f!("nvmlInit_v2");
            let handle: unsafe extern "C" fn(u32, *mut Dev) -> i32 =
                f!("nvmlDeviceGetHandleByIndex_v2");
            let name: unsafe extern "C" fn(Dev, *mut u8, u32) -> i32 = f!("nvmlDeviceGetName");
            let mut dev: Dev = std::ptr::null_mut();
            if init() != 0 || handle(0, &mut dev) != 0 {
                return None;
            }
            let mut buf = [0u8; 96];
            let _ = name(dev, buf.as_mut_ptr(), 96);
            let end = buf.iter().position(|&b| b == 0).unwrap_or(0);
            Some(Gpu {
                dev,
                name: String::from_utf8_lossy(&buf[..end]).into_owned(),
                util: f!("nvmlDeviceGetUtilizationRates"),
                memory: f!("nvmlDeviceGetMemoryInfo"),
                temp: f!("nvmlDeviceGetTemperature"),
                clock: f!("nvmlDeviceGetClockInfo"),
                power: f!("nvmlDeviceGetPowerUsage"),
            })
        }
    }

    pub fn read(&self) -> Reading {
        unsafe {
            let (mut u, mut m) = (Util::default(), Memory::default());
            let (mut t, mut c, mut p) = (0, 0, 0);
            Reading {
                usage: ((self.util)(self.dev, &mut u) == 0).then_some(u.gpu),
                temp: ((self.temp)(self.dev, 0, &mut t) == 0).then_some(t),
                memory: ((self.memory)(self.dev, &mut m) == 0).then_some((m.used, m.total)),
                clock: ((self.clock)(self.dev, 0, &mut c) == 0).then_some(c),
                watts: ((self.power)(self.dev, &mut p) == 0).then_some(p / 1000),
            }
        }
    }
}

/// Processor brand string from CPUID.
pub fn cpu_name() -> String {
    #[cfg(target_arch = "x86_64")]
    {
        let mut bytes = Vec::new();
        for leaf in 0x8000_0002u32..=0x8000_0004 {
            #[allow(unused_unsafe)]
            let r = unsafe { std::arch::x86_64::__cpuid(leaf) };
            for v in [r.eax, r.ebx, r.ecx, r.edx] {
                bytes.extend_from_slice(&v.to_le_bytes());
            }
        }
        return String::from_utf8_lossy(&bytes)
            .trim_matches(char::from(0))
            .trim()
            .to_string();
    }
    #[allow(unreachable_code)]
    String::from("CPU")
}
