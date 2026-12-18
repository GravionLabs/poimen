use poimen_protocol::{SafeOutputAdd, SafeOutputDeclared, SafeOutputKind, SafeOutputResolve};
use serde_json::json;

use super::*;
use crate::safe_outputs::{AddError, EXPIRE_MS, ResolveError, Store};
use crate::test_dir::TestDir;

/// The end of the run of [`kept`].
const END: u64 = 1000;

fn run(id: &str) -> SafeOutputRun {
    let mut run = lost(Path::new("/nowhere"), id).run;
    run.lost = false;
    run.workflow = "/r/.github/workflows/triage.md".into();
    run.terminal_id = Some("t1".into());
    run.declared = vec![SafeOutputDeclared {
        kind: SafeOutputKind::CreateIssue,
        max: 3,
        title_prefix: None,
        labels: Vec::new(),
        allowed: Vec::new(),
        target: None,
    }];
    run
}

fn issue(id: &str) -> SafeOutputAdd {
    SafeOutputAdd {
        run: id.into(),
        tool: "create_issue".into(),
        arguments: json!({"title": "T"}),
        diff: None,
    }
}

/// A store on `dir` with the triggered run `r1` of one item, ended at [`END`] if `ended`.
fn kept(dir: &Path, ended: bool) -> Store {
    let mut store = Store::load(dir.to_owned());
    let mut triggered = run("r1");
    triggered.triggered = true;
    store.start(triggered, 0).unwrap();
    store.add(&issue("r1"), 10).unwrap();
    if ended {
        store.ended("t1", END);
    }
    store
}

/// The next server process.
fn restart(dir: &Path) -> Store {
    let mut store = Store::load(dir.to_owned());
    store.restored(|_| false);
    store
}

fn resolve(done: bool) -> SafeOutputResolve {
    SafeOutputResolve {
        run: "r1".into(),
        item: 1,
        done,
    }
}

fn refused(result: Result<(), ResolveError>) -> bool {
    matches!(result, Err(ResolveError::Refused(_)))
}

#[test]
fn an_open_preview_comes_back_with_its_items_and_its_end() {
    let dir = TestDir::new("previews");
    let before = kept(&dir, true).list(None, END);
    let mut store = restart(&dir);
    assert_eq!(store.list(None, END + EXPIRE_MS - 1), before);
    assert_eq!(before[0].ended_ms, Some(END));
    // The age counts from the end, not from the restart.
    let after = store.list(None, END + EXPIRE_MS);
    assert!(after[0].expired && after[0].items.is_empty());
    let mut again = restart(&dir);
    assert!(refused(again.resolve(&resolve(true), END + EXPIRE_MS)));
    // Also when the clock went back: the items are gone from the file.
    assert!(restart(&dir).list(None, END)[0].items.is_empty());
}

#[test]
fn a_preview_that_expired_while_the_server_was_down_is_not_pending() {
    let dir = TestDir::new("previews");
    kept(&dir, true);
    let mut store = restart(&dir);
    assert!(refused(store.resolve(&resolve(true), END + EXPIRE_MS)));
    // One period later it is forgotten, with its file.
    assert!(store.list(None, END + 2 * EXPIRE_MS).is_empty());
    assert!(restart(&dir).list(None, END).is_empty());
}

#[test]
fn a_taken_item_stays_taken_and_a_reopened_one_open() {
    let dir = TestDir::new("previews");
    kept(&dir, true).resolve(&resolve(true), END).unwrap();
    let mut store = restart(&dir);
    assert!(refused(store.resolve(&resolve(true), END)));
    store.resolve(&resolve(false), END).unwrap();
    assert!(!restart(&dir).list(None, END)[0].items[0].done);
}

#[test]
fn an_end_that_was_not_noted_counts_from_the_last_write() {
    let dir = TestDir::new("previews");
    kept(&dir, false);
    // A terminal that still runs keeps its preview open.
    let mut alive = Store::load(dir.to_path_buf());
    alive.restored(|id| id == "t1");
    assert_eq!(alive.list(None, 10 * EXPIRE_MS)[0].ended_ms, None);
    assert_eq!(restart(&dir).list(None, END)[0].ended_ms, Some(10));
}

#[test]
fn nothing_is_taken_when_it_cannot_be_recorded() {
    let dir = TestDir::new("previews");
    let previews = dir.join("previews");
    let mut store = kept(&previews, true);
    // A file in the place of the directory: no write gets through.
    std::fs::remove_dir_all(&previews).unwrap();
    std::fs::write(&previews, "").unwrap();
    assert!(refused(store.resolve(&resolve(true), END)));
    assert!(!store.list(None, END)[0].items[0].done);
    assert!(matches!(
        store.add(&issue("r1"), END),
        Err(AddError::Refused(_))
    ));
    assert_eq!(store.list(None, END)[0].items.len(), 1);
}

