//! Tauri commands that write one list key of the user config after validating it.

use crate::home::Home;

/// Writes only `layouts` after validating it (named layouts, ADR 0011); a layout a template uses
/// cannot be dropped or renamed.
#[tauri::command]
pub fn set_layouts(home: Home, layouts: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_layouts(home, &layouts)
}

/// Writes only `spaceTemplates` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_space_templates(home: Home, templates: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::save_space_templates(home, &templates)
}

/// Writes only `shortcuts.<action>` (the settings page "Keyboard"): `accelerator` null resets the
/// action to its default, an empty text unbinds it, other text is validated and refused when
/// another action has it. The settings watcher emits the change and rebuilds the menu.
#[tauri::command]
pub fn set_shortcut(home: Home, action: String, accelerator: Option<String>) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::set_shortcut_text(text, &action, accelerator.as_deref())
    })
}

/// Revokes the trust of the project file of `root`; the settings watcher emits the change.
#[tauri::command]
pub fn revoke_project(home: Home, root: String) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::revoke_project(home, &root)
}

/// Writes only `spaces.layout` after validating it; the settings watcher emits the change.
#[tauri::command]
pub fn set_spaces_layout(home: Home, layout: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::save_spaces_layout(home, &layout)
}

/// Removes `spaces.layout`, so new spaces use the built-in default again.
#[tauri::command]
pub fn remove_spaces_layout(home: Home) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::remove_spaces_layout(home)
}

/// Writes only `spaces.board.lanes` (the lanes of the space board, #1604) after validating it;
/// the settings watcher emits the change.
#[tauri::command]
pub fn set_board_lanes(home: Home, lanes: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::spaces_setting::set_lanes_text(text, &lanes)
    })
}

/// Writes only `palette` (detected sources and hidden entries, #1218) after validating it.
#[tauri::command]
pub fn set_palette(home: Home, palette: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::set_palette_text(text, &palette)
    })
}

/// Writes only `explorer.showHidden`; the settings watcher emits the change.
#[tauri::command]
pub fn set_explorer_show_hidden(home: Home, show: bool) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::save_explorer_show_hidden(home, show)
}

/// Writes only `notifications.<key>`; the settings watcher emits the change.
#[tauri::command]
pub fn set_system_notification(home: Home, key: String, on: bool) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::system_notifications_setting::set_text(text, &key, on)
    })
}

/// Writes only `fileLinks.open` (#1404); the settings watcher emits the change.
#[tauri::command]
pub fn set_file_links_open(home: Home, open: crate::settings::FileLinksOpen) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::set_file_links_open_text(text, open)
    })
}

/// Writes only `runs.needsYouLabels`; the settings watcher emits the change.
#[tauri::command]
pub fn set_needs_you_labels(home: Home, labels: Vec<String>) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::runs_setting::set_text(text, &labels)
    })
}

/// Writes only `runs.cloudPollSeconds`; the settings watcher emits the change.
#[tauri::command]
pub fn set_cloud_poll_seconds(home: Home, seconds: u64) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::runs_setting::set_cloud_poll_text(text, seconds)
    })
}

/// Writes only `repoColors` (the color mark per repository, #1433) after validating it.
#[tauri::command]
pub fn set_repo_colors(home: Home, colors: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::set_repo_colors_text(text, &colors)
    })
}

/// Writes only the `colorSchema` setting (the settings view): a name or a `{light, dark}` pair.
#[tauri::command]
pub fn set_color_schema(home: Home, schema: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::save_color_schema(home, &schema)
}

/// Writes only `pinnedScripts` (the scripts pinned to the toolbar per repository, #1317).
#[tauri::command]
pub fn set_pinned_scripts(home: Home, pinned: serde_json::Value) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| {
        crate::settings::set_pinned_scripts_text(text, &pinned)
    })
}

/// Writes only `sidebar.sort` (`manual`, `name`, `attention` or `recent`); the settings watcher
/// emits the change.
#[tauri::command]
pub fn set_sidebar_sort(home: Home, sort: String) -> Result<(), String> {
    let home = home.path()?;
    crate::settings::save_sidebar_sort(home, &sort)
}

