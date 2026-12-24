//! poimen sends no OS notifications (#676): on macOS a waiting notification polls the
//! Notification Center from the main run loop until it is dismissed, and enough of them froze the
//! app's window after a few hours. Neither the console nor the app depends on a notification
//! crate; the phone app, which shares the workspace's lockfile, does (#2000).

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
fn no_manifest_depends_on_a_notification_crate() {
    let console = Path::new(env!("CARGO_MANIFEST_DIR"));
    for path in [console.join("Cargo.toml"), console.join("../../Cargo.toml")] {
        let text = manifest(&path);
        for name in CRATES {
            assert!(
                !text.lines().any(|l| l.trim_start().starts_with(name)),
                "{} depends on {name}",
                path.display()
            );
        }
    }
}

/// The one workspace member that may notify: the phone app (ADR 0037).
const PHONE: &str = "poimen-mobile";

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
fn only_the_phone_app_reaches_a_notification_crate() {
    let lock = manifest(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../Cargo.lock"));
    let (dependencies, members) = graph(&lock);
    assert!(members.contains(&"poimen-app") && members.contains(&"poimen-console"));
    for member in members.into_iter().filter(|m| *m != PHONE) {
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
