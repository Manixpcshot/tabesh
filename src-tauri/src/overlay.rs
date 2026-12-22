//! The in-game overlay: a small native window floating above the game.
//!
//! It is an ordinary topmost, click-through window that never takes focus.
//! Nothing is injected into the game, so it works with windowed and borderless
//! modes (not exclusive fullscreen) and does not interact with anti-cheat.

use crate::settings::OverlaySettings;
use crate::state::Shared;
use crate::windows::{self, wide};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::{Arc, OnceLock};
use std::thread;
use tabesh_core::overlay::{place, Rect};
use tabesh_core::widgets::{widgets, Reading};
use tabesh_core::{catalog, find_game, Game};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TICK_MS: u32 = 500;
/// Unscaled (96 DPI) measurements.
const WIDTH: i32 = 250;
const PADDING: i32 = 14;
const HEADER: i32 = 22;
const LINE: i32 = 44;
const MARGIN: i32 = 16;

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

/// Everything needed to paint the panel.
#[derive(Default)]
struct Frame {
    title: String,
    accent: u32,
    readings: Vec<Reading>,
    scale: f32,
}

thread_local! {
    static FRAME: RefCell<Frame> = RefCell::default();
}

pub fn spawn(shared: Arc<Shared>) {
    let _ = SHARED.set(shared);
    thread::spawn(run);
}

/// The window lives on its own thread with its own message loop, so a busy UI
/// never stalls it.
fn run() {
    let class = wide("TabeshOverlay");
    // SAFETY: standard window class registration, creation and message loop; all
    // strings outlive the calls that read them.
    unsafe {
        let instance = GetModuleHandleW(null());
        let window_class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        if RegisterClassW(&window_class) == 0 {
            return;
        }
        let window = CreateWindowExW(
            WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE,
            class.as_ptr(),
            wide("Tabesh Overlay").as_ptr(),
            WS_POPUP,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return;
        }
        SetTimer(window, 1, TICK_MS, None);
        let mut message: MSG = std::mem::zeroed();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_TIMER => {
            update(window);
            0
        }
        WM_PAINT => {
            paint(window);
            0
        }
        // SAFETY: forwarding the arguments we were given.
        _ => unsafe { DefWindowProcW(window, message, wparam, lparam) },
    }
}

/// Decides whether the overlay should be visible, and where.
fn target(shared: &Shared) -> Option<(&'static dyn Game, OverlaySettings, Rect, HWND)> {
    if let Some(game) = shared.preview().and_then(find_game) {
        let mut area = RECT::default();
        // SAFETY: SPI_GETWORKAREA writes one RECT.
        unsafe {
            SystemParametersInfoW(
                SPI_GETWORKAREA,
                0,
                std::ptr::addr_of_mut!(area).cast::<c_void>(),
                0,
            )
        };
        let rect = Rect {
            x: area.left,
            y: area.top,
            width: area.right - area.left,
            height: area.bottom - area.top,
        };
        let settings = shared.overlay_settings(game.id());
        // SAFETY: no preconditions.
        return Some((game, settings, rect, unsafe { GetForegroundWindow() }));
    }

    // SAFETY: no preconditions; a null or stale handle fails the checks below.
    let window = unsafe { GetForegroundWindow() };
    let pid = windows::window_pid(window);
    let game = {
        let games = shared.games();
        catalog()
            .iter()
            .copied()
            .find(|g| games.get(g.id()).is_some_and(|s| s.pids.contains(&pid)))?
    };
    let settings = shared.overlay_settings(game.id());
    if !settings.enabled {
        return None;
    }
    let mut client = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    // SAFETY: both out-pointers are valid for the duration of the calls.
    unsafe {
        if IsIconic(window) != 0
            || GetClientRect(window, &mut client) == 0
            || ClientToScreen(window, &mut origin) == 0
        {
            return None;
        }
    }
    let rect = Rect {
        x: origin.x,
        y: origin.y,
        width: client.right,
        height: client.bottom,
    };
    (rect.width > 0 && rect.height > 0).then_some((game, settings, rect, window))
}

