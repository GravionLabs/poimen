use std::fs;

use serde_json::{Value, json};

use super::*;
use crate::test_dir::TestDir;

const LEGACY: &str = include_str!("../../fixtures/codex-rollout.jsonl");
const PAGINATED: &str = include_str!("../../fixtures/codex-rollout-paginated.jsonl");

fn file(root: &Path, day: &str, name: &str, body: &str) -> PathBuf {
    let dir = root.join(day);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    path
}

#[test]
fn the_root_is_below_the_home() {
    assert_eq!(
        sessions_root(Path::new("/h")),
        Path::new("/h/.codex/sessions")
    );
}

#[test]
fn session_files_are_the_rollouts_of_the_day_folders_newest_first() {
    let root = TestDir::new("poimen-codex-files-");
    let a = file(&root, "2025/12/31", "rollout-b.jsonl", "");
    let b = file(&root, "2026/01/02", "rollout-a.jsonl", "");
    let c = file(&root, "2026/01/02", "rollout-b.jsonl", "");
    let d = file(&root, "2026/02/01", "rollout-a.jsonl", "");
    file(&root, "2026/02/01", "rollout-z.jsonl.zst", "");
    file(&root, "2026/02/01", "notes.jsonl", "");
    file(&root, "2026/02", "rollout-shallow.jsonl", "");
    file(&root, "old/02/01", "rollout-other.jsonl", "");
    assert_eq!(session_files(&root).collect::<Vec<_>>(), [d, c, b, a]);
    assert_eq!(session_files(&root.join("missing")).count(), 0);
}

#[test]
fn the_thread_id_is_read_from_the_file_name() {
    let of = |name: &str| session_id_of(Path::new(name));
    let id = "019b5c2e-7a10-7c43-9d1e-5f0a6b7c8d90";
    let time = "rollout-2026-12-24T09-15-02";
    assert_eq!(of(&format!("{time}-{id}.jsonl")).as_deref(), Some(id));
    assert_eq!(of(&format!("{time}-{id}_r1.jsonl")).as_deref(), Some(id));
    for bad in [
        format!("{time}-{id}.jsonl.zst"),
        format!("{time}-.jsonl"),
        format!("{time}-a b.jsonl"),
        format!("{time}{id}.jsonl"),
        "rollout-short.jsonl".to_owned(),
        "history.jsonl".to_owned(),
    ] {
        assert_eq!(of(&bad), None, "{bad}");
    }
}

#[test]
fn locate_gives_the_newest_file_of_a_thread() {
    let root = TestDir::new("poimen-codex-locate-");
    file(
        &root,
        "2026/01/01",
        "rollout-2026-01-01T00-00-00-t1.jsonl",
        "",
    );
    let newest = file(
        &root,
        "2026/01/02",
        "rollout-2026-01-02T00-00-00-t1_r.jsonl",
        "",
    );
    file(
        &root,
        "2026/01/03",
        "rollout-2026-01-03T00-00-00-t2.jsonl",
        "",
    );
    assert_eq!(locate(&root, "t1"), Some(newest));
    assert_eq!(locate(&root, "t3"), None);
}

#[test]
fn the_meta_is_read_from_the_first_lines() {
    let root = TestDir::new("poimen-codex-meta-");
    let legacy = file(&root, ".", "legacy", LEGACY);
    assert_eq!(
        read_meta(&legacy),
        Some(Meta {
            id: "019b5c2e-7a10-7c43-9d1e-5f0a6b7c8d90".into(),
            cwd: "/w/repo".into(),
            timestamp: "2026-12-24T08:15:02.101Z".into(),
            source: Some("cli".into()),
            paginated: false,
        })
    );
    assert!(read_meta(&file(&root, ".", "paginated", PAGINATED)).is_some_and(|m| m.paginated));
    let meta = LEGACY.lines().next().unwrap();
    let fifth = file(
        &root,
        ".",
        "fifth",
        &format!("x\n{{}}\n{{}}\n{{}}\n{meta}\n"),
    );
    assert!(read_meta(&fifth).is_some());
    let sixth = file(
        &root,
        ".",
        "sixth",
        &format!("{}{meta}\n", "{}\n".repeat(5)),
    );
    assert_eq!(read_meta(&sixth), None);
    assert_eq!(read_meta(&root.join("missing")), None);
}

fn prompts(body: &str, paginated: bool) -> Vec<String> {
    body.lines()
        .filter_map(|l| user_text(&serde_json::from_str::<Value>(l).unwrap(), paginated))
        .collect()
}

#[test]
fn the_prompt_is_read_from_the_lines_of_its_history_mode() {
    assert_eq!(prompts(LEGACY, false), ["List the files."]);
    assert_eq!(prompts(PAGINATED, true), ["Rename the module."]);
    assert!(prompts(LEGACY, true).is_empty());
    assert!(prompts(PAGINATED, false).is_empty());
}

#[test]
fn the_context_before_the_request_is_dropped_and_an_empty_prompt_is_none() {
    let legacy = |message: &str| {
        let line = json!({"type": "event_msg",
            "payload": {"type": "user_message", "message": message}});
        user_text(&line, false)
    };
    assert_eq!(
        legacy("ctx\n## My request for Codex:\n do it \n").as_deref(),
        Some("do it")
    );
    assert_eq!(legacy("ctx\n## My request for Codex:\n"), None);
    let image = json!({"type": "event_msg", "payload": {"type": "item_completed",
        "item": {"type": "UserMessage", "content": [{"type": "image"}]}}});
    assert_eq!(user_text(&image, true), None);
}
