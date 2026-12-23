//! Thin safe wrappers over the Win32 calls Tabesh needs.

use std::collections::HashMap;
use std::ffi::c_void;
use std::io;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use tabesh_core::display::{Pref, Prefs};
use tabesh_core::widgets::Metrics;
use tabesh_core::{Hive, LaunchPlan, System};
use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_SUCCESS, FILETIME, HWND, LPARAM, SYSTEMTIME,
};
use windows_sys::Win32::System::ProcessStatus::{
    GetPerformanceInfo, GetProcessMemoryInfo, PERFORMANCE_INFORMATION, PROCESS_MEMORY_COUNTERS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegDeleteKeyValueW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_BINARY, REG_DWORD, REG_SZ, RRF_RT_ANY, RRF_RT_REG_QWORD, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::Security::{
    DuplicateTokenEx, GetTokenInformation, SecurityImpersonation, TokenElevation,
    TokenElevationType, TokenElevationTypeFull, TokenElevationTypeLimited, TokenPrimary,
    TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY, TOKEN_DUPLICATE,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessWithTokenW, GetCurrentProcess, GetSystemTimes, OpenProcess, OpenProcessToken,
    PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, ShellExecuteW, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetForegroundWindow, GetShellWindow, GetWindowTextW, GetWindowThreadProcessId, IsWindowVisible,
    SW_HIDE, SW_SHOWNORMAL,
};

/// NUL-terminated UTF-16.
pub fn wide(text: impl AsRef<std::ffi::OsStr>) -> Vec<u16> {
    text.as_ref().encode_wide().chain([0]).collect()
}

/// Passed when Windows starts Tabesh at sign-in.
pub const AUTOSTART_FLAG: &str = "--autostart";
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const RUN_NAME: &str = "Tabesh";

fn autostart_command() -> Option<String> {
    let program = std::env::current_exe().ok()?;
    Some(format!("\"{}\" {AUTOSTART_FLAG}", program.display()))
}

/// Whether Windows starts this copy of Tabesh at sign-in.
pub fn autostart() -> bool {
    let registered = WinSystem.registry(Hive::CurrentUser, RUN_KEY, RUN_NAME);
    registered.is_some() && registered == autostart_command()
}

pub fn set_autostart(on: bool) -> io::Result<()> {
    let (key, name) = (wide(RUN_KEY), wide(RUN_NAME));
    if !on {
        // SAFETY: NUL-terminated strings. A value already gone is fine.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        return Ok(());
    }
    let command = wide(autostart_command().ok_or(io::ErrorKind::NotFound)?);
    // SAFETY: NUL-terminated strings and a buffer of the stated length.
    let status = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            REG_SZ,
            command.as_ptr().cast(),
            std::mem::size_of_val(command.as_slice()) as u32,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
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

    fn registry_keys(&self, hive: Hive, key: &str) -> Vec<String> {
        let root = match hive {
            Hive::CurrentUser => HKEY_CURRENT_USER,
            Hive::LocalMachine => HKEY_LOCAL_MACHINE,
        };
        let key = wide(key);
        let mut names = Vec::new();
        let mut handle = null_mut();
        // SAFETY: a NUL-terminated name; the opened key is closed below.
        if unsafe { RegOpenKeyExW(root, key.as_ptr(), 0, KEY_READ, &mut handle) } != ERROR_SUCCESS
        {
            return names;
        }
        for index in 0..4096 {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            // SAFETY: an open key, and `length` is the buffer's size.
            let status = unsafe {
                RegEnumKeyExW(
                    handle,
                    index,
                    name.as_mut_ptr(),
                    &mut length,
                    null(),
                    null_mut(),
                    null_mut(),
                    null_mut(),
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        // SAFETY: opened above.
        unsafe { RegCloseKey(handle) };
        names
    }
}

/// Starts a game through its launcher. On failure returns the shell error code.
pub fn launch(plan: &LaunchPlan) -> Result<(), usize> {
    // Games, launchers and web pages do not get Tabesh's rights. Where that
    // cannot be done, or the program asks for them itself, the shell starts it.
    if can_drop_rights() && launch_as_user(plan) {
        return Ok(());
    }
    match plan {
        LaunchPlan::Uri(uri) => shell_open(&wide(uri), None),
        LaunchPlan::StoreApp(id) => shell_open(&wide(format!(r"shell:AppsFolder\{id}")), None),
        LaunchPlan::Executable(path) => shell_open(&wide(path), path.parent()),
    }
}

/// How this account's rights are split: see `TOKEN_ELEVATION_TYPE`.
fn token_information<T: Default>(class: TOKEN_INFORMATION_CLASS) -> T {
    let mut value = T::default();
    // SAFETY: the token is closed again, and the buffer's size is given.
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) != 0 {
            let mut size = 0;
            GetTokenInformation(
                token,
                class,
                std::ptr::addr_of_mut!(value).cast(),
                std::mem::size_of::<T>() as u32,
                &mut size,
            );
            CloseHandle(token);
        }
    }
    value
}

/// Whether Tabesh runs as an administrator.
pub fn is_elevated() -> bool {
    token_information::<u32>(TokenElevation) != 0
}

/// An administrator's account, running without those rights for now.
pub fn can_elevate() -> bool {
    token_information::<i32>(TokenElevationType) == TokenElevationTypeLimited
}

/// Running with rights that the desktop does not have.
fn can_drop_rights() -> bool {
    token_information::<i32>(TokenElevationType) == TokenElevationTypeFull
}

/// Starts it with the desktop's (Explorer's) rights.
fn launch_as_user(plan: &LaunchPlan) -> bool {
    // The registry, not the environment, says where Windows is.
    let explorer = || {
        WinSystem
            .registry(
                Hive::LocalMachine,
                r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
                "SystemRoot",
            )
            .map(|root| format!(r#""{root}\explorer.exe""#))
    };
    let (command, folder) = match plan {
        LaunchPlan::Uri(uri) => (explorer().map(|e| format!("{e} \"{uri}\"")), None),
        LaunchPlan::StoreApp(id) => (
            explorer().map(|e| format!(r#"{e} "shell:AppsFolder\{id}""#)),
            None,
        ),
        // Only a program can be started directly; Explorer opens the rest.
        LaunchPlan::Executable(path)
            if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("exe")) =>
        {
            (Some(format!("\"{}\"", path.display())), path.parent())
        }
        LaunchPlan::Executable(path) => (
            explorer().map(|e| format!("{e} \"{}\"", path.display())),
            None,
        ),
    };
    let Some(command) = command else {
        return false;
    };
    let mut command = wide(command);
    let folder = folder.map(wide);
    // SAFETY: every handle is checked and closed, the strings are
    // NUL-terminated (the command line may be written to), and the structures
    // are plain data with their sizes given.
    unsafe {
        let mut shell = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut shell);
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, shell);
        if process.is_null() {
            return false;
        }
        let (mut token, mut copy) = (null_mut(), null_mut());
        let copied = OpenProcessToken(process, TOKEN_DUPLICATE, &mut token) != 0
            && DuplicateTokenEx(
                token,
                TOKEN_QUERY
                    | TOKEN_DUPLICATE
                    | TOKEN_ASSIGN_PRIMARY
                    | TOKEN_ADJUST_DEFAULT
                    | TOKEN_ADJUST_SESSIONID,
                null(),
                SecurityImpersonation,
                TokenPrimary,
                &mut copy,
            ) != 0;
        let mut started = false;
        if copied {
            let mut startup: STARTUPINFOW = std::mem::zeroed();
            startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
            let mut information: PROCESS_INFORMATION = std::mem::zeroed();
            started = CreateProcessWithTokenW(
                copy,
                0,
                null(),
                command.as_mut_ptr(),
                0,
                null(),
                folder.as_ref().map_or(null(), |f| f.as_ptr()),
                &startup,
                &mut information,
            ) != 0;
            if started {
                CloseHandle(information.hProcess);
                CloseHandle(information.hThread);
            }
        }
        for handle in [copy, token, process] {
            if !handle.is_null() {
                CloseHandle(handle);
            }
        }
        started
    }
}

/// Starts this program again as an administrator, with these arguments.
pub fn relaunch_elevated(arguments: &[&str]) -> Result<(), usize> {
    let program = std::env::current_exe().map_err(|_| 0usize)?;
    let (program, parameters) = (wide(program), wide(arguments.join(" ")));
    let verb = wide("runas");
    // SAFETY: every pointer is null or a NUL-terminated string that outlives the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            program.as_ptr(),
            parameters.as_ptr(),
            null(),
            SW_SHOWNORMAL,
        )
    } as usize;
    if result > 32 {
        Ok(())
    } else {
        Err(result)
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

/// Unity games' `PlayerPrefs`, in the current user's registry.
pub struct RegistryPrefs;

impl Prefs for RegistryPrefs {
    fn read(&self, key: &str, name: &str) -> Option<Pref> {
        let (key, name) = (wide(key), wide(name));
        let (mut kind, mut size) = (0, 0u32);
        let get = |kind: &mut u32, data: *mut c_void, size: &mut u32| {
            // SAFETY: NUL-terminated strings; `data` is null or holds `size` bytes.
            unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    name.as_ptr(),
                    // Not "DWORD or binary": together those two mean a
                    // binary value of four bytes, and Muck's save is longer.
                    RRF_RT_ANY,
                    kind,
                    data,
                    size,
                )
            }
        };
        if get(&mut kind, null_mut(), &mut size) != ERROR_SUCCESS || size > 1 << 20 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        if get(&mut kind, data.as_mut_ptr().cast(), &mut size) != ERROR_SUCCESS {
            return None;
        }
        data.truncate(size as usize);
        match kind {
            REG_DWORD => Some(Pref::Number(u32::from_le_bytes(data.try_into().ok()?))),
            REG_BINARY => Some(Pref::Bytes(data)),
            _ => None,
        }
    }

    fn write(&self, key: &str, name: &str, value: &Pref) -> io::Result<()> {
        let (key, name) = (wide(key), wide(name));
        let number;
        let (kind, data) = match value {
            Pref::Number(value) => {
                number = value.to_le_bytes();
                (REG_DWORD, &number[..])
            }
            Pref::Bytes(bytes) => (REG_BINARY, &bytes[..]),
        };
        // SAFETY: NUL-terminated strings and a buffer of the stated length.
        let status = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                kind,
                data.as_ptr().cast(),
                data.len() as u32,
            )
        };
        if status == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(io::Error::from_raw_os_error(status as i32))
        }
    }

    fn delete(&self, key: &str, name: &str) -> io::Result<()> {
        let (key, name) = (wide(key), wide(name));
        // SAFETY: NUL-terminated strings. A value already gone is fine.
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), name.as_ptr()) };
        Ok(())
    }
}

