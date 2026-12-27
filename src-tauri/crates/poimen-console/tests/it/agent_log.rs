//! `agents.log` (#2524): what the server records of writes, confirmations and grants, against an
//! in-process poimen-server, and what `poimen agent-log` prints of it. Unix-only.
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{
    AgentGrantAnswer, AgentStatus, ClientInfo, ClientKind, Event, EventsSubscribe, TerminalCreate,
};
use poimen_console::agent_log::{self, AgentLogArgs, Since};
use poimen_console::cli;
use poimen_console::mcp::Env;
use poimen_server::{Config, Server};
use serde_json::{Value, json};

use crate::agents_log::{lines, of};
use crate::serve_answered::serve_answered;
use crate::server_dir::ServerDir;

/// Text that must never reach the log, in a prompt, a command, a plan and a terminal name.
const SECRET: &str = "s3cret-marker";

struct Fixture {
    dir: ServerDir,
    client: Client,
    own: String,
    other: String,
    lead: String,
    sibling: String,
    remote: String,
}

fn report(client: &Client, terminal: &str, seq: u64, status: AgentStatus) {
    client
        .request(
            "terminal.report_agent",
            json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude"}),
        )
        .unwrap();
}

fn terminal(client: &Client, space: &str, by: Option<&str>) -> String {
    client
        .create_terminal(&TerminalCreate {
            space_id: space.to_owned(),
            name: Some(format!("name-{SECRET}")),
            command: Some(vec!["sh".into(), "-c".into(), "sleep 60".into()]),
            started_by: by.map(str::to_owned),
            ..Default::default()
        })
        .unwrap()
        .id
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-alog-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = |name: &str| {
        let path = dir.join(name).canonicalize().unwrap();
        client
            .create_space(name, &path.display().to_string())
            .unwrap()
            .id
    };
    let (own, other) = (space("work"), space("other"));
    let lead = terminal(&client, &own, None);
    let sibling = terminal(&client, &own, None);
    let remote = terminal(&client, &other, None);
    report(&client, &lead, 1, AgentStatus::Working);
    report(&client, &sibling, 1, AgentStatus::Idle);
    report(&client, &remote, 1, AgentStatus::Idle);
    Fixture {
        dir,
        client,
        own,
        other,
        lead,
        sibling,
        remote,
    }
}

fn app(client: &Client) -> Receiver<Event> {
    let stream = client
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            confirms: true,
            ..Default::default()
        })
        .unwrap();
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for event in stream.flatten() {
            if tx.send(event).is_err() {
                return;
            }
        }
    });
    rx
}

fn next<T>(rx: &Receiver<Event>, pick: impl Fn(&Event) -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let event = rx.recv_timeout(left).expect("the event in time");
        if let Some(found) = pick(&event) {
            return found;
        }
    }
}

fn confirm_id(e: &Event) -> Option<String> {
    match e {
        Event::AgentConfirmRequested { id, .. } => Some(id.clone()),
        _ => None,
    }
}

fn grant_id(e: &Event) -> Option<String> {
    match e {
        Event::AgentGrantRequested { id, .. } => Some(id.clone()),
        _ => None,
    }
}

