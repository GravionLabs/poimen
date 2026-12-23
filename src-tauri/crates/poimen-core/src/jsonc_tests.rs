use std::path::Path;

use super::*;

#[test]
fn line_and_block_comments_are_blanked() {
    let text = "// head\n{\n  /* a */ /* b */ \"theme\": \"dark\", // c\n  \"n\": [1/* d\ne */]\n}\n// tail";
    let value: Value = from_str(text).unwrap();
    assert_eq!(value, serde_json::json!({"theme": "dark", "n": [1]}));
}

#[test]
fn a_string_keeps_what_looks_like_a_comment() {
    let text = r#"{"url": "https://x.example/*a*/", "q": "\"// b"}"#;
    assert!(matches!(without_comments(text), Cow::Borrowed(t) if t == text));
    let value: Value = from_str(text).unwrap();
    assert_eq!(value["url"], "https://x.example/*a*/");
    assert_eq!(value["q"], "\"// b");
}

#[test]
fn positions_and_line_breaks_stay() {
    let text = "{ /* ü\r\n */ \"a\": 1 }";
    let blanked = without_comments(text);
    assert_eq!(blanked.len(), text.len());
    assert_eq!(blanked, "{      \r\n    \"a\": 1 }");
}

#[test]
fn an_invalid_file_is_reported_at_its_line_and_column() {
    let commented = "{\n  /* one\n     two */ \"a\": 1, // c\n  /* d */ nope\n}";
    let e = from_str::<Value>(commented).unwrap_err();
    assert_eq!((e.line(), e.column()), (4, 11), "{e}");
    // A comment does not join two values into one.
    assert!(from_str::<Value>("[1/**/2]").is_err());
    // Trailing commas stay errors.
    assert!(from_str::<Value>("{\"a\": 1, // c\n}").is_err());
}

#[test]
fn an_unterminated_comment_is_an_error() {
    let e = from_str::<Value>("{\"a\": 1}\n /* open").unwrap_err();
    assert_eq!((e.line(), e.column()), (2, 2), "{e}");
}

#[test]
fn a_leading_value_may_hold_comments() {
    let value = leading_value("{ // a\n \"x\": [/* b */ 1] }, \"next\": nope").unwrap();
    assert_eq!(value, serde_json::json!({"x": [1]}));
    assert_eq!(leading_value("nope"), None);
}

/// A `config.json` with a comment before and inside every value a reader takes.
const COMMENTED: &str = r#"// mine
{
  "trustedProjects": { /* t */ "/r": "h" // t
  },
  "trustedScripts": { "/r": { /* s */ "a.sh": { "sha256": "s" } } },
  "sandbox": { "default": /* d */ "offline", "hosts": [ // h
    "git.corp.example" ] },
  "harnesses": { /* h */ "mine": { "command": ["mine"] } },
  "layouts": [ /* l */ { "name": "solo", "tabs": [{ "panes": [{ "name": "a" }] }] } ],
  "schedules": [ // s
  ],
  "limits": { "budgets": [ /* b */ { "provider": "anthropic", "amount": 5, "period": "day" } ] },
  "relay": { "url": "https://relay.example" } /* end */
}"#;

fn commented_home() -> crate::test_dir::TestDir {
    let home = crate::test_dir::TestDir::new("jsonc");
    let path = crate::settings::config_path(&home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, COMMENTED).unwrap();
    home
}

#[test]
fn the_readers_of_a_commented_file_read_it() {
    let dir = commented_home();
    let home: &std::path::Path = &dir;
    assert_eq!(crate::settings::trusted_projects(home)["/r"], "h");
    assert_eq!(
        crate::settings::trusted_projects_text(COMMENTED).unwrap()["/r"],
        "h"
    );
    assert_eq!(
        crate::script_trust::trusted_scripts(home)["/r"]["a.sh"].sha256,
        "s"
    );
    let spaces = crate::space_layout::UserSpaces::load(home);
    assert_eq!(spaces.warnings, Vec::<String>::new());
    assert!(spaces.harnesses.iter().any(|h| h.id == "mine"));
    assert!(spaces.layout_named("solo").is_some());
    assert_eq!(crate::budgets::budgets_in(home).unwrap().len(), 1);
    assert_eq!(
        crate::sandbox_profile::settings_of_home(Some(home)),
        crate::sandbox_profile::parse(&from_str(COMMENTED).unwrap(), &mut Vec::new())
    );
    let schedules = crate::schedules::set_paused_text(COMMENTED, true).unwrap();
    assert!(from_str::<Value>(&schedules).is_ok(), "{schedules}");
}

