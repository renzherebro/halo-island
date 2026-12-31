# Halo Island: handoff

Native Rust Windows "Dynamic Island". Local test stage: NOT for public release yet.
The owner builds through GitHub Actions (`.github/workflows/build.yml`) or `cargo build --release`.

## Status
Version 0.2 rewrites the single-file 0.1 prototype into modules. It cross-compiles
(x86_64-pc-windows-gnu) without errors; a runtime test was not possible (Wine is broken in the build sandbox). **No feature has been tested on real Windows.**

Implemented: hidden/peek/open states with springs; click-outside close; click-through;
notices (volume, brightness, charging, track, focus done); SMTC media with artwork,
progress, seek, controls; master volume and mute; brightness (WMI, DDC/CI fallback);
focus start/pause/resume/stop/ring; battery, CPU, RAM, clock; fullscreen hiding; DPI.

## Files
- src/main.rs: window, state machine, input, timer loop
- src/ui.rs: layout, drawing of both sizes, control rectangles (logical px)
- src/draw.rs: software renderer (SDF shapes, GDI text)
- src/media.rs, brightness.rs: background threads
- src/audio.rs, system.rs, focus.rs
- Cargo.toml (windows 0.58), .cargo/config.toml (static CRT), *.bat, HOW-TO-RUN.txt

## Decisions
- No UI framework; one layered window with a fixed canvas (460x400 logical), so the
  window itself never resizes (no flicker). WS_EX_TRANSPARENT is toggled from the cursor.
- Slow APIs (WinRT media, WMI, DDC) stay off the UI thread.
- Timer: 15 ms while moving, 33 ms while visible, 50 ms idle.
- The original design reference (HM-dev3/lite-wallpaper) was not examined; the behaviour
  follows the owner's written description.

## Known limitations / to check
- Seek bar may jump back briefly until the player reports the new position.
- Primary monitor only. Multi-monitor mixed DPI is untested.
- Brightness controls the first active WMI panel, else the primary monitor over DDC/CI.
- DDC/CI monitors are polled every 6 s, so external changes show late.
- Focus length is not saved between launches. No tray icon or start-with-Windows.
- Full-canvas software redraw: measure CPU with the panel open and music playing.

## Build
`cargo build --release` -> target\release\halo-island.exe (stable Rust, MSVC).

## Next steps
1. Owner runs the checklist in HOW-TO-RUN.txt; fix what fails first.
2. Compare the feel with the reference island and tune springs/sizes (main.rs `tick`).
3. Then consider settings persistence, tray icon, multi-monitor choice.

## 0.3 (untested: written without a Rust compiler, never built)
Added: five wheel-scrolled pages, slide transition, Music/Controls auto selection, pill sliders, six saved accent presets (src/settings.rs).
Not done: GPU/NVML, CPU model and temperature, usage graphs, custom colour picker, animation/behaviour settings, start with Windows, completion polish.
Next: build, fix compile errors, test on Windows, then GPU monitoring.
Added later (also never built): gradient themes, CPU/RAM/GPU cards with graphs, NVML (src/gpu.rs). Not done: CPU temperature/clock, custom colours, solid style, glow slider, theme preview.
