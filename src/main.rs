// Halo Island: a small "dynamic island" for Windows 10 and 11.
// No external crates: plain Win32 calls, all drawing done in software.
#![windows_subsystem = "windows"]
#![allow(non_snake_case, clippy::upper_case_acronyms)]

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

type H = isize;
type WndProc = unsafe extern "system" fn(H, u32, usize, isize) -> isize;

#[repr(C)] #[derive(Clone, Copy, Default)] struct POINT { x: i32, y: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] struct SIZE { cx: i32, cy: i32 }
#[repr(C)] #[derive(Clone, Copy, Default)] struct RECT { l: i32, t: i32, r: i32, b: i32 }
#[repr(C)] #[derive(Default)] struct MSG { hwnd: H, message: u32, wparam: usize, lparam: isize, time: u32, pt: POINT }
#[repr(C)] struct WNDCLASSW {
    style: u32, proc_: WndProc, cls_extra: i32, wnd_extra: i32, instance: H,
    icon: H, cursor: H, brush: H, menu: *const u16, class: *const u16,
}
#[repr(C)] struct BLENDFUNCTION { op: u8, flags: u8, alpha: u8, format: u8 }
#[repr(C)] struct BITMAPINFO {
    size: u32, width: i32, height: i32, planes: u16, bits: u16, compression: u32,
    image: u32, xppm: i32, yppm: i32, used: u32, important: u32, colors: [u32; 1],
}
#[repr(C)] #[derive(Default)] struct SYSTEMTIME { year: u16, month: u16, weekday: u16, day: u16, hour: u16, minute: u16, second: u16, ms: u16 }
#[repr(C)] #[derive(Default)] struct POWER { ac: u8, flag: u8, percent: u8, saver: u8, life: u32, full: u32 }
#[repr(C)] #[derive(Default)] struct MEMORY { length: u32, load: u32, rest: [u64; 7] }
#[repr(C)] #[derive(Default, Clone, Copy)] struct FILETIME { lo: u32, hi: u32 }

#[link(name = "user32")]
extern "system" {
    fn RegisterClassW(c: *const WNDCLASSW) -> u16;
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32, parent: H, menu: H, inst: H, param: *const c_void) -> H;
    fn DefWindowProcW(h: H, m: u32, w: usize, l: isize) -> isize;
    fn GetMessageW(m: *mut MSG, h: H, min: u32, max: u32) -> i32;
    fn TranslateMessage(m: *const MSG) -> i32;
    fn DispatchMessageW(m: *const MSG) -> isize;
    fn PostQuitMessage(code: i32);
    fn ShowWindow(h: H, cmd: i32) -> i32;
    fn SetTimer(h: H, id: usize, ms: u32, f: *const c_void) -> usize;
    fn UpdateLayeredWindow(h: H, dst: H, pos: *const POINT, size: *const SIZE, src: H, src_pos: *const POINT, key: u32, blend: *const BLENDFUNCTION, flags: u32) -> i32;
    fn SetWindowPos(h: H, after: H, x: i32, y: i32, w: i32, ht: i32, flags: u32) -> i32;
    fn GetCursorPos(p: *mut POINT) -> i32;
    fn GetSystemMetrics(i: i32) -> i32;
    fn SetProcessDPIAware() -> i32;
    fn GetDC(h: H) -> H;
    fn ReleaseDC(h: H, dc: H) -> i32;
    fn LoadCursorW(inst: H, name: *const u16) -> H;
    fn DrawTextW(dc: H, text: *const u16, len: i32, r: *mut RECT, fmt: u32) -> i32;
    fn CreatePopupMenu() -> H;
    fn AppendMenuW(menu: H, flags: u32, id: usize, text: *const u16) -> i32;
    fn TrackPopupMenu(menu: H, flags: u32, x: i32, y: i32, reserved: i32, h: H, r: *const RECT) -> i32;
    fn DestroyMenu(menu: H) -> i32;
    fn SetForegroundWindow(h: H) -> i32;
    fn GetForegroundWindow() -> H;
    fn GetWindowRect(h: H, r: *mut RECT) -> i32;
    fn GetClassNameW(h: H, buf: *mut u16, max: i32) -> i32;
    fn keybd_event(vk: u8, scan: u8, flags: u32, extra: usize);
    fn MessageBeep(kind: u32) -> i32;
}
#[link(name = "gdi32")]
extern "system" {
    fn CreateCompatibleDC(dc: H) -> H;
    fn CreateDIBSection(dc: H, info: *const BITMAPINFO, usage: u32, bits: *mut *mut u32, section: H, offset: u32) -> H;
    fn SelectObject(dc: H, obj: H) -> H;
    fn CreateFontW(h: i32, w: i32, esc: i32, orient: i32, weight: i32, italic: u32, underline: u32, strike: u32, charset: u32, out: u32, clip: u32, quality: u32, pitch: u32, face: *const u16) -> H;
    fn SetBkMode(dc: H, mode: i32) -> i32;
    fn SetTextColor(dc: H, color: u32) -> u32;
    fn GetDeviceCaps(dc: H, index: i32) -> i32;
    fn GdiFlush() -> i32;
}
#[link(name = "kernel32")]
extern "system" {
    fn GetModuleHandleW(name: *const u16) -> H;
    fn GetLocalTime(t: *mut SYSTEMTIME);
    fn GetSystemPowerStatus(p: *mut POWER) -> i32;
    fn GlobalMemoryStatusEx(m: *mut MEMORY) -> i32;
    fn GetSystemTimes(idle: *mut FILETIME, kernel: *mut FILETIME, user: *mut FILETIME) -> i32;
    fn CreateMutexW(attr: *const c_void, owner: i32, name: *const u16) -> H;
    fn GetLastError() -> u32;
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain(Some(0)).collect() }

