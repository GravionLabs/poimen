use poimen_core::agent_events::Reducer;

use super::*;
use crate::test_dir::TestDir;

fn feed(dir: &TestDir) -> DenialFeed {
    let spec = DenialSpec {
        profile: "worktree".into(),
        cwd: dir.to_path_buf(),
        title: "triage".into(),
        events_dir: Some(dir.join("events")),
        file: dir.join("denials"),
        read: 0,
        added: vec![dir.join("added"), dir.join("never-there")],
    };
    DenialFeed::new(spec, "t1")
}

fn append(dir: &TestDir, text: &str) {
    let file = File::options()
        .create(true)
        .append(true)
        .open(dir.join("denials"));
    file.unwrap().write_all(text.as_bytes()).unwrap();
}

fn line(host: &str) -> String {
    format!("{{\"denied\":\"{host}\",\"port\":443}}\n")
}

/// The text of the only run file.
fn run_file(dir: &TestDir) -> String {
    let files: Vec<_> = std::fs::read_dir(dir.join("events"))
        .into_iter()
        .flatten()
        .flatten()
        .collect();
    match files.as_slice() {
        [] => String::new(),
        [file] => std::fs::read_to_string(file.path()).unwrap(),
        _ => panic!("more than one run file"),
    }
}

fn denied(dir: &TestDir) -> Vec<String> {
    run_file(dir)
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .filter_map(|e| e["sandbox"]["host"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_denied_host_is_one_event_of_a_run_with_host_port_profile_and_the_guide() {
    let dir = TestDir::new("sandbox-denials");
    let mut feed = feed(&dir);
    assert!(!feed.poll(), "no file yet");
    append(&dir, &line("evil.invalid").repeat(2));
    assert!(feed.poll());
    assert!(!feed.poll());
    let events: Vec<Value> = run_file(&dir)
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0]["type"], "run.started");
    assert_eq!(events[0]["profiles"][0], "sandbox@1");
    assert_eq!(events[0]["host"]["poimen.sandbox"], "t1");
    assert_eq!(events[0]["v"], 1);
    let denial = &events[1];
    assert_eq!(denial["type"], "sandbox.denied");
    assert_eq!(
        denial["sandbox"],
        json!({"host": "evil.invalid", "port": 443, "profile": "worktree"})
    );
    assert_eq!(denial["links"][0]["url"], GUIDE);
    feed.finish();
    assert!(!dir.join("denials").exists());
    let mut reducer = Reducer::new();
    for line in run_file(&dir).lines() {
        reducer.push_line(line);
    }
    let run = reducer.snapshot(0.0, &|_| true).unwrap();
    assert_eq!(run.state.status, "finished");
    let row = run.events.iter().find(|e| e.kind == "sandbox.denied");
    assert_eq!(row.unwrap().denied.as_ref().unwrap().host, "evil.invalid");
}

#[test]
fn a_file_the_process_added_is_removed_at_the_end_and_reported() {
    let dir = TestDir::new("sandbox-added");
    let feed = feed(&dir);
    std::fs::write(dir.join("added"), "x").unwrap();
    feed.finish();
    assert!(!dir.join("added").exists());
    let mut reducer = Reducer::new();
    for line in run_file(&dir).lines() {
        reducer.push_line(line);
    }
    let run = reducer.snapshot(0.0, &|_| true).unwrap();
    assert_eq!(run.state.status, "finished");
    let rows: Vec<_> = run.events.iter().filter(|e| e.kind == "progress").collect();
    assert_eq!(rows.len(), 1, "only of a file that was there");
    assert_eq!(rows[0].tone, "warning");
    let text = rows[0].text.as_ref().unwrap();
    let file = dir.join("added").display().to_string();
    assert!(
        text.starts_with("removed ") && text.contains(&file),
        "{text}"
    );
}

#[test]
fn a_half_line_waits_and_what_is_no_denial_is_passed_over() {
    let dir = TestDir::new("sandbox-denials-lines");
    let mut feed = feed(&dir);
    let whole = line("a.test");
    let (start, rest) = whole.split_at(9);
    append(&dir, start);
    assert!(!feed.poll());
    append(&dir, rest);
    append(&dir, "not json\n{\"denied\":\"x y\",\"port\":1}\n");
    append(&dir, "{\"denied\":\"b.test\",\"port\":70000}\n");
    assert!(feed.poll());
    assert_eq!(denied(&dir), ["a.test"]);
}

#[test]
fn a_flood_is_read_in_bounded_turns_and_an_endless_line_is_dropped() {
    let dir = TestDir::new("sandbox-denials-flood");
    let mut feed = feed(&dir);
    append(&dir, &"x".repeat(3 * MAX_TURN));
    append(&dir, &format!("\"}}\n{}", line("after.test")));
    assert!(feed.poll());
    assert_eq!(feed.spec.read, MAX_TURN as u64, "one turn");
    while feed.poll() {}
    assert_eq!(denied(&dir), ["after.test"]);

    for n in 0..MAX_HOSTS * 2 {
        append(&dir, &line(&format!("h{n}.test")));
    }
    while feed.poll() {}
    assert_eq!(denied(&dir).len(), MAX_HOSTS);
    assert!(feed.spec.read <= MAX_READ);
}

#[test]
fn nothing_more_is_read_after_the_limit_of_the_file() {
    let dir = TestDir::new("sandbox-denials-limit");
    let mut feed = feed(&dir);
    append(&dir, &line("a.test").repeat(10_000));
    while feed.poll() {}
    // Up to the last whole line below the limit.
    assert!((MAX_READ - MAX_LINE as u64..=MAX_READ).contains(&feed.spec.read));
    assert_eq!(denied(&dir), ["a.test"]);
}

#[test]
fn a_follower_reads_what_is_left_and_finishes_the_run_when_dropped() {
    let dir = TestDir::new("sandbox-denials-follow");
    let spec = feed(&dir).spec;
    append(&dir, &line("late.test"));
    drop(follow(spec, "t1", &[]));
    assert_eq!(denied(&dir), ["late.test"]);
    assert!(run_file(&dir).contains("run.finished"));
}
