//! `scripts.list` and `scripts.read` (#1097, ADR 0019 "poimen as a host"): the project scripts of
//! a repository of the server's spaces, read on the server's machine with the `agent-scripts`
//! library, and the event `scripts.changed`. Only a root of one of the server's spaces is read,
//! and only files in its `.agents/scripts/` and its gh-aw workflows of `.github/workflows/`
//! (ADR 0038).

use serde::{Deserialize, Serialize};

/// Params of `scripts.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptsList {
    /// A directory of one of the server's spaces, or its repository root; the answer names the
    /// root it stands for.
    pub root: String,
}

/// One declared input of a script.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptInputInfo {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    #[serde(default)]
    pub required: bool,
}

/// One script file of `.agents/scripts/` or gh-aw workflow of `.github/workflows/`, valid or not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptInfo {
    /// Relative to the root, `/` separated: `.agents/scripts/<file>.md` or
    /// `.github/workflows/<file>.md`.
    pub path: String,
    pub file_name: String,
    /// Of an invalid file the name the library counts it under.
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub harness: Option<String>,
    /// One text per trigger: `schedule <cron> (<time zone>)`, or `github <words>` (#1842).
    #[serde(default)]
    pub triggers: Vec<String>,
    /// SHA-256 of the content the entry was read from (hex); empty when it cannot be read.
    pub sha256: String,
    /// Why the script is invalid (`key: reason`); empty for a valid one.
    #[serde(default)]
    pub errors: Vec<String>,
    #[serde(default)]
    pub inputs: Vec<ScriptInputInfo>,
    /// The prompt uses `{file}`.
    #[serde(default)]
    pub uses_file: bool,
    /// The prompt uses `{selection}`.
    #[serde(default)]
    pub uses_selection: bool,
    /// A gh-aw workflow of `.github/workflows/` (ADR 0038); absent from an older server.
    #[serde(default)]
    pub gh_aw: bool,
    /// What the run of a gh-aw workflow does not do locally (`key: reason`, then poimen's own).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notices: Vec<String>,
    /// The prompt reads `${{ github.* }}`: a run needs an issue or pull request.
    #[serde(default)]
    pub needs_event: bool,
}

/// Result of `scripts.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptListing {
    /// The repository root, as the machine names it.
    pub root: String,
    /// `.agents/scripts` exists.
    #[serde(default)]
    pub dir_exists: bool,
    /// Sorted by file name.
    #[serde(default)]
    pub scripts: Vec<ScriptInfo>,
    /// The directory could not be read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub errors: Vec<String>,
}

/// Params of `scripts.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptsRead {
    /// As in [`ScriptsList`].
    pub root: String,
    /// Relative to the root: `.agents/scripts/<file>.md` or `.github/workflows/<file>.md`;
    /// anything else is refused.
    pub path: String,
}

/// Result of `scripts.read`: everything from one read of the file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptReadResult {
    /// The repository root, as the machine names it.
    pub root: String,
    /// The frontmatter between the `---` lines; empty when the file has none.
    pub frontmatter: String,
    /// The text after the frontmatter (all of it without one).
    pub prompt: String,
    /// The file as the library sees it; its `sha256` is the hash of this read.
    pub script: ScriptInfo,
    /// The `agent-scripts` runner on the machine; absent when it is not found there.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
}

