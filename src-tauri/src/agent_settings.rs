//! Writers and commands of the `agents` settings the app changes (`agents.keepAwake`,
//! `agents.claude.classicRenderer`), of `deliver.enabled` and of `terminalPriority`; the loader is
//! `settings::resolve`.

use std::path::Path;

use poimen_core::terminal_priority::TerminalPriority;
use serde_json::Value;

use crate::home::Home;
use crate::settings::Settings;

/// The `agents` object of the config `root`; an invalid value warns and keeps the default.
pub(crate) fn resolve_agents(root: &Value, s: &mut Settings) {
    // Applied by the server; read here for the switch and the warning about an invalid value.
    let priority = poimen_core::terminal_priority::from_root(root, &mut s.warnings);
    s.low_terminal_priority = priority == TerminalPriority::Low;
    let Some(value) = root.get("agents") else {
        return;
    };
    let Some(agents) = value.as_object() else {
        s.warnings.push("agents must be an object".into());
        return;
    };
    s.silent_after = poimen_core::settings::resolve_silent_after(value, &mut s.warnings);
    if let Err(e) =
        poimen_core::settings::hibernate_after_minutes(&serde_json::json!({ "agents": value }))
    {
        s.warnings.push(e);
    }
    match poimen_core::keep_awake::keep_awake(&serde_json::json!({ "agents": value })) {
        Ok(on) => s.keep_awake = on,
        Err(e) => s.warnings.push(e),
    }
    let root = serde_json::json!({ "agents": value });
    match poimen_core::finished_worktree::enabled(&root) {
        Ok(on) => s.remove_finished_worktrees = on,
        Err(e) => {
            // The server takes an invalid value as off.
            s.remove_finished_worktrees = false;
            s.warnings.push(e);
        }
    }
    let Some(claude) = agents.get("claude") else {
        return;
    };
    let Some(claude) = claude.as_object() else {
        s.warnings.push("agents.claude must be an object".into());
        return;
    };
    match claude.get("classicRenderer") {
        None => {}
        Some(Value::Bool(b)) => s.claude_classic_renderer = *b,
        Some(_) => s
            .warnings
            .push("agents.claude.classicRenderer must be true or false".into()),
    }
}

/// `deliver.enabled`: absent and `null` are automatic (`None`); an invalid value warns and is
/// automatic too.
pub(crate) fn resolve_deliver(root: &Value, warnings: &mut Vec<String>) -> Option<bool> {
    let value = root.get("deliver")?;
    let Some(deliver) = value.as_object() else {
        warnings.push("deliver must be an object".into());
        return None;
    };
    match deliver.get("enabled") {
        None | Some(Value::Null) => None,
        Some(Value::Bool(on)) => Some(*on),
        Some(_) => {
            warnings.push("deliver.enabled must be true or false".into());
            None
        }
    }
}

/// Writes only `deliver.enabled` below `home`.
pub fn save_deliver_enabled(home: &Path, on: bool) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| {
        poimen_core::settings::set_path_text(text, &["deliver", "enabled"], &on.to_string())
    })
}

#[tauri::command]
pub fn set_deliver_enabled(home: Home, on: bool) -> Result<(), String> {
    let home = home.path()?;
    save_deliver_enabled(home, on)
}

