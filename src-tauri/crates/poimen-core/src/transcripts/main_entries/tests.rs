use super::*;
use crate::copilot;
use crate::test_dir::TestDir;
use crate::transcripts::{TEXT_LIMIT, open, project_dir_name, projects_root};
use std::io::Write;
use std::path::{Path, PathBuf};

const CONVERSATION: &str = concat!(
    r#"{"type":"user","uuid":"u1","timestamp":"2026-12-07T10:00:00Z","message":{"role":"user","content":"Fix it."}}"#,
    "\n",
    r#"{"type":"assistant","uuid":"a1","message":{"id":"m1","role":"assistant","content":[{"type":"thinking","thinking":"hm"},{"type":"text","text":"On it."},{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"ls"}}]}}"#,
    "\n",
    r#"{"type":"user","uuid":"u2","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"t1","content":"a.rs"}]}}"#,
    "\n",
);

/// A home with a Claude Code session file holding `text`, and that file.
fn claude(name: &str, text: &str) -> (TestDir, PathBuf) {
    let home = TestDir::new(&format!("poimen-main-entries-{name}-"));
    let file = projects_root(&home)
        .join(project_dir_name("/w/repo"))
        .join("s-1.jsonl");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    (home, file)
}

fn copilot(name: &str, text: &str) -> (TestDir, PathBuf) {
    let home = TestDir::new(&format!("poimen-main-entries-{name}-"));
    let file = copilot::sessions_root(&home)
        .join("c0")
        .join(copilot::EVENTS);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    (home, file)
}

fn follow(home: &Path, on: bool) -> Follow {
    open(home, "claude", "s-1", "/w/repo")
        .or_else(|_| open(home, "copilot", "c0", ""))
        .unwrap_or_else(|e| panic!("expected a follow, got {e:?}"))
        .with_main_entries(on)
}

fn append(file: &Path, text: &str) {
    let mut file = std::fs::OpenOptions::new().append(true).open(file).unwrap();
    file.write_all(text.as_bytes()).unwrap();
}

fn prompt(uuid: &str) -> String {
    format!(
        "{}\n",
        serde_json::json!({"type": "user", "uuid": uuid, "message": {"content": uuid}})
    )
}

fn prompts(uuids: std::ops::Range<usize>) -> String {
    uuids.map(|i| prompt(&format!("n{i}"))).collect()
}

/// The one `main_entries` update of `updates`, if any: entries, `fresh`, `truncated`.
fn main_entries(updates: Vec<Update>) -> Option<(Vec<Entry>, bool, bool)> {
    let mut found = updates.into_iter().filter_map(|u| match u {
        Update::MainEntries {
            entries,
            fresh,
            truncated,
        } => Some((entries, fresh, truncated)),
        _ => None,
    });
    let first = found.next();
    assert!(found.next().is_none(), "one update per refresh");
    first
}

/// [`main_entries`] with the uuids only.
fn uuids(updates: Vec<Update>) -> Option<(Vec<String>, bool, bool)> {
    main_entries(updates).map(|(e, f, t)| (e.into_iter().map(|e| e.uuid).collect(), f, t))
}

fn some(uuids: &[&str], fresh: bool) -> Option<(Vec<String>, bool, bool)> {
    Some((
        uuids.iter().map(|u| (*u).to_owned()).collect(),
        fresh,
        false,
    ))
}

#[test]
fn claude_messages_arrive_once_and_in_order_with_every_block() {
    let (home, file) = claude("claude", CONVERSATION);
    let mut follow = follow(&home, true);
    let (entries, fresh, truncated) = main_entries(follow.refresh()).unwrap();
    assert!(fresh && !truncated);
    assert_eq!(
        entries
            .iter()
            .map(|e| (e.uuid.as_str(), e.role.as_str()))
            .collect::<Vec<_>>(),
        [("u1", "user"), ("a1", "assistant"), ("u2", "user")]
    );
    assert!(matches!(
        &entries[1].blocks[..],
        [Block::Thinking { .. }, Block::Text { .. }, Block::ToolUse { name, .. }] if name == "Bash"
    ));
    assert!(matches!(&entries[2].blocks[..], [Block::ToolResult { text, .. }] if text == "a.rs"));
    assert!(follow.refresh().is_empty());
    append(&file, &prompt("u3"));
    assert_eq!(uuids(follow.refresh()), some(&["u3"], false));
}

