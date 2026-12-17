//! What poimen adds to a gh-aw workflow run locally (ADR 0038, #1888). The library
//! (`agent-scripts`) reads and maps the file; this module holds only the host's own rules: the
//! notices of a local run, why a run without an issue or a pull request does not start, and which
//! entries of `safe-outputs` a local run collects (#1889).

use poimen_protocol::{SafeOutputDeclared, SafeOutputKind};
use serde_json::Value;

/// Said of every local gh-aw run (ADR 0038, "What a local run does not reproduce").
pub const LOCAL_RUN: &str =
    "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows";

/// Said of a workflow with `safe-outputs` of a remote machine: its run gets no safe-output tools.
pub const SAFE_OUTPUTS_NOT_COLLECTED: &str = "safe-outputs: not collected yet; the run gets no safe-output tools and writes nothing to GitHub";

/// Said of a local workflow with `safe-outputs` (#1889).
pub const SAFE_OUTPUTS_COLLECTED: &str =
    "safe-outputs: collected as items of the run for review; nothing is written to GitHub";

/// Why a run of a workflow that reads the issue or pull request does not start.
pub const NEEDS_EVENT: &str = "reads ${{ github.* }} and runs only on an issue or pull request";

/// Keys of `safe-outputs` that configure the outputs and are no output of their own.
const SETTINGS: &[&str] = &[
    "allowed-domains",
    "allowed-github-references",
    "app",
    "env",
    "footer",
    "github-app",
    "github-token",
    "max-patch-size",
    "mentions",
    "messages",
    "runs-on",
    "staged",
    "threat-detection",
];

/// Where a gh-aw workflow runs, for its notices.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// On this machine: `poimen-server script-run` collects the safe outputs.
    Local,
    /// On a remote machine: no safe-output tools.
    Remote,
}

/// The `safe-outputs` of a workflow as a local run collects them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SafeOutputs {
    /// The outputs that get a tool, in the order of [`SafeOutputKind::ALL`].
    pub declared: Vec<SafeOutputDeclared>,
    /// The other outputs, by key (`jobs.<name>` for a custom job): no tool.
    pub unsupported: Vec<String>,
}

/// gh-aw's `max` when the workflow sets none.
fn default_max(kind: SafeOutputKind) -> u32 {
    match kind {
        SafeOutputKind::AddLabels => 3,
        _ => 1,
    }
}

/// A string or a list of strings.
fn strings(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|v| v.as_str().map(str::to_owned))
            .collect(),
        _ => Vec::new(),
    }
}

fn declared(kind: SafeOutputKind, entry: &Value) -> SafeOutputDeclared {
    let field = |key: &str| entry.get(key);
    let max = field("max")
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| default_max(kind));
    let target = field("target").and_then(|v| match v {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    });
    SafeOutputDeclared {
        kind,
        max,
        title_prefix: field("title-prefix")
            .and_then(Value::as_str)
            .map(str::to_owned),
        labels: strings(field("labels")),
        allowed: strings(field("allowed")),
        target,
    }
}

/// The `safe-outputs` value of a workflow (the library keeps it in `Script::extra`, as JSON here).
/// An entry of an output may be empty (`create-issue:`), which takes gh-aw's defaults.
pub fn safe_outputs(value: &Value) -> SafeOutputs {
    let Some(entries) = value.as_object() else {
        return SafeOutputs::default();
    };
    let declared = SafeOutputKind::ALL
        .into_iter()
        .filter_map(|kind| entries.get(kind.key()).map(|e| declared(kind, e)))
        .collect();
    let mut unsupported = Vec::new();
    for (key, entry) in entries {
        if key == "jobs" {
            let jobs = entry.as_object().into_iter().flat_map(|jobs| jobs.keys());
            unsupported.extend(jobs.map(|name| format!("jobs.{name}")));
        } else if !SETTINGS.contains(&key.as_str())
            && !SafeOutputKind::ALL.iter().any(|k| k.key() == key)
        {
            unsupported.push(key.clone());
        }
    }
    unsupported.sort();
    SafeOutputs {
        declared,
        unsupported,
    }
}