/// `github.hosts`, `github.agentActions`, `github.leadingLabels` and `github.labelIcons`: invalid
/// entries and unknown harnesses warn and are skipped.
pub(crate) fn resolve_github(value: &Value, s: &mut Settings) {
    let Some(obj) = value.as_object() else {
        s.warnings.push("github must be an object".into());
        return;
    };
    if let Some(hosts) = obj.get("hosts") {
        s.github_hosts = poimen_core::github_hosts::parse(hosts, &mut s.warnings);
    }
    match obj.get("issueMirror") {
        None => {}
        Some(Value::Bool(on)) => s.github_issue_mirror = *on,
        Some(_) => s
            .warnings
            .push("github.issueMirror must be true or false".into()),
    }
    if let Some(actions) = obj.get("agentActions") {
        let at = "github.agentActions";
        let parsed = crate::agent_actions::parse(actions, at, &mut s.warnings);
        s.agent_actions =
            crate::agent_actions::check_harnesses(parsed, &s.harnesses, at, &mut s.warnings);
    }
    // Only checked here: `github_leading_labels` reads the list per repository.
    if let Some(list) = obj.get("leadingLabels") {
        let at = "github.leadingLabels";
        poimen_core::leading_labels::parse(list, at, &mut s.warnings);
    }
    if let Some(list) = obj.get("labelIcons") {
        poimen_core::label_icons::parse(list, "github.labelIcons", &mut s.warnings);
    }
}

/// Returns `text` with `github.issueMirror` set, touching nothing else.
pub fn set_github_issue_mirror_text(text: &str, on: bool) -> Result<String, String> {
    poimen_core::settings::set_path_text(text, &["github", "issueMirror"], &on.to_string())
}

/// Writes only `github.issueMirror`; the settings watcher emits the change.
pub fn save_github_issue_mirror(home: &Path, on: bool) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| set_github_issue_mirror_text(text, on))
}

#[tauri::command]
pub fn set_github_issue_mirror(home: Home, on: bool) -> Result<(), String> {
    let home = home.path()?;
    save_github_issue_mirror(home, on)
}

/// Writes only `agents.removeFinishedWorktrees` (#1556); the server reads it from the file itself.
pub fn save_remove_finished_worktrees(home: &Path, on: bool) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| {
        poimen_core::settings::set_path_text(
            text,
            &["agents", "removeFinishedWorktrees"],
            &on.to_string(),
        )
    })
}

#[tauri::command]
pub fn set_remove_finished_worktrees(home: Home, on: bool) -> Result<(), String> {
    let home = home.path()?;
    save_remove_finished_worktrees(home, on)
}

/// Returns `text` with `github.hosts` set to `hosts`, touching nothing else.
pub fn set_github_hosts_text(text: &str, hosts: &[String]) -> Result<String, String> {
    let list = serde_json::to_string(hosts).map_err(|e| e.to_string())?;
    poimen_core::settings::set_path_text(text, &["github", "hosts"], &list)
}

/// Writes only `github.hosts`; the settings watcher emits the change. A host name is lowercased,
/// an invalid one is refused.
#[tauri::command]
pub fn set_github_hosts(home: Home, hosts: Vec<String>) -> Result<(), String> {
    let mut warnings = Vec::new();
    let list = serde_json::json!(hosts);
    let hosts = poimen_core::github_hosts::parse(&list, &mut warnings);
    if let Some(w) = warnings.into_iter().next() {
        return Err(w);
    }
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| set_github_hosts_text(text, &hosts))
}

/// Returns `text` with `agents.keepAwake` set, touching nothing else.
pub fn set_keep_awake_text(text: &str, on: bool) -> Result<String, String> {
    poimen_core::settings::set_path_text(text, &["agents", "keepAwake"], &on.to_string())
}

/// Returns `text` with `agents.claude.classicRenderer` set, touching nothing else.
pub fn set_claude_classic_renderer_text(text: &str, on: bool) -> Result<String, String> {
    poimen_core::settings::set_path_text(
        text,
        &["agents", "claude", "classicRenderer"],
        &on.to_string(),
    )
}

/// Writes `agents.keepAwake` below `home`, like `save_theme`.
pub fn save_keep_awake(home: &Path, on: bool) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| set_keep_awake_text(text, on))
}

/// Writes `agents.claude.classicRenderer` below `home`, like `save_theme`.
pub fn save_claude_classic_renderer(home: &Path, on: bool) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| set_claude_classic_renderer_text(text, on))
}

