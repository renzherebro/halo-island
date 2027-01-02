//! Halo Island: a small "dynamic island" for Windows 10 and 11.
#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]

mod audio;
mod brightness;
mod cpu;
mod dimmer;
mod draw;
mod focus;
mod gpu;
mod install;
mod media;
mod launcher;
mod launcher_ui;
mod monitors;
mod notify;
mod notify_ui;
mod perf;
mod sampler;
mod select;
mod settings;
mod startup;
mod system;
mod ui;
mod update;

use draw::{sdf, wide, Canvas};
use settings::{Config, Goal};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ui::{Hit, Light, Notice, CANVAS_H, CANVAS_W};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;

const HOTKEY_UNDIM: i32 = 1;
const HOTKEY_LAUNCHER: i32 = 2;

#[derive(Clone, Copy, PartialEq)]
enum Mode {
    Hidden,
    Peek,
    Open,
}

#[derive(Clone, Copy)]
struct Spring {
    x: f32,
    v: f32,
}

impl Spring {
    fn new(x: f32) -> Spring {
        Spring { x, v: 0.0 }
    }
    /// Damped spring; returns true while still moving. `zeta` 1 means no overshoot.
    fn step(&mut self, target: f32, dt: f32, stiffness: f32, zeta: f32, rest: f32) -> bool {
        if self.x == target && self.v == 0.0 {
            return false;
        }
        let damping = 2.0 * stiffness.sqrt() * zeta;
        let steps = (dt / 0.004).ceil().max(1.0);
        let h = dt / steps;
        for _ in 0..steps as u32 {
            self.v += ((target - self.x) * stiffness - self.v * damping) * h;
            self.x += self.v * h;
        }
        if (target - self.x).abs() < rest && self.v.abs() < rest * 14.0 {
            self.x = target;
            self.v = 0.0;
        }
        true
    }
}

struct App {
    /// Filled by the update thread.
    update_found: Arc<Mutex<Option<update::Release>>>,
    update: Option<update::Release>,
    /// The current or last download attempt.
    download: Option<Arc<update::Job>>,
    /// Why the last install failed, until the update page can show it.
    update_error: Option<String>,
    /// Set once the app has run long enough to count as started.
    confirmed: bool,
    /// "Later" hides the update until the next launch.
    update_later: bool,
    update_announced: bool,
    /// A manual check in progress, and its outcome in words.
    checking: Option<update::CheckSlot>,
    check_status: String,
    notes_scroll: usize,
    hwnd: HWND,
    canvas: Canvas,
    origin: POINT,
    w: Spring,
    h: Spring,
    y: Spring,
    mode: Mode,
    hidden_for_fullscreen: bool,
    click_through: bool,
    interval: u32,
    start: Instant,
    last: Instant,
    second: Instant,
    polled: Instant,
    greet_until: Instant,
    hover_since: Option<Instant>,
    left_since: Instant,
    was_down: bool,
    cfg: Config,
    save_due: Option<Instant>,
    live: sampler::Live,
    sampler: sampler::Sampler,
    focus: focus::Focus,
    media: media::Media,
    apps: Vec<String>,
    bright: brightness::Brightness,
    levels: brightness::Levels,
    monitors: Vec<monitors::Monitor>,
    display: usize,
    dimmer: dimmer::Dimmer,
    fullscreen: Option<isize>,
    track: Option<media::Track>,
    old_art: Option<Arc<Vec<u8>>>,
    changed: Instant,
    set_volume: Option<(f32, Instant)>,
    notice: Option<(Notice, Instant)>,
    hover: Option<Hit>,
    drag: Option<Hit>,
    drag_seek: Option<f32>,
    page: usize,
    chosen_page: Option<usize>,
    slide: Spring,
    nav: Spring,
    volume_shown: Spring,
    light_shown: Spring,
    editing: Option<String>,
    surrogate: Option<u16>,
    wheel_rest: i32,
    startup_failed: Arc<AtomicBool>,
    reset_armed: Option<Instant>,
    perf: perf::Log,
    marked: (bool, bool, bool),
    signature: String,
    watcher: notify::Watcher,
    notes: notify_ui::Center,
    launcher: launcher::Launcher,
    launcher_focus: bool,
}

impl App {
    fn show_notice(&mut self, n: Notice, secs: f32) {
        // The open panel already shows these values.
        if self.mode != Mode::Open || n == Notice::FocusDone {
            self.notice = Some((n, Instant::now() + Duration::from_secs_f32(secs)));
        }
    }

    /// Island rectangle in logical canvas units.
    fn island(&self) -> (f32, f32, f32, f32) {
        ((CANVAS_W - self.w.x) / 2.0, self.y.x, self.w.x, self.h.x)
    }

