use super::*;
use poimen_protocol::SafeOutputKind::{AddComment, AddLabels, CreateIssue, CreatePullRequest};
use std::cell::RefCell;

fn declared(kind: SafeOutputKind) -> SafeOutputDeclared {
    SafeOutputDeclared {
        kind,
        max: 1,
        title_prefix: None,
        labels: Vec::new(),
        allowed: Vec::new(),
        target: None,
    }
}

fn run_of(declared: Vec<SafeOutputDeclared>, number: Option<u64>) -> SafeOutputRun {
    SafeOutputRun {
        run: "run-1".into(),
        terminal_id: Some("t1".into()),
        workflow: "/r/.github/workflows/triage.md".into(),
        repository: Some("acme/app".into()),
        number,
        declared,
        unsupported: vec!["update-issue".into()],
        items: Vec::new(),
        dir: None,
        triggered: false,
        ended_ms: None,
        expired: false,
        lost: false,
    }
}

/// The MCP server on a store of this process, as the running server would answer it.
struct Local {
    store: RefCell<Store>,
    diff: &'static str,
}

impl Local {
    fn new(run: SafeOutputRun) -> Local {
        let mut store = Store::default();
        store.start(run, 0).unwrap();
        Local {
            store: RefCell::new(store),
            diff: "diff --git a/x b/x\n",
        }
    }
}

impl Sink for Local {
    fn declared(&self) -> Result<Vec<SafeOutputDeclared>, String> {
        Ok(self.store.borrow_mut().list(Some("run-1"), 0)[0]
            .declared
            .clone())
    }

    fn add(&self, tool: &str, arguments: Value) -> Result<SafeOutputItem, String> {
        let add = SafeOutputAdd {
            run: "run-1".into(),
            tool: tool.into(),
            arguments,
            diff: Some(self.diff.into()),
        };
        self.store.borrow_mut().add(&add, 0).map_err(|e| match e {
            AddError::Refused(message) => message,
            AddError::NoRun => "no run".into(),
        })
    }
}

fn call(sink: &dyn Sink, tool: &str, arguments: Value) -> Value {
    let message = json!({"jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": tool, "arguments": arguments}});
    handle(sink, &message).unwrap()["result"].clone()
}

fn tool_names(sink: &dyn Sink) -> Vec<String> {
    let message = json!({"jsonrpc": "2.0", "id": 2, "method": "tools/list"});
    handle(sink, &message).unwrap()["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn tools_list_has_exactly_the_declared_outputs_with_gh_aw_names() {
    let all = Local::new(run_of(
        vec![
            declared(CreateIssue),
            declared(AddComment),
            declared(AddLabels),
            declared(CreatePullRequest),
        ],
        Some(12),
    ));
    assert_eq!(
        tool_names(&all),
        [
            "create_issue",
            "add_comment",
            "add_labels",
            "create_pull_request"
        ]
    );
    let one = Local::new(run_of(vec![declared(AddComment)], Some(12)));
    assert_eq!(tool_names(&one), ["add_comment"]);
}

#[test]
fn an_undeclared_output_is_a_tool_error_and_keeps_no_item() {
    let sink = Local::new(run_of(vec![declared(AddComment)], Some(12)));
    let result = call(&sink, "create_issue", json!({"title": "T", "body": "B"}));
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["content"][0]["text"],
        "create_issue is not a safe output of this workflow"
    );
    assert!(sink.store.borrow_mut().list(None, 0)[0].items.is_empty());
}

#[test]
fn a_call_over_max_is_a_tool_error() {
    let mut comment = declared(AddComment);
    comment.max = 2;
    let sink = Local::new(run_of(vec![comment], Some(12)));
    for _ in 0..2 {
        assert_eq!(
            call(&sink, "add_comment", json!({"body": "Hi"}))["isError"],
            false
        );
    }
    let third = call(&sink, "add_comment", json!({"body": "Hi"}));
    assert_eq!(third["isError"], true);
    assert_eq!(
        third["content"][0]["text"],
        "add_comment: the workflow allows at most 2 per run"
    );
    assert_eq!(sink.store.borrow_mut().list(None, 0)[0].items.len(), 2);
}