/// The issue or pull request of a local gh-aw run (ADR 0038): the app writes it to a private file,
/// `poimen-server script-run --event-file` reads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScriptEvent {
    pub kind: ScriptEventKind,
    pub number: u64,
    pub title: String,
    pub body: String,
    pub url: String,
    /// `owner/name`.
    pub repository: String,
    /// The login of the user the run acts for.
    pub actor: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScriptEventKind {
    Issue,
    PullRequest,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_listing_parses_with_valid_and_invalid_scripts() {
        let text = r#"{"root":"/r","dir_exists":true,"scripts":[
            {"path":".agents/scripts/a.md","file_name":"a.md","name":"a","description":"A",
             "harness":"claude","triggers":["schedule 0 9 * * * (UTC)"],"sha256":"ab",
             "inputs":[{"name":"topic","default":"x","required":true}],
             "uses_file":true},
            {"path":".agents/scripts/b.md","file_name":"b.md","name":"b","sha256":"cd",
             "errors":["harness: missing"]}]}"#;
        let list: ScriptListing = serde_json::from_str(text).unwrap();
        assert!(list.dir_exists);
        let a = &list.scripts[0];
        assert_eq!(a.harness.as_deref(), Some("claude"));
        assert_eq!(a.inputs[0].default.as_deref(), Some("x"));
        assert!(a.inputs[0].required && a.uses_file && !a.uses_selection);
        let b = &list.scripts[1];
        assert_eq!(b.errors, ["harness: missing"]);
        assert_eq!(b.description, None);
        assert!(b.triggers.is_empty() && b.inputs.is_empty());
        let back: ScriptListing =
            serde_json::from_str(&serde_json::to_string(&list).unwrap()).unwrap();
        assert_eq!(back, list);
        let empty: ScriptListing = serde_json::from_str(r#"{"root":"/r"}"#).unwrap();
        assert!(!empty.dir_exists && empty.scripts.is_empty() && empty.errors.is_empty());
    }

    #[test]
    fn the_requests_and_a_read_parse() {
        let list: ScriptsList = serde_json::from_str(r#"{"root":"/r/sub"}"#).unwrap();
        assert_eq!(list.root, "/r/sub");
        let read: ScriptsRead =
            serde_json::from_str(r#"{"root":"/r","path":".agents/scripts/a.md"}"#).unwrap();
        assert_eq!(read.path, ".agents/scripts/a.md");
        let text = r#"{"root":"/r","frontmatter":"name: a\n","prompt":"Hi\n",
            "script":{"path":".agents/scripts/a.md","file_name":"a.md","name":"a",
            "sha256":"ab","uses_selection":true},"runner":"/home/u/.local/bin/agent-scripts"}"#;
        let result: ScriptReadResult = serde_json::from_str(text).unwrap();
        assert_eq!(result.frontmatter, "name: a\n");
        assert!(result.script.uses_selection);
        assert_eq!(
            result.runner.as_deref(),
            Some("/home/u/.local/bin/agent-scripts")
        );
        let back: ScriptReadResult =
            serde_json::from_str(&serde_json::to_string(&result).unwrap()).unwrap();
        assert_eq!(back, result);
        let without: ScriptReadResult = serde_json::from_str(
            r#"{"root":"/r","frontmatter":"","prompt":"","script":{"path":"p",
                "file_name":"f","name":"n","sha256":""}}"#,
        )
        .unwrap();
        assert_eq!(without.runner, None);
    }

    #[test]
    fn the_event_of_a_run_parses_for_an_issue_and_a_pull_request() {
        for (word, kind) in [
            ("issue", ScriptEventKind::Issue),
            ("pull_request", ScriptEventKind::PullRequest),
        ] {
            let text = format!(
                r#"{{"kind":"{word}","number":7,"title":"T","body":"B","url":"u","repository":"o/r","actor":"me"}}"#
            );
            let event: ScriptEvent = serde_json::from_str(&text).unwrap();
            assert_eq!(event.kind, kind);
            assert_eq!((event.number, event.repository.as_str()), (7, "o/r"));
            assert_eq!(serde_json::to_string(&event).unwrap(), text);
        }
    }

    #[test]
    fn a_gh_aw_workflow_parses_and_an_older_server_means_an_agent_script() {
        let text = r#"{"path":".github/workflows/triage.md","file_name":"triage.md",
            "name":"triage","sha256":"ab","gh_aw":true,"needs_event":true,
            "notices":["network: the local run has no firewall"]}"#;
        let info: ScriptInfo = serde_json::from_str(text).unwrap();
        assert!(info.gh_aw && info.needs_event);
        assert_eq!(info.notices, vec!["network: the local run has no firewall"]);
        let back: ScriptInfo =
            serde_json::from_str(&serde_json::to_string(&info).unwrap()).unwrap();
        assert_eq!(back, info);
        let older: ScriptInfo = serde_json::from_str(
            r#"{"path":".agents/scripts/a.md","file_name":"a.md","name":"a","sha256":""}"#,
        )
        .unwrap();
        assert!(!older.gh_aw && !older.needs_event && older.notices.is_empty());
    }
}
