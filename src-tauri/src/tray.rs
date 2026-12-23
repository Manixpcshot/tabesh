//! The icon beside the clock, which keeps Tabesh running (and counting play
//! time) with its window closed, and carries its notices.

use crate::state::Shared;
use crate::windows::wide;
use std::sync::atomic::{AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_WARNING, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, DispatchMessageW,
    GetCursorPos, GetMessageW, LoadIconW, RegisterClassW, RegisterWindowMessageW,
    SetForegroundWindow, TrackPopupMenu, TranslateMessage, IDI_APPLICATION, MF_STRING, MSG,
    TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_APP, WM_LBUTTONUP, WM_RBUTTONUP, WNDCLASSW,
};

/// The message the icon sends its window.
const ICON: u32 = WM_APP + 1;
const OPEN: usize = 1;
const QUIT: usize = 2;
/// The program's own icon among its resources.
const PROGRAM_ICON: usize = 32512;

static APP: OnceLock<(AppHandle, Arc<Shared>)> = OnceLock::new();
/// The hidden window, zero until the icon is up.
static WINDOW: AtomicUsize = AtomicUsize::new(0);
/// Told when Explorer has restarted and forgotten every icon.
static RESTARTED: AtomicU32 = AtomicU32::new(0);

/// Brings the launcher's window back from wherever it is.
pub fn show(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Whether closing the window should only hide it.
pub fn keeps_running(app: &AppHandle) -> bool {
    WINDOW.load(Ordering::Relaxed) != 0
        && app
            .try_state::<Arc<Shared>>()
            .is_some_and(|shared| shared.preferences().close_to_tray)
}

fn copy(target: &mut [u16], text: &str) {
    let last = target.len() - 1;
    for (to, from) in target[..last].iter_mut().zip(text.encode_utf16()) {
        *to = from;
    }
}

fn data(window: HWND) -> NOTIFYICONDATAW {
    // SAFETY: plain data for which zero means "not given".
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = window;
    data.uID = 1;
    data
}

fn add(window: HWND) -> bool {
    let mut icon = data(window);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    icon.uCallbackMessage = ICON;
    // SAFETY: a resource number and, failing that, one of Windows' own icons.
    icon.hIcon = unsafe {
        let own = LoadIconW(GetModuleHandleW(std::ptr::null()), PROGRAM_ICON as *const u16);
        if own.is_null() {
            LoadIconW(std::ptr::null_mut(), IDI_APPLICATION)
        } else {
            own
        }
    };
    copy(&mut icon.szTip, "Tabesh");
    // SAFETY: a filled structure of the stated size.
    unsafe { Shell_NotifyIconW(NIM_ADD, &icon) != 0 }
}

/// A Windows notification from the icon.
pub fn notify(title: &str, text: &str) {
    let window = WINDOW.load(Ordering::Relaxed);
    if window == 0 {
        return;
    }
    let mut notice = data(window as HWND);
    notice.uFlags = NIF_INFO;
    notice.dwInfoFlags = NIIF_WARNING;
    copy(&mut notice.szInfoTitle, title);
    copy(&mut notice.szInfo, text);
    // SAFETY: a filled structure of the stated size.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &notice) };
}

pub fn remove() {
    let window = WINDOW.swap(0, Ordering::Relaxed);
    if window != 0 {
        // SAFETY: names the icon added for this window.
        unsafe { Shell_NotifyIconW(NIM_DELETE, &data(window as HWND)) };
    }
}

fn menu(window: HWND) {
    let Some((app, shared)) = APP.get() else {
        return;
    };
    let farsi = shared.preferences().language == "fa";
    let open = wide(if farsi { "باز کردن Tabesh" } else { "Open Tabesh" });
    let quit = wide(if farsi { "خروج" } else { "Quit" });
    // SAFETY: the menu is destroyed here; the strings outlive the calls.
    let choice = unsafe {
        let menu = CreatePopupMenu();
        AppendMenuW(menu, MF_STRING, OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, QUIT, quit.as_ptr());
        let mut at = POINT { x: 0, y: 0 };
        GetCursorPos(&mut at);
        // Otherwise the menu would stay when the user clicks elsewhere.
        SetForegroundWindow(window);
        let flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON;
        let choice = TrackPopupMenu(menu, flags, at.x, at.y, 0, window, std::ptr::null());
        DestroyMenu(menu);
        choice as usize
    };
    match choice {
        OPEN => show(app),
        QUIT => app.exit(0),
        _ => {}
    }
}

unsafe extern "system" fn procedure(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == ICON {
        match lparam as u32 {
            WM_LBUTTONUP => {
                if let Some((app, _)) = APP.get() {
                    show(app);
                }
            }
            WM_RBUTTONUP => menu(window),
            _ => {}
        }
        return 0;
    }
    if message != 0 && message == RESTARTED.load(Ordering::Relaxed) {
        if add(window) {
            WINDOW.store(window as usize, Ordering::Relaxed);
        }
    }
    // SAFETY: passing on what Windows gave.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

pub fn spawn(app: AppHandle, shared: Arc<Shared>) {
    if APP.set((app, shared)).is_err() {
        return;
    }
    thread::spawn(|| {
        let class = wide("TabeshTray");
        let restarted = wide("TaskbarCreated");
        // SAFETY: the strings and the class outlive their use; the message loop
        // runs on the thread that made the window.
        unsafe {
            RESTARTED.store(
                RegisterWindowMessageW(restarted.as_ptr()),
                Ordering::Relaxed,
            );
            let mut kind: WNDCLASSW = std::mem::zeroed();
            kind.lpfnWndProc = Some(procedure);
            kind.hInstance = GetModuleHandleW(std::ptr::null());
            kind.lpszClassName = class.as_ptr();
            RegisterClassW(&kind);
            let window = CreateWindowExW(
                0,
                class.as_ptr(),
                class.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                kind.hInstance,
                std::ptr::null(),
            );
            if window.is_null() {
                return;
            }
            // At sign-in the taskbar may not be there yet. Until the icon is up,
            // closing the window still quits.
            for _ in 0..60 {
                if add(window) {
                    WINDOW.store(window as usize, Ordering::Relaxed);
                    break;
                }
                thread::sleep(Duration::from_secs(1));
            }
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
    });
}
