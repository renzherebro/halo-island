//! Brightness: WMI for laptop panels, DDC/CI for external monitors.
use crate::monitors::Monitor;
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, BSTR, PCWSTR, VARIANT};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Gdi::HMONITOR;
use windows::Win32::System::Com::*;
use windows::Win32::System::Wmi::*;

/// Per display: Some(percent) with hardware control, None without it.
/// A display missing from the map has not been checked yet.
pub type Levels = HashMap<String, Option<i32>>;

enum Message {
    Set(String, i32),
    Displays(Vec<Monitor>),
}

pub struct Brightness {
    levels: Arc<Mutex<Levels>>,
    tx: Sender<Message>,
}

impl Brightness {
    pub fn start(displays: Vec<Monitor>) -> Brightness {
        let levels = Arc::new(Mutex::new(Levels::new()));
        let (tx, rx) = channel::<Message>();
        let out = levels.clone();
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wmi = connect().ok();
            let mut displays = displays;
            let mut internal = crate::monitors::internal();
            let mut tick = 0u32;
            let mut fresh = true;
            loop {
                for m in &displays {
                    let panel = if uses_wmi(m, &internal, displays.len()) {
                        wmi.as_ref().and_then(|s| wmi_read(s).ok())
                    } else {
                        None
                    };
                    // DDC/CI is slow and can make some monitors blink, so poll it rarely.
                    if panel.is_none() && !fresh && tick % 6 != 0 {
                        continue;
                    }
                    let level = panel.or_else(|| ddc(m.handle, None));
                    if let Ok(mut l) = out.lock() {
                        l.insert(m.device.clone(), level);
                    }
                }
                fresh = false;
                tick += 1;
                match rx.recv_timeout(Duration::from_secs(1)) {
                    Ok(first) => {
                        // Keep only the newest value per display while dragging.
                        let mut wanted: HashMap<String, i32> = HashMap::new();
                        for message in std::iter::once(first).chain(rx.try_iter()) {
                            match message {
                                Message::Set(d, v) => {
                                    wanted.insert(d, v);
                                }
                                Message::Displays(list) => {
                                    displays = list;
                                    internal = crate::monitors::internal();
                                    fresh = true;
                                    if let Ok(mut l) = out.lock() {
                                        l.clear();
                                    }
                                }
                            }
                        }
                        for (device, percent) in wanted {
                            let Some(m) = displays.iter().find(|m| m.device == device) else {
                                continue;
                            };
                            let panel = if uses_wmi(m, &internal, displays.len()) {
                                wmi.as_ref().is_some_and(|s| wmi_write(s, percent).is_ok())
                            } else {
                                false
                            };
                            if !panel {
                                ddc(m.handle, Some(percent));
                            }
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Brightness { levels, tx }
    }
    pub fn levels(&self) -> Levels {
        self.levels.lock().map(|l| l.clone()).unwrap_or_default()
    }
    pub fn set(&self, device: &str, percent: i32) {
        let p = percent.clamp(0, 100);
        if let Ok(mut l) = self.levels.lock() {
            l.insert(device.to_string(), Some(p));
        }
        let _ = self.tx.send(Message::Set(device.to_string(), p));
    }
    pub fn displays_changed(&self, list: Vec<Monitor>) {
        let _ = self.tx.send(Message::Displays(list));
    }
}

/// WMI talks to the built-in panel; with a single display, try it regardless.
fn uses_wmi(m: &Monitor, internal: &[String], displays: usize) -> bool {
    internal.contains(&m.device) || displays == 1
}

unsafe fn connect() -> windows::core::Result<IWbemServices> {
    let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
    let services = locator.ConnectServer(
        &BSTR::from("ROOT\\WMI"),
        &BSTR::new(),
        &BSTR::new(),
        &BSTR::new(),
        0,
        &BSTR::new(),
        None,
    )?;
    // RPC_C_AUTHN_WINNT = 10, RPC_C_AUTHZ_NONE = 0
    CoSetProxyBlanket(
        &services,
        10,
        0,
        PCWSTR::null(),
        RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE,
        None,
        EOAC_NONE,
    )?;
    Ok(services)
}

unsafe fn first(s: &IWbemServices, query: &str) -> windows::core::Result<IWbemClassObject> {
    let rows = s.ExecQuery(
        &BSTR::from("WQL"),
        &BSTR::from(query),
        WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
        None,
    )?;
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
    let o = first(
        s,
        "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active=TRUE",
    )?;
    i32::try_from(&get(&o, w!("CurrentBrightness"))?)
}

unsafe fn wmi_write(s: &IWbemServices, percent: i32) -> windows::core::Result<()> {
    let instance = first(
        s,
        "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active=TRUE",
    )?;
    let path = BSTR::try_from(&get(&instance, w!("__PATH"))?)?;
    let mut class = None;
    s.GetObject(
        &BSTR::from("WmiMonitorBrightnessMethods"),
        WBEM_GENERIC_FLAG_TYPE(0),
        None,
        Some(&mut class),
        None,
    )?;
    let class = class.ok_or_else(windows::core::Error::empty)?;
    let mut signature = None;
    class.GetMethod(
        w!("WmiSetBrightness"),
        0,
        &mut signature,
        std::ptr::null_mut(),
    )?;
    let params = signature
        .ok_or_else(windows::core::Error::empty)?
        .SpawnInstance(0)?;
    params.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0)?;
    params.Put(w!("Brightness"), 0, &VARIANT::from(percent as u8), 0)?;
    s.ExecMethod(
        &path,
        &BSTR::from("WmiSetBrightness"),
        WBEM_GENERIC_FLAG_TYPE(0),
        None,
        &params,
        None,
        None,
    )
}

/// Reads (or writes) one monitor over DDC/CI and returns its percentage.
unsafe fn ddc(monitor: isize, set: Option<i32>) -> Option<i32> {
    let monitor = HMONITOR(monitor as *mut _);
    let mut count = 0;
    GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut count).ok()?;
    let mut list = vec![PHYSICAL_MONITOR::default(); count as usize];
    GetPhysicalMonitorsFromHMONITOR(monitor, &mut list).ok()?;
    let handle: HANDLE = list.first()?.hPhysicalMonitor;
    let (mut min, mut cur, mut max) = (0, 0, 0);
    let mut result = None;
    if GetMonitorBrightness(handle, &mut min, &mut cur, &mut max) != 0 && max > min {
        match set {
            None => result = Some((cur.saturating_sub(min) * 100 / (max - min)) as i32),
            Some(p) => {
                if SetMonitorBrightness(handle, min + (max - min) * p as u32 / 100) != 0 {
                    result = Some(p);
                }
            }
        }
    }
    let _ = DestroyPhysicalMonitors(&list);
    result
}
