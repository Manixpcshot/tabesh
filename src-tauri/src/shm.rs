//! A piece of shared memory through which an elevated reader hands text to the
//! launcher. The launcher creates it; the reader only opens it.

use crate::windows::wide;
use std::ptr::null;
use std::sync::atomic::{fence, AtomicU32, Ordering};
use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::System::Memory::*;

const BYTES: usize = 1 << 20;
const WORDS: usize = BYTES / 4;
/// The counter (odd while writing), the length, then the text.
const HEADER: usize = 2;

/// The shared words; mapped for the rest of the process's life.
pub struct Table(&'static [AtomicU32]);

impl Table {
    pub fn map(name: &str, create: bool) -> Option<Self> {
        let name = wide(name);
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

    pub fn write(&self, data: &[u8]) {
        if data.len() > (WORDS - HEADER) * 4 {
            return;
        }
        let counter = self.0[0].load(Ordering::Relaxed) | 1;
        self.0[0].store(counter, Ordering::Relaxed);
        fence(Ordering::Release);
        self.0[1].store(data.len() as u32, Ordering::Relaxed);
        for (word, chunk) in self.0[HEADER..].iter().zip(data.chunks(4)) {
            let mut bytes = [0; 4];
            bytes[..chunk.len()].copy_from_slice(chunk);
            word.store(u32::from_le_bytes(bytes), Ordering::Relaxed);
        }
        self.0[0].store(counter.wrapping_add(1), Ordering::Release);
    }

    /// The counter and text of the last finished write.
    pub fn read(&self) -> Option<(u32, Vec<u8>)> {
        let counter = self.0[0].load(Ordering::Acquire);
        if counter == 0 || counter & 1 != 0 {
            return None;
        }
        let length = (self.0[1].load(Ordering::Relaxed) as usize).min((WORDS - HEADER) * 4);
        let mut data: Vec<u8> = self.0[HEADER..HEADER + length.div_ceil(4)]
            .iter()
            .flat_map(|word| word.load(Ordering::Relaxed).to_le_bytes())
            .collect();
        data.truncate(length);
        fence(Ordering::Acquire);
        (self.0[0].load(Ordering::Relaxed) == counter).then_some((counter, data))
    }
}
