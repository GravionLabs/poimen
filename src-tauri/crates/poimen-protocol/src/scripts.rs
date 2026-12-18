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

/// A safe output a local gh-aw run can collect (#1889), by gh-aw's tool name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeOutputKind {
    CreateIssue,
    AddComment,
    AddLabels,
    CreatePullRequest,
}

impl SafeOutputKind {
    pub const ALL: [SafeOutputKind; 4] = [
        SafeOutputKind::CreateIssue,
        SafeOutputKind::AddComment,
        SafeOutputKind::AddLabels,
        SafeOutputKind::CreatePullRequest,
    ];

    /// gh-aw's tool name: `create_issue`.
    pub fn tool(self) -> &'static str {
        match self {
            SafeOutputKind::CreateIssue => "create_issue",
            SafeOutputKind::AddComment => "add_comment",
            SafeOutputKind::AddLabels => "add_labels",
            SafeOutputKind::CreatePullRequest => "create_pull_request",
        }
    }

    /// The key under `safe-outputs` of the workflow: `create-issue`.
    pub fn key(self) -> &'static str {
        match self {
            SafeOutputKind::CreateIssue => "create-issue",
            SafeOutputKind::AddComment => "add-comment",
            SafeOutputKind::AddLabels => "add-labels",
            SafeOutputKind::CreatePullRequest => "create-pull-request",
        }
    }

    pub fn of_tool(tool: &str) -> Option<SafeOutputKind> {
        Self::ALL.into_iter().find(|k| k.tool() == tool)
    }
}

/// One declared safe output with its limits, as the workflow states them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputDeclared {
    pub kind: SafeOutputKind,
    /// At most this many calls per run.
    pub max: u32,
    /// `title-prefix`: put before a title that does not start with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title_prefix: Option<String>,
    /// `labels`: added to every created issue or pull request.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// `allowed` of `add-labels`: the only labels a call may add; empty for any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allowed: Vec<String>,
    /// `target` of `add-comment` and `add-labels`: absent or `triggering` for the issue or pull
    /// request of the run, `*` for the `item_number` of the call, else a number.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

/// One call of a safe-output tool, held by `poimen-server`; nothing is written to GitHub.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputItem {
    /// Unique within the run, from 1.
    pub id: u64,
    pub kind: SafeOutputKind,
    /// `owner/name`; absent when the run's directory has no GitHub remote and no event.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The issue or pull request a comment or labels go to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    /// The branch `create_pull_request` asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub branch: Option<String>,
    /// `create_pull_request`: `git diff` of the run's directory at the call, untracked files too.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
    /// The user applied or dropped it; it cannot be applied again (#2200).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub done: bool,
}

/// A local gh-aw run with safe outputs and the items it collected so far.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputRun {
    /// The run id; the agent-events run of the run has the same one.
    pub run: String,
    /// The pane the run runs in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    /// The path of the workflow file.
    pub workflow: String,
    /// `owner/name` of the event, else of the `origin` remote of the run's directory.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repository: Option<String>,
    /// The issue or pull request the run was started on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
    #[serde(default)]
    pub declared: Vec<SafeOutputDeclared>,
    /// The keys of `safe-outputs` that are outputs poimen does not collect: no tool, no item.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unsupported: Vec<String>,
    #[serde(default)]
    pub items: Vec<SafeOutputItem>,
    /// The directory of the run, where an approved pull request is committed (#2200).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// Started by a trigger: its preview expires (#2200).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub triggered: bool,
    /// When the run's terminal ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended_ms: Option<u64>,
    /// Items not approved within 7 days of the end were discarded.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub expired: bool,
    /// The stored preview of a triggered run cannot be read; it has no items (#2217).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

/// Params of `scripts.safe_output_add`: a tool call of the run's safe-output server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputAdd {
    pub run: String,
    /// gh-aw's tool name.
    pub tool: String,
    /// The arguments of the call, as the agent gave them.
    #[serde(default)]
    pub arguments: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diff: Option<String>,
}

/// Params of `scripts.safe_outputs_list`: one run, or every run without `run`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputsList {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

