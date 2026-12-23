//! The window's icon, which follows the colour theme. The interface draws it
//! (`ui/icons.js`); the program file and its shortcuts keep the built-in one.

use std::sync::{Mutex, PoisonError};
use tauri::WebviewWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, SendMessageW, HICON, ICON_BIG, ICON_SMALL,
    LR_DEFAULTCOLOR, WM_SETICON,
};

/// The icons the window shows now, by address: small and big.
static SHOWN: Mutex<[usize; 2]> = Mutex::new([0; 2]);

/// An icon made from a PNG image.
fn create(png: &[u8]) -> Option<HICON> {
    // SAFETY: the pointer and length describe the same slice, which Windows
    // only reads; 0x30000 is the format version it asks for.
    let icon = unsafe {
        CreateIconFromResourceEx(
            png.as_ptr(),
            png.len() as u32,
            1,
            0x0003_0000,
            0,
            0,
            LR_DEFAULTCOLOR,
        )
    };
    (!icon.is_null()).then_some(icon)
}

/// `small` is for the title bar and `big` for the taskbar and Alt+Tab.
#[tauri::command]
pub fn set_app_icon(window: WebviewWindow, small: Vec<u8>, big: Vec<u8>) -> Result<(), String> {
    let handle = window.hwnd().map_err(|error| error.to_string())?.0;
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    for (at, (kind, png)) in [(ICON_SMALL, small), (ICON_BIG, big)]
        .into_iter()
        .enumerate()
    {
        let Some(icon) = create(&png) else {
            continue;
        };
        // SAFETY: the handle of a live window; the icon stays until replaced.
        unsafe { SendMessageW(handle.cast(), WM_SETICON, kind as usize, icon as isize) };
        let old = std::mem::replace(&mut shown[at], icon as usize);
        if old != 0 {
            // SAFETY: made here, and the window no longer shows it.
            unsafe { DestroyIcon(old as HICON) };
        }
    }
    Ok(())
}
