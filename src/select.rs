//! Which media session to show. Pure logic (no Windows calls) so it can be tested.
//! Priority: playing music > playing video > most recently active paused session.
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// A new choice must hold this long before the island switches to it.
pub const SETTLE: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Music, Video, Ignored }

/// What Windows says the session is. Chromium browsers report Music for everything.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Reported { Music, Video, Unknown }

#[derive(Clone, Debug)]
pub struct Info {
    /// Unique per session: app id plus an index.
    pub key: String,
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub reported: Reported,
    pub playing: bool,
    pub duration: f64,
    /// Windows' own "current session".
    pub current: bool,
}

const CHAT: [&str; 8] = ["discord", "teams", "zoom", "skype", "whatsapp", "telegram", "slack", "webex"];
const BROWSERS: [&str; 7] = ["chrome", "msedge", "firefox", "brave", "opera", "vivaldi", "308046b0af4a39cb"];
const MUSIC_APPS: [&str; 10] = ["spotify", "applemusic", "itunes", "foobar", "musicbee", "aimp", "winamp", "tidal", "deezer", "amazonmusic"];
const VIDEO_APPS: [&str; 6] = ["netflix", "zunevideo", "mpv", "potplayer", "primevideo", "disney"];

fn has(text: &str, list: &[&str]) -> bool { list.iter().any(|x| text.contains(x)) }

pub fn is_browser(app: &str) -> bool { has(&app.to_lowercase(), &BROWSERS) }

pub fn classify(i: &Info) -> Kind {
    let app = i.app.to_lowercase();
    let text = format!("{} {}", i.title, i.artist).to_lowercase();
    if has(&app, &CHAT) { return Kind::Ignored; }
    // Notification sounds and other very short or anonymous audio.
    if i.title.trim().is_empty() && i.artist.trim().is_empty() { return Kind::Ignored; }
    if i.duration > 0.0 && i.duration < 5.0 { return Kind::Ignored; }
    // A single browser tab from the extension: its kind is already known.
    if i.key.starts_with("tab:") {
        return if i.reported == Reported::Music { Kind::Music } else { Kind::Video };
    }
    if has(&app, &MUSIC_APPS) { return Kind::Music; }
    if has(&app, &VIDEO_APPS) { return Kind::Video; }
    if is_browser(&app) {
        if has(&text, &["discord", "google meet", "microsoft teams", "whatsapp"]) { return Kind::Ignored; }
        if has(&text, &["instagram", "tiktok", "facebook", "reels"]) { return Kind::Video; }
        // A browser call or alert has no artist, album or real length.
        if i.artist.trim().is_empty() && i.album.trim().is_empty() && i.duration < 30.0 { return Kind::Ignored; }
        // Browsers do not say which site is playing, so look for signs of a song.
        let song = !i.album.trim().is_empty()
            || i.artist.to_lowercase().ends_with(" - topic")
            || has(&text, &["vevo", "official audio", "official music video", "lyric", "youtube music", "soundcloud"]);
        return if song { Kind::Music } else { Kind::Video };
    }
    match i.reported {
        Reported::Music => Kind::Music,
        _ => Kind::Video,
    }
}

#[derive(Default)]
struct Seen { active: Option<Instant>, started: Option<Instant>, playing: bool }

#[derive(Default)]
pub struct Selector {
    seen: HashMap<String, Seen>,
    chosen: Option<String>,
    candidate: Option<(Option<String>, Instant)>,
}

impl Selector {
    /// Returns the key of the session to display. `pinned` is a preferred app id.
    pub fn update(&mut self, list: &[Info], pinned: Option<&str>, now: Instant) -> Option<String> {
        self.seen.retain(|k, _| list.iter().any(|i| &i.key == k));
        for i in list {
            let s = self.seen.entry(i.key.clone()).or_default();
            if i.playing {
                if !s.playing { s.started = Some(now); }
                s.active = Some(now);
            }
            s.playing = i.playing;
        }
        // A chosen app may have several tabs: apply the same priority inside it.
        let own: Vec<Info> = list.iter().filter(|i| Some(i.app.as_str()) == pinned).cloned().collect();
        let pin = self.automatic(&own).or_else(|| own.iter().max_by_key(|i| i.playing).map(|i| i.key.clone()));
        let best = pin.clone().or_else(|| self.automatic(list));

        if best == self.chosen {
            self.candidate = None;
        } else if pin.is_some() || self.chosen.is_none() {
            self.chosen = best;
            self.candidate = None;
        } else {
            match &self.candidate {
                Some((key, since)) if *key == best => if now.duration_since(*since) >= SETTLE {
                    self.chosen = best;
                    self.candidate = None;
                },
                _ => self.candidate = Some((best, now)),
            }
        }
        self.chosen.clone()
    }

