//! Which media session to follow. Plain logic, so it can be tested without Windows.

#[derive(Clone, Debug, Default)]
pub struct Candidate {
    /// Windows app id, for example "Spotify.exe", "Chrome" or "MSEdge".
    pub app: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub playing: bool,
    pub duration: f64,
    pub music_type: bool,
}

fn is_discord(c: &Candidate) -> bool {
    c.app.to_lowercase().contains("discord")
}

/// A browser tab showing Discord usually says so in its title or artist.
fn looks_like_discord(c: &Candidate) -> bool {
    is_discord(c)
        || c.title.to_lowercase().contains("discord")
        || c.artist.to_lowercase().contains("discord")
}

/// Has the details a song normally has; a call or a notification sound has none.
fn looks_like_media(c: &Candidate) -> bool {
    !c.title.is_empty() && (!c.artist.is_empty() || !c.album.is_empty() || c.duration > 30.0)
}

fn quality(c: &Candidate) -> i32 {
    const MUSIC_APPS: [&str; 7] = [
        "spotify",
        "applemusic",
        "itunes",
        "zunemusic",
        "foobar",
        "musicbee",
        "tidal",
    ];
    let app = c.app.to_lowercase();
    let mut q = 0;
    if c.playing {
        q += 100;
    }
    if MUSIC_APPS.iter().any(|m| app.contains(m)) {
        q += 40;
    }
    if !c.artist.is_empty() {
        q += 20;
    }
    if !c.album.is_empty() {
        q += 15;
    }
    if c.duration > 30.0 {
        q += 15;
    }
    if c.music_type {
        q += 10;
    }
    q
}

/// `current` is (app, title) of the session followed until now. `preferred` is the
/// user's manual choice, or empty. Returns an index into `list`.
pub fn choose(list: &[Candidate], current: Option<(&str, &str)>, preferred: &str) -> Option<usize> {
    let best = |ok: &dyn Fn(&Candidate) -> bool| {
        list.iter()
            .enumerate()
            .filter(|(_, c)| !c.title.is_empty() && ok(c))
            // On equal quality the earlier session wins, which keeps choices stable.
            .max_by_key(|(i, c)| (quality(c), usize::MAX - i))
            .map(|(i, _)| i)
    };
    if !preferred.is_empty() {
        if let Some(i) = best(&|c| c.app == preferred) {
            return Some(i);
        }
    }
    let held = current
        .and_then(|(app, title)| {
            list.iter()
                .position(|c| c.app == app && c.title == title)
                .or_else(|| list.iter().position(|c| c.app == app))
        })
        .filter(|&i| !list[i].title.is_empty() && !looks_like_discord(&list[i]));

    match held {
        Some(i) if list[i].playing => Some(i),
        // Paused: only something that is clearly playing media may take over.
        Some(i) => {
            best(&|c| c.playing && looks_like_media(c) && !looks_like_discord(c)).or(Some(i))
        }
        // Nothing followed yet: a real track, even paused, beats a bare call or alert.
        None => best(&|c| looks_like_media(c) && !looks_like_discord(c))
            .or_else(|| best(&|c| !looks_like_discord(c))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(app: &str, playing: bool) -> Candidate {
        Candidate {
            app: app.into(),
            title: "Song".into(),
            artist: "Band".into(),
            playing,
            duration: 200.0,
            ..Default::default()
        }
    }
    fn call(app: &str, title: &str) -> Candidate {
        Candidate {
            app: app.into(),
            title: title.into(),
            playing: true,
            ..Default::default()
        }
    }

    #[test]
    fn discord_desktop_never_steals_from_spotify() {
        for playing in [true, false] {
            let list = [
                call("com.squirrel.Discord.Discord", "Voice"),
                song("Spotify.exe", playing),
            ];
            assert_eq!(choose(&list, Some(("Spotify.exe", "Song")), ""), Some(1));
        }
        assert_eq!(choose(&[call("Discord.exe", "Voice")], None, ""), None);
    }

    #[test]
    fn discord_in_a_browser() {
        for (music, chat) in [
            ("Spotify.exe", "Chrome"),
            ("Spotify.exe", "MSEdge"),
            ("Chrome", "MSEdge"),
            ("MSEdge", "Chrome"),
        ] {
            for title in ["Discord | #general", "Voice connected"] {
                for playing in [true, false] {
                    let list = [call(chat, title), song(music, playing)];
                    assert_eq!(
                        choose(&list, Some((music, "Song")), ""),
                        Some(1),
                        "{music} {chat} {title}"
                    );
                    assert_eq!(choose(&list, None, ""), Some(1));
                }
            }
        }
    }

    #[test]
    fn a_new_player_takes_over_from_a_paused_one_and_manual_choice_wins() {
        let list = [song("Spotify.exe", false), song("Chrome", true)];
        assert_eq!(choose(&list, Some(("Spotify.exe", "Song")), ""), Some(1));
        assert_eq!(
            choose(&list, Some(("Chrome", "Song")), "Spotify.exe"),
            Some(0)
        );
    }
}
