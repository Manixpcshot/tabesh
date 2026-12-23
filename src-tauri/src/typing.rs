//! Types a game's own cheat code into it, as the player would.

use crate::windows::{self, wide};
use std::sync::{Mutex, TryLockError};
use std::thread;
use std::time::Duration;
use tabesh_core::cheats::codes::{keystrokes, Entry, ENTER_KEY};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, LoadKeyboardLayoutW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetWindowThreadProcessId, IsIconic, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    WM_INPUTLANGCHANGEREQUEST,
};

const SHIFT_KEY: u16 = 0x2A;
/// Long enough for a game to see each key on its own frame.
const HELD: Duration = Duration::from_millis(30);

/// Brings the game forward and types `text` the way `entry` says. Nothing is typed unless the game has the focus, and
/// a second code asked for while one is being typed is dropped.
pub fn enter(window: usize, pids: &[u32], text: &str, entry: Entry) -> Result<(), String> {
    // Two codes at once would mix their letters.
    static TYPING: Mutex<()> = Mutex::new(());
    let _typing = match TYPING.try_lock() {
        Ok(guard) => guard,
        Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
        Err(TryLockError::WouldBlock) => return Ok(()),
    };
    let window = window as HWND;
    // Shift may be bound to something in the game, and a console ignores case.
    let text = if entry.lowercase {
        text.to_ascii_lowercase()
    } else {
        text.to_string()
    };
    let keys = keystrokes(&text).ok_or("unknown_code")?;
    let focused = || pids.contains(&windows::foreground_pid());
    // SAFETY: a stale handle only makes these calls fail.
    unsafe {
        if IsIconic(window) != 0 {
            ShowWindow(window, SW_RESTORE);
        }
        SetForegroundWindow(window);
    }
    for _ in 0..30 {
        if focused() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
    if !focused() {
        return Err("cheats_focus".into());
    }
    // The codes are English, whatever language the keyboard is on.
    // SAFETY: a stale window gives thread 0, this one; the layout name is
    // NUL-terminated.
    let (before, english) = unsafe {
        let thread = GetWindowThreadProcessId(window, std::ptr::null_mut());
        (
            GetKeyboardLayout(thread),
            LoadKeyboardLayoutW(wide("00000409").as_ptr(), 0),
        )
    };
    set_layout(window, english as isize);
    let typed = type_keys(&keys, entry, focused);
    // The player's own language again, once the game has read the keys.
    if before != english && !before.is_null() {
        thread::sleep(Duration::from_millis(200));
        set_layout(window, before as isize);
    }
    typed
}

fn set_layout(window: HWND, layout: isize) {
    // SAFETY: the message only carries the layout's handle.
    unsafe { PostMessageW(window, WM_INPUTLANGCHANGEREQUEST, 0, layout) };
}

fn type_keys(
    keys: &[(u16, bool)],
    entry: Entry,
    focused: impl Fn() -> bool,
) -> Result<(), String> {
    // Time for the game to resume.
    thread::sleep(Duration::from_millis(500));
    if !entry.open.is_empty() {
        chord(entry.open);
        thread::sleep(Duration::from_millis(400));
    }
    for &(key, shift) in keys {
        // Never into another window, should the player switch away.
        if !focused() {
            return Err("cheats_focus".into());
        }
        tap(key, shift);
    }
    if entry.enter {
        thread::sleep(Duration::from_millis(100));
        tap(ENTER_KEY, false);
    }
    if !entry.close.is_empty() {
        thread::sleep(Duration::from_millis(200));
        if focused() {
            chord(entry.close);
        }
    }
    Ok(())
}

/// Presses keys together, such as Ctrl + Shift + C.
fn chord(keys: &[u16]) {
    for &key in keys {
        send(key, 0);
        thread::sleep(HELD);
    }
    for &key in keys.iter().rev() {
        send(key, KEYEVENTF_KEYUP);
    }
    thread::sleep(HELD);
}

fn tap(key: u16, shift: bool) {
    if shift {
        send(SHIFT_KEY, 0);
    }
    send(key, 0);
    thread::sleep(HELD);
    send(key, KEYEVENTF_KEYUP);
    if shift {
        send(SHIFT_KEY, KEYEVENTF_KEYUP);
    }
    thread::sleep(HELD);
}

fn send(scan: u16, flags: u32) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: scan,
                dwFlags: KEYEVENTF_SCANCODE | flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    // SAFETY: one fully initialised INPUT with its size.
    unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) };
}
