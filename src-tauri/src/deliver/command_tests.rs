use super::*;
use crate::test_dir::TestDir;

fn stop(when: &str) -> Request {
    Request::Stop { when: when.into() }
}

#[test]
fn a_stop_has_the_fields_of_the_command_schema() {
    let c = body(&stop("now"), "r1", "c1", "2026-11-26T10:00:00.000Z").unwrap();
    assert_eq!(
        c,
        json!({"v":1,"id":"c1","ts":"2026-11-26T10:00:00.000Z","run":"r1",
               "issuer":{"kind":"human","id":"poimen"},"type":"run.stop","when":"now"})
    );
}

#[test]
fn an_answer_carries_its_choice_only_when_there_is_one() {
    let with = Request::Answer {
        attention: "a1".into(),
        text: "Use option B".into(),
        choice: Some("b".into()),
    };
    let c = body(&with, "r1", "c1", "t").unwrap();
    assert_eq!(
        (c["type"].as_str(), c["attention"].as_str()),
        (Some("attention.answer"), Some("a1"))
    );
    assert_eq!(
        (c["text"].as_str(), c["choice"].as_str()),
        (Some("Use option B"), Some("b"))
    );
    let without = Request::Answer {
        attention: "a1".into(),
        text: "ok".into(),
        choice: None,
    };
    assert!(
        body(&without, "r1", "c1", "t")
            .unwrap()
            .get("choice")
            .is_none()
    );
}

#[test]
fn an_unknown_stop_mode_and_an_empty_answer_are_refused() {
    assert!(body(&stop("later"), "r1", "c1", "t").is_err());
    let empty = Request::Answer {
        attention: "a1".into(),
        text: "  ".into(),
        choice: None,
    };
    assert!(body(&empty, "r1", "c1", "t").is_err());
}

#[test]
fn the_request_comes_from_the_ui_json() {
    let r: Request =
        serde_json::from_value(json!({"type":"run.stop","when":"after-task"})).unwrap();
    assert_eq!(r, stop("after-task"));
    let r: Request =
        serde_json::from_value(json!({"type":"attention.answer","attention":"a","text":"t"}))
            .unwrap();
    assert!(matches!(r, Request::Answer { choice: None, .. }));
    assert!(serde_json::from_value::<Request>(json!({"type":"deliver.release"})).is_err());
}

#[test]
fn the_file_is_written_whole_under_its_final_name_and_leaves_no_temporary() {
    let dir = TestDir::new("command-write");
    let target = dir.join("r1.commands");
    let command = json!({"id": "c1", "type": "run.stop"});
    let path = write_atomic(&target, "c1", &command).unwrap();
    assert_eq!(path, target.join("c1.json"));
    let read: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    assert_eq!(read, command);
    let names: Vec<String> = std::fs::read_dir(&target)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(names, ["c1.json"]);
}

#[test]
fn a_second_write_of_a_command_id_replaces_the_first() {
    let dir = TestDir::new("command-twice");
    let target = dir.join("r1.commands");
    write_atomic(&target, "c1", &json!({"n": 1})).unwrap();
    let second = write_atomic(&target, "c1", &json!({"n": 2})).unwrap();
    // The rename replaces: one file per id, the latest content; no temporary stays.
    assert_eq!(std::fs::read_dir(&target).unwrap().count(), 1);
    assert!(std::fs::read_to_string(second).unwrap().contains("\"n\":2"));
}

#[test]
fn the_directory_is_next_to_the_run_file_of_the_directory_that_has_it() {
    let shared = TestDir::new("command-shared");
    let legacy = TestDir::new("command-legacy");
    std::fs::write(legacy.join("r1.jsonl"), "").unwrap();
    let dirs = [shared.to_path_buf(), legacy.to_path_buf()];
    assert_eq!(commands_dir(&dirs, "r1"), Some(legacy.join("r1.commands")));
    assert_eq!(commands_dir(&dirs, "r2"), None);
    assert_eq!(commands_dir(&dirs, "../r1"), None);
}

#[test]
fn send_writes_one_command_file_and_no_event_file() {
    let dir = TestDir::new("command-send");
    let run = dir.join("r1.jsonl");
    std::fs::write(&run, "").unwrap();
    let id = send(&[dir.to_path_buf()], "r1", &stop("after-task"), "t").unwrap();
    let file = dir.join("r1.commands").join(format!("{id}.json"));
    let command: Value = serde_json::from_str(&std::fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(command["id"], id.as_str());
    assert_eq!(command["issuer"]["kind"], "human");
    assert_eq!(std::fs::read_to_string(&run).unwrap(), "");
    let err = send(&[dir.to_path_buf()], "gone", &stop("now"), "t").unwrap_err();
    assert!(err.contains("gone"), "{err}");
}

#[test]
fn a_command_of_the_size_limit_is_written_and_a_larger_one_writes_nothing() {
    let dir = TestDir::new("command-size");
    let target = dir.join("r1.commands");
    // The file holds the text, its two quotes and the newline.
    let fits = "x".repeat(16384 - 3);
    let err = write_atomic(&target, "c1", &json!(format!("{fits}x"))).unwrap_err();
    assert!(err.to_string().contains("too long"), "{err}");
    assert!(!target.exists());
    let path = write_atomic(&target, "c2", &json!(fits)).unwrap();
    assert_eq!(std::fs::metadata(path).unwrap().len(), 16384);
}

#[test]
fn ids_are_valid_and_differ() {
    let a = new_id();
    assert_ne!(a, new_id());
    assert!(a.len() <= 128 && a.chars().next().unwrap().is_ascii_alphanumeric());
    assert!(
        a.chars()
            .all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    );
}