#[test]
fn a_follower_that_did_not_ask_gets_none() {
    for (home, _file) in [
        claude("off-claude", CONVERSATION),
        copilot(
            "off-copilot",
            include_str!("../../../fixtures/copilot-events.jsonl"),
        ),
    ] {
        let updates = follow(&home, false).refresh();
        assert!(!updates.is_empty());
        assert_eq!(main_entries(updates), None);
    }
}

#[test]
fn claude_lines_that_are_no_conversation_are_left_out() {
    let mut text = String::new();
    for line in [
        r#"{"type":"user","uuid":"meta","isMeta":true,"message":{"content":"x"}}"#,
        r#"{"type":"assistant","uuid":"side","isSidechain":true,"message":{"content":[{"type":"text","text":"x"}]}}"#,
        r#"{"type":"user","uuid":"out","message":{"content":"<local-command-stdout>Set model</local-command-stdout>"}}"#,
        r#"{"type":"user","uuid":"err","message":{"content":[{"type":"text","text":"<local-command-stderr>no</local-command-stderr>"}]}}"#,
        r#"{"type":"user","uuid":"bash","message":{"content":"<bash-stdout>a</bash-stdout><bash-stderr></bash-stderr>"}}"#,
        r#"{"type":"system","uuid":"sys","content":"x"}"#,
        "not json",
        r#"{"type":"user","uuid":"kept","isSidechain":false,"message":{"content":"What does <bash-stdout> mean?"}}"#,
        r#"{"type":"assistant","uuid":"answer","message":{"content":[{"type":"text","text":"<bash-stdout> is a tag"}]}}"#,
    ] {
        text.push_str(line);
        text.push('\n');
    }
    let (home, _file) = claude("noise", &text);
    assert_eq!(
        uuids(follow(&home, true).refresh()),
        some(&["kept", "answer"], true)
    );
}

#[test]
fn the_first_read_holds_the_newest_500_and_later_ones_all() {
    let (home, file) = claude("limit", &prompts(0..501));
    let mut limited = follow(&home, true);
    let (first, fresh, truncated) = uuids(limited.refresh()).unwrap();
    assert!(fresh && truncated);
    assert_eq!(first.len(), 500);
    assert_eq!((first[0].as_str(), first[499].as_str()), ("n1", "n500"));

    append(&file, &prompts(501..1101));
    let (next, fresh, truncated) = uuids(limited.refresh()).unwrap();
    assert!(!fresh && !truncated);
    assert_eq!(next.len(), 600);

    let (home, _file) = claude("at-limit", &prompts(0..500));
    let (all, _, truncated) = uuids(follow(&home, true).refresh()).unwrap();
    assert_eq!((all.len(), truncated), (500, false));
}

#[test]
fn a_long_text_is_cut_at_the_limit() {
    let (home, _file) = claude("long", &prompt(&"x".repeat(TEXT_LIMIT + 1)));
    let (entries, ..) = main_entries(follow(&home, true).refresh()).unwrap();
    let Block::Text { text } = &entries[0].blocks[0] else {
        panic!("text");
    };
    assert_eq!(
        text.chars().count(),
        TEXT_LIMIT + 1,
        "the text and an ellipsis"
    );
    assert!(text.ends_with('…'));
}

