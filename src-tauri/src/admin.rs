//! Running as an administrator. The sensors, drives, lights and frame timings
//! all need one, so Tabesh asks Windows once as it starts and every helper it
//! starts later needs no question of its own. Games and web pages are started
//! without those rights again (see [`crate::windows::launch`]).

use crate::windows::{self, wide};
use std::ptr::null_mut;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, ChangeWindowMessageFilterEx, FindWindowExW,
    GetWindowThreadProcessId, SendMessageTimeoutW, MSGFLT_ALLOW, SMTO_NORMAL, WM_COPYDATA,
};

/// Tells an elevated start to wait for the copy it replaces to leave.
const REPLACE_FLAG: &str = "--replace";
const IDENTIFIER: &str = "io.github.manixpcshot.tabesh";
/// What `tauri-plugin-single-instance` expects in a second instance's message.
const SECOND_INSTANCE: usize = 1543;

/// The window through which the running Tabesh hears of another start.
fn running() -> Option<*mut core::ffi::c_void> {
    let class = wide(format!("{IDENTIFIER}-sic"));
    let title = wide(format!("{IDENTIFIER}-siw"));
    // SAFETY: NUL-terminated strings.
    let window =
        unsafe { FindWindowExW(null_mut(), null_mut(), class.as_ptr(), title.as_ptr()) };
    (!window.is_null()).then_some(window)
}

/// Lets a start without rights reach this elevated copy, which Windows would
/// otherwise keep out. All it can do is bring the window to the front.
pub fn hear_others() {
    if let Some(window) = running() {
        // SAFETY: a window of this process.
        unsafe { ChangeWindowMessageFilterEx(window, WM_COPYDATA, MSGFLT_ALLOW, null_mut()) };
    }
}

/// Asks a running copy to show itself. Needed because Windows hides an elevated
/// copy's single-instance lock from one that is not.
fn hand_over() -> bool {
    let Some(window) = running() else {
        return false;
    };
    let message = b"\0tabesh";
    let data = COPYDATASTRUCT {
        dwData: SECOND_INSTANCE,
        cbData: message.len() as u32,
        lpData: message.as_ptr().cast_mut().cast(),
    };
    // SAFETY: a valid structure that outlives the synchronous call.
    unsafe {
        let mut process = 0;
        GetWindowThreadProcessId(window, &mut process);
        AllowSetForegroundWindow(process);
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            0,
            std::ptr::addr_of!(data) as isize,
            SMTO_NORMAL,
            5_000,
            null_mut(),
        ) != 0
    }
}

/// The user's choice, read before the app and its settings exist.
fn wanted() -> bool {
    let Some(settings) = std::env::var_os("APPDATA").and_then(|folder| {
        let file = std::path::Path::new(&folder)
            .join(IDENTIFIER)
            .join("settings.json");
        std::fs::read(file).ok()
    }) else {
        return true;
    };
    serde_json::from_slice::<serde_json::Value>(&settings)
        .ok()
        .and_then(|settings| settings["preferences"]["run_as_admin"].as_bool())
        .unwrap_or(true)
}

/// Returns `false` when this process has nothing left to do: another copy is
/// running, or an elevated one has taken its place.
pub fn start() -> bool {
    let has = |flag: &str| std::env::args().any(|arg| arg == flag);
    if has(REPLACE_FLAG) {
        for _ in 0..100 {
            if running().is_none() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    if windows::is_elevated() {
        return true;
    }
    if hand_over() {
        return false;
    }
    // Only an administrator's own account is asked: elevating another account
    // would open that account's games and settings.
    // Nor at sign-in, where a prompt nobody expects would only be in the way.
    let asked = windows::can_elevate() && !has(windows::AUTOSTART_FLAG) && wanted();
    // Declining the prompt just starts Tabesh as before.
    !(asked && windows::relaunch_elevated(&[]).is_ok())
}

/// Swaps this copy for an elevated one, for a start that was not asked: at
/// sign-in, or when the prompt was declined.
#[tauri::command]
pub async fn restart_elevated(app: tauri::AppHandle) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(|| windows::relaunch_elevated(&[REPLACE_FLAG]))
        .await
        .map_err(|error| format!("launch_failed:{error}"))?
        .map_err(|code| format!("launch_failed:{code}"))?;
    app.exit(0);
    Ok(())
}