/// Bytes of physical memory in use, and installed.
pub fn memory() -> Option<(u64, u64)> {
    // SAFETY: MEMORYSTATUSEX is plain data and `dwLength` is set as required.
    let mut status: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    status.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    (unsafe { GlobalMemoryStatusEx(&mut status) } != 0).then(|| {
        let total = status.ullTotalPhys;
        (total - status.ullAvailPhys, total)
    })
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
    // SAFETY: plain data whose size is passed alongside.
    let mut performance: PERFORMANCE_INFORMATION = unsafe { std::mem::zeroed() };
    let size = std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32;
    if unsafe { GetPerformanceInfo(&mut performance, size) } != 0 {
        metrics.ram_cached = performance.SystemCache as u64 * performance.PageSize as u64;
    }
    metrics
}

/// Physical memory a process is using.
pub fn working_set(pid: u32) -> Option<u64> {
    // SAFETY: the handle is checked and closed; the struct's size is passed.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return None;
        }
        let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = GetProcessMemoryInfo(process, &mut counters, size);
        CloseHandle(process);
        (ok != 0).then_some(counters.WorkingSetSize as u64)
    }
}

pub fn cpu_name() -> Option<String> {
    WinSystem
        .registry(
            Hive::LocalMachine,
            r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
            "ProcessorNameString",
        )
        .map(|name| name.trim().to_string())
}

