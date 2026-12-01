//! `fileLinks.open` (#1404): where a click on a file path in a terminal opens the file; the
//! loader is `settings::resolve`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What opens the file of a link.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Open {
    /// The link menu with the external editor, as before the setting existed.
    #[default]
    External,
    /// The pane editor of the pane.
    PaneEditor,
}

/// Reads `fileLinks.open` of the settings `root`; anything else warns and is `external`.
pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> Open {
    let Some(value) = root.get("fileLinks") else {
        return Open::default();
    };
    let Some(object) = value.as_object() else {
        warnings.push("fileLinks must be an object".into());
        return Open::default();
    };
    let Some(value) = object.get("open") else {
        return Open::default();
    };
    Open::deserialize(value).unwrap_or_else(|_| {
        warnings.push(format!(
            "fileLinks.open {value} must be \"external\" or \"pane-editor\"; using external"
        ));
        Open::default()
    })
}

/// Returns `text` with `fileLinks.open` set to `open`, touching nothing else.
pub fn set_text(text: &str, open: Open) -> Result<String, String> {
    let value = serde_json::to_string(&open).map_err(|e| e.to_string())?;
    poimen_core::settings::set_path_text(text, &["fileLinks", "open"], &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;
    use serde_json::json;

    fn read(root: Value) -> (Open, usize) {
        let mut warnings = Vec::new();
        let open = from_root(&root, &mut warnings);
        (open, warnings.len())
    }

    #[test]
    fn links_open_externally_unless_set_to_the_pane_editor() {
        assert_eq!(read(json!({})), (Open::External, 0));
        assert_eq!(read(json!({ "fileLinks": {} })), (Open::External, 0));
        let external = json!({ "fileLinks": { "open": "external" } });
        assert_eq!(read(external), (Open::External, 0));
        let pane = json!({ "fileLinks": { "open": "pane-editor" } });
        assert_eq!(read(pane), (Open::PaneEditor, 0));
    }

    #[test]
    fn an_invalid_value_warns_and_keeps_the_default() {
        let bad = json!({ "fileLinks": { "open": "vim" } });
        assert_eq!(read(bad), (Open::External, 1));
        assert_eq!(
            read(json!({ "fileLinks": { "open": 1 } })),
            (Open::External, 1)
        );
        assert_eq!(read(json!({ "fileLinks": "x" })), (Open::External, 1));
    }

    #[test]
    fn set_text_writes_only_the_key_and_the_loader_reads_it_back() {
        let out = set_text("{\"theme\": \"dark\"}", Open::PaneEditor).unwrap();
        let back = resolve(Some(&out), || None);
        assert_eq!(back.theme, "dark");
        assert_eq!(back.file_links_open, Open::PaneEditor);
        let again = set_text(&out, Open::External).unwrap();
        assert_eq!(
            resolve(Some(&again), || None).file_links_open,
            Open::External
        );
        assert!(set_text("[]", Open::External).is_err());
    }

    #[test]
    fn it_is_sent_to_the_frontend_in_the_spelling_of_the_file() {
        let sent = serde_json::to_value(Open::PaneEditor).unwrap();
        assert_eq!(sent, json!("pane-editor"));
    }

    #[test]
    fn export_and_import_carry_the_key() {
        use crate::settings_transfer::{Mode, Scope, export_text, plan};
        let text = r#"{"fileLinks":{"open":"pane-editor"}}"#;
        let exported = export_text(Some(text)).unwrap();
        let file: serde_json::Map<String, Value> = serde_json::from_str(&exported).unwrap();
        let (p, after) = plan(&Default::default(), &file, Mode::Merge, Scope::All);
        assert!(p.invalid.is_empty(), "{:?}", p.invalid);
        assert_eq!(after["fileLinks"]["open"], "pane-editor");

        let bad = json!({ "fileLinks": { "open": "vim" } });
        let (p, after) = plan(
            &Default::default(),
            bad.as_object().unwrap(),
            Mode::Merge,
            Scope::All,
        );
        assert_eq!(p.invalid.len(), 1, "{:?}", p.invalid);
        assert!(!after.contains_key("fileLinks"));
    }
}
