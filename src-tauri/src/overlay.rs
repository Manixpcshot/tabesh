//! The in-game overlay: a small native window floating above the game.
//!
//! It is an ordinary topmost, click-through window that never takes focus.
//! Nothing is injected into the game, so it works with windowed and borderless
//! modes (not exclusive fullscreen) and does not interact with anti-cheat. A
//! game can be kept borderless so that it works there too (see [`fill_screen`]).
//! A global hotkey hides and shows it.

use crate::menu;
use crate::rtss;
use crate::benchmark;
use crate::settings::{Hotkey, Layout, OverlaySettings, Renderer};
use crate::state::Shared;
use crate::windows::{self, wide};
use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use tauri::AppHandle;
use tabesh_core::overlay::{place, place_free, Rect};
use tabesh_core::widgets::{find_widget, Reading};
use tabesh_core::{catalog, find_game, Game};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, VK_F10,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER: usize = 1;
const HOTKEY: i32 = 1;
/// Alt+W, for the cheat menu.
const MENU_HOTKEY: i32 = 2;
/// Ctrl+Shift+B starts and stops a benchmark.
const BENCH_HOTKEY: i32 = 3;
/// Unscaled (96 DPI, 100% size) measurements.
const PADDING: i32 = 14;
const HEADER: i32 = 22;
const ROW: i32 = 24;
const BAR: i32 = 14;
/// The strip layout: row height and the space between readings.
const STRIP: i32 = 26;
const SPACING: i32 = 10;
/// Painted where nothing should show while there is no background.
const SEE_THROUGH: u32 = rgb(1, 2, 3);

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
/// Set by the hotkey.
static HIDDEN: AtomicBool = AtomicBool::new(false);

/// Everything needed to paint the panel.
#[derive(Default)]
struct Frame {
    /// `None` when the title is switched off.
    title: Option<String>,
    accent: u32,
    /// `None` leaves only the text.
    background: Option<u32>,
    text: u32,
    label: u32,
    font: String,
    radius: i32,
    spacing: i32,
    show_stripe: bool,
    border: bool,
    show_bars: bool,
    readings: Vec<Reading>,
    /// Left and top of each reading in the strip layout, in pixels; empty for
    /// the panel layout.
    cells: Vec<(i32, i32)>,
    scale: f32,
}

/// Overlay-thread state.
#[derive(Default)]
struct Local {
    /// Whether a line of ours may be on RTSS's display.
    in_rtss: bool,
    hotkey: Option<Hotkey>,
    /// Whether Alt+W is registered.
    menu_key: bool,
    /// Whether Ctrl+Shift+B is registered.
    bench_key: bool,
    interval: u32,
}

thread_local! {
    static FRAME: RefCell<Frame> = RefCell::default();
    static LOCAL: RefCell<Local> = RefCell::default();
}

