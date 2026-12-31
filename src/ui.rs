//! Island layout: what each state looks like and where the controls are.
use crate::draw::*;
use crate::focus::Focus;
use crate::media::{Track, ART};
use crate::system::Stats;
use std::sync::Arc;

pub const CANVAS_W: f32 = 460.0;
pub const CANVAS_H: f32 = 400.0;
pub const OPEN_W: f32 = 420.0;
const PAD: f32 = 20.0;

#[derive(Clone, Copy, PartialEq)]
pub enum Hit { Prev, Play, Next, Seek, Mute, Volume, Bright, Minus, Plus, Focus, Stop, Theme }

#[derive(Clone, Copy, PartialEq)]
pub enum Notice { Volume, Brightness, Charging, FocusDone, Track }

pub struct View<'a> {
    pub stats: &'a Stats,
    pub focus: &'a Focus,
    pub track: Option<&'a Track>,
    pub old_art: Option<&'a Arc<Vec<u8>>>,
    /// 0..1 crossfade after a track change.
    pub fade: f32,
    pub volume: Option<(f32, bool)>,
    pub brightness: Option<i32>,
    pub notice: Option<Notice>,
    pub hover: Option<Hit>,
    pub drag_seek: Option<f32>,
    pub page: usize,
    pub accent: [f32; 3],
    /// Seconds since start, for the equaliser animation.
    pub clock: f32,
}

pub const OPEN_H: f32 = 240.0;
pub const PAGES: [&str; 5] = ["Music", "PC Stats", "Time & Date", "Controls & Focus", "Settings"];
pub const THEMES: [(&str, [[f32; 3]; 2]); 6] = [
    ("Electric Cyan & Violet", [[0.0, 200.0, 245.0], [139.0, 92.0, 246.0]]),
    ("Ocean Blue", [[6.0, 182.0, 212.0], [37.0, 99.0, 235.0]]),
    ("Emerald", [[16.0, 185.0, 129.0], [13.0, 148.0, 178.0]]),
    ("Crimson", [[225.0, 45.0, 75.0], [162.0, 28.0, 120.0]]),
    ("Sunset", [[245.0, 130.0, 40.0], [219.0, 50.0, 140.0]]),
    ("Monochrome", [[150.0, 150.0, 158.0], [95.0, 95.0, 105.0]])];

/// Control rectangles of one page, relative to the panel's top-left corner.
pub fn controls(page: usize) -> Vec<(Hit, [f32; 4])> {
    match page {
        0 => vec![(Hit::Seek, [PAD, 128.0, 380.0, 18.0]), (Hit::Prev, [140.0, 170.0, 36.0, 36.0]),
            (Hit::Play, [190.0, 168.0, 40.0, 40.0]), (Hit::Next, [244.0, 170.0, 36.0, 36.0])],
        3 => vec![(Hit::Mute, [PAD, 46.0, 40.0, 38.0]), (Hit::Volume, [PAD, 46.0, 380.0, 38.0]),
            (Hit::Bright, [PAD, 94.0, 380.0, 38.0]), (Hit::Minus, [190.0, 160.0, 28.0, 28.0]),
            (Hit::Plus, [284.0, 160.0, 28.0, 28.0]), (Hit::Stop, [326.0, 158.0, 32.0, 32.0]), (Hit::Focus, [366.0, 158.0, 34.0, 32.0])],
        4 => vec![(Hit::Theme, [PAD, 80.0, 380.0, 44.0])],
        _ => Vec::new(),
    }
}
fn time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}

fn clock(stats: &Stats) -> String {
    let h = match stats.time.wHour % 12 { 0 => 12, h => h };
    format!("{h}:{:02}", stats.time.wMinute)
}

fn speaker(c: &mut Canvas, x: f32, y: f32, muted: bool, level: f32, a: f32) {
    c.rect(x - 8.0, y - 3.0, 5.0, 6.0, 1.0, WHITE, a);
    c.triangle([(x - 6.0, y), (x + 1.0, y - 7.0), (x + 1.0, y + 7.0)], WHITE, a);
    if muted {
        c.line(x + 4.0, y - 3.5, x + 10.0, y + 3.5, 1.6, WHITE, a);
        c.line(x + 10.0, y - 3.5, x + 4.0, y + 3.5, 1.6, WHITE, a);
    } else {
        c.line(x + 4.5, y - 3.0, x + 4.5, y + 3.0, 1.6, WHITE, a);
        if level > 0.5 { c.line(x + 8.5, y - 5.5, x + 8.5, y + 5.5, 1.6, WHITE, a); }
    }
}

