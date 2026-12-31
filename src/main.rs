//! Halo Island: a small "dynamic island" for Windows 10 and 11.
#![windows_subsystem = "windows"]
#![allow(clippy::too_many_arguments)]

mod audio;
mod brightness;
mod draw;
mod focus;
mod gpu;
mod media;
mod settings;
mod system;
mod ui;

use draw::{sdf, wide, Canvas};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ui::{Hit, Notice, CANVAS_H, CANVAS_W};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_APARTMENTTHREADED};
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, ReleaseCapture, SetCapture, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Copy, PartialEq)]
enum Mode { Hidden, Peek, Open }

#[derive(Clone, Copy)]
struct Spring { x: f32, v: f32 }

impl Spring {
    fn new(x: f32) -> Spring { Spring { x, v: 0.0 } }
    /// Damped spring; returns true while still moving.
    fn step(&mut self, target: f32, dt: f32) -> bool {
        if self.x == target && self.v == 0.0 { return false; }
        for _ in 0..4 {
            let h = dt / 4.0;
            self.v += ((target - self.x) * 300.0 - self.v * 29.0) * h;
            self.x += self.v * h;
        }
        if (target - self.x).abs() < 0.15 && self.v.abs() < 2.0 { self.x = target; self.v = 0.0; }
        true
    }
}

struct App {
    hwnd: HWND,
    canvas: Canvas,
    origin: POINT,
    w: Spring, h: Spring, y: Spring,
    mode: Mode,
    hidden_for_fullscreen: bool,
    click_through: bool,
    interval: u32,
    start: Instant, last: Instant, sampled: Instant, polled: Instant,
    hover_since: Option<Instant>,
    left_since: Instant,
    was_down: bool,
    stats: system::Stats,
    focus: focus::Focus,
    media: media::Media,
    bright: brightness::Brightness,
    track: Option<media::Track>,
    old_art: Option<Arc<Vec<u8>>>,
    changed: Instant,
    volume: Option<(f32, bool)>,
    brightness: Option<i32>,
    notice: Option<(Notice, Instant)>,
    hover: Option<Hit>,
    drag: Option<Hit>,
    page: usize,
    slide: Spring,
    theme: usize,
    drag_seek: Option<f32>,
    signature: String,
}

impl App {
    fn show_notice(&mut self, n: Notice, secs: f32) {
        // The open panel already shows these values.
        if self.mode != Mode::Open || n == Notice::FocusDone {
            self.notice = Some((n, Instant::now() + Duration::from_secs_f32(secs)));
        }
    }

    /// Island rectangle in logical canvas units.
    fn island(&self) -> (f32, f32, f32, f32) { ((CANVAS_W - self.w.x) / 2.0, self.y.x, self.w.x, self.h.x) }

    fn cursor(&self) -> (f32, f32) {
        let mut p = POINT::default();
        unsafe { let _ = GetCursorPos(&mut p); }
        ((p.x - self.origin.x) as f32 / self.canvas.s, (p.y - self.origin.y) as f32 / self.canvas.s)
    }

    fn poll(&mut self) {
        let now = Instant::now();
        let track = self.media.track();
        let key = |t: &Option<media::Track>| t.as_ref().map(|t| (t.title.clone(), t.artist.clone()));
        if key(&track) != key(&self.track) {
            self.old_art = self.track.as_ref().and_then(|t| t.art.clone());
            self.changed = now;
            if track.as_ref().is_some_and(|t| t.playing) { self.show_notice(Notice::Track, 3.0); }
        }
        self.track = track;

        let volume = audio::read();
        if let (Some(a), Some(b)) = (self.volume, volume) {
            if (a.0 - b.0).abs() > 0.004 || a.1 != b.1 { self.show_notice(Notice::Volume, 1.8); }
        }
        self.volume = volume;

        let brightness = self.bright.level();
        if let (Some(a), Some(b)) = (self.brightness, brightness) {
            if a != b { self.show_notice(Notice::Brightness, 1.8); }
        }
        self.brightness = brightness;
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;

        if now.duration_since(self.polled) >= Duration::from_millis(150) {
            self.polled = now;
            self.poll();
        }
        if now.duration_since(self.sampled) >= Duration::from_secs(1) {
            self.sampled = now;
            let was = self.stats.battery;
            self.stats.sample();
            if let (Some((_, false)), Some((_, true))) = (was, self.stats.battery) { self.show_notice(Notice::Charging, 3.0); }
            let hide = system::fullscreen_app(self.hwnd);
            if hide != self.hidden_for_fullscreen {
                self.hidden_for_fullscreen = hide;
                self.mode = Mode::Hidden;
                self.signature.clear();
                unsafe { let _ = ShowWindow(self.hwnd, if hide { SW_HIDE } else { SW_SHOWNOACTIVATE }); }
            }
            unsafe { let _ = SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); }
        }
        if self.focus.finished() {
            self.show_notice(Notice::FocusDone, 6.0);
            unsafe { let _ = MessageBeep(MB_ICONASTERISK); }
        }
        if self.notice.is_some_and(|n| now >= n.1) { self.notice = None; }
        if self.hidden_for_fullscreen { self.set_interval(200); return; }

