//! Thin safe wrappers over the Win32 calls Tabesh needs.

use std::collections::HashMap;
use std::ffi::c_void;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use tabesh_core::widgets::Metrics;
use tabesh_core::{Hive, LaunchPlan, System};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{ERROR_SUCCESS, FILETIME, HWND, LPARAM, SYSTEMTIME};
use windows_sys::Win32::System::Registry::{
    RegGetValueW, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::GetSystemTimes;
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible, SW_SHOWNORMAL,
};

/// NUL-terminated UTF-16.
pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

pub struct WinSystem;

impl System for WinSystem {
    fn dir(&self, variable: &str) -> Option<PathBuf> {
        std::env::var_os(variable).map(PathBuf::from)
    }

    fn registry(&self, hive: Hive, key: &str, value: &str) -> Option<String> {
        let root = match hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        let (key, value) = (wide(key), wide(value));
        let mut buffer = [0u16; 1024];
        let mut bytes = std::mem::size_of_val(&buffer) as u32;
        // SAFETY: the strings are NUL-terminated and `bytes` is the buffer's size.
        let status = unsafe {
            RegGetValueW(
                root,
                key.as_ptr(),
                value.as_ptr(),
                RRF_RT_REG_SZ,
                null_mut(),
                buffer.as_mut_ptr().cast::<c_void>(),
                &mut bytes,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let length = buffer.iter().position(|&c| c == 0)?;
        Some(String::from_utf16_lossy(&buffer[..length])).filter(|s| !s.is_empty())
    }
}

/// Starts a game through its launcher. On failure returns the shell error code.
pub fn launch(plan: &LaunchPlan) -> Result<(), usize> {
    match plan {
        LaunchPlan::Uri(uri) => shell_open(&wide(uri), None),
        LaunchPlan::StoreApp(id) => shell_open(&wide(format!(r"shell:AppsFolder\{id}")), None),
        LaunchPlan::Executable(path) => shell_open(&wide(path), path.parent()),
    }
}

fn shell_open(target: &[u16], directory: Option<&Path>) -> Result<(), usize> {
    let verb = wide("open");
    let directory = directory.map(wide);
    // SAFETY: every pointer is null or a NUL-terminated string that outlives the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            directory.as_ref().map_or(null(), |d| d.as_ptr()),
            SW_SHOWNORMAL,
        )
    } as usize;
    // Documented quirk: values above 32 mean success.
    if result > 32 {
        Ok(())
    } else {
        Err(result)
    }
}

/// Instant readings. CPU load needs two samples (see [`CpuSampler`]) and the
/// session time needs to know which game is on screen, so both are left empty.
pub fn metrics() -> Metrics {
    let mut metrics = Metrics {
        time: Some(local_time()),
        ..Metrics::default()
    };
    // SAFETY: MEMORYSTATUSEX is plain data and `dwLength` is set as required.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    if unsafe { GlobalMemoryStatusEx(&mut status) } != 0 {
        metrics.ram_total = status.ullTotalPhys;
        metrics.ram_used = status.ullTotalPhys - status.ullAvailPhys;
    }
    metrics
}

fn local_time() -> (u8, u8) {
    // SAFETY: SYSTEMTIME is plain data that GetLocalTime fills.
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    (now.wHour as u8, now.wMinute as u8)
}

/// Whole-system CPU load between consecutive calls.
#[derive(Default)]
pub struct CpuSampler {
    previous: Option<(u64, u64)>,
}

impl CpuSampler {
    pub fn sample(&mut self) -> Option<f32> {
        let zero = FILETIME {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        };
        let (mut idle, mut kernel, mut user) = (zero, zero, zero);
        // SAFETY: three valid out-pointers.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } == 0 {
            return None;
        }
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // Kernel time includes idle time.
        let current = (ticks(idle), ticks(kernel) + ticks(user));
        let (idle_before, total_before) = self.previous.replace(current)?;
        let total = current.1.saturating_sub(total_before);
        let idle = current.0.saturating_sub(idle_before);
        (total > 0).then(|| 1.0 - idle.min(total) as f32 / total as f32)
    }
}

pub fn window_pid(window: HWND) -> u32 {
    let mut pid = 0;
    // SAFETY: an invalid handle only leaves `pid` at zero.
    unsafe { GetWindowThreadProcessId(window, &mut pid) };
    pid
}

/// Titles of all visible top-level windows, grouped by process id.
pub fn window_titles() -> HashMap<u32, Vec<String>> {
    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the map passed to EnumWindows below, alive for the whole call.
        let titles = unsafe { &mut *(data as *mut HashMap<u32, Vec<String>>) };
        let mut buffer = [0u16; 256];
        // SAFETY: the length matches the buffer.
        let length = unsafe {
            if IsWindowVisible(window) == 0 {
                0
            } else {
                GetWindowTextW(window, buffer.as_mut_ptr(), buffer.len() as i32)
            }
        };
        if length > 0 {
            titles
                .entry(window_pid(window))
                .or_default()
                .push(String::from_utf16_lossy(&buffer[..length as usize]));
        }
        1
    }

    let mut titles = HashMap::new();
    // SAFETY: the callback only runs during this call, while `titles` is borrowed.
    unsafe { EnumWindows(Some(collect), std::ptr::addr_of_mut!(titles) as LPARAM) };
    titles
}