    fn cursor(&self) -> (f32, f32) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        (
            (p.x - self.origin.x) as f32 / self.canvas.s,
            (p.y - self.origin.y) as f32 / self.canvas.s,
        )
    }

    fn changed_settings(&mut self) {
        self.save_due = Some(Instant::now() + Duration::from_millis(500));
        self.signature.clear();
    }

    fn save_now(&mut self) {
        self.save_due = None;
        // A failed save is retried instead of being lost.
        if settings::save(&self.cfg).is_err() {
            self.save_due = Some(Instant::now() + Duration::from_secs(10));
        }
    }

    fn device(&self) -> String {
        self.monitors
            .get(self.display)
            .map_or(String::new(), |m| m.device.clone())
    }

    fn light(&self) -> Light {
        let device = self.device();
        match self.levels.get(&device) {
            None => Light::Checking,
            Some(Some(p)) => Light::Hardware(*p),
            Some(None) if self.cfg.software_dimming => {
                Light::Software(*self.cfg.dim.get(&device).unwrap_or(&100) as i32)
            }
            Some(None) => Light::Unsupported,
        }
    }

    fn set_light(&mut self, fraction: f32) {
        let percent = (fraction.clamp(0.0, 1.0) * 100.0).round() as u8;
        let device = self.device();
        match self.light() {
            Light::Hardware(old) if old != percent as i32 => {
                self.bright.set(&device, percent as i32);
                self.levels.insert(device, Some(percent as i32));
            }
            Light::Software(old) if old != percent as i32 => {
                self.cfg.dim.insert(device, percent);
                self.changed_settings();
                self.dim();
            }
            _ => {}
        }
    }

    /// Brings the overlays in line with the settings.
    fn dim(&mut self) {
        let mut wanted = HashMap::new();
        if self.cfg.software_dimming {
            for m in &self.monitors {
                // Only displays confirmed to have no hardware control, and never over fullscreen apps.
                if self.levels.get(&m.device) == Some(&None) && self.fullscreen != Some(m.handle) {
                    if let Some(&p) = self.cfg.dim.get(&m.device) {
                        wanted.insert(m.device.clone(), p);
                    }
                }
            }
        }
        self.dimmer.apply(&self.monitors, &wanted);
        self.dimmer.restack(self.hwnd);
    }

    fn set_volume(&mut self, level: f32) {
        let level = level.clamp(0.0, 1.0);
        self.sampler.send(sampler::Command::Volume(level));
        let muted = level == 0.0 && self.live.volume.is_some_and(|v| v.1);
        self.live.volume = Some((level, muted));
        self.set_volume = Some((level, Instant::now()));
    }

    fn poll_notifications(&mut self) {
        self.watcher.enabled.store(self.cfg.notify_on, Ordering::Relaxed);
        let (new, status) = match self.watcher.inbox.lock() {
            Ok(mut i) => (std::mem::take(&mut i.items), i.status),
            Err(_) => return,
        };
        self.notes.status = if self.cfg.notify_on { status } else { "Turned off" };
        for item in new {
            let known = self.cfg.notify_apps.iter().find(|a| a.0 == item.app).map(|a| a.1);
            if known.is_none() {
                self.cfg.notify_apps.insert(0, (item.app.clone(), true));
                self.cfg.notify_apps.truncate(30);
                self.changed_settings();
            }
            if self.cfg.notify_on && known != Some(false) {
                self.notes.add(item);
            }
        }
        // One popup at a time; the rest wait their turn.
        if !matches!(self.notice, Some((Notice::Message, _))) {
            self.notes.popup = None;
            if self.mode == Mode::Open {
                self.notes.queue.clear(); // already listed in the panel
            } else if self.notice.is_none() {
                if let Some(item) = self.notes.queue.pop_front() {
                    self.notes.popup = Some((item, Instant::now()));
                    self.show_notice(Notice::Message, self.cfg.notify_secs as f32);
                }
            }
        }
        if !self.cfg.notify_history && self.mode != Mode::Open && self.notes.popup.is_none() && self.notes.queue.is_empty() {
            self.notes.items.clear();
            self.notes.index = 0;
        }
    }

    fn note_press(&mut self, button: u8) {
        let n = self.notes.items.len();
        match button {
            0 => self.notes.index = self.notes.index.saturating_sub(1),
            1 => self.notes.index = (self.notes.index + 1).min(n.saturating_sub(1)),
            2 => {
                if let Some(item) = self.notes.items.get(self.notes.index).filter(|i| !i.aumid.is_empty()) {
                    // Opens the sending app; Windows does not let others trigger the toast itself.
                    let target = windows::core::HSTRING::from(format!("shell:AppsFolder\\{}", item.aumid));
                    self.open_url(PCWSTR(target.as_ptr()));
                }
            }
            3 if n > 0 => {
                let item = self.notes.items.remove(self.notes.index);
                self.watcher.remove(item.id);
                self.notes.index = self.notes.index.min(n.saturating_sub(2));
            }
            4 => {
                // Clears the island's list only, not the Windows Action Center.
                self.notes.items.clear();
                self.notes.queue.clear();
                self.notes.index = 0;
            }
            _ => {}
        }
        self.notes.rev += 1;
    }

    fn poll(&mut self) {
        self.poll_notifications();
        let now = Instant::now();
        let playing = self.media.playing();
        self.apps = playing.apps;
        let track = playing.track;
        let key =
            |t: &Option<media::Track>| t.as_ref().map(|t| (t.title.clone(), t.artist.clone()));
        if key(&track) != key(&self.track) {
            self.old_art = self.track.as_ref().and_then(|t| t.art.clone());
            self.changed = now;
            if track.as_ref().is_some_and(|t| t.playing && !t.video) {
                self.show_notice(Notice::Track, 3.0);
            }
        }
        self.track = track;
        if self.track.is_some() && !self.marked.1 {
            self.marked.1 = true;
            self.perf.mark("First media information");
        }

        let answer = self.checking.as_ref().and_then(|s| s.lock().ok().and_then(|mut s| s.take()));
        if let Some(result) = answer {
            self.checking = None;
            self.check_status = match result {
                Ok(None) => "Halo Island is up to date.".into(),
                Ok(Some(r)) => {
                    let text = format!("Version {} is available. Press Update above.", r.version);
                    // A download in progress keeps the release it started with.
                    if self.download.is_none() {
                        self.update = Some(r);
                    }
                    self.update_later = false;
                    self.update_announced = true;
                    text
                }
                Err(why) => update::explain(&why).to_string(),
            };
        }
        if self.update.is_none() {
            self.update = self.update_found.lock().ok().and_then(|u| u.clone());
        }
        if self.update.is_some() {
            if let Some(why) = self.update_error.take() {
                self.download = Some(update::Job::failed(why));
            }
        }
        // Wait for a moment when the popup can actually be seen.
        let visible = self.mode != Mode::Open && !self.hidden_for_fullscreen;
        if self.update.is_some() && !self.update_announced && !self.update_later && visible {
            self.update_announced = true;
            self.show_notice(Notice::Update, 8.0);
        }

        let old_light = self.light();
        self.levels = self.bright.levels();
        if let (Light::Hardware(a), Light::Hardware(b)) = (old_light, self.light()) {
            if a != b && self.drag.is_none() {
                self.show_notice(Notice::Brightness, 1.8);
            }
        }
        self.dim();
    }

    /// Volume and statistics arrive from their own thread.
    fn receive(&mut self) {
        let mut live = self.sampler.live();
        // Keep showing what the user just chose until the device reports it.
        if self
            .set_volume
            .is_some_and(|v| v.1.elapsed() < Duration::from_millis(600))
        {
            live.volume = self.live.volume;
        } else if let (Some(a), Some(b)) = (self.live.volume, live.volume) {
            if (a.0 - b.0).abs() > 0.004 || a.1 != b.1 {
                self.show_notice(Notice::Volume, 1.8);
            }
        }
        if live.stats.samples == 0 {
            live.stats.time = self.live.stats.time;
        } else {
            if let (Some((_, false)), Some((_, true))) =
                (self.live.stats.battery, live.stats.battery)
            {
                self.show_notice(Notice::Charging, 3.0);
            }
            if !self.marked.2 {
                self.marked.2 = true;
                self.perf.mark("First PC statistics");
            }
        }
        self.live = live;
    }

    /// Once the download is checked, hands over to the updater and quits.
    fn install_update(&mut self) -> bool {
        if !self.download.as_ref().is_some_and(|j| j.state() == update::State::Done) {
            return false;
        }
        let Some(file) = self.update.as_ref().and_then(|r| r.download.as_ref()) else {
            return false;
        };
        match install::launch(&file.sha256) {
            Ok(()) => {
                self.download = None;
                self.shut_down();
                unsafe { PostQuitMessage(0) };
                true
            }
            Err(why) => {
                self.download = Some(update::Job::failed(why));
                false
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        if !self.marked.0 {
            self.marked.0 = true;
            self.perf.mark("Interactive (first input check)");
        }

        if !self.confirmed && now.duration_since(self.start) >= Duration::from_secs(3) {
            self.confirmed = true;
            install::started();
        }
        if self.install_update() {
            return;
        }
        self.receive();
        if now.duration_since(self.polled) >= Duration::from_millis(150) {
            self.polled = now;
            self.poll();
        }
        if now.duration_since(self.second) >= Duration::from_secs(1) {
            self.second = now;
            self.every_second();
        }
        if self.save_due.is_some_and(|t| now >= t) && self.drag.is_none() {
            self.save_now();
        }
        if self.focus.finished() {
            self.show_notice(Notice::FocusDone, 6.0);
            unsafe {
                let _ = MessageBeep(MB_ICONASTERISK);
            }
        }
        if self.notice.is_some_and(|n| now >= n.1) {
            self.notice = None;
        }
        let dimming = self.dimmer.step(dt);
        if self.hidden_for_fullscreen {
            self.sampler.send_fast(false);
            self.set_interval(if dimming { 15 } else { 200 });
            return;
        }

        self.sync_launcher_focus();

        // Pointer logic.
        let (mx, my) = self.cursor();
        let (ix, iy, iw, ih) = self.island();
        let radius = (ih / 2.0).min(28.0);
        let over = sdf(mx, my, ix, iy.max(0.0), iw, ih + iy.min(0.0), radius) <= 0.0;
        // The popup stays while the pointer is on it.
        if over {
            if let Some((Notice::Message, until)) = self.notice.as_mut() {
                *until = now + Duration::from_secs(1);
            }
        }
        let near = (mx - CANVAS_W / 2.0).abs() <= 90.0 && (0.0..=9.0).contains(&my);
        let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        let pressed = down && !self.was_down;
        self.was_down = down;
        let dwell = Duration::from_millis([30, 80, 250][self.cfg.hover as usize]);

        match self.mode {
            Mode::Open => {
                // Only an outside click closes the panel.
                if pressed && !over && self.drag.is_none() {
                    self.close();
                }
            }
            _ => {
                if over || near {
                    self.left_since = now;
                    // A held button means something is being dragged to the top edge.
                    if down && !over {
                        self.hover_since = None;
                    } else {
                        let since = *self.hover_since.get_or_insert(now);
                        if now.duration_since(since) >= dwell {
                            self.mode = Mode::Peek;
                        }
                    }
                } else {
                    self.hover_since = None;
                    if now < self.greet_until {
                        self.mode = Mode::Peek;
                    } else if now.duration_since(self.left_since) >= Duration::from_millis(300) {
                        self.mode = Mode::Hidden;
                    }
                }
            }
        }

        // Let clicks pass through everything except the island itself.
        let through = !(over || self.drag.is_some());
        if through != self.click_through {
            self.click_through = through;
            unsafe {
                let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                let ex = if through {
                    ex | WS_EX_TRANSPARENT.0
                } else {
                    ex & !WS_EX_TRANSPARENT.0
                };
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, ex as i32);
            }
        }
        self.hover = if self.mode == Mode::Open && over {
            self.hit(mx, my)
        } else {
            None
        };

        let (tw, th, ty) = match self.mode {
            Mode::Open => (ui::OPEN_W * self.zoom(), ui::OPEN_H * self.zoom(), 8.0),
            Mode::Peek | Mode::Hidden if matches!(self.notice, Some((Notice::Message, _))) => (360.0, 52.0, 8.0),
            Mode::Peek => (340.0, 44.0, 8.0),
            Mode::Hidden if self.notice.is_some() => (320.0, 44.0, 8.0),
            // A running focus timer keeps a small indicator on screen.
            Mode::Hidden if self.focus.active() => (150.0, 28.0, 4.0),
            Mode::Hidden => (128.0, 30.0, -26.0),
        };
        let speed = [0.65f32, 1.0, 1.5][self.cfg.speed as usize];
        let k = 300.0 * speed * speed;
        let zeta = [1.0, 0.82, 0.62][self.cfg.bounce as usize];
        let volume = self.live.volume.map_or(0.0, |v| v.0);
        let light = self.light().percent().unwrap_or(0) as f32 / 100.0;
        let slot = ui::pages(&self.cfg)
            .iter()
            .position(|&p| p == self.page)
            .unwrap_or(0) as f32;
        // Sliders follow the pointer exactly while dragged and glide otherwise.
        if self.drag == Some(Hit::Volume) {
            self.volume_shown = Spring::new(volume);
        }
        if self.drag == Some(Hit::Bright) {
            self.light_shown = Spring::new(light);
        }
        let moving = self.w.step(tw, dt, k, zeta, 0.15)
            | self.h.step(th, dt, k, zeta, 0.15)
            | self.y.step(ty, dt, k, zeta, 0.15)
            | self.slide.step(0.0, dt, k, 0.9, 0.15)
            | self.nav.step(slot, dt, k * 1.3, zeta, 0.002)
            | self.volume_shown.step(volume, dt, k * 1.5, 1.0, 0.002)
            | self.light_shown.step(light, dt, k * 1.5, 1.0, 0.002);

        let fading = now.duration_since(self.changed) < Duration::from_millis(400);
        let visible = self.mode != Mode::Hidden || self.notice.is_some();
        let music = visible && self.track.as_ref().is_some_and(|t| t.playing);
        self.sampler.send_fast(music);
        let animating = moving || fading || music || self.editing.is_some();
        let signature = format!(
            "{:?}{} {} {:?} {} {} {} {} {:?} {:?} {:?} {} {:?} {:?} {:?} {} {:?}",
            self.mode as u8,
            self.live.stats.time.wMinute,
            self.live.stats.time.wHour,
            self.live.stats.battery,
            self.live.stats.samples,
            self.focus.label(),
            self.focus.active() as u8 + self.focus.running() as u8,
            self.page,
            self.live.volume,
            self.light().percent(),
            self.hover,
            self.notice.map_or(0, |n| n.0 as u8 + 1),
            self.track.as_ref().map(|t| (
                &t.title,
                &t.artist,
                t.playing,
                t.position() as u64,
                t.duration as u64,
                t.art.is_some(),
                &t.app
            )),
            self.drag_seek,
            (
                self.focus.minutes,
                self.display,
                self.monitors.len(),
                self.reset_armed.is_some(),
                self.startup_failed.load(Ordering::Relaxed)
            ),
            self.cfg.panel_size,
            (
                self.update.is_some(),
                self.update_later,
                (self.notes_scroll, &self.check_status, self.cfg.auto_update, update::last_error()),
                self.download.as_ref().map(|j| (j.state(), update::percent(j.received(), j.total)))
            ),
        );
        let signature = format!("{signature} {:?}", self.notes.stamp());
        let signature = format!(
            "{signature} {:?} {:?} {:?} {}",
            self.launcher.stamp(),
            self.cfg.launcher_pins,
            self.cfg.launcher_recent,
            self.cfg.launcher_hotkey
        );
        if animating || signature != self.signature {
            self.signature = signature;
            self.render();
        }
        // Full frame rate only when something moves or the pointer is close.
        // Equaliser-only frames run at about 30 fps to save CPU.
        self.set_interval(
            if moving || fading || dimming || self.drag.is_some() || my < 60.0 {
                15
            } else if visible {
                33
            } else {
                50
            },
        );
    }

    fn every_second(&mut self) {
        let mut time = self.live.stats.time;
        if self.live.stats.samples == 0 {
            time = unsafe { GetLocalTime() };
            self.live.stats.time = time;
        }
        let today = time.wYear as u32 * 10_000 + time.wMonth as u32 * 100 + time.wDay as u32;
        if self.cfg.roll_day(today) {
            self.changed_settings();
        }
        if self
            .reset_armed
            .is_some_and(|t| t.elapsed() > Duration::from_secs(3))
        {
            self.reset_armed = None;
        }

        let on = system::fullscreen_on(self.hwnd);
        if on != self.fullscreen {
            self.fullscreen = on;
            self.dim();
        }
        let primary = self.monitors.iter().find(|m| m.primary).map(|m| m.handle);
        let hide = on.is_some() && on == primary && self.editing.is_none();
        if hide != self.hidden_for_fullscreen {
            self.hidden_for_fullscreen = hide;
            self.close();
            self.mode = Mode::Hidden;
            self.signature.clear();
            unsafe {
                let _ = ShowWindow(self.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE });
            }
        }
        unsafe {
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
        self.dimmer.restack(self.hwnd);
        self.perf.sample();
    }

    fn set_interval(&mut self, ms: u32) {
        if ms != self.interval {
            self.interval = ms;
            unsafe {
                SetTimer(self.hwnd, 1, ms, None);
            }
        }
    }

    fn render(&mut self) {
        let (ix, iy, iw, ih) = self.island();
        let radius = (ih / 2.0).min(28.0);
        let light = self.light();
        let zoom = self.zoom();
        let c = &mut self.canvas;
        c.clear();
        c.theme = ui::colours(&self.cfg);
        // The idle sliver does not glow.
        let glow = if iy < 0.0 {
            0.0
        } else {
            [0.0, 0.09, 0.18, 0.3][self.cfg.glow as usize]
        };
        c.panel(ix, iy, iw, ih, radius, glow);
        let shown_status = match self.check_status.as_str() {
            "" if !update::last_error().is_empty() => update::last_error(),
            "" if self.cfg.auto_update => "Automatic checks are on.".into(),
            "" => "Automatic checks are off.".into(),
            s => s.into(),
        };
        let v = ui::View {
            launcher: &self.launcher,
            notes: &self.notes,
            cfg: &self.cfg,
            stats: &self.live.stats,
            focus: &self.focus,
            track: self.track.as_ref(),
            old_art: self.old_art.as_ref(),
            fade: (self.changed.elapsed().as_secs_f32() / 0.35).min(1.0),
            volume: self.live.volume,
            volume_shown: self.volume_shown.x,
            light,
            light_shown: self.light_shown.x,
            display: (self.display, self.monitors.len()),
            peak: self.live.peak,
            notice: self.notice.map(|n| n.0),
            page: self.page,
            update: self.update.as_ref().filter(|_| !self.update_later),
            check_status: &shown_status,
            notes_scroll: self.notes_scroll,
            download: self.download.as_ref().map(|j| (j.state(), j.received(), j.total)),
            nav: self.nav.x,
            editing: self.editing.as_deref(),
            startup_failed: self.startup_failed.load(Ordering::Relaxed),
            reset_armed: self.reset_armed.is_some(),
            hover: self.hover,
            drag_seek: self.drag_seek,
            clock: self.start.elapsed().as_secs_f32(),
        };
        // Content fades with the shape so nothing pops or spills outside it.
        let open = ((ih - (ui::OPEN_H * zoom - 70.0)) / 65.0).clamp(0.0, 1.0);
        let small =
            (1.0 - (ih - 46.0) / 40.0).clamp(0.0, 1.0) * ((iy + 8.0) / 14.0).clamp(0.0, 1.0);
        if open > 0.0 {
            c.set_zoom(zoom);
            let x = (CANVAS_W - ui::OPEN_W) / 2.0;
            ui::expanded(c, &v, x, iy / zoom, self.slide.x, open);
            c.set_zoom(1.0);
        }
        if small > 0.0 {
            if self.mode == Mode::Hidden && self.notice.is_none() && self.focus.active() {
                c.text(
                    &self.focus.label(),
                    ix,
                    iy,
                    iw,
                    ih,
                    draw::Font::Body,
                    draw::Align::Center,
                    c.theme[0],
                    small,
                );
            } else {
                ui::compact(c, &v, ix, iy, iw, ih, small);
            }
        }
        if self.focus.active() && self.mode != Mode::Open {
            c.halo(ix, iy, iw, ih, radius, self.focus.fraction(), 1.0);
        } else if iy < 0.0 {
            // The subtle idle indication on the hidden sliver.
            c.gradient(CANVAS_W / 2.0 - 22.0, iy + ih - 3.0, 44.0, 2.0, 0.8);
        }

        let size = SIZE { cx: c.w, cy: c.h };
        let zero = POINT::default();
        let blend = BLENDFUNCTION {
            BlendOp: 0,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 1,
        };
        unsafe {
            let screen = GetDC(None);
            let _ = UpdateLayeredWindow(
                self.hwnd,
                screen,
                Some(&self.origin),
                Some(&size),
                c.dc(),
                Some(&zero),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
            ReleaseDC(None, screen);
        }
    }

    /// Scale of the open panel.
    fn zoom(&self) -> f32 {
        settings::PANEL_SIZES[self.cfg.panel_size].1
    }

    /// Canvas x to panel x, undoing the panel size.
    fn local_x(&self, mx: f32) -> f32 {
        (mx - CANVAS_W / 2.0) / self.zoom() + ui::OPEN_W / 2.0
    }

    fn hit(&self, mx: f32, my: f32) -> Option<Hit> {
        if self.mode != Mode::Open || self.h.x < ui::OPEN_H * self.zoom() - 40.0 {
            return None;
        }
        let (x, y) = (self.local_x(mx), (my - self.y.x) / self.zoom());
        ui::controls(self.page, &self.cfg, self.monitors.len())
            .into_iter()
            .find(|(_, r)| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3])
            .map(|c| c.0)
    }

    fn drag_to(&mut self, mx: f32) {
        let Some(hit) = self.drag else { return };
        let Some((_, r)) = ui::controls(self.page, &self.cfg, self.monitors.len())
            .into_iter()
            .find(|c| c.0 == hit)
        else {
            return;
        };
        let f = ((self.local_x(mx) - r[0]) / r[2]).clamp(0.0, 1.0);
        match hit {
            Hit::Volume => self.set_volume(f),
            Hit::Bright => self.set_light(f),
            Hit::Seek => self.drag_seek = Some(f),
            _ => {}
        }
    }

    fn go(&mut self, page: usize, from_right: bool) {
        if page == self.page {
            return;
        }
        self.commit_goal();
        self.page = page;
        if page != ui::TIME && page != ui::UPDATE && page != ui::UPDATES && page < ui::NOTIFY {
            self.chosen_page = Some(page);
        }
        self.slide = Spring::new(if from_right { 60.0 } else { -60.0 });
    }

    fn open(&mut self) {
        self.mode = Mode::Open;
        self.notice = None;
        self.greet_until = Instant::now();
        let automatic = if self.track.as_ref().is_some_and(|t| t.playing) {
            ui::MUSIC
        } else {
            match self.cfg.default_page {
                0 | 2 => ui::FOCUS,
                p => p - 1,
            }
        };
        self.page = self.chosen_page.unwrap_or(automatic);
        if !ui::pages(&self.cfg).contains(&self.page) {
            self.page = ui::FOCUS;
        }
        let slot = ui::pages(&self.cfg)
            .iter()
            .position(|&p| p == self.page)
            .unwrap_or(0);
        self.nav = Spring::new(slot as f32);
    }

    fn close(&mut self) {
        self.commit_goal();
        self.reset_armed = None;
        if self.mode == Mode::Open {
            self.mode = Mode::Hidden;
        }
    }

    /// Typing needs keyboard focus, so the window accepts it only while a goal is edited.
    fn edit_goal(&mut self) {
        self.editing = Some(String::new());
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex & !WS_EX_NOACTIVATE.0) as i32);
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(self.hwnd);
        }
    }

    fn end_editing(&mut self) -> Option<String> {
        let text = self.editing.take()?;
        self.surrogate = None;
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE.0) as i32);
        }
        self.signature.clear();
        Some(text)
    }

    fn commit_goal(&mut self) {
        let Some(text) = self.end_editing() else {
            return;
        };
        let text = text.trim();
        if !text.is_empty() && self.cfg.goals.len() < settings::MAX_GOALS {
            self.cfg.goals.push(Goal {
                text: text.into(),
                done: false,
            });
            self.changed_settings();
        }
    }

    /// The island takes the keyboard only while the launcher is showing.
    fn sync_launcher_focus(&mut self) {
        let want = self.mode == Mode::Open && self.page == ui::LAUNCHER;
        if want == self.launcher_focus {
            return;
        }
        self.launcher_focus = want;
        self.launcher.reset();
        unsafe {
            let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
            if want {
                self.launcher.refresh();
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex & !WS_EX_NOACTIVATE.0) as i32);
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(self.hwnd);
            } else {
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, (ex | WS_EX_NOACTIVATE.0) as i32);
            }
        }
    }

    fn run_app(&mut self, index: usize) {
        let Some(app) = self.launcher.results(&self.cfg).into_iter().nth(index) else {
            return;
        };
        if !launcher::launch(&app.path) {
            self.launcher.message = "Could not open that app".into();
            return;
        }
        let recent = &mut self.cfg.launcher_recent;
        recent.retain(|p| p != &app.path);
        recent.insert(0, app.path);
        recent.truncate(8);
        self.changed_settings();
        self.close();
    }

    fn key(&mut self, vk: u32) {
        if !self.launcher_focus {
            return;
        }
        if vk == 0x26 || vk == 0x28 {
            let count = self.launcher.results(&self.cfg).len();
            self.launcher.step(vk == 0x28, count);
        }
    }

    fn register_launcher_hotkey(&mut self) {
        unsafe {
            let _ = UnregisterHotKey(self.hwnd, HOTKEY_LAUNCHER);
            let (mods, key) = match self.cfg.launcher_hotkey {
                1 => (MOD_CONTROL | MOD_ALT, 0x20),
                2 => (MOD_CONTROL | MOD_SHIFT, 0x20),
                3 => (MOD_ALT | MOD_SHIFT, 'A' as u32),
                _ => return,
            };
            if RegisterHotKey(self.hwnd, HOTKEY_LAUNCHER, mods | MOD_NOREPEAT, key).is_err() {
                self.launcher.message = "Shortcut already in use".into();
            }
        }
    }

    fn hotkey_launcher(&mut self) {
        if self.hidden_for_fullscreen {
            return;
        }
        if self.mode == Mode::Open && self.page == ui::LAUNCHER {
            self.close();
            return;
        }
        if self.mode != Mode::Open {
            self.open();
        }
        self.go(ui::LAUNCHER, true);
    }

    fn typed(&mut self, unit: u16) {
        if self.launcher_focus {
            match unit {
                13 => self.run_app(self.launcher.selected),
                27 => self.close(),
                8 => {
                    self.launcher.query.pop();
                }
                0..=31 => return,
                0xD800..=0xDFFF => return,
                _ if self.launcher.query.chars().count() < 40 => {
                    self.launcher.query.push_str(&String::from_utf16_lossy(&[unit]));
                }
                _ => return,
            }
            if unit != 13 {
                self.launcher.selected = 0;
                self.launcher.message.clear();
            }
            return;
        }
        if self.editing.is_none() {
            return;
        }
        match unit {
            13 => self.commit_goal(),
            27 => {
                self.end_editing();
            }
            8 => {
                if let Some(t) = &mut self.editing {
                    t.pop();
                }
            }
            0..=31 => {}
            // Characters outside the basic plane arrive in two halves.
            0xD800..=0xDBFF => self.surrogate = Some(unit),
            _ => {
                let units: Vec<u16> = self.surrogate.take().into_iter().chain([unit]).collect();
                if let Some(t) = &mut self.editing {
                    if t.chars().count() < 60 {
                        t.push_str(&String::from_utf16_lossy(&units));
                    }
                }
            }
        }
    }

    fn next_source(&mut self) {
        let next = if self.cfg.music_app.is_empty() {
            self.apps.first().cloned()
        } else {
            self.apps
                .iter()
                .position(|a| *a == self.cfg.music_app)
                .and_then(|i| self.apps.get(i + 1).cloned())
        };
        self.cfg.music_app = next.unwrap_or_default();
        self.media
            .send(media::Command::Prefer(self.cfg.music_app.clone()));
        self.changed_settings();
    }

    fn apply_startup(&mut self) {
        let (wanted, failed) = (self.cfg.start_with_windows, self.startup_failed.clone());
        std::thread::spawn(move || {
            failed.store(startup::apply(wanted).is_err(), Ordering::Relaxed)
        });
    }

    fn change_setting(&mut self, i: usize) {
        let themes = ui::THEMES.len();
        let colours = ui::PALETTE.len();
        let c = &mut self.cfg;
        match i {
            0 => c.theme = (c.theme + 1) % (themes + 1),
            1 => {
                c.primary = (c.primary + 1) % colours;
                c.theme = themes;
            }
            2 => {
                c.secondary = (c.secondary + 1) % colours;
                c.theme = themes;
            }
            3 => c.solid = !c.solid,
            4 => c.glow = (c.glow + 1) % 4,
            5 => c.speed = (c.speed + 1) % 3,
            6 => c.bounce = (c.bounce + 1) % 3,
            7 => c.hover = (c.hover + 1) % 3,
            8 => {
                c.default_page = (c.default_page + 1) % 5;
                self.chosen_page = None;
            }
            9 => return self.next_source(),
            10 => {
                c.start_with_windows = !c.start_with_windows;
                self.apply_startup();
            }
            11 => c.show_battery = !c.show_battery,
            12 => c.show_stats = !c.show_stats,
            13 => {
                c.software_dimming = !c.software_dimming;
                self.dim();
            }
            14 => c.panel_size = (c.panel_size + 1) % settings::PANEL_SIZES.len(),
            16 => {
                self.check_for_updates();
                return self.go(ui::UPDATES, true);
            }
            17 => c.auto_update = !c.auto_update,
            18 => return self.go(ui::NOTIFY_SET, true),
            19 => return self.go(ui::NOTIFY, true),
            _ => {
                if self.reset_armed.take().is_none() {
                    self.reset_armed = Some(Instant::now());
                    return;
                }
                // Goals are the user's own data and survive a settings reset.
                let (goals, goals_day) = (std::mem::take(&mut self.cfg.goals), self.cfg.goals_day);
                self.cfg = Config {
                    goals,
                    goals_day,
                    ..Default::default()
                };
                self.media.send(media::Command::Prefer(String::new()));
                self.apply_startup();
                self.dim();
            }
        }
        self.changed_settings();
    }

    fn check_for_updates(&mut self) {
        if self.checking.is_none() {
            self.check_status = "Checking…".into();
            self.notes_scroll = 0;
            self.checking = Some(update::check_now());
        }
    }

    fn open_url(&mut self, target: PCWSTR) {
        self.close();
        self.mode = Mode::Hidden;
        unsafe {
            ShellExecuteW(None, w!("open"), target, None, None, SW_SHOWNORMAL);
        }
    }

    fn press(&mut self) {
        let (mx, my) = self.cursor();
        if self.mode != Mode::Open {
            // Clicking the update popup goes straight to the details.
            let update = matches!(self.notice, Some((Notice::Update, _)));
            let message = matches!(self.notice, Some((Notice::Message, _)));
            self.open();
            if message {
                let id = self.notes.popup.as_ref().map(|p| p.0.id);
                self.notes.index = self.notes.items.iter().position(|i| Some(i.id) == id).unwrap_or(0);
                self.page = ui::NOTIFY;
            }
            if update {
                // With no release to show, this is a failed install: show why.
                self.page = if self.update.is_some() { ui::UPDATE } else { ui::UPDATES };
            }
            return;
        }
        let Some(hit) = self.hit(mx, my) else { return };
        if hit != Hit::GoalAdd {
            self.commit_goal();
        }
        match hit {
            Hit::Volume | Hit::Bright => self.drag = Some(hit),
            Hit::Seek
                if self
                    .track
                    .as_ref()
                    .is_some_and(|t| t.can_seek && t.duration > 0.0) =>
            {
                self.drag = Some(hit)
            }
            Hit::Seek => {}
            Hit::Prev => self.media.send(media::Command::Previous),
            Hit::Play | Hit::QuickPlay => self.media.send(media::Command::Toggle),
            Hit::Next | Hit::QuickNext => self.media.send(media::Command::Next),
            Hit::Source => self.next_source(),
            Hit::Mute => {
                if let Some((level, muted)) = self.live.volume {
                    self.sampler.send(sampler::Command::Mute(!muted));
                    self.live.volume = Some((level, !muted));
                    self.set_volume = Some((level, Instant::now()));
                }
            }
            Hit::Display => self.display = (self.display + 1) % self.monitors.len().max(1),
            Hit::Ring | Hit::Start => self.focus.toggle(),
            Hit::Stop => self.focus.stop(),
            Hit::Preset(m) => {
                self.focus.preset(m);
                self.cfg.focus_minutes = m;
                self.changed_settings();
            }
            Hit::GoalToggle(i) => {
                if let Some(g) = self.cfg.goals.get_mut(i) {
                    g.done = !g.done;
                    self.changed_settings();
                }
            }
            Hit::GoalRemove(i) => {
                if i < self.cfg.goals.len() {
                    self.cfg.goals.remove(i);
                    self.changed_settings();
                }
            }
            Hit::GoalAdd => {
                if self.editing.is_none() {
                    self.edit_goal();
                }
            }
            Hit::Lock => {
                self.close();
                unsafe {
                    let _ = LockWorkStation();
                }
            }
            Hit::Shot => self.open_url(w!("ms-screenclip:")),
            Hit::Studio => self.go(ui::SETTINGS, true),
            Hit::Nav(p) => self.go(p, p > self.page),
            Hit::CheckNow => self.check_for_updates(),
            Hit::App(i) => self.run_app(self.launcher.first() + i as usize),
            Hit::Pin(i) => {
                let index = self.launcher.first() + i as usize;
                if let Some(app) = self.launcher.results(&self.cfg).into_iter().nth(index) {
                    let pins = &mut self.cfg.launcher_pins;
                    match pins.iter().position(|p| p == &app.path) {
                        Some(at) => {
                            pins.remove(at);
                        }
                        None if pins.len() < 12 => pins.push(app.path),
                        None => self.launcher.message = "12 favourites at most".into(),
                    }
                    self.changed_settings();
                }
            }
            Hit::ClearRecent => {
                self.cfg.launcher_recent.clear();
                self.launcher.selected = 0;
                self.changed_settings();
            }
            Hit::Shortcut => {
                self.cfg.launcher_hotkey = (self.cfg.launcher_hotkey + 1) % 4;
                self.launcher.message.clear();
                self.register_launcher_hotkey();
                self.changed_settings();
            }
            Hit::Note(b) => self.note_press(b),
            Hit::NotifySet(0) => {
                self.cfg.notify_on = !self.cfg.notify_on;
                self.changed_settings();
            }
            Hit::NotifySet(1) => {
                let s = notify_ui::SECONDS;
                let next = s.iter().position(|&v| v == self.cfg.notify_secs).map_or(1, |i| (i + 1) % s.len());
                self.cfg.notify_secs = s[next];
                self.changed_settings();
            }
            Hit::NotifySet(2) => {
                self.cfg.notify_history = !self.cfg.notify_history;
                self.changed_settings();
            }
            Hit::NotifySet(_) => self.go(ui::NOTIFY, true),
            Hit::NotifyApp(i) => {
                if let Some(app) = self.cfg.notify_apps.get_mut(i as usize) {
                    app.1 = !app.1;
                    self.changed_settings();
                }
            }
            Hit::UpdateBadge => {
                if self.update.is_some() && !self.update_later {
                    self.go(ui::UPDATE, true);
                }
            }
            // Download, check, install and restart: no further clicks.
            Hit::UpdateNow => {
                let file = self.update.as_ref().and_then(|r| r.download.clone());
                match (file, self.download.as_ref().map(|j| j.state())) {
                    (_, Some(update::State::Running | update::State::Done)) => {}
                    (Some(file), _) => self.download = Some(update::start_download(file)),
                    (None, _) => {
                        let why = "No verified file yet. Restart to check again.";
                        self.download = Some(update::Job::failed(why.into()));
                    }
                }
            }
            // "Cancel" while downloading, otherwise "Later".
            Hit::UpdateLater => {
                if self.download.as_ref().is_some_and(|j| j.state() == update::State::Running) {
                    if let Some(job) = self.download.take() {
                        job.cancel();
                    }
                    return;
                }
                self.update_later = true;
                self.go(self.chosen_page.unwrap_or(ui::FOCUS), false);
            }
            Hit::Header => {
                let target = if self.page == ui::TIME {
                    self.chosen_page.unwrap_or(ui::FOCUS)
                } else {
                    ui::TIME
                };
                self.go(target, true);
            }
            Hit::Setting(i) => self.change_setting(i),
        }
        if self.drag.is_some() {
            unsafe {
                SetCapture(self.hwnd);
            }
            self.drag_to(mx);
        }
    }

    fn release(&mut self) {
        if let (Some(f), Some(t)) = (self.drag_seek.take(), self.track.as_ref()) {
            self.media.send(media::Command::Seek(f as f64 * t.duration));
        }
        self.drag = None;
    }

    fn wheel(&mut self, delta: i32) {
        // Touchpads send many small steps; act once per full notch.
        self.wheel_rest += delta;
        let notches = self.wheel_rest / 120;
        if notches == 0 {
            return;
        }
        self.wheel_rest -= notches * 120;
        // On the update page the wheel reads the release notes.
        if self.mode == Mode::Open && self.page == ui::UPDATE {
            let lines = self.update.as_ref().map_or(0, |r| update::note_lines(&r.notes, 78, 200).len());
            let max = lines.saturating_sub(5) as i32;
            self.notes_scroll = (self.notes_scroll as i32 - notches).clamp(0, max) as usize;
            return;
        }
        if self.mode == Mode::Open && self.page == ui::LAUNCHER {
            self.key(if notches > 0 { 0x26 } else { 0x28 });
            return;
        }
        if self.mode == Mode::Open && self.page == ui::NOTIFY {
            self.note_press(if notches > 0 { 0 } else { 1 });
            return;
        }
        let d = notches.signum();
        let (mx, _) = self.cursor();
        let in_goals = self.page == ui::FOCUS && self.local_x(mx) > 262.0;
        match self.hover {
            Some(Hit::Ring | Hit::Preset(_) | Hit::Start | Hit::Stop) => {
                self.focus.adjust(d);
                self.cfg.focus_minutes = self.focus.minutes;
                self.changed_settings();
            }
            Some(Hit::Bright) => {
                if let Some(p) = self.light().percent() {
                    self.set_light((p + d * 5) as f32 / 100.0);
                }
            }
            Some(Hit::Volume | Hit::Mute) => {
                if let Some((l, _)) = self.live.volume {
                    self.set_volume(l + d as f32 * 0.02);
                }
            }
            _ if self.mode == Mode::Open
                && self.drag.is_none()
                && !in_goals
                && self.slide.x.abs() < 8.0 =>
            {
                let order = ui::pages(&self.cfg);
                let at = order.iter().position(|&p| p == self.page).unwrap_or(0);
                let next = order[(at as i32 - d).rem_euclid(order.len() as i32) as usize];
                self.go(next, d < 0);
            }
            _ => {}
        }
    }

    fn displays_changed(&mut self) {
        let (s, origin) = placement();
        self.canvas = Canvas::new(CANVAS_W, CANVAS_H, s);
        self.origin = origin;
        let list = monitors::list();
        if list != self.monitors {
            self.monitors = list;
            self.display = 0;
            self.levels.clear();
            self.bright.displays_changed(self.monitors.clone());
            self.dim();
        }
        self.signature.clear();
    }

    fn undim(&mut self) {
        self.cfg.dim.clear();
        self.dimmer.clear();
        self.changed_settings();
    }

    fn shut_down(&mut self) {
        self.commit_goal();
        self.dimmer.clear();
        self.save_now();
        self.perf.save();
    }
}

