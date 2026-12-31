# Halo Island: handoff (0.4)

Native Rust Windows "Dynamic Island". Local testing only: the owner does NOT want it published.

## Verification status
- Cross-compiled for x86_64-pc-windows-gnu with no warnings. The MSVC build has not been run.
- 6 tests pass under Wine: media selection (3), settings (2), page rendering (1, temporary, removed).
- Debug build ran 90 s under Wine with no crash. Screen capture of the layered window was black,
  so clicking, scrolling and dragging are NOT verified.
- Nothing has been tested on real Windows. No Windows performance figures exist yet.
- The owner's three design screenshots were never received. The layout follows the written brief.

## Architecture
- main.rs: window, state machine, input, goal typing, settings actions, startup order
- ui.rs: 540x270 panel; pages Music, Focus, Controls, PC Stats, Settings, plus Time (click the date)
- draw.rs: software renderer (SDF shapes, ring, GDI text)
- media.rs (thread) + select.rs (pure selection logic with tests)
- sampler.rs (thread): volume, output peak level, stats. system.rs, cpu.rs, gpu.rs (NVML), audio.rs
- brightness.rs (thread): WMI for the built-in panel, DDC/CI per monitor
- dimmer.rs: overlay windows. monitors.rs: display list and built-in panel detection
- settings.rs: %APPDATA%\HaloIsland\config.json (serde). startup.rs: HKCU Run. perf.rs: performance.txt

## Startup order
Settings -> window -> monitor list and service threads (return immediately) -> first frame -> show.
Media, NVML, WMI/DDC and artwork all load off the UI thread.
performance.txt records: visible, interactive, first media, first stats, memory/CPU at 10 s and 70 s.
Timings are measured from Windows process creation, not from sign-in.

## Media session selection (select.rs)
Manual choice wins if present. A playing session being followed is kept. A paused one is replaced
only by a playing session with artist, album or a 30 s+ duration. Discord app ids and titles or
artists containing "discord" are never picked automatically. Buttons and seek target the shown session.
Limit: a browser may expose a single session for all its tabs; Windows then decides which tab.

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
