use std::fs;
use std::io::Write;
use std::sync::mpsc;
use std::time::Duration;

use super::*;
use crate::test_dir::TestDir;

const LEGACY: &str = include_str!("../../../fixtures/codex-rollout.jsonl");
const PAGINATED: &str = include_str!("../../../fixtures/codex-rollout-paginated.jsonl");

/// A temp directory with a session file that holds `body`.
fn session(name: &str, body: &str) -> (TestDir, PathBuf) {
    let dir = TestDir::new(&format!("poimen-codex-transcript-{name}-"));
    let file = dir.join("rollout.jsonl");
    fs::write(&file, body).unwrap();
    (dir, file)
}

fn append(path: &Path, text: &str) {
    let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

fn line(kind: &str, payload: &str) -> String {
    format!("{{\"timestamp\":\"t\",\"type\":\"{kind}\",\"payload\":{payload}}}\n")
}

fn item(payload: &str) -> String {
    line("response_item", payload)
}

fn tracker(file: &Path) -> Tracker {
    let mut tracker = Tracker::new(file.to_path_buf());
    tracker.set_main_entries(true);
    tracker
}

/// The fields of the one `main` update.
#[derive(Debug, PartialEq)]
struct Main {
    tools: u32,
    usage: Vec<UsageSample>,
    message: Option<String>,
    prompt: Option<String>,
}

fn main(updates: &[Update]) -> Main {
    let found = updates.iter().find_map(|u| match u {
        Update::Main {
            calls,
            tools,
            usage,
            last_message,
            last_prompt,
        } => {
            assert!(calls.is_empty());
            Some(Main {
                tools: *tools,
                usage: usage.clone(),
                message: last_message.clone(),
                prompt: last_prompt.clone(),
            })
        }
        Update::MainEntries { .. } => None,
        other => panic!("unexpected update: {other:?}"),
    });
    found.expect("a main update")
}

/// The entries, `fresh` and `truncated` of the one `main_entries` update.
fn main_entries(updates: &[Update]) -> (&[Entry], bool, bool) {
    updates
        .iter()
        .find_map(|u| match u {
            Update::MainEntries {
                entries,
                fresh,
                truncated,
            } => Some((entries.as_slice(), *fresh, *truncated)),
            _ => None,
        })
        .expect("a main entries update")
}

fn blocks(entries: &[Entry]) -> Vec<(&str, Block)> {
    entries
        .iter()
        .map(|e| {
            assert_eq!(e.blocks.len(), 1);
            assert_eq!((&e.message_id, e.usage), (&None, None));
            (e.role.as_str(), e.blocks[0].clone())
        })
        .collect()
}

fn text(text: &str) -> Block {
    Block::Text { text: text.into() }
}

fn thinking(text: &str) -> Block {
    Block::Thinking { text: text.into() }
}

fn tool_use(id: &str, name: &str, input: &str) -> Block {
    Block::ToolUse {
        id: id.into(),
        name: name.into(),
        input: input.into(),
    }
}

fn tool_result(id: &str, text: &str) -> Block {
    Block::ToolResult {
        tool_use_id: id.into(),
        text: text.into(),
        is_error: false,
    }
}

#[test]
fn a_legacy_session_gives_its_messages_calls_and_usage() {
    let (_dir, file) = session("legacy", LEGACY);
    let mut tracker = tracker(&file);
    let updates = tracker.refresh();
    let (entries, fresh, truncated) = main_entries(&updates);
    assert!(fresh && !truncated);
    assert_eq!(
        blocks(entries),
        [
            ("user", text("List the files.")),
            ("assistant", thinking("I will list the directory.")),
            (
                "assistant",
                tool_use("call_1", "shell", r#"{"command":["ls"]}"#)
            ),
            ("user", tool_result("call_1", "Cargo.toml\nsrc\n")),
            ("assistant", text("Two entries: Cargo.toml and src.")),
        ]
    );
    let ids: Vec<_> = entries.iter().map(|e| e.uuid.as_str()).collect();
    assert_eq!(ids, ["codex-4", "codex-5", "codex-6", "codex-7", "codex-8"]);
    let models: Vec<_> = entries.iter().map(|e| e.model.as_deref()).collect();
    assert_eq!(
        models,
        [None, Some("gpt-5"), Some("gpt-5"), None, Some("gpt-5")]
    );
    assert_eq!(
        entries[0].timestamp.as_deref(),
        Some("2026-12-24T08:15:09.320Z")
    );
    assert_eq!(
        main(&updates),
        Main {
            tools: 1,
            usage: vec![UsageSample {
                id: "resp_1".into(),
                timestamp: Some("2026-12-24T08:15:13.100Z".into()),
                model: Some("gpt-5".into()),
                usage: Usage {
                    input: 200,
                    cache_read: 1000,
                    cache_creation: 0,
                    output: 80,
                },
            }],
            message: Some("Two entries: Cargo.toml and src.".into()),
            prompt: Some("List the files.".into()),
        }
    );
    assert!(tracker.refresh().is_empty());
}

#[test]
fn a_paginated_session_reads_the_completed_items_and_has_no_usage() {
    let (_dir, file) = session("paginated", PAGINATED);
    let mut tracker = tracker(&file);
    let updates = tracker.refresh();
    assert_eq!(
        blocks(main_entries(&updates).0),
        [
            ("user", text("Rename the module.")),
            ("assistant", text("Renamed it.")),
        ]
    );
    assert_eq!(
        main(&updates),
        Main {
            tools: 0,
            usage: Vec::new(),
            message: Some("Renamed it.".into()),
            prompt: Some("Rename the module.".into()),
        }
    );
    // A `user_message` is no prompt in this history mode; the text parts of an item are joined.
    append(
        &file,
        &line("event_msg", r#"{"type":"user_message","message":"legacy"}"#),
    );
    assert!(tracker.refresh().is_empty());
    append(
        &file,
        &line(
            "event_msg",
            r#"{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"one"},{"type":"image","url":"u"},{"type":"text","text":"two"}]}}"#,
        ),
    );
    assert_eq!(main(&tracker.refresh()).prompt.as_deref(), Some("one\ntwo"));
}

#[test]
fn lines_that_are_no_message_change_nothing() {
    let (_dir, file) = session("skipped", LEGACY);
    let mut tracker = tracker(&file);
    tracker.refresh();
    let skipped = [
        "not json\n".to_owned(),
        "[1,2]\n".to_owned(),
        "{\"type\":\"response_item\"}\n".to_owned(),
        line("something_new", "{}"),
        item(r#"{"type":"something_new","call_id":"c"}"#),
        item(r#"{"type":"message","role":"user","content":[{"type":"output_text","text":"u"}]}"#),
        item(
            r#"{"type":"message","role":"developer","content":[{"type":"output_text","text":"d"}]}"#,
        ),
        item(r#"{"type":"message","role":"assistant","content":[]}"#),
        item(r#"{"type":"reasoning","summary":[],"encrypted_content":"x"}"#),
        item(r#"{"type":"function_call","call_id":"c","arguments":"{}"}"#),
        item(r#"{"type":"function_call_output","output":"no call"}"#),
        line("event_msg", r#"{"type":"agent_message","message":"copy"}"#),
        line(
            "event_msg",
            r#"{"type":"item_completed","item":{"type":"AgentMessage","content":[{"type":"Text","text":"copy"}]}}"#,
        ),
        line(
            "event_msg",
            r#"{"type":"item_completed","item":{"type":"UserMessage","content":[{"type":"text","text":"copy"}]}}"#,
        ),
        line("event_msg", r#"{"type":"user_message","message":"  "}"#),
        line("token_usage_record", r#"{"response_id":"r","usage":{}}"#),
        line(
            "token_usage_record",
            r#"{"usage":{"input_tokens":1,"output_tokens":1}}"#,
        ),
    ];
    append(&file, &skipped.concat());
    assert_eq!(tracker.refresh(), []);
    // The next line is read as usual, and the skipped lines count for its id.
    append(
        &file,
        &item(
            r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"next"}]}"#,
        ),
    );
    let updates = tracker.refresh();
    let (entries, fresh, _) = main_entries(&updates);
    assert!(!fresh);
    let lines = LEGACY.lines().count() + skipped.len();
    assert_eq!(entries[0].uuid, format!("codex-{lines}"));
    assert_eq!(main(&updates).message.as_deref(), Some("next"));
}

#[test]
fn every_kind_of_tool_call_and_reasoning_is_mapped() {
    let body = [
        line("turn_context", r#"{"model":"m-1"}"#),
        item(
            r#"{"type":"reasoning","summary":[],"content":[{"type":"reasoning_text","text":"raw"}]}"#,
        ),
        item(
            r#"{"type":"custom_tool_call","call_id":"c1","name":"apply_patch","input":"*** Begin"}"#,
        ),
        item(
            r#"{"type":"custom_tool_call_output","call_id":"c1","output":[{"type":"input_text","text":"a"},{"type":"input_image","image_url":"u"},{"type":"input_text","text":"b"}]}"#,
        ),
        item(
            r#"{"type":"local_shell_call","call_id":null,"action":{"type":"exec","command":["ls"]}}"#,
        ),
        item(r#"{"type":"function_call","call_id":"c1","name":"again","arguments":"{}"}"#),
        line("turn_context", r#"{"model":"m-2"}"#),
        item(
            r#"{"type":"message","role":"assistant","content":[{"type":"output_text","text":"a"},{"type":"output_text","text":"b"}]}"#,
        ),
    ];
    let (_dir, file) = session("tools", &body.concat());
    let updates = tracker(&file).refresh();
    let (entries, ..) = main_entries(&updates);
    assert_eq!(
        blocks(entries),
        [
            ("assistant", thinking("raw")),
            ("assistant", tool_use("c1", "apply_patch", "*** Begin")),
            ("user", tool_result("c1", "a\nb")),
            (
                "assistant",
                tool_use(
                    "codex-4",
                    "local_shell",
                    r#"{"command":["ls"],"type":"exec"}"#
                )
            ),
            ("assistant", tool_use("c1", "again", "{}")),
            ("assistant", text("a\nb")),
        ]
    );
    assert_eq!(entries[1].model.as_deref(), Some("m-1"));
    assert_eq!(entries[5].model.as_deref(), Some("m-2"));
    assert_eq!(main(&updates).tools, 2, "c1 and codex-4");
}

#[test]
fn long_texts_and_inputs_are_cut() {
    let long = "x".repeat(TEXT_LIMIT + 1);
    let body = [
        line(
            "event_msg",
            &format!(r#"{{"type":"user_message","message":"{long}"}}"#),
        ),
        item(&format!(
            r#"{{"type":"function_call","call_id":"c","name":"n","arguments":"{long}"}}"#
        )),
        item(&format!(
            r#"{{"type":"function_call_output","call_id":"c","output":"{long}"}}"#
        )),
    ];
    let (_dir, file) = session("long", &body.concat());
    let updates = tracker(&file).refresh();
    let cut = |limit: usize| format!("{}…", "x".repeat(limit));
    assert_eq!(
        blocks(main_entries(&updates).0),
        [
            ("user", text(&cut(TEXT_LIMIT))),
            ("assistant", tool_use("c", "n", &cut(INPUT_LIMIT))),
            ("user", tool_result("c", &cut(TEXT_LIMIT))),
        ]
    );
    assert_eq!(main(&updates).prompt, Some(cut(TEXT_LIMIT)));
}

#[test]
fn entries_come_only_when_asked_for_and_the_first_read_keeps_the_newest() {
    let body: String = (0..501)
        .map(|i| {
            line(
                "event_msg",
                &format!(r#"{{"type":"user_message","message":"p{i}"}}"#),
            )
        })
        .collect();
    let (_dir, file) = session("limit", &body);
    let off = Tracker::new(file.clone()).refresh();
    assert!(matches!(off.as_slice(), [Update::Main { .. }]));
    let updates = tracker(&file).refresh();
    let (entries, fresh, truncated) = main_entries(&updates);
    assert!(fresh && truncated);
    assert_eq!(entries.len(), 500);
    assert_eq!(entries[0].uuid, "codex-1");
}

#[test]
fn a_file_that_was_truncated_or_replaced_starts_over() {
    let (dir, file) = session("restart", LEGACY);
    let mut tracker = tracker(&file);
    tracker.refresh();
    let prompt = line("event_msg", r#"{"type":"user_message","message":"again"}"#);
    fs::write(&file, &prompt).unwrap();
    for replace in [false, true] {
        if replace {
            // Another file of the same content and more takes the place.
            let other = dir.join("other");
            fs::write(&other, format!("{prompt}{}", "x\n".repeat(200))).unwrap();
            fs::rename(&other, &file).unwrap();
        }
        let updates = tracker.refresh();
        let (entries, fresh, _) = main_entries(&updates);
        assert!(fresh, "replaced: {replace}");
        assert_eq!(blocks(entries), [("user", text("again"))]);
        assert_eq!(entries[0].uuid, "codex-0");
        assert_eq!(
            main(&updates),
            Main {
                tools: 0,
                usage: Vec::new(),
                message: None,
                prompt: Some("again".into()),
            }
        );
    }
}

/// Receives until `done` accepts a value; panics when none comes.
fn wait<T: std::fmt::Debug>(rx: &mpsc::Receiver<T>, done: impl Fn(&T) -> bool) -> T {
    loop {
        let value = rx.recv_timeout(Duration::from_secs(10)).expect("an update");
        if done(&value) {
            return value;
        }
    }
}

#[test]
fn a_watch_reports_what_the_file_holds_and_gains() {
    let (_dir, file) = session("watch", LEGACY);
    let (tx, rx) = mpsc::channel();
    let handle = watch_with(&file, true, move |u| {
        let _ = tx.send(u);
    })
    .unwrap();
    let has = |wanted: &str| {
        let wanted = wanted.to_owned();
        move |u: &Update| {
            matches!(u, Update::MainEntries { entries, .. }
                if entries.iter().any(|e| e.blocks == [text(&wanted)]))
        }
    };
    wait(&rx, has("List the files."));
    append(
        &file,
        &line("event_msg", r#"{"type":"user_message","message":"more"}"#),
    );
    wait(&rx, has("more"));
    drop(handle);
}

#[test]
fn a_usage_watch_emits_the_totals_when_they_changed() {
    let (_dir, file) = session("usage", LEGACY);
    let (tx, rx) = mpsc::channel();
    let handle = watch_usage(&file, move |totals, samples| {
        let _ = tx.send((totals, samples.len()));
    })
    .unwrap();
    let totals = |input, output, cache_read| Totals {
        input,
        output,
        cache_read,
        cache_creation: 0,
    };
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).expect("totals"),
        (totals(200, 80, 1000), 1)
    );
    // A prompt changes no usage, so the next value is the one of the new record.
    append(
        &file,
        &line("event_msg", r#"{"type":"user_message","message":"more"}"#),
    );
    append(
        &file,
        &line(
            "token_usage_record",
            r#"{"response_id":"resp_2","usage":{"input_tokens":5,"cached_input_tokens":9,"output_tokens":2}}"#,
        ),
    );
    assert_eq!(
        rx.recv_timeout(Duration::from_secs(10)).expect("totals"),
        (totals(200, 82, 1009), 2)
    );
    drop(handle);
}
