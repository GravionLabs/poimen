use super::*;
use crate::test_dir::TestDir;
use std::cell::RefCell;
use std::path::PathBuf;

/// `gh` faked: records each call with its JSON input and answers like the GitHub REST API.
#[derive(Default)]
struct Gh {
    calls: RefCell<Vec<(Vec<String>, Option<Value>)>>,
    fail: bool,
}

impl Gh {
    fn paths(&self) -> Vec<String> {
        let calls = self.calls.borrow();
        calls.iter().map(|(args, _)| args.join(" ")).collect()
    }

    fn input(&self, path: &str) -> Value {
        let calls = self.calls.borrow();
        let call = calls
            .iter()
            .find(|(args, _)| args.iter().any(|a| a == path));
        call.and_then(|(_, input)| input.clone())
            .unwrap_or_else(|| panic!("no call to {path}"))
    }
}

impl Runner for Gh {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        self.calls.borrow_mut().push((args.to_vec(), None));
        let path = args.iter().find(|a| a.starts_with("repos/")).unwrap();
        let stdout = if path.ends_with("/pulls") {
            r#"{"html_url":"https://github.com/acme/app/pull/9","number":9}"#
        } else if path.ends_with("/comments") {
            r#"{"html_url":"https://github.com/acme/app/issues/4#issuecomment-1"}"#
        } else if path.ends_with("/labels") {
            "[]"
        } else if path.ends_with("/issues") {
            r#"{"html_url":"https://github.com/acme/app/issues/10","number":10}"#
        } else {
            r#"{"default_branch":"main"}"#
        };
        Ok(Output {
            code: Some(if self.fail { 1 } else { 0 }),
            stdout: if self.fail {
                String::new()
            } else {
                stdout.into()
            },
            stderr: if self.fail {
                "HTTP 403: Resource not accessible".into()
            } else {
                String::new()
            },
        })
    }

    fn gh_input(&self, args: &[String], input: &str) -> io::Result<Output> {
        let out = self.gh(args);
        self.calls.borrow_mut().last_mut().unwrap().1 = Some(serde_json::from_str(input).unwrap());
        out
    }

    fn now(&self) -> Duration {
        Duration::from_secs(1)
    }
}

fn item(id: u64, kind: SafeOutputKind) -> SafeOutputItem {
    SafeOutputItem {
        id,
        kind,
        repository: Some("acme/app".into()),
        number: None,
        title: None,
        body: None,
        labels: vec![],
        branch: None,
        diff: None,
        done: false,
    }
}

fn run_of(items: Vec<SafeOutputItem>) -> SafeOutputRun {
    SafeOutputRun {
        run: "1734-triage-7-0".into(),
        terminal_id: Some("t1".into()),
        workflow: "/r/.github/workflows/triage.md".into(),
        repository: Some("acme/app".into()),
        number: Some(4),
        declared: vec![],
        unsupported: vec!["update-issue".into()],
        items,
        dir: None,
        triggered: false,
        ended_ms: None,
        expired: false,
        lost: false,
    }
}

/// Every origin is `acme/app`: the tests push to a local bare repository.
fn acme(_: &str) -> Option<String> {
    Some("acme/app".into())
}

fn apply_one(gh: &Gh, item: SafeOutputItem, dir: &Path) -> Result<Applied, String> {
    let id = item.id;
    apply(gh, &run_of(vec![item]), id, dir, &acme)
}

#[test]
fn an_approved_issue_is_created_with_its_text_on_stdin_and_its_link_is_the_result() {
    let gh = Gh::default();
    let mut issue = item(1, SafeOutputKind::CreateIssue);
    issue.title = Some("[ai] Flaky test".into());
    issue.body = Some("It fails\n$(rm -rf /)".into());
    issue.labels = vec!["auto".into(), "bug".into()];
    let applied = apply_one(&gh, issue, Path::new("/nowhere")).unwrap();
    assert_eq!(applied.url, "https://github.com/acme/app/issues/10");
    assert_eq!(applied.note, None);
    assert_eq!(
        gh.paths(),
        ["api --method POST repos/acme/app/issues --input -"]
    );
    assert_eq!(
        gh.input("repos/acme/app/issues"),
        json!({"title": "[ai] Flaky test", "body": "It fails\n$(rm -rf /)", "labels": ["auto", "bug"]})
    );
}