fn call(f: &Fixture, tool: &str, args: Value, wait: Duration) -> Value {
    let env = Env {
        terminal_id: Some(&f.lead),
        home: None,
        confirm_wait: wait,
        events_dir: None,
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": tool, "arguments": args}});
    let mut out = Vec::new();
    serve_answered(&f.client, &env, format!("{msg}\n"), &mut out);
    let line = String::from_utf8(out).unwrap();
    serde_json::from_str::<Value>(line.lines().next().unwrap()).unwrap()["result"].clone()
}

fn ok(f: &Fixture, tool: &str, args: Value) {
    let r = call(f, tool, args, Duration::from_secs(30));
    assert_eq!(r["isError"], Value::Null, "{r}");
}

/// Once the prompt's dispatch is made, so the agent was seen idle, it reports `working`, which
/// ends the wait of `prompt_agent`.
fn work_soon(f: &Fixture, terminal: &str, seq: u64) {
    let (client, terminal) = (f.client.clone(), terminal.to_owned());
    thread::spawn(move || {
        until("dispatched", || {
            let terminals = client.list_terminals(None).unwrap();
            terminals
                .iter()
                .any(|t| t.id == terminal && t.dispatch.is_some())
        });
        report(&client, &terminal, seq, AgentStatus::Working);
    });
}

fn space(id: &str, name: &str) -> Value {
    json!({"id": id, "name": name})
}

#[test]
fn every_write_is_a_line_without_its_text_also_with_no_app() {
    let f = fixture("writes");
    let long = format!("{SECRET} ").repeat(500);
    work_soon(&f, &f.sibling, 2);
    ok(
        &f,
        "prompt_agent",
        json!({"terminal": f.sibling, "text": long}),
    );
    ok(
        &f,
        "start_shell",
        json!({"command": ["echo", SECRET], "env": {"TOKEN": SECRET}}),
    );
    let child = terminal(&f.client, &f.other, Some(&f.lead));
    ok(
        &f,
        "write_terminal",
        json!({"terminal": child, "text": SECRET}),
    );
    ok(&f, "stop_terminal", json!({"terminal": f.sibling}));

    let writes = of(&f.dir, "write");
    let actions: Vec<_> = writes.iter().map(|l| l["action"].clone()).collect();
    assert_eq!(
        actions,
        [
            "prompt_agent",
            "start_shell",
            "write_terminal",
            "stop_terminal"
        ]
    );
    let first = &writes[0];
    assert_eq!(first["caller"], f.lead.as_str());
    assert_eq!(first["space"], space(&f.own, "work"));
    assert_eq!(first["terminal"], f.sibling.as_str());
    assert_eq!(first["allowed_by"], "own_space");
    assert_eq!(first["text_len"], long.chars().count());
    assert_eq!(first["time"].as_str().unwrap().len(), 20);
    // Another space, but the caller's own terminal.
    assert_eq!(writes[2]["allowed_by"], "own_terminal");
    assert_eq!(writes[2]["space"], space(&f.other, "other"));
    let all = std::fs::read_to_string(f.dir.join("state").join("agents.log")).unwrap();
    assert!(!all.contains(SECRET), "{all}");
    let mode = std::fs::metadata(f.dir.join("state").join("agents.log")).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

#[test]
fn every_confirmation_is_a_line_with_its_answer() {
    let f = fixture("answers");
    let prompt = |wait| {
        let args = json!({"terminal": f.remote, "text": SECRET});
        call(&f, "prompt_agent", args, wait)
    };
    prompt(Duration::from_secs(30));
    let rx = app(&f.client);
    prompt(Duration::from_millis(200));
    next(&rx, confirm_id);
    for approve in [false, true] {
        thread::scope(|s| {
            s.spawn(|| prompt(Duration::from_secs(30)));
            let id = next(&rx, confirm_id);
            f.client.answer_agent_confirm(&id, approve).unwrap();
            if approve {
                work_soon(&f, &f.remote, 2);
            }
        });
    }
    // The line of the write is there when the app hears of it.
    next(&rx, |e| matches!(e, Event::AgentWrote { .. }).then_some(()));
    assert_eq!(of(&f.dir, "write")[0]["allowed_by"], "dialog");

    let asked = of(&f.dir, "confirmation");
    let answers: Vec<_> = asked.iter().map(|l| l["answer"].clone()).collect();
    assert_eq!(answers, ["no_app", "timeout", "declined", "approved"]);
    for line in &asked {
        assert_eq!(line["question"], "write");
        assert_eq!(line["action"], "prompt_agent");
        assert_eq!(line["caller"], f.lead.as_str());
        assert_eq!(line["space"], space(&f.other, "other"));
        assert_eq!(line["terminal"], f.remote.as_str());
        assert_eq!(line["text_len"], SECRET.len());
        assert!(!line.to_string().contains(SECRET));
    }
}

fn ask(f: &Fixture, wait_ms: u64) -> Value {
    json!({"caller_terminal_id": f.lead, "action": "start_shell", "space_id": f.other,
        "text": SECRET, "wait_ms": wait_ms})
}

fn open(f: &Fixture, method: &str, params: Value) -> String {
    let r = f.client.request(method, params).unwrap();
    r["pending"].as_str().unwrap().to_owned()
}

fn until(what: &str, mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !ready() {
        assert!(Instant::now() < deadline, "never {what}");
        thread::yield_now();
    }
}

#[test]
fn a_question_a_task_polls_is_one_line_however_it_ends() {
    let f = fixture("polled");
    let rx = app(&f.client);
    let answered = open(&f, "agent.confirm_open", ask(&f, 30_000));
    f.client.answer_agent_confirm(&answered, true).unwrap();
    let of_lead = |id: &str| json!({"caller_terminal_id": f.lead, "id": id});
    for _ in 0..2 {
        f.client
            .request("agent.confirm_take", of_lead(&answered))
            .unwrap();
    }
    let withdrawn = open(&f, "agent.confirm_open", ask(&f, 30_000));
    for _ in 0..2 {
        f.client
            .request("agent.confirm_withdraw", of_lead(&withdrawn))
            .unwrap();
    }
    // The sweeper times this one out; nobody takes it.
    open(&f, "agent.confirm_open", ask(&f, 100));
    until("timed out", || of(&f.dir, "confirmation").len() == 3);
    // A shutdown forgets this one.
    open(&f, "agent.confirm_open", ask(&f, 30_000));
    // And a held call, which must not get a second line as a timeout.
    let (client, held) = (f.client.clone(), ask(&f, 30_000));
    let holding = thread::spawn(move || {
        let _ = client.request("agent.confirm", held);
    });
    // The shutdown comes once the fifth question, the held one, is asked.
    for _ in 0..5 {
        next(&rx, confirm_id);
    }
    f.client.shutdown().unwrap();
    until("logged at the shutdown", || {
        of(&f.dir, "confirmation").len() == 5
    });
    drop(holding);
    let answers: Vec<_> = of(&f.dir, "confirmation")
        .iter()
        .map(|l| l["answer"].clone())
        .collect();
    assert_eq!(
        answers,
        ["approved", "withdrawn", "timeout", "withdrawn", "withdrawn"]
    );
}

fn request(f: &Fixture, duration_s: u64) -> Value {
    json!({"caller_terminal_id": f.lead, "plan": format!("{SECRET} ").repeat(300),
        "spaces": [f.other], "tools": ["prompt_agent"], "max_agents": 3, "duration_s": duration_s})
}

fn yes(id: String) -> AgentGrantAnswer {
    AgentGrantAnswer {
        id,
        approve: true,
        spaces: None,
        max_agents: Some(2),
        worktrees: None,
    }
}

/// Asks for a grant with a held call and answers it.
fn grant(f: &Fixture, rx: &Receiver<Event>, duration_s: u64, approve: bool) -> String {
    let (client, params) = (f.client.clone(), request(f, duration_s));
    let asking = thread::spawn(move || client.request("agent.grant_request", params).unwrap());
    let id = next(rx, grant_id);
    let answer = AgentGrantAnswer {
        approve,
        ..yes(id.clone())
    };
    f.client
        .request("agent.grant_answer", serde_json::to_value(answer).unwrap())
        .unwrap();
    asking.join().unwrap();
    id
}

#[test]
fn grant_requests_their_use_and_their_ends_are_lines() {
    let f = fixture("grants");
    let rx = app(&f.client);
    grant(&f, &rx, 600, false);
    let first = grant(&f, &rx, 600, true);
    work_soon(&f, &f.remote, 2);
    ok(
        &f,
        "prompt_agent",
        json!({"terminal": f.remote, "text": "go"}),
    );
    let used = of(&f.dir, "write").remove(0);
    assert_eq!(used["allowed_by"], "grant");
    assert_eq!(used["grant"], first.as_str());

    let asked = of(&f.dir, "grant_request");
    assert_eq!(asked[0]["answer"], "declined");
    assert_eq!(asked[0]["granted"], Value::Null);
    let line = &asked[1];
    assert_eq!(line["answer"], "approved");
    assert_eq!(line["caller"], f.lead.as_str());
    assert_eq!(
        line["plan_len"],
        request(&f, 1)["plan"].as_str().unwrap().len()
    );
    let granted = &line["granted"];
    assert_eq!(granted["id"], first.as_str());
    assert_eq!(granted["spaces"], json!([space(&f.other, "other")]));
    assert_eq!(granted["tools"], json!(["prompt_agent"]));
    assert_eq!(granted["max_agents"], 2);
    assert_eq!(granted["ends"].as_str().unwrap().len(), 20);

    // Replaced by a second grant, which the lead then revokes.
    let second = grant(&f, &rx, 600, true);
    let revoke = json!({"caller_terminal_id": f.lead});
    f.client.request("agent.grant_revoke", revoke).unwrap();
    let expiring = grant(&f, &rx, 1, true);
    until("expired", || of(&f.dir, "grant_end").len() == 3);
    let orphaned = grant(&f, &rx, 600, true);
    f.client.close_terminal(&f.lead).unwrap();
    until("ended with the lead", || of(&f.dir, "grant_end").len() == 4);

    let ends: Vec<_> = of(&f.dir, "grant_end")
        .iter()
        .map(|l| (l["grant"].clone(), l["reason"].clone()))
        .collect();
    let expected = [
        (first, "revoked"),
        (second, "revoked"),
        (expiring, "expired"),
        (orphaned, "lead_gone"),
    ]
    .map(|(id, why)| (json!(id), json!(why)));
    assert_eq!(ends, expected);
    let all = lines(&f.dir);
    assert!(!json!(all).to_string().contains(SECRET), "{all:?}");
}

#[test]
fn a_polled_grant_request_is_one_line_with_what_it_made() {
    let f = fixture("polled-grant");
    let _rx = app(&f.client);
    let of_lead = |id: &str| json!({"caller_terminal_id": f.lead, "id": id});
    let answer = |id: &str| {
        let answer = serde_json::to_value(yes(id.to_owned())).unwrap();
        f.client.request("agent.grant_answer", answer).unwrap();
    };
    let taken = open(&f, "agent.grant_open", request(&f, 600));
    answer(&taken);
    assert!(of(&f.dir, "grant_request").is_empty(), "nothing made yet");
    for _ in 0..2 {
        f.client
            .request("agent.grant_take", of_lead(&taken))
            .unwrap();
    }
    let dropped = open(&f, "agent.grant_open", request(&f, 600));
    answer(&dropped);
    f.client
        .request("agent.grant_withdraw", of_lead(&dropped))
        .unwrap();
    open(&f, "agent.grant_open", request(&f, 600));
    let unused = open(&f, "agent.grant_open", request(&f, 600));
    answer(&unused);
    f.client.shutdown().unwrap();
    until("logged at the shutdown", || {
        of(&f.dir, "grant_request").len() == 4
    });
    let lines = of(&f.dir, "grant_request");
    assert_eq!(lines[0]["granted"]["id"], taken.as_str());
    assert_eq!(lines[1]["answer"], "approved");
    assert_eq!(lines[1]["granted"], Value::Null);
    let mut at_shutdown: Vec<_> = lines[2..]
        .iter()
        .map(|l| l["answer"].as_str().unwrap().to_owned())
        .collect();
    at_shutdown.sort();
    assert_eq!(at_shutdown, ["approved", "withdrawn"]);
}

#[test]
fn a_notice_that_says_nothing_of_the_reason_is_unknown_and_a_full_log_rotates() {
    let f = fixture("old");
    let log = f.dir.join("state").join("agents.log");
    std::fs::write(&log, vec![b'x'; 256 * 1024]).unwrap();
    let notice = json!({"caller_terminal_id": f.lead, "action": "create_space",
        "space_id": f.own, "text": SECRET, "confirmed": true});
    f.client.request("agent.write_notice", notice).unwrap();
    assert_eq!(of(&f.dir, "write")[0]["allowed_by"], "unknown");
    let old = f.dir.join("state").join("agents.log.1");
    assert_eq!(std::fs::metadata(old).unwrap().len(), 256 * 1024);
}

#[test]
fn a_line_that_cannot_be_written_changes_nothing() {
    let f = fixture("unwritable");
    // A directory where the log should be.
    std::fs::create_dir_all(f.dir.join("state").join("agents.log")).unwrap();
    let rx = app(&f.client);
    grant(&f, &rx, 600, true);
    work_soon(&f, &f.remote, 2);
    ok(
        &f,
        "prompt_agent",
        json!({"terminal": f.remote, "text": "go"}),
    );
    thread::scope(|s| {
        s.spawn(|| {
            ok(
                &f,
                "start_shell",
                json!({"command": ["true"], "space": f.other}),
            )
        });
        // Outside the grant's tools, so it is asked about.
        let id = next(&rx, confirm_id);
        f.client.answer_agent_confirm(&id, true).unwrap();
    });
}

fn printed(dir: &std::path::Path, args: &AgentLogArgs, now: u64) -> Vec<String> {
    let mut out = Vec::new();
    agent_log::run(dir, args, now, &mut out).unwrap();
    let text = String::from_utf8(out).unwrap();
    text.lines().map(str::to_owned).collect()
}

#[test]
fn agent_log_prints_the_older_file_first_filtered_and_skips_broken_lines() {
    let tmp = tempfile::TempDir::new().unwrap();
    let dir = tmp.path();
    assert!(printed(dir, &AgentLogArgs::default(), 0).is_empty());
    let older = r#"{"time":"2026-01-01T10:00:00Z","event":"write","action":"prompt_agent","caller":"t1","space":{"id":"s1","name":"work"},"terminal":"t2","allowed_by":"grant","grant":"g1","text_len":7}"#;
    let request = r#"{"time":"2026-01-02T10:00:00Z","event":"grant_request","caller":"t3","spaces":[{"id":"s2","name":"o\u001bther"}],"answer":"declined","granted":null,"plan_len":3}"#;
    let end = r#"{"time":"2026-01-03T10:00:00Z","event":"grant_end","caller":"t1","spaces":[{"id":"s2","name":null}],"reason":"revoked","grant":"g1"}"#;
    std::fs::write(dir.join("agents.log.1"), format!("{older}\n")).unwrap();
    let mut newer = format!("{request}\nnot json\n[1]\n").into_bytes();
    newer.extend(b"\xff\xfe\n");
    newer.extend(format!("{end}\n{{\"time\":").into_bytes());
    std::fs::write(dir.join("agents.log"), newer).unwrap();

    let json = |args: AgentLogArgs| printed(dir, &AgentLogArgs { json: true, ..args }, 0);
    assert_eq!(json(AgentLogArgs::default()), [older, request, end]);
    let caller = |c: &str| AgentLogArgs {
        caller: Some(c.into()),
        ..Default::default()
    };
    assert_eq!(json(caller("t1")), [older, end]);
    let in_space = |s: &str| AgentLogArgs {
        space: Some(s.into()),
        ..Default::default()
    };
    assert_eq!(json(in_space("work")), [older]);
    assert_eq!(json(in_space("s2")), [request, end]);
    let since = |s: &str| AgentLogArgs {
        since: Some(Since::parse(s).unwrap()),
        ..Default::default()
    };
    assert_eq!(json(since("2026-01-02")), [request, end]);
    assert_eq!(json(since("2026-01-02T10:00Z")), [request, end]);
    assert_eq!(json(since("2026-01-02T10:00:01Z")), [end]);
    // An hour before 2026-01-03T10:30:00Z.
    let now = 1_767_436_200;
    let ago = AgentLogArgs {
        json: true,
        ..since("1h")
    };
    assert_eq!(printed(dir, &ago, now), [end]);

    let human = printed(dir, &AgentLogArgs::default(), 0);
    assert_eq!(
        human[0],
        "2026-01-01T10:00:00Z write action=prompt_agent caller=t1 space=work(s1) terminal=t2 \
         allowed_by=grant grant=g1 text_len=7"
    );
    assert!(human[1].contains("spaces=o?ther(s2)"), "{}", human[1]);
    assert!(human[2].contains("spaces=s2 "), "{}", human[2]);
}

#[test]
fn agent_log_arguments_are_checked_and_a_machine_is_refused() {
    let parse = |a: &[&str]| {
        let args: Vec<String> = a.iter().map(|s| s.to_string()).collect();
        cli::parse_invocation(&args).map(|i| i.command)
    };
    let all = parse(&[
        "agent-log",
        "--since",
        "2d",
        "--caller",
        "t1",
        "--space",
        "work",
        "--json",
    ]);
    assert_eq!(
        all,
        Ok(cli::Command::AgentLog(AgentLogArgs {
            since: Some(Since::Ago { secs: 172_800 }),
            caller: Some("t1".into()),
            space: Some("work".into()),
            json: true,
        }))
    );
    for bad in [
        &["agent-log", "--since", "soon"][..],
        &["agent-log", "--since", "ä"],
        &["agent-log", "--since"],
        &["agent-log", "t1"],
        &["agent-log", "--all"],
    ] {
        assert!(parse(bad).is_err(), "{bad:?}");
    }
    let refused = parse(&["--machine", "box", "agent-log"]).unwrap_err();
    assert!(refused.contains("this machine only"), "{refused}");
}
