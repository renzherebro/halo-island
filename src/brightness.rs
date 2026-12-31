//! Brightness: WMI for laptop panels, DDC/CI for external monitors.
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{w, BSTR, PCWSTR, VARIANT};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::*;
use windows::Win32::System::Wmi::*;

pub struct Brightness { level: Arc<AtomicI32>, tx: Sender<i32> }

impl Brightness {
    pub fn start() -> Brightness {
        let level = Arc::new(AtomicI32::new(-1));
        let (tx, rx) = channel::<i32>();
        let out = level.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wmi = connect().ok();
            let use_wmi = wmi.as_ref().is_some_and(|s| wmi_read(s).is_ok());
            let read = || -> i32 {
                if use_wmi { wmi.as_ref().and_then(|s| wmi_read(s).ok()).unwrap_or(-1) }
                else { ddc(None).unwrap_or(-1) }
            };
            out.store(read(), Ordering::Relaxed);
            // DDC/CI is slow and can make some monitors blink, so poll it rarely.
            let every = Duration::from_millis(if use_wmi { 1000 } else { 6000 });
            loop {
                match rx.recv_timeout(every) {
                    Ok(mut want) => {
                        while let Ok(newer) = rx.try_recv() { want = newer; }
                        let ok = if use_wmi { wmi.as_ref().is_some_and(|s| wmi_write(s, want).is_ok()) }
                                 else { ddc(Some(want)).is_some() };
                        out.store(if ok { want } else { read() }, Ordering::Relaxed);
                    }
                    Err(RecvTimeoutError::Timeout) => out.store(read(), Ordering::Relaxed),
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Brightness { level, tx }
    }
    /// 0..100, or None when this display cannot be controlled.
    pub fn level(&self) -> Option<i32> { Some(self.level.load(Ordering::Relaxed)).filter(|v| *v >= 0) }
    pub fn set(&self, percent: i32) {
        let p = percent.clamp(0, 100);
        self.level.store(p, Ordering::Relaxed);
        let _ = self.tx.send(p);
    }
}

unsafe fn connect() -> windows::core::Result<IWbemServices> {
    let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let services = locator.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None)?;
    // RPC_C_AUTHN_WINNT = 10, RPC_C_AUTHZ_NONE = 0
    CoSetProxyBlanket(&services, 10, 0, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE)?;
    Ok(services)
}

unsafe fn first(s: &IWbemServices, query: &str) -> windows::core::Result<IWbemClassObject> {
    let rows = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(query),
        WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None)?;
    let mut row = [None];
    let mut n = 0;
    rows.Next(2000, &mut row, &mut n).ok()?;
    row[0].take().ok_or_else(windows::core::Error::empty)
}

unsafe fn get(o: &IWbemClassObject, name: PCWSTR) -> windows::core::Result<VARIANT> {
    let mut v = VARIANT::default();
    o.Get(name, 0, &mut v, None, None)?;
    Ok(v)
}

unsafe fn wmi_read(s: &IWbemServices) -> windows::core::Result<i32> {
    let o = first(s, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE")?;
    i32::try_from(&get(&o, w!("CurrentBrightness"))?)
}

unsafe fn wmi_write(s: &IWbemServices, percent: i32) -> windows::core::Result<()> {
    let instance = first(s, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE")?;
    let path = BSTR::try_from(&get(&instance, w!("__PATH"))?)?;
    let mut class = None;
    s.GetObject(&BSTR::from("WmiMonitorBrightnessMethods"), WBEM_GENERIC_FLAG_TYPE(0), None, Some(&mut class), None)?;
    let class = class.ok_or_else(windows::core::Error::empty)?;
    let mut signature = None;
    class.GetMethod(w!("WmiSetBrightness"), 0, &mut signature, std::ptr::null_mut())?;
    let params = signature.ok_or_else(windows::core::Error::empty)?.SpawnInstance(0)?;
    params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
    params.Put(w!("Brightness"), 0, &VARIANT::from(percent as u8), 0)?;
    s.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_GENERIC_FLAG_TYPE(0), None, &params, None, None)
}

/// Reads (or writes) the primary monitor over DDC/CI and returns its percentage.
unsafe fn ddc(set: Option<i32>) -> Option<i32> {
    let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
    let mut count = 0;
    GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
    let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
    GetPhysicalMonitorsFromHMONITOR(monitor, &mut list).ok()?;
    let handle: HANDLE = list.first()?.hPhysicalMonitor;
    let (mut min, mut cur, mut max) = (0, 0, 0);
    let mut result = None;
    if GetMonitorBrightness(handle, &mut min, &mut cur, &mut max) != 0 && max > min {
        match set {
            None => result = Some(((cur - min) * 100 / (max - min)) as i32),
            Some(p) => if SetMonitorBrightness(handle, min + (max - min) * p as u32 / 100) != 0 { result = Some(p); }
        }
    }
    let _ = DestroyPhysicalMonitors(&list);
    result
}