#[test]
fn an_issue_gets_the_title_prefix_once_and_the_declared_labels() {
    let mut issue = declared(CreateIssue);
    issue.max = 2;
    issue.title_prefix = Some("[ai] ".into());
    issue.labels = vec!["automation".into()];
    let sink = Local::new(run_of(vec![issue], None));
    let result = call(
        &sink,
        "create_issue",
        json!({"title": "Crash on start", "body": "It breaks", "labels": ["bug", "automation"]}),
    );
    assert_eq!(
        result["content"][0]["text"],
        "Collected as item 1 of the run for the user's review; nothing was written to GitHub."
    );
    call(
        &sink,
        "create_issue",
        json!({"title": "[ai] Twice", "body": ""}),
    );
    let items = sink.store.borrow_mut().list(Some("run-1"), 0)[0]
        .items
        .clone();
    assert_eq!(
        items[0],
        SafeOutputItem {
            id: 1,
            kind: CreateIssue,
            repository: Some("acme/app".into()),
            number: None,
            title: Some("[ai] Crash on start".into()),
            body: Some("It breaks".into()),
            labels: vec!["automation".into(), "bug".into()],
            branch: None,
            diff: None,
            done: false,
        }
    );
    assert_eq!(items[1].title.as_deref(), Some("[ai] Twice"));
    assert_eq!(items[1].id, 2);
}

#[test]
fn a_title_too_long_with_its_prefix_is_refused() {
    let mut issue = declared(CreateIssue);
    issue.title_prefix = Some("[ai] ".into());
    let sink = Local::new(run_of(vec![issue], None));
    let title = "x".repeat(MAX_TEXT);
    let result = call(&sink, "create_issue", json!({"title": title}));
    assert_eq!(result["isError"], true);
    assert_eq!(
        result["content"][0]["text"],
        "title with its prefix is longer than 65536 characters"
    );
    assert!(sink.store.borrow_mut().list(None, 0)[0].items.is_empty());
}

#[test]
fn labels_outside_allowed_are_refused() {
    let mut labels = declared(AddLabels);
    labels.allowed = vec!["bug".into(), "triage".into()];
    let sink = Local::new(run_of(vec![labels], Some(12)));
    let refused = call(&sink, "add_labels", json!({"labels": ["bug", "wontfix"]}));
    assert_eq!(
        refused["content"][0]["text"],
        "the label \"wontfix\" is not allowed; allowed: bug, triage"
    );
    assert_eq!(
        call(&sink, "add_labels", json!({"labels": []}))["isError"],
        true
    );
    assert_eq!(
        call(&sink, "add_labels", json!({"labels": ["triage"]}))["isError"],
        false
    );
    let item = &sink.store.borrow_mut().list(None, 0)[0].items[0];
    assert_eq!(
        (item.number, item.labels.clone()),
        (Some(12), vec!["triage".to_owned()])
    );
}

#[test]
fn a_comment_goes_to_the_run_s_item_or_to_item_number_only_with_target_star() {
    let no_event = Local::new(run_of(vec![declared(AddComment)], None));
    assert_eq!(
        call(
            &no_event,
            "add_comment",
            json!({"body": "Hi", "item_number": 4})
        )["content"][0]["text"],
        "the run was not started on an issue or pull request, and the workflow's target is the triggering one"
    );
    let mut any = declared(AddComment);
    any.target = Some("*".into());
    let star = Local::new(run_of(vec![any], None));
    assert_eq!(
        call(&star, "add_comment", json!({"body": "Hi"}))["isError"],
        true
    );
    call(
        &star,
        "add_comment",
        json!({"body": "Hi", "item_number": 4}),
    );
    assert_eq!(
        star.store.borrow_mut().list(None, 0)[0].items[0].number,
        Some(4)
    );
    let mut fixed = declared(AddComment);
    fixed.target = Some("9".into());
    let nine = Local::new(run_of(vec![fixed], Some(12)));
    call(
        &nine,
        "add_comment",
        json!({"body": "Hi", "item_number": 4}),
    );
    assert_eq!(
        nine.store.borrow_mut().list(None, 0)[0].items[0].number,
        Some(9)
    );
}

