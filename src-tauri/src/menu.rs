//! The in-game cheat menu: a window of Tabesh's own, the size of its panel, on
//! top of the game, opened and closed with Alt+W. Nothing is drawn inside the
//! game, so it needs a game in a window or borderless, not exclusive full
//! screen (see [`crate::screen`]).

use crate::state::Shared;
use crate::windows;
use serde::Serialize;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};
use tabesh_core::{catalog, find_game, Game};
use tauri::{
    AppHandle, Manager, PhysicalPosition, PhysicalSize, State, WebviewUrl, WebviewWindowBuilder,
};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, IsIconic, SetForegroundWindow, ShowWindow, SW_RESTORE,
};

/// The panel's size at 96 DPI.
const WIDTH: i32 = 940;
const HEIGHT: i32 = 660;

const LABEL: &str = "cheatmenu";

struct Open {
    game: &'static str,
    /// The window to give the focus back to.
    behind: usize,
    since: Instant,
}

static OPEN: Mutex<Option<Open>> = Mutex::new(None);

fn open() -> std::sync::MutexGuard<'static, Option<Open>> {
    OPEN.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn create(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("menu.html".into()))
        .title("Tabesh Cheats")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .visible(false)
        .build()?;
    Ok(())
}

/// The running game with cheats whose window is this one.
fn game_of(shared: &Shared, window: HWND) -> Option<&'static dyn Game> {
    let pid = windows::window_pid(window);
    let games = shared.games();
    catalog()
        .iter()
        .copied()
        .find(|g| g.cheats().is_some() && games.get(g.id()).is_some_and(|s| s.pids.contains(&pid)))
}

/// Whether Alt+W should be ours at the moment: over a game with cheats, or
/// while the menu is open. Also closes a menu the player has switched away from.
pub fn watch(app: &AppHandle, shared: &Shared) -> bool {
    // SAFETY: no preconditions; a null handle matches nothing.
    let front = unsafe { GetForegroundWindow() };
    let away = open().as_ref().is_some_and(|o| {
        o.since.elapsed() > Duration::from_secs(2)
            && windows::window_pid(front) != std::process::id()
    });
    if away {
        hide(app, false);
    }
    open().is_some() || game_of(shared, front).is_some()
}

/// Alt+W.
pub fn toggle(app: &AppHandle, shared: &Shared) {
    if open().is_some() {
        hide(app, true);
        return;
    }
    // SAFETY: no preconditions.
    let front = unsafe { GetForegroundWindow() };
    if let Some(game) = game_of(shared, front) {
        show(app, game.id(), front);
    }
}

fn show(app: &AppHandle, game: &'static str, behind: HWND) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    // In the middle of the screen the game is on.
    // SAFETY: MONITOR_DEFAULTTOPRIMARY always yields a monitor.
    let monitor = unsafe { MonitorFromWindow(behind, MONITOR_DEFAULTTOPRIMARY) };
    // SAFETY: plain data.
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
    let (mut dpi, mut unused) = (96, 96);
    // SAFETY: a live monitor, valid out-pointers and the struct's size set.
    let found = unsafe {
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut unused);
        GetMonitorInfoW(monitor, &mut info)
    };
    if found != 0 {
        let area = info.rcMonitor;
        let (wide, high) = (area.right - area.left, area.bottom - area.top);
        let width = (WIDTH * dpi as i32 / 96).min(wide * 96 / 100);
        let height = (HEIGHT * dpi as i32 / 96).min(high * 94 / 100);
        let position =
            PhysicalPosition::new(area.left + (wide - width) / 2, area.top + (high - height) / 2);
        // Moved first, so the size is not rescaled on the way to another screen.
        let _ = window.set_position(position);
        let _ = window.set_size(PhysicalSize::new(width as u32, height as u32));
    }
    *open() = Some(Open {
        game,
        behind: behind as usize,
        since: Instant::now(),
    });
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn hide(app: &AppHandle, give_back_focus: bool) {
    let Some(was) = open().take() else { return };
    if give_back_focus {
        let game = was.behind as HWND;
        // SAFETY: a stale handle only makes these calls fail.
        unsafe {
            // A game in exclusive full screen was minimised by the menu.
            if IsIconic(game) != 0 {
                ShowWindow(game, SW_RESTORE);
            }
            SetForegroundWindow(game);
        }
    }
    if let Some(window) = app.get_webview_window(LABEL) {
        let _ = window.hide();
    }
}

#[derive(Serialize)]
pub struct MenuState {
    id: &'static str,
}

/// What the menu should show; nothing while it is closed.
#[tauri::command]
pub fn menu_state() -> Option<MenuState> {
    open().as_ref().map(|o| MenuState { id: o.game })
}

/// The launcher's button, to look at the menu without the game.
#[tauri::command]
pub fn menu_open(id: String, app: AppHandle, shared: State<'_, Arc<Shared>>) -> Result<(), String> {
    let game = find_game(&id)
        .filter(|g| g.cheats().is_some())
        .ok_or("unknown_game")?;
    let pids = shared
        .games()
        .get(game.id())
        .map(|s| s.pids.clone())
        .unwrap_or_default();
    // SAFETY: no preconditions.
    let behind = windows::window_of(&pids).unwrap_or_else(|| unsafe { GetForegroundWindow() });
    show(&app, game.id(), behind);
    Ok(())
}

#[tauri::command]
pub fn menu_close(app: AppHandle) {
    hide(&app, true);
}
