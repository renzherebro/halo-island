//! Windows media session (SMTC) integration on a background thread.
use crate::bridge::{Bridge, Tab};
use crate::select::{classify, Info, Kind, Reported, Selector};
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
    /// Windows app id of the session being shown.
    pub app: String,
    pub video: bool,
}

impl Track {
    /// Position now, extrapolated from the last report while playing.
    pub fn position(&self) -> f64 {
        let run = if self.playing {
            self.at.elapsed().as_secs_f64() * self.rate
        } else {
            0.0
        };
        (self.position + run).clamp(0.0, self.duration.max(0.0))
    }
}

pub enum Command {
    Toggle,
    Next,
    Previous,
    Seek(f64),
    Prefer(String),
}

#[derive(Default, Clone)]
pub struct Playing {
    pub track: Option<Track>,
    /// Apps that currently offer a media session, for the manual choice.
    pub apps: Vec<String>,
}

pub struct Media {
    shared: Arc<Mutex<Playing>>,
    tx: Sender<Command>,
}

impl Media {
    /// Returns at once; Windows media discovery happens on the new thread.
    pub fn start(preferred: String) -> Media {
        let shared = Arc::new(Mutex::new(Playing::default()));
        let (tx, rx) = channel::<Command>();
        let out = shared.clone();
        std::thread::spawn(move || unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
            let bridge = Bridge::start();
            // The browser tab on screen, if the extension supplied it.
            let mut tab: Option<(String, i64, f64)> = None;
            let mut manager: Option<Manager> = None;
            let mut art = ArtCache::default();
            let mut preferred = preferred;
            let mut selector = Selector::default();
            let mut session: Option<Session> = None;
            let mut missed = 0;
            let mut wait = Duration::ZERO;
            loop {
                let command = match rx.recv_timeout(wait) {
                    Ok(c) => Some(c),
                    Err(RecvTimeoutError::Timeout) => None,
                    Err(RecvTimeoutError::Disconnected) => return,
                };
                wait = Duration::from_millis(400);
                if manager.is_none() {
                    manager = Manager::RequestAsync().and_then(|op| op.get()).ok();
                }
                match command {
                    Some(Command::Prefer(app)) => preferred = app,
                    // Buttons act on the session shown on screen, not on Windows' "current" one.
                    Some(c) => {
                        if let Some((browser, id, position)) = &tab {
                            let (action, value) = match c {
                                Command::Seek(secs) => ("seek", secs),
                                Command::Next => ("next", 0.0),
                                Command::Previous => ("previous", 0.0),
                                _ => ("toggle", *position),
                            };
                            bridge.command(browser, *id, action, value);
                        } else if let Some(s) = &session {
                            let _ = run(s, c);
                            std::thread::sleep(Duration::from_millis(120));
                        }
                    }
                    None => {}
                }
                let mut found = manager.as_ref().map(sessions).unwrap_or_default();
                let tabs = bridge.tabs();
                // A browser shares one Windows session between all its tabs, so once the
                // extension reports that browser's tabs, the shared session is ignored.
                let mut list: Vec<Info> = tabs.iter().map(|t| tab_info(t, &found)).collect();
                found.retain(|f| {
                    let app = f.1.app.to_lowercase();
                    !tabs.iter().any(|t| same_browser(&app, &t.browser))
                });
                list.extend(found.iter().map(|f| f.1.clone()));
                let pin = Some(preferred.as_str()).filter(|p| !p.is_empty());
                let key = selector.update(&list, pin, Instant::now());
                let shown = tabs.iter().find(|t| Some(tab_key(t)) == key);
                tab = shown.map(|t| (t.browser.clone(), t.id, t.position));
                let chosen = key
                    .as_ref()
                    .and_then(|key| found.iter().find(|f| &f.1.key == key));
                session = chosen.map(|f| f.0.clone());
                let mut apps: Vec<String> = list.iter().map(|c| c.app.clone()).collect();
                apps.sort();
                apps.dedup();
                let from_tab = shown.map(|t| {
                    let info = list.iter().find(|i| i.key == tab_key(t));
                    tab_track(t, info)
                });
                let track = from_tab.or_else(|| chosen.and_then(|f| {
                    let mut t = read(&f.0, &mut art).ok()?;
                    t.video = classify(&f.1) == Kind::Video;
                    Some(t)
                }));
                if let Ok(mut slot) = out.lock() {
                    slot.apps = apps;
                    match track {
                        Some(t) => {
                            slot.track = Some(t);
                            missed = 0;
                        }
                        // Players blank their details for a moment between songs.
                        None => {
                            missed += 1;
                            if missed > 3 {
                                slot.track = None;
                            }
                        }
                    }
                }
            }
        });
        Media { shared, tx }
    }
    pub fn playing(&self) -> Playing {
        self.shared.lock().map(|p| p.clone()).unwrap_or_default()
    }
    pub fn send(&self, c: Command) {
        let _ = self.tx.send(c);
    }
}

