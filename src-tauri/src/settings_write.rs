//! Tauri commands that write one list key of the user config after validating it.

/// Writes only `layouts` after validating it (named layouts, ADR 0011); a layout a template uses
/// cannot be dropped or renamed.
#[tauri::command]
pub fn set_layouts(layouts: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_layouts(&home, &layouts)
}

/// Writes only `spaceTemplates` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_space_templates(templates: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::save_space_templates(&home, &templates)
}

/// Writes only `shortcuts.<action>` (the settings page "Keyboard"): `accelerator` null resets the
/// action to its default, an empty text unbinds it, other text is validated and refused when
/// another action has it. The settings watcher emits the change and rebuilds the menu.
#[tauri::command]
pub fn set_shortcut(action: String, accelerator: Option<String>) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::set_shortcut_text(text, &action, accelerator.as_deref())
    })
}

/// Revokes the trust of the project file of `root`; the settings watcher emits the change.
#[tauri::command]
pub fn revoke_project(root: String) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::revoke_project(&home, &root)
}

/// Writes only `spaces.layout` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_spaces_layout(layout: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::save_spaces_layout(&home, &layout)
}

/// Removes `spaces.layout`, so new spaces use the built-in default again.
#[tauri::command]
pub fn remove_spaces_layout() -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::remove_spaces_layout(&home)
}

/// Writes only `spaces.board.lanes` (the lanes of the space board, #1604) after validating it;
/// the settings watcher emits the change.
#[tauri::command]
pub fn set_board_lanes(lanes: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::spaces_setting::set_lanes_text(text, &lanes)
    })
}

/// Writes only `palette` (detected sources and hidden entries, #1218) after validating it.
#[tauri::command]
pub fn set_palette(palette: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::set_palette_text(text, &palette)
    })
}

/// Writes only `explorer.showHidden`; the settings watcher emits the change.
#[tauri::command]
pub fn set_explorer_show_hidden(show: bool) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::save_explorer_show_hidden(&home, show)
}

/// Writes only `notifications.<key>`; the settings watcher emits the change.
#[tauri::command]
pub fn set_system_notification(key: String, on: bool) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::system_notifications_setting::set_text(text, &key, on)
    })
}

/// Writes only `fileLinks.open` (#1404); the settings watcher emits the change.
#[tauri::command]
pub fn set_file_links_open(open: crate::settings::FileLinksOpen) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::set_file_links_open_text(text, open)
    })
}

/// Writes only `runs.needsYouLabels`; the settings watcher emits the change.
#[tauri::command]
pub fn set_needs_you_labels(labels: Vec<String>) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::runs_setting::set_text(text, &labels)
    })
}

/// Writes only `runs.cloudPollSeconds`; the settings watcher emits the change.
#[tauri::command]
pub fn set_cloud_poll_seconds(seconds: u64) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::runs_setting::set_cloud_poll_text(text, seconds)
    })
}

/// Writes only `repoColors` (the color mark per repository, #1433) after validating it.
#[tauri::command]
pub fn set_repo_colors(colors: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::set_repo_colors_text(text, &colors)
    })
}

/// Writes only the `colorSchema` setting (the settings view): a name or a `{light, dark}` pair.
#[tauri::command]
pub fn set_color_schema(schema: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::save_color_schema(&home, &schema)
}

/// Writes only `pinnedScripts` (the scripts pinned to the toolbar per repository, #1317).
#[tauri::command]
pub fn set_pinned_scripts(pinned: serde_json::Value) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    poimen_core::settings::save_with(&home, |text| {
        crate::settings::set_pinned_scripts_text(text, &pinned)
    })
}

/// Writes only `sidebar.sort` (`manual`, `name`, `attention` or `recent`); the settings watcher
/// emits the change.
#[tauri::command]
pub fn set_sidebar_sort(sort: String) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    crate::settings::save_sidebar_sort(&home, &sort)
}

/// Exports the user settings (without `trustedProjects`) to `path`, a file chosen in the save
/// dialog; `template` exports only that space template.
#[tauri::command]
pub async fn settings_export(path: String, template: Option<String>) -> Result<(), String> {
    let home = crate::home_dir().ok_or("the home directory is not known (HOME or USERPROFILE)")?;
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_transfer::export(&home, std::path::Path::new(&path), template.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}
