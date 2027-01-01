# Halo Island: handoff (0.5)

## Auto-update (in progress)
Repo: https://github.com/renzherebro/halo-island (public; releases tagged vX.Y.Z, asset
halo-island.exe attached by the workflow when a release is published).
Plan, one stage per owner confirmation: 1 check (DONE) -> 2 notification UI (Update Now /
Later, version, notes) -> 3 download with progress -> 4 SHA-256 check, replace, restart ->
5 settings toggle, "Check for Updates" button, tests.
- src/update.rs: `check_at_launch` (own thread, retries once) -> update.txt in %APPDATA%.
  `Release.download` is None without a GitHub sha256 digest: never install then.
- BEFORE EACH RELEASE set `version` in Cargo.toml to match the tag, or the app will keep
  offering the same update. Tags v0.7.1 and v0.7.2 were built while it still said 0.7.0.
- Next step: stage 2. Replace `check_at_launch` with a handle that shares the `Release`
  with `App`, then draw it in ui.rs. Wait for the owner's go-ahead first.
- The "not to be published" note below is out of date.

## Added in 0.5
- Start with Windows is ON by default, registered at each launch. The config key is now
  `autostart`, so an old saved `start_with_windows: false` is ignored once.
- Media priority (select.rs rewritten): playing music > playing video > last active paused >
  idle. 900 ms settle before switching. Chat apps, anonymous short browser audio and clips
  under 5 s are never picked automatically. Manual "Music source" still wins (by app id).
- Panel size Small/Medium/Normal/Large in Settings (`panel_size` in config.json). Scales
  only the open panel (`Canvas::set_zoom`; `App::local_x` undoes it for input).
- Track popups for music only; videos are labelled "Video" with the site when the text names it.
- Limits: browsers report everything as music and give no URL, so a browser song is detected
  by album, "- Topic", VEVO, "official audio", "lyric" etc.; other titles count as video.
  One browser usually exposes one session for all tabs. Some Reels expose nothing useful.

Native Rust Windows "Dynamic Island". Local testing only: the owner does NOT want it published.

## Verification status
- Cross-compiled release exe for x86_64-pc-windows-gnu (MSVC build not run here).
- select.rs: 9 tests pass natively (`rustc --edition 2021 --test src/select.rs`).
  Other tests (settings) were not re-run for 0.5.
- Nothing has been run on real Windows.
- The owner's three design screenshots were never received.

## Architecture
- main.rs: window, state machine, input, goal typing, settings actions, startup order
- ui.rs: 540x270 panel (scalable); pages Music, Focus, Controls, PC Stats, Settings, plus Time (click the date)
- draw.rs: software renderer (SDF shapes, ring, GDI text)
- media.rs (thread) + select.rs (pure priority logic with tests)
- sampler.rs (thread): volume, output peak level, stats. system.rs, cpu.rs, gpu.rs (NVML), audio.rs
- brightness.rs (thread): WMI for the built-in panel, DDC/CI per monitor
- dimmer.rs: overlay windows. monitors.rs: display list and built-in panel detection
- settings.rs: %APPDATA%\HaloIsland\config.json (serde). startup.rs: HKCU Run. perf.rs: performance.txt

## Startup order
Settings -> window -> monitor list and service threads (return immediately) -> first frame -> show.
Media, NVML, WMI/DDC and artwork all load off the UI thread.
performance.txt records: visible, interactive, first media, first stats, memory/CPU at 10 s and 70 s.
Timings are measured from Windows process creation, not from sign-in.

## Software dimming
One black layered, click-through, no-activate window per display, only when hardware control was
confirmed absent and the saved level is below 100%. Maximum alpha 215/255. Stacked under the island.
Removed over a fullscreen app on that display. Excluded from screen capture where supported.
Windows destroys them if the process exits or crashes. Ctrl+Alt+Shift+D removes all dimming.
Limits: does not lower the backlight; some system surfaces may draw above it; HDR look may change.
A DDC read failure on a capable monitor makes it count as software-only until the next good read.

## Dependencies added
serde, serde_json. New windows features: Foundation_Collections, Media, Performance, ProcessStatus,
Registry, Shutdown.

## Partial / not done
- Screenshot matching (needs the screenshots)
- Custom colours cycle through 10 swatches; no free colour picker
- Goals: at most 5; a new day clears check marks and keeps the list
- CPU temperature shows N/A (needs a kernel driver). CPU clock is an estimate from a Windows counter
- Island is on the primary monitor only
- Seek bar may jump back briefly until the player reports the new position
- "Start with Windows" does not detect an entry disabled in Task Manager
- "Studio" button opens Settings (assumed meaning)

## Build
`build-release.bat` or `cargo build --release` -> target\release\halo-island.exe
Tests: `cargo test` on Windows.

## Next
Owner runs the checklist in HOW-TO-RUN.txt; fix failures first; then match the screenshots.

## App icon
assets/app.res (made from assets/app.ico) is linked into MSVC builds by build.rs. Changing the icon means regenerating app.res. Not yet built or checked on Windows.
