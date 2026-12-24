//! The few facts about the host machine that detection needs. The app provides
//! the Windows implementation; tests provide a fake one.

use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Hive {
    CurrentUser,
    LocalMachine,
}

pub trait System {
    /// An environment variable naming a directory, such as `APPDATA`.
    fn dir(&self, variable: &str) -> Option<PathBuf>;
    /// A string value from the Windows registry.
    fn registry(&self, hive: Hive, key: &str, value: &str) -> Option<String>;
    /// The names of the keys directly below a registry key.
    fn registry_keys(&self, hive: Hive, key: &str) -> Vec<String>;
}

#[derive(Debug, Clone, Default)]
pub struct ProcessInfo {
    pub pid: u32,
    /// The process that started this one.
    pub parent: Option<u32>,
    /// Executable file name, e.g. `GTA5.exe`.
    pub name: String,
    /// Where that file is, where Windows tells.
    pub path: Option<PathBuf>,
    pub args: Vec<String>,
    /// Titles of the process's visible top-level windows. Only filled for
    /// processes where a game asks for it (see [`crate::Game::needs_window_titles`]).
    pub window_titles: Vec<String>,
}

#[cfg(test)]
pub(crate) mod fake {
    use super::*;
    use std::collections::HashMap;
    use std::fs;
    use std::path::Path;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A throwaway directory tree plus an in-memory registry.
    pub struct FakeSystem {
        pub root: PathBuf,
        registry: HashMap<(Hive, String, String), String>,
    }

    impl FakeSystem {
        pub fn new() -> Self {
            static NEXT: AtomicU32 = AtomicU32::new(0);
            let root = std::env::temp_dir().join(format!(
                "tabesh-test-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            let _ = fs::remove_dir_all(&root);
            fs::create_dir_all(&root).unwrap();
            Self {
                root,
                registry: HashMap::new(),
            }
        }

        pub fn file(&self, relative: impl AsRef<Path>, contents: &str) -> PathBuf {
            let path = self.root.join(relative);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(&path, contents).unwrap();
            path
        }

        pub fn set_registry(&mut self, hive: Hive, key: &str, value: &str, data: &str) {
            self.registry
                .insert((hive, key.into(), value.into()), data.into());
        }
    }

    impl System for FakeSystem {
        fn dir(&self, variable: &str) -> Option<PathBuf> {
            Some(self.root.join(variable))
        }

        fn registry(&self, hive: Hive, key: &str, value: &str) -> Option<String> {
            self.registry
                .get(&(hive, key.into(), value.into()))
                .cloned()
        }

        fn registry_keys(&self, hive: Hive, key: &str) -> Vec<String> {
            let below = format!("{key}\\");
            let mut names: Vec<String> = self
                .registry
                .keys()
                .filter(|(at, _, _)| *at == hive)
                .filter_map(|(_, full, _)| full.strip_prefix(&below))
                .filter_map(|rest| rest.split('\\').next())
                .map(String::from)
                .collect();
            names.sort();
            names.dedup();
            names
        }
    }

    impl Drop for FakeSystem {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.root);
        }
    }
}
