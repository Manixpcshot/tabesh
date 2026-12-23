# Architecture

```
crates/core/       Game knowledge. No dependencies, no Windows APIs, unit-tested.
  src/games/       One file per game: detection, launch plan, process matching, features
                   (`rockstar.rs` is the detection GTA V and RDR2 share).
  src/update.rs    Version comparison and download digests for self-updating.
  src/stores.rs    Steam and Epic install records, shared between games.
  src/widgets.rs   Overlay widgets and the readings they use.
  src/frames.rs    FPS and 1% low from frame timestamps.
  src/art.rs       The user's own game pictures, as `data:` URLs.
  src/overlay.rs   Where the panel sits on the game window.
  src/display.rs   Switches a game's own settings to borderless, and back.
src-tauri/         The Windows app.
  src/monitor.rs   Background scan: installed? running?
  src/playtime.rs  Time played per game (playtime.json).
  src/overlay.rs   Native overlay window (GDI), its own thread.
  src/sensors.rs   Samples the PC and the running game once a second.
  src/fps.rs       Frame timing from Event Tracing for Windows.
  src/rtss.rs      Text and FPS through RivaTuner's shared memory, if it is running.
  src/commands.rs  The API the UI calls.
  src/settings.rs  Per-game preferences (JSON in %APPDATA%\io.github.manixpcshot.tabesh).
  src/updater.rs   Self-update from GitHub releases.
  src/http.rs      HTTPS download on WinHTTP.
  src/windows.rs   Win32 wrappers.
ui/                Launcher window: plain HTML, CSS and JavaScript, no build step.
scripts/           End-to-end smoke test run by CI on the built executables.
```

## Add a game

1. Implement `Game` in `crates/core/src/games/<name>.rs` and add it to `catalog()`.
   `manual_executables()` lists what a user may point Tabesh at.
2. Add card art as `ui/assets/<id>.jpg` and its colour to `GAME_COLORS` in `ui/app.js`
   and `accent()` in `src-tauri/src/overlay.rs`.

The card and the game's page (launch button, manual location, overlay editor and
customization) come from the catalog. Page choices are `PageSettings` in
`src-tauri/src/settings.rs`; a new overview block goes there (`BLOCKS`) and in `OVERVIEW`
in `ui/app.js`.

## Add a widget

Add an entry to `WIDGETS` in `crates/core/src/widgets.rs`. If it needs a new reading,
add a field to `Metrics` and fill it in `src-tauri/src/sensors.rs`. Name it
(`widget.<id>`) in `ui/i18n.js` and give it a sample in `drawPreview()` in `ui/app.js`.
It appears in every game's settings, switched off.

## Languages

All interface text lives in `ui/i18n.js`; English is the default and Persian the
second. Rust sends codes (notes, errors), not sentences.

## Game-specific tools and mods

`Game::features()` lists a game's tools; today they only show as "coming soon".
Anything that changes a game must be **single-player only**: no online sessions
(including GTA Online and multiplayer servers) and no anti-cheat interaction. The
overlay itself never injects into or reads the memory of a game. RivaTuner, when the
user runs it, hooks games itself; Tabesh only writes text into its shared memory.

## Self-update

The app reads the latest GitHub release and compares its tag with its own version.
After the user agrees it downloads the file for its kind of copy, checks size and
SHA-256 against the release's asset digest, and applies it: an installed copy (matched
by the uninstall registry entry) runs `Tabesh-setup.exe /P /R /UPDATE`; a portable
copy renames itself aside, takes its place and starts the new file. So the release
asset names `Tabesh-portable.exe` and `Tabesh-setup.exe` must not change. The files
are not code-signed: the trust anchor is HTTPS to this repository.

The release's description is `RELEASE_NOTES.md`; the app shows the part in its own
language before updating, and on the About page for the version it was built from.

## Controllers

`src-tauri/src/pads.rs` lists HID game controllers and XInput slots, reads them, and
feeds virtual ones through ViGEmBus' IOCTLs (no client library). Report parsing,
button mapping, virtual report layouts and the genuine-or-copy judgement (after
[dualshock-tools](https://github.com/dualshock-tools/dualshock-tools.github.io), MIT)
are in `crates/core/src/pads.rs` with tests.

## Releases

`.github/workflows/release.yml` runs on each push to `main` and publishes
`v<major>.<minor>.<run number>`; bump major or minor in `src-tauri/tauri.conf.json`.
Pull requests run the same build and smoke test without publishing.
