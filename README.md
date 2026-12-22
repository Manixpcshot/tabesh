# Tabesh

Tabesh (تابش) is a customizable game launcher and overlay for Windows, built with Rust.

## Download

Every merge into `main` publishes a release with two files:

| File | What it is |
| --- | --- |
| [`Tabesh-portable.exe`](https://github.com/Manixpcshot/tabesh/releases/latest/download/Tabesh-portable.exe) | Run it directly, nothing to install. |
| [`Tabesh-setup.exe`](https://github.com/Manixpcshot/tabesh/releases/latest/download/Tabesh-setup.exe) | Installs for the current user (no administrator needed). |

Requires 64-bit Windows 10 or 11 with the Microsoft Edge WebView2 Runtime (part of
current Windows; the installer downloads it if missing). The files are not code-signed
yet, so SmartScreen may ask you to confirm with **More info → Run anyway**.

## What it does

- Finds **GTA V** (Steam, Epic Games, Rockstar; Legacy and Enhanced),
  **Red Dead Redemption 2** (Steam, Epic Games, Rockstar), **Minecraft Java** (official Minecraft Launcher) and **Brotato** (Steam, Epic Games).
- Lets you point it at a game folder or `.exe` if it misses one.
- Lists installed games first, shows whether each is ready or running, and starts
  it through its launcher.
- Draws a per-game overlay with RAM, CPU, session time and clock widgets. Position,
  margins, size, opacity, colours, widget order and a show/hide hotkey
  (default <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd>) are configurable, with a live preview.
- Updates itself: it checks the latest release at startup (can be turned off) or from
  **Settings → About**, and installs it only after you agree, then restarts.
- English and Persian interface, with its own title bar (<kbd>F11</kbd> for full screen).

The overlay is a separate click-through window. It works with **Borderless** and
**Windowed** modes, not exclusive fullscreen, and injects nothing into the game.
Keep Tabesh open (minimised is fine) while you play.

## Planned

- Widgets for FPS, network latency, and CPU and GPU temperatures.
- Practice tools and mod support, for single-player only.

## Development

```powershell
cargo test -p tabesh-core           # game detection and overlay logic (any OS)
npx @tauri-apps/cli@2 dev           # run the app (Windows)
npx @tauri-apps/cli@2 build         # portable exe and installer (Windows)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how to add games and widgets.
