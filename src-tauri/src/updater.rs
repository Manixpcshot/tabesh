//! Self-update from the project's GitHub releases. Nothing is downloaded until
//! the user agrees, and a download is only used if its size and SHA-256 match
//! what the release says.
//!
//! An installed copy runs the new installer, which restarts Tabesh. A portable
//! copy swaps its own executable and starts it.

use crate::http;
use crate::windows::{self, WinSystem};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use tabesh_core::update::{is_newer, parse_sha256};
use tabesh_core::{Hive, LaunchPlan, System};
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::Security::Cryptography::{BCryptHash, BCRYPT_SHA256_ALG_HANDLE};

const LATEST: &str = "https://api.github.com/repos/Manixpcshot/tabesh/releases/latest";
/// Downloads are only taken from this repository's releases.
const DOWNLOADS: &str = "https://github.com/Manixpcshot/tabesh/releases/download/";
const RELEASES_PAGE: &str = "https://github.com/Manixpcshot/tabesh/releases/latest";
const PORTABLE: &str = "Tabesh-portable.exe";
const SETUP: &str = "Tabesh-setup.exe";
const SIZE_LIMIT: u64 = 200 * 1024 * 1024;

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    /// The release notes.
    body: Option<String>,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: u64,
    digest: Option<String>,
}

/// What the UI offers the user.
#[derive(Serialize)]
pub struct Update {
    version: String,
    size: u64,
    notes: String,
}

/// Networks drop now and then, so a failed request is tried again.
fn patiently<T>(mut attempt: impl FnMut() -> Result<T, String>) -> Result<T, String> {
    for pause in [1, 3] {
        if let Ok(value) = attempt() {
            return Ok(value);
        }
        thread::sleep(Duration::from_secs(pause));
    }
    attempt()
}

/// The newer release and its file for this kind of copy, if there is one.
fn newer_release(current: &str, installed: bool) -> Result<Option<(Update, Asset)>, String> {
    let body = patiently(|| http::get(LATEST, 4 * 1024 * 1024, |_| {}))
        .map_err(|error| format!("update_network:{error}"))?;
    let release: Release =
        serde_json::from_slice(&body).map_err(|error| format!("update_network:{error}"))?;
    if !is_newer(&release.tag_name, current) {
        return Ok(None);
    }
    let wanted = if installed { SETUP } else { PORTABLE };
    // A release still uploading its files is not offered yet.
    Ok(release
        .assets
        .into_iter()
        .find(|asset| asset.name == wanted)
        .map(|asset| {
            let update = Update {
                version: release.tag_name.trim_start_matches('v').to_string(),
                size: asset.size,
                notes: release.body.unwrap_or_default(),
            };
            (update, asset)
        }))
}

/// Whether this executable is the copy the installer put on this PC.
fn is_installed(executable: &Path) -> bool {
    let location = WinSystem.registry(
        Hive::CurrentUser,
        r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Tabesh",
        "InstallLocation",
    );
    let (Some(location), Some(folder)) = (location, executable.parent()) else {
        return false;
    };
    // The installer stores the path in quotes.
    match (
        fs::canonicalize(location.trim_matches('"')),
        fs::canonicalize(folder),
    ) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn current_executable() -> Result<PathBuf, String> {
    std::env::current_exe().map_err(write_error)
}

fn write_error(error: io::Error) -> String {
    format!("update_write:{error}")
}

#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Update>, String> {
    let current = app.package_info().version.to_string();
    let installed = is_installed(&current_executable()?);
    blocking(move || {
        Ok(newer_release(&current, installed)?.map(|(update, _)| update))
    })
    .await
}

/// The notes of the release this copy was built from.
#[tauri::command]
pub fn release_notes() -> &'static str {
    include_str!("../../RELEASE_NOTES.md")
}

/// Downloads and applies the latest release, then restarts. Emits
/// `update-progress` (percent) while downloading.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if BUSY.swap(true, Ordering::SeqCst) {
        return Err("update_busy".into());
    }
    let result = blocking(move || install(&app)).await;
    BUSY.store(false, Ordering::SeqCst);
    result
}

/// Network and disk work stays off the async runtime's threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| format!("update_write:{error}"))?
}

fn install(app: &AppHandle) -> Result<(), String> {
    let executable = current_executable()?;
    let installed = is_installed(&executable);
    let current = app.package_info().version.to_string();
    // Releases can follow each other closely: whatever is newest by now is what
    // the user wants, even if it is not the version the dialog named.
    let Some((_, asset)) = newer_release(&current, installed)? else {
        return Err("update_changed".into());
    };
    let file = download(app, &asset)?;

    if installed {
        let folder = std::env::temp_dir().join("Tabesh-update");
        fs::create_dir_all(&folder).map_err(write_error)?;
        let setup = folder.join(SETUP);
        fs::write(&setup, file).map_err(write_error)?;
        // Tauri's installer: progress bar only, update in place, then relaunch.
        Command::new(setup)
            .args(["/P", "/R", "/UPDATE"])
            .spawn()
            .map_err(write_error)?;
    } else {
        replace(&executable, &file).map_err(write_error)?;
        // Otherwise the new copy would hand over to this one and exit.
        tauri_plugin_single_instance::destroy(app);
        Command::new(&executable).spawn().map_err(write_error)?;
    }
    app.exit(0);
    Ok(())
}

