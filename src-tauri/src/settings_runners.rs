//! The `runners` setting: the user's programs that work through issues or a milestone, which the
//! deliver dialog offers. Read from the user's `config.json` only: a runner is a command poimen
//! starts, so a repository must not bring one (`poimen_core::project::parse` warns about it).

use std::collections::HashSet;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// What a runner can be started for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TargetKind {
    Issues,
    Milestone,
}

/// One entry of `runners`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Runner {
    /// Unique; the webview names a runner by it and never sends a command.
    pub name: String,
    /// The program (a name on the `PATH` or an absolute path) and its first arguments.
    pub command: Vec<String>,
    pub targets: Vec<TargetKind>,
    /// The arguments that keep the runner watching; empty when it cannot.
    pub watch_args: Vec<String>,
    /// What the dialog adds when the program is missing.
    pub missing_hint: Option<String>,
}

pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> Vec<Runner> {
    let Some(value) = root.get("runners") else {
        return Vec::new();
    };
    let Some(items) = value.as_array() else {
        warnings.push("runners must be a list; ignored".into());
        return Vec::new();
    };
    let mut names = HashSet::new();
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        match runner(item, &mut names) {
            Ok(runner) => out.push(runner),
            Err(why) => warnings.push(format!("runners[{i}]: {why}; ignored")),
        }
    }
    out
}

fn runner(raw: &Value, names: &mut HashSet<String>) -> Result<Runner, String> {
    let name = poimen_core::project::entry_name(raw, names)?;
    if name.chars().any(char::is_control) {
        return Err("\"name\" has a control character".into());
    }
    let command = words(raw.get("command"), "command")?;
    let program = command
        .first()
        .ok_or("\"command\" must name a program".to_owned())?;
    // A relative path would run whatever the repository has there.
    if program.contains(['/', '\\']) && !Path::new(program).is_absolute() {
        return Err(format!(
            "the program {program:?} must be a name on the PATH or an absolute path"
        ));
    }
    let targets = raw
        .get("targets")
        .and_then(|v| Vec::<TargetKind>::deserialize(v).ok())
        .filter(|t| !t.is_empty())
        .ok_or("\"targets\" must list \"issues\", \"milestone\" or both")?;
    let watch_args = match raw.get("watchArgs") {
        None => Vec::new(),
        given => words(given, "watchArgs")?,
    };
    let missing_hint = match raw.get("missingHint") {
        None => None,
        Some(Value::String(hint)) => Some(hint.trim().to_owned()).filter(|h| !h.is_empty()),
        Some(_) => return Err("\"missingHint\" must be a string".into()),
    };
    Ok(Runner {
        name,
        command,
        targets,
        watch_args,
        missing_hint,
    })
}

/// A list of arguments, none of them empty or with a control character (a line break would submit
/// the typed line early).
fn words(value: Option<&Value>, key: &str) -> Result<Vec<String>, String> {
    let list = value
        .and_then(|v| Vec::<String>::deserialize(v).ok())
        .ok_or_else(|| format!("\"{key}\" must be a list of arguments"))?;
    if list
        .iter()
        .any(|w| w.trim().is_empty() || w.chars().any(char::is_control))
    {
        return Err(format!(
            "\"{key}\" has an empty argument or a control character"
        ));
    }
    Ok(list)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;
    use serde_json::json;

    fn read(runners: Value) -> (Vec<Runner>, Vec<String>) {
        let loaded = resolve(Some(&json!({ "runners": runners }).to_string()), || None);
        (loaded.runs.runners, loaded.warnings)
    }

    #[test]
    fn without_the_setting_there_is_no_runner() {
        let loaded = resolve(Some("{}"), || None);
        assert_eq!((loaded.runs.runners, loaded.warnings), (vec![], vec![]));
    }

    #[test]
    fn a_full_entry_is_read() {
        let (runners, warnings) = read(json!([{
            "name": " loop ",
            "command": ["my-loop", "--yes please"],
            "targets": ["milestone", "issues"],
            "watchArgs": ["--watch"],
            "missingHint": "Install it first."
        }]));
        assert_eq!(warnings, Vec::<String>::new());
        assert_eq!(
            runners,
            [Runner {
                name: "loop".into(),
                command: vec!["my-loop".into(), "--yes please".into()],
                targets: vec![TargetKind::Milestone, TargetKind::Issues],
                watch_args: vec!["--watch".into()],
                missing_hint: Some("Install it first.".into()),
            }]
        );
    }

    #[test]
    fn the_watch_arguments_and_the_hint_are_optional() {
        let (runners, warnings) =
            read(json!([{ "name": "a", "command": ["a"], "targets": ["issues"] }]));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert!(runners[0].watch_args.is_empty());
        assert_eq!(runners[0].missing_hint, None);
    }

    #[test]
    fn an_invalid_entry_warns_and_the_others_stay() {
        let ok = json!({ "name": "ok", "command": ["ok"], "targets": ["issues"] });
        let with = |key: &str, value: Value| {
            let mut entry = json!({ "name": "bad", "command": ["bad"], "targets": ["issues"] });
            entry[key] = value;
            entry
        };
        for bad in [
            json!("bad"),
            with("name", json!(" ")),
            with("name", json!("ok")),
            with("name", json!("a\nb")),
            with("command", json!("bad --flag")),
            with("command", json!([])),
            with("command", json!([""])),
            with("command", json!(["bad", 1])),
            with("command", json!(["bad", "a\nb"])),
            with("command", json!(["./scripts/run"])),
            with("command", json!(["scripts/run"])),
            with("targets", Value::Null),
            with("targets", json!([])),
            with("targets", json!(["everything"])),
            with("watchArgs", json!("--watch")),
            with("watchArgs", json!(["\u{1b}"])),
            with("missingHint", json!(1)),
        ] {
            let (runners, warnings) = read(json!([ok, bad]));
            let names: Vec<_> = runners.iter().map(|r| r.name.as_str()).collect();
            assert_eq!(names, ["ok"], "{bad}");
            assert_eq!(warnings.len(), 1, "{bad}: {warnings:?}");
            assert!(warnings[0].starts_with("runners[1]: "), "{warnings:?}");
        }
        let (runners, warnings) = read(json!({ "name": "ok" }));
        assert_eq!((runners.len(), warnings.len()), (0, 1));
    }

    #[test]
    fn it_is_sent_to_the_frontend_in_the_spelling_of_the_file() {
        let entry = json!({
            "name": "a",
            "command": ["a"],
            "targets": ["issues"],
            "watchArgs": ["-w"],
            "missingHint": "h"
        });
        let sent = serde_json::to_value(resolve(
            Some(&json!({ "runners": [entry] }).to_string()),
            || None,
        ))
        .unwrap();
        assert_eq!(sent["runners"], json!([entry]));
    }
}