#[test]
fn a_pull_request_keeps_the_diff_and_one_without_changes_is_refused() {
    let sink = Local::new(run_of(vec![declared(CreatePullRequest)], None));
    call(
        &sink,
        "create_pull_request",
        json!({"title": "Fix", "body": "B", "branch": "fix/x"}),
    );
    let item = sink.store.borrow_mut().list(None, 0)[0].items[0].clone();
    assert_eq!(item.diff.as_deref(), Some("diff --git a/x b/x\n"));
    assert_eq!(item.branch.as_deref(), Some("fix/x"));
    let mut empty = Local::new(run_of(vec![declared(CreatePullRequest)], None));
    empty.diff = "";
    assert_eq!(
        call(
            &empty,
            "create_pull_request",
            json!({"title": "Fix", "body": "B"})
        )["content"][0]["text"],
        "create_pull_request: the run's directory has no changes"
    );
}

#[test]
fn a_missing_title_or_a_wrong_argument_type_is_a_tool_error() {
    let sink = Local::new(run_of(vec![declared(CreateIssue)], None));
    assert_eq!(
        call(&sink, "create_issue", json!({"body": "B"}))["content"][0]["text"],
        "title is required"
    );
    assert_eq!(
        call(&sink, "create_issue", json!({"title": 3}))["content"][0]["text"],
        "title must be a string"
    );
    assert!(sink.store.borrow_mut().list(None, 0)[0].items.is_empty());
}

#[test]
fn the_store_refuses_a_second_start_an_unknown_run_and_keeps_the_newest_runs() {
    let mut store = Store::default();
    store
        .start(run_of(vec![declared(CreateIssue)], None), 0)
        .unwrap();
    assert_eq!(
        store.start(run_of(Vec::new(), None), 0),
        Err("the run run-1 is registered already".into())
    );
    let add = SafeOutputAdd {
        run: "other".into(),
        tool: "create_issue".into(),
        arguments: json!({"title": "T"}),
        diff: None,
    };
    assert_eq!(store.add(&add, 0), Err(AddError::NoRun));
    for n in 0..MAX_RUNS {
        let mut run = run_of(Vec::new(), None);
        run.run = format!("r{n}");
        store.start(run, 0).unwrap();
    }
    let runs = store.list(None, 0);
    assert_eq!(runs.len(), MAX_RUNS);
    assert_eq!(runs[0].run, "r0");
    assert!(store.list(Some("run-1"), 0).is_empty());
}

#[test]
fn the_server_answers_initialize_and_line_by_line_and_skips_notifications() {
    let sink = Local::new(run_of(vec![declared(AddComment)], Some(12)));
    let input = concat!(
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-03-26"}}"#,
        "\n",
        r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
        "\n",
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
        "\n",
    );
    let mut out = Vec::new();
    serve(&sink, input.as_bytes(), &mut out).unwrap();
    let lines: Vec<Value> = String::from_utf8(out)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(lines.len(), 2);
    assert_eq!(lines[0]["result"]["protocolVersion"], "2025-03-26");
    assert_eq!(lines[0]["result"]["serverInfo"]["name"], "safeoutputs");
    assert_eq!(lines[1]["error"]["code"], -32601);
}

fn git_ok(dir: &Path, args: &[&str]) {
    let status = crate::test_dir::test_env::command("git", dir)
        .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
        .args(args)
        .current_dir(dir)
        .stdout(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

#[test]
fn the_diff_has_the_changed_and_the_untracked_files_but_not_the_ignored_ones() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    git_ok(root, &["init", "-q"]);
    std::fs::write(root.join("a.txt"), "one\n").unwrap();
    std::fs::write(root.join(".gitignore"), "out/\n").unwrap();
    git_ok(root, &["add", "."]);
    git_ok(root, &["commit", "-q", "-m", "init"]);
    std::fs::write(root.join("a.txt"), "two\n").unwrap();
    std::fs::write(root.join("new.txt"), "fresh\n").unwrap();
    std::fs::create_dir(root.join("out")).unwrap();
    std::fs::write(root.join("out/build.log"), "x\n").unwrap();
    let diff = diff(root).unwrap();
    assert!(diff.contains("diff --git a/a.txt b/a.txt"), "{diff}");
    assert!(diff.contains("-one\n+two\n"), "{diff}");
    assert!(diff.contains("+fresh\n"), "{diff}");
    assert!(diff.contains("new.txt"), "{diff}");
    assert!(!diff.contains("build.log"), "{diff}");
    // Read only: the new file is still untracked.
    let status = crate::test_dir::test_env::command("git", root)
        .args(["status", "--porcelain"])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("?? new.txt"));
}

