//! A system notification never waits for the user (#676): a listener for a notification makes the
//! plugin wait on a thread per notification, and on macOS that wait polls the Notification Center
//! from the main run loop until the window freezes. These tests only read files.

use std::fs;
use std::path::{Path, PathBuf};

/// What registers a listener or waits for a notification.
const WAITING: [&str; 8] = [
    "on_action(",
    "register_action_types",
    "action_type_id",
    "wait_for_action",
    "wait_for_response",
    ".on_close(",
    "show_tracked",
    "notify_rust::",
];

fn files(dir: &Path) -> Vec<PathBuf> {
    fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("{}: {e}", dir.display()))
        .flat_map(|entry| {
            let path = entry.expect("a directory entry").path();
            if path.is_dir() {
                files(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn no_source_of_the_app_waits_for_a_notification() {
    let sources = files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"));
    assert!(
        sources
            .iter()
            .any(|p| p.ends_with("system_notifications.rs"))
    );
    for path in sources
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
    {
        let text = read(path);
        for needle in WAITING {
            assert!(
                !text.contains(needle),
                "{} contains `{needle}`",
                path.display()
            );
        }
    }
}

/// Every string of `value` that names a permission of the notification plugin, also as the
/// `identifier` of a scoped permission.
fn notification_permissions(value: &serde_json::Value, found: &mut Vec<String>) {
    match value {
        serde_json::Value::String(s) if s.starts_with("notification:") => found.push(s.clone()),
        serde_json::Value::Array(a) => a.iter().for_each(|v| notification_permissions(v, found)),
        serde_json::Value::Object(o) => o.values().for_each(|v| notification_permissions(v, found)),
        _ => {}
    }
}

/// `notification:default` and `notification:allow-register-listener` would let a page register the
/// listener that switches the waiting on.
#[test]
fn the_only_notification_permission_is_asking_whether_it_is_granted() {
    let mut found = Vec::new();
    for path in files(&Path::new(env!("CARGO_MANIFEST_DIR")).join("capabilities")) {
        let text = read(&path);
        let capability: serde_json::Value = match path.extension().and_then(|e| e.to_str()) {
            Some("json") => serde_json::from_str(&text).map_err(|e| e.to_string()),
            Some("toml") => toml::from_str(&text).map_err(|e| e.to_string()),
            _ => Err("neither JSON nor TOML".into()),
        }
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        notification_permissions(&capability["permissions"], &mut found);
        if let Some(several) = capability["capabilities"].as_array() {
            for c in several {
                notification_permissions(&c["permissions"], &mut found);
            }
        }
    }
    assert_eq!(found, ["notification:allow-is-permission-granted"]);
}
