//! The TUI reads the settings of an earlier release (ADR 0039): the fixtures of the app's
//! `settings_compat_tests`, where `console` and `sidebar` must each differ from their defaults.
//! A failure means a migration is missing; the fixture is never edited.

use std::path::Path;

use poimen_console::tui::config::{Config, parse};
use serde_json::Value;

fn read(root: &Value) -> Config {
    parse(root, &[])
}

#[test]
fn the_console_settings_of_an_earlier_release_are_read() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures/settings");
    let mut checked = 0;
    for entry in std::fs::read_dir(dir).expect("the fixtures directory") {
        let path = entry.expect("a fixture").path();
        let name = path.display();
        let text = std::fs::read_to_string(&path).expect("a readable fixture");
        let config: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let full = read(&config);
        assert!(full.warnings.is_empty(), "{name}: {:?}", full.warnings);
        for pointer in [
            "/console/prefix",
            "/console/keys",
            "/sidebar/rows",
            "/sidebar/sort",
            "/sidebar/groupWorktrees",
            "/sidebar/showBaseBranch",
        ] {
            let (parent, key) = pointer.rsplit_once('/').expect("a pointer");
            let mut without = config.clone();
            let removed = without
                .pointer_mut(parent)
                .and_then(Value::as_object_mut)
                .and_then(|map| map.remove(key));
            assert!(removed.is_some(), "{name}: {pointer} is missing");
            assert_ne!(read(&without), full, "{name}: {pointer} is not read");
        }
        // One by one: a renamed action would leave the other keys working.
        for action in config["console"]["keys"]
            .as_object()
            .expect("console.keys")
            .keys()
        {
            let mut without = config.clone();
            without["console"]["keys"]
                .as_object_mut()
                .expect("console.keys")
                .remove(action);
            assert_ne!(read(&without), full, "{name}: console.keys.{action}");
        }
        checked += 1;
    }
    assert!(checked > 0);
}
