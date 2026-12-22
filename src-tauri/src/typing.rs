//! Types a game's own cheat code into it, as the player would.

use crate::windows::{self, wide};
use std::thread;
use std::time::Duration;
use tabesh_core::cheats::codes::{keystrokes, CONSOLE_KEY, ENTER_KEY};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    LoadKeyboardLayoutW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP,
    KEYEVENTF_SCANCODE, KLF_ACTIVATE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IsIconic, PostMessageW, SetForegroundWindow, ShowWindow, SW_RESTORE, WM_INPUTLANGCHANGEREQUEST,
};

const SHIFT_KEY: u16 = 0x2A;
/// Long enough for a game to see each key on its own frame.
const HELD: Duration = Duration::from_millis(30);

/// Brings the game forward and types `text` and Enter, after opening its
/// console if it has one. Nothing is typed unless the game has the focus.
pub fn enter(window: usize, pids: &[u32], text: &str, console: bool) -> Result<(), String> {
    let window = window as HWND;
    // Shift may be bound to something in the game, and a console ignores case.
    let text = if console {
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
    // SAFETY: a NUL-terminated layout name; the message carries the handle.
    unsafe {
        let english = LoadKeyboardLayoutW(wide("00000409").as_ptr(), KLF_ACTIVATE);
        PostMessageW(window, WM_INPUTLANGCHANGEREQUEST, 0, english as isize);
    }
    // Time for the game to resume.
    thread::sleep(Duration::from_millis(500));
    if console {
        tap(CONSOLE_KEY, false);
        thread::sleep(Duration::from_millis(400));
    }
    for (key, shift) in keys {
        // Never into another window, should the player switch away.
        if !focused() {
            return Err("cheats_focus".into());
        }
        tap(key, shift);
    }
    thread::sleep(Duration::from_millis(100));
    tap(ENTER_KEY, false);
    Ok(())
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