fn download(app: &AppHandle, asset: &Asset) -> Result<Vec<u8>, String> {
    let expected = asset.digest.as_deref().and_then(parse_sha256);
    let Some(expected) = expected.filter(|_| {
        asset.browser_download_url.starts_with(DOWNLOADS) && asset.size <= SIZE_LIMIT
    }) else {
        return Err("update_verify".into());
    };
    patiently(|| {
        let mut shown = 0;
        let file = http::get(&asset.browser_download_url, asset.size, |received| {
            let percent = received * 100 / asset.size.max(1);
            if percent != shown {
                shown = percent;
                let _ = app.emit("update-progress", percent);
            }
        })
        .map_err(|error| format!("update_network:{error}"))?;
        if file.len() as u64 != asset.size || sha256(&file) != Some(expected) {
            return Err("update_verify".into());
        }
        Ok(file)
    })
}

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut hash = [0; 32];
    // SAFETY: both buffers are valid for the lengths given; no key is used.
    let status = unsafe {
        BCryptHash(
            BCRYPT_SHA256_ALG_HANDLE,
            std::ptr::null(),
            0,
            data.as_ptr(),
            u32::try_from(data.len()).ok()?,
            hash.as_mut_ptr(),
            hash.len() as u32,
        )
    };
    (status == 0).then_some(hash)
}

/// `Tabesh.exe` -> `Tabesh.exe.old`
fn sibling(executable: &Path, suffix: &str) -> PathBuf {
    let mut name = executable.as_os_str().to_owned();
    name.push(suffix);
    name.into()
}

/// Names a replaced executable is parked under until the next start. A second
/// one, in case an earlier copy is still running and holds the first.
const PARKED: [&str; 2] = [".old", ".old2"];

/// Antivirus scanners briefly lock a file that was just written.
fn rename_patiently(from: &Path, to: &Path) -> io::Result<()> {
    for _attempt in 0..20 {
        if fs::rename(from, to).is_ok() {
            return Ok(());
        }
        thread::sleep(Duration::from_millis(500));
    }
    fs::rename(from, to)
}

/// Windows cannot overwrite a running executable, but it can rename it.
fn replace(executable: &Path, contents: &[u8]) -> io::Result<()> {
    let new = sibling(executable, ".new");
    fs::write(&new, contents)?;
    let old = PARKED
        .map(|suffix| sibling(executable, suffix))
        .into_iter()
        .find(|old| {
            let _ = fs::remove_file(old);
            !old.exists()
        })
        .unwrap_or_else(|| sibling(executable, PARKED[0]));
    rename_patiently(executable, &old)?;
    if let Err(error) = rename_patiently(&new, executable) {
        // Put the working copy back.
        let _ = fs::rename(&old, executable);
        return Err(error);
    }
    Ok(())
}

/// Removes what a previous update left behind.
pub fn clean_up() {
    thread::spawn(|| {
        let _ = fs::remove_dir_all(std::env::temp_dir().join("Tabesh-update"));
        let Ok(executable) = std::env::current_exe() else {
            return;
        };
        let _ = fs::remove_file(sibling(&executable, ".new"));
        // The previous copy may still be closing.
        for _attempt in 0..20 {
            let mut left = false;
            for suffix in PARKED {
                let old = sibling(&executable, suffix);
                left |= old.exists() && fs::remove_file(&old).is_err();
            }
            if !left {
                break;
            }
            thread::sleep(Duration::from_millis(500));
        }
    });
}

/// The shops of the Guide page. Only these can be opened from it.
const STORES: &[(&str, &str)] = &[
    ("steam", "https://store.steampowered.com/"),
    ("epic", "https://store.epicgames.com/"),
    ("gog", "https://www.gog.com/"),
    ("humble", "https://www.humblebundle.com/store"),
    ("fanatical", "https://www.fanatical.com/"),
    ("gmg", "https://www.greenmangaming.com/"),
    ("epic-free", "https://store.epicgames.com/free-games"),
    ("steam-free", "https://store.steampowered.com/genre/Free%20to%20Play/"),
    ("itch", "https://itch.io/games/free"),
    ("cdkey", "https://cdkey.ir/"),
    ("matrixgame", "https://matrixgame.ir/"),
    ("softcard", "https://softcard.ir/"),
];

#[tauri::command]
pub fn open_store(id: String) -> Result<(), String> {
    let (_, page) = STORES
        .iter()
        .find(|(store, _)| *store == id)
        .ok_or("unknown_game")?;
    windows::launch(&LaunchPlan::Uri((*page).into())).map_err(|code| format!("launch_failed:{code}"))
}

/// For when installing RivaTuner automatically fails.
#[tauri::command]
pub fn open_rtss_page() -> Result<(), String> {
    const PAGE: &str = "https://www.guru3d.com/download/rtss-rivatuner-statistics-server-download/";
    windows::launch(&LaunchPlan::Uri(PAGE.into())).map_err(|code| format!("launch_failed:{code}"))
}

/// For when updating itself fails: the download page, in the browser.
#[tauri::command]
pub fn open_downloads() -> Result<(), String> {
    windows::launch(&LaunchPlan::Uri(RELEASES_PAGE.into()))
        .map_err(|code| format!("launch_failed:{code}"))
}