/// Writes only `agents.claude.classicRenderer`; the settings watcher emits the change and applies
/// it to the backend for terminals created afterwards.
#[tauri::command]
pub fn set_claude_classic_renderer(home: Home, on: bool) -> Result<(), String> {
    let home = home.path()?;
    save_claude_classic_renderer(home, on)
}

/// Returns `text` with `sandbox.profile` and `sandbox.hosts` set, touching nothing else.
pub fn set_sandbox_text(text: &str, profile: &str, hosts: &[String]) -> Result<String, String> {
    use poimen_core::settings::set_path_text;
    let list = serde_json::to_string(hosts).map_err(|e| e.to_string())?;
    let name = serde_json::json!(profile).to_string();
    let text = set_path_text(text, &["sandbox", "profile"], &name)?;
    set_path_text(&text, &["sandbox", "hosts"], &list)
}

/// Writes only `sandbox` (ADR 0044); an unknown profile or an invalid host is refused.
#[tauri::command]
pub fn set_sandbox(home: Home, profile: String, hosts: Vec<String>) -> Result<(), String> {
    let home = home.path()?;
    save_sandbox(home, &profile, &hosts)
}

/// Writes only one entry of `triggers.workflowSandbox` (ADR 0044).
#[tauri::command]
pub fn set_workflow_sandbox(
    home: Home,
    root: String,
    path: String,
    profile: String,
) -> Result<(), String> {
    let home = home.path()?;
    save_workflow_sandbox(home, &root, &path, &profile)
}

/// Writes the profile of a triggered workflow below `home`.
pub fn save_workflow_sandbox(
    home: &Path,
    root: &str,
    path: &str,
    profile: &str,
) -> Result<(), String> {
    poimen_core::settings::save_with(home, |text| {
        poimen_core::schedules::set_workflow_sandbox_text(text, Some(home), root, path, profile)
    })
}

/// Writes `sandbox` below `home`, like `save_theme`.
pub fn save_sandbox(home: &Path, profile: &str, hosts: &[String]) -> Result<(), String> {
    let mut warnings = Vec::new();
    let config = serde_json::json!({"sandbox": {"profile": profile, "hosts": hosts}});
    let checked = poimen_core::sandbox_profile::parse(&config, &mut warnings);
    if let Some(warning) = warnings.into_iter().next() {
        return Err(warning);
    }
    poimen_core::settings::save_with(home, |text| {
        set_sandbox_text(text, checked.profile.name(), &checked.hosts)
    })
}

/// Returns `text` with `terminalHistory` set (#1196), touching nothing else.
pub fn set_terminal_history_text(
    text: &str,
    value: &poimen_core::terminal_history::TerminalHistory,
) -> Result<String, String> {
    use poimen_core::settings::set_path_text;
    let key = |name| ["terminalHistory", name];
    let text = set_path_text(text, &key("enabled"), &value.enabled.to_string())?;
    let text = set_path_text(
        &text,
        &key("perTerminalMiB"),
        &value.per_terminal_mib.to_string(),
    )?;
    set_path_text(&text, &key("totalMiB"), &value.total_mib.to_string())
}

/// Writes only `terminalHistory` (#1196); the server reads it from the file itself.
#[tauri::command]
pub fn set_terminal_history(
    home: Home,
    enabled: bool,
    per_terminal_mib: u64,
    total_mib: u64,
) -> Result<(), String> {
    let range = 1..=poimen_core::terminal_history::MAX_MIB;
    if !range.contains(&per_terminal_mib) || !range.contains(&total_mib) {
        return Err(format!(
            "the limits must be whole numbers of MiB from 1 to {}",
            poimen_core::terminal_history::MAX_MIB
        ));
    }
    let home = home.path()?;
    let value = poimen_core::terminal_history::TerminalHistory {
        enabled,
        per_terminal_mib,
        total_mib,
    };
    poimen_core::settings::save_with(home, |text| set_terminal_history_text(text, &value))
}