        // Pointer logic.
        let (mx, my) = self.cursor();
        let (ix, iy, iw, ih) = self.island();
        let radius = (ih / 2.0).min(28.0);
        let over = sdf(mx, my, ix, iy.max(0.0), iw, ih + iy.min(0.0), radius) <= 0.0;
        let near = (mx - CANVAS_W / 2.0).abs() <= 90.0 && (0.0..=9.0).contains(&my);
        let down = unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) } < 0;
        let pressed = down && !self.was_down;
        self.was_down = down;

        match self.mode {
            Mode::Open => {
                // Only an outside click closes the panel.
                if pressed && !over && self.drag.is_none() { self.mode = Mode::Hidden; }
            }
            _ => {
                if over || near {
                    self.left_since = now;
                    let since = *self.hover_since.get_or_insert(now);
                    if now.duration_since(since) >= Duration::from_millis(80) { self.mode = Mode::Peek; }
                } else {
                    self.hover_since = None;
                    if now.duration_since(self.left_since) >= Duration::from_millis(300) { self.mode = Mode::Hidden; }
                }
            }
        }

        // Let clicks pass through everything except the island itself.
        let through = !(over || self.drag.is_some());
        if through != self.click_through {
            self.click_through = through;
            unsafe {
                let ex = GetWindowLongW(self.hwnd, GWL_EXSTYLE) as u32;
                let ex = if through { ex | WS_EX_TRANSPARENT.0 } else { ex & !WS_EX_TRANSPARENT.0 };
                SetWindowLongW(self.hwnd, GWL_EXSTYLE, ex as i32);
            }
        }
        self.hover = if self.mode == Mode::Open && over { self.hit(mx, my) } else { None };

        let (tw, th, ty) = match self.mode {
            Mode::Open => (ui::OPEN_W, ui::OPEN_H, 8.0),
            Mode::Peek => (340.0, 44.0, 8.0),
            Mode::Hidden if self.notice.is_some() => (320.0, 44.0, 8.0),
            // A running focus timer keeps a small indicator on screen.
            Mode::Hidden if self.focus.active() => (150.0, 28.0, 4.0),
            Mode::Hidden => (128.0, 30.0, -26.0),
        };
        let moving = self.w.step(tw, dt) | self.h.step(th, dt) | self.y.step(ty, dt) | self.slide.step(0.0, dt);

        let fading = now.duration_since(self.changed) < Duration::from_millis(400);
        let visible = self.mode != Mode::Hidden || self.notice.is_some();
        let animating = moving || fading || (visible && self.track.as_ref().is_some_and(|t| t.playing));
        let signature = format!("{:?}{} {} {:?} {} {} {} {} {:?} {:?} {:?} {} {:?} {:?} {:?}",
            self.mode as u8, self.stats.time.wMinute, self.stats.time.wHour, self.stats.battery, self.stats.cpu, self.stats.ram,
            self.focus.label(), self.focus.active() as u8 + self.focus.running() as u8, self.volume, self.brightness,
            self.hover.map(|h| h as u8), self.notice.map_or(0, |n| n.0 as u8 + 1),
            self.track.as_ref().map(|t| (&t.title, &t.artist, t.playing, t.position() as u64, t.duration as u64, t.art.is_some())),
            self.drag_seek, self.focus.minutes);
        let signature = format!("{signature} {} {}", self.page, self.theme);
        let signature = format!("{signature} {}", self.stats.samples);
        if animating || signature != self.signature {
            self.signature = signature;
            self.render();
        }
        // Full frame rate only when something moves or the pointer is close.
        // Equaliser-only frames run at about 30 fps to save CPU.
        self.set_interval(if moving || fading || self.drag.is_some() || my < 60.0 { 15 } else if visible { 33 } else { 50 });
    }

    fn set_interval(&mut self, ms: u32) {
        if ms != self.interval {
            self.interval = ms;
            unsafe { SetTimer(self.hwnd, 1, ms, None); }
        }
    }

    fn render(&mut self) {
        let (ix, iy, iw, ih) = self.island();
        let radius = (ih / 2.0).min(28.0);
        let c = &mut self.canvas;
        c.clear();
        c.theme = ui::THEMES[self.theme].1;
        c.panel(ix, iy, iw, ih, radius);
        let v = ui::View {
            stats: &self.stats, focus: &self.focus, track: self.track.as_ref(), old_art: self.old_art.as_ref(),
            fade: (self.changed.elapsed().as_secs_f32() / 0.35).min(1.0),
            volume: self.volume, brightness: self.brightness, notice: self.notice.map(|n| n.0),
            page: self.page, accent: ui::THEMES[self.theme].1[0],
            hover: self.hover, drag_seek: self.drag_seek, clock: self.start.elapsed().as_secs_f32(),
        };
        // Content fades with the shape so nothing pops or spills outside it.
        let open = ((ih - (ui::OPEN_H - 60.0)) / 55.0).clamp(0.0, 1.0);
        let small = (1.0 - (ih - 46.0) / 40.0).clamp(0.0, 1.0) * ((iy + 8.0) / 14.0).clamp(0.0, 1.0);
        if open > 0.0 { ui::expanded(c, &v, (CANVAS_W - ui::OPEN_W) / 2.0, iy, self.slide.x, open); }
        if small > 0.0 {
            if self.mode == Mode::Hidden && self.notice.is_none() && self.focus.active() {
                c.text(&self.focus.label(), ix, iy, iw, ih, draw::Font::Body, draw::Align::Center, draw::CYAN, small);
            } else {
                ui::compact(c, &v, ix, iy, iw, ih, small);
            }
        }
        if self.focus.active() {
            c.halo(ix, iy, iw, ih, radius, self.focus.fraction(), 1.0);
        } else if iy < 0.0 {
            // The subtle idle indication on the hidden sliver.
            c.gradient(CANVAS_W / 2.0 - 22.0, iy + ih - 3.0, 44.0, 2.0, 0.8);
        }

        let size = SIZE { cx: c.w, cy: c.h };
        let zero = POINT::default();
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: 1 };
        unsafe {
            let screen = GetDC(None);
            let _ = UpdateLayeredWindow(self.hwnd, screen, Some(&self.origin), Some(&size), c.dc(), Some(&zero), COLORREF(0), Some(&blend), ULW_ALPHA);
            ReleaseDC(None, screen);
        }
    }

    fn hit(&self, mx: f32, my: f32) -> Option<Hit> {
        if self.mode != Mode::Open || self.h.x < 200.0 { return None; }
        let (x, y) = (mx - (CANVAS_W - ui::OPEN_W) / 2.0, my - self.y.x);
        ui::controls(self.page).into_iter()
            .find(|(_, r)| x >= r[0] && x <= r[0] + r[2] && y >= r[1] && y <= r[1] + r[3])
            .map(|c| c.0)
    }

    fn drag_to(&mut self, mx: f32) {
        let Some(hit) = self.drag else { return };
        let Some((_, r)) = ui::controls(self.page).into_iter().find(|c| c.0 == hit) else { return };
        let inset = if hit == Hit::Seek { 0.0 } else { 4.0 };
        let f = ((mx - (CANVAS_W - ui::OPEN_W) / 2.0 - r[0] - inset) / (r[2] - inset * 2.0)).clamp(0.0, 1.0);
        match hit {
            Hit::Volume => { audio::set_level(f); self.volume = Some((f, f == 0.0 && self.volume.is_some_and(|v| v.1))); }
            Hit::Bright => if self.brightness.is_some() {
                let p = (f * 100.0).round() as i32;
                self.bright.set(p);
                self.brightness = Some(p);
            },
            Hit::Seek => self.drag_seek = Some(f),
            _ => {}
        }
    }

    fn press(&mut self) {
        let (mx, my) = self.cursor();
        if self.mode != Mode::Open {
            self.mode = Mode::Open;
            self.notice = None;
            // Music if something is playing, otherwise Controls & Focus.
            self.page = if self.track.as_ref().is_some_and(|t| t.playing) { 0 } else { 3 };
            return;
        }
        let Some(hit) = self.hit(mx, my) else { return };
        match hit {
            Hit::Volume | Hit::Bright => self.drag = Some(hit),
            Hit::Seek if self.track.as_ref().is_some_and(|t| t.can_seek && t.duration > 0.0) => self.drag = Some(hit),
            Hit::Seek => {}
            Hit::Prev => self.media.send(media::Command::Previous),
            Hit::Play => self.media.send(media::Command::Toggle),
            Hit::Next => self.media.send(media::Command::Next),
            Hit::Mute => if let Some((level, muted)) = self.volume {
                audio::set_mute(!muted);
                self.volume = Some((level, !muted));
            },
            Hit::Minus => self.focus.adjust(-5),
            Hit::Plus => self.focus.adjust(5),
            Hit::Focus => self.focus.toggle(),
            Hit::Stop => self.focus.stop(),
            Hit::Theme => {
                let x = mx - (CANVAS_W - ui::OPEN_W) / 2.0 - 20.0;
                self.theme = ((x / (380.0 / 6.0)).max(0.0) as usize).min(5);
                settings::save(self.theme);
            }
        }
        if self.drag.is_some() {
            unsafe { SetCapture(self.hwnd); }
            self.drag_to(mx);
        }
    }

    fn release(&mut self) {
        if let (Some(f), Some(t)) = (self.drag_seek.take(), self.track.as_ref()) {
            self.media.send(media::Command::Seek(f as f64 * t.duration));
        }
        self.drag = None;
    }

    fn wheel(&mut self, up: bool) {
        let d = if up { 1 } else { -1 };
        match self.hover {
            Some(Hit::Minus | Hit::Plus | Hit::Focus | Hit::Stop) => self.focus.adjust(d),
            Some(Hit::Bright) => if let Some(b) = self.brightness { self.bright.set(b + d * 5); },
            Some(Hit::Volume | Hit::Mute) => if let Some((l, _)) = self.volume { audio::set_level(l + d as f32 * 0.02); },
            _ if self.mode == Mode::Open && self.drag.is_none() && self.slide.x.abs() < 8.0 => {
                self.page = (self.page + if up { 4 } else { 1 }) % 5;
                self.slide = Spring::new(if up { -60.0 } else { 60.0 });
            }
            _ => {}
        }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

// try_borrow_mut: Windows can call back into wndproc while we are already inside it.
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(app) = a.as_mut() { f(app) } });
}

