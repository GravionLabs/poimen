//! Which crates may reach a system notification crate. The app may notify, through
//! `tauri-plugin-notification` and on a path that never waits (`system_notifications.rs` of the
//! app); so may the phone app (#2000), which shares the workspace's lockfile. The console may not:
//! it is a terminal program, and `notify-rust` used directly only offers waiting calls (#676).

use std::collections::{HashMap, HashSet};
use std::path::Path;

const CRATES: [&str; 3] = [
    "notify-rust",
    "mac-notification-sys",
    "tauri-plugin-notification",
];

fn manifest(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

#[test]
fn only_the_app_manifest_names_a_notification_crate_and_only_the_plugin() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR"));
    let named = |path: &Path| {
        let text = manifest(path);
        CRATES
            .into_iter()
            .filter(|name| text.lines().any(|l| l.trim_start().starts_with(name)))
            .collect::<Vec<_>>()
    };
    assert!(named(&console.join("Cargo.toml")).is_empty());
    assert_eq!(
        named(&console.join("../../Cargo.toml")),
        ["tauri-plugin-notification"]
    );
}

/// The workspace members that may notify: the app and the phone app (ADR 0037).
const NOTIFYING: [&str; 2] = ["poimen-app", "poimen-mobile"];

/// The crates of the lockfile with their dependencies, and the workspace's own crates (those
/// without a `source`). Versions of a crate are merged, which can only report too much.
fn graph(lock: &str) -> (HashMap<&str, Vec<&str>>, Vec<&str>) {
    let mut dependencies: HashMap<&str, Vec<&str>> = HashMap::new();
    let mut members = Vec::new();
    for package in lock.split("[[package]]").skip(1) {
        let name = package
            .lines()
            .find_map(|l| l.strip_prefix("name = "))
            .expect("a package has a name")
            .trim_matches('"');
        if !package.lines().any(|l| l.starts_with("source = ")) {
            members.push(name);
        }
        // An entry is ` "name",` or ` "name version",`.
        dependencies.entry(name).or_default().extend(
            package
                .lines()
                .filter_map(|l| l.strip_prefix(" \""))
                .filter_map(|l| l.split([' ', '"']).next()),
        );
    }
    (dependencies, members)
}

#[test]
fn only_the_apps_reach_a_notification_crate() {
    let lock = manifest(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock"));
    let (dependencies, members) = graph(&lock);
    assert!(members.contains(&"poimen-app") && members.contains(&"poimen-console"));
    for member in members.into_iter().filter(|m| !NOTIFYING.contains(m)) {
        let mut seen = HashSet::new();
        let mut open = vec![member];
        while let Some(name) = open.pop() {
            assert!(!CRATES.contains(&name), "{member} reaches {name}");
            if seen.insert(name) {
                open.extend(dependencies.get(name).into_iter().flatten());
            }
        }
    }
}