fn sun(c: &mut Canvas, x: f32, y: f32, a: f32) {
    c.rect(x - 3.5, y - 3.5, 7.0, 7.0, 3.5, WHITE, a);
    for i in 0..8 {
        let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        c.line(x + k * 6.0, y + s * 6.0, x + k * 8.0, y + s * 8.0, 1.5, WHITE, a);
    }
}

fn slider(c: &mut Canvas, x: f32, y: f32, w: f32, value: f32, _accent: [f32; 3], hot: bool, a: f32) {
    let h = if hot { 7.0 } else { 5.0 };
    c.rect(x, y - h / 2.0, w, h, h / 2.0, WHITE, 0.12 * a);
    let fill = w * value.clamp(0.0, 1.0);
    c.gradient(x, y - h / 2.0, fill.max(h), h, a);
    if hot { c.rect(x + fill - 6.0, y - 6.0, 12.0, 12.0, 6.0, WHITE, a); }
}

fn cover(c: &mut Canvas, v: &View, x: f32, y: f32, size: f32, r: f32, a: f32) {
    // Placeholder (also the base of the crossfade): gradient tile with a note.
    let art = v.track.and_then(|t| t.art.as_ref());
    if art.is_none() || v.fade < 1.0 {
        c.rect(x, y, size, size, r, [34.0, 32.0, 52.0], a);
        let k = size / 72.0;
        c.rect(x + 24.0 * k, y + 43.0 * k, 14.0 * k, 11.0 * k, 5.5 * k, VIOLET, a);
        c.line(x + 37.0 * k, y + 48.0 * k, x + 37.0 * k, y + 20.0 * k, 2.5 * k, VIOLET, a);
        c.line(x + 37.0 * k, y + 20.0 * k, x + 49.0 * k, y + 25.0 * k, 3.5 * k, VIOLET, a);
    }
    if let Some(old) = v.old_art { if v.fade < 1.0 { c.image(old, ART, x, y, size, r, a * (1.0 - v.fade)); } }
    if let Some(p) = art { c.image(p, ART, x, y, size, r, a * v.fade); }
}

fn equaliser(c: &mut Canvas, x: f32, y: f32, playing: bool, t: f32, a: f32) {
    for i in 0..4 {
        let h = if playing { 4.0 + 10.0 * (t * (5.0 + i as f32 * 1.7) + i as f32 * 2.1).sin().abs() } else { 4.0 };
        c.rect(x + i as f32 * 5.0, y - h / 2.0, 3.0, h, 1.5, mix(CYAN, VIOLET, i as f32 / 3.0), a);
    }
}

