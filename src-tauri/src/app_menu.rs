//! The native app menu. Its item ids reach the webview as `menu` events, where they run like the
//! command palette entries and shortcuts of the same id.

use crate::quit::QUIT_MENU_ID;
use std::collections::BTreeMap;

use tauri::AppHandle;
use tauri::menu::{HELP_SUBMENU_ID, Menu, MenuItem, PredefinedMenuItem, Submenu};

/// The entries of the Help menu: palette command id and title.
const HELP_ITEMS: &[(&str, &str)] = &[("openSetup", "Open Setup")];

/// The action ids `build_menu` gives a menu item (File, Edit, View, Go). The test checks them
/// against the shortcut table: keep them in step with `build_menu`.
#[cfg(test)]
const MENU_ITEM_IDS: &[&str] = &[
    "newTerminal",
    "closeTab",
    "closeAll",
    "find",
    "jump",
    "toggleSidebar",
    "toggleOutput",
    "toggleSpacePanel",
    "toggleProjectFiles",
    "toggleProjectChanges",
    "toggleProjectChecks",
    "openPaneEditor",
    "openAgents",
    "splitRight",
    "splitDown",
    "zoomIn",
    "zoomOut",
    "zoomReset",
    "refresh",
    "commandPalette",
    "nextWaiting",
    "nextTab",
    "previousTab",
    "showShortcuts",
];

/// The accelerator the native menu carries. Only Cmd bindings on macOS: elsewhere (and for Ctrl
/// or Alt bindings) the webview matches the keys itself, so a terminal that has focus keeps them.
fn native_accelerator(accelerator: &str) -> Option<String> {
    let cmd = accelerator
        .split('+')
        .any(|t| matches!(t, "Cmd" | "CmdOrCtrl"));
    if !cfg!(target_os = "macos") || !cmd {
        return None;
    }
    Some(
        accelerator
            .split('+')
            .map(|t| match t {
                "Left" => "ArrowLeft",
                "Right" => "ArrowRight",
                "Up" => "ArrowUp",
                "Down" => "ArrowDown",
                other => other,
            })
            .collect::<Vec<_>>()
            .join("+"),
    )
}

fn action_item(
    app: &AppHandle,
    shortcuts: &BTreeMap<String, String>,
    id: &str,
    text: &str,
    enabled: bool,
) -> tauri::Result<MenuItem<tauri::Wry>> {
    let accelerator = shortcuts.get(id).and_then(|a| native_accelerator(a));
    // An accelerator muda cannot parse leaves the item without one instead of failing the menu.
    MenuItem::with_id(app, id, text, enabled, accelerator.as_deref())
        .or_else(|_| MenuItem::with_id(app, id, text, enabled, None::<&str>))
}

/// "Quit" as an item of the app: the predefined one ends the app without asking about unsaved
/// files (`quit.rs`). Only macOS gets the accelerator; elsewhere Ctrl+Q belongs to the terminals.
fn quit_item(app: &AppHandle) -> tauri::Result<MenuItem<tauri::Wry>> {
    let accelerator = cfg!(target_os = "macos").then_some("CmdOrCtrl+Q");
    MenuItem::with_id(app, QUIT_MENU_ID, "Quit poimen", true, accelerator)
}