/// Scale and window position for the primary monitor.
fn placement() -> (f32, POINT) {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let s = dx as f32 / 96.0;
        let w = (CANVAS_W * s).ceil() as i32;
        (s, POINT { x: (GetSystemMetrics(SM_CXSCREEN) - w) / 2, y: 0 })
    }
}

unsafe extern "system" fn wndproc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_TIMER => with_app(App::tick),
        WM_LBUTTONDOWN => with_app(App::press),
        WM_MOUSEMOVE => with_app(|a| if a.drag.is_some() { let x = a.cursor().0; a.drag_to(x); }),
        WM_LBUTTONUP => { with_app(App::release); let _ = ReleaseCapture(); }
        WM_CAPTURECHANGED => with_app(App::release),
        WM_MOUSEWHEEL => with_app(|a| a.wheel((wp.0 >> 16) as u16 as i16 > 0)),
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_DISPLAYCHANGE | WM_DPICHANGED => with_app(|a| {
            let (s, origin) = placement();
            a.canvas = Canvas::new(CANVAS_W, CANVAS_H, s);
            a.origin = origin;
            a.signature.clear();
        }),
        WM_RBUTTONUP => {
            if let Ok(menu) = CreatePopupMenu() {
                let _ = AppendMenuW(menu, MF_STRING, 1, w!("Quit Halo Island"));
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                let _ = SetForegroundWindow(h);
                let chosen = TrackPopupMenu(menu, TPM_RETURNCMD, p.x, p.y, 0, h, None);
                let _ = DestroyMenu(menu);
                if chosen.0 == 1 { PostQuitMessage(0); }
            }
        }
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    LRESULT(0)
}