/// Content of the small (hover / notification) island.
pub fn compact(c: &mut Canvas, v: &View, x: f32, y: f32, w: f32, h: f32, a: f32) {
    let cy = y + h / 2.0;
    let level = |c: &mut Canvas, value: f32, label: String| {
        slider(c, x + 46.0, cy, w - 104.0, value, v.accent, false, a);
        c.text(&label, x + w - 56.0, y, 42.0, h, Font::Body, Align::Right, WHITE, a);
    };
    match v.notice {
        Some(Notice::Volume) => if let Some((l, muted)) = v.volume {
            speaker(c, x + 24.0, cy, muted, l, a);
            level(c, if muted { 0.0 } else { l }, if muted { "Mute".into() } else { format!("{:.0}%", l * 100.0) });
        },
        Some(Notice::Brightness) => if let Some(b) = v.brightness {
            sun(c, x + 24.0, cy, a);
            level(c, b as f32 / 100.0, format!("{b}%"));
        },
        Some(Notice::Charging) => {
            c.triangle([(x + 27.0, cy - 9.0), (x + 25.0, cy + 1.0), (x + 18.0, cy + 2.0)], GREEN, a);
            c.triangle([(x + 23.0, cy - 1.0), (x + 30.0, cy - 2.0), (x + 21.0, cy + 9.0)], GREEN, a);
            let p = v.stats.battery.map_or(0, |b| b.0);
            c.text(&format!("Charging  {p}%"), x, y, w, h, Font::Body, Align::Center, WHITE, a);
        }
        Some(Notice::FocusDone) => c.text("Focus complete. Time for a break.", x, y, w, h, Font::Body, Align::Center, CYAN, a),
        _ => {
            if let Some(t) = v.track {
                cover(c, v, x + 8.0, cy - 14.0, 28.0, 8.0, a);
                let right = if v.focus.active() { 62.0 } else { 40.0 };
                c.text(&t.title, x + 46.0, y, w - 50.0 - right, h, Font::Body, Align::Left, WHITE, a);
                if v.focus.active() {
                    c.text(&v.focus.label(), x + w - 64.0, y, 50.0, h, Font::Body, Align::Right, CYAN, a);
                } else {
                    equaliser(c, x + w - 34.0, cy, t.playing, v.clock, a);
                }
            } else if v.focus.active() {
                c.rect(x + 16.0, cy - 4.0, 8.0, 8.0, 4.0, CYAN, a);
                c.text(if v.focus.running() { "Focus" } else { "Paused" }, x + 32.0, y, 80.0, h, Font::Body, Align::Left, WHITE, a);
                c.text(&v.focus.label(), x + w - 76.0, y, 60.0, h, Font::Body, Align::Right, CYAN, a);
            } else {
                c.text(&clock(v.stats), x + 18.0, y, 70.0, h, Font::Body, Align::Left, WHITE, a);
                let right = match v.stats.battery {
                    Some((p, true)) => (format!("Charging {p}%"), GREEN),
                    Some((p, false)) => (format!("{p}%"), GRAY),
                    None => ((if v.stats.time.wHour < 12 { "AM" } else { "PM" }).to_string(), GRAY),
                };
                c.text(&right.0, x + w - 118.0, y, 100.0, h, Font::Body, Align::Right, right.1, a);
            }
        }
    }
}

/// Windows 11 style pill slider with its icon inside.
fn pill(c: &mut Canvas, x: f32, y: f32, value: f32, _accent: [f32; 3], hot: bool, label: &str, a: f32) {
    c.rect(x, y, 380.0, 38.0, 19.0, if hot { [52.0, 52.0, 58.0] } else { [40.0, 40.0, 45.0] }, a);
    c.gradient(x, y, (380.0 * value.clamp(0.0, 1.0)).max(38.0), 38.0, a);
    c.text(label, x + 310.0, y, 54.0, 38.0, Font::Body, Align::Right, WHITE, a);
}

fn dashboard(c: &mut Canvas, st: &Stats, x: f32, y: f32, a: f32) {
    let gb = |b: u64| b as f32 / 1_073_741_824.0;
    let or_na = |v: Option<u32>, unit: &str| v.map_or("N/A".to_string(), |v| format!("{v}{unit}"));
    let g = &st.gpu_now;
    let cards = [
        ("CPU", st.cpu_name.as_str(), Some(st.cpu), [format!("{} threads", st.threads), "Clock N/A".into(), "Temp N/A".into()]),
        ("RAM", "System memory", Some(st.ram), [format!("{:.1} GB used", gb(st.memory.0)),
            format!("{:.1} GB free", gb(st.memory.1.saturating_sub(st.memory.0))), format!("{:.1} GB total", gb(st.memory.1))]),
        ("GPU", st.gpu_name(), g.usage, [
            g.memory.map_or("VRAM N/A".into(), |m| format!("{:.1} / {:.0} GB", gb(m.0), gb(m.1))),
            format!("{}  {}", or_na(g.temp, "\u{b0}C"), or_na(g.watts, " W")), or_na(g.clock, " MHz")]),
    ];
    let [t0, t1] = c.theme;
    for (i, (title, name, percent, lines)) in cards.iter().enumerate() {
        let cx = x + i as f32 * 129.0;
        let colour = mix(t0, t1, i as f32 / 2.0);
        c.rect(cx, y, 122.0, 178.0, 16.0, WHITE, 0.06 * a);
        c.text(title, cx + 8.0, y + 6.0, 40.0, 24.0, Font::Body, Align::Left, colour, a);
        c.text(&or_na(*percent, "%"), cx + 44.0, y + 6.0, 70.0, 24.0, Font::Title, Align::Right, WHITE, a);
        c.text(name, cx + 8.0, y + 32.0, 106.0, 16.0, Font::Small, Align::Left, GRAY, a);
        c.graph(&st.history[i], cx + 8.0, y + 54.0, 106.0, 58.0, colour, a);
        for (j, line) in lines.iter().enumerate() {
            c.text(line, cx + 8.0, y + 120.0 + j as f32 * 18.0, 106.0, 18.0, Font::Small, Align::Left, WHITE, a);
        }
    }
}

