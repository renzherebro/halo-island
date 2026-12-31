//! Which media session to show. Pure logic (no Windows calls) so it can be tested.
//! Follows Windows' own current session, the same idea Lite Wallpaper uses.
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
pub struct Selector;

impl Selector {
    /// Returns the key of the session to display. `pinned` is a preferred app id.
    pub fn update(&mut self, list: &[Info], pinned: Option<&str>) -> Option<String> {
        let own: Vec<&Info> = list.iter().filter(|i| Some(i.app.as_str()) == pinned).collect();
        let usable: Vec<&Info> = if own.is_empty() {
            list.iter().filter(|i| classify(i) != Kind::Ignored).collect()
        } else {
            own
        };
        let timed = |i: &&&Info| i.duration > 0.0;
        usable.iter().find(|i| i.current && i.playing && i.duration > 0.0)
            .or_else(|| usable.iter().filter(timed).find(|i| i.playing))
            .or_else(|| usable.iter().find(|i| i.playing))
            .or_else(|| usable.iter().find(|i| i.current))
            .or_else(|| usable.iter().find(timed))
            .or_else(|| usable.first())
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

    fn pick(list: &[Info]) -> Option<String> { Selector.update(list, None) }
    fn key(k: &str) -> Option<String> { Some(format!("{k}#0")) }

    #[test] fn windows_current_session_wins() {
        let mut y = youtube(true);
        y.current = true;
        assert_eq!(pick(&[spotify(true), y]), key("Chrome"));
    }
    #[test] fn playing_beats_paused_current() {
        let mut y = youtube(false);
        y.current = true;
        assert_eq!(pick(&[y, spotify(true)]), key("Spotify.exe"));
    }
    #[test] fn discord_is_ignored() {
        let mut call = s("Discord.exe", "Voice call", "", true);
        call.current = true;
        assert_eq!(pick(&[call, spotify(true)]), key("Spotify.exe"));
    }
    #[test] fn chosen_app_wins() {
        let r = Selector.update(&[spotify(true), youtube(false)], Some("Chrome"));
        assert_eq!(r, key("Chrome"));
    }
}
