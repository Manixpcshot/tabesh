# Tabesh

Tabesh (تابش) is a customizable game launcher and overlay for Windows, built with Rust.

## Download

Every merge into `main` publishes a release with two files:

| File | What it is |
| --- | --- |
| [`Tabesh-portable.exe`](https://github.com/Manixpcshot/tabesh/releases/latest/download/Tabesh-portable.exe) | Run it directly, nothing to install. |
| [`Tabesh-setup.exe`](https://github.com/Manixpcshot/tabesh/releases/latest/download/Tabesh-setup.exe) | Installs for the current user (installing needs no administrator). |

Requires 64-bit Windows 10 or 11 with the Microsoft Edge WebView2 Runtime (part of
current Windows; the installer downloads it if missing). The files are not code-signed
yet, so SmartScreen may ask you to confirm with **More info → Run anyway**.

## What it does

- Finds **GTA V** (Steam, Epic Games, Rockstar; Legacy and Enhanced),
  **Red Dead Redemption 2** (Steam, Epic Games, Rockstar), **Minecraft Java** (official Minecraft Launcher), **Brotato**, **Muck**, **Among Us**, **inZOI**, **Counter-Strike 2** and **Dinkum** (Steam, Epic Games).
- Lets you point it at a game folder or `.exe` if it misses one.
- Lists installed games first, shows whether each is ready or running, and starts
  it through its launcher.
- Shows each game as a picture card; clicking it opens the game's page with **Play**,
  the overlay editor, a **Cheats** section (see below) and **Customize**: name, accent,
  your own picture, its height, darkening and blur, the Play button's place, and which
  sections appear in what order. **Settings → Appearance**
  has eight themes plus your own colours, background effects, your own background picture,
  glass cards, corners and interface size.
- Counts **play time** per game (today, last 7 days, all time, a two-week chart), saved in
  `%APPDATA%\io.github.manixpcshot.tabesh\playtime.json`. Only time while Tabesh is open counts.
- Has its own right-click menu for games (play, overlay, picture, customize, reset play
  time) and for the window (pages, themes, view options, full screen).
- **Full screen with overlay**: an overlay window cannot appear over exclusive full screen,
  and Windows minimises such a game when the cheat menu opens. So for a game with the overlay
  or cheats on, Tabesh switches it to borderless by itself, in the game's own settings: GTA V,
  RDR2, Minecraft and Unity games such as Muck (in the registry). It looks the same, the
  original is kept and put back when you switch it off, and it can be turned off entirely in
  Settings. Games are never changed while running, and games with anti-cheat not at all.
  A windowed game can be stretched over the screen the same way. Nothing is injected.
- **Cheats**, marked with a star in the library. Press <kbd>Alt</kbd>+<kbd>W</kbd> in the game
  for a menu over it (borderless or windowed mode), or use the game's page. Nothing reads or
  writes game memory from outside.
  - **Brotato** (single player and local co-op): health, materials, one-hit kills, wave timer,
    speeds, levels, stats, magnet, legendary items and weapons, weapon slots; also F1–F8 in game. Adds an `override.cfg` and a `TabeshCheats`
    folder, and backs up the save first.
  - **Muck** (your own games with friends): god mode, stamina, one hit, speed, jump, infinite
    jumps and arrows, kill all enemies, free chests, crafting without materials, best gear,
    coins, stacks, power-ups, time of day. Adds [BepInEx](https://github.com/BepInEx/BepInEx) (LGPL-2.1) and a
    plugin.
  - **GTA V** and **Red Dead Redemption 2** (story mode only): Tabesh types the games' own
    cheat codes, all of RDR2's 37. Nothing is added to the game. In RDR2 open the cheat code box
    first; codes such as infinite ammo also need their newspaper (the app says which).

  - **Games found in your library** that have codes of their own (typed, never loaded):
    Half-Life, Portal, Left 4 Dead, Skyrim, Oblivion, Fallout 3 / New Vegas / 4, Starfield,
    Quake, classic DOOM, the GTA III trilogy, Garry's Mod, The Witcher 3, Valheim, Don't
    Starve, Factorio, The Sims 1 to 4, SimCity 4, Euro and American Truck Simulator,
    StarCraft, Warcraft III, Age of Empires II, Hearts of Iron IV, Crusader Kings III,
    Europa Universalis IV, Stellaris, Mount & Blade II, inZOI, Age of Empires (DE and III),
    Age of Mythology, Warcraft II, Empire Earth, Duke Nukem 3D, Heretic, Hexen, Unreal Gold,
    Deus Ex, Morrowind, Neverwinter Nights EE, Knights of the Old Republic, Jedi Academy,
    DOOM 3, Quake 4, Max Payne 1 and 2, Subnautica and Below Zero, ARK: Survival Evolved,
    The Binding of Isaac: Rebirth, 7 Days to Die, F.E.A.R., Vampire: The Masquerade –
    Bloodlines, Unreal Tournament 2004, Quake III Arena, Crusader Kings II, Jedi Outcast,
    Unreal Tournament (1999), Age of Empires IV, Call of Duty, Crysis,
    Baldur's Gate / Icewind Dale / Planescape: Torment (Enhanced Editions),
    Return to Castle Wolfenstein, Medal of Honor: Allied Assault,
    Knights of the Old Republic II and Neverwinter Nights 2.
    Minecraft: Java Edition has chat commands. Single player only.
  Switching a game's cheats off removes everything Tabesh added.
- **Controllers**: a live drawing of a DualSense, DualShock 4, Xbox or generic controller to
  test every button and stick, with a genuine-or-copy check for Sony controllers on USB (a
  heuristic; Xbox controllers cannot be checked). A controller games do not know can be shown to
  them as an Xbox 360 or DualShock 4 through [ViGEmBus](https://github.com/nefarius/ViGEmBus)
  (BSD-3, installed with `winget` when you ask; the project is no longer developed). Stats has a
  Controllers tab with battery, report rate and stick drift.
- **Control**: colours and effects for the motherboard (and the case fans on its ARGB
  headers), memory, graphics card and coolers, through [OpenRGB](https://openrgb.org)
  (GPL-2.0). A 2D drawing of the case previews the colours; click a part to set it. Tabesh can install it with `winget`, along with the PawnIO driver, and starts its
  local server when asked (Windows asks for permission). Lights only, not fan speed; fans that
  only have a remote or button cannot be controlled.
  Ready-made moving effects (breathing, rainbow, comet, Aurora, Lava and more, plus your own)
  are drawn by Tabesh while it is open.
- **Cleaner**: frees memory programs are not using (by hand, when a game starts or whenever
  memory fills up) and empties temporary files, crash reports, caches and the Recycle Bin.
- **Stats**: processor, graphics card, memory, motherboard, fans, drives and system
  specifications, with temperatures, power, clocks and two-minute graphs. Load and specs need
  nothing; temperatures and power are read by an elevated helper built on
  [LibreHardwareMonitor](https://github.com/LibreHardwareMonitor/LibreHardwareMonitor)'s library
  (MPL-2.0, included), with the PawnIO driver for the processor and motherboard. Drive health is
  read with [smartmontools](https://www.smartmontools.org) (GPL-2.0), which Tabesh can install.
  Windows asks for permission once per session.
- **Themes**: each colour theme has its own app icon, shown in the window, the taskbar and the
  logo. The program file and its shortcuts keep the Tabesh sun.
- **Library**: a Steam-style home — a wide "Continue playing" banner, shelves for
  games that are playing, pinned and recently played, filter chips (favourites,
  ready, running, with cheats, not installed), search, and sort by name, most
  played or recently played.
  Games installed by Steam, Epic, GOG, Ubisoft, EA and Xbox are listed by themselves; any other
  program can be added by hand. Closing the window leaves Tabesh in the notification area.
- **More**: a temperature warning, benchmark recording (<kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>B</kbd>),
  lighting profiles per game, browser cache cleaning, controller rumble, light bar and deadzone,
  and fan speeds with fixed safety limits.
- **Settings**: start with Windows (optionally minimised), come back after a game, and save,
  restore or reset your settings.
- **Overlay in true full screen**: the first time an overlay is on, Tabesh installs RivaTuner
  Statistics Server with `winget` (Windows asks for permission; can be turned off in
  Settings). RivaTuner draws inside the game, so the overlay and FPS show even with the game
  set to Fullscreen. Tabesh starts it when you press Play.
- The overlay can be dragged anywhere and styled: font, colours, width, corners, spacing,
  border, text only, custom title and ready-made looks.
- Draws a per-game overlay with FPS, 1% low, frame time, CPU, GPU, video memory, RAM,
  RAM cache, the game's memory, network speed, session time and clock. Choose the
  widgets and their order, a panel or a one-line bar, position, margins, size, opacity,
  colours and a show/hide hotkey (default <kbd>Ctrl</kbd>+<kbd>Shift</kbd>+<kbd>O</kbd>).
- Shows the same readings live, with one-minute graphs, under the library (**This PC**).
- Updates itself: it checks the latest release at startup (can be turned off) or from
  **Settings → About**, and installs it only after you agree, then restarts.
- Asks for **administrator rights once** as it starts, so the sensors, drives and lights
  need no prompts of their own; games and web pages are still started without them.
  Decline, or turn it off in **Settings → General**, and it runs as before. Starting with
  Windows never prompts: **Restart as administrator** is there when you want it.
- **Guide**: which games have cheats, and links to official and free game stores, including
  Iranian sellers of keys and gift cards.
- English and Persian interface, with its own title bar (<kbd>F11</kbd> for full screen).

The overlay is a separate click-through window that works with **Borderless** and
**Windowed** modes; Tabesh injects nothing into the game. Keep it open (minimised is
fine) while you play.

- **Exclusive fullscreen** hides ordinary windows. If RivaTuner Statistics Server (comes
  with MSI Afterburner) is running, Tabesh shows its readings through it instead, as
  plain text. RivaTuner does its own drawing inside the game, under its own settings.
- **FPS** comes from Windows frame events, which Windows only lets administrators and
  "Performance Log Users" read. Press **Allow FPS** once, then sign out and in. With
  RivaTuner running, its frame rate is used and no permission is needed.

## Planned

- Widgets for CPU and GPU temperatures and network latency.
- Practice tools and mod support, for single-player only.

## Development

```powershell
cargo test -p tabesh-core           # game detection and overlay logic (any OS)
./scripts/build-sensors.ps1         # the Stats page's sensor reader (.NET SDK)
npx @tauri-apps/cli@2 dev           # run the app (Windows)
npx @tauri-apps/cli@2 build         # portable exe and installer (Windows)
```

See [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) for how to add games and widgets.