#[test]
fn a_damaged_or_unknown_file_is_lost_and_nothing_of_it_is_applied() {
    let dir = TestDir::new("previews");
    kept(&dir, true);
    let path = dir.join("r1.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let changed = |from: &str, to: &str| {
        assert!(text.contains(from), "{from} in {text}");
        text.replacen(from, to, 1)
    };
    let large = format!("\"diff\":\"{}\",\"kind\"", "x".repeat(MAX_DIFF + 1));
    for broken in [
        text[..text.len() / 2].to_owned(),
        changed("\"version\":1", "\"version\":0"),
        changed("\"created_ms\":0", "\"created_ms\":1001"),
        changed("\"ended_ms\":1000", "\"ended_ms\":1001"),
        changed("\"triggered\":true", "\"triggered\":true,\"narrowed\":true"),
        changed("\"saved_ms\"", "\"other\":1,\"saved_ms\""),
        changed("\"run\":\"r1\"", "\"run\":\"r2\""),
        changed("\"kind\"", &large),
    ] {
        std::fs::write(&path, broken).unwrap();
        let mut store = restart(&dir);
        let listed = store.list(None, END);
        assert!(listed[0].lost && listed[0].items.is_empty(), "{listed:?}");
        assert_eq!(listed[0].run, "r1");
        assert!(refused(store.resolve(&resolve(true), END)));
        assert_eq!(store.add(&issue("r1"), END), Err(AddError::NoRun));
        assert!(!store.take_warnings().is_empty());
    }
    // A period after its last change it is forgotten.
    assert!(restart(&dir).list(None, u64::MAX).is_empty());
    assert!(!path.exists());
}

#[test]
fn the_file_of_a_newer_version_is_lost_but_stays() {
    let dir = TestDir::new("previews");
    kept(&dir, true);
    let path = dir.join("r1.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let large = format!("\"version\":2,\"more\":\"{}\"", "x".repeat(MAX_FILE));
    for to in ["\"version\":2", "\"version\":2,\"more\":true", &large] {
        let newer = text.replacen("\"version\":1", to, 1);
        std::fs::write(&path, &newer).unwrap();
        let mut store = restart(&dir);
        assert!(refused(store.resolve(&resolve(true), END)));
        let listed = store.list(None, u64::MAX);
        assert!(listed[0].lost && listed[0].items.is_empty(), "{listed:?}");
        // Nor does it go to make room.
        for n in 0..=MAX_RUNS as u64 {
            let mut triggered = run(&format!("n{n}"));
            triggered.triggered = true;
            store.start(triggered, n).unwrap();
        }
        restart(&dir);
        assert!(std::fs::read_to_string(&path).unwrap() == newer);
    }
}

#[test]
fn items_the_declaration_refuses_make_the_file_lost() {
    let dir = TestDir::new("previews");
    let mut store = Store::load(dir.to_path_buf());
    let mut triggered = run("r1");
    triggered.triggered = true;
    triggered.declared[0].title_prefix = Some("[bot] ".into());
    triggered.declared[0].labels = vec!["auto".into()];
    store.start(triggered, 0).unwrap();
    store.add(&issue("r1"), 10).unwrap();
    let path = dir.join("r1.json");
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(!restart(&dir).list(None, 10)[0].lost);
    for (from, to) in [
        ("\"[bot] T\"", "\"T\""),
        (
            "\"body\":\"\",\"labels\":[\"auto\"]",
            "\"body\":\"\",\"labels\":[]",
        ),
        ("\"max\":3", "\"max\":0"),
        (
            "\"kind\":\"create_issue\",\"title\"",
            "\"kind\":\"add_comment\",\"title\"",
        ),
    ] {
        assert!(text.contains(from), "{from} in {text}");
        std::fs::write(&path, text.replacen(from, to, 1)).unwrap();
        let listed = restart(&dir).list(None, 10);
        assert!(listed[0].lost && listed[0].items.is_empty(), "{from}");
    }
}

#[test]
fn a_declared_label_the_agent_adds_does_not_cost_the_preview() {
    let dir = TestDir::new("previews");
    let mut store = Store::load(dir.to_path_buf());
    let mut triggered = run("r1");
    triggered.triggered = true;
    triggered.number = Some(12);
    triggered.declared[0].kind = SafeOutputKind::AddLabels;
    triggered.declared[0].labels = vec!["auto".into()];
    store.start(triggered, 0).unwrap();
    let add = SafeOutputAdd {
        tool: "add_labels".into(),
        arguments: json!({"labels": ["auto"]}),
        ..issue("r1")
    };
    store.add(&add, 10).unwrap();
    let listed = restart(&dir).list(None, 10);
    assert!(!listed[0].lost);
    assert_eq!(listed[0].items[0].labels, ["auto"]);
}

#[test]
fn a_clock_set_back_does_not_cost_the_preview() {
    let dir = TestDir::new("previews");
    let mut store = Store::load(dir.to_path_buf());
    let mut triggered = run("r1");
    triggered.triggered = true;
    store.start(triggered, 100).unwrap();
    store.add(&issue("r1"), 50).unwrap();
    assert_eq!(restart(&dir).list(None, 100)[0].items.len(), 1);
}

#[test]
fn only_previews_of_triggered_runs_are_kept_and_no_more_than_the_store_holds() {
    let dir = TestDir::new("previews");
    let mut store = Store::load(dir.to_path_buf());
    store.start(run("local"), 0).unwrap();
    let mut outside = run("../outside");
    outside.triggered = true;
    assert!(store.start(outside, 0).is_err());
    for n in 0..=MAX_RUNS as u64 {
        let mut triggered = run(&format!("r{n}"));
        triggered.triggered = true;
        store.start(triggered, n).unwrap();
    }
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), MAX_RUNS);
    // More files than that: the oldest go.
    std::fs::copy(dir.join("r1.json"), dir.join("r0.json")).unwrap();
    std::fs::write(dir.join("r5.tmp"), "half").unwrap();
    let listed = restart(&dir).list(None, 0);
    assert_eq!(listed.len(), MAX_RUNS);
    assert_eq!(std::fs::read_dir(&*dir).unwrap().count(), MAX_RUNS);
}