/// Content of the expanded panel; `slide` is the page transition offset.
pub fn expanded(c: &mut Canvas, v: &View, x: f32, y: f32, slide: f32, a: f32) {
    const DAYS: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
    const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let st = v.stats;
    let accent = v.accent;
    for i in 0..PAGES.len() {
        let on = i == v.page;
        c.rect(x + 176.0 + i as f32 * 15.0, y + 222.0, 8.0, 8.0, 4.0, if on { accent } else { WHITE }, a * if on { 1.0 } else { 0.25 });
    }
    let a = a * (1.0 - slide.abs() / 80.0).clamp(0.0, 1.0);
    let x = x + slide;
    c.text(PAGES[v.page], x + PAD, y + 12.0, 250.0, 20.0, Font::Small, Align::Left, GRAY, a);
    let hot = |h: Hit| v.hover == Some(h);
    for (h, r) in controls(v.page) {
        if hot(h) && !matches!(h, Hit::Seek | Hit::Volume | Hit::Bright | Hit::Theme | Hit::Mute) {
            c.rect(x + r[0], y + r[1], r[2], r[3], r[2].min(r[3]) / 2.0, WHITE, 0.13 * a);
        }
    }
    match v.page {
        0 => {
            let Some(t) = v.track else {
                c.text("Nothing is playing", x, y + 90.0, OPEN_W, 30.0, Font::Title, Align::Center, WHITE, a);
                return;
            };
            cover(c, v, x + PAD, y + 42.0, 72.0, 14.0, a);
            c.text(&t.title, x + 108.0, y + 52.0, 260.0, 24.0, Font::Title, Align::Left, WHITE, a);
            c.text(&t.artist, x + 108.0, y + 80.0, 260.0, 20.0, Font::Small, Align::Left, GRAY, a);
            equaliser(c, x + 382.0, y + 78.0, t.playing, v.clock, a);
            let pos = v.drag_seek.map_or(t.position(), |f| f as f64 * t.duration);
            let frac = if t.duration > 0.0 { (pos / t.duration) as f32 } else { 0.0 };
            slider(c, x + PAD, y + 137.0, 380.0, frac, accent, t.can_seek && hot(Hit::Seek), a);
            c.text(&time(pos), x + PAD, y + 147.0, 70.0, 16.0, Font::Small, Align::Left, GRAY, a);
            let total = if t.duration > 0.0 { time(t.duration) } else { "Live".into() };
            c.text(&total, x + 330.0, y + 147.0, 70.0, 16.0, Font::Small, Align::Right, GRAY, a);
            let (mx, my) = (x + 210.0, y + 188.0);
            for d in [-1.0f32, 1.0] {
                let cx = mx + d * 52.0;
                c.triangle([(cx - d * 6.0, my - 7.0), (cx + d * 4.0, my), (cx - d * 6.0, my + 7.0)], WHITE, a);
                c.rect(cx + d * 5.0 - 1.5, my - 7.0, 3.0, 14.0, 1.0, WHITE, a);
            }
            c.gradient(mx - 20.0, my - 20.0, 40.0, 40.0, a);
            if t.playing {
                c.rect(mx - 6.0, my - 7.0, 4.0, 14.0, 1.0, WHITE, a);
                c.rect(mx + 2.0, my - 7.0, 4.0, 14.0, 1.0, WHITE, a);
            } else {
                c.triangle([(mx - 4.0, my - 8.0), (mx + 8.0, my), (mx - 4.0, my + 8.0)], WHITE, a);
            }
        }
        1 => dashboard(c, st, x + PAD, y + 36.0, a),
        2 => {
            let half = if st.time.wHour < 12 { "AM" } else { "PM" };
            c.text(&format!("{} {half}", clock(st)), x, y + 60.0, OPEN_W, 44.0, Font::Clock, Align::Center, WHITE, a);
            let date = format!("{}, {} {} {}", DAYS[st.time.wDayOfWeek as usize % 7], st.time.wDay, MONTHS[(st.time.wMonth.max(1) as usize - 1) % 12], st.time.wYear);
            c.text(&date, x, y + 112.0, OPEN_W, 24.0, Font::Body, Align::Center, GRAY, a);
            let battery = match st.battery { Some((p, true)) => format!("Charging {p}%"), Some((p, false)) => format!("Battery {p}%"), None => "AC power".into() };
            c.text(&battery, x, y + 160.0, OPEN_W, 20.0, Font::Body, Align::Center, accent, a);
        }
        3 => {
            match v.volume {
                Some((l, muted)) => {
                    pill(c, x + PAD, y + 46.0, if muted { 0.0 } else { l }, accent, hot(Hit::Volume), &format!("{:.0}%", l * 100.0), a);
                    speaker(c, x + 40.0, y + 65.0, muted, l, a);
                }
                None => c.text("No audio output device", x + PAD, y + 55.0, 380.0, 20.0, Font::Small, Align::Left, GRAY, a),
            }
            match v.brightness {
                Some(b) => {
                    pill(c, x + PAD, y + 94.0, b as f32 / 100.0, accent, hot(Hit::Bright), &format!("{b}%"), a);
                    sun(c, x + 40.0, y + 113.0, a);
                }
                None => c.text("Brightness control not supported by this display", x + PAD, y + 103.0, 380.0, 20.0, Font::Small, Align::Left, GRAY, a),
            }
            let cy = y + 174.0;
            let state = if v.focus.running() { "Focusing" } else if v.focus.active() { "Paused" } else { "Focus Mode" };
            c.text(state, x + PAD, cy - 10.0, 120.0, 20.0, Font::Body, Align::Left, WHITE, a);
            if v.focus.active() {
                slider(c, x + PAD, cy + 16.0, 120.0, v.focus.fraction(), accent, false, a);
                c.rect(x + 336.0, cy - 6.0, 12.0, 12.0, 2.5, WHITE, a);
            } else {
                for (bx, plus) in [(204.0, false), (298.0, true)] {
                    c.line(x + bx - 5.0, cy, x + bx + 5.0, cy, 1.8, WHITE, a);
                    if plus { c.line(x + bx, cy - 5.0, x + bx, cy + 5.0, 1.8, WHITE, a); }
                }
            }
            c.text(&v.focus.label(), x + 218.0, cy - 11.0, 66.0, 22.0, Font::Title, Align::Center, WHITE, a);
            c.gradient(x + 368.0, cy - 15.0, 30.0, 30.0, a);
            let bx = x + 383.0;
            if v.focus.running() {
                c.rect(bx - 5.0, cy - 6.0, 3.5, 12.0, 1.0, WHITE, a);
                c.rect(bx + 1.5, cy - 6.0, 3.5, 12.0, 1.0, WHITE, a);
            } else {
                c.triangle([(bx - 3.5, cy - 6.5), (bx + 6.0, cy), (bx - 3.5, cy + 6.5)], WHITE, a);
            }
        }
        _ => {
            c.text("Gradient theme", x + PAD, y + 48.0, 200.0, 20.0, Font::Body, Align::Left, WHITE, a);
            for (i, (name, colour)) in THEMES.iter().enumerate() {
                let cx = x + PAD + i as f32 * 380.0 / 6.0 + 380.0 / 12.0;
                if colour[0] == accent {
                    c.rect(cx - 20.0, y + 82.0, 40.0, 40.0, 20.0, WHITE, a);
                    c.text(name, x, y + 140.0, OPEN_W, 20.0, Font::Body, Align::Center, WHITE, a);
                }
                c.rect_grad(cx - 16.0, y + 86.0, 32.0, 32.0, 16.0, *colour, a);
            }
        }
    }
}