fn same_browser(app: &str, browser: &str) -> bool {
    // Firefox and others are untouched: the extension only names these three.
    matches!(browser, "brave" | "chrome" | "msedge") && app.contains(browser)
}

fn tab_key(t: &Tab) -> String {
    format!("tab:{}:{}", t.browser, t.id)
}

fn tab_info(t: &Tab, found: &[(Session, Info)]) -> Info {
    // Use Windows' app id where there is one, so a chosen "Music source" still matches.
    let app = found
        .iter()
        .find(|f| same_browser(&f.1.app.to_lowercase(), &t.browser))
        .map_or_else(|| t.browser.clone(), |f| f.1.app.clone());
    let music_site = t.host.starts_with("music.")
        || ["open.spotify.com", "soundcloud.com", "listen.tidal.com", "www.deezer.com"].contains(&t.host.as_str());
    Info {
        key: tab_key(t),
        app,
        title: t.title.clone(),
        artist: t.artist.clone(),
        album: t.album.clone(),
        reported: if music_site || !t.album.is_empty() { Reported::Music } else { Reported::Video },
        playing: t.playing,
        duration: t.duration,
        current: false,
    }
}

fn tab_track(t: &Tab, info: Option<&Info>) -> Track {
    Track {
        title: t.title.clone(),
        artist: t.artist.clone(),
        playing: t.playing,
        can_seek: t.can_seek,
        duration: t.duration,
        position: t.position,
        rate: t.rate,
        at: t.at,
        art: t.art.clone(),
        app: info.map_or_else(|| t.browser.clone(), |i| i.app.clone()),
        video: info.is_some_and(|i| classify(i) == Kind::Video),
    }
}

fn sessions(manager: &Manager) -> Vec<(Session, Info)> {
    let Ok(all) = manager.GetSessions() else {
        return Vec::new();
    };
    let current = manager
        .GetCurrentSession()
        .and_then(|s| s.SourceAppUserModelId())
        .map(|s| s.to_string())
        .unwrap_or_default();
    let mut found: Vec<(Session, Info)> = Vec::new();
    for s in all {
        let read = || -> windows::core::Result<Info> {
            let playback = s.GetPlaybackInfo()?;
            let props = s.TryGetMediaPropertiesAsync()?.get()?;
            let line = s.GetTimelineProperties()?;
            let app = s.SourceAppUserModelId()?.to_string();
            let index = found.iter().filter(|f| f.1.app == app).count();
            Ok(Info {
                key: format!("{app}#{index}"),
                current: index == 0 && app == current,
                title: props.Title()?.to_string(),
                artist: props.Artist()?.to_string(),
                album: props.AlbumTitle()?.to_string(),
                reported: match playback.PlaybackType().and_then(|v| v.Value()) {
                    Ok(windows::Media::MediaPlaybackType::Music) => Reported::Music,
                    Ok(windows::Media::MediaPlaybackType::Video) => Reported::Video,
                    _ => Reported::Unknown,
                },
                playing: playback.PlaybackStatus()? == Status::Playing,
                duration: (line.EndTime()?.Duration - line.StartTime()?.Duration).max(0) as f64 / TICKS,
                app,
            })
        };
        // A session that fails to answer is skipped, not fatal.
        if let Ok(info) = read() {
            found.push((s, info));
        }
    }
    found
}