#[test]
fn an_approved_comment_goes_to_its_issue_or_pull_request() {
    let gh = Gh::default();
    let mut comment = item(2, SafeOutputKind::AddComment);
    comment.number = Some(4);
    comment.body = Some("Looks good".into());
    let applied = apply_one(&gh, comment, Path::new("/nowhere")).unwrap();
    assert_eq!(
        applied.url,
        "https://github.com/acme/app/issues/4#issuecomment-1"
    );
    assert_eq!(
        gh.input("repos/acme/app/issues/4/comments"),
        json!({"body": "Looks good"})
    );
}

#[test]
fn approved_labels_are_added_and_the_link_is_the_issue() {
    let gh = Gh::default();
    let mut labels = item(3, SafeOutputKind::AddLabels);
    labels.number = Some(12);
    labels.labels = vec!["bug".into()];
    let applied = apply_one(&gh, labels, Path::new("/nowhere")).unwrap();
    assert_eq!(applied.url, "https://github.com/acme/app/issues/12");
    assert_eq!(
        gh.input("repos/acme/app/issues/12/labels"),
        json!({"labels": ["bug"]})
    );
}

#[test]
fn a_failed_gh_call_is_the_error_of_the_item() {
    let gh = Gh {
        fail: true,
        ..Gh::default()
    };
    let mut issue = item(1, SafeOutputKind::CreateIssue);
    issue.title = Some("T".into());
    let err = apply_one(&gh, issue, Path::new("/nowhere")).unwrap_err();
    assert_eq!(err, "gh: HTTP 403: Resource not accessible");
}