/// Name and video memory of the adapter with the most of it.
pub fn graphics_adapter() -> (Option<String>, Option<u64>) {
    const DISPLAY: &str =
        r"SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}";
    let mut best = (None, None);
    for index in 0..16 {
        let key = format!(r"{DISPLAY}\{index:04}");
        let Some(name) = WinSystem.registry(Hive::LocalMachine, &key, "DriverDesc") else {
            continue;
        };
        let memory = registry_qword(&key, "HardwareInformation.qwMemorySize");
        if best.0.is_none() || memory > best.1 {
            best = (Some(name), memory);
        }
    }
    best
}

fn registry_qword(key: &str, value: &str) -> Option<u64> {
    let (key, value) = (wide(key), wide(value));
    let mut data = 0u64;
    let mut size = std::mem::size_of::<u64>() as u32;
    // SAFETY: the strings are NUL-terminated and `size` matches `data`.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_QWORD,
            null_mut(),
            std::ptr::addr_of_mut!(data).cast::<c_void>(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(data)
}

/// Whether a Direct3D application owns the whole screen, where ordinary windows
/// cannot be drawn above it.
pub fn exclusive_fullscreen() -> bool {
    let mut state = 0;
    // SAFETY: valid out-pointer.
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result >= 0 && state == QUNS_RUNNING_D3D_FULL_SCREEN
}

/// Starts a program elevated, without a window of its own. Windows asks the
/// user first. Fails with the shell error code, e.g. when they decline.
pub fn launch_elevated(program: &Path, parameters: &str) -> Result<(), usize> {
    let program = wide(program);
    let parameters = wide(parameters);
    let verb = wide("runas");
    // SAFETY: every pointer is null or a NUL-terminated string that outlives the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            program.as_ptr(),
            parameters.as_ptr(),
            null(),
            SW_HIDE,
        )
    } as usize;
    if result > 32 {
        Ok(())
    } else {
        Err(result)
    }
}

