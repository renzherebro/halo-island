//! Island layout: what each state looks like and where the controls are.
//! All coordinates are logical pixels.
use crate::update::{self, Release};
use crate::draw::*;
use crate::focus::Focus;
use crate::media::{Track, ART};
use crate::settings::{Config, MAX_GOALS, PANEL_SIZES};
use crate::system::Stats;
use std::sync::Arc;

pub const CANVAS_W: f32 = 700.0;
pub const CANVAS_H: f32 = 365.0;
pub const OPEN_W: f32 = 540.0;
pub const OPEN_H: f32 = 270.0;

pub const MUSIC: usize = 0;
pub const FOCUS: usize = 1;
pub const CONTROLS: usize = 2;
pub const STATS: usize = 3;
pub const SETTINGS: usize = 4;
pub const TIME: usize = 5;
/// Shown only when a newer version exists; not in the navigation bar.
pub const UPDATE: usize = 6;
/// Manual update check, opened from Settings.
pub const UPDATES: usize = 7;
pub const NOTIFY: usize = 8;
pub const NOTIFY_SET: usize = 9;
pub const LAUNCHER: usize = 10;

pub const THEMES: [(&str, [[f32; 3]; 2]); 8] = [
    ("Cyan & Violet", [[0.0, 200.0, 245.0], [139.0, 92.0, 246.0]]),
    ("Ocean Blue", [[6.0, 182.0, 212.0], [37.0, 99.0, 235.0]]),
    ("Emerald", [[16.0, 185.0, 129.0], [13.0, 148.0, 178.0]]),
    ("Crimson", [[225.0, 45.0, 75.0], [162.0, 28.0, 120.0]]),
    ("Sunset", [[245.0, 130.0, 40.0], [219.0, 50.0, 140.0]]),
    ("Monochrome", [[190.0, 190.0, 198.0], [120.0, 120.0, 132.0]]),
    (
        "Aurora Purple",
        [[124.0, 92.0, 255.0], [192.0, 80.0, 230.0]],
    ),
    ("Halo Pink", [[255.0, 92.0, 168.0], [190.0, 80.0, 240.0]]),
];

pub const PALETTE: [(&str, [f32; 3]); 10] = [
    ("Cyan", [0.0, 200.0, 245.0]),
    ("Blue", [59.0, 130.0, 246.0]),
    ("Violet", [139.0, 92.0, 246.0]),
    ("Magenta", [217.0, 70.0, 239.0]),
    ("Pink", [255.0, 92.0, 168.0]),
    ("Red", [239.0, 68.0, 68.0]),
    ("Orange", [249.0, 115.0, 22.0]),
    ("Amber", [245.0, 180.0, 40.0]),
    ("Green", [34.0, 197.0, 94.0]),
    ("Silver", [180.0, 184.0, 196.0]),
];

pub fn colours(c: &Config) -> [[f32; 3]; 2] {
    let pair = THEMES.get(c.theme).map_or_else(
        || {
            [
                PALETTE[c.primary % PALETTE.len()].1,
                PALETTE[c.secondary % PALETTE.len()].1,
            ]
        },
        |t| t.1,
    );
    if c.solid {
        [pair[0], pair[0]]
    } else {
        pair
    }
}