#[test]
fn a_truncated_file_starts_the_list_over() {
    let (home, file) = claude("truncated", CONVERSATION);
    let mut follow = follow(&home, true);
    follow.refresh();
    std::fs::write(&file, prompt("new")).unwrap();
    assert_eq!(uuids(follow.refresh()), some(&["new"], true));
    append(&file, &prompt("next"));
    assert_eq!(uuids(follow.refresh()), some(&["next"], false));
    // Emptied: the list is empty too, and what comes next starts it.
    std::fs::write(&file, "").unwrap();
    assert_eq!(uuids(follow.refresh()), some(&[], true));
    assert_eq!(uuids(follow.refresh()), None);
    append(&file, &prompt("again"));
    assert_eq!(uuids(follow.refresh()), some(&["again"], true));
}

// Windows may give the new file the creation time of the one it replaces.
#[cfg(unix)]
#[test]
fn a_file_replaced_by_a_longer_one_starts_the_list_over() {
    let (home, file) = claude("replaced", &prompt("old"));
    let mut follow = follow(&home, true);
    assert_eq!(uuids(follow.refresh()), some(&["old"], true));
    let other = file.with_extension("new");
    std::fs::write(&other, prompts(0..3)).unwrap();
    std::fs::rename(&other, &file).unwrap();
    assert_eq!(uuids(follow.refresh()), some(&["n0", "n1", "n2"], true));
}

#[test]
fn copilot_messages_of_the_main_session_arrive_without_those_of_subagents() {
    let (home, file) = copilot(
        "copilot",
        include_str!("../../../fixtures/copilot-events.jsonl"),
    );
    let mut follow = follow(&home, true);
    let (entries, fresh, truncated) = main_entries(follow.refresh()).unwrap();
    assert!(fresh && !truncated);
    let ids: Vec<_> = entries.iter().map(|e| e.uuid.as_str()).collect();
    assert_eq!(ids[..4], ["e03", "e04", "e08", "e09"]);
    for of_subagent in ["e13", "e14", "e16", "e17", "e23", "e24"] {
        assert!(!ids.contains(&of_subagent), "{of_subagent}");
    }
    assert!(matches!(
        &entries[1].blocks[..],
        [Block::Thinking { .. }, Block::Text { .. }, Block::ToolUse { name, .. }, Block::ToolUse { .. }]
            if name == "Skill"
    ));
    assert!(matches!(
        &entries[3].blocks[..],
        [Block::ToolResult { text, is_error: true, .. }] if text == "Path does not exist"
    ));

    append(
        &file,
        concat!(
            r#"{"type":"assistant.message","data":{"content":"sub","parentToolCallId":"call_t1"},"id":"x1"}"#,
            "\n",
            r#"{"type":"assistant.message","data":{"content":"Done.","reasoningText":"ok"},"id":"x2"}"#,
            "\n"
        ),
    );
    let (entries, fresh, _) = main_entries(follow.refresh()).unwrap();
    assert!(!fresh);
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].uuid, "x2");
    assert!(matches!(
        &entries[0].blocks[..],
        [Block::Thinking { .. }, Block::Text { .. }]
    ));

    std::fs::write(
        &file,
        "{\"type\":\"user.message\",\"data\":{\"content\":\"hi\"},\"id\":\"y1\"}\n",
    )
    .unwrap();
    assert_eq!(uuids(follow.refresh()), some(&["y1"], true));
}

#[test]
fn the_update_is_called_main_entries_on_the_wire_and_counts_no_tokens() {
    let line = r#"{"type":"assistant","uuid":"a1","message":{"id":"m1","usage":{"input_tokens":5,"output_tokens":2},"content":[{"type":"text","text":"x"}]}}"#;
    let update = Update::MainEntries {
        entries: vec![claude_entry(line).unwrap()],
        fresh: true,
        truncated: false,
    };
    let wire = serde_json::to_value(&update).unwrap();
    assert_eq!(wire["kind"], "main_entries");
    assert_eq!(wire["entries"][0]["uuid"], "a1");
    assert_eq!(
        (&wire["fresh"], &wire["truncated"]),
        (&true.into(), &false.into())
    );
    let mut sum = crate::transcripts::UsageSum::default();
    assert!(!sum.apply(&update) && !sum.apply_json(&wire));
}