pub fn spawn(app: AppHandle, shared: Arc<Shared>) {
    let _ = APP.set(app);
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
        SetTimer(window, TIMER, 500, None);
        apply_preferences(window);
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
            apply_preferences(window);
            watch_menu(window);
            watch_benchmark(window);
            update(window);
            0
        }
        WM_HOTKEY if wparam == MENU_HOTKEY as WPARAM => {
            if let (Some(app), Some(shared)) = (APP.get(), SHARED.get()) {
                menu::toggle(app, shared);
            }
            0
        }
        WM_HOTKEY if wparam == BENCH_HOTKEY as WPARAM => {
            if let Some(shared) = SHARED.get() {
                benchmark::toggle(shared);
            }
            0
        }
        WM_HOTKEY => {
            HIDDEN.fetch_xor(true, Ordering::Relaxed);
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

/// Alt+W is taken only where it means something, so that other programs keep
/// it the rest of the time.
fn watch_menu(window: HWND) {
    let (Some(app), Some(shared)) = (APP.get(), SHARED.get()) else {
        return;
    };
    let wanted = menu::watch(app, shared);
    LOCAL.with_borrow_mut(|local| {
        if wanted == local.menu_key {
            return;
        }
        // SAFETY: the id is ours.
        unsafe {
            if wanted {
                local.menu_key = RegisterHotKey(
                    window,
                    MENU_HOTKEY,
                    MOD_ALT | MOD_NOREPEAT,
                    u32::from(b'W'),
                ) != 0;
            } else {
                UnregisterHotKey(window, MENU_HOTKEY);
                local.menu_key = false;
            }
        }
    });
}

/// Like Alt+W, the benchmark's keys are taken only while a game runs.
fn watch_benchmark(window: HWND) {
    let Some(shared) = SHARED.get() else { return };
    let wanted = shared.games().values().any(|game| !game.pids.is_empty());
    LOCAL.with_borrow_mut(|local| {
        if wanted == local.bench_key {
            return;
        }
        // SAFETY: the id is ours.
        unsafe {
            if wanted {
                local.bench_key = RegisterHotKey(
                    window,
                    BENCH_HOTKEY,
                    MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
                    u32::from(b'B'),
                ) != 0;
            } else {
                UnregisterHotKey(window, BENCH_HOTKEY);
                local.bench_key = false;
            }
        }
    });
}

/// Follows changes to the refresh rate and the hotkey.
fn apply_preferences(window: HWND) {
    let Some(shared) = SHARED.get() else { return };
    let preferences = shared.preferences();
    let interval = preferences.refresh_ms.clamp(250, 2000);
    LOCAL.with_borrow_mut(|local| {
        if local.interval != interval {
            local.interval = interval;
            // SAFETY: re-arming the timer of our own window.
            unsafe { SetTimer(window, TIMER, interval, None) };
        }
        if local.hotkey != Some(preferences.hotkey) {
            HIDDEN.store(false, Ordering::Relaxed);
            let key = match preferences.hotkey {
                Hotkey::Off => None,
                Hotkey::CtrlShiftO => Some((MOD_CONTROL | MOD_SHIFT, u32::from(b'O'))),
                Hotkey::CtrlAltO => Some((MOD_CONTROL | MOD_ALT, u32::from(b'O'))),
                Hotkey::CtrlShiftF10 => Some((MOD_CONTROL | MOD_SHIFT, u32::from(VK_F10))),
            };
            // SAFETY: the id is ours.
            let registered = unsafe {
                UnregisterHotKey(window, HOTKEY);
                key.is_none_or(|(modifiers, key)| {
                    RegisterHotKey(window, HOTKEY, modifiers | MOD_NOREPEAT, key) != 0
                })
            };
            // The keys may be taken, e.g. by the copy of Tabesh that is closing
            // after an update; try again on the next tick.
            local.hotkey = registered.then_some(preferences.hotkey);
        }
    });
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
            .into_iter()
            .find(|g| games.get(g.id()).is_some_and(|s| s.pids.contains(&pid)))?
    };
    let settings = shared.overlay_settings(game.id());
    if !settings.enabled || HIDDEN.load(Ordering::Relaxed) {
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

/// Stretches a windowed game over its screen without a frame, for the games the
/// user asked it for. It then looks like full screen and the overlay shows.
///
/// An OpenGL game that exactly covers the screen is often given exclusive
/// fullscreen by the driver, hiding every other window; one row of pixels past
/// the screen's edge prevents that.
fn fill_screen(shared: &Shared) {
    // SAFETY: no preconditions; a null or stale handle fails the calls below.
    let window = unsafe { GetForegroundWindow() };
    let pid = windows::window_pid(window);
    let game = {
        let games = shared.games();
        catalog()
            .into_iter()
            .find(|g| games.get(g.id()).is_some_and(|s| s.pids.contains(&pid)))
    };
    let Some(game) = game else { return };
    let stretch = shared.fills_screen(game.id());
    let nudge = game.opengl() && (stretch || shared.overlay_settings(game.id()).enabled);
    if !stretch && !nudge {
        return;
    }
    // SAFETY: the out-pointers are valid; only the window's frame and place are
    // changed, and a hung window is left alone so this thread cannot hang too.
    unsafe {
        let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
        let frame = WS_CAPTION | WS_THICKFRAME;
        let mut client = RECT::default();
        let mut outer = RECT::default();
        if IsIconic(window) != 0
            || IsHungAppWindow(window) != 0
            || GetClientRect(window, &mut client) == 0
            || GetWindowRect(window, &mut outer) == 0
            // Not a message box or splash screen.
            || client.right < 600
            || client.bottom < 400
        {
            return;
        }
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(
            MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) == 0
        {
            return;
        }
        let area = monitor.rcMonitor;
        if style & frame != 0 {
            if !stretch {
                return;
            }
            SetWindowLongPtrW(window, GWL_STYLE, (style & !(frame | WS_MAXIMIZE)) as isize);
        } else if !(nudge
            && outer.left == area.left
            && outer.top == area.top
            && outer.right == area.right
            && outer.bottom == area.bottom)
        {
            return;
        }
        SetWindowPos(
            window,
            null_mut(),
            area.left,
            area.top,
            area.right - area.left,
            area.bottom - area.top + i32::from(game.opengl()),
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS,
        );
    }
}

fn update(window: HWND) {
    let Some(shared) = SHARED.get() else { return };
    fill_screen(shared);
    let visible = target(shared).and_then(|(game, settings, rect, game_window)| {
        let mut metrics = shared.metrics();
        metrics.time = windows::metrics().time;
        metrics.session = shared
            .games()
            .get(game.id())
            .map(|s| s.since.map_or_else(Default::default, |since| since.elapsed()));
        let readings: Vec<Reading> = settings
            .widgets
            .iter()
            .filter_map(|id| find_widget(id))
            .filter_map(|w| w.read(&metrics))
            .collect();
        (!readings.is_empty()).then_some((game, settings, rect, game_window, readings))
    });

    // RTSS draws inside the game, which works even in exclusive fullscreen. A
    // game that takes the whole screen may be in it without Windows saying so,
    // so RTSS is used for those too once it is inside them.
    let through_rtss =
        visible
            .as_ref()
            .is_some_and(|(game, settings, _, game_window, readings)| {
                let wanted = match shared.preferences().renderer {
                    Renderer::Rtss => true,
                    Renderer::Auto => {
                        windows::exclusive_fullscreen()
                            || (covers_monitor(*game_window)
                                && rtss::hooked(windows::window_pid(*game_window)))
                    }
                    Renderer::Window => false,
                };
                wanted
                    && shared.preview().is_none()
                    && {
                        let title = title(shared, *game, settings);
                        rtss::show(&rtss_text(game.id(), &title, settings, readings))
                    }
            });
    if LOCAL.with_borrow_mut(|local| std::mem::replace(&mut local.in_rtss, through_rtss))
        && !through_rtss
    {
        rtss::release();
    }

    let Some((game, settings, rect, game_window, readings)) = visible.filter(|_| !through_rtss)
    else {
        // SAFETY: `window` is our live overlay window.
        unsafe { ShowWindow(window, SW_HIDE) };
        return;
    };

    let scale = monitor_scale(game_window) * f32::from(settings.scale) / 100.0;
    let px = |value: i32| (value as f32 * scale).round() as i32;
    let title = title(shared, game, &settings);
    let margin = (
        px(i32::from(settings.margin_x)),
        px(i32::from(settings.margin_y)),
    );
    let (size, cells) = match settings.layout {
        Layout::Panel => {
            let header = if title.is_some() { HEADER } else { 0 };
            let rows: i32 = readings
                .iter()
                .map(|r| row_height(r, settings.show_bars) + i32::from(settings.spacing))
                .sum();
            let height = PADDING * 2 + header + rows - i32::from(settings.spacing);
            ((px(i32::from(settings.width)), px(height)), Vec::new())
        }
        Layout::Bar => {
            let room = rect.width - margin.0;
            strip(window, scale, &settings, title.as_deref(), &readings, room)
        }
    };
    let panel = match settings.free {
        Some([x, y]) => place_free(rect, size, (x, y)),
        None => place(rect, size, settings.corner, margin),
    };

    FRAME.with_borrow_mut(|frame| {
        *frame = Frame {
            title,
            accent: settings
                .accent
                .as_deref()
                .and_then(color)
                .unwrap_or_else(|| accent(game.id())),
            background: settings
                .show_background
                .then(|| color(&settings.background).unwrap_or_else(|| rgb(12, 14, 22))),
            text: color(&settings.text_color).unwrap_or_else(|| rgb(240, 243, 252)),
            label: color(&settings.label_color).unwrap_or_else(|| rgb(150, 158, 180)),
            font: settings.font.clone(),
            radius: px(i32::from(settings.radius)),
            spacing: i32::from(settings.spacing),
            show_stripe: settings.show_stripe,
            border: settings.border,
            show_bars: settings.show_bars,
            readings,
            cells,
            scale,
        };
    });

    // SAFETY: `window` is our live overlay window; the region is owned by the
    // system once SetWindowRgn succeeds.
    unsafe {
        let alpha = (u32::from(settings.opacity) * 255 / 100) as u8;
        let flags = if settings.show_background {
            LWA_ALPHA
        } else {
            LWA_ALPHA | LWA_COLORKEY
        };
        SetLayeredWindowAttributes(window, SEE_THROUGH, alpha, flags);
        let round = px(i32::from(settings.radius) * 2);
        let region = CreateRoundRectRgn(0, 0, panel.width + 1, panel.height + 1, round, round);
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

/// The overlay's title, unless it is switched off.
fn title(shared: &Shared, game: &dyn Game, settings: &OverlaySettings) -> Option<String> {
    let title = settings.show_title.then(|| match settings.layout {
        _ if settings.title.is_some() => settings.title.clone().unwrap_or_default(),
        Layout::Panel => {
            let name = shared.page_settings(game.id()).name;
            format!("TABESH  ·  {}", name.as_deref().unwrap_or(game.title()))
        }
        Layout::Bar => "TABESH".to_string(),
    });
    // Seen in the game, so a recording is not forgotten.
    if benchmark::on() {
        return Some(match title {
            Some(title) => format!("● REC  ·  {title}"),
            None => "● REC".to_string(),
        });
    }
    title
}

/// Whether the window takes up its whole monitor, as full screen does.
fn covers_monitor(window: HWND) -> bool {
    let mut area = RECT::default();
    // SAFETY: both out-pointers are valid for the duration of the calls.
    unsafe {
        let mut monitor: MONITORINFO = std::mem::zeroed();
        monitor.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetWindowRect(window, &mut area) == 0
            || GetMonitorInfoW(
                MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST),
                &mut monitor,
            ) == 0
        {
            return false;
        }
        let screen = monitor.rcMonitor;
        area.left <= screen.left
            && area.top <= screen.top
            && area.right >= screen.right
            && area.bottom >= screen.bottom
    }
}

/// The overlay as RTSS text: it keeps the colours, size and layout, and is
/// placed where RTSS itself is set to draw.
fn rtss_text(
    game_id: &str,
    title: &Option<String>,
    settings: &OverlaySettings,
    readings: &[Reading],
) -> String {
    // RTSS takes single-byte text, and "<" starts one of its tags.
    let plain = |text: &str| -> String {
        text.chars()
            .map(|c| match c {
                '↓' => 'D',
                '↑' => 'U',
                '—' | '·' => '-',
                '<' | '>' => ' ',
                c if c.is_ascii() => c,
                _ => '?',
            })
            .collect()
    };
    let tinted = |hex: &str, text: String| format!("<C={}>{text}<C>", hex.trim_start_matches('#'));
    // A COLORREF holds blue, green, red from the top down.
    let [_, b, g, r] = accent(game_id).to_be_bytes();
    let game_colour = format!("#{r:02x}{g:02x}{b:02x}");
    let accent = settings.accent.as_deref().unwrap_or(&game_colour);
    let bar = settings.layout == Layout::Bar;
    // A title in Persian would be only question marks here.
    let readable = |text: &str| text.chars().all(|c| c.is_ascii() || c == '·');
    let mut lines: Vec<String> = title
        .iter()
        .map(|title| if readable(title) { title.as_str() } else { "TABESH" })
        .map(|title| tinted(accent, plain(title)))
        .collect();
    lines.extend(readings.iter().map(|r| {
        let label = if bar {
            format!("{} ", r.label)
        } else {
            format!("{:<9}", r.label)
        };
        tinted(&settings.label_color, plain(&label))
            + &tinted(&settings.text_color, plain(&r.value))
    }));
    let body = lines.join(if bar { "  " } else { "\n" });
    format!("<S={}>{body}<S>\n", settings.scale)
}

/// Sizes the strip layout: readings side by side, wrapping onto further rows if
/// they would be wider than `limit`. Returns the panel size and each position.
fn strip(
    window: HWND,
    scale: f32,
    settings: &OverlaySettings,
    title: Option<&str>,
    readings: &[Reading],
    limit: i32,
) -> ((i32, i32), Vec<(i32, i32)>) {
    let px = |value: i32| (value as f32 * scale).round() as i32;
    let spacing = SPACING + i32::from(settings.spacing);
    // SAFETY: the device context is released and the fonts deleted below.
    unsafe {
        let dc = GetDC(window);
        let small = font(scale, 11, FW_BOLD, &settings.font);
        let large = font(scale, 14, FW_SEMIBOLD, &settings.font);
        let original = SelectObject(dc, small);
        let width = |font: HFONT, text: &str| {
            let text: Vec<u16> = text.encode_utf16().collect();
            let mut size = SIZE { cx: 0, cy: 0 };
            SelectObject(dc, font);
            GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
            size.cx
        };

        let mut left = px(PADDING);
        if let Some(title) = title {
            left += width(small, title) + px(spacing);
        }
        let start = left;
        let (mut top, mut widest) = (px(6), 0);
        let cells = readings
            .iter()
            .map(|reading| {
                let cell = width(small, reading.label) + px(6) + width(large, &reading.value);
                if left > start && left + cell + px(PADDING) > limit {
                    left = start;
                    top += px(STRIP);
                }
                let position = (left, top);
                left += cell + px(spacing);
                widest = widest.max(left - px(spacing) + px(PADDING));
                position
            })
            .collect();

        SelectObject(dc, original);
        DeleteObject(small);
        DeleteObject(large);
        ReleaseDC(window, dc);
        ((widest, top + px(STRIP) + px(6)), cells)
    }
}

fn font(scale: f32, size: i32, weight: u32, face: &str) -> HFONT {
    let height = -(size as f32 * scale).round() as i32;
    let face = wide(face);
    // SAFETY: `face` is NUL-terminated; the caller deletes the font.
    unsafe {
        CreateFontW(
            height,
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
            // ClearType would leave coloured fringes around see-through text.
            ANTIALIASED_QUALITY as _,
            0,
            face.as_ptr(),
        )
    }
}

fn row_height(reading: &Reading, show_bars: bool) -> i32 {
    if show_bars && reading.ratio.is_some() {
        ROW + BAR
    } else {
        ROW
    }
}

/// Parses `#rrggbb`.
fn color(hex: &str) -> Option<u32> {
    let value = u32::from_str_radix(hex.strip_prefix('#').filter(|h| h.len() == 6)?, 16).ok()?;
    let [_, r, g, b] = value.to_be_bytes();
    Some(rgb(r, g, b))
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
        "rdr2" => rgb(229, 72, 77),
        "minecraft-java" => rgb(84, 214, 110),
        "brotato" => rgb(240, 182, 74),
        "muck" => rgb(80, 200, 190),
        "among-us" => rgb(255, 92, 108),
        "inzoi" => rgb(168, 139, 255),
        "cs2" => rgb(232, 196, 74),
        "dinkum" => rgb(236, 134, 72),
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
    let text = |content: &str, mut area: RECT, color: u32, format: u32| unsafe {
        let content = wide(content);
        let format = format | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX;
        // Without a background a shadow keeps the text readable.
        if frame.background.is_none() {
            let mut shadow = RECT {
                left: area.left + 1,
                top: area.top + 1,
                right: area.right + 1,
                bottom: area.bottom + 1,
            };
            SetTextColor(dc, 0);
            DrawTextW(dc, content.as_ptr(), -1, &mut shadow, format);
        }
        SetTextColor(dc, color);
        DrawTextW(dc, content.as_ptr(), -1, &mut area, format);
    };
    let row = |top: i32, height: i32| RECT {
        left: px(PADDING),
        top: px(top),
        right: client.right - px(PADDING),
        bottom: px(top + height),
    };

    fill(client, frame.background.unwrap_or(SEE_THROUGH));
    if frame.show_stripe {
        fill(
            RECT {
                right: px(4),
                ..client
            },
            frame.accent,
        );
    }
    if frame.border {
        // SAFETY: the region and brush are ours and deleted here.
        unsafe {
            let round = frame.radius * 2;
            let region = CreateRoundRectRgn(0, 0, client.right + 1, client.bottom + 1, round, round);
            let brush = CreateSolidBrush(frame.accent);
            FrameRgn(dc, region, brush, px(2), px(2));
            DeleteObject(brush);
            DeleteObject(region);
        }
    }

    let small = font(frame.scale, 11, FW_BOLD, &frame.font);
    let large = font(frame.scale, 14, FW_SEMIBOLD, &frame.font);
    unsafe {
        SetBkMode(dc, TRANSPARENT as _);
        let original = SelectObject(dc, small);
        let mut top = PADDING;
        if !frame.cells.is_empty() {
            let cell = |left: i32, top: i32| RECT {
                left,
                top,
                right: client.right,
                bottom: top + px(STRIP),
            };
            if let Some(title) = &frame.title {
                text(title, cell(px(PADDING), px(6)), frame.accent, DT_LEFT);
            }
            for (reading, &(left, top)) in frame.readings.iter().zip(&frame.cells) {
                SelectObject(dc, small);
                text(reading.label, cell(left, top), frame.label, DT_LEFT);
                let mut size = SIZE { cx: 0, cy: 0 };
                let label: Vec<u16> = reading.label.encode_utf16().collect();
                GetTextExtentPoint32W(dc, label.as_ptr(), label.len() as i32, &mut size);
                SelectObject(dc, large);
                let value = cell(left + size.cx + px(6), top);
                text(&reading.value, value, frame.text, DT_LEFT);
            }
        } else if let Some(title) = &frame.title {
            text(title, row(PADDING - 4, HEADER), frame.accent, DT_LEFT);
            top += HEADER;
        }

        let rows = if frame.cells.is_empty() {
            &frame.readings[..]
        } else {
            &[]
        };
        for reading in rows {
            SelectObject(dc, small);
            text(reading.label, row(top, ROW), frame.label, DT_LEFT);
            SelectObject(dc, large);
            text(&reading.value, row(top, ROW), frame.text, DT_RIGHT);
            if let Some(ratio) = reading.ratio.filter(|_| frame.show_bars) {
                let track = row(top + ROW + 4, 6);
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
            top += row_height(reading, frame.show_bars) + frame.spacing;
        }

        SelectObject(dc, original);
        DeleteObject(small);
        DeleteObject(large);
    }
}
