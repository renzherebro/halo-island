//! Windows master volume (Core Audio). Call from a COM-initialised thread.
use windows::Win32::Media::Audio::Endpoints::{IAudioEndpointVolume, IAudioMeterInformation};
use windows::Win32::Media::Audio::{eConsole, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

/// The default device is looked up each time so switching headphones just works.
fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        devices
            .GetDefaultAudioEndpoint(eRender, eConsole)?
            .Activate(CLSCTX_ALL, None)
    }
}

/// (level 0..1, muted)
pub fn read() -> Option<(f32, bool)> {
    let v = endpoint().ok()?;
    unsafe {
        Some((
            v.GetMasterVolumeLevelScalar().ok()?,
            v.GetMute().ok()?.as_bool(),
        ))
    }
}

pub fn set_level(level: f32) {
    if let Ok(v) = endpoint() {
        unsafe {
            let _ = v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null());
            if level > 0.0 {
                let _ = v.SetMute(false, std::ptr::null());
            }
        }
    }
}

pub fn set_mute(mute: bool) {
    if let Ok(v) = endpoint() {
        unsafe {
            let _ = v.SetMute(mute, std::ptr::null());
        }
    }
}

/// Current output peak, used to drive the music bars with the real signal.
pub fn peak() -> f32 {
    let read = || -> windows::core::Result<f32> {
        unsafe {
            let devices: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let meter: IAudioMeterInformation = devices
                .GetDefaultAudioEndpoint(eRender, eConsole)?
                .Activate(CLSCTX_ALL, None)?;
            meter.GetPeakValue()
        }
    };
    read().unwrap_or(0.0).clamp(0.0, 1.0)
}
