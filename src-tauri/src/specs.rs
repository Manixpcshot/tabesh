//! What the PC is made of, for the Stats page. Nothing here needs an
//! administrator.

use crate::windows::{self, WinSystem};
use serde::Serialize;
use tabesh_core::sensors::memory_modules;
use tabesh_core::{Hive, System};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplaySettingsW, DEVMODEW, ENUM_CURRENT_SETTINGS};
use windows_sys::Win32::System::SystemInformation::{
    GetLogicalProcessorInformation, GetSystemFirmwareTable, GetTickCount64,
    RelationProcessorCore, SYSTEM_LOGICAL_PROCESSOR_INFORMATION,
};

#[derive(Serialize)]
pub struct Module {
    bytes: u64,
    kind: Option<&'static str>,
    speed: Option<u16>,
    maker: String,
    part: String,
}

#[derive(Serialize)]
pub struct Specs {
    cpu: Option<String>,
    cores: usize,
    threads: usize,
    gpu: Option<String>,
    vram: Option<u64>,
    board_maker: Option<String>,
    board: Option<String>,
    bios: Option<String>,
    bios_date: Option<String>,
    memory: u64,
    modules: Vec<Module>,
    windows: Option<String>,
    build: Option<String>,
    computer: Option<String>,
    /// Width, height and refresh rate of the main screen.
    display: Option<(u32, u32, u32)>,
    /// Seconds since Windows started.
    uptime: u64,
}

fn read(key: &str, value: &str) -> Option<String> {
    WinSystem
        .registry(Hive::LocalMachine, key, value)
        .map(|text| text.trim().to_string())
}

fn cores() -> usize {
    let mut bytes = 0;
    // SAFETY: with no buffer this only reports the size needed.
    unsafe { GetLogicalProcessorInformation(std::ptr::null_mut(), &mut bytes) };
    let size = std::mem::size_of::<SYSTEM_LOGICAL_PROCESSOR_INFORMATION>();
    // SAFETY: the entries are plain data, which all zeros is a valid form of.
    let mut entries: Vec<SYSTEM_LOGICAL_PROCESSOR_INFORMATION> =
        vec![unsafe { std::mem::zeroed() }; bytes as usize / size];
    // SAFETY: the buffer holds `bytes` bytes.
    if unsafe { GetLogicalProcessorInformation(entries.as_mut_ptr(), &mut bytes) } == 0 {
        return 0;
    }
    entries
        .iter()
        .take(bytes as usize / size)
        .filter(|entry| entry.Relationship == RelationProcessorCore)
        .count()
}

/// The firmware's SMBIOS structure table.
fn smbios() -> Vec<u8> {
    const RSMB: u32 = u32::from_be_bytes(*b"RSMB");
    // SAFETY: with no buffer this only reports the size needed.
    let size = unsafe { GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0) };
    let mut data = vec![0u8; size as usize];
    // SAFETY: the buffer holds `size` bytes.
    let written = unsafe { GetSystemFirmwareTable(RSMB, 0, data.as_mut_ptr(), size) };
    if written != size || data.len() < 8 {
        return Vec::new();
    }
    // Eight bytes of Windows' own header come first.
    data.split_off(8)
}

fn display() -> Option<(u32, u32, u32)> {
    // SAFETY: the structure is plain data and its size is given; a null name
    // means the main screen.
    unsafe {
        let mut mode: DEVMODEW = std::mem::zeroed();
        mode.dmSize = std::mem::size_of::<DEVMODEW>() as u16;
        (EnumDisplaySettingsW(std::ptr::null(), ENUM_CURRENT_SETTINGS, &mut mode) != 0).then_some((
            mode.dmPelsWidth,
            mode.dmPelsHeight,
            mode.dmDisplayFrequency,
        ))
    }
}

#[tauri::command]
pub fn specs() -> Specs {
    const BIOS: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    const WINDOWS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let (gpu, vram) = windows::graphics_adapter();
    let build = read(WINDOWS, "CurrentBuild");
    // Windows 11 still calls itself Windows 10 here.
    let name = read(WINDOWS, "ProductName").map(|name| {
        let new = build.as_deref().and_then(|b| b.parse::<u32>().ok()) >= Some(22000);
        if new {
            name.replacen("Windows 10", "Windows 11", 1)
        } else {
            name
        }
    });
    let version = read(WINDOWS, "DisplayVersion");
    Specs {
        cpu: windows::cpu_name(),
        cores: cores(),
        threads: std::thread::available_parallelism().map_or(0, usize::from),
        gpu,
        vram,
        board_maker: read(BIOS, "BaseBoardManufacturer"),
        board: read(BIOS, "BaseBoardProduct"),
        bios: read(BIOS, "BIOSVersion"),
        bios_date: read(BIOS, "BIOSReleaseDate"),
        memory: windows::memory().map_or(0, |(_, total)| total),
        modules: memory_modules(&smbios())
            .into_iter()
            .map(|module| Module {
                bytes: module.bytes,
                kind: module.kind,
                speed: module.speed,
                maker: module.maker,
                part: module.part,
            })
            .collect(),
        windows: name,
        build: build.map(|build| match version {
            Some(version) => format!("{version} ({build})"),
            None => build,
        }),
        computer: std::env::var("COMPUTERNAME").ok(),
        display: display(),
        // SAFETY: no preconditions.
        uptime: unsafe { GetTickCount64() } / 1000,
    }
}
