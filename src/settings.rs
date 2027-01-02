//! Saved settings and goals: %APPDATA%\HaloIsland\config.json
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
pub struct Goal {
    pub text: String,
    #[serde(default)]
    pub done: bool,
}

/// Every field has a default, so older or partial files still load.
#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
#[serde(default)]
pub struct Config {
    /// Index into `ui::THEMES`; `THEMES.len()` means the custom colours.
    pub theme: usize,
    pub primary: usize,
    pub secondary: usize,
    pub solid: bool,
    /// 0 off .. 3 high
    pub glow: u8,
    /// 0 slow, 1 normal, 2 fast
    pub speed: u8,
    /// 0 none, 1 soft, 2 bouncy
    pub bounce: u8,
    /// 0 short, 1 normal, 2 long
    pub hover: u8,
    /// 0 automatic, 1 music, 2 focus, 3 controls, 4 stats
    pub default_page: usize,
    /// Media app id chosen by hand; empty means automatic.
    pub music_app: String,
    #[serde(rename = "autostart")]
    pub start_with_windows: bool,
    pub show_battery: bool,
    pub show_stats: bool,
    pub software_dimming: bool,
    /// Software dimming level (percent brightness) per display device.
    pub dim: BTreeMap<String, u8>,
    pub focus_minutes: u32,
    /// Open panel size: index into `PANEL_SIZES`.
    pub panel_size: usize,
    pub goals: Vec<Goal>,
    /// Day the goal check marks belong to, as yyyymmdd.
    pub goals_day: u32,
    /// Check for updates at startup. Checking by hand always works.
    pub auto_update: bool,
    pub launcher_pins: Vec<String>,
    pub launcher_recent: Vec<String>,
    /// Index into launcher::SHORTCUTS; 0 is off.
    pub launcher_hotkey: u8,
    pub notify_on: bool,
    pub notify_secs: u32,
    pub notify_history: bool,
    /// Applications seen so far and whether they may pop up.
    pub notify_apps: Vec<(String, bool)>,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            theme: 7,
            primary: 0,
            secondary: 1,
            solid: false,
            glow: 1,
            speed: 1,
            bounce: 1,
            hover: 1,
            default_page: 0,
            music_app: String::new(),
            start_with_windows: true,
            show_battery: true,
            show_stats: true,
            software_dimming: true,
            dim: BTreeMap::new(),
            focus_minutes: 25,
            panel_size: 2,
            goals: Vec::new(),
            goals_day: 0,
            auto_update: true,
            launcher_pins: Vec::new(),
            launcher_recent: Vec::new(),
            launcher_hotkey: 0,
            notify_on: true,
            notify_secs: 6,
            notify_history: true,
            notify_apps: Vec::new(),
        }
    }
}

pub const MAX_GOALS: usize = 5;
pub const PANEL_SIZES: [(&str, f32); 4] =
    [("Small", 0.8), ("Medium", 0.9), ("Normal", 1.0), ("Large", 1.2)];

impl Config {
    pub fn parse(text: &str) -> Option<Config> {
        let mut c: Config = serde_json::from_str(text).ok()?;
        c.glow = c.glow.min(3);
        c.speed = c.speed.min(2);
        c.bounce = c.bounce.min(2);
        c.hover = c.hover.min(2);
        c.default_page = c.default_page.min(4);
        c.panel_size = c.panel_size.min(PANEL_SIZES.len() - 1);
        c.focus_minutes = c.focus_minutes.clamp(1, 180);
        c.goals.truncate(MAX_GOALS);
        Some(c)
    }

    /// A new day keeps the goal list and clears the check marks.
    pub fn roll_day(&mut self, today: u32) -> bool {
        if self.goals_day == today {
            return false;
        }
        if self.goals_day != 0 {
            self.goals.iter_mut().for_each(|g| g.done = false);
        }
        self.goals_day = today;
        true
    }
}

pub fn folder() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("APPDATA")?).join("HaloIsland"))
}

/// A missing file gives the defaults; a damaged one is kept as config.bad.json.
pub fn load() -> Config {
    let Some(path) = folder().map(|f| f.join("config.json")) else {
        return Config::default();
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Config::default();
    };
    Config::parse(&text).unwrap_or_else(|| {
        let _ = std::fs::rename(&path, path.with_file_name("config.bad.json"));
        Config::default()
    })
}

/// Written to a temporary file first, so a power cut cannot leave half a file.
pub fn save(config: &Config) -> std::io::Result<()> {
    let dir = folder().ok_or_else(|| std::io::Error::other("APPDATA is not set"))?;
    std::fs::create_dir_all(&dir)?;
    let temp = dir.join("config.tmp");
    std::fs::write(&temp, serde_json::to_vec_pretty(config)?)?;
    std::fs::rename(temp, dir.join("config.json"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_old_and_broken_files() {
        assert_eq!(Config::parse("{\"theme\": 3}").unwrap().theme, 3);
        assert!(Config::parse("{not json").is_none());
        assert_eq!(Config::parse("{\"speed\": 200}").unwrap().speed, 2);
    }

    #[test]
    fn new_day_clears_marks_only() {
        let mut c = Config {
            goals: vec![Goal {
                text: "Read".into(),
                done: true,
            }],
            goals_day: 20261231,
            ..Default::default()
        };
        assert!(c.roll_day(20270101));
        assert_eq!(c.goals.len(), 1);
        assert!(!c.goals[0].done);
        assert!(!c.roll_day(20270101));
    }
}