/// The notices poimen shows with a gh-aw workflow, after the library's warnings. `safe_outputs`
/// is the `safe-outputs` value of the workflow, when it has one.
pub fn notices(
    warnings: impl IntoIterator<Item = String>,
    safe_outputs: Option<&Value>,
    place: Place,
) -> Vec<String> {
    let mut out: Vec<String> = warnings.into_iter().collect();
    out.push(LOCAL_RUN.to_owned());
    match (safe_outputs, place) {
        (None, _) => {}
        (Some(_), Place::Remote) => out.push(SAFE_OUTPUTS_NOT_COLLECTED.to_owned()),
        (Some(value), Place::Local) => {
            out.push(SAFE_OUTPUTS_COLLECTED.to_owned());
            out.extend(self::safe_outputs(value).unsupported.iter().map(|key| {
                format!("safe-outputs: {key} is not supported locally; the run gets no tool for it")
            }));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn notices_follow_the_warnings_and_name_safe_outputs_only_when_declared() {
        let outputs = json!({"create-issue": null});
        let warned = notices(
            ["network: no firewall".to_owned()],
            Some(&outputs),
            Place::Remote,
        );
        assert_eq!(
            warned,
            vec![
                "network: no firewall".to_owned(),
                "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows".to_owned(),
                "safe-outputs: not collected yet; the run gets no safe-output tools and writes nothing to GitHub".to_owned(),
            ]
        );
        assert_eq!(notices([], None, Place::Local).len(), 1);
    }

    #[test]
    fn a_local_run_collects_and_names_each_output_it_gives_no_tool() {
        let outputs = json!({"create-issue": null, "update-issue": null, "staged": true});
        assert_eq!(
            notices([], Some(&outputs), Place::Local)[1..],
            [
                "safe-outputs: collected as items of the run for review; nothing is written to GitHub",
                "safe-outputs: update-issue is not supported locally; the run gets no tool for it",
            ]
        );
    }

    #[test]
    fn the_declared_outputs_keep_their_limits_and_take_gh_aw_defaults() {
        let found = safe_outputs(&json!({
            "add-labels": {"allowed": ["bug", "triage"]},
            "create-issue": {"title-prefix": "[ai] ", "labels": "automation", "max": 5},
            "add-comment": {"target": "*", "max": 0},
            "create-pull-request": {"labels": ["a", 1], "target": 7},
        }));
        assert_eq!(
            found.declared,
            vec![
                SafeOutputDeclared {
                    kind: SafeOutputKind::CreateIssue,
                    max: 5,
                    title_prefix: Some("[ai] ".into()),
                    labels: vec!["automation".into()],
                    allowed: vec![],
                    target: None,
                },
                SafeOutputDeclared {
                    kind: SafeOutputKind::AddComment,
                    max: 1,
                    title_prefix: None,
                    labels: vec![],
                    allowed: vec![],
                    target: Some("*".into()),
                },
                SafeOutputDeclared {
                    kind: SafeOutputKind::AddLabels,
                    max: 3,
                    title_prefix: None,
                    labels: vec![],
                    allowed: vec!["bug".into(), "triage".into()],
                    target: None,
                },
                SafeOutputDeclared {
                    kind: SafeOutputKind::CreatePullRequest,
                    max: 1,
                    title_prefix: None,
                    labels: vec!["a".into()],
                    allowed: vec![],
                    target: Some("7".into()),
                },
            ]
        );
        assert!(found.unsupported.is_empty());
    }

    #[test]
    fn other_outputs_and_custom_jobs_are_unsupported_and_settings_are_not_outputs() {
        let found = safe_outputs(&json!({
            "github-token": "${{ secrets.X }}",
            "threat-detection": false,
            "update-issue": {},
            "jobs": {"deploy": {}, "notify": {}},
            "add-comment": null,
        }));
        assert_eq!(
            found.declared.iter().map(|d| d.kind).collect::<Vec<_>>(),
            [SafeOutputKind::AddComment]
        );
        assert_eq!(
            found.unsupported,
            ["jobs.deploy", "jobs.notify", "update-issue"]
        );
        assert_eq!(safe_outputs(&json!("create-issue")), SafeOutputs::default());
    }
}
