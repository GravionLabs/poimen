//! The `runs` settings: `needsYouLabels` (the issue labels the Runs view shows as "needs you") and
//! `cloudPollSeconds` (how often the gh-aw cloud runs are read), and the `runners`; the loader is
//! `settings::resolve`.

use serde::Serialize;
use serde_json::Value;

#[path = "settings_runners.rs"]
mod runners;
pub use runners::{Runner, TargetKind};

/// The `runs` settings, flattened into the resolved settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunsSettings {
    /// `runs.needsYouLabels`: issue labels the Runs view shows as "needs you".
    pub needs_you_labels: Vec<String>,
    /// `runs.cloudPollSeconds`: how often the gh-aw cloud runs are read.
    pub cloud_poll_seconds: u64,
    /// `runners`: the programs the deliver dialog can start; none without the setting.
    pub runners: Vec<Runner>,
}

impl Default for RunsSettings {
    fn default() -> Self {
        Self {
            needs_you_labels: default_labels(),
            cloud_poll_seconds: DEFAULT_CLOUD_POLL_SECONDS,
            runners: Vec::new(),
        }
    }
}

pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> RunsSettings {
    RunsSettings {
        needs_you_labels: labels_from_root(root, warnings),
        cloud_poll_seconds: cloud_poll_from_root(root, warnings),
        runners: runners::from_root(root, warnings),
    }
}

/// The labels that ask for the user when the setting is absent or invalid.
pub fn default_labels() -> Vec<String> {
    vec!["needs-decision".to_owned()]
}

/// How often the cloud runs are read when the setting is absent or invalid.
pub const DEFAULT_CLOUD_POLL_SECONDS: u64 = 60;
/// Faster polling would use up the GitHub rate limit the other views share.
pub const MIN_CLOUD_POLL_SECONDS: u64 = 30;

/// Reads `runs.cloudPollSeconds`: whole seconds, at least [`MIN_CLOUD_POLL_SECONDS`].
fn cloud_poll_from_root(root: &Value, warnings: &mut Vec<String>) -> u64 {
    let Some(value) = root.get("runs").and_then(|r| r.get("cloudPollSeconds")) else {
        return DEFAULT_CLOUD_POLL_SECONDS;
    };
    match value.as_u64() {
        Some(n) if n >= MIN_CLOUD_POLL_SECONDS => n,
        Some(_) => {
            warnings.push("runs.cloudPollSeconds is at least 30; using 30".into());
            MIN_CLOUD_POLL_SECONDS
        }
        None => {
            warnings.push("runs.cloudPollSeconds must be a number of seconds; using 60".into());
            DEFAULT_CLOUD_POLL_SECONDS
        }
    }
}

/// Returns `text` with `runs.cloudPollSeconds` set, raised to the minimum.
pub fn set_cloud_poll_text(text: &str, seconds: u64) -> Result<String, String> {
    let value = seconds.max(MIN_CLOUD_POLL_SECONDS).to_string();
    poimen_core::settings::set_path_text(text, &["runs", "cloudPollSeconds"], &value)
}

/// Reads `runs.needsYouLabels` of the settings `root`: a list of non-empty labels (empty means
/// none); anything else warns and keeps the default.
fn labels_from_root(root: &Value, warnings: &mut Vec<String>) -> Vec<String> {
    let Some(value) = root.get("runs") else {
        return default_labels();
    };
    let Some(object) = value.as_object() else {
        warnings.push("runs must be an object".into());
        return default_labels();
    };
    let Some(value) = object.get("needsYouLabels") else {
        return default_labels();
    };
    let labels: Option<Vec<String>> = value.as_array().and_then(|items| {
        items
            .iter()
            .map(|v| v.as_str().map(str::trim).filter(|l| !l.is_empty()))
            .map(|l| l.map(str::to_owned))
            .collect()
    });
    labels.unwrap_or_else(|| {
        warnings.push("runs.needsYouLabels must be a list of labels; using the default".into());
        default_labels()
    })
}

/// Returns `text` with `runs.needsYouLabels` set to `labels` (trimmed, without duplicates and
/// empty entries), touching nothing else.
pub fn set_text(text: &str, labels: &[String]) -> Result<String, String> {
    let mut clean: Vec<&str> = Vec::new();
    for label in labels.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if !clean.contains(&label) {
            clean.push(label);
        }
    }
    let value = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
    poimen_core::settings::set_path_text(text, &["runs", "needsYouLabels"], &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;
    use serde_json::json;

    fn read(root: Value) -> (Vec<String>, usize) {
        let mut warnings = Vec::new();
        let labels = labels_from_root(&root, &mut warnings);
        (labels, warnings.len())
    }

    #[test]
    fn the_default_is_needs_decision_alone() {
        let expected = ["needs-decision"];
        assert_eq!(read(json!({})), (expected.map(String::from).to_vec(), 0));
        assert_eq!(read(json!({ "runs": {} })).0, expected);
    }

    #[test]
    fn a_list_replaces_the_default_and_an_empty_one_means_none() {
        let set = json!({ "runs": { "needsYouLabels": [" ask ", "review"] } });
        assert_eq!(read(set), (vec!["ask".to_owned(), "review".to_owned()], 0));
        assert_eq!(
            read(json!({ "runs": { "needsYouLabels": [] } })),
            (vec![], 0)
        );
    }

    #[test]
    fn an_invalid_value_warns_and_keeps_the_default() {
        for bad in [
            json!({ "runs": { "needsYouLabels": "ask" } }),
            json!({ "runs": { "needsYouLabels": [1] } }),
            json!({ "runs": { "needsYouLabels": [""] } }),
            json!({ "runs": "x" }),
        ] {
            assert_eq!(read(bad.clone()), (default_labels(), 1), "{bad}");
        }
    }

    #[test]
    fn set_text_writes_only_the_key_and_the_loader_reads_it_back() {
        let out = set_text(
            "{\"theme\": \"dark\"}",
            &["ask".into(), " ask ".into(), "".into(), "review".into()],
        )
        .unwrap();
        let back = resolve(Some(&out), || None);
        assert_eq!(back.theme, "dark");
        assert_eq!(back.runs.needs_you_labels, ["ask", "review"]);
        assert!(set_text("[]", &[]).is_err());
    }

    #[test]
    fn the_cloud_poll_interval_defaults_to_a_minute_and_has_a_minimum() {
        let read = |root: Value| {
            let mut warnings = Vec::new();
            let seconds = cloud_poll_from_root(&root, &mut warnings);
            (seconds, warnings.len())
        };
        assert_eq!(read(json!({})), (60, 0));
        assert_eq!(read(json!({ "runs": { "cloudPollSeconds": 90 } })), (90, 0));
        assert_eq!(read(json!({ "runs": { "cloudPollSeconds": 30 } })), (30, 0));
        assert_eq!(read(json!({ "runs": { "cloudPollSeconds": 5 } })), (30, 1));
        assert_eq!(
            read(json!({ "runs": { "cloudPollSeconds": "60" } })),
            (60, 1)
        );

        let out = set_cloud_poll_text("{}", 1).unwrap();
        assert_eq!(resolve(Some(&out), || None).runs.cloud_poll_seconds, 30);
    }
}