/// A triggered run of terminal `t1` with one collected issue.
fn triggered_store() -> Store {
    let mut run = run_of(vec![declared(CreateIssue)], None);
    run.triggered = true;
    run.terminal_id = Some("t1".into());
    let mut store = Store::default();
    store.start(run, 0).unwrap();
    store
        .add(
            &SafeOutputAdd {
                run: "run-1".into(),
                tool: "create_issue".into(),
                arguments: json!({"title": "T"}),
                diff: None,
            },
            0,
        )
        .unwrap();
    store
}

fn resolve(item: u64, done: bool) -> SafeOutputResolve {
    SafeOutputResolve {
        run: "run-1".into(),
        item,
        done,
    }
}

#[test]
fn an_unapproved_preview_of_a_triggered_run_expires_seven_days_after_its_end() {
    let mut store = triggered_store();
    // Counted from the end, not from the start.
    assert_eq!(store.list(None, EXPIRE_MS * 2)[0].items.len(), 1);
    store.ended("t1", 1000);
    store.ended("t1", 5000);
    let before = &store.list(None, 1000 + EXPIRE_MS - 1)[0];
    assert_eq!((before.ended_ms, before.expired), (Some(1000), false));
    assert_eq!(before.items.len(), 1);
    assert_eq!(
        store.resolve(&resolve(1, true), 1000 + EXPIRE_MS),
        Err(ResolveError::Refused(
            "the preview expired: it was not approved within 7 days".into()
        ))
    );
    let after = &store.list(None, 1000 + EXPIRE_MS)[0];
    assert!(after.expired && after.items.is_empty());
}

#[test]
fn an_item_is_taken_once_and_a_local_run_does_not_expire() {
    let mut store = triggered_store();
    assert_eq!(store.resolve(&resolve(1, true), 0), Ok(()));
    assert!(matches!(
        store.resolve(&resolve(1, true), 0),
        Err(ResolveError::Refused(_))
    ));
    assert_eq!(store.resolve(&resolve(1, false), 0), Ok(()));
    assert_eq!(store.resolve(&resolve(1, true), 0), Ok(()));
    assert_eq!(
        store.resolve(&resolve(2, true), 0),
        Err(ResolveError::NotFound)
    );
    // Everything was taken: too old, it is not an expired preview.
    store.ended("t1", 0);
    assert!(!store.list(None, EXPIRE_MS)[0].expired);

    let mut local = run_of(vec![declared(CreateIssue)], None);
    local.terminal_id = Some("t1".into());
    let mut store = Store::default();
    store.start(local, 0).unwrap();
    store
        .add(
            &SafeOutputAdd {
                run: "run-1".into(),
                tool: "create_issue".into(),
                arguments: json!({"title": "T"}),
                diff: None,
            },
            0,
        )
        .unwrap();
    store.ended("t1", 0);
    assert_eq!(store.list(None, EXPIRE_MS)[0].items.len(), 1);
}

#[test]
fn a_full_store_drops_an_ended_run_without_open_items_before_a_preview() {
    let mut store = triggered_store();
    store.ended("t1", 0);
    let mut idle = run_of(Vec::new(), None);
    idle.run = "idle".into();
    idle.terminal_id = Some("t2".into());
    store.start(idle, 0).unwrap();
    store.ended("t2", 0);
    for n in 2..=MAX_RUNS {
        let mut run = run_of(Vec::new(), None);
        run.run = format!("r{n}");
        store.start(run, 0).unwrap();
    }
    assert!(store.list(Some("idle"), 0).is_empty());
    assert_eq!(store.list(Some("run-1"), 0).len(), 1);
}
