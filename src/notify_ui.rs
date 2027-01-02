//! Smart Notifications: history, popup queue and drawing.
use crate::draw::{Align, Canvas, Font, GRAY, WHITE};
use crate::media::ART;
use crate::notify::Item;
use crate::settings::Config;
use crate::ui::Hit;
use std::collections::VecDeque;
use std::time::Instant;

pub const SECONDS: [u32; 3] = [4, 6, 10];

#[derive(Default)]
pub struct Center {
    /// Newest first.
    pub items: Vec<Item>,
    pub index: usize,
    pub queue: VecDeque<Item>,
    pub popup: Option<(Item, Instant)>,
    pub status: &'static str,
    pub rev: u64,
}

impl Center {
    pub fn add(&mut self, item: Item) {
        if !self.items.is_empty() && self.index > 0 {
            self.index += 1; // keep showing the one being read
        }
        self.items.insert(0, item.clone());
        self.items.truncate(20);
        self.index = self.index.min(self.items.len() - 1);
        self.queue.push_back(item);
        self.rev += 1;
    }

    /// Changes whenever the screen must be redrawn.
    pub fn stamp(&self) -> (u64, usize, u128, &'static str) {
        let time = self.popup.as_ref().map_or(0, |p| p.1.elapsed().as_millis() / 40);
        (self.rev, self.index, time, self.status)
    }
}

fn clip(s: &str, max: usize) -> String {
    let line = s.replace(['\r', '\n'], " ");
    if line.chars().count() <= max {
        line
    } else {
        line.chars().take(max - 1).chain(['…']).collect()
    }
}

fn icon(c: &mut Canvas, item: &Item, x: f32, y: f32, size: f32, a: f32) {
    match &item.icon {
        Some(p) => c.image(p, ART, x, y, size, size / 4.0, a),
        None => {
            c.gradient(x, y, size, size, a);
            let initial: String = item.app.chars().take(1).collect();
            c.text(&initial, x, y, size, size, Font::Body, Align::Center, WHITE, a);
        }
    }
}

pub fn popup(c: &mut Canvas, n: &Center, x: f32, y: f32, w: f32, h: f32, a: f32) {
    let Some((item, since)) = &n.popup else { return };
    let t = since.elapsed().as_secs_f32();
    let e = 1.0 - (1.0 - (t / 0.35).min(1.0)).powi(3);
    let (a, y) = (a * e, y - 8.0 * (1.0 - e));
    icon(c, item, x + 10.0, y + h / 2.0 - 16.0, 32.0, a);
    let width = w - 80.0;
    c.text(&clip(&item.app, 30), x + 52.0, y + h / 2.0 - 18.0, width, 18.0, Font::Small, Align::Left, GRAY, a);
    let preview = if item.body.is_empty() { item.title.clone() } else { format!("{}: {}", item.title, item.body) };
    c.text(&clip(&preview, 40), x + 52.0, y + h / 2.0, width, 18.0, Font::Body, Align::Left, WHITE, a);
    let pulse = 3.0 + (t * 4.0).sin().abs() * 2.0;
    let [accent, _] = c.theme;
    c.rect(x + w - 18.0 - pulse, y + h / 2.0 - pulse, pulse * 2.0, pulse * 2.0, pulse, accent, a);
}

const BUTTONS: [(&str, [f32; 4]); 5] = [
    ("‹", [24.0, 196.0, 32.0, 28.0]),
    ("›", [62.0, 196.0, 32.0, 28.0]),
    ("Open", [208.0, 196.0, 94.0, 28.0]),
    ("Dismiss", [312.0, 196.0, 94.0, 28.0]),
    ("Clear all", [416.0, 196.0, 100.0, 28.0]),
];

pub fn panel_controls() -> Vec<(Hit, [f32; 4])> {
    BUTTONS.iter().enumerate().map(|(i, b)| (Hit::Note(i as u8), b.1)).collect()
}

pub fn panel(c: &mut Canvas, n: &Center, hover: Option<Hit>, x: f32, y: f32, a: f32) {
    let Some(item) = n.items.get(n.index) else {
        c.text("No notifications", x, y + 90.0, 540.0, 24.0, Font::Title, Align::Center, WHITE, a);
        c.text(n.status, x, y + 120.0, 540.0, 20.0, Font::Small, Align::Center, GRAY, a);
        return;
    };
    icon(c, item, x + 24.0, y + 40.0, 40.0, a);
    c.text(&clip(&item.app, 40), x + 76.0, y + 40.0, 340.0, 18.0, Font::Small, Align::Left, GRAY, a);
    c.text(&clip(&item.title, 46), x + 76.0, y + 60.0, 440.0, 22.0, Font::Title, Align::Left, WHITE, a);
    let place = format!("{} / {}", n.index + 1, n.items.len());
    c.text(&place, x + 416.0, y + 40.0, 100.0, 18.0, Font::Small, Align::Right, GRAY, a);
    for (i, line) in crate::update::note_lines(&item.body, 72, 5).iter().enumerate() {
        c.text(line, x + 24.0, y + 90.0 + i as f32 * 20.0, 492.0, 20.0, Font::Body, Align::Left, WHITE, a);
    }
    for (i, (label, [bx, by, bw, bh])) in BUTTONS.iter().enumerate() {
        if i == 2 && item.aumid.is_empty() {
            continue;
        }
        let lit = if hover == Some(Hit::Note(i as u8)) { 0.16 } else { 0.07 };
        c.rect(x + bx, y + by, *bw, *bh, bh / 2.0, WHITE, lit * a);
        c.text(label, x + bx, y + by, *bw, *bh, Font::Body, Align::Center, WHITE, a);
    }
}

fn cell(i: usize) -> [f32; 4] {
    [24.0 + (i % 2) as f32 * 250.0, 40.0 + (i / 2) as f32 * 22.0, 242.0, 20.0]
}

/// Cells 0..4 are the options; applications start at cell 6.
pub fn option_controls(cfg: &Config) -> Vec<(Hit, [f32; 4])> {
    let mut list: Vec<_> = (0..4).map(|i| (Hit::NotifySet(i as u8), cell(i))).collect();
    list.extend((0..cfg.notify_apps.len().min(10)).map(|i| (Hit::NotifyApp(i as u8), cell(i + 6))));
    list
}

pub fn options(c: &mut Canvas, n: &Center, cfg: &Config, hover: Option<Hit>, x: f32, y: f32, a: f32) {
    let on = |v: bool| if v { "On" } else { "Off" }.to_string();
    let mut rows = vec![
        ("Smart notifications".to_string(), on(cfg.notify_on)),
        ("Popup duration".into(), format!("{} s", cfg.notify_secs)),
        ("History".into(), on(cfg.notify_history)),
        ("Recent notifications".into(), "View".into()),
    ];
    rows.extend(cfg.notify_apps.iter().take(10).map(|(app, allowed)| (clip(app, 24), on(*allowed))));
    for ((hit, [bx, by, bw, bh]), (name, value)) in option_controls(cfg).into_iter().zip(rows) {
        let lit = if hover == Some(hit) { 0.12 } else { 0.04 };
        c.rect(x + bx, y + by, bw, bh, 8.0, WHITE, lit * a);
        c.text(&name, x + bx + 10.0, y + by, 180.0, bh, Font::Small, Align::Left, WHITE, a);
        let [accent, _] = c.theme;
        c.text(&value, x + bx + 180.0, y + by, 52.0, bh, Font::Small, Align::Right, accent, a);
    }
    c.text(n.status, x + 24.0, y + 214.0, 492.0, 18.0, Font::Small, Align::Center, GRAY, a);
}