fn run(s: &Session, c: Command) -> windows::core::Result<()> {
    match c {
        Command::Toggle => s.TryTogglePlayPauseAsync()?.get()?,
        Command::Next => s.TrySkipNextAsync()?.get()?,
        Command::Previous => s.TrySkipPreviousAsync()?.get()?,
        Command::Prefer(_) => true,
        Command::Seek(secs) => {
            let start = s.GetTimelineProperties()?.StartTime()?.Duration;
            s.TryChangePlaybackPositionAsync(start + (secs * TICKS) as i64)?
                .get()?
        }
    };
    Ok(())
}

#[derive(Default)]
struct ArtCache {
    key: String,
    pixels: Option<Arc<Vec<u8>>>,
    reads: u32,
}

fn read(s: &Session, cache: &mut ArtCache) -> windows::core::Result<Track> {
    let props = s.TryGetMediaPropertiesAsync()?.get()?;
    let title = props.Title()?.to_string();
    let artist = props.Artist()?.to_string();

    // Players often publish the new cover a moment after the new title, so
    // re-read it a few times after each change.
    let key = format!("{title}\u{1}{artist}");
    if key != cache.key {
        *cache = ArtCache {
            key,
            pixels: None,
            reads: 0,
        };
    }
    if cache.reads < 12 {
        if matches!(cache.reads, 1 | 3 | 7 | 11) {
            if let Ok(p) = artwork(&props) {
                cache.pixels = Some(Arc::new(p));
            }
        }
        cache.reads += 1;
    }

    let info = s.GetPlaybackInfo()?;
    let playing = info.PlaybackStatus()? == Status::Playing;
    let rate = info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    let can_seek = info
        .Controls()
        .and_then(|c| c.IsPlaybackPositionEnabled())
        .unwrap_or(false);
    let line = s.GetTimelineProperties()?;
    let start = line.StartTime()?.Duration;
    let duration = (line.EndTime()?.Duration - start).max(0) as f64 / TICKS;
    let mut position = (line.Position()?.Duration - start).max(0) as f64 / TICKS;
    let updated = line.LastUpdatedTime()?.UniversalTime;
    if playing && updated > 0 {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default();
        let now = (now.as_nanos() / 100) as i64 + UNIX_OFFSET;
        let age = (now - updated) as f64 / TICKS;
        if age > 0.0 && age < 86_400.0 {
            position += age * rate;
        }
    }
    // If the song changed while we were reading, the timeline may belong to the
    // other one, so throw this reading away and try again next time.
    let after = s.TryGetMediaPropertiesAsync()?.get()?;
    if after.Title()?.to_string() != title || after.Artist()?.to_string() != artist {
        return Err(windows::core::Error::from(windows::core::HRESULT(0x8000_000A_u32 as i32)));
    }
    Ok(Track {
        title,
        artist,
        playing,
        can_seek,
        duration,
        position,
        rate,
        at: Instant::now(),
        art: cache.pixels.clone(),
        app: s.SourceAppUserModelId()?.to_string(),
        video: false,
    })
}

fn artwork(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> windows::core::Result<Vec<u8>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.get()?;
    let decoder = BitmapDecoder::CreateAsync(&stream)?.get()?;
    let (w, h) = (decoder.PixelWidth()?.max(1), decoder.PixelHeight()?.max(1));
    // Scale so the short side fills the square, then crop the centre.
    let scale = ART as f64 / w.min(h) as f64;
    let (sw, sh) = (
        ((w as f64 * scale).round() as u32).max(ART as u32),
        ((h as f64 * scale).round() as u32).max(ART as u32),
    );
    let t = BitmapTransform::new()?;
    t.SetScaledWidth(sw)?;
    t.SetScaledHeight(sh)?;
    t.SetInterpolationMode(BitmapInterpolationMode::Fant)?;
    t.SetBounds(BitmapBounds {
        X: (sw - ART as u32) / 2,
        Y: (sh - ART as u32) / 2,
        Width: ART as u32,
        Height: ART as u32,
    })?;
    let data = decoder
        .GetPixelDataTransformedAsync(
            BitmapPixelFormat::Bgra8,
            BitmapAlphaMode::Premultiplied,
            &t,
            ExifOrientationMode::IgnoreExifOrientation,
            ColorManagementMode::DoNotColorManage,
        )?
        .get()?;
    Ok(data.DetachPixelData()?.to_vec())
}