/// Writes only `agents.keepAwake` (#987); the server reads it from the file itself, the app's
/// hold for connected machines (#2399) is checked again at once.
#[tauri::command]
pub fn set_keep_awake(
    home: Home,
    awake: tauri::State<'_, std::sync::Arc<crate::remote_awake::RemoteAwake>>,
    on: bool,
) -> Result<(), String> {
    let home = home.path()?;
    save_keep_awake(home, on)?;
    awake.refresh();
    Ok(())
}

/// Returns `text` with `terminalPriority` set, touching nothing else.
pub fn set_terminal_priority_text(text: &str, low: bool) -> Result<String, String> {
    let value = if low { r#""low""# } else { r#""normal""# };
    poimen_core::settings::set_path_text(text, &["terminalPriority"], value)
}

/// Writes only `terminalPriority`; the server reads it from the file at each terminal start.
#[tauri::command]
pub fn set_terminal_priority(home: Home, low: bool) -> Result<(), String> {
    let home = home.path()?;
    poimen_core::settings::save_with(home, |text| set_terminal_priority_text(text, low))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;

    fn rows(json: &str) -> crate::settings::Settings {
        resolve(Some(json), || None)
    }

    const NO_HOME: &str = "the home directory is not known (HOME or USERPROFILE)";

    type Write = fn(Home) -> Result<(), String>;

    /// Every command that writes: its call, the key it writes (a JSON pointer) and the value.
    fn writes() -> Vec<(&'static str, Write, &'static str, Value)> {
        use serde_json::json;
        vec![
            (
                "set_deliver_enabled",
                |h| set_deliver_enabled(h, true),
                "/deliver/enabled",
                json!(true),
            ),
            (
                "set_github_issue_mirror",
                |h| set_github_issue_mirror(h, false),
                "/github/issueMirror",
                json!(false),
            ),
            (
                "set_remove_finished_worktrees",
                |h| set_remove_finished_worktrees(h, false),
                "/agents/removeFinishedWorktrees",
                json!(false),
            ),
            (
                "set_github_hosts",
                |h| set_github_hosts(h, vec!["GHE.example.com".into()]),
                "/github/hosts",
                json!(["ghe.example.com"]),
            ),
            (
                "set_claude_classic_renderer",
                |h| set_claude_classic_renderer(h, true),
                "/agents/claude/classicRenderer",
                json!(true),
            ),
            (
                "set_sandbox",
                |h| set_sandbox(h, "worktree".into(), vec![]),
                "/sandbox/profile",
                json!("worktree"),
            ),
            (
                "set_workflow_sandbox",
                |h| {
                    set_workflow_sandbox(
                        h,
                        "/repo".into(),
                        ".github/workflows/a.yml".into(),
                        "worktree".into(),
                    )
                },
                "/triggers/workflowSandbox",
                json!({"/repo": {".github/workflows/a.yml": "worktree"}}),
            ),
            (
                "set_terminal_history",
                |h| set_terminal_history(h, false, 4, 64),
                "/terminalHistory",
                json!({"enabled": false, "perTerminalMiB": 4, "totalMiB": 64}),
            ),
            (
                "set_terminal_priority",
                |h| set_terminal_priority(h, false),
                "/terminalPriority",
                json!("normal"),
            ),
        ]
    }

    #[test]
    fn each_command_writes_the_settings_of_the_given_home() {
        for (name, write, key, value) in writes() {
            let dir = tempfile::tempdir().unwrap();
            let home = Home::new(Some(dir.path().to_path_buf()));
            assert_eq!(write(home), Ok(()), "{name}");
            let path = poimen_core::settings::config_path(dir.path());
            let text = std::fs::read_to_string(path).unwrap();
            let written: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(written.pointer(key), Some(&value), "{name}");
        }
    }

    #[test]
    fn each_command_refuses_without_a_home_directory() {
        for (name, write, ..) in writes() {
            assert_eq!(write(Home::new(None)), Err(NO_HOME.into()), "{name}");
        }
    }

    #[test]
    fn keep_awake_defaults_off_warns_when_invalid_and_is_written_alone() {
        assert!(!resolve(None, || None).keep_awake);
        assert!(rows(r#"{"agents":{"keepAwake":true}}"#).keep_awake);
        let bad = rows(r#"{"agents":{"keepAwake":"yes"}}"#);
        assert!(!bad.keep_awake);
        assert_eq!(bad.warnings.len(), 1);
        let out = set_keep_awake_text("{\"theme\": \"dark\"}", true).unwrap();
        assert!(rows(&out).keep_awake);
        assert!(out.contains("\"theme\""));
    }

    #[test]
    fn github_agent_actions_resolve_with_warnings() {
        let d = rows("{}");
        assert!(d.agent_actions.is_empty());
        let s = rows(
            r#"{"harnesses":{"x":{"command":["x"]}},"github":{"agentActions":[
                {"id":"a","on":"issue","prompt":"do {nr}","harness":"x"},
                {"id":"b","on":"issue","prompt":"do","harness":"nope"},
                {"id":"c","on":"issue"}
            ]}}"#,
        );
        assert_eq!(s.agent_actions.len(), 1);
        assert_eq!(s.agent_actions[0].id, "a");
        assert_eq!(s.warnings.len(), 2, "{:?}", s.warnings);
        assert!(rows(r#"{"github":3}"#).warnings[0].starts_with("github must"));
    }

    #[test]
    fn github_issue_mirror_round_trips_through_export_and_import() {
        use crate::settings_transfer::{Mode, Scope, export_text, plan};
        let text = r#"{ "github": { "issueMirror": false } }"#;
        let exported: Value = serde_json::from_str(&export_text(Some(text)).unwrap()).unwrap();
        assert_eq!(exported["github"]["issueMirror"], false);
        let file = exported.as_object().unwrap();
        let (_, after) = plan(&serde_json::Map::new(), file, Mode::Merge, Scope::All);
        assert_eq!(after["github"]["issueMirror"], false);
    }

    #[test]
    fn github_issue_mirror_defaults_on_warns_when_invalid_and_is_written_alone() {
        assert!(resolve(None, || None).github_issue_mirror);
        assert!(!rows(r#"{"github":{"issueMirror":false}}"#).github_issue_mirror);
        let bad = rows(r#"{"github":{"issueMirror":"no"}}"#);
        assert!(bad.github_issue_mirror);
        assert_eq!(bad.warnings.len(), 1);
        let out = set_github_issue_mirror_text(r#"{"theme": "dark"}"#, false).unwrap();
        assert!(!rows(&out).github_issue_mirror);
        assert!(out.contains("\"theme\""));
        let back = set_github_issue_mirror_text(&out, true).unwrap();
        assert!(rows(&back).github_issue_mirror);
    }

    #[test]
    fn terminal_priority_defaults_low_and_is_written_alone() {
        assert!(resolve(None, || None).low_terminal_priority);
        assert!(!rows(r#"{"terminalPriority":"normal"}"#).low_terminal_priority);
        let out = set_terminal_priority_text(r#"{"theme": "dark"}"#, false).unwrap();
        assert!(!rows(&out).low_terminal_priority);
        assert!(out.contains("\"theme\""));
        let back = set_terminal_priority_text(&out, true).unwrap();
        assert!(rows(&back).low_terminal_priority);
    }

    #[test]
    fn removing_finished_worktrees_defaults_on_and_is_written_alone() {
        assert!(resolve(None, || None).remove_finished_worktrees);
        assert!(!rows(r#"{"agents":{"removeFinishedWorktrees":false}}"#).remove_finished_worktrees);
        let bad = rows(r#"{"agents":{"removeFinishedWorktrees":"no"}}"#);
        assert!(!bad.remove_finished_worktrees);
        assert_eq!(bad.warnings.len(), 1);
        let home = tempfile::tempdir().unwrap();
        save_remove_finished_worktrees(home.path(), false).unwrap();
        let path = poimen_core::settings::config_path(home.path());
        let text = std::fs::read_to_string(path).unwrap();
        assert!(!rows(&text).remove_finished_worktrees);
    }

    #[test]
    fn deliver_enabled_is_automatic_until_set_warns_when_invalid_and_is_written_alone() {
        assert_eq!(resolve(None, || None).deliver_enabled, None);
        assert_eq!(
            rows(r#"{"deliver":{"enabled":null}}"#).deliver_enabled,
            None
        );
        assert_eq!(
            rows(r#"{"deliver":{"enabled":true}}"#).deliver_enabled,
            Some(true)
        );
        for bad in [r#"{"deliver":{"enabled":"no"}}"#, r#"{"deliver":false}"#] {
            let s = rows(bad);
            assert_eq!((s.deliver_enabled, s.warnings.len()), (None, 1), "{bad}");
        }
        let home = tempfile::tempdir().unwrap();
        save_deliver_enabled(home.path(), false).unwrap();
        let path = poimen_core::settings::config_path(home.path());
        let text = std::fs::read_to_string(path).unwrap();
        assert_eq!(rows(&text).deliver_enabled, Some(false));
    }

    #[test]
    fn deliver_enabled_is_exported_and_imported_and_an_invalid_value_is_rejected() {
        use crate::settings_transfer::{Mode, Scope, export_text, parse_object, plan};
        let exported = export_text(Some(r#"{"deliver":{"enabled":false}}"#)).unwrap();
        let file = parse_object(&exported).unwrap();
        let (p, after) = plan(&Default::default(), &file, Mode::Merge, Scope::All);
        assert!(p.invalid.is_empty(), "{:?}", p.invalid);
        assert_eq!(after["deliver"], serde_json::json!({ "enabled": false }));
        let bad = parse_object(r#"{"deliver":{"enabled":"no"}}"#).unwrap();
        let (p, after) = plan(&Default::default(), &bad, Mode::Merge, Scope::All);
        assert_eq!(p.invalid.len(), 1);
        assert!(!after.contains_key("deliver"));
    }

    #[test]
    fn github_hosts_default_empty_warn_when_invalid_and_are_written_alone() {
        assert!(resolve(None, || None).github_hosts.is_empty());
        let s = rows(r#"{"github":{"hosts":["GHE.example.com","bad host"]}}"#);
        assert_eq!(s.github_hosts, ["ghe.example.com"]);
        assert_eq!(s.warnings.len(), 1);
        let out =
            set_github_hosts_text("{\"theme\": \"dark\"}", &["ghe.example.com".into()]).unwrap();
        let back = rows(&out);
        assert_eq!(back.github_hosts, ["ghe.example.com"]);
        assert_eq!(back.theme, "dark");
    }

    #[test]
    fn invalid_leading_labels_of_the_user_are_settings_warnings() {
        let ok = rows(r#"{"github":{"leadingLabels":[{"name":"story","tone":"primary"}]}}"#);
        assert!(ok.warnings.is_empty(), "{:?}", ok.warnings);
        let bad = rows(r#"{"github":{"leadingLabels":[{"tone":"primary"},{"name":"a"}]}}"#);
        assert_eq!(bad.warnings.len(), 1, "{:?}", bad.warnings);
        assert!(bad.warnings[0].starts_with("github.leadingLabels[0]"));
        assert_eq!(
            rows(r#"{"github":{"leadingLabels":"epic"}}"#)
                .warnings
                .len(),
            1
        );
    }

    #[test]
    fn github_hosts_are_imported_and_an_invalid_value_is_rejected() {
        use crate::settings_transfer::{Mode, Scope, plan};
        let obj = |v: serde_json::Value| v.as_object().unwrap().clone();
        let file = obj(serde_json::json!({ "github": { "hosts": ["ghe.example.com"] } }));
        let (p, after) = plan(&Default::default(), &file, Mode::Merge, Scope::All);
        assert!(p.invalid.is_empty(), "{:?}", p.invalid);
        assert_eq!(after["github"], file["github"]);
        let bad = obj(serde_json::json!({ "github": { "hosts": "ghe.example.com" } }));
        let (p, after) = plan(&Default::default(), &bad, Mode::Merge, Scope::All);
        assert_eq!(p.invalid.len(), 1);
        assert!(!after.contains_key("github"));
    }

    #[test]
    fn an_invalid_start_gate_threshold_is_a_settings_warning() {
        let s = rows(r#"{"limits":{"startGate":{"fiveHour":101,"sevenDay":90}}}"#);
        assert_eq!(
            s.warnings,
            ["limits.startGate.fiveHour must be a number from 1 to 100; using 80"]
        );
    }

    #[test]
    fn terminal_history_defaults_on_and_is_written_alone() {
        let d = rows("{}").terminal_history;
        assert_eq!((d.enabled, d.per_terminal_mib, d.total_mib), (true, 8, 256));
        let s = rows(r#"{"terminalHistory":{"enabled":false,"perTerminalMiB":4,"totalMiB":64}}"#);
        assert_eq!(
            (
                s.terminal_history.enabled,
                s.terminal_history.per_terminal_mib,
                s.terminal_history.total_mib
            ),
            (false, 4, 64)
        );
        assert_eq!(
            rows(r#"{"terminalHistory":{"totalMiB":0}}"#).warnings.len(),
            1
        );
        let out = set_terminal_history_text(
            "{\"theme\": \"dark\"}",
            &poimen_core::terminal_history::TerminalHistory {
                enabled: false,
                per_terminal_mib: 2,
                total_mib: 9,
            },
        )
        .unwrap();
        let back = resolve(Some(&out), || None);
        assert_eq!(back.theme, "dark");
        assert_eq!(
            (
                back.terminal_history.enabled,
                back.terminal_history.per_terminal_mib,
                back.terminal_history.total_mib
            ),
            (false, 2, 9)
        );
        assert!(back.warnings.is_empty(), "{:?}", back.warnings);
    }

    #[test]
    fn terminal_history_is_imported_and_an_invalid_field_is_rejected() {
        use crate::settings_transfer::{Mode, Scope, plan};
        let obj = |v: serde_json::Value| v.as_object().unwrap().clone();
        let file = obj(serde_json::json!({
            "terminalHistory": { "enabled": false, "perTerminalMiB": 4, "totalMiB": 64 }
        }));
        let (p, after) = plan(&Default::default(), &file, Mode::Merge, Scope::All);
        assert!(p.invalid.is_empty(), "{:?}", p.invalid);
        assert_eq!(p.added.len(), 1);
        assert_eq!(after["terminalHistory"], file["terminalHistory"]);
        let bad = obj(serde_json::json!({ "terminalHistory": { "perTerminalMiB": 0 } }));
        let (p, after) = plan(&Default::default(), &bad, Mode::Merge, Scope::All);
        assert_eq!(p.invalid.len(), 1);
        assert_eq!(p.invalid[0].path, "terminalHistory.perTerminalMiB");
        assert!(!after.contains_key("terminalHistory"));
    }

    #[test]
    fn an_allowed_host_is_still_allowed_after_the_settings_are_saved() {
        use poimen_core::sandbox_profile::settings_of_home;
        let home = tempfile::tempdir().unwrap();
        let home = home.path();
        poimen_core::settings::save_with(home, |_| Ok("{}".into())).unwrap();
        poimen_core::sandbox_hosts::add_user_host(home, "Git.Example.com.").unwrap();
        poimen_core::sandbox_hosts::add_user_host(home, "git.example.com:8443").unwrap();
        let shown = settings_of_home(Some(home)).hosts;
        save_sandbox(home, "worktree", &shown).unwrap();
        let saved = settings_of_home(Some(home)).hosts;
        assert_eq!(saved, ["git.example.com", "git.example.com:8443"]);
    }
}
