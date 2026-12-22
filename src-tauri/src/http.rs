//! A minimal HTTPS GET on WinHTTP, which brings Windows' certificate store,
//! proxy settings and redirect handling with it.

use crate::windows::wide;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::Networking::WinHttp::*;

/// Closes a WinHTTP handle when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn new(handle: *mut c_void) -> Result<Self, String> {
        if handle.is_null() {
            Err(last_error())
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a live handle that is closed only here.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last_error() -> String {
    // SAFETY: no preconditions.
    format!("Windows error {}", unsafe { GetLastError() })
}

fn check(ok: i32) -> Result<(), String> {
    if ok == 0 {
        Err(last_error())
    } else {
        Ok(())
    }
}

/// Downloads an `https://` URL into memory, refusing more than `limit` bytes.
/// `progress` is told how many bytes have arrived.
pub fn get(url: &str, limit: u64, mut progress: impl FnMut(u64)) -> Result<Vec<u8>, String> {
    let (host, path) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .ok_or("not an https address")?;
    let agent = wide(concat!("Tabesh/", env!("CARGO_PKG_VERSION")));
    let (host, path, verb) = (wide(host), wide(format!("/{path}")), wide("GET"));

    // SAFETY: every string is NUL-terminated and outlives its call, and each
    // handle is checked before use and outlives the handles made from it.
    unsafe {
        let session = Handle::new(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        // Resolve, connect, send and receive limits in milliseconds.
        check(WinHttpSetTimeouts(session.0, 10_000, 10_000, 30_000, 30_000))?;
        let connection = Handle::new(WinHttpConnect(
            session.0,
            host.as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ))?;
        let request = Handle::new(WinHttpOpenRequest(
            connection.0,
            verb.as_ptr(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        check(WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0))?;
        check(WinHttpReceiveResponse(request.0, null_mut()))?;

        let mut status = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        check(WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            std::ptr::addr_of_mut!(status).cast::<c_void>(),
            &mut size,
            null_mut(),
        ))?;
        if status != 200 {
            return Err(format!("HTTP {status}"));
        }

        let mut body = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0;
            check(WinHttpReadData(
                request.0,
                chunk.as_mut_ptr().cast::<c_void>(),
                chunk.len() as u32,
                &mut read,
            ))?;
            if read == 0 {
                return Ok(body);
            }
            body.extend_from_slice(&chunk[..read as usize]);
            if body.len() as u64 > limit {
                return Err("the download is too large".into());
            }
            progress(body.len() as u64);
        }
    }
}