/// Starts this program again, elevated, as the frame timing helper (see
/// [`crate::helper`]).
pub fn start_frames_helper() -> Result<(), usize> {
    let variable = |name| std::env::var(name).unwrap_or_default();
    let user = format!("{}\\{}", variable("USERDOMAIN"), variable("USERNAME"));
    let program = std::env::current_exe().map_err(|_| 0usize)?;
    let parameters = format!("--frames {} \"{user}\"", std::process::id());
    launch_elevated(&program, &parameters)
}

/// The local date as `YYYY-MM-DD`.
pub fn today() -> String {
    // SAFETY: SYSTEMTIME is plain data that GetLocalTime fills.
    let mut now: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut now) };
    format!("{:04}-{:02}-{:02}", now.wYear, now.wMonth, now.wDay)
}

/// The local time as `HH:MM`.
pub fn clock() -> String {
    let (hour, minute) = local_time();
    format!("{hour:02}:{minute:02}")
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

/// The process whose window has the focus.
pub fn foreground_pid() -> u32 {
    // SAFETY: no preconditions; a null handle gives pid zero.
    window_pid(unsafe { GetForegroundWindow() })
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

/// The first visible, titled window of any of these processes.
pub fn window_of(pids: &[u32]) -> Option<HWND> {
    struct Search<'a> {
        pids: &'a [u32],
        found: Option<HWND>,
    }
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the search passed to EnumWindows below.
        let search = unsafe { &mut *(data as *mut Search) };
        let mut buffer = [0u16; 2];
        // SAFETY: the length matches the buffer.
        let titled = unsafe {
            IsWindowVisible(window) != 0 && GetWindowTextW(window, buffer.as_mut_ptr(), 2) > 0
        };
        if titled && search.pids.contains(&window_pid(window)) {
            search.found = Some(window);
            return 0;
        }
        1
    }
    let mut search = Search { pids, found: None };
    // SAFETY: the callback only runs during this call, while `search` is borrowed.
    unsafe { EnumWindows(Some(look), std::ptr::addr_of_mut!(search) as LPARAM) };
    search.found
}
