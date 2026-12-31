//! Windows media session (SMTC) integration on a background thread.
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::Graphics::Imaging::*;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};

pub const ART: usize = 160;
const TICKS: f64 = 10_000_000.0; // 100 ns units per second
const UNIX_OFFSET: i64 = 116_444_736_000_000_000; // 1601 -> 1970 in 100 ns units

#[derive(Clone)]
pub struct Track {
    pub title: String,
    pub artist: String,
    pub playing: bool,
    pub can_seek: bool,
    pub duration: f64,
    position: f64,
    rate: f64,
    at: Instant,
    pub art: Option<Arc<Vec<u8>>>,
}

impl Track {
    /// Position now, extrapolated from the last report while playing.
    pub fn position(&self) -> f64 {
        let run = if self.playing { self.at.elapsed().as_secs_f64() * self.rate } else { 0.0 };
        (self.position + run).clamp(0.0, self.duration.max(0.0))
    }
}

pub enum Command { Toggle, Next, Previous, Seek(f64) }

pub struct Media { shared: Arc<Mutex<Option<Track>>>, tx: Sender<Command> }

impl Media {
    pub fn start() -> Media {
        let shared = Arc::new(Mutex::new(None));
        let (tx, rx) = channel::<Command>();
        let out = shared.clone();
        std::thread::spawn(move || unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
            let mut manager = None;
            let mut art = ArtCache::default();
            loop {
                let command = match rx.recv_timeout(Duration::from_millis(400)) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                if manager.is_none() {
                    manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                }
                let session = manager.as_ref().and_then(|m: &Manager| m.GetCurrentSession().ok());
                if let (Some(s), Some(c)) = (&session, command) {
                    let _ = run(s, c);
                    std::thread::sleep(Duration::from_millis(120));
                }
                let track = session.as_ref().and_then(|s| read(s, &mut art).ok());
                if let Ok(mut slot) = out.lock() { *slot = track; }
            }
        });
        Media { shared, tx }
    }
    pub fn track(&self) -> Option<Track> { self.shared.lock().ok().and_then(|t| t.clone()) }
    pub fn send(&self, c: Command) { let _ = self.tx.send(c); }
}

fn run(s: &Session, c: Command) -> windows::core::Result<()> {
    match c {
        Command::Toggle => s.TryTogglePlayPauseAsync()?.get()?,
        Command::Next => s.TrySkipNextAsync()?.get()?,
        Command::Previous => s.TrySkipPreviousAsync()?.get()?,
        Command::Seek(secs) => {
            let start = s.GetTimelineProperties()?.StartTime()?.Duration;
            s.TryChangePlaybackPositionAsync(start + (secs * TICKS) as i64)?.get()?
        }
    };
    Ok(())
}

#[derive(Default)]
struct ArtCache { key: String, pixels: Option<Arc<Vec<u8>>>, reads: u32 }

fn read(s: &Session, cache: &mut ArtCache) -> windows::core::Result<Track> {
    let props = s.TryGetMediaPropertiesAsync()?.get()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();

    // Players often publish the new cover a moment after the new title, so
    // re-read it a few times after each change.
    let key = format!("{title}\u{1}{artist}");
    if key != cache.key { *cache = ArtCache { key, pixels: None, reads: 0 }; }
    if cache.reads < 12 {
        if matches!(cache.reads, 0 | 3 | 7 | 11) {
            if let Ok(p) = artwork(&props) { cache.pixels = Some(Arc::new(p)); }
        }
        cache.reads += 1;
    }

    let info = s.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    let can_seek = info.Controls().and_then(|c| c.IsPlaybackPositionEnabled()).unwrap_or(false);
    let line = s.GetTimelineProperties()?;
    let start = line.StartTime()?.Duration;
    let duration = (line.EndTime()?.Duration - start).max(0) as f64 / TICKS;
    let mut position = (line.Position()?.Duration - start).max(0) as f64 / TICKS;
    let updated = line.LastUpdatedTime()?.UniversalTime;
    if playing && updated > 0 {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
        let now = (now.as_nanos() / 100) as i64 + UNIX_OFFSET;
        let age = (now - updated) as f64 / TICKS;
        if age > 0.0 && age < 86_400.0 { position += age * rate; }
    }
    Ok(Track { title, artist, playing, can_seek, duration, position, rate, at: Instant::now(), art: cache.pixels.clone() })
}

fn artwork(props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties) -> windows::core::Result<Vec<u8>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.get()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let (w, h) = (decoder.PixelWidth()?.max(1), decoder.PixelHeight()?.max(1));
    // Scale so the short side fills the square, then crop the centre.
    let scale = ART as f64 / w.min(h) as f64;
    let (sw, sh) = (((w as f64 * scale).round() as u32).max(ART as u32), ((h as f64 * scale).round() as u32).max(ART as u32));
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(sw)?;
    t.SetScaledHeight(sh)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetBounds(BitmapBounds { X: (sw - ART as u32) / 2, Y: (sh - ART as u32) / 2, Width: ART as u32, Height: ART as u32 })?;
    let data = decoder.GetPixelDataTransformedAsync(
        BitmapPixelFormat::Bgra8, BitmapAlphaMode::Premultiplied, &t,
        ExifOrientationMode::IgnoreExifOrientation, ColorManagementMode::DoNotColorManage)?.get()?;
    Ok(data.DetachPixelData()?.to_vec())
}