/// Params of `scripts.safe_output_resolve`: marks an item applied or dropped before the app
/// writes it (`done`), or opens it again after a failed write.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SafeOutputResolve {
    pub run: String,
    pub item: u64,
    pub done: bool,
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

    #[test]
    fn a_safe_output_run_with_its_items_parses_and_the_tools_have_gh_aw_names() {
        let text = r#"{"run":"r1","terminal_id":"t1","workflow":"/r/.github/workflows/triage.md",
            "repository":"acme/app","number":12,
            "declared":[{"kind":"create_issue","max":2,"title_prefix":"[ai] ","labels":["auto"]},
                {"kind":"add_labels","max":3,"allowed":["bug"],"target":"*"}],
            "unsupported":["update-issue"],
            "items":[{"id":1,"kind":"create_pull_request","repository":"acme/app","title":"Fix",
                "body":"B","branch":"fix/x","diff":"diff --git a/x b/x\n"}]}"#;
        let run: SafeOutputRun = serde_json::from_str(text).unwrap();
        assert_eq!(run.number, Some(12));
        assert_eq!(
            run.declared[0],
            SafeOutputDeclared {
                kind: SafeOutputKind::CreateIssue,
                max: 2,
                title_prefix: Some("[ai] ".into()),
                labels: vec!["auto".into()],
                allowed: vec![],
                target: None,
            }
        );
        assert_eq!(run.declared[1].target.as_deref(), Some("*"));
        let item: &SafeOutputItem = &run.items[0];
        assert_eq!(item.kind, SafeOutputKind::CreatePullRequest);
        assert_eq!(item.number, None);
        assert!(item.labels.is_empty());
        let back: SafeOutputRun =
            serde_json::from_str(&serde_json::to_string(&run).unwrap()).unwrap();
        assert_eq!(back, run);
        let bare: SafeOutputRun = serde_json::from_str(r#"{"run":"r","workflow":"w"}"#).unwrap();
        assert!(bare.declared.is_empty() && bare.items.is_empty() && bare.terminal_id.is_none());

        let tools: Vec<&str> = SafeOutputKind::ALL.iter().map(|k| k.tool()).collect();
        assert_eq!(
            tools,
            [
                "create_issue",
                "add_comment",
                "add_labels",
                "create_pull_request"
            ]
        );
        assert_eq!(
            SafeOutputKind::of_tool("add_comment"),
            Some(SafeOutputKind::AddComment)
        );
        assert_eq!(SafeOutputKind::of_tool("update_issue"), None);
    }

    #[test]
    fn the_resolve_of_an_item_and_a_triggered_run_parse() {
        let text = r#"{"run":"r1","item":2,"done":true}"#;
        let resolve: SafeOutputResolve = serde_json::from_str(text).unwrap();
        assert_eq!((resolve.item, resolve.done), (2, true));
        assert_eq!(serde_json::to_string(&resolve).unwrap(), text);
        let text = r#"{"run":"r","workflow":"w","dir":"/r","triggered":true,"ended_ms":5,
            "expired":true,"items":[{"id":1,"kind":"create_issue","done":true}]}"#;
        let run: SafeOutputRun = serde_json::from_str(text).unwrap();
        assert!(run.triggered && run.expired && run.items[0].done);
        assert_eq!((run.dir.as_deref(), run.ended_ms), (Some("/r"), Some(5)));
        // A server before these fields: a run started by hand.
        let older: SafeOutputRun = serde_json::from_str(r#"{"run":"r","workflow":"w"}"#).unwrap();
        assert!(!older.triggered && !older.expired && older.ended_ms.is_none());
    }

    #[test]
    fn the_safe_output_requests_parse() {
        let add: SafeOutputAdd =
            serde_json::from_str(r#"{"run":"r1","tool":"add_comment","arguments":{"body":"Hi"}}"#)
                .unwrap();
        assert_eq!(add.tool, "add_comment");
        assert_eq!(add.arguments, serde_json::json!({"body": "Hi"}));
        assert_eq!(add.diff, None);
        let list: SafeOutputsList = serde_json::from_str("{}").unwrap();
        assert_eq!(list.run, None);
        assert_eq!(
            serde_json::to_string(&SafeOutputsList {
                run: Some("r1".into())
            })
            .unwrap(),
            r#"{"run":"r1"}"#
        );
    }

    #[test]
    fn the_safe_output_added_event_parses() {
        let line = r#"{"event":"scripts.safe_output_added","data":{"run":"r1","item":{"id":2,"kind":"add_comment","repository":"acme/app","number":12,"body":"Hi"}}}"#;
        let crate::ServerLine::Event(event) = crate::parse_server_line(line).unwrap() else {
            panic!("not an event");
        };
        let crate::Event::SafeOutputAdded { run, item } = &event else {
            panic!("{event:?}");
        };
        assert_eq!(run, "r1");
        assert_eq!((item.id, item.number), (2, Some(12)));
        assert_eq!(serde_json::to_string(&event).unwrap(), line);
    }
}
