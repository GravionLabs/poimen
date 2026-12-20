//! The phone's own settings, in a JSON file of the app's data beside `machines.json`; no secret.

use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// Android: keep the connections in a foreground service while the app is in the background
    /// (owner decision 2026-12-19: opt-in, off by default).
    pub stay_connected: bool,
}

/// The settings and the file they are kept in.
pub struct SettingsFile {
    path: PathBuf,
    settings: Settings,
}

impl SettingsFile {
    /// Reads the settings at `path`; a missing or unreadable file gives the defaults.
    pub fn load(path: &Path) -> Self {
        let settings = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            settings,
        }
    }

    pub fn get(&self) -> Settings {
        self.settings
    }

    /// Keeps `settings`, written beside and renamed over the old file.
    pub fn set(&mut self, settings: Settings) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let text = serde_json::to_string_pretty(&settings).map_err(io::Error::other)?;
        let partial = self.path.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &self.path)?;
        self.settings = settings;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn staying_connected_is_off_until_set_and_kept_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("settings.json");
        let mut file = SettingsFile::load(&path);
        assert!(!file.get().stay_connected);
        file.set(Settings {
            stay_connected: true,
        })
        .unwrap();
        assert!(SettingsFile::load(&path).get().stay_connected);
    }

    #[test]
    fn an_unreadable_file_gives_the_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        std::fs::write(&path, "{ not json").unwrap();
        assert_eq!(SettingsFile::load(&path).get(), Settings::default());
        std::fs::write(&path, "{}").unwrap();
        assert_eq!(SettingsFile::load(&path).get(), Settings::default());
    }

    #[test]
    fn a_failed_write_keeps_the_settings_in_effect() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the file should be: the rename fails.
        let path = dir.path().join("settings.json");
        std::fs::create_dir_all(path.join("x")).unwrap();
        let mut file = SettingsFile::load(&path);
        let on = Settings {
            stay_connected: true,
        };
        assert!(file.set(on).is_err());
        assert_eq!(file.get(), Settings::default());
    }
}