const CANVAS_W: f32 = 520.0;
const CANVAS_H: f32 = 210.0;
const TOP: f32 = 8.0;
const CYAN: [f32; 3] = [80.0, 220.0, 255.0];
const VIOLET: [f32; 3] = [175.0, 120.0, 255.0];
const WHITE: [f32; 3] = [245.0, 245.0, 247.0];
const GRAY: [f32; 3] = [145.0, 145.0, 155.0];
const GREEN: [f32; 3] = [70.0, 220.0, 120.0];

#[derive(Clone, Copy)] struct Spring { x: f32, v: f32 }
impl Spring {
    fn step(&mut self, target: f32, dt: f32) -> bool {
        for _ in 0..4 {
            let h = dt / 4.0;
            self.v += ((target - self.x) * 320.0 - self.v * 28.0) * h;
            self.x += self.v * h;
        }
        if (target - self.x).abs() < 0.2 && self.v.abs() < 2.0 { self.x = target; self.v = 0.0; return false; }
        true
    }
}

struct Canvas { dc: H, bits: *mut u32, w: i32, h: i32 }
impl Canvas {
    unsafe fn new(w: i32, h: i32) -> Canvas {
        let dc = CreateCompatibleDC(0);
        let info = BITMAPINFO { size: 40, width: w, height: -h, planes: 1, bits: 32, compression: 0, image: 0, xppm: 0, yppm: 0, used: 0, important: 0, colors: [0] };
        let mut bits: *mut u32 = null_mut();
        let bmp = CreateDIBSection(dc, &info, 0, &mut bits, 0, 0);
        assert!(bmp != 0 && !bits.is_null(), "could not create drawing surface");
        SelectObject(dc, bmp);
        Canvas { dc, bits, w, h }
    }
    fn pixels(&mut self) -> &mut [u32] { unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h) as usize) } }
}

// Premultiplied "source over" blend into one BGRA pixel.
fn blend(dst: &mut u32, c: [f32; 3], a: f32) {
    if a <= 0.0 { return; }
    let a = a.min(1.0);
    let ch = |shift: u32, src: f32| -> u32 {
        let d = ((*dst >> shift) & 255) as f32;
        ((src * a + d * (1.0 - a)).round() as u32).min(255) << shift
    };
    *dst = ch(0, c[2]) | ch(8, c[1]) | ch(16, c[0]) | ch(24, 255.0);
}