fn run() -> windows::core::Result<()> {
    unsafe {
        CreateMutexW(None, false, w!("HaloIslandSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);

        let instance = GetModuleHandleW(None)?;
        let class = wide("HaloIsland");
        let class = PCWSTR(class.as_ptr());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc), hInstance: instance.into(), lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default()
        };
        RegisterClassW(&wc);
        let (s, origin) = placement();
        let canvas = Canvas::new(CANVAS_W, CANVAS_H, s);
        let hwnd = CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class, w!("Halo Island"), WS_POPUP, origin.x, origin.y, canvas.w, canvas.h, None, None, instance, None)?;

        let now = Instant::now();
        let mut app = App {
            hwnd, canvas, origin,
            w: Spring::new(128.0), h: Spring::new(30.0), y: Spring::new(-26.0),
            mode: Mode::Hidden, hidden_for_fullscreen: false, click_through: false, interval: 15,
            start: now, last: now, sampled: now, polled: now,
            hover_since: None, left_since: now, was_down: false,
            stats: Default::default(), focus: focus::Focus::new(),
            media: media::Media::start(), bright: brightness::Brightness::start(),
            track: None, old_art: None, changed: now, volume: None, brightness: None,
            notice: None, hover: None, page: 3, slide: Spring::new(0.0), theme: settings::load(), drag: None, drag_seek: None, signature: String::new(),
        };
        app.stats.sample();
        app.render();
        APP.with(|a| *a.borrow_mut() = Some(app));

        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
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
    if let Err(e) = run() {
        let text = wide(&format!("Halo Island could not start:\n{e}"));
        unsafe { MessageBoxW(None, PCWSTR(text.as_ptr()), w!("Halo Island"), MB_ICONERROR); }
    }
}