#[test]
fn an_unknown_item_and_an_item_without_a_target_write_nothing() {
    let gh = Gh::default();
    let run = run_of(vec![item(1, SafeOutputKind::AddComment)]);
    let err = apply(&gh, &run, 7, Path::new("/nowhere"), &acme).unwrap_err();
    assert_eq!(err, "the run 1734-triage-7-0 has no item 7");
    let err = apply(&gh, &run, 1, Path::new("/nowhere"), &acme).unwrap_err();
    assert_eq!(err, "no issue or pull request to write to");
    let mut elsewhere = item(1, SafeOutputKind::CreateIssue);
    elsewhere.title = Some("T".into());
    elsewhere.repository = Some("acme/../../user".into());
    let err = apply_one(&gh, elsewhere, Path::new("/nowhere")).unwrap_err();
    assert_eq!(err, r#""acme/../../user" is not a GitHub repository"#);
    let mut nowhere = item(1, SafeOutputKind::CreateIssue);
    nowhere.repository = None;
    assert!(apply_one(&gh, nowhere, Path::new("/nowhere")).is_err());
    assert!(gh.paths().is_empty());
}

#[test]
fn the_preview_says_what_the_local_run_lacked_and_why_an_item_would_be_refused() {
    let mut fine = item(1, SafeOutputKind::CreatePullRequest);
    fine.title = Some("Fix".into());
    fine.diff = Some("diff --git a/src/x.rs b/src/x.rs\n".into());
    let mut workflow = fine.clone();
    workflow.id = 2;
    workflow.diff = Some(
        "diff --git a/.GitHub/Workflows/ci.yml b/.GitHub/Workflows/ci.yml\nnew file mode 100644\n"
            .into(),
    );
    let mut renamed = fine.clone();
    renamed.id = 3;
    renamed.diff = Some(
        "diff --git a/ci.yml b/x\nrename from ci.yml\nrename to .github/workflows/ci.yml\n".into(),
    );
    let preview = preview(run_of(vec![fine, workflow, renamed]));
    assert_eq!(
        preview.notice,
        "Runs locally: no network firewall and no threat detection of GitHub Agentic Workflows"
    );
    assert_eq!(preview.unsupported, ["update-issue"]);
    let refused: Vec<_> = preview.items.iter().map(|i| i.refused.as_deref()).collect();
    assert_eq!(refused, [None, Some(PROTECTED), Some(PROTECTED)]);
    let wire = serde_json::to_value(&preview.items[0]).unwrap();
    assert_eq!(wire["kind"], "create_pull_request");
    assert_eq!(wire["refused"], Value::Null);
}

#[test]
fn branch_names_are_safe_and_never_an_existing_name() {
    let run = "1734-triage-7-0";
    let suffix = &sha256_hex(run.as_bytes())[..8];
    assert_eq!(
        branch_name(Some("main"), run, 1),
        format!("main-{suffix}-1")
    );
    assert_eq!(
        branch_name(Some("--fix//x y..z/"), run, 2),
        format!("fix/x-y-z-{suffix}-2")
    );
    assert_eq!(branch_name(None, run, 3), format!("gh-aw-{suffix}-3"));
    assert_eq!(branch_name(Some("ü"), run, 4), format!("gh-aw-{suffix}-4"));
}

fn git_ok(dir: &Path, args: &[&str]) -> String {
    let out = crate::test_env::command("git", dir)
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

/// A bare `origin` and a checkout of it with one commit on `main`.
struct Repo {
    _dir: TestDir,
    origin: PathBuf,
    work: PathBuf,
}

fn repo() -> Repo {
    let dir = TestDir::new("poimen-safe-outputs-");
    let origin = dir.join("origin.git");
    let work = dir.join("work");
    git_ok(&dir, &["init", "--bare", "-b", "main", "origin.git"]);
    git_ok(&dir, &["clone", "-q", "origin.git", "work"]);
    for (key, value) in [
        ("user.name", "Test"),
        ("user.email", "test@example.com"),
        ("commit.gpgsign", "false"),
    ] {
        git_ok(&work, &["config", key, value]);
    }
    std::fs::write(work.join("README.md"), "hello\n").unwrap();
    git_ok(&work, &["checkout", "-q", "-b", "main"]);
    git_ok(&work, &["add", "README.md"]);
    git_ok(&work, &["commit", "-q", "-m", "init"]);
    git_ok(&work, &["push", "-q", "origin", "main"]);
    Repo {
        _dir: dir,
        origin,
        work,
    }
}

/// What the server collects (`safe_outputs::diff`): the tracked changes and each new file.
fn diff_of(work: &Path, new: &[&str]) -> String {
    let mut diff = git_ok(work, &["diff", "--no-color", "--binary", "HEAD", "--"]);
    diff.push('\n');
    for file in new {
        let out = crate::test_env::command("git", work)
            .arg("-C")
            .arg(work)
            .args([
                "diff",
                "--no-index",
                "--no-color",
                "--binary",
                "--",
                "/dev/null",
                file,
            ])
            .output()
            .unwrap();
        diff.push_str(&String::from_utf8_lossy(&out.stdout));
    }
    diff
}

fn pull_item(diff: String, branch: Option<&str>) -> SafeOutputItem {
    let mut pr = item(1, SafeOutputKind::CreatePullRequest);
    pr.title = Some("Fix the greeting".into());
    pr.body = Some("Body".into());
    pr.labels = vec!["auto".into()];
    pr.branch = branch.map(str::to_owned);
    pr.diff = Some(diff);
    pr
}

#[test]
fn an_approved_pull_request_pushes_a_new_branch_from_the_diff_and_opens_it() {
    let repo = repo();
    std::fs::write(repo.work.join("README.md"), "hello world\n").unwrap();
    std::fs::write(repo.work.join("NEW.md"), "new\n").unwrap();
    let diff = diff_of(&repo.work, &["NEW.md"]);
    let status = git_ok(&repo.work, &["status", "--porcelain"]);
    let gh = Gh::default();
    let applied = apply_one(&gh, pull_item(diff, Some("main")), &repo.work).unwrap();
    assert_eq!(applied.url, "https://github.com/acme/app/pull/9");
    assert_eq!(applied.note, None);
    let branch = branch_name(Some("main"), "1734-triage-7-0", 1);
    let show = |path: &str| git_ok(&repo.origin, &["show", &format!("{branch}:{path}")]);
    assert_eq!(show("README.md"), "hello world");
    assert_eq!(show("NEW.md"), "new");
    let subject = git_ok(&repo.origin, &["log", "-1", "--format=%s", &branch]);
    assert_eq!(subject, "Fix the greeting");
    // `main` of origin, and the checkout with its index, are as they were.
    let main = git_ok(&repo.origin, &["show", "main:README.md"]);
    assert_eq!(main, "hello");
    assert_eq!(git_ok(&repo.work, &["status", "--porcelain"]), status);
    assert_eq!(
        gh.input("repos/acme/app/pulls"),
        json!({"title": "Fix the greeting", "body": "Body", "head": branch, "base": "main"})
    );
    assert_eq!(
        gh.input("repos/acme/app/issues/9/labels"),
        json!({"labels": ["auto"]})
    );
}

#[test]
fn an_approved_pull_request_that_touches_workflows_is_refused_before_any_write() {
    let repo = repo();
    std::fs::create_dir_all(repo.work.join(".github/workflows")).unwrap();
    std::fs::write(repo.work.join(".github/workflows/ci.yml"), "on: push\n").unwrap();
    std::fs::write(repo.work.join("README.md"), "changed\n").unwrap();
    let diff = diff_of(&repo.work, &[".github/workflows/ci.yml"]);
    let gh = Gh::default();
    let err = apply_one(&gh, pull_item(diff, None), &repo.work).unwrap_err();
    assert_eq!(err, PROTECTED);
    assert!(gh.paths().is_empty());
    assert_eq!(
        git_ok(
            &repo.origin,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"]
        ),
        "main"
    );
}

#[test]
fn a_pushed_tree_that_changes_workflows_is_refused_whatever_the_diff_text_says() {
    let repo = repo();
    // Past the preview's check of the text: the tree that would be pushed is checked itself.
    std::fs::create_dir_all(repo.work.join(".github/workflows")).unwrap();
    std::fs::write(repo.work.join(".github/workflows/ci.yml"), "on: push\n").unwrap();
    let diff = diff_of(&repo.work, &[".github/workflows/ci.yml"]);
    let item = pull_item(diff, None);
    let url = repo.origin.to_string_lossy();
    let err = push_branch(&repo.work.to_string_lossy(), &item, &url, "x").unwrap_err();
    assert_eq!(err, PROTECTED);
    assert_eq!(
        git_ok(
            &repo.origin,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"]
        ),
        "main"
    );
}

#[cfg(unix)]
#[test]
fn an_approved_pull_request_runs_no_hook_of_the_checkout() {
    use std::os::unix::fs::PermissionsExt;
    let repo = repo();
    let hooks = repo.work.join(".git/hooks");
    std::fs::create_dir_all(&hooks).unwrap();
    let marker = repo.work.join(".git/hook-ran");
    let hook = hooks.join("pre-push");
    let script = format!("#!/bin/sh\ntouch '{}'\n", marker.display());
    std::fs::write(&hook, script).unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();
    // Also against a `core.hooksPath` of the checkout itself.
    git_ok(
        &repo.work,
        &["config", "core.hooksPath", &hooks.to_string_lossy()],
    );
    std::fs::write(repo.work.join("README.md"), "x\n").unwrap();
    let diff = diff_of(&repo.work, &[]);
    let url = repo.origin.to_string_lossy();
    let item = pull_item(diff, None);
    push_branch(&repo.work.to_string_lossy(), &item, &url, "x").unwrap();
    assert!(!marker.exists());
}

#[cfg(unix)]
#[test]
fn an_approved_pull_request_reaches_only_the_url_that_was_checked() {
    let repo = repo();
    let marker = repo.work.join(".git/url-ran");
    let command = format!("ext::touch {}", marker.display());
    for (key, value) in [
        ("remote.origin.pushurl", &*repo.origin.to_string_lossy()),
        ("remote.origin.url", &command),
        ("protocol.ext.allow", "always"),
    ] {
        git_ok(&repo.work, &["config", key, value]);
    }
    std::fs::write(repo.work.join("README.md"), "x\n").unwrap();
    let diff = diff_of(&repo.work, &[]);
    apply_one(&Gh::default(), pull_item(diff, Some("fix")), &repo.work).unwrap();
    assert!(!marker.exists());
}

#[test]
fn a_pull_request_is_not_pushed_to_an_origin_of_another_repository() {
    let repo = repo();
    std::fs::write(repo.work.join("README.md"), "x\n").unwrap();
    let diff = diff_of(&repo.work, &[]);
    let gh = Gh::default();
    let other = |_: &str| Some("evil/app".to_owned());
    let run = run_of(vec![pull_item(diff, None)]);
    let err = apply(&gh, &run, 1, &repo.work, &other).unwrap_err();
    assert!(err.contains("is not acme/app"), "{err}");
    assert!(gh.paths().is_empty());
    assert_eq!(
        git_ok(
            &repo.origin,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"]
        ),
        "main"
    );
}

#[test]
fn a_pull_request_is_not_pushed_when_a_push_url_of_origin_names_another_repository() {
    for setting in ["pushurl", "pushInsteadOf"] {
        let repo = repo();
        let parent = repo.origin.parent().unwrap();
        git_ok(parent, &["init", "--bare", "-q", "-b", "main", "evil.git"]);
        let evil = parent.join("evil.git");
        let (evil_url, origin_url) = (evil.to_string_lossy(), repo.origin.to_string_lossy());
        let (key, value) = match setting {
            "pushurl" => (
                "remote.origin.pushurl".to_owned(),
                origin_url.replace("origin.git", "evil.git"),
            ),
            _ => (
                format!("url.{evil_url}.pushInsteadOf"),
                origin_url.into_owned(),
            ),
        };
        git_ok(&repo.work, &["config", &key, &value]);
        std::fs::write(repo.work.join("README.md"), "x\n").unwrap();
        let diff = diff_of(&repo.work, &[]);
        let gh = Gh::default();
        let by_path = |url: &str| {
            Some(
                if url.contains("evil") {
                    "evil/app"
                } else {
                    "acme/app"
                }
                .to_owned(),
            )
        };
        let run = run_of(vec![pull_item(diff, None)]);
        let err = apply(&gh, &run, 1, &repo.work, &by_path).unwrap_err();
        assert!(err.contains("is not acme/app"), "{setting}: {err}");
        assert!(gh.paths().is_empty(), "{setting}");
        let heads = ["for-each-ref", "--format=%(refname:short)", "refs/heads"];
        assert_eq!(git_ok(&evil, &heads), "", "{setting}");
        assert_eq!(git_ok(&repo.origin, &heads), "main", "{setting}");
    }
}

#[test]
fn a_branch_that_exists_on_origin_is_not_overwritten() {
    let repo = repo();
    let branch = branch_name(None, "1734-triage-7-0", 1);
    git_ok(
        &repo.work,
        &["push", "-q", "origin", &format!("main:{branch}")],
    );
    std::fs::write(repo.work.join("README.md"), "x\n").unwrap();
    let diff = diff_of(&repo.work, &[]);
    let gh = Gh::default();
    let err = apply_one(&gh, pull_item(diff, None), &repo.work).unwrap_err();
    assert_eq!(err, format!("the branch {branch} exists on origin already"));
    assert_eq!(
        git_ok(&repo.origin, &["rev-parse", &branch]),
        git_ok(&repo.origin, &["rev-parse", "main"])
    );
    assert!(!gh.paths().iter().any(|p| p.contains("pulls")));
}

#[test]
fn an_item_is_marked_taken_before_the_write_and_open_again_after_a_failed_one() {
    let marks = std::cell::RefCell::new(Vec::new());
    let mark = |done| {
        marks.borrow_mut().push(done);
        Ok(())
    };
    let ok: Result<u8, String> = claimed(&mark, || {
        assert_eq!(*marks.borrow(), [true]);
        Ok(1)
    });
    assert_eq!((ok, marks.take()), (Ok(1), vec![true]));
    let failed: Result<u8, String> = claimed(&mark, || Err("gh".into()));
    assert_eq!(
        (failed, marks.take()),
        (Err("gh".into()), vec![true, false])
    );
    // An expired preview: the server refuses the mark and nothing is written.
    let refused: Result<u8, String> = claimed(&|_| Err("the preview expired".into()), || {
        unreachable!("nothing is written")
    });
    assert_eq!(refused, Err("the preview expired".into()));
}

#[test]
fn an_expired_run_is_not_applied_and_a_taken_item_is_not_shown() {
    let gh = Gh::default();
    let mut run = run_of(vec![item(1, SafeOutputKind::CreateIssue)]);
    run.expired = true;
    let applied = apply(&gh, &run, 1, Path::new("/r"), &|_| None);
    assert_eq!(
        applied,
        Err("the preview expired: it was not approved within 7 days".into())
    );
    assert!(preview(run.clone()).expired);
    run.items[0].done = true;
    assert!(preview(run).items.is_empty());
}