fn update(window: HWND) {
    let Some(shared) = SHARED.get() else { return };
    let visible = target(shared).and_then(|(game, settings, rect, game_window)| {
        let metrics = windows::metrics();
        let readings: Vec<Reading> = widgets()
            .iter()
            .filter(|w| !settings.hidden_widgets.iter().any(|id| id == w.id()))
            .filter_map(|w| w.read(&metrics))
            .collect();
        (!readings.is_empty()).then_some((game, settings, rect, game_window, readings))
    });
    let Some((game, settings, rect, game_window, readings)) = visible else {
        // SAFETY: `window` is our live overlay window.
        unsafe { ShowWindow(window, SW_HIDE) };
        return;
    };

    let scale = monitor_scale(game_window);
    let px = |value: i32| (value as f32 * scale).round() as i32;
    let height = PADDING * 2 + HEADER + LINE * readings.len() as i32 - 6;
    let panel = place(rect, (px(WIDTH), px(height)), settings.corner, px(MARGIN));

    FRAME.with_borrow_mut(|frame| {
        *frame = Frame {
            title: format!("TABESH  ·  {}", game.title()),
            accent: accent(game.id()),
            readings,
            scale,
        };
    });

    // SAFETY: `window` is our live overlay window; the region is owned by the
    // system once SetWindowRgn succeeds.
    unsafe {
        let alpha = (u32::from(settings.opacity) * 255 / 100) as u8;
        SetLayeredWindowAttributes(window, 0, alpha, LWA_ALPHA);
        let region =
            CreateRoundRectRgn(0, 0, panel.width + 1, panel.height + 1, px(16), px(16));
        SetWindowRgn(window, region, 1);
        // Re-asserting topmost every tick keeps us above borderless games.
        SetWindowPos(
            window,
            HWND_TOPMOST,
            panel.x,
            panel.y,
            panel.width,
            panel.height,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        InvalidateRect(window, null(), 0);
    }
}

fn monitor_scale(window: HWND) -> f32 {
    let (mut x, mut y) = (96, 96);
    // SAFETY: MONITOR_DEFAULTTONEAREST always yields a monitor.
    unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as f32 / 96.0
}

const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

fn accent(game_id: &str) -> u32 {
    match game_id {
        "gta-v" => rgb(255, 122, 61),
        "minecraft-java" => rgb(84, 214, 110),
        _ => rgb(120, 140, 255),
    }
}

fn paint(window: HWND) {
    // SAFETY: the usual BeginPaint/EndPaint pair with an off-screen buffer; every
    // GDI object created here is deselected and deleted before returning.
    unsafe {
        let mut paint: PAINTSTRUCT = std::mem::zeroed();
        let screen = BeginPaint(window, &mut paint);
        let mut client = RECT::default();
        GetClientRect(window, &mut client);
        let buffer = CreateCompatibleDC(screen);
        let bitmap = CreateCompatibleBitmap(screen, client.right, client.bottom);
        let previous = SelectObject(buffer, bitmap);

        FRAME.with_borrow(|frame| draw(buffer, client, frame));

        BitBlt(screen, 0, 0, client.right, client.bottom, buffer, 0, 0, SRCCOPY);
        SelectObject(buffer, previous);
        DeleteObject(bitmap);
        DeleteDC(buffer);
        EndPaint(window, &paint);
    }
}

/// # Safety
/// `dc` must be a valid device context.
unsafe fn draw(dc: HDC, client: RECT, frame: &Frame) {
    let px = |value: i32| (value as f32 * frame.scale).round() as i32;
    let fill = |area: RECT, color: u32| unsafe {
        let brush = CreateSolidBrush(color);
        FillRect(dc, &area, brush);
        DeleteObject(brush);
    };
    let font = |size: i32, weight: u32| unsafe {
        CreateFontW(
            -px(size),
            0,
            0,
            0,
            weight as _,
            0,
            0,
            0,
            DEFAULT_CHARSET as _,
            OUT_DEFAULT_PRECIS as _,
            CLIP_DEFAULT_PRECIS as _,
            CLEARTYPE_QUALITY as _,
            0,
            wide("Segoe UI").as_ptr(),
        )
    };
    let text = |content: &str, mut area: RECT, color: u32, format: u32| unsafe {
        let content = wide(content);
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            content.as_ptr(),
            -1,
            &mut area,
            format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX,
        );
    };
    let row = |top: i32, height: i32| RECT {
        left: px(PADDING),
        top: px(top),
        right: client.right - px(PADDING),
        bottom: px(top + height),
    };

    fill(client, rgb(12, 14, 22));
    fill(
        RECT {
            right: px(4),
            ..client
        },
        frame.accent,
    );

    let small = font(11, FW_BOLD);
    let large = font(14, FW_SEMIBOLD);
    unsafe {
        SetBkMode(dc, TRANSPARENT as _);
        let original = SelectObject(dc, small);
        text(&frame.title, row(PADDING - 4, HEADER), frame.accent, DT_LEFT);

        for (index, reading) in frame.readings.iter().enumerate() {
            let top = PADDING + HEADER + LINE * index as i32;
            SelectObject(dc, small);
            text(reading.label, row(top, 24), rgb(150, 158, 180), DT_LEFT);
            SelectObject(dc, large);
            text(&reading.value, row(top, 24), rgb(240, 243, 252), DT_RIGHT);
            if let Some(ratio) = reading.ratio {
                let track = row(top + 28, 6);
                fill(track, rgb(38, 43, 60));
                let width = (track.right - track.left) as f32 * ratio;
                fill(
                    RECT {
                        right: track.left + width.round() as i32,
                        ..track
                    },
                    frame.accent,
                );
            }
        }

        SelectObject(dc, original);
        DeleteObject(small);
        DeleteObject(large);
    }
}
