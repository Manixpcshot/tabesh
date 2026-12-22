//! RivaTuner Statistics Server (by the author of MSI Afterburner) draws text
//! inside games, exclusive fullscreen included, and offers shared memory for
//! other programs to read frame rates and add lines. Tabesh installs it only
//! when the user asks, and starts it when a game is launched.

use crate::windows::{self, wide, WinSystem};
use std::mem::{size_of, zeroed};
use std::path::PathBuf;
use std::process::Command;
use tabesh_core::{Hive, LaunchPlan, System};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::Memory::*;

const OWNER: &[u8] = b"Tabesh\0";

/// The mapped shared memory, open while this value lives.
struct Memory {
    mapping: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    size: usize,
}

impl Memory {
    fn open() -> Option<Self> {
        let name = wide("RTSSSharedMemoryV2");
        // SAFETY: a NUL-terminated name; every handle and view is checked, and
        // released by Drop.
        unsafe {
            let mapping = OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr());
            if mapping.is_null() {
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0);
            let mut memory = Self {
                mapping,
                view,
                size: 0,
            };
            if view.Value.is_null() {
                return None;
            }
            let mut info: MEMORY_BASIC_INFORMATION = zeroed();
            if VirtualQuery(view.Value, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) == 0 {
                return None;
            }
            memory.size = info.RegionSize;
            // "RTSS", version 2 or later.
            (memory.u32(0) == Some(0x5254_5353) && memory.u32(4)? >= 0x0002_0000).then_some(memory)
        }
    }

    fn bytes(&self, offset: usize, length: usize) -> Option<*mut u8> {
        let end = offset.checked_add(length)?;
        // SAFETY: inside the mapped region, checked here.
        (end <= self.size).then(|| unsafe { self.view.Value.cast::<u8>().add(offset) })
    }

    fn u32(&self, offset: usize) -> Option<u32> {
        let at = self.bytes(offset, 4)?;
        // SAFETY: four readable bytes; RTSS changes them concurrently.
        Some(unsafe { at.cast::<u32>().read_volatile() })
    }

    fn write(&self, offset: usize, data: &[u8]) {
        if let Some(at) = self.bytes(offset, data.len()) {
            // SAFETY: `at` has room for `data`.
            unsafe { std::ptr::copy_nonoverlapping(data.as_ptr(), at, data.len()) };
        }
    }

    /// Offsets of the entries in one of the two tables; the header holds entry
    /// size, table offset and entry count starting at `header`.
    fn entries(&self, header: usize) -> impl Iterator<Item = (usize, usize)> {
        let read = |offset| self.u32(offset).unwrap_or(0) as usize;
        let (size, start, count) = (read(header), read(header + 4), read(header + 8));
        (0..count.min(512)).map(move |index| (start + index * size, size))
    }

    /// Whether a text slot's owner field starts with `name`.
    fn owned_by(&self, entry: usize, name: &[u8]) -> bool {
        self.bytes(entry + 256, name.len()).is_some_and(|at| {
            // SAFETY: `bytes` checked that `name.len()` bytes are readable.
            unsafe { std::slice::from_raw_parts(at, name.len()) == name }
        })
    }

    /// The text slot Tabesh owns, or a free one if `claim`. Slot 0 is RTSS's.
    fn slot(&self, claim: bool) -> Option<(usize, usize)> {
        let ours = self
            .entries(20)
            .skip(1)
            .find(|&(entry, _)| self.owned_by(entry, OWNER));
        ours.or_else(|| {
            self.entries(20)
                .skip(1)
                .find(|&(entry, _)| claim && self.owned_by(entry, &[0]))
        })
    }

    fn redraw(&self) {
        let frame = self.u32(32).unwrap_or(0);
        self.write(32, &frame.wrapping_add(1).to_le_bytes());
    }
}

impl Drop for Memory {
    fn drop(&mut self) {
        // SAFETY: the view and handle came from the matching open calls.
        unsafe {
            if !self.view.Value.is_null() {
                UnmapViewOfFile(self.view);
            }
            CloseHandle(self.mapping);
        }
    }
}

pub fn available() -> bool {
    Memory::open().is_some()
}

/// Where RTSS is installed, if it is.
pub fn executable() -> Option<PathBuf> {
    let registered = WinSystem
        .registry(
            Hive::LocalMachine,
            r"SOFTWARE\WOW6432Node\Unwinder\RTSS",
            "InstallPath",
        )
        .map(PathBuf::from);
    let usual = WinSystem
        .dir("ProgramFiles(x86)")
        .map(|dir| dir.join("RivaTuner Statistics Server").join("RTSS.exe"));
    registered
        .into_iter()
        .chain(usual)
        .find(|path| path.is_file())
}

/// Starts RTSS unless it is running. Windows may ask the user first.
pub fn start() -> Result<(), String> {
    if available() {
        return Ok(());
    }
    let path = executable().ok_or("rtss_missing")?;
    windows::launch(&LaunchPlan::Executable(path)).map_err(|code| format!("launch_failed:{code}"))
}

/// Installs RTSS with Windows' package manager, which downloads it from its
/// publisher's mirror and checks its hash. Its window shows the progress.
pub fn install() -> Result<(), String> {
    let done = Command::new("winget")
        .args(["install", "--id", "Guru3D.RTSS", "--exact", "--silent"])
        .args(["--accept-package-agreements", "--accept-source-agreements"])
        .status();
    // winget also reports failure when the package is already there.
    match (executable(), done) {
        (Some(_), _) => Ok(()),
        _ => Err("rtss_install".into()),
    }
}

/// Whether RTSS draws inside this process.
pub fn hooked(pid: u32) -> bool {
    Memory::open().is_some_and(|memory| {
        memory
            .entries(8)
            .any(|(entry, _)| memory.u32(entry) == Some(pid))
    })
}

/// The frame rate RTSS measured for a process it has hooked.
pub fn fps(pid: u32) -> Option<f32> {
    let memory = Memory::open()?;
    let (entry, _) = memory
        .entries(8)
        .find(|&(entry, _)| memory.u32(entry) == Some(pid))?;
    let start = memory.u32(entry + 268)?;
    let end = memory.u32(entry + 272)?;
    let frames = memory.u32(entry + 276)?;
    // Until the first period is over, RTSS has no start time or count yet.
    let span = end.checked_sub(start).filter(|&s| s > 0 && start > 0)?;
    Some(1000.0 * frames as f32 / span as f32).filter(|&fps| fps >= 1.0)
}

/// Puts `text` on the in-game display. Returns `false` if RTSS is not running.
pub fn show(text: &str) -> bool {
    let Some(memory) = Memory::open() else {
        return false;
    };
    let Some((entry, size)) = memory.slot(true) else {
        return false;
    };
    // Newer versions have a 4096 byte field after the two short ones.
    let (offset, room) = if size >= 512 + 4096 {
        (512, 4096)
    } else {
        (0, 256)
    };
    let mut bytes: Vec<u8> = text.bytes().take(room - 1).collect();
    bytes.push(0);
    memory.write(entry + 256, OWNER);
    memory.write(entry + offset, &bytes);
    memory.redraw();
    true
}

/// Removes Tabesh's line, if it has one.
pub fn release() {
    let Some(memory) = Memory::open() else {
        return;
    };
    let Some((entry, size)) = memory.slot(false) else {
        return;
    };
    memory.write(entry, &vec![0; size.min(512 + 4096)]);
    memory.redraw();
}