// Signed distance to a rounded rectangle (negative means inside).
fn sdf(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let qx = (px - x - w / 2.0).abs() - w / 2.0 + r;
    let qy = (py - y - h / 2.0).abs() - h / 2.0 + r;
    (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt() + qx.max(qy).min(0.0) - r
}

#[derive(Clone, Copy, PartialEq)] enum Hit { Prev, Play, Next, Minus, Plus, Focus }
#[derive(Clone, Copy)] enum Align { Left, Center, Right }

struct App {
    hwnd: H, s: f32, origin: POINT,
    main: Canvas, mask: Canvas, fonts: [H; 3],
    w: Spring, h: Spring,
    last: Instant, sampled: Instant,
    open: bool, hidden: bool,
    hover_since: Instant, left_since: Instant,
    minutes: u32, focus_end: Option<Instant>, focus_total: f32,
    notice: Option<(String, Instant)>,
    time: SYSTEMTIME, battery: Option<(u8, bool)>, cpu: u32, ram: u32, prev_cpu: (u64, u64),
    signature: String,
}

impl App {
    fn sample(&mut self) {
        unsafe {
            GetLocalTime(&mut self.time);
            let mut p = POWER::default();
            if GetSystemPowerStatus(&mut p) != 0 {
                let new = if p.flag & 128 != 0 || p.percent > 100 { None } else { Some((p.percent, p.ac == 1)) };
                if let (Some((_, false)), Some((pct, true))) = (self.battery, new) {
                    self.notice = Some((format!("Charging  {pct}%"), Instant::now() + Duration::from_secs(3)));
                }
                self.battery = new;
            }
            let mut m = MEMORY { length: std::mem::size_of::<MEMORY>() as u32, ..Default::default() };
            if GlobalMemoryStatusEx(&mut m) != 0 { self.ram = m.load; }
            let (mut i, mut k, mut u) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
            if GetSystemTimes(&mut i, &mut k, &mut u) != 0 {
                let n = |f: FILETIME| ((f.hi as u64) << 32) | f.lo as u64;
                let (idle, total) = (n(i), n(k) + n(u));
                let (di, dt) = (idle.saturating_sub(self.prev_cpu.0), total.saturating_sub(self.prev_cpu.1));
                if dt > 0 { self.cpu = (100 * dt.saturating_sub(di) / dt) as u32; }
                self.prev_cpu = (idle, total);
            }
        }
    }

    // Island rectangle in logical units: x, y, width, height.
    fn island(&self) -> (f32, f32, f32, f32) { ((CANVAS_W - self.w.x) / 2.0, TOP, self.w.x, self.h.x) }

    fn fullscreen_app(&self) -> bool {
        unsafe {
            let fg = GetForegroundWindow();
            if fg == 0 || fg == self.hwnd { return false; }
            let mut name = [0u16; 64];
            let n = GetClassNameW(fg, name.as_mut_ptr(), 64).max(0) as usize;
            let class = String::from_utf16_lossy(&name[..n]);
            if class == "Progman" || class == "WorkerW" { return false; }
            let mut r = RECT::default();
            GetWindowRect(fg, &mut r);
            r.l <= 0 && r.t <= 0 && r.r >= GetSystemMetrics(0) && r.b >= GetSystemMetrics(1)
        }
    }

    fn remaining(&self) -> Option<u64> {
        self.focus_end.map(|e| (e.saturating_duration_since(Instant::now()).as_millis() as u64).div_ceil(1000))
    }

    fn tick(&mut self) {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;

        if now.duration_since(self.sampled) >= Duration::from_secs(1) {
            self.sampled = now;
            self.sample();
            let hide = self.fullscreen_app();
            if hide != self.hidden {
                self.hidden = hide;
                unsafe { ShowWindow(self.hwnd, if hide { 0 } else { 4 }); }
            }
            // Stay above other topmost windows.
            unsafe { SetWindowPos(self.hwnd, -1, 0, 0, 0, 0, 0x0001 | 0x0002 | 0x0010); }
        }
        if self.focus_end.is_some_and(|e| now >= e) {
            self.focus_end = None;
            self.notice = Some(("Focus complete".into(), now + Duration::from_secs(5)));
            unsafe { MessageBeep(0x40); }
        }
        if self.notice.as_ref().is_some_and(|n| now >= n.1) { self.notice = None; }

        let mut p = POINT::default();
        unsafe { GetCursorPos(&mut p); }
        let (ix, iy, iw, ih) = self.island();
        let mx = (p.x - self.origin.x) as f32 / self.s;
        let my = (p.y - self.origin.y) as f32 / self.s;
        let over = sdf(mx, my, ix, iy, iw, ih, (ih / 2.0).min(30.0)) <= 0.0;
        if over {
            self.left_since = now;
            if now.duration_since(self.hover_since) > Duration::from_millis(90) { self.open = true; }
        } else {
            self.hover_since = now;
            if now.duration_since(self.left_since) > Duration::from_millis(350) { self.open = false; }
        }

        let (tw, th) = if self.open { (440.0, 156.0) }
            else if self.notice.is_some() { (300.0, 36.0) }
            else if self.focus_end.is_some() { (230.0, 36.0) }
            else { (200.0, 36.0) };
        let a = self.w.step(tw, dt);
        let b = self.h.step(th, dt);

        let signature = format!("{}:{} {:?} {} {} {:?} {} {} {:?}",
            self.time.hour, self.time.minute, self.battery, self.cpu, self.ram,
            self.remaining(), self.minutes, self.open, self.notice.as_ref().map(|n| &n.0));
        if !self.hidden && (a || b || signature != self.signature) {
            self.signature = signature;
            self.render();
        }
    }

    // Fill a rounded rectangle, anti-aliased. All arguments are logical units.
    fn fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, c: [f32; 3], a: f32) {
        let s = self.s;
        let (cw, ch) = (self.main.w, self.main.h);
        let (x, y, w, h, r) = (x * s, y * s, w * s, h * s, r * s);
        let px = self.main.pixels();
        for j in ((y - 1.0).floor() as i32).max(0)..((y + h + 1.0).ceil() as i32).min(ch) {
            for i in ((x - 1.0).floor() as i32).max(0)..((x + w + 1.0).ceil() as i32).min(cw) {
                let d = sdf(i as f32 + 0.5, j as f32 + 0.5, x, y, w, h, r);
                blend(&mut px[(j * cw + i) as usize], c, a * (0.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    fn triangle(&mut self, cx: f32, cy: f32, size: f32, dir: f32, c: [f32; 3], a: f32) {
        let steps = (size * self.s * 2.0).ceil() as i32;
        for k in 0..steps {
            let t = k as f32 / steps as f32; // 0 at the flat side, 1 at the tip
            let x = cx + dir * (t - 0.5) * size;
            let half = size * 0.6 * (1.0 - t);
            self.fill(x - 0.4, cy - half, 0.8, half * 2.0, 0.3, c, a);
        }
    }

    fn text(&mut self, text: &str, x: f32, y: f32, w: f32, h: f32, font: usize, align: Align, c: [f32; 3], a: f32) {
        let s = self.s;
        let mut r = RECT { l: (x * s) as i32, t: (y * s) as i32, r: ((x + w) * s) as i32, b: ((y + h) * s) as i32 };
        let (cw, ch) = (self.mask.w, self.mask.h);
        let rows = r.t.max(0)..r.b.min(ch);
        let cols = r.l.max(0)..r.r.min(cw);
        for j in rows.clone() { for i in cols.clone() { self.mask.pixels()[(j * cw + i) as usize] = 0; } }
        let flags = 0x4 | 0x20 | 0x800 | match align { Align::Left => 0, Align::Center => 1, Align::Right => 2 };
        let t = wide(text);
        unsafe {
            SelectObject(self.mask.dc, self.fonts[font]);
            DrawTextW(self.mask.dc, t.as_ptr(), -1, &mut r, flags);
            GdiFlush();
        }
        for j in rows { for i in cols.clone() {
            let k = (j * cw + i) as usize;
            let cover = (self.mask.pixels()[k] & 255) as f32 / 255.0;
            blend(&mut self.main.pixels()[k], c, cover * a);
        } }
    }

    // The "focus halo": a gradient line that travels round the island's edge.
    fn halo(&mut self, progress: f32) {
        let s = self.s;
        let (ix, iy, iw, ih) = self.island();
        let r = (ih / 2.0).min(30.0);
        let (cw, ch) = (self.main.w, self.main.h);
        let (cx, cy) = (ix + iw / 2.0, iy + ih / 2.0);
        let px = self.main.pixels();
        for j in 0..ch { for i in 0..cw {
            let (x, y) = ((i as f32 + 0.5) / s, (j as f32 + 0.5) / s);
            let d = sdf(x, y, ix, iy, iw, ih, r);
            if !(-4.0..=4.0).contains(&d) { continue; }
            // Angle measured clockwise from the top, with the shape squared up.
            let t = (((x - cx) / iw).atan2(-(y - cy) / ih) / std::f32::consts::TAU).rem_euclid(1.0);
            if t > progress { continue; }
            let c = [0, 1, 2].map(|k| CYAN[k] + (VIOLET[k] - CYAN[k]) * t);
            let edge = (d + 1.0).abs();
            let line = (1.6 - edge).clamp(0.0, 1.0);
            let glow = (1.0 - edge / 4.0).max(0.0).powi(2) * 0.45;
            blend(&mut px[(j * cw + i) as usize], c, line.max(glow));
        } }
    }

    fn render(&mut self) {
        self.main.pixels().fill(0);
        let (ix, iy, iw, ih) = self.island();
        let r = (ih / 2.0).min(30.0);
        for k in (1..=6).rev() {
            let k = k as f32;
            self.fill(ix - k, iy - k + 3.0, iw + 2.0 * k, ih + 2.0 * k, r + k, [0.0; 3], 0.035);
        }
        self.fill(ix, iy, iw, ih, r, [70.0, 70.0, 80.0], 1.0);
        self.fill(ix + 1.0, iy + 1.0, iw - 2.0, ih - 2.0, r - 1.0, [8.0, 8.0, 11.0], 1.0);

        let t = &self.time;
        let hour = match t.hour % 12 { 0 => 12, h => h };
        let clock = format!("{hour}:{:02}", t.minute);
        let ampm = if t.hour < 12 { "AM" } else { "PM" };
        const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
        const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
        let date = format!("{}, {} {}", DAYS[t.weekday as usize % 7], MONTHS[(t.month.max(1) as usize - 1) % 12], t.day);
        let battery = match self.battery { Some((p, true)) => format!("Charging {p}%"), Some((p, false)) => format!("Battery {p}%"), None => "Plugged in".into() };
        let left = self.remaining().map(|s| format!("{}:{:02}", s / 60, s % 60));

        let open = ((ih - 80.0) / 76.0).clamp(0.0, 1.0);
        let closed = (1.0 - (ih - 36.0) / 30.0).clamp(0.0, 1.0);

        if closed > 0.0 {
            if let Some(msg) = self.notice.as_ref().map(|n| n.0.clone()) {
                self.fill(ix + 14.0, iy + 14.0, 8.0, 8.0, 4.0, GREEN, closed);
                self.text(&msg, ix, iy, iw, ih, 1, Align::Center, WHITE, closed);
            } else {
                self.text(&clock, ix + 16.0, iy, 70.0, ih, 1, Align::Left, WHITE, closed);
                let (right, color) = match (&left, self.battery) {
                    (Some(l), _) => (l.clone(), CYAN),
                    (None, Some((p, charging))) => (format!("{p}%"), if charging { GREEN } else { GRAY }),
                    (None, None) => (ampm.to_string(), GRAY),
                };
                self.text(&right, ix + iw - 86.0, iy, 70.0, ih, 1, Align::Right, color, closed);
            }
        }
        if open > 0.0 {
            self.text(&clock, ix + 24.0, iy + 12.0, 160.0, 44.0, 2, Align::Left, WHITE, open);
            self.text(&date, ix + 24.0, iy + 56.0, 220.0, 20.0, 0, Align::Left, GRAY, open);
            self.text(&battery, ix + 220.0, iy + 24.0, 196.0, 20.0, 1, Align::Right, WHITE, open);
            let stats = format!("CPU {}%     RAM {}%", self.cpu, self.ram);
            self.text(&stats, ix + 220.0, iy + 52.0, 196.0, 20.0, 0, Align::Right, GRAY, open);
            self.fill(ix + 24.0, iy + 86.0, iw - 48.0, 1.0, 0.0, WHITE, 0.10 * open);

            let y = iy + 120.0;
            // Previous / play-pause / next
            self.triangle(ix + 36.0, y, 9.0, -1.0, WHITE, open);
            self.triangle(ix + 45.0, y, 9.0, -1.0, WHITE, open);
            self.fill(ix + 66.0, y - 18.0, 36.0, 36.0, 18.0, WHITE, 0.10 * open);
            self.triangle(ix + 80.0, y, 10.0, 1.0, WHITE, open);
            self.fill(ix + 87.0, y - 6.0, 2.5, 12.0, 1.0, WHITE, open);
            self.fill(ix + 91.5, y - 6.0, 2.5, 12.0, 1.0, WHITE, open);
            self.triangle(ix + 123.0, y, 9.0, 1.0, WHITE, open);
            self.triangle(ix + 132.0, y, 9.0, 1.0, WHITE, open);
            // Focus timer
            for cx in [238.0, 350.0] { self.fill(ix + cx - 14.0, y - 14.0, 28.0, 28.0, 14.0, WHITE, 0.10 * open); }
            self.fill(ix + 232.0, y - 1.0, 12.0, 2.0, 1.0, WHITE, open);
            self.fill(ix + 344.0, y - 1.0, 12.0, 2.0, 1.0, WHITE, open);
            self.fill(ix + 349.0, y - 6.0, 2.0, 12.0, 1.0, WHITE, open);
            let shown = left.clone().unwrap_or_else(|| format!("{}:00", self.minutes));
            self.text(&shown, ix + 254.0, y - 14.0, 80.0, 28.0, 1, Align::Center, if left.is_some() { CYAN } else { WHITE }, open);
            self.fill(ix + 380.0, y - 18.0, 36.0, 36.0, 18.0, VIOLET, open);
            if left.is_some() { self.fill(ix + 392.0, y - 6.0, 12.0, 12.0, 2.0, WHITE, open); }
            else { self.triangle(ix + 399.0, y, 12.0, 1.0, WHITE, open); }
        }
        if let Some(end) = self.focus_end {
            let p = end.saturating_duration_since(Instant::now()).as_secs_f32() / self.focus_total;
            self.halo(p.clamp(0.0, 1.0));
        }

        let size = SIZE { cx: self.main.w, cy: self.main.h };
        let zero = POINT::default();
        let f = BLENDFUNCTION { op: 0, flags: 0, alpha: 255, format: 1 };
        unsafe {
            let screen = GetDC(0);
            UpdateLayeredWindow(self.hwnd, screen, &self.origin, &size, self.main.dc, &zero, 0, &f, 2);
            ReleaseDC(0, screen);
        }
    }

    fn hit(&self, px: i32, py: i32) -> Option<Hit> {
        if !self.open || self.h.x < 140.0 { return None; }
        let (ix, iy, _, _) = self.island();
        let (x, y) = (px as f32 / self.s - ix, py as f32 / self.s - iy);
        [(40.0, Hit::Prev), (84.0, Hit::Play), (128.0, Hit::Next), (238.0, Hit::Minus), (350.0, Hit::Plus), (398.0, Hit::Focus)]
            .into_iter().find(|(cx, _)| (x - cx).abs() <= 20.0 && (y - 120.0).abs() <= 20.0).map(|(_, h)| h)
    }

    fn click(&mut self, hit: Hit) {
        let key = |vk: u8| unsafe { keybd_event(vk, 0, 1, 0); keybd_event(vk, 0, 3, 0); };
        match hit {
            Hit::Prev => key(0xB1),
            Hit::Play => key(0xB3),
            Hit::Next => key(0xB0),
            Hit::Minus => self.adjust(-5),
            Hit::Plus => self.adjust(5),
            Hit::Focus => {
                if self.focus_end.take().is_none() {
                    self.focus_total = (self.minutes * 60) as f32;
                    self.focus_end = Some(Instant::now() + Duration::from_secs(self.minutes as u64 * 60));
                }
            }
        }
    }

    fn adjust(&mut self, by: i32) {
        if self.focus_end.is_none() { self.minutes = (self.minutes as i32 + by).clamp(5, 120) as u32; }
    }
}

thread_local!(static APP: RefCell<Option<App>> = const { RefCell::new(None) });

// try_borrow_mut: Windows can call back into wndproc while we are already inside it.
fn with_app(f: impl FnOnce(&mut App)) {
    APP.with(|a| if let Ok(mut a) = a.try_borrow_mut() { if let Some(app) = a.as_mut() { f(app) } });
}

unsafe extern "system" fn wndproc(h: H, msg: u32, wp: usize, lp: isize) -> isize {
    match msg {
        0x0113 => with_app(|a| a.tick()), // WM_TIMER
        0x0202 => { // left button up
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            with_app(|a| if let Some(hit) = a.hit(x, y) { a.click(hit) });
        }
        0x020A => { // mouse wheel
            let up = ((wp >> 16) as u16 as i16) > 0;
            with_app(|a| a.adjust(if up { 1 } else { -1 }));
        }
        0x0205 => { // right button up: quit menu
            let menu = CreatePopupMenu();
            AppendMenuW(menu, 0, 1, wide("Quit Halo Island").as_ptr());
            let mut p = POINT::default();
            GetCursorPos(&mut p);
            SetForegroundWindow(h);
            let chosen = TrackPopupMenu(menu, 0x0100, p.x, p.y, 0, h, null());
            DestroyMenu(menu);
            if chosen == 1 { PostQuitMessage(0); }
        }
        0x0002 => PostQuitMessage(0),
        _ => return DefWindowProcW(h, msg, wp, lp),
    }
    0
}

fn main() {
    unsafe {
        CreateMutexW(null(), 0, wide("HaloIslandSingleInstance").as_ptr());
        if GetLastError() == 183 { return; } // already running
        SetProcessDPIAware();
        let screen = GetDC(0);
        let s = GetDeviceCaps(screen, 90) as f32 / 96.0;
        ReleaseDC(0, screen);

        let inst = GetModuleHandleW(null());
        let class = wide("HaloIsland");
        let wc = WNDCLASSW { style: 0, proc_: wndproc, cls_extra: 0, wnd_extra: 0, instance: inst, icon: 0, cursor: LoadCursorW(0, 32512 as *const u16), brush: 0, menu: null(), class: class.as_ptr() };
        RegisterClassW(&wc);

        let (w, h) = ((CANVAS_W * s) as i32, (CANVAS_H * s) as i32);
        let origin = POINT { x: (GetSystemMetrics(0) - w) / 2, y: 0 };
        // layered | topmost | toolwindow | noactivate
        let hwnd = CreateWindowExW(0x0008_0000 | 0x8 | 0x80 | 0x0800_0000, class.as_ptr(), class.as_ptr(), 0x8000_0000, origin.x, origin.y, w, h, 0, 0, inst, null());
        assert!(hwnd != 0, "could not create window");

        let face = wide("Segoe UI");
        let font = |px: f32, weight: i32| CreateFontW(-((px * s).round() as i32), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 4, 0, face.as_ptr());
        let mask = Canvas::new(w, h);
        SetBkMode(mask.dc, 1);
        SetTextColor(mask.dc, 0x00FF_FFFF);

        let now = Instant::now();
        let mut app = App {
            hwnd, s, origin, main: Canvas::new(w, h), mask,
            fonts: [font(13.0, 400), font(15.0, 600), font(36.0, 600)],
            w: Spring { x: 200.0, v: 0.0 }, h: Spring { x: 36.0, v: 0.0 },
            last: now, sampled: now, open: false, hidden: false, hover_since: now, left_since: now,
            minutes: 25, focus_end: None, focus_total: 1.0, notice: None,
            time: SYSTEMTIME::default(), battery: None, cpu: 0, ram: 0, prev_cpu: (0, 0),
            signature: String::new(),
        };
        app.sample();
        app.render();
        APP.with(|a| *a.borrow_mut() = Some(app));

        ShowWindow(hwnd, 4);
        SetTimer(hwnd, 1, 15, null());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, 0, 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