impl sampler::Sampler {
    fn send_fast(&self, on: bool) {
        static LAST: AtomicBool = AtomicBool::new(false);
        if LAST.swap(on, Ordering::Relaxed) != on {
            self.send(sampler::Command::Fast(on));
        }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

// try_borrow_mut: Windows can call back into wndproc while we are already inside it.
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| {
        if let Ok(mut a) = a.try_borrow_mut() {
            if let Some(app) = a.as_mut() {
                f(app)
            }
        }
    });
}

/// Scale and window position for the primary monitor.
fn placement() -> (f32, POINT) {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        let w = (CANVAS_W * s).ceil() as i32;
        (
            s,
            POINT {
                x: (GetSystemMetrics(SM_CXSCREEN) - w) / 2,
                y: 0,
            },
        )
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => with_app(App::tick),
        WM_LBUTTONDOWN => with_app(App::press),
        WM_MOUSEMOVE => with_app(|a| {
            if a.drag.is_some() {
                let x = a.cursor().0;
                a.drag_to(x);
            }
        }),
        WM_LBUTTONUP => {
            with_app(App::release);
            let _ = ReleaseCapture();
        }
        WM_CAPTURECHANGED => with_app(App::release),
        WM_MOUSEWHEEL => with_app(|a| a.wheel((wp.0 >> 16) as u16 as i16 as i32)),
        WM_CHAR => with_app(|a| a.typed(wp.0 as u16)),
        WM_KILLFOCUS => with_app(App::commit_goal),
        WM_KEYDOWN => with_app(|a| a.key(wp.0 as u32)),
        WM_HOTKEY if wp.0 as i32 == HOTKEY_LAUNCHER => with_app(App::hotkey_launcher),
        WM_HOTKEY if wp.0 as i32 == HOTKEY_UNDIM => with_app(App::undim),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(App::displays_changed),
        WM_ENDSESSION => with_app(App::shut_down),
        WM_RBUTTONUP => {
            if let Ok(menu) = CreatePopupMenu() {
                let _ = AppendMenuW(menu, MF_STRING, 1, w!("Quit Halo Island"));
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = SetForegroundWindow(h);
                let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, h, None);
                let _ = DestroyMenu(menu);
                if chosen.0 == 1 {
                    with_app(App::shut_down);
                    PostQuitMessage(0);
                }
            }
        }
        WM_CLOSE => {
            with_app(App::shut_down);
            PostQuitMessage(0);
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

fn run() -> windows::core::Result<()> {
    unsafe {
        CreateMutexW(None, false, w!("HaloIslandSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let mut log = perf::Log::default();

        // Stage 1: settings, window, first picture. Nothing slow happens before this.
        let cfg = settings::load();
        let instance = GetModuleHandleW(None)?;
        let class = wide("HaloIsland");
        let class = PCWSTR(class.as_ptr());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let (s, origin) = placement();
        let canvas = Canvas::new(CANVAS_W, CANVAS_H, s);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class,
            w!("Halo Island"),
            WS_POPUP,
            origin.x,
            origin.y,
            canvas.w,
            canvas.h,
            None,
            None,
            instance,
            None,
        )?;

        // Stage 2: services, each on its own thread.
        let monitors = monitors::list();
        let media = media::Media::start(cfg.music_app.clone());
        let sampler = sampler::Sampler::start();
        let bright = brightness::Brightness::start(monitors.clone());

        let now = Instant::now();
        let mut live = sampler::Live::default();
        live.stats.time = GetLocalTime();
        let mut app = App {
            hwnd,
            canvas,
            origin,
            w: Spring::new(128.0),
            h: Spring::new(30.0),
            y: Spring::new(-26.0),
            mode: Mode::Peek,
            hidden_for_fullscreen: false,
            click_through: false,
            interval: 15,
            start: now,
            last: now,
            second: now,
            polled: now,
            greet_until: now + Duration::from_millis(2200),
            hover_since: None,
            left_since: now,
            was_down: false,
            focus: focus::Focus::new(cfg.focus_minutes),
            cfg,
            save_due: None,
            live,
            sampler,
            media,
            apps: Vec::new(),
            bright,
            levels: Default::default(),
            monitors,
            display: 0,
            dimmer: Default::default(),
            fullscreen: None,
            track: None,
            old_art: None,
            changed: now,
            set_volume: None,
            notice: None,
            hover: None,
            drag: None,
            drag_seek: None,
            page: ui::FOCUS,
            chosen_page: None,
            slide: Spring::new(0.0),
            nav: Spring::new(0.0),
            volume_shown: Spring::new(0.0),
            light_shown: Spring::new(0.0),
            editing: None,
            surrogate: None,
            wheel_rest: 0,
            startup_failed: Default::default(),
            reset_armed: None,
            perf: Default::default(),
            marked: (false, false, false),
            signature: String::new(),
            watcher: notify::Watcher::start(),
            notes: Default::default(),
            launcher: Default::default(),
            launcher_focus: false,
            update_found: Default::default(),
            update: None,
            download: None,
            update_error: install::take_error(),
            confirmed: false,
            update_later: false,
            update_announced: false,
            checking: None,
            check_status: String::new(),
            notes_scroll: 0,
        };
        // Already on screen and growing, so the first picture is visible.
        app.w = Spring::new(200.0);
        app.y = Spring::new(2.0);
        app.render();
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        log.mark("Island visible");
        app.perf = log;
        // Keeps the registry in step with the setting, and fixes the path if the folder moved.
        app.apply_startup();
        if app.cfg.auto_update {
            app.update_found = update::check_at_launch();
        }
        // A failed install is reported even when no check runs or it cannot connect.
        if let Some(why) = app.update_error.clone() {
            app.check_status = why;
            app.show_notice(Notice::Update, 10.0);
        }
        // Emergency "remove all dimming" shortcut: Ctrl+Alt+Shift+D.
        let _ = RegisterHotKey(
            hwnd,
            HOTKEY_UNDIM,
            MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
            'D' as u32,
        );
        app.register_launcher_hotkey();
        APP.with(|a| *a.borrow_mut() = Some(app));

        SetTimer(hwnd, 1, 15, None);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(())
}

fn main() {
    // Started as the updater: replace the program, then leave.
    if install::run_if_helper() {
        return;
    }
    if let Err(e) = run() {
        let text = wide(&format!("Halo Island could not start:\n{e}"));
        unsafe {
            MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Halo Island"), MB_ICONERROR);
        }
    }
}
