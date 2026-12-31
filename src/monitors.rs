//! Attached displays, and which of them is a laptop's built-in panel.
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{BOOL, ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::*;

#[derive(Clone, PartialEq)]
pub struct Monitor {
    /// HMONITOR as a number, so it can be sent to another thread.
    pub handle: isize,
    /// GDI device name such as \\.\DISPLAY1
    pub device: String,
    pub rect: RECT,
    pub primary: bool,
}

fn name(units: &[u16]) -> String {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

unsafe extern "system" fn collect(handle: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    let list = &mut *(data.0 as *mut Vec<Monitor>);
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
    if GetMonitorInfoW(handle, &mut info.monitorInfo).as_bool() {
        list.push(Monitor {
            handle: handle.0 as isize,
            device: name(&info.szDevice),
            rect: info.monitorInfo.rcMonitor,
            primary: info.monitorInfo.dwFlags & 1 != 0,
        });
    }
    true.into()
}

/// Primary display first.
pub fn list() -> Vec<Monitor> {
    let mut list: Vec<Monitor> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(collect),
            LPARAM(&mut list as *mut _ as isize),
        );
    }
    list.sort_by_key(|m| (!m.primary, m.device.clone()));
    list
}

/// Device names of built-in panels.
pub fn internal() -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let (mut paths_n, mut modes_n) = (0, 0);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut paths_n, &mut modes_n)
            != ERROR_SUCCESS
        {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); paths_n as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); modes_n as usize];
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut paths_n,
            paths.as_mut_ptr(),
            &mut modes_n,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return out;
        }
        for p in &paths[..paths_n as usize] {
            // LVDS 6, embedded DisplayPort 11, embedded UDI 13, "internal" 0x80000000
            if !matches!(p.targetInfo.outputTechnology.0, 6 | 11 | 13 | i32::MIN) {
                continue;
            }
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME::default();
            source.header.r#type = DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME;
            source.header.size = std::mem::size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32;
            source.header.adapterId = p.sourceInfo.adapterId;
            source.header.id = p.sourceInfo.id;
            if DisplayConfigGetDeviceInfo(&mut source.header) == 0 {
                out.push(name(&source.viewGdiDeviceName));
            }
        }
    }
    out
}
