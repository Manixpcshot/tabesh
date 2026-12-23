//! Measuring and emptying the folders where temporary files pile up.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Tally {
    pub bytes: u64,
    pub files: u64,
}

impl std::ops::AddAssign for Tally {
    fn add_assign(&mut self, other: Self) {
        self.bytes += other.bytes;
        self.files += other.files;
    }
}

/// Counts, and with `remove` deletes, the files under `folder` last changed
/// before `before` whose name `wanted` accepts. Links are never followed, the
/// folder itself stays, and whatever is in use is skipped.
pub fn sweep(folder: &Path, before: SystemTime, wanted: fn(&str) -> bool, remove: bool) -> Tally {
    let mut tally = Tally::default();
    let Ok(entries) = fs::read_dir(folder) else {
        return tally;
    };
    for entry in entries.flatten() {
        // Of the entry itself: a link or junction is neither file nor folder.
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        let path = entry.path();
        if kind.is_dir() {
            // Asked first: emptying the folder changes its time.
            let old = entry
                .metadata()
                .and_then(|found| found.modified())
                .is_ok_and(|at| at <= before);
            tally += sweep(&path, before, wanted, remove);
            // A program may have just made an empty folder for itself.
            if remove && old {
                // Only succeeds once it is empty.
                let _ = fs::remove_dir(&path);
            }
        } else if kind.is_file() && wanted(&entry.file_name().to_string_lossy()) {
            let Ok(found) = entry.metadata() else {
                continue;
            };
            if found.modified().is_ok_and(|at| at > before) {
                continue;
            }
            if !remove || fs::remove_file(&path).is_ok() {
                tally.bytes += found.len();
                tally.files += 1;
            }
        }
    }
    tally
}

/// Where browsers keep copies of web pages, under the local application data
/// folder. A browser for which `running` says yes is left out, since its cache
/// is in use. Cookies, history and passwords are elsewhere.
pub fn browser_caches(local: &Path, running: impl Fn(&str) -> bool) -> Vec<PathBuf> {
    const CHROMIUM: [(&str, &str); 4] = [
        ("chrome.exe", "Google/Chrome/User Data"),
        ("msedge.exe", "Microsoft/Edge/User Data"),
        ("brave.exe", "BraveSoftware/Brave-Browser/User Data"),
        ("vivaldi.exe", "Vivaldi/User Data"),
    ];
    const PARTS: [&str; 3] = ["Cache", "Code Cache", "GPUCache"];
    let inside = |folder: &Path| -> Vec<PathBuf> {
        fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
            .map(|entry| entry.path())
            .collect()
    };
    let mut found = Vec::new();
    for (program, data) in CHROMIUM {
        if running(program) {
            continue;
        }
        for profile in inside(&local.join(data)) {
            found.extend(PARTS.map(|part| profile.join(part)));
        }
    }
    if !running("firefox.exe") {
        let profiles = inside(&local.join("Mozilla/Firefox/Profiles"));
        found.extend(profiles.iter().map(|profile| profile.join("cache2")));
    }
    if !running("opera.exe") {
        let editions = inside(&local.join("Opera Software"));
        found.extend(editions.iter().map(|edition| edition.join("Cache")));
    }
    found.retain(|folder| folder.is_dir());
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn counts_then_empties_but_keeps_new_files_and_the_folder() {
        let root = std::env::temp_dir().join(format!("tabesh-sweep-{}", std::process::id()));
        fs::create_dir_all(root.join("deep")).unwrap();
        fs::write(root.join("a.tmp"), [0; 10]).unwrap();
        fs::write(root.join("deep/b.tmp"), [0; 5]).unwrap();
        fs::write(root.join("deep/keep.txt"), [0; 1]).unwrap();
        let later = SystemTime::now() + Duration::from_secs(60);
        let earlier = SystemTime::now() - Duration::from_secs(3600);
        let tmp: fn(&str) -> bool = |name| name.ends_with(".tmp");

        assert_eq!(sweep(&root, earlier, tmp, true), Tally::default());
        let both = Tally { bytes: 15, files: 2 };
        assert_eq!(sweep(&root, later, tmp, false), both);
        assert_eq!(sweep(&root, later, tmp, true), both);
        assert!(root.join("deep/keep.txt").exists());
        assert!(!root.join("a.tmp").exists());
        sweep(&root, later, |_| true, true);
        assert!(root.exists() && !root.join("deep").exists());
        fs::remove_dir(&root).unwrap();
    }

    #[test]
    fn finds_the_caches_of_closed_browsers_only() {
        let local = std::env::temp_dir().join(format!("tabesh-browsers-{}", std::process::id()));
        let chrome = local.join("Google/Chrome/User Data/Default/Cache");
        let firefox = local.join("Mozilla/Firefox/Profiles/x.default/cache2");
        fs::create_dir_all(&chrome).unwrap();
        fs::create_dir_all(&firefox).unwrap();

        let found = browser_caches(&local, |program| program == "firefox.exe");
        assert_eq!(found, [chrome]);
        assert_eq!(browser_caches(&local, |_| false).len(), 2);
        fs::remove_dir_all(local).unwrap();
    }
}