#[test]
fn a_writer_that_reads_a_commented_file_keeps_its_comments() {
    let dir = commented_home();
    let path = crate::settings::config_path(&dir);
    crate::sandbox_hosts::add_user_host(&dir, "b.corp.example").unwrap();
    let text = std::fs::read_to_string(path).unwrap();
    assert!(text.starts_with("// mine\n"), "{text}");
    let root: Value = from_str(&text).unwrap();
    assert_eq!(
        root["sandbox"]["hosts"],
        serde_json::json!(["git.corp.example", "b.corp.example"])
    );
}

/// The sources that read the user `config.json`, below `src-tauri`. A new reader goes here.
const READERS: &[&str] = &[
    "crates/poimen-core/src/accounts.rs",
    "crates/poimen-core/src/board_lanes.rs",
    "crates/poimen-core/src/budgets.rs",
    "crates/poimen-core/src/finished_worktree.rs",
    "crates/poimen-core/src/github_hosts.rs",
    "crates/poimen-core/src/label_icons.rs",
    "crates/poimen-core/src/leading_labels.rs",
    "crates/poimen-core/src/limit_gate.rs",
    "crates/poimen-core/src/multi_task.rs",
    "crates/poimen-core/src/repos.rs",
    "crates/poimen-core/src/sandbox_hosts.rs",
    "crates/poimen-core/src/sandbox_profile.rs",
    "crates/poimen-core/src/schedules.rs",
    "crates/poimen-core/src/script_trust.rs",
    "crates/poimen-core/src/settings.rs",
    "crates/poimen-core/src/source_roots.rs",
    "crates/poimen-core/src/space_layout.rs",
    "crates/poimen-core/src/tasks.rs",
    "crates/poimen-core/src/terminal_history.rs",
    "crates/poimen-core/src/terminal_priority.rs",
    "crates/poimen-core/src/worktree_rule.rs",
    "crates/poimen-client/src/agent/session.rs",
    "crates/poimen-console/src/devices.rs",
    "crates/poimen-console/src/remote.rs",
    "crates/poimen-console/src/mcp/limits.rs",
    "crates/poimen-console/src/mcp/skills.rs",
    "crates/poimen-console/src/tui/actions.rs",
    "crates/poimen-console/src/tui/config.rs",
    "crates/poimen-server/src/awake.rs",
    "crates/poimen-server/src/hibernate.rs",
    "crates/poimen-server/src/notify.rs",
    "crates/poimen-server/src/relay_client.rs",
    "crates/poimen-server/src/scheduler.rs",
    "crates/poimen-server/src/settings_reread.rs",
    "crates/poimen-server/src/worktree_requests.rs",
    "src/accounts.rs",
    "src/devices.rs",
    "src/editor.rs",
    "src/machines.rs",
    "src/notify_settings.rs",
    "src/sandbox_sources.rs",
    "src/scripts.rs",
    "src/settings.rs",
    "src/settings_legacy.rs",
    "src/settings_transfer.rs",
];

/// Parses of something else than the user `config.json` in a reader.
const OTHER_TEXTS: &[&str] = &["serde_json::from_str(DEFAULTS)"];

#[test]
fn no_reader_parses_the_config_text_itself() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    for file in READERS {
        let text =
            std::fs::read_to_string(root.join(file)).unwrap_or_else(|e| panic!("{file}: {e}"));
        // Tests at the end of a file read what they like.
        let code = text.split("\nmod tests {").next().unwrap_or_default();
        for (n, line) in code.lines().enumerate() {
            let parses = [
                "serde_json::from_str",
                "serde_json::from_slice",
                "serde_json::from_reader",
                "serde_json::Deserializer",
            ]
            .iter()
            .any(|p| line.contains(p));
            if parses && !OTHER_TEXTS.iter().any(|o| line.contains(o)) {
                found.push(format!("{file}:{}: {}", n + 1, line.trim()));
            }
        }
    }
    assert!(
        found.is_empty(),
        "use `jsonc` instead:\n{}",
        found.join("\n")
    );
}
