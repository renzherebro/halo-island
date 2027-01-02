//! Quick Launcher page.
use crate::draw::{Align, Canvas, Font, GRAY, WHITE};
use crate::launcher::{Launcher, ICON, ROWS, SHORTCUTS};
use crate::settings::Config;
use crate::ui::Hit;

const CLEAR: [f32; 4] = [24.0, 202.0, 130.0, 24.0];
const SHORTCUT: [f32; 4] = [316.0, 202.0, 200.0, 24.0];

fn row(i: usize) -> f32 {
    66.0 + i as f32 * 26.0
}

pub fn controls() -> Vec<(Hit, [f32; 4])> {
    let mut list = vec![(Hit::ClearRecent, CLEAR), (Hit::Shortcut, SHORTCUT)];
    for i in 0..ROWS {
        list.push((Hit::Pin(i as u8), [486.0, row(i), 30.0, 24.0]));
        list.push((Hit::App(i as u8), [24.0, row(i), 458.0, 24.0]));
    }
    list
}

pub fn page(c: &mut Canvas, l: &Launcher, cfg: &Config, hover: Option<Hit>, x: f32, y: f32, a: f32) {
    let [accent, _] = c.theme;
    c.gradient(x + 24.0, y + 34.0, 492.0, 28.0, 0.9 * a);
    c.rect(x + 25.0, y + 35.0, 490.0, 26.0, 13.0, [14.0, 13.0, 20.0], a);
    let (text, ink) = if l.query.is_empty() { ("Search apps".to_string(), GRAY) } else { (format!("{}|", l.query), WHITE) };
    c.text(&text, x + 40.0, y + 34.0, 460.0, 28.0, Font::Body, Align::Left, ink, a);

    let apps = l.results(cfg);
    if apps.is_empty() {
        let hint = if l.query.is_empty() { "Type to search. Pinned and recent apps appear here." } else { "No apps found" };
        c.text(hint, x, y + 116.0, 540.0, 20.0, Font::Small, Align::Center, GRAY, a);
    }
    for (i, app) in apps.iter().skip(l.first()).take(ROWS).enumerate() {
        let ry = y + row(i);
        let on = l.first() + i == l.selected;
        let over = hover == Some(Hit::App(i as u8)) || hover == Some(Hit::Pin(i as u8));
        let lit = if on { 0.14 } else if over { 0.1 } else { 0.04 };
        c.rect(x + 24.0, ry, 492.0, 24.0, 8.0, WHITE, lit * a);
        match &app.icon {
            Some(p) => c.image(p, ICON, x + 32.0, ry + 3.0, 18.0, 4.0, a),
            None => c.gradient(x + 32.0, ry + 3.0, 18.0, 18.0, a),
        }
        c.text(&app.name, x + 58.0, ry, 340.0, 24.0, Font::Small, Align::Left, WHITE, a);
        let pinned = cfg.launcher_pins.contains(&app.path);
        if !pinned && l.query.is_empty() {
            c.text("Recent", x + 400.0, ry, 78.0, 24.0, Font::Small, Align::Right, GRAY, a);
        }
        let star = if pinned { "★" } else { "☆" };
        c.text(star, x + 486.0, ry, 30.0, 24.0, Font::Body, Align::Center, if pinned { accent } else { GRAY }, a);
    }

    if !l.message.is_empty() {
        c.text(&l.message, x + 156.0, y + 202.0, 158.0, 24.0, Font::Small, Align::Center, accent, a);
    }
    let shortcut = format!("Shortcut: {}", SHORTCUTS[(cfg.launcher_hotkey as usize).min(3)]);
    for (hit, [bx, by, bw, bh], label) in [(Hit::ClearRecent, CLEAR, "Clear recent"), (Hit::Shortcut, SHORTCUT, shortcut.as_str())] {
        let lit = if hover == Some(hit) { 0.16 } else { 0.07 };
        c.rect(x + bx, y + by, bw, bh, bh / 2.0, WHITE, lit * a);
        c.text(label, x + bx, y + by, bw, bh, Font::Small, Align::Center, WHITE, a);
    }
}