/// Exports the user settings (without `trustedProjects`) to `path`, a file chosen in the save
/// dialog; `template` exports only that space template.
#[tauri::command]
pub async fn settings_export(
    home: Home,
    path: String,
    template: Option<String>,
) -> Result<(), String> {
    let home = home.path()?.to_path_buf();
    tauri::async_runtime::spawn_blocking(move || {
        crate::settings_transfer::export(&home, std::path::Path::new(&path), template.as_deref())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    const NO_HOME: &str = "the home directory is not known (HOME or USERPROFILE)";

    fn at(dir: &TestDir) -> Home {
        Home::new(Some(dir.to_path_buf()))
    }

    fn config(dir: &TestDir) -> serde_json::Value {
        let text = std::fs::read_to_string(poimen_core::settings::config_path(dir)).unwrap();
        serde_json::from_str(&text).unwrap()
    }

    type Write = fn(Home) -> Result<(), String>;

    /// Every command that writes: its call, the key it writes (a JSON pointer) and the value.
    fn writes() -> Vec<(&'static str, Write, &'static str, serde_json::Value)> {
        use serde_json::json;
        vec![
            (
                "set_layouts",
                |h| set_layouts(h, json!([])),
                "/layouts",
                json!([]),
            ),
            (
                "set_space_templates",
                |h| set_space_templates(h, json!([])),
                "/spaceTemplates",
                json!([]),
            ),
            (
                "set_shortcut",
                |h| set_shortcut(h, "newTerminal".into(), Some(String::new())),
                "/shortcuts/newTerminal",
                json!(""),
            ),
            (
                "set_spaces_layout",
                |h| set_spaces_layout(h, json!({"panes": [{"name": "solo"}]})),
                "/spaces/layout",
                json!({"panes": [{"name": "solo"}]}),
            ),
            (
                "set_board_lanes",
                |h| set_board_lanes(h, json!([{"id": "next", "name": "Next"}])),
                "/spaces/board/lanes",
                json!([{"id": "next", "name": "Next"}]),
            ),
            (
                "set_palette",
                |h| set_palette(h, json!({})),
                "/palette",
                json!({}),
            ),
            (
                "set_explorer_show_hidden",
                |h| set_explorer_show_hidden(h, true),
                "/explorer/showHidden",
                json!(true),
            ),
            (
                "set_system_notification",
                |h| set_system_notification(h, "done".into(), false),
                "/notifications/done",
                json!(false),
            ),
            (
                "set_file_links_open",
                |h| set_file_links_open(h, crate::settings::FileLinksOpen::default()),
                "/fileLinks/open",
                json!("external"),
            ),
            (
                "set_needs_you_labels",
                |h| set_needs_you_labels(h, vec!["blocked".into()]),
                "/runs/needsYouLabels",
                json!(["blocked"]),
            ),
            (
                "set_cloud_poll_seconds",
                |h| set_cloud_poll_seconds(h, 120),
                "/runs/cloudPollSeconds",
                json!(120),
            ),
            (
                "set_repo_colors",
                |h| set_repo_colors(h, json!({})),
                "/repoColors",
                json!({}),
            ),
            (
                "set_color_schema",
                |h| set_color_schema(h, json!("nord")),
                "/colorSchema",
                json!("nord"),
            ),
            (
                "set_pinned_scripts",
                |h| set_pinned_scripts(h, json!({})),
                "/pinnedScripts",
                json!({}),
            ),
            (
                "set_sidebar_sort",
                |h| set_sidebar_sort(h, "name".into()),
                "/sidebar/sort",
                json!("name"),
            ),
        ]
    }

    #[test]
    fn each_command_writes_the_settings_of_the_given_home() {
        for (name, write, key, value) in writes() {
            let dir = TestDir::new("settings-write-");
            assert_eq!(write(at(&dir)), Ok(()), "{name}");
            assert_eq!(config(&dir).pointer(key), Some(&value), "{name}");
        }
    }

    #[test]
    fn each_command_refuses_without_a_home_directory() {
        for (name, write, ..) in writes() {
            assert_eq!(write(Home::new(None)), Err(NO_HOME.into()), "{name}");
        }
    }

    #[test]
    fn removing_the_spaces_layout_and_the_trust_of_a_project_change_the_given_home() {
        let dir = TestDir::new("settings-remove-");
        poimen_core::settings::save_with(&dir, |_| {
            Ok(r#"{"spaces":{"layout":{"pane":{}}},"trustedProjects":{"/p":"x"}}"#.into())
        })
        .unwrap();
        remove_spaces_layout(at(&dir)).unwrap();
        revoke_project(at(&dir), "/p".into()).unwrap();
        let written = config(&dir);
        assert_eq!(written.pointer("/spaces/layout"), None);
        assert_eq!(written.pointer("/trustedProjects/~1p"), None);
        assert_eq!(remove_spaces_layout(Home::new(None)), Err(NO_HOME.into()));
        assert_eq!(
            revoke_project(Home::new(None), "/p".into()),
            Err(NO_HOME.into())
        );
    }

    #[test]
    fn the_export_reads_the_given_home_and_refuses_without_one() {
        let dir = TestDir::new("settings-export-");
        set_sidebar_sort(at(&dir), "name".into()).unwrap();
        let out = dir.join("export.json");
        let path = out.to_string_lossy().into_owned();
        tauri::async_runtime::block_on(settings_export(at(&dir), path.clone(), None)).unwrap();
        let text = std::fs::read_to_string(&out).unwrap();
        let exported: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(exported["sidebar"]["sort"], "name");
        let without = tauri::async_runtime::block_on(settings_export(Home::new(None), path, None));
        assert_eq!(without, Err(NO_HOME.into()));
    }
}