    fn automatic(&self, list: &[Info]) -> Option<String> {
        let usable: Vec<(&Info, Kind)> = list.iter().map(|i| (i, classify(i))).filter(|x| x.1 != Kind::Ignored).collect();
        for wanted in [Kind::Music, Kind::Video] {
            let playing = || usable.iter().filter(|x| x.1 == wanted && x.0.playing).map(|x| x.0);
            // Keep the one already shown; otherwise take the one that started last.
            if let Some(i) = playing().find(|i| Some(&i.key) == self.chosen.as_ref()) { return Some(i.key.clone()); }
            if let Some(i) = playing().max_by_key(|i| (self.seen.get(&i.key).and_then(|s| s.started), i.current)) {
                return Some(i.key.clone());
            }
        }
        // Nothing playing: the most recently active one.
        usable.iter().map(|x| x.0)
            .max_by_key(|i| (self.seen.get(&i.key).and_then(|s| s.active), Some(&i.key) == self.chosen.as_ref(), i.current))
            .map(|i| i.key.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(app: &str, title: &str, artist: &str, playing: bool) -> Info {
        Info { key: format!("{app}#0"), app: app.into(), title: title.into(), artist: artist.into(), album: String::new(),
               reported: Reported::Music, playing, duration: 200.0, current: false }
    }
    fn spotify(p: bool) -> Info { s("Spotify.exe", "Song", "Band", p) }
    fn youtube(p: bool) -> Info { s("Chrome", "How to cook rice", "Some Channel", p) }
    fn reel(p: bool) -> Info { s("MSEdge", "Instagram", "", p) }

    /// Runs the list long enough for the choice to settle.
    fn settle(sel: &mut Selector, t: &mut Instant, list: &[Info]) -> Option<String> {
        sel.update(list, None, *t);
        *t += SETTLE;
        let r = sel.update(list, None, *t);
        *t += SETTLE;
        r
    }
    fn pick(list: &[Info]) -> Option<String> { settle(&mut Selector::default(), &mut Instant::now(), list) }
    fn key(k: &str) -> Option<String> { Some(format!("{k}#0")) }

    #[test] fn music_beats_reels_and_youtube() {
        assert_eq!(pick(&[reel(true), spotify(true)]), key("Spotify.exe"));
        assert_eq!(pick(&[youtube(true), spotify(true)]), key("Spotify.exe"));
    }
    #[test] fn discord_is_ignored() {
        let desktop = s("Discord.exe", "Voice call", "", true);
        let web = s("Chrome", "Discord | General", "", true);
        assert_eq!(pick(&[desktop, spotify(true)]), key("Spotify.exe"));
        assert_eq!(pick(&[web, spotify(true)]), key("Spotify.exe"));
    }
    #[test] fn browser_call_without_the_word_discord() {
        let mut call = s("MSEdge", "Voice connected", "", true);
        call.duration = 0.0;
        for playing in [true, false] { assert_eq!(pick(&[call.clone(), spotify(playing)]), key("Spotify.exe")); }
    }
    #[test] fn video_without_music() {
        assert_eq!(pick(&[reel(true)]), key("MSEdge"));
        assert_eq!(pick(&[youtube(true), spotify(false)]), key("Chrome"));
    }
    #[test] fn music_starts_and_stops_over_a_video() {
        let (mut sel, mut t) = (Selector::default(), Instant::now());
        assert_eq!(settle(&mut sel, &mut t, &[youtube(true), spotify(false)]), key("Chrome"));
        assert_eq!(settle(&mut sel, &mut t, &[youtube(true), spotify(true)]), key("Spotify.exe"));
        assert_eq!(settle(&mut sel, &mut t, &[youtube(true), spotify(false)]), key("Chrome"));
    }
    #[test] fn both_paused_keeps_the_last_active() {
        let (mut sel, mut t) = (Selector::default(), Instant::now());
        settle(&mut sel, &mut t, &[spotify(true), youtube(false)]);
        settle(&mut sel, &mut t, &[spotify(false), youtube(true)]);
        assert_eq!(settle(&mut sel, &mut t, &[spotify(false), youtube(false)]), key("Chrome"));
    }
    #[test] fn browser_music_beats_browser_video() {
        let mut song = s("MSEdge", "Track", "Artist", true);
        song.album = "Album".into();
        assert_eq!(pick(&[youtube(true), song]), key("MSEdge"));
    }
    #[test] fn short_pause_does_not_flicker() {
        let (mut sel, t) = (Selector::default(), Instant::now());
        sel.update(&[spotify(true), youtube(true)], None, t);
        let r = sel.update(&[spotify(false), youtube(true)], None, t + Duration::from_millis(400));
        assert_eq!(r, key("Spotify.exe"));
    }
    fn tab(id: u8, title: &str, music: bool, playing: bool) -> Info {
        let mut i = s("Brave", title, "Someone", playing);
        i.key = format!("tab:brave:{id}");
        i.reported = if music { Reported::Music } else { Reported::Video };
        i
    }
    #[test] fn music_tab_stays_while_other_tabs_change() {
        let (mut sel, mut t) = (Selector::default(), Instant::now());
        let song = tab(1, "Song", true, true);
        for reel in ["One", "End of something", "Instagram reel"] {
            let list = [song.clone(), tab(2, reel, false, true)];
            assert_eq!(settle(&mut sel, &mut t, &list), Some("tab:brave:1".into()));
        }
    }
    #[test] fn pinned_browser_still_prefers_its_music_tab() {
        let list = [tab(1, "Reel", false, true), tab(2, "Song", true, true)];
        let r = Selector::default().update(&list, Some("Brave"), Instant::now());
        assert_eq!(r, Some("tab:brave:2".into()));
    }
    #[test] fn pinned_app_wins() {
        let r = Selector::default().update(&[spotify(true), youtube(false)], Some("Chrome"), Instant::now());
        assert_eq!(r, key("Chrome"));
    }
}
