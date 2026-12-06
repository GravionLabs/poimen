//! Tests of the `accounts` setting (ADR 0031, #1351; a child of `settings`, which they use): the
//! parse, what the frontend gets and the export and import of the key.

use super::*;
use crate::settings_transfer::{Mode, Scope, export_text, parse_object, plan};
use serde_json::{Map, json};

const WORK: &str = r#"{"accounts":{"claude":[{"name":"work","dir":"~/.claude-work"},{"name":"home","dir":"/opt/c"}]}}"#;

#[test]
fn accounts_parse_and_reach_the_frontend_as_name_and_directory() {
    assert!(resolve(Some("{}"), || None).accounts.is_empty());
    let s = resolve(Some(WORK), || None);
    assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    let names: Vec<&str> = s.accounts.iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["work", "home"]);
    assert_eq!(
        serde_json::to_value(&s).unwrap()["accounts"][0],
        json!({"agent": "claude", "name": "work", "dir": "~/.claude-work"})
    );
}

#[test]
fn an_account_with_a_token_warns_and_is_skipped() {
    let s = resolve(
        Some(r#"{"accounts":{"claude":[{"name":"w","dir":"/w","token":"sk-x"}]}}"#),
        || None,
    );
    assert!(s.accounts.is_empty());
    assert_eq!(s.warnings.len(), 1, "{:?}", s.warnings);
    assert!(s.warnings[0].starts_with("accounts.claude[0]"));
}

#[test]
fn accounts_are_exported_and_imported_and_a_token_entry_is_never_written() {
    let exported = export_text(Some(WORK)).unwrap();
    let file = parse_object(&exported).unwrap();
    assert_eq!(
        Value::Object(file.clone()),
        serde_json::from_str::<Value>(WORK).unwrap(),
        "the export keeps the accounts as they are"
    );
    let (p, after) = plan(&Map::new(), &file, Mode::Replace, Scope::All);
    assert!(p.invalid.is_empty(), "{:?}", p.invalid);
    assert_eq!(
        Value::Object(after),
        serde_json::from_str::<Value>(WORK).unwrap()
    );

    let bad = parse_object(r#"{"accounts":{"claude":[{"name":"w","dir":"/w","token":"sk-x"}]}}"#)
        .unwrap();
    let (p, after) = plan(&Map::new(), &bad, Mode::Merge, Scope::All);
    assert_eq!(p.invalid.len(), 1, "{p:?}");
    assert!(!Value::Object(after).to_string().contains("sk-x"));
}
