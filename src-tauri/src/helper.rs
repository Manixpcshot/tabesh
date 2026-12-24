//! Reading frame timings without signing out first: an elevated copy of Tabesh
//! (`--frames`) traces them and hands the figures to the running launcher
//! through a small piece of shared memory. It ends with the launcher.
//!
//! The launcher creates the memory, so the elevated side only opens it. Layout,
//! as 32 bit words: a heartbeat, the processes to measure, then process, FPS
//! and 1% low for each of them.

use crate::fps::{self, Tracer};
use crate::windows::wide;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::ptr::null;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};
use tabesh_core::frames::Frames;
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE, WAIT_TIMEOUT};
use windows_sys::Win32::System::Memory::*;
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

/// A web view alone runs half a dozen.
const PROCESSES: usize = 32;
const WORDS: usize = 1 + PROCESSES * 4;
const BYTES: usize = WORDS * 4;

/// The shared words; mapped for the rest of the process's life.
struct Table(&'static [AtomicU32]);

impl Table {
    fn map(create: bool) -> Option<Self> {
        let name = wide("Local\\TabeshFrames");
        // SAFETY: a NUL-terminated name; the handle and view are checked. The
        // view is never unmapped, so the slice stays valid, and every access
        // to it is atomic.
        unsafe {
            let mapping = if create {
                CreateFileMappingW(
                    INVALID_HANDLE_VALUE,
                    null(),
                    PAGE_READWRITE,
                    0,
                    BYTES as u32,
                    name.as_ptr(),
                )
            } else {
                OpenFileMappingW(FILE_MAP_ALL_ACCESS, 0, name.as_ptr())
            };
            if mapping.is_null() {
                return None;
            }
            let view = MapViewOfFile(mapping, FILE_MAP_ALL_ACCESS, 0, 0, BYTES);
            if view.Value.is_null() {
                CloseHandle(mapping);
                return None;
            }
            Some(Self(std::slice::from_raw_parts(view.Value.cast(), WORDS)))
        }
    }

    fn heartbeat(&self) -> &AtomicU32 {
        &self.0[0]
    }

    fn wanted(&self) -> &[AtomicU32] {
        &self.0[1..=PROCESSES]
    }

    /// Process, FPS and 1% low.
    fn results(&self) -> &[AtomicU32] {
        &self.0[1 + PROCESSES..]
    }
}

/// The launcher's side.
fn table() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE.get_or_init(|| Table::map(true)).as_ref()
}

/// The last heartbeat seen and when it changed.
static BEAT: Mutex<(u32, Option<Instant>)> = Mutex::new((0, None));

/// Tells a helper which processes to measure. Returns whether one is running.
pub fn sync(pids: &[u32]) -> bool {
    let Some(table) = table() else {
        return false;
    };
    for (index, slot) in table.wanted().iter().enumerate() {
        slot.store(pids.get(index).copied().unwrap_or(0), Relaxed);
    }
    let beat = table.heartbeat().load(Relaxed);
    let mut last = BEAT.lock().unwrap_or_else(PoisonError::into_inner);
    if beat != last.0 {
        *last = (beat, Some(Instant::now()));
    }
    last.1
        .is_some_and(|at| at.elapsed() < Duration::from_secs(3))
}

/// What the helper measured for a process.
pub fn frames(pid: u32) -> Option<Frames> {
    table()?
        .results()
        .as_chunks::<3>().0.iter()
        .find(|entry| entry[0].load(Relaxed) == pid)
        .map(|entry| Frames {
            fps: f32::from_bits(entry[1].load(Relaxed)),
            low: f32::from_bits(entry[2].load(Relaxed)),
        })
        .filter(|frames| frames.fps > 0.0)
}

/// The helper itself. `user` is who to add to "Performance Log Users"; under
/// another administrator's password that is not who the helper runs as.
pub fn run(launcher: u32, user: &str) {
    // SAFETY: no preconditions; the handle is checked and closed.
    let parent = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, launcher) };
    if parent.is_null() {
        return;
    }
    // By SID, because the group's name is translated.
    let add = format!(
        "Add-LocalGroupMember -SID S-1-5-32-559 -Member '{}'",
        user.replace('\'', "''")
    );
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    let _ = Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", &add])
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();

    if let (Some(table), Ok(_tracer)) = (Table::map(false), Tracer::start(fps::HELPER_SESSION)) {
        // SAFETY: a live process handle.
        while unsafe { WaitForSingleObject(parent, 500) } == WAIT_TIMEOUT {
            let pids: Vec<u32> = table
                .wanted()
                .iter()
                .map(|slot| slot.load(Relaxed))
                .filter(|&pid| pid != 0)
                .collect();
            fps::watch(&pids);
            for (index, entry) in table.results().as_chunks::<3>().0.iter().enumerate() {
                let pid = pids.get(index).copied().unwrap_or(0);
                let stats = fps::stats(pid);
                entry[0].store(pid, Relaxed);
                entry[1].store(stats.map_or(0.0, |f| f.fps).to_bits(), Relaxed);
                entry[2].store(stats.map_or(0.0, |f| f.low).to_bits(), Relaxed);
            }
            table.heartbeat().fetch_add(1, Relaxed);
        }
    }
    // SAFETY: opened above.
    unsafe { CloseHandle(parent) };
}
