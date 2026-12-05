//! The settings commands: read, import, theme, fonts, explorer roots and sounds.

use crate::{home_dir, schemes, settings, settings_transfer};

/// What importing the settings file `path` would add, change and remove, and what it leaves out;
/// writes nothing.
#[tauri::command]
pub(crate) async fn settings_import_plan(
    path: String,
    mode: settings_transfer::Mode,
    scope: settings_transfer::Scope,
) -> Result<settings_transfer::Plan, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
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
    path: String,
    mode: settings_transfer::Mode,
    scope: settings_transfer::Scope,
) -> Result<settings_transfer::Plan, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    tauri::async_runtime::spawn_blocking(move || {
        settings_transfer::import_apply(&home, std::path::Path::new(&path), mode, scope)
    })
    .await
    .map_err(|e| e.to_string())?
}

/// The resolved user settings (`~/.config/poimen/config.json`); changes arrive as `settings` events.
#[tauri::command]
pub(crate) fn get_settings() -> settings::Settings {
    home_dir().map(|h| settings::load(&h)).unwrap_or_default()
}

/// The user color schemes (`~/.config/poimen/themes/*.toml`); changes arrive as `color-schemes` events.
#[tauri::command]
pub(crate) fn get_color_schemes() -> schemes::Schemes {
    home_dir().map(|h| schemes::load(&h)).unwrap_or_default()
}

/// Writes only the `theme` setting (the toolbar button); the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_theme(theme: String) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_theme(&home, &theme)
}

/// Writes only `explorer.roots` (paths under the home directory as `~/…`); the watcher emits it.
#[tauri::command]
pub(crate) fn set_explorer_roots(roots: Vec<String>) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_explorer_roots(&home, &roots)
}

/// The bytes of the audio file configured for `sounds.<kind>` (#724). The path comes from the
/// settings, never from the caller; a regular file up to 1 MiB.
#[tauri::command]
pub(crate) fn sound_file(kind: String) -> Result<tauri::ipc::Response, String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::read_sound_file(&home, &kind).map(tauri::ipc::Response::new)
}

/// Writes only `terminal.fontFamily`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_terminal_font_family(family: String) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_terminal_font_family(&home, &family)
}

/// Writes only `terminal.fontSize`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_terminal_font_size(size: f64) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_terminal_font_size(&home, size)
}

/// Removes only `terminal.fontSize` (back to the default); the settings watcher emits the change.
#[tauri::command]
pub(crate) fn clear_terminal_font_size() -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::clear_terminal_font_size(&home)
}

/// Writes only `ui.fontFamily`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_ui_font_family(family: String) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_ui_font_family(&home, &family)
}

/// Writes only `ui.fontSize`; the settings watcher emits the change.
#[tauri::command]
pub(crate) fn set_ui_font_size(size: f64) -> Result<(), String> {
    let home = home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    settings::save_ui_font_size(&home, size)
}