pub(crate) fn build_menu(
    app: &AppHandle,
    shortcuts: &BTreeMap<String, String>,
) -> tauri::Result<Menu<tauri::Wry>> {
    let item = |id: &str, text: &str| action_item(app, shortcuts, id, text, true);
    let sep = || PredefinedMenuItem::separator(app);
    let menu = Menu::new(app)?;
    if cfg!(target_os = "macos") {
        menu.append(&Submenu::with_items(
            app,
            "poimen",
            true,
            &[
                &PredefinedMenuItem::about(app, None, None)?,
                &sep()?,
                &PredefinedMenuItem::hide(app, None)?,
                &PredefinedMenuItem::hide_others(app, None)?,
                &PredefinedMenuItem::show_all(app, None)?,
                &sep()?,
                &quit_item(app)?,
            ],
        )?)?;
    }
    let new_terminal = item("newTerminal", "New Terminal")?;
    let file = Submenu::with_items(
        app,
        "File",
        true,
        &[
            &new_terminal,
            &sep()?,
            &item("closeTab", "Close Tab")?,
            &item("closeAll", "Close All Tabs")?,
        ],
    )?;
    if !cfg!(target_os = "macos") {
        file.append(&sep()?)?;
        file.append(&quit_item(app)?)?;
    }
    menu.append(&file)?;
    let edit = Submenu::with_items(
        app,
        "Edit",
        true,
        &[
            &PredefinedMenuItem::undo(app, None)?,
            &PredefinedMenuItem::redo(app, None)?,
            &sep()?,
            &PredefinedMenuItem::cut(app, None)?,
            &PredefinedMenuItem::copy(app, None)?,
            &PredefinedMenuItem::paste(app, None)?,
            &PredefinedMenuItem::select_all(app, None)?,
        ],
    )?;
    // Cmd chords reach the app through the menu on macOS; elsewhere the terminal view handles
    // the key itself.
    if cfg!(target_os = "macos") {
        edit.append(&sep()?)?;
        edit.append(&item("find", "Find in Terminal")?)?;
    }
    menu.append(&edit)?;
    menu.append(&Submenu::with_items(
        app,
        "View",
        true,
        &[
            &item("jump", "Jump to…")?,
            &sep()?,
            &item("toggleSidebar", "Toggle Sidebar")?,
            &item("toggleOutput", "Toggle Output Panel")?,
            &item("toggleSpacePanel", "Toggle Project Panel")?,
            &item("toggleProjectFiles", "Toggle Project Files")?,
            &item("toggleProjectChanges", "Toggle Project Changes")?,
            &item("toggleProjectChecks", "Toggle Project Checks")?,
            &item("openPaneEditor", "Open Pane Editor")?,
            &item("openAgents", "Open Agents")?,
            &sep()?,
            &item("splitRight", "Split Right")?,
            &item("splitDown", "Split Down")?,
            &sep()?,
            &item("zoomIn", "Zoom In")?,
            &item("zoomOut", "Zoom Out")?,
            &item("zoomReset", "Actual Size")?,
            &sep()?,
            &item("refresh", "Refresh")?,
            &PredefinedMenuItem::fullscreen(app, None)?,
        ],
    )?)?;
    menu.append(&Submenu::with_items(
        app,
        "Go",
        true,
        &[
            &item("commandPalette", "Command Palette...")?,
            &sep()?,
            &item("nextWaiting", "Next Waiting Agent")?,
            &sep()?,
            &item("nextTab", "Next Tab")?,
            &item("previousTab", "Previous Tab")?,
            &sep()?,
            &item("showShortcuts", "Keyboard Shortcuts")?,
        ],
    )?)?;
    menu.append(&Submenu::with_items(
        app,
        "Window",
        true,
        &[
            &PredefinedMenuItem::minimize(app, None)?,
            &PredefinedMenuItem::maximize(app, None)?,
            &PredefinedMenuItem::close_window(app, None)?,
        ],
    )?)?;
    // The fixed id makes macOS treat it as the app's Help menu.
    let help = Submenu::with_id(app, HELP_SUBMENU_ID, "Help", true)?;
    for (id, text) in HELP_ITEMS {
        help.append(&item(id, text)?)?;
    }
    menu.append(&help)?;
    Ok(menu)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_menu_offers_open_setup_as_the_palette_command() {
        let palette = include_str!("../../src/app/core/command-palette.ts");
        assert_eq!(HELP_ITEMS, [("openSetup", "Open Setup")]);
        for (id, title) in HELP_ITEMS {
            let command = format!("{{ id: \"{id}\", title: \"{title}\" }}");
            assert!(palette.contains(&command), "no palette command {command}");
        }
    }

    /// Actions a view matches itself while it has the focus (`VIEW_ACTIONS` of `shortcuts.ts`);
    /// the window runs none of them, so the menu has no item for them.
    const VIEW_OWNED_ACTIONS: &[&str] = &[
        "quickOpen",
        "sendSelectionToAgent",
        "findInFile",
        "replaceInFile",
        "goToLine",
        "focusNextPane",
        "focusPreviousPane",
    ];

    /// Hold keys (`TERMINAL_KEYS` of `shortcuts.ts`): a menu item cannot carry them, because the
    /// webview needs the key up of the held modifier.
    const HOLD_KEY_ACTIONS: &[&str] = &["recentTab", "recentTabBack"];

    #[test]
    fn every_window_shortcut_action_has_a_menu_item() {
        let shortcuts = include_str!("../../src/app/core/shortcuts.ts");
        let start = shortcuts
            .find("const VIEW_ACTIONS")
            .expect("VIEW_ACTIONS in shortcuts.ts");
        let block = &shortcuts[start..];
        let block = &block[..block.find("];").expect("end of VIEW_ACTIONS")];
        let ts_view: Vec<&str> = block.split('"').skip(1).step_by(2).collect();
        assert_eq!(
            ts_view, VIEW_OWNED_ACTIONS,
            "VIEW_ACTIONS drifted from the menu test"
        );
        for id in crate::settings::default_shortcuts().keys() {
            let id = id.as_str();
            if VIEW_OWNED_ACTIONS.contains(&id) || HOLD_KEY_ACTIONS.contains(&id) {
                continue;
            }
            assert!(
                MENU_ITEM_IDS.contains(&id),
                "shortcut action {id} has no menu item"
            );
        }
    }
}
