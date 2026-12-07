//! GitHub triggers of a bot's script (#1842, ADR 0036 "Triggers"): `{github: "owner/repo", event:
//! "ci_failed"}` and `{github: "owner/repo", event: "issue_labeled", label: "<name>"}` in the
//! `triggers` of an agent script. Only read and shown: nothing fires yet.

use std::path::Path;

use serde_json::Value;

/// Why the GitHub trigger of a script in a repository without `SOUL.md` does not run.
pub const BOTS_ONLY: &str = "GitHub triggers are for bots only";
/// Why the GitHub trigger of a bot does not run.
pub const NOT_YET: &str = "GitHub triggers do not run in this version";
/// Why the GitHub trigger of a script on a remote machine does not run: bots are local.
pub const LOCAL_ONLY: &str = "GitHub triggers do not run for a script on another machine";
/// How [`list_text`] starts; `scripts.list` carries it as the text of a GitHub trigger.
pub const LIST_PREFIX: &str = "github ";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GithubEvent {
    /// A workflow run failed.
    CiFailed,
    /// The label was added to an issue.
    IssueLabeled { label: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubTrigger {
    /// `owner/repo`.
    pub repo: String,
    pub event: GithubEvent,
}

impl GithubTrigger {
    /// The trigger in words, as the trust dialog and the lists show it.
    pub fn text(&self) -> String {
        let repo = &self.repo;
        match &self.event {
            GithubEvent::CiFailed => format!("when a workflow run of {repo} fails"),
            GithubEvent::IssueLabeled { label } => {
                format!("when a label {label} is added to an issue of {repo}")
            }
        }
    }
}

/// The GitHub trigger `value`, item `i` of `triggers`; `None` for one that is not a GitHub trigger
/// (neither `github` nor `event`). The error names `triggers[i]`.
pub fn parse(i: usize, value: &Value) -> Option<Result<GithubTrigger, String>> {
    if value.get("github").is_none() && value.get("event").is_none() {
        return None;
    }
    Some(read(value).map_err(|e| format!("triggers[{i}]: {e}")))
}

fn read(value: &Value) -> Result<GithubTrigger, String> {
    if value.get("schedule").is_some() || value.get("timezone").is_some() {
        return Err("a trigger has either schedule and timezone or github and event".into());
    }
    let text = |key: &str| value.get(key).and_then(Value::as_str).map(str::trim);
    let repo = text("github")
        .filter(|r| is_repo(r))
        .ok_or("github must be \"owner/repo\"")?;
    let event = match text("event") {
        Some("ci_failed") if value.get("label").is_some() => {
            return Err("label is only for the event issue_labeled".into());
        }
        Some("ci_failed") => GithubEvent::CiFailed,
        Some("issue_labeled") => {
            // A control character could hide what the consent names.
            let label = text("label")
                .filter(|l| !l.is_empty() && !l.contains(char::is_control))
                .ok_or("label must be a non-empty string")?;
            GithubEvent::IssueLabeled {
                label: label.to_owned(),
            }
        }
        Some(other) => {
            return Err(format!(
                "unknown event {other:?}; it is ci_failed or issue_labeled"
            ));
        }
        None => return Err("event must be ci_failed or issue_labeled".into()),
    };
    Ok(GithubTrigger {
        repo: repo.to_owned(),
        event,
    })
}

fn is_repo(text: &str) -> bool {
    let name = |s: &str, more: &str| {
        !s.is_empty()
            && s.chars()
                .all(|c| c.is_ascii_alphanumeric() || more.contains(c))
    };
    text.split_once('/').is_some_and(|(owner, repo)| {
        name(owner, "-_")
            && !owner.starts_with('-')
            && name(repo, "-_.")
            && repo != "."
            && repo != ".."
    })
}

/// The text of a GitHub trigger in a list of scripts; `None` for one that is not a GitHub trigger.
pub fn list_text(value: &Value) -> Option<String> {
    parse(0, value).map(|t| match t {
        Ok(t) => format!("{LIST_PREFIX}{}", t.text()),
        Err(_) => "unknown trigger".to_owned(),
    })
}

/// The repository `root` is the home of a bot (ADR 0036).
pub fn is_bot_home(root: &Path) -> bool {
    root.join("SOUL.md").is_file()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn both_shapes_are_read_and_said_in_words() {
        let text = |v: Value| parse(0, &v).unwrap().unwrap().text();
        assert_eq!(
            text(json!({"github": "o/r.js", "event": "ci_failed"})),
            "when a workflow run of o/r.js fails"
        );
        let labeled = json!({"github": "owner/repo", "event": "issue_labeled", "label": "bot"});
        assert_eq!(
            parse(0, &labeled),
            Some(Ok(GithubTrigger {
                repo: "owner/repo".into(),
                event: GithubEvent::IssueLabeled {
                    label: "bot".into()
                },
            }))
        );
        assert_eq!(
            text(labeled),
            "when a label bot is added to an issue of owner/repo"
        );
        assert_eq!(
            parse(0, &json!({"schedule": "0 9 * * *", "timezone": "UTC"})),
            None
        );
    }

    #[test]
    fn a_wrong_github_trigger_is_an_error_that_names_the_trigger() {
        let err = |v: Value| parse(2, &v).unwrap().unwrap_err();
        assert_eq!(
            err(json!({"github": "o/r", "event": "push"})),
            "triggers[2]: unknown event \"push\"; it is ci_failed or issue_labeled"
        );
        assert_eq!(
            err(json!({"github": "o/r"})),
            "triggers[2]: event must be ci_failed or issue_labeled"
        );
        for repo in [
            json!(null),
            json!(""),
            json!("o"),
            json!("o/"),
            json!("/r"),
            json!("o/r/x"),
            json!("o/.."),
            json!("-o/r"),
            json!("o r/x"),
            json!(3),
        ] {
            assert_eq!(
                err(json!({"github": repo, "event": "ci_failed"})),
                "triggers[2]: github must be \"owner/repo\"",
                "{repo}"
            );
        }
        assert_eq!(
            err(json!({"event": "ci_failed"})),
            "triggers[2]: github must be \"owner/repo\""
        );
        for label in [json!(null), json!(" "), json!(1), json!("a\nb")] {
            assert_eq!(
                err(json!({"github": "o/r", "event": "issue_labeled", "label": label})),
                "triggers[2]: label must be a non-empty string"
            );
        }
        assert_eq!(
            err(json!({"github": "o/r", "event": "issue_labeled"})),
            "triggers[2]: label must be a non-empty string"
        );
        assert_eq!(
            err(json!({"github": "o/r", "event": "ci_failed", "label": "bot"})),
            "triggers[2]: label is only for the event issue_labeled"
        );
        assert_eq!(
            err(
                json!({"github": "o/r", "event": "ci_failed", "schedule": "0 9 * * *", "timezone": "UTC"})
            ),
            "triggers[2]: a trigger has either schedule and timezone or github and event"
        );
    }
}
