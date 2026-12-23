//! A `config.json` of an earlier release is still read (ADR 0039). Every value in a fixture must
//! differ from its default: leaving any one of them out has to change what the readers return, so
//! a key that a reader no longer knows fails here. A failure means a migration is missing; the
//! fixture is never edited.

use std::path::Path;

use poimen_core::{
    budgets, limit_gate, repos, schedules, script_trust, settings, terminal_priority, worktree_rule,
};
use serde_json::Value;

use super::{TerminalSources, resolve_with};

/// Read by `poimen-console` only; its tests check them against the same fixtures.
const CONSOLE_KEYS: [&str; 2] = ["console", "mcp"];

/// Each terminal sets a color of its own, so that `terminal.ghostty` and `.kitty` both show.
struct Terminals;

impl TerminalSources for Terminals {
    fn ghostty(&self) -> Option<String> {
        Some("background = #101010".into())
    }
    fn kitty(&self) -> Option<String> {
        Some("foreground #202020".into())
    }
}

/// What every reader of the app and the server makes of `config`, and what they complain about.
fn read(config: &Value) -> (Vec<String>, Vec<String>) {
    let text = config.to_string();
    // Absolute on every system and never touched: `~` in a schedule expands to it.
    let home = std::env::temp_dir();
    let loaded = resolve_with(Some(&text), &Terminals);
    let mut warnings = loaded.warnings.clone();
    let timers = schedules::parse(config, Some(&home), &mut warnings);
    let due: Vec<_> = timers
        .list
        .iter()
        .map(|s| (&s.key, &s.precheck, s.enabled, &s.command))
        .collect();
    let editor = crate::editor::parse_setting(&text);
    if let Err(e) = &editor {
        warnings.push(e.clone());
    }
    let read = vec![
        format!("{loaded:#?}"),
        format!(
            "{:?}",
            limit_gate::start_gate_thresholds(config, &mut warnings)
        ),
        format!("{:?}", limit_gate::pause(config, &mut warnings)),
        format!("{:?}", limit_gate::signal(config, &mut warnings)),
        format!("{:?}", budgets::from_root(config, &mut warnings)),
        format!("{:?}", settings::hibernate_after_minutes(config)),
        format!("{:?}", terminal_priority::from_root(config, &mut warnings)),
        format!("{:?}", worktree_rule::from_text(&text)),
        format!(
            "{:?}",
            (
                timers.paused,
                timers.max_runs_per_day,
                &timers.disabled_scripts,
                due
            )
        ),
        repos::repos_dir(config),
        format!(
            "{:?}",
            config
                .get("trustedScripts")
                .map(script_trust::parse_trusted_scripts)
        ),
        format!("{editor:?}"),
        format!("{:?}", crate::devices::relay_url_of(&text)),
    ];
    (read, warnings)
}

/// The JSON pointers of every value below `value` that is not itself an object or a list.
fn leaves(value: &Value, at: &str, out: &mut Vec<String>) {
    let escape = |key: &str| key.replace('~', "~0").replace('/', "~1");
    match value {
        Value::Object(map) => map
            .iter()
            .for_each(|(k, v)| leaves(v, &format!("{at}/{}", escape(k)), out)),
        Value::Array(items) => items
            .iter()
            .enumerate()
            .for_each(|(i, v)| leaves(v, &format!("{at}/{i}"), out)),
        _ => out.push(at.to_owned()),
    }
}

/// `config` without the value at `pointer`.
fn without(config: &Value, pointer: &str) -> Value {
    let mut out = config.clone();
    let (parent, key) = pointer.rsplit_once('/').expect("a pointer");
    let key = key.replace("~1", "/").replace("~0", "~");
    match out.pointer_mut(parent).expect("the parent of a leaf") {
        Value::Object(map) => {
            map.remove(&key);
        }
        Value::Array(items) => {
            items.remove(key.parse().expect("an index"));
        }
        other => panic!("{other} has no entries"),
    }
    out
}

#[test]
fn a_config_of_an_earlier_release_is_read_completely() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/settings");
    let mut fixtures: Vec<_> = std::fs::read_dir(&dir)
        .expect("the fixtures directory")
        .map(|e| e.expect("a fixture").path())
        .collect();
    fixtures.sort();
    assert!(fixtures.contains(&dir.join("0.63.json")), "{fixtures:?}");
    for path in fixtures {
        let name = path.display();
        let text = std::fs::read_to_string(&path).expect("a readable fixture");
        let config: Value = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{name}: {e}"));
        let (full, warnings) = read(&config);
        assert!(warnings.is_empty(), "{name}: {warnings:#?}");
        let mut pointers = Vec::new();
        leaves(&config, "", &mut pointers);
        pointers.retain(|p| {
            !CONSOLE_KEYS
                .iter()
                .any(|k| p.starts_with(&format!("/{k}/")))
        });
        let ignored: Vec<_> = pointers
            .iter()
            .filter(|p| read(&without(&config, p)).0 == full)
            .collect();
        assert!(
            ignored.is_empty(),
            "{name}: not read, or equal to the default: {ignored:#?}"
        );
    }
}

#[test]
fn a_commented_config_is_applied_without_a_warning() {
    let text = "// mine\n{\n  \"theme\": /* t */ \"dark\",\n  \"editor\": \"zed\" // e\n}";
    let s = resolve_with(Some(text), &super::terminal_import::ghostty_only(|| None));
    assert_eq!(s.theme, "dark");
    assert_eq!(s.warnings, Vec::<String>::new());
    assert!(crate::editor::parse_setting(text).unwrap().is_some());
    let relay = "{ \"relay\": { // r\n \"url\": \"https://relay.example\" } }";
    assert_eq!(
        crate::devices::relay_url_of(relay).as_deref(),
        Some("https://relay.example")
    );
}