/// Short name for a Windows media app id.
pub fn app_name(id: &str) -> String {
    let low = id.to_lowercase();
    for (part, name) in [
        ("spotify", "Spotify"),
        ("msedge", "Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("zunemusic", "Media Player"),
        ("applemusic", "Apple Music"),
        ("discord", "Discord"),
    ] {
        if low.contains(part) {
            return name.into();
        }
    }
    let base = id.split('!').next().unwrap_or(id).trim_end_matches(".exe");
    base.rsplit(['.', '\\']).next().unwrap_or(base).to_string()
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    UpdateBadge,
    UpdateNow,
    UpdateLater,
    CheckNow,
    Note(u8),
    NotifySet(u8),
    NotifyApp(u8),
    App(u8),
    Pin(u8),
    ClearRecent,
    Shortcut,
    Prev,
    Play,
    Next,
    Seek,
    Mute,
    Source,
    Volume,
    Bright,
    Display,
    Ring,
    Preset(u32),
    Start,
    Stop,
    GoalToggle(usize),
    GoalRemove(usize),
    GoalAdd,
    QuickPlay,
    QuickNext,
    Lock,
    Shot,
    Studio,
    Nav(usize),
    Header,
    Setting(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub enum Notice {
    Volume,
    Brightness,
    Charging,
    FocusDone,
    Track,
    Update,
    Message,
}

/// What the brightness slider is able to do on the chosen display.
#[derive(Clone, Copy, PartialEq)]
pub enum Light {
    Checking,
    Hardware(i32),
    Software(i32),
    Unsupported,
}

impl Light {
    pub fn percent(self) -> Option<i32> {
        match self {
            Light::Hardware(p) | Light::Software(p) => Some(p),
            _ => None,
        }
    }
}

pub struct View<'a> {
    pub launcher: &'a crate::launcher::Launcher,
    pub notes: &'a crate::notify_ui::Center,
    /// A newer release the user has not postponed.
    pub update: Option<&'a Release>,
    pub check_status: &'a str,
    pub notes_scroll: usize,
    /// State, bytes received and bytes expected.
    pub download: Option<(update::State, u64, u64)>,
    pub cfg: &'a Config,
    pub stats: &'a Stats,
    pub focus: &'a Focus,
    pub track: Option<&'a Track>,
    pub old_art: Option<&'a Arc<Vec<u8>>>,
    /// 0..1 crossfade after a track change.
    pub fade: f32,
    pub volume: Option<(f32, bool)>,
    /// Slider positions, eased towards the real values.
    pub volume_shown: f32,
    pub light: Light,
    pub light_shown: f32,
    pub display: (usize, usize),
    pub peak: f32,
    pub notice: Option<Notice>,
    pub hover: Option<Hit>,
    pub drag_seek: Option<f32>,
    pub page: usize,
    /// Position of the highlight in the navigation bar, in icon slots.
    pub nav: f32,
    /// Goal being typed.
    pub editing: Option<&'a str>,
    pub startup_failed: bool,
    pub reset_armed: bool,
    /// Seconds since start, for animation.
    pub clock: f32,
}

pub fn pages(c: &Config) -> Vec<usize> {
    [MUSIC, FOCUS, CONTROLS, STATS, LAUNCHER, SETTINGS]
        .into_iter()
        .filter(|&p| p != STATS || c.show_stats)
        .collect()
}

fn nav_rect(slot: usize, count: usize) -> [f32; 4] {
    let left = (OPEN_W - count as f32 * 36.0) / 2.0;
    [left + slot as f32 * 36.0, 236.0, 36.0, 26.0]
}

pub const SETTING_COUNT: usize = 20;
fn setting_rect(i: usize) -> [f32; 4] {
    let (col, row) = (i / 10, i % 10);
    [
        24.0 + col as f32 * 250.0,
        34.0 + row as f32 * 20.0,
        242.0,
        19.0,
    ]
}

/// Clickable rectangles of one page, relative to the panel; earlier entries win.
pub fn controls(page: usize, c: &Config, displays: usize) -> Vec<(Hit, [f32; 4])> {
    // The badge does nothing unless there is an update.
    let mut list = vec![
        (Hit::Header, [190.0, 6.0, 160.0, 22.0]),
        (Hit::UpdateBadge, [108.0, 8.0, 64.0, 20.0]),
    ];
    let order = pages(c);
    list.extend(
        order
            .iter()
            .enumerate()
            .map(|(i, &p)| (Hit::Nav(p), nav_rect(i, order.len()))),
    );
    match page {
        MUSIC => list.extend([
            (Hit::Source, [114.0, 94.0, 220.0, 20.0]),
            (Hit::Seek, [76.0, 126.0, 388.0, 24.0]),
            (Hit::Prev, [190.0, 174.0, 36.0, 36.0]),
            (Hit::Play, [248.0, 170.0, 44.0, 44.0]),
            (Hit::Next, [314.0, 174.0, 36.0, 36.0]),
            (Hit::Mute, [478.0, 176.0, 32.0, 32.0]),
        ]),
        FOCUS => {
            list.push((Hit::Ring, [68.0, 46.0, 128.0, 128.0]));
            for (i, m) in [15, 25, 45].into_iter().enumerate() {
                list.push((Hit::Preset(m), [28.0 + i as f32 * 48.0, 190.0, 44.0, 24.0]));
            }
            list.extend([
                (Hit::Start, [180.0, 190.0, 30.0, 24.0]),
                (Hit::Stop, [216.0, 190.0, 30.0, 24.0]),
            ]);
            for i in 0..c.goals.len().min(MAX_GOALS) {
                let y = 60.0 + i as f32 * 30.0;
                list.push((Hit::GoalRemove(i), [494.0, y + 2.0, 22.0, 24.0]));
                list.push((Hit::GoalToggle(i), [278.0, y, 214.0, 28.0]));
            }
            if c.goals.len() < MAX_GOALS {
                list.push((
                    Hit::GoalAdd,
                    [278.0, 60.0 + c.goals.len() as f32 * 30.0, 238.0, 28.0],
                ));
            }
        }
        CONTROLS => {
            list.extend([
                (Hit::Bright, [24.0, 42.0, 492.0, 40.0]),
                (Hit::Volume, [24.0, 94.0, 492.0, 40.0]),
            ]);
            for (i, h) in [
                Hit::QuickPlay,
                Hit::QuickNext,
                Hit::Lock,
                Hit::Shot,
                Hit::Studio,
            ]
            .into_iter()
            .enumerate()
            {
                list.push((h, [50.0 + i as f32 * 92.0, 148.0, 72.0, 56.0]));
            }
            if displays > 1 {
                list.push((Hit::Display, [200.0, 210.0, 140.0, 20.0]));
            }
        }
        UPDATE => list.extend([
            (Hit::UpdateNow, [150.0, 196.0, 136.0, 30.0]),
            (Hit::UpdateLater, [298.0, 196.0, 92.0, 30.0]),
        ]),
        UPDATES => list.push((Hit::CheckNow, [206.0, 198.0, 128.0, 28.0])),
        LAUNCHER => list.extend(crate::launcher_ui::controls()),
        NOTIFY => list.extend(crate::notify_ui::panel_controls()),
        NOTIFY_SET => list.extend(crate::notify_ui::option_controls(c)),
        SETTINGS => list.extend((0..SETTING_COUNT).map(|i| (Hit::Setting(i), setting_rect(i)))),
        _ => {}
    }
    list
}

fn time(s: f64) -> String {
    let s = s.max(0.0) as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

const DAYS: [&str; 7] = [
    "Sunday",
    "Monday",
    "Tuesday",
    "Wednesday",
    "Thursday",
    "Friday",
    "Saturday",
];
const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

fn clock(stats: &Stats) -> String {
    let h = match stats.time.wHour % 12 {
        0 => 12,
        h => h,
    };
    format!(
        "{h}:{:02} {}",
        stats.time.wMinute,
        if stats.time.wHour < 12 { "AM" } else { "PM" }
    )
}

fn short_date(st: &Stats) -> String {
    format!(
        "{}, {} {}",
        &DAYS[st.time.wDayOfWeek as usize % 7][..3],
        st.time.wDay,
        &MONTHS[(st.time.wMonth.max(1) as usize - 1) % 12][..3]
    )
}

// ---- icons, each centred on (x, y) ----

fn speaker(c: &mut Canvas, x: f32, y: f32, muted: bool, level: f32, ink: Rgb, a: f32) {
    c.rect(x - 8.0, y - 3.0, 5.0, 6.0, 1.0, ink, a);
    c.triangle(
        [(x - 6.0, y), (x + 1.0, y - 7.0), (x + 1.0, y + 7.0)],
        ink,
        a,
    );
    if muted {
        c.line(x + 4.0, y - 3.5, x + 10.0, y + 3.5, 1.6, ink, a);
        c.line(x + 10.0, y - 3.5, x + 4.0, y + 3.5, 1.6, ink, a);
    } else {
        c.line(x + 4.5, y - 3.0, x + 4.5, y + 3.0, 1.6, ink, a);
        if level > 0.5 {
            c.line(x + 8.5, y - 5.5, x + 8.5, y + 5.5, 1.6, ink, a);
        }
    }
}

fn sun(c: &mut Canvas, x: f32, y: f32, ink: Rgb, a: f32) {
    c.rect(x - 3.5, y - 3.5, 7.0, 7.0, 3.5, ink, a);
    for i in 0..8 {
        let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        c.line(
            x + k * 6.0,
            y + s * 6.0,
            x + k * 8.0,
            y + s * 8.0,
            1.5,
            ink,
            a,
        );
    }
}

fn play_icon(c: &mut Canvas, x: f32, y: f32, playing: bool, ink: Rgb, a: f32) {
    if playing {
        c.rect(x - 5.5, y - 7.0, 4.0, 14.0, 1.0, ink, a);
        c.rect(x + 1.5, y - 7.0, 4.0, 14.0, 1.0, ink, a);
    } else {
        c.triangle(
            [(x - 4.0, y - 8.0), (x + 8.0, y), (x - 4.0, y + 8.0)],
            ink,
            a,
        );
    }
}

fn skip_icon(c: &mut Canvas, x: f32, y: f32, forward: bool, a: f32) {
    let d = if forward { 1.0 } else { -1.0 };
    // Triangle points must run clockwise for both directions.
    let p = if forward {
        [(x - 6.0, y - 7.0), (x + 4.0, y), (x - 6.0, y + 7.0)]
    } else {
        [(x + 6.0, y - 7.0), (x + 6.0, y + 7.0), (x - 4.0, y)]
    };
    c.triangle(p, WHITE, a);
    c.rect(x + d * 5.0 - 1.5, y - 7.0, 3.0, 14.0, 1.0, WHITE, a);
}

fn page_icon(c: &mut Canvas, page: usize, x: f32, y: f32, ink: Rgb, a: f32) {
    match page {
        LAUNCHER => {
            // Magnifying glass: an eight-sided lens and a handle.
            let p = [(-6.0, -3.0), (-3.5, -5.5), (0.0, -5.5), (2.5, -3.0), (2.5, 0.5), (0.0, 3.0), (-3.5, 3.0), (-6.0, 0.5)];
            for i in 0..8 {
                let (a0, a1) = (p[i], p[(i + 1) % 8]);
                c.line(x + a0.0, y + a0.1, x + a1.0, y + a1.1, 1.5, ink, a);
            }
            c.line(x + 1.5, y + 2.0, x + 6.0, y + 6.5, 2.0, ink, a);
        }
        MUSIC => {
            c.rect(x - 6.0, y + 1.0, 6.0, 5.0, 2.5, ink, a);
            c.line(x - 0.8, y + 3.0, x - 0.8, y - 6.0, 1.5, ink, a);
            c.line(x - 0.8, y - 6.0, x + 5.0, y - 4.0, 2.0, ink, a);
        }
        FOCUS => {
            for (dx, dy) in [(0.0, -1.0), (1.0, 0.0), (0.0, 1.0), (-1.0, 0.0)] {
                c.line(
                    x + dx * 4.0,
                    y + dy * 4.0,
                    x + dx * 7.0,
                    y + dy * 7.0,
                    1.5,
                    ink,
                    a,
                );
            }
            c.rect(x - 2.5, y - 2.5, 5.0, 5.0, 2.5, ink, a);
        }
        CONTROLS => {
            for (dy, knob) in [(-3.5, 2.5), (3.5, -2.5)] {
                c.line(x - 7.0, y + dy, x + 7.0, y + dy, 1.5, ink, a);
                c.rect(x + knob - 2.5, y + dy - 2.5, 5.0, 5.0, 2.5, ink, a);
            }
        }
        STATS => {
            for (i, h) in [6.0, 11.0, 8.0].into_iter().enumerate() {
                c.rect(x - 6.5 + i as f32 * 5.0, y + 5.5 - h, 3.0, h, 1.0, ink, a);
            }
        }
        _ => {
            for i in 0..8 {
                let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                c.line(
                    x + k * 3.5,
                    y + s * 3.5,
                    x + k * 6.5,
                    y + s * 6.5,
                    2.2,
                    ink,
                    a,
                );
            }
            c.rect(x - 4.0, y - 4.0, 8.0, 8.0, 4.0, ink, a);
            c.rect(x - 1.5, y - 1.5, 3.0, 3.0, 1.5, [10.0, 10.0, 14.0], a);
        }
    }
}

fn battery_icon(c: &mut Canvas, x: f32, y: f32, percent: u8, charging: bool, a: f32) {
    c.rect(x, y - 5.0, 19.0, 10.0, 3.0, WHITE, 0.3 * a);
    c.rect(x + 20.0, y - 2.0, 2.0, 4.0, 1.0, WHITE, 0.3 * a);
    let ink = if charging { GREEN } else { WHITE };
    c.rect(
        x + 2.0,
        y - 3.0,
        15.0 * percent as f32 / 100.0,
        6.0,
        1.5,
        ink,
        a,
    );
}

fn cover(c: &mut Canvas, v: &View, x: f32, y: f32, size: f32, r: f32, a: f32) {
    // Placeholder (also the base of the crossfade): gradient tile with a note.
    let art = v.track.and_then(|t| t.art.as_ref());
    if art.is_none() || v.fade < 1.0 {
        c.rect(x, y, size, size, r, [34.0, 32.0, 52.0], a);
        page_icon(c, MUSIC, x + size / 2.0, y + size / 2.0, c.theme[1], a);
    }
    if let Some(old) = v.old_art {
        if v.fade < 1.0 {
            c.image(old, ART, x, y, size, r, a * (1.0 - v.fade));
        }
    }
    if let Some(p) = art {
        c.image(p, ART, x, y, size, r, a * v.fade);
    }
}

/// Bars follow the loudness of the system output while music plays.
fn equaliser(c: &mut Canvas, x: f32, y: f32, v: &View, a: f32) {
    let playing = v.track.is_some_and(|t| t.playing);
    let [t0, t1] = c.theme;
    for i in 0..5 {
        let wobble = 0.55
            + 0.45
                * (v.clock * (7.0 + i as f32 * 1.9) + i as f32 * 2.1)
                    .sin()
                    .abs();
        let h = if playing {
            3.0 + 16.0 * v.peak.sqrt() * wobble
        } else {
            3.0
        };
        c.rect(
            x + i as f32 * 5.0,
            y - h / 2.0,
            3.0,
            h,
            1.5,
            mix(t0, t1, i as f32 / 4.0),
            a,
        );
    }
}

/// Content of the small (hover / notification) island.
pub fn compact(c: &mut Canvas, v: &View, x: f32, y: f32, w: f32, h: f32, a: f32) {
    let cy = y + h / 2.0;
    let level = |c: &mut Canvas, value: f32, label: String| {
        let (sx, sw) = (x + 46.0, w - 108.0);
        c.rect(sx, cy - 4.0, sw, 8.0, 4.0, WHITE, 0.12 * a);
        c.gradient(sx, cy - 4.0, (sw * value).max(8.0), 8.0, a);
        c.text(
            &label,
            x + w - 58.0,
            y,
            44.0,
            h,
            Font::Body,
            Align::Right,
            WHITE,
            a,
        );
    };
    match v.notice {
        Some(Notice::Message) => crate::notify_ui::popup(c, v.notes, x, y, w, h, a),
        Some(Notice::Volume) => {
            if let Some((l, muted)) = v.volume {
                speaker(c, x + 24.0, cy, muted, l, WHITE, a);
                level(
                    c,
                    if muted { 0.0 } else { v.volume_shown },
                    if muted {
                        "Mute".into()
                    } else {
                        format!("{:.0}%", l * 100.0)
                    },
                );
            }
        }
        Some(Notice::Brightness) => {
            if let Some(b) = v.light.percent() {
                sun(c, x + 24.0, cy, WHITE, a);
                level(c, v.light_shown, format!("{b}%"));
            }
        }
        Some(Notice::Charging) => {
            let p = v.stats.battery.map_or(0, |b| b.0);
            battery_icon(c, x + 20.0, cy, p, true, a);
            c.text(
                &format!("Charging  {p}%"),
                x,
                y,
                w,
                h,
                Font::Body,
                Align::Center,
                WHITE,
                a,
            );
        }
        Some(Notice::Update) => {
            if v.update.is_none() {
                c.text("Update was not installed", x, y, w, h, Font::Body, Align::Center, WHITE, a);
            }
            if let Some(r) = v.update {
                c.rect(x + 18.0, cy - 4.0, 8.0, 8.0, 4.0, c.theme[0], a);
                let label = format!("Update {} available", r.version);
                c.text(&label, x, y, w, h, Font::Body, Align::Center, WHITE, a);
            }
        }
        Some(Notice::FocusDone) => c.text(
            "Focus complete. Time for a break.",
            x,
            y,
            w,
            h,
            Font::Body,
            Align::Center,
            c.theme[0],
            a,
        ),
        _ => {
            if let Some(t) = v.track {
                cover(c, v, x + 8.0, cy - 14.0, 28.0, 8.0, a);
                c.text(
                    &t.title,
                    x + 46.0,
                    y,
                    w - 110.0,
                    h,
                    Font::Body,
                    Align::Left,
                    WHITE,
                    a,
                );
                if v.focus.active() {
                    c.text(
                        &v.focus.label(),
                        x + w - 64.0,
                        y,
                        50.0,
                        h,
                        Font::Body,
                        Align::Right,
                        c.theme[0],
                        a,
                    );
                } else {
                    equaliser(c, x + w - 40.0, cy, v, a);
                }
            } else {
                c.text(
                    &clock(v.stats),
                    x + 18.0,
                    y,
                    90.0,
                    h,
                    Font::Body,
                    Align::Left,
                    WHITE,
                    a,
                );
                if v.focus.active() {
                    c.text(
                        &v.focus.label(),
                        x + w - 76.0,
                        y,
                        60.0,
                        h,
                        Font::Body,
                        Align::Right,
                        c.theme[0],
                        a,
                    );
                } else {
                    c.text(
                        &short_date(v.stats),
                        x + w - 138.0,
                        y,
                        120.0,
                        h,
                        Font::Body,
                        Align::Right,
                        GRAY,
                        a,
                    );
                }
            }
        }
    }
}

/// The large pill slider: icon inside on the left, percentage inside on the right.
fn pill(c: &mut Canvas, y: f32, x: f32, value: f32, hot: bool, a: f32) -> Rgb {
    let (w, h) = (492.0, 40.0);
    c.rect(
        x,
        y,
        w,
        h,
        h / 2.0,
        if hot {
            [50.0, 49.0, 58.0]
        } else {
            [38.0, 37.0, 45.0]
        },
        a,
    );
    let fill = (w * value.clamp(0.0, 1.0)).max(h);
    c.gradient(x, y, fill, h, a);
    if fill > w - 110.0 {
        [12.0, 12.0, 18.0]
    } else {
        WHITE
    }
}

fn controls_page(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    let hot = |h: Hit| v.hover == Some(h);
    let ink = [12.0, 12.0, 18.0];
    match v.light {
        Light::Hardware(p) | Light::Software(p) => {
            let text_ink = pill(c, y + 42.0, x + 24.0, v.light_shown, hot(Hit::Bright), a);
            sun(c, x + 46.0, y + 62.0, ink, a);
            let kind = if matches!(v.light, Light::Software(_)) {
                "Software dimming"
            } else {
                "Hardware"
            };
            c.text(
                &format!("{kind}   {p}%"),
                x + 300.0,
                y + 42.0,
                200.0,
                40.0,
                Font::Body,
                Align::Right,
                text_ink,
                a,
            );
        }
        other => {
            c.rect(x + 24.0, y + 42.0, 492.0, 40.0, 20.0, [38.0, 37.0, 45.0], a);
            let message = if other == Light::Checking {
                "Checking brightness support..."
            } else {
                "No hardware control. Turn on software dimming in Settings."
            };
            c.text(
                message,
                x + 24.0,
                y + 42.0,
                492.0,
                40.0,
                Font::Small,
                Align::Center,
                GRAY,
                a,
            );
        }
    }
    match v.volume {
        Some((l, muted)) => {
            let text_ink = pill(
                c,
                y + 94.0,
                x + 24.0,
                if muted { 0.0 } else { v.volume_shown },
                hot(Hit::Volume),
                a,
            );
            speaker(
                c,
                x + 46.0,
                y + 114.0,
                muted,
                l,
                if muted { WHITE } else { ink },
                a,
            );
            let label = if muted {
                "Muted".into()
            } else {
                format!("{:.0}%", l * 100.0)
            };
            c.text(
                &label,
                x + 420.0,
                y + 94.0,
                80.0,
                40.0,
                Font::Body,
                Align::Right,
                text_ink,
                a,
            );
        }
        None => c.text(
            "No audio output device",
            x + 24.0,
            y + 94.0,
            492.0,
            40.0,
            Font::Small,
            Align::Center,
            GRAY,
            a,
        ),
    }
    let playing = v.track.is_some_and(|t| t.playing);
    for (i, (h, name)) in [
        (Hit::QuickPlay, if playing { "Pause" } else { "Play" }),
        (Hit::QuickNext, "Next"),
        (Hit::Lock, "Lock"),
        (Hit::Shot, "Screenshot"),
        (Hit::Studio, "Studio"),
    ]
    .into_iter()
    .enumerate()
    {
        let bx = x + 50.0 + i as f32 * 92.0;
        let (cx, cy) = (bx + 36.0, y + 168.0);
        c.rect(
            cx - 18.0,
            cy - 18.0,
            36.0,
            36.0,
            18.0,
            WHITE,
            if hot(h) { 0.17 } else { 0.07 } * a,
        );
        match h {
            Hit::QuickPlay => play_icon(c, cx, cy, playing, WHITE, a),
            Hit::QuickNext => skip_icon(c, cx, cy, true, a),
            Hit::Lock => {
                c.rect(cx - 5.0, cy - 8.0, 10.0, 12.0, 5.0, WHITE, a);
                c.rect(cx - 2.5, cy - 5.5, 5.0, 8.0, 2.5, [30.0, 29.0, 36.0], a);
                c.rect(cx - 7.5, cy - 1.0, 15.0, 10.0, 2.5, WHITE, a);
            }
            Hit::Shot => {
                for (sx, sy) in [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    c.line(
                        cx + sx * 8.0,
                        cy + sy * 7.0,
                        cx + sx * 3.5,
                        cy + sy * 7.0,
                        1.6,
                        WHITE,
                        a,
                    );
                    c.line(
                        cx + sx * 8.0,
                        cy + sy * 7.0,
                        cx + sx * 8.0,
                        cy + sy * 2.5,
                        1.6,
                        WHITE,
                        a,
                    );
                }
                c.rect(cx - 2.5, cy - 2.5, 5.0, 5.0, 2.5, WHITE, a);
            }
            _ => {
                for (dx, dy) in [(-7.0, -7.0), (1.0, -7.0), (-7.0, 1.0), (1.0, 1.0)] {
                    c.rect(cx + dx, cy + dy, 6.0, 6.0, 1.5, WHITE, a);
                }
            }
        }
        c.text(
            name,
            bx - 6.0,
            y + 188.0,
            84.0,
            16.0,
            Font::Small,
            Align::Center,
            GRAY,
            a,
        );
    }
    if v.display.1 > 1 {
        if hot(Hit::Display) {
            c.rect(x + 200.0, y + 210.0, 140.0, 20.0, 10.0, WHITE, 0.1 * a);
        }
        c.text(
            &format!("Display {} of {}  >", v.display.0 + 1, v.display.1),
            x + 200.0,
            y + 210.0,
            140.0,
            20.0,
            Font::Small,
            Align::Center,
            GRAY,
            a,
        );
    }
}

fn music_page(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    let hot = |h: Hit| v.hover == Some(h);
    cover(c, v, x + 24.0, y + 38.0, 78.0, 16.0, a);
    let (title, artist) = match v.track {
        Some(t) => (t.title.as_str(), t.artist.as_str()),
        None => ("Nothing is playing", "Start music in any app"),
    };
    let artist = match v.track {
        Some(t) if t.video && artist.is_empty() => "Video",
        _ => artist,
    };
    c.text(
        title,
        x + 116.0,
        y + 44.0,
        350.0,
        24.0,
        Font::Title,
        Align::Left,
        WHITE,
        a,
    );
    c.text(
        artist,
        x + 116.0,
        y + 69.0,
        350.0,
        20.0,
        Font::Small,
        Align::Left,
        GRAY,
        a,
    );
    if let Some(t) = v.track {
        if hot(Hit::Source) {
            c.rect(x + 114.0, y + 94.0, 220.0, 20.0, 10.0, WHITE, 0.08 * a);
        }
        page_icon(c, MUSIC, x + 122.0, y + 104.0, c.theme[0], a);
        let how = if v.cfg.music_app.is_empty() {
            "Auto"
        } else {
            "Chosen"
        };
        c.text(
            &{
                // Browsers give no address, so a site is named only when the text says so.
                let text = format!("{} {}", t.title, t.artist).to_lowercase();
                let site = ["Instagram", "YouTube", "TikTok", "Facebook"]
                    .into_iter()
                    .find(|s| text.contains(&s.to_lowercase()));
                let name = match site {
                    Some(site) => format!("{site} in {}", app_name(&t.app)),
                    None => app_name(&t.app),
                };
                let kind = if t.video { "Video \u{b7} " } else { "" };
                format!("{kind}{name}  ({how})")
            },
            x + 134.0,
            y + 94.0,
            200.0,
            20.0,
            Font::Small,
            Align::Left,
            GRAY,
            a,
        );
        equaliser(c, x + 486.0, y + 74.0, v, a);
    }

    let (duration, position, playing) = v.track.map_or((0.0, 0.0, false), |t| {
        (
            t.duration,
            v.drag_seek.map_or(t.position(), |f| f as f64 * t.duration),
            t.playing,
        )
    });
    let frac = if duration > 0.0 {
        (position / duration).clamp(0.0, 1.0) as f32
    } else {
        0.0
    };
    let (lx, lw, ly) = (x + 76.0, 388.0, y + 138.0);
    c.rect(lx, ly - 2.0, lw, 4.0, 2.0, WHITE, 0.13 * a);
    if duration > 0.0 {
        // Waveform over the part already played.
        if playing {
            let [t0, t1] = c.theme;
            for i in 0..((lw * frac) / 6.0) as usize {
                let bx = lx + i as f32 * 6.0;
                let wave = (i as f32 * 0.9 + v.clock * 6.0).sin().abs()
                    * (i as f32 * 0.37 + 1.0).sin().abs();
                let h = 4.0 + 16.0 * v.peak.sqrt() * wave;
                c.rect(
                    bx,
                    ly - h / 2.0,
                    3.0,
                    h,
                    1.5,
                    mix(t0, t1, i as f32 * 6.0 / lw),
                    0.55 * a,
                );
            }
        }
        c.gradient(lx, ly - 2.0, (lw * frac).max(4.0), 4.0, a);
        if v.track.is_some_and(|t| t.can_seek) {
            c.rect(lx + lw * frac - 5.0, ly - 5.0, 10.0, 10.0, 5.0, WHITE, a);
        }
        c.text(
            &time(position),
            x + 24.0,
            ly - 9.0,
            46.0,
            18.0,
            Font::Small,
            Align::Left,
            GRAY,
            a,
        );
        c.text(
            &format!("-{}", time(duration - position)),
            x + 470.0,
            ly - 9.0,
            46.0,
            18.0,
            Font::Small,
            Align::Right,
            GRAY,
            a,
        );
    }

    let my = y + 192.0;
    for (h, cx, forward) in [(Hit::Prev, 208.0, false), (Hit::Next, 332.0, true)] {
        if hot(h) {
            c.rect(x + cx - 18.0, my - 18.0, 36.0, 36.0, 18.0, WHITE, 0.13 * a);
        }
        skip_icon(c, x + cx, my, forward, a);
    }
    let grow = if hot(Hit::Play) { 1.5 } else { 0.0 };
    c.rect(
        x + 248.0 - grow,
        my - 22.0 - grow,
        44.0 + grow * 2.0,
        44.0 + grow * 2.0,
        24.0,
        WHITE,
        a,
    );
    play_icon(c, x + 270.0, my, playing, [10.0, 10.0, 14.0], a);
    if let Some((l, muted)) = v.volume {
        if hot(Hit::Mute) {
            c.rect(x + 478.0, my - 16.0, 32.0, 32.0, 16.0, WHITE, 0.13 * a);
        }
        speaker(c, x + 494.0, my, muted, l, WHITE, a);
    }
}

fn focus_page(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    let hot = |h: Hit| v.hover == Some(h);
    let (cx, cy) = (x + 132.0, y + 110.0);
    c.ring(cx, cy, 62.0, 8.0, v.focus.fraction(), a);
    c.text(
        &v.focus.label(),
        cx - 56.0,
        cy - 24.0,
        112.0,
        34.0,
        Font::Clock,
        Align::Center,
        WHITE,
        a,
    );
    let state = if v.focus.running() {
        "Focus"
    } else if v.focus.active() {
        "Paused"
    } else if hot(Hit::Ring) {
        "Click to start"
    } else {
        "Focus"
    };
    c.text(
        state,
        cx - 56.0,
        cy + 10.0,
        112.0,
        18.0,
        Font::Small,
        Align::Center,
        GRAY,
        a,
    );
    for (i, m) in [15u32, 25, 45].into_iter().enumerate() {
        let bx = x + 28.0 + i as f32 * 48.0;
        if v.focus.minutes == m {
            c.gradient(bx, y + 190.0, 44.0, 24.0, 0.85 * a);
        } else {
            c.rect(
                bx,
                y + 190.0,
                44.0,
                24.0,
                12.0,
                WHITE,
                if hot(Hit::Preset(m)) { 0.16 } else { 0.07 } * a,
            );
        }
        c.text(
            &format!("{m}m"),
            bx,
            y + 190.0,
            44.0,
            24.0,
            Font::Small,
            Align::Center,
            WHITE,
            a,
        );
    }
    for (h, bx) in [(Hit::Start, 195.0), (Hit::Stop, 231.0)] {
        c.rect(
            x + bx - 15.0,
            y + 190.0,
            30.0,
            24.0,
            12.0,
            WHITE,
            if hot(h) { 0.16 } else { 0.07 } * a,
        );
    }
    play_icon(c, x + 195.0, y + 202.0, v.focus.running(), WHITE, 0.9 * a);
    c.rect(x + 226.0, y + 197.0, 10.0, 10.0, 2.0, WHITE, 0.9 * a);

    c.rect(x + 262.0, y + 40.0, 1.0, 178.0, 0.5, WHITE, 0.08 * a);
    c.text(
        "TODAY'S GOALS",
        x + 280.0,
        y + 36.0,
        140.0,
        20.0,
        Font::Small,
        Align::Left,
        GRAY,
        a,
    );
    let done = v.cfg.goals.iter().filter(|g| g.done).count();
    c.text(
        &format!("{done}/{}", v.cfg.goals.len()),
        x + 440.0,
        y + 36.0,
        74.0,
        20.0,
        Font::Body,
        Align::Right,
        c.theme[0],
        a,
    );
    for (i, goal) in v.cfg.goals.iter().enumerate().take(MAX_GOALS) {
        let gy = y + 60.0 + i as f32 * 30.0;
        let over = hot(Hit::GoalToggle(i)) || hot(Hit::GoalRemove(i));
        if over {
            c.rect(x + 278.0, gy, 238.0, 28.0, 9.0, WHITE, 0.06 * a);
        }
        if goal.done {
            c.gradient(x + 282.0, gy + 6.0, 16.0, 16.0, a);
            c.line(x + 286.0, gy + 14.0, x + 289.0, gy + 17.0, 1.8, WHITE, a);
            c.line(x + 289.0, gy + 17.0, x + 294.0, gy + 11.0, 1.8, WHITE, a);
        } else {
            c.rect(x + 282.0, gy + 6.0, 16.0, 16.0, 8.0, c.theme[0], a);
            c.rect(x + 283.8, gy + 7.8, 12.4, 12.4, 6.2, [12.0, 11.0, 17.0], a);
        }
        c.text(
            &goal.text,
            x + 308.0,
            gy,
            184.0,
            28.0,
            Font::Body,
            Align::Left,
            if goal.done { GRAY } else { WHITE },
            a,
        );
        if over {
            let (rx, ry) = (x + 505.0, gy + 14.0);
            let ink = if hot(Hit::GoalRemove(i)) { WHITE } else { GRAY };
            c.line(rx - 4.0, ry - 4.0, rx + 4.0, ry + 4.0, 1.5, ink, a);
            c.line(rx + 4.0, ry - 4.0, rx - 4.0, ry + 4.0, 1.5, ink, a);
        }
    }
    if v.cfg.goals.len() < MAX_GOALS {
        let gy = y + 60.0 + v.cfg.goals.len() as f32 * 30.0;
        match v.editing {
            Some(text) => {
                c.rect(x + 278.0, gy, 238.0, 28.0, 9.0, WHITE, 0.10 * a);
                let caret = if (v.clock * 2.0) as u32 % 2 == 0 {
                    "|"
                } else {
                    " "
                };
                // Show the end of long text so the caret stays visible.
                let chars: Vec<char> = text.chars().collect();
                let tail: String = chars[chars.len().saturating_sub(28)..].iter().collect();
                c.text(
                    &format!("{tail}{caret}"),
                    x + 290.0,
                    gy,
                    220.0,
                    28.0,
                    Font::Body,
                    Align::Left,
                    WHITE,
                    a,
                );
            }
            None => {
                let ink = if hot(Hit::GoalAdd) { WHITE } else { GRAY };
                c.text(
                    "+  Add goal",
                    x + 284.0,
                    gy,
                    200.0,
                    28.0,
                    Font::Body,
                    Align::Left,
                    ink,
                    a,
                );
            }
        }
    }
}

fn dashboard(c: &mut Canvas, st: &Stats, x: f32, y: f32, a: f32) {
    let gb = |b: u64| b as f32 / 1_073_741_824.0;
    let or_na = |v: Option<u32>, unit: &str| v.map_or("N/A".to_string(), |v| format!("{v}{unit}"));
    let g = &st.gpu_now;
    let clock_text = st.cpu_mhz.map_or("Clock N/A".to_string(), |m| {
        format!("{:.2} GHz", m as f32 / 1000.0)
    });
    let cards = [
        (
            "CPU",
            st.cpu_name.as_str(),
            (st.samples > 1).then_some(st.cpu),
            [
                format!("{} threads", st.threads),
                clock_text,
                "Temperature N/A".into(),
            ],
        ),
        (
            "RAM",
            "System memory",
            (st.samples > 0).then_some(st.ram),
            [
                format!("{:.1} GB used", gb(st.memory.0)),
                format!(
                    "{:.1} GB available",
                    gb(st.memory.1.saturating_sub(st.memory.0))
                ),
                format!("{:.1} GB total", gb(st.memory.1)),
            ],
        ),
        (
            "GPU",
            st.gpu_name(),
            g.usage,
            [
                g.memory.map_or("VRAM N/A".into(), |m| {
                    format!("VRAM {:.1} / {:.1} GB", gb(m.0), gb(m.1))
                }),
                format!("{}   {}", or_na(g.temp, "\u{b0}C"), or_na(g.watts, " W")),
                or_na(g.clock, " MHz"),
            ],
        ),
    ];
    let [t0, t1] = c.theme;
    for (i, (title, name, percent, lines)) in cards.iter().enumerate() {
        let cx = x + i as f32 * 166.0;
        let colour = mix(t0, t1, i as f32 / 2.0);
        c.rect(cx, y, 160.0, 192.0, 16.0, WHITE, 0.055 * a);
        c.text(
            title,
            cx + 10.0,
            y + 8.0,
            50.0,
            24.0,
            Font::Body,
            Align::Left,
            colour,
            a,
        );
        c.text(
            &or_na(*percent, "%"),
            cx + 60.0,
            y + 8.0,
            90.0,
            24.0,
            Font::Title,
            Align::Right,
            WHITE,
            a,
        );
        c.text(
            name,
            cx + 10.0,
            y + 34.0,
            140.0,
            16.0,
            Font::Small,
            Align::Left,
            GRAY,
            a,
        );
        c.graph(&st.history[i], cx + 10.0, y + 58.0, 140.0, 64.0, colour, a);
        for (j, line) in lines.iter().enumerate() {
            c.text(
                line,
                cx + 10.0,
                y + 130.0 + j as f32 * 18.0,
                140.0,
                18.0,
                Font::Small,
                Align::Left,
                WHITE,
                a,
            );
        }
    }
}

fn setting(v: &View, i: usize) -> (&'static str, String) {
    let c = v.cfg;
    let on = |b: bool| if b { "On" } else { "Off" }.to_string();
    let pick = |names: &[&str], i: u8| names[(i as usize).min(names.len() - 1)].to_string();
    match i {
        18 => ("Smart notifications", "Set up".into()),
        19 => ("Recent notifications", "View".into()),
        0 => (
            "Theme",
            THEMES.get(c.theme).map_or("Custom", |t| t.0).into(),
        ),
        1 => (
            "Primary colour",
            PALETTE[c.primary % PALETTE.len()].0.into(),
        ),
        2 => (
            "Secondary colour",
            PALETTE[c.secondary % PALETTE.len()].0.into(),
        ),
        3 => (
            "Accent style",
            if c.solid { "Solid" } else { "Gradient" }.into(),
        ),
        4 => ("Glow", pick(&["Off", "Low", "Medium", "High"], c.glow)),
        5 => (
            "Animation speed",
            pick(&["Slow", "Normal", "Fast"], c.speed),
        ),
        6 => ("Spring", pick(&["None", "Soft", "Bouncy"], c.bounce)),
        7 => ("Hover delay", pick(&["Short", "Normal", "Long"], c.hover)),
        8 => (
            "Default page",
            pick(
                &["Auto", "Music", "Focus", "Controls", "PC Stats"],
                c.default_page as u8,
            ),
        ),
        9 => (
            "Music source",
            if c.music_app.is_empty() {
                "Auto".into()
            } else {
                app_name(&c.music_app)
            },
        ),
        10 => (
            "Start with Windows",
            if v.startup_failed {
                "Failed".into()
            } else {
                on(c.start_with_windows)
            },
        ),
        11 => ("Show battery", on(c.show_battery)),
        12 => ("PC statistics", on(c.show_stats)),
        13 => ("Software dimming", on(c.software_dimming)),
        14 => ("Panel size", PANEL_SIZES[c.panel_size].0.into()),
        16 => ("Check for updates", "Check".into()),
        17 => ("Automatic updates", on(c.auto_update)),
        _ => (
            "Reset settings",
            if v.reset_armed {
                "Click again"
            } else {
                "Reset"
            }
            .into(),
        ),
    }
}

fn header(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    const NAMES: [&str; 11] = [
        "Music",
        "Focus",
        "Controls",
        "PC Stats",
        "Settings",
        "Time & Date",
        "Update",
        "Updates",
        "Notifications",
        "Smart Notifications",
        "Quick Launcher",
    ];
    c.text(
        NAMES[v.page],
        x + 24.0,
        y + 9.0,
        120.0,
        18.0,
        Font::Small,
        Align::Left,
        GRAY,
        a,
    );
    if v.update.is_some() && v.page != UPDATE {
        let lit = if v.hover == Some(Hit::UpdateBadge) { 1.0 } else { 0.8 };
        c.gradient(x + 108.0, y + 8.0, 64.0, 20.0, lit * a);
        c.text("Update", x + 108.0, y + 8.0, 64.0, 20.0, Font::Small, Align::Center, WHITE, a);
    }
    if v.hover == Some(Hit::Header) {
        c.rect(x + 190.0, y + 7.0, 160.0, 22.0, 11.0, WHITE, 0.08 * a);
    }
    c.text(
        &format!("{}   {}", short_date(v.stats), clock(v.stats)),
        x + 150.0,
        y + 9.0,
        240.0,
        18.0,
        Font::Body,
        Align::Center,
        WHITE,
        a,
    );
    let mut right = x + 516.0;
    if let (true, Some((p, charging))) = (v.cfg.show_battery, v.stats.battery) {
        battery_icon(c, right - 22.0, y + 18.0, p, charging, a);
        c.text(
            &format!("{p}%"),
            right - 66.0,
            y + 9.0,
            38.0,
            18.0,
            Font::Small,
            Align::Right,
            GRAY,
            a,
        );
        right -= 74.0;
    }
    if v.volume.is_some_and(|m| m.1) {
        speaker(c, right - 8.0, y + 18.0, true, 0.0, GRAY, a);
        right -= 26.0;
    }
    if v.focus.active() {
        c.rect(right - 8.0, y + 14.0, 8.0, 8.0, 4.0, c.theme[0], a);
    }
}

fn update_page(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    let Some(r) = v.update else { return };
    let title = format!("Version {} is available", r.version);
    c.text(&title, x + 24.0, y + 36.0, 492.0, 24.0, Font::Title, Align::Left, WHITE, a);
    let installed = format!("You have {}", crate::update::CURRENT);
    c.text(&installed, x + 24.0, y + 60.0, 492.0, 18.0, Font::Small, Align::Left, GRAY, a);
    c.rect(x + 24.0, y + 82.0, 492.0, 106.0, 12.0, WHITE, 0.05 * a);
    let all = crate::update::note_lines(&r.notes, 78, 200);
    if all.len() > 5 {
        c.text("Scroll for more", x + 316.0, y + 60.0, 200.0, 18.0, Font::Small, Align::Right, GRAY, if v.download.is_none() { a } else { 0.0 });
    }
    let first = v.notes_scroll.min(all.len().saturating_sub(5));
    let mut lines: Vec<String> = all.into_iter().skip(first).take(5).collect();
    if lines.is_empty() {
        lines.push("No release notes.".into());
    }
    for (i, line) in lines.iter().enumerate() {
        let ly = y + 86.0 + i as f32 * 20.0;
        c.text(line, x + 36.0, ly, 468.0, 20.0, Font::Small, Align::Left, WHITE, a);
    }
    let now = if v.hover == Some(Hit::UpdateNow) { 1.0 } else { 0.85 };
    let later = if v.hover == Some(Hit::UpdateLater) { 0.16 } else { 0.08 };
    let mut primary = "Update Now";
    let mut secondary = "Later";
    match &v.download {
        Some((update::State::Running, received, total)) => {
            // The bar takes the place of the first button; only Cancel stays.
            let percent = update::percent(*received, *total);
            let label = format!(
                "Downloading {percent}%  ({} of {})",
                update::megabytes(*received),
                update::megabytes(*total)
            );
            c.text(&label, x + 60.0, y + 190.0, 226.0, 20.0, Font::Small, Align::Left, WHITE, a);
            c.rect(x + 60.0, y + 214.0, 226.0, 8.0, 4.0, WHITE, 0.12 * a);
            if percent > 0 {
                let width = (226.0 * percent as f32 / 100.0).max(8.0);
                c.gradient(x + 60.0, y + 214.0, width, 8.0, a);
            }
            primary = "";
            secondary = "Cancel";
        }
        Some((update::State::Done, ..)) => {
            let note = "Installing. Halo Island will restart.";
            c.text(note, x + 150.0, y + 60.0, 366.0, 18.0, Font::Small, Align::Right, WHITE, a);
            primary = "";
        }
        Some((update::State::Failed(why), ..)) => {
            c.text(update::explain(why), x + 150.0, y + 60.0, 366.0, 18.0, Font::Small, Align::Right, WHITE, a);
            primary = "Try Again";
        }
        None => {}
    }
    if !primary.is_empty() {
        c.gradient(x + 150.0, y + 196.0, 136.0, 30.0, now * a);
        c.text(primary, x + 150.0, y + 196.0, 136.0, 30.0, Font::Body, Align::Center, WHITE, a);
    }
    c.rect(x + 298.0, y + 196.0, 92.0, 30.0, 15.0, WHITE, later * a);
    c.text(secondary, x + 298.0, y + 196.0, 92.0, 30.0, Font::Body, Align::Center, WHITE, a);
}

fn updates_page(c: &mut Canvas, v: &View, x: f32, y: f32, a: f32) {
    let installed = format!("You have {}", update::CURRENT);
    c.text(&installed, x + 24.0, y + 34.0, 492.0, 20.0, Font::Body, Align::Left, WHITE, a);
    c.text(v.check_status, x + 24.0, y + 54.0, 492.0, 20.0, Font::Small, Align::Left, c.theme[0], a);
    let lit = if v.hover == Some(Hit::CheckNow) { 1.0 } else { 0.85 };
    c.gradient(x + 206.0, y + 198.0, 128.0, 28.0, lit * a);
    c.text("Check now", x + 206.0, y + 198.0, 128.0, 28.0, Font::Body, Align::Center, WHITE, a);
}

/// Content of the expanded panel; `slide` is the page transition offset.
pub fn expanded(c: &mut Canvas, v: &View, x: f32, y: f32, slide: f32, a: f32) {
    let st = v.stats;
    header(c, v, x, y, a);

    let order = pages(v.cfg);
    let n = order.len();
    let bar = nav_rect(0, n);
    c.rect(
        x + bar[0] - 6.0,
        y + bar[1],
        n as f32 * 36.0 + 12.0,
        26.0,
        13.0,
        WHITE,
        0.06 * a,
    );
    if v.page != TIME && v.page != UPDATE && v.page != UPDATES && v.page != NOTIFY && v.page != NOTIFY_SET {
        c.gradient(
            x + bar[0] + v.nav * 36.0 + 3.0,
            y + bar[1] + 2.0,
            30.0,
            22.0,
            0.9 * a,
        );
    }
    for (i, &p) in order.iter().enumerate() {
        let r = nav_rect(i, n);
        let lit = p == v.page || v.hover == Some(Hit::Nav(p));
        page_icon(
            c,
            p,
            x + r[0] + 18.0,
            y + r[1] + 13.0,
            if lit { WHITE } else { GRAY },
            a,
        );
    }

    let a = a * (1.0 - slide.abs() / 80.0).clamp(0.0, 1.0);
    let x = x + slide;
    match v.page {
        MUSIC => music_page(c, v, x, y, a),
        FOCUS => focus_page(c, v, x, y, a),
        CONTROLS => controls_page(c, v, x, y, a),
        UPDATE => update_page(c, v, x, y, a),
        UPDATES => updates_page(c, v, x, y, a),
        LAUNCHER => crate::launcher_ui::page(c, v.launcher, v.cfg, v.hover, x, y, a),
        NOTIFY => crate::notify_ui::panel(c, v.notes, v.hover, x, y, a),
        NOTIFY_SET => crate::notify_ui::options(c, v.notes, v.cfg, v.hover, x, y, a),
        STATS => dashboard(c, st, x + 24.0, y + 36.0, a),
        SETTINGS => {
            for i in 0..SETTING_COUNT {
                let [sx, sy, sw, sh] = setting_rect(i);
                let over = v.hover == Some(Hit::Setting(i));
                c.rect(
                    x + sx,
                    y + sy,
                    sw,
                    sh,
                    8.0,
                    WHITE,
                    if over { 0.12 } else { 0.04 } * a,
                );
                let (name, value) = setting(v, i);
                c.text(
                    name,
                    x + sx + 10.0,
                    y + sy,
                    130.0,
                    sh,
                    Font::Small,
                    Align::Left,
                    WHITE,
                    a,
                );
                c.text(
                    &value,
                    x + sx + 130.0,
                    y + sy,
                    sw - 140.0,
                    sh,
                    Font::Small,
                    Align::Right,
                    c.theme[0],
                    a,
                );
            }
        }
        _ => {
            c.text(
                &clock(st),
                x,
                y + 62.0,
                OPEN_W,
                44.0,
                Font::Clock,
                Align::Center,
                WHITE,
                a,
            );
            let date = format!(
                "{}, {} {} {}",
                DAYS[st.time.wDayOfWeek as usize % 7],
                st.time.wDay,
                MONTHS[(st.time.wMonth.max(1) as usize - 1) % 12],
                st.time.wYear
            );
            c.text(
                &date,
                x,
                y + 118.0,
                OPEN_W,
                24.0,
                Font::Body,
                Align::Center,
                GRAY,
                a,
            );
            let battery = match st.battery {
                Some((p, true)) => format!("Charging {p}%"),
                Some((p, false)) => format!("Battery {p}%"),
                None => "No battery".into(),
            };
            c.text(
                &battery,
                x,
                y + 160.0,
                OPEN_W,
                20.0,
                Font::Body,
                Align::Center,
                c.theme[0],
                a,
            );
        }
    }
}
