//! The settings commands: read, import, theme, fonts, explorer roots and sounds.

use crate::home::Home;
use crate::{schemes, settings, settings_transfer};

/// What importing the settings file `path` would add, change and remove, and what it leaves out;
/// writes nothing.
#[tauri::command]
pub(crate) async fn settings_import_plan(
    home: Home,
    path: String,
    mode: settings_transfer::Mode,
    scope: settings_transfer::Scope,
) -> Result<settings_transfer::Plan, String> {
    let home = home.path()?.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        settings_transfer::import_plan(&home, std::path::Path::new(&path), mode, scope)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Imports the settings file `path` (the plan made again right before the write); the settings
/// watcher emits the change.
#[tauri::command]
pub(crate) async fn settings_import_apply(
    home: Home,
    path: String,
    mode: settings_transfer::Mode,
    scope: settings_transfer::Scope,
) -> Result<settings_transfer::Plan, String> {
    let home = home.path()?.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        settings_transfer::import_apply(&home, std::path::Path::new(&path), mode, scope)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The resolved user settings (`~/.config/poimen/config.json`); changes arrive as `settings` events.
#[tauri::command]
pub(crate) fn get_settings(home: Home) -> settings::Settings {
    home.dir().map(settings::load).unwrap_or_default()
}

/// The user color schemes (`~/.config/poimen/themes/*.toml`); changes arrive as `color-schemes` events.
#[tauri::command]
pub(crate) fn get_color_schemes(home: Home) -> schemes::Schemes {
    home.dir().map(schemes::load).unwrap_or_default()
}

/// Writes only the `theme` setting (the toolbar button); the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_theme(home: Home, theme: String) -> Result<(), String> {
    let home = home.path()?;
    settings::save_theme(home, &theme)
}

/// Writes only `explorer.roots` (paths under the home directory as `~/…`); the watcher emits it.
#[tauri::command]
pub(crate) fn set_explorer_roots(home: Home, roots: Vec<String>) -> Result<(), String> {
    let home = home.path()?;
    settings::save_explorer_roots(home, &roots)
}

/// The bytes of the audio file configured for `sounds.<kind>` (#724). The path comes from the
/// settings, never from the caller; a regular file up to 1 MiB.
#[tauri::command]
pub(crate) fn sound_file(home: Home, kind: String) -> Result<tauri::ipc::Response, String> {
    let home = home.path()?;
    settings::read_sound_file(home, &kind).map(tauri::ipc::Response::new)
}

/// Writes only `terminal.fontFamily`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_terminal_font_family(home: Home, family: String) -> Result<(), String> {
    let home = home.path()?;
    settings::save_terminal_font_family(home, &family)
}

/// Writes only `terminal.fontSize`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_terminal_font_size(home: Home, size: f64) -> Result<(), String> {
    let home = home.path()?;
    settings::save_terminal_font_size(home, size)
}

/// Removes only `terminal.fontSize` (back to the default); the settings watcher emits the change.
#[tauri::command]
pub(crate) fn clear_terminal_font_size(home: Home) -> Result<(), String> {
    let home = home.path()?;
    settings::clear_terminal_font_size(home)
}

/// Writes only `ui.fontFamily`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_ui_font_family(home: Home, family: String) -> Result<(), String> {
    let home = home.path()?;
    settings::save_ui_font_family(home, &family)
}

/// Writes only `ui.fontSize`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_ui_font_size(home: Home, size: f64) -> Result<(), String> {
    let home = home.path()?;
    settings::save_ui_font_size(home, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    const NO_HOME: &str = "the home directory is not known (HOME or USERPROFILE)";

    #[test]
    fn the_commands_write_and_read_the_settings_of_the_given_home() {
        let dir = TestDir::new("settings-commands-");
        let home = || Home::new(Some(dir.to_path_buf()));
        set_theme(home(), "dark".into()).unwrap();
        set_explorer_roots(home(), vec!["/srv/code".into()]).unwrap();
        set_terminal_font_family(home(), "Iosevka".into()).unwrap();
        set_terminal_font_size(home(), 15.0).unwrap();
        set_ui_font_family(home(), "Inter".into()).unwrap();
        set_ui_font_size(home(), 14.0).unwrap();
        let path = poimen_core::settings::config_path(&dir);
        let text = std::fs::read_to_string(&path).unwrap();
        let written: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(
            written["explorer"]["roots"],
            serde_json::json!(["/srv/code"])
        );
        assert_eq!(written["terminal"]["fontFamily"], "Iosevka");
        assert_eq!(written["ui"]["fontFamily"], "Inter");
        assert_eq!(get_settings(home()).theme, "dark");
        clear_terminal_font_size(home()).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let written: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(written["terminal"].get("fontSize"), None);
    }

    #[test]
    fn without_a_home_directory_reading_gives_the_defaults_and_the_rest_refuses() {
        let none = || Home::new(None);
        assert_eq!(
            get_settings(none()).theme,
            settings::Settings::default().theme
        );
        assert!(get_color_schemes(none()).schemes.is_empty());
        let refused = Err::<(), String>(NO_HOME.into());
        assert_eq!(set_theme(none(), "dark".into()), refused);
        assert_eq!(set_explorer_roots(none(), vec![]), refused);
        assert_eq!(set_terminal_font_family(none(), "a".into()), refused);
        assert_eq!(set_terminal_font_size(none(), 15.0), refused);
        assert_eq!(clear_terminal_font_size(none()), refused);
        assert_eq!(set_ui_font_family(none(), "a".into()), refused);
        assert_eq!(set_ui_font_size(none(), 14.0), refused);
        assert_eq!(
            sound_file(none(), "done".into()).err(),
            Some(NO_HOME.into())
        );
        let (mode, scope) = (
            settings_transfer::Mode::Merge,
            settings_transfer::Scope::All,
        );
        let plan = settings_import_plan(none(), "a.json".into(), mode, scope);
        let plan = tauri::async_runtime::block_on(plan);
        assert_eq!(plan.err(), Some(NO_HOME.into()));
        let (mode, scope) = (
            settings_transfer::Mode::Merge,
            settings_transfer::Scope::All,
        );
        let applied = settings_import_apply(none(), "a.json".into(), mode, scope);
        let applied = tauri::async_runtime::block_on(applied);
        assert_eq!(applied.err(), Some(NO_HOME.into()));
    }
}
