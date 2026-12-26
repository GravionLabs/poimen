//! `wait_agent`, `wait_any` and the report line while the verify of a report runs, against an
//! in-process poimen-server. The project's `verify` is a script that waits while `hold` exists and
//! exits with the code in `code`. Unix-only: the verify is a shell script.
#![cfg(unix)]

use crate::serve_answered::serve_answered;
use crate::server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::agent::holds_done;
use poimen_client::protocol::verify::{Verify, VerifyStatus};
use poimen_client::protocol::{AgentStatus, Terminal, TerminalCreate};
use poimen_console::mcp::Env;
use poimen_core::{settings, trust};
use poimen_server::{Config, Server};
use serde_json::{Value, json};

const LONG: Duration = Duration::from_secs(30);

struct Fixture {
    dir: ServerDir,
    client: Client,
    space: String,
    sweep: Box<dyn Fn(u64) + Send + Sync>,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-mcpv-{name}-"));
    let repo = dir.join("repo");
    let home = dir.join("home");
    std::fs::create_dir_all(repo.join(".poimen")).unwrap();
    let ok = crate::test_env::command("git", &repo)
        .arg("-C")
        .arg(&repo)
        .args(["init", "-q"])
        .output()
        .unwrap()
        .status
        .success();
    assert!(ok, "git init");
    let repo = repo.canonicalize().unwrap();
    let job = dir.join("job.sh");
    std::fs::write(
        &job,
        "d=$(dirname \"$0\")\nwhile [ -e \"$d/hold\" ]; do sleep 0.05; done\necho job done\n\
         exit $(cat \"$d/code\" 2>/dev/null || echo 0)\n",
    )
    .unwrap();
    std::fs::write(dir.join("hold"), "").unwrap();
    let project = json!({"verify": format!("sh '{}'", job.display())}).to_string();
    std::fs::write(repo.join(".poimen/config.json"), &project).unwrap();
    let user = settings::config_path(&home);
    std::fs::create_dir_all(user.parent().unwrap()).unwrap();
    // Without a layout the built-in one starts the real `claude` of this machine.
    let layout = json!({"spaces": {"layout": {"panes": [{"name": "shell"}]}}});
    std::fs::write(user, layout.to_string()).unwrap();
    let root = repo.display().to_string();
    settings::trust_project(&home, &root, &trust::sha256_hex(&project)).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir.join("state").join("history"),
        scrollback: 1000,
        home: Some(home),
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    let sweep = Box::new(server.verify_sweeper());
    dir.serve(server);
    let client = Client::new(&config.socket);
    let space = client.create_space("work", &root).unwrap().id;
    Fixture {
        dir,
        client,
        space,
        sweep,
    }
}

impl Fixture {
    fn terminal(&self, name: &str, script: &str, started_by: Option<&str>) -> String {
        self.client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                name: Some(name.into()),
                command: Some(vec!["sh".into(), "-c".into(), script.into()]),
                started_by: started_by.map(str::to_owned),
                ..Default::default()
            })
            .unwrap()
            .id
    }

    /// A lead that writes what is typed into it to `typed.txt`.
    fn lead(&self) -> String {
        let typed = self.dir.join("typed.txt");
        self.terminal("lead", &format!("cat > '{}'", typed.display()), None)
    }

    fn typed(&self) -> String {
        std::fs::read_to_string(self.dir.join("typed.txt")).unwrap_or_default()
    }

    fn status(&self, terminal: &str, seq: u64, status: AgentStatus) {
        self.client
            .request(
                "terminal.report_agent",
                json!({"terminal_id": terminal, "seq": seq, "status": status, "agent": "claude"}),
            )
            .unwrap();
    }

    /// A worker with a dispatch that reported `succeeded` and is `done`: its verify is held.
    fn reported(&self, name: &str, lead: Option<&str>) -> String {
        let id = self.terminal(name, "sleep 60", lead);
        self.status(&id, 1, AgentStatus::Working);
        self.client
            .request("terminal.dispatch", json!({"terminal_id": id}))
            .unwrap();
        self.client
            .request(
                "terminal.report_done",
                json!({"terminal_id": id, "outcome": "succeeded", "summary": "Shipped."}),
            )
            .unwrap();
        self.status(&id, 2, AgentStatus::Done);
        id
    }

    fn get(&self, id: &str) -> Terminal {
        let listed = self.client.list_terminals(None).unwrap();
        listed.into_iter().find(|t| t.id == id).unwrap()
    }

    fn read(&self, id: &str) -> bool {
        self.get(id).report.unwrap().notified
    }

    fn release(&self, code: u32) {
        std::fs::write(self.dir.join("code"), code.to_string()).unwrap();
        std::fs::remove_file(self.dir.join("hold")).unwrap();
    }

    fn call(&self, client: &Client, name: &str, args: Value) -> Value {
        call(client, self.dir.join("events"), name, args)
    }

    fn ask(&self, name: &str, args: Value) -> Value {
        self.call(&self.client, name, args)
    }
}

fn call(client: &Client, events: PathBuf, name: &str, args: Value) -> Value {
    let env = Env {
        terminal_id: None,
        home: None,
        confirm_wait: LONG,
        events_dir: Some(events),
    };
    let msg = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": {"name": name, "arguments": args}});
    let mut out = Vec::new();
    serve_answered(client, &env, format!("{msg}\n"), &mut out);
    let line = String::from_utf8(out).unwrap();
    let answer: Value = serde_json::from_str(line.lines().next().unwrap()).unwrap();
    answer["result"]["structuredContent"].clone()
}

fn eventually(what: &str, mut check: impl FnMut() -> bool) {
    let deadline = Instant::now() + LONG;
    while Instant::now() < deadline {
        if check() {
            return;
        }
        thread::yield_now();
    }
    panic!("{what}");
}

/// A socket between a wait and the server that tells when the wait has subscribed and read the
/// terminals, so what happens then reaches it as an event only.
struct Proxy {
    client: Client,
    read: Receiver<()>,
    mute: Arc<AtomicBool>,
    subscriptions: Arc<Mutex<Vec<UnixStream>>>,
}

impl Proxy {
    fn new(f: &Fixture) -> Self {
        let path = f.dir.join("run").join("proxy.sock");
        let server = f.client.socket().to_path_buf();
        let listener = UnixListener::bind(&path).unwrap();
        let (tx, read) = mpsc::channel();
        let mute = Arc::new(AtomicBool::new(false));
        let subscriptions = Arc::new(Mutex::new(Vec::new()));
        let subscribed = Arc::new(AtomicBool::new(false));
        let (muted, kept) = (mute.clone(), subscriptions.clone());
        thread::spawn(move || {
            for client in listener.incoming().flatten() {
                let server = UnixStream::connect(&server).unwrap();
                forward(client, server, &tx, &subscribed, &muted, &kept);
            }
        });
        Self {
            client: Client::new(path),
            read,
            mute,
            subscriptions,
        }
    }

    /// Ends the subscriptions of the waits, as a server does with one that fell behind.
    fn cut(&self) {
        self.mute.store(false, Ordering::SeqCst);
        for stream in self.subscriptions.lock().unwrap().drain(..) {
            let _ = stream.shutdown(Shutdown::Both);
        }
    }

    /// Starts the call and returns once it has subscribed and read the terminals.
    fn wait(&self, f: &Fixture, name: &'static str, args: Value) -> thread::JoinHandle<Value> {
        let (client, events) = (self.client.clone(), f.dir.join("events"));
        let waiting = thread::spawn(move || call(&client, events, name, args));
        self.read.recv_timeout(LONG).expect("the wait reads");
        waiting
    }
}

fn forward(
    client: UnixStream,
    server: UnixStream,
    read: &Sender<()>,
    subscribed: &Arc<AtomicBool>,
    mute: &Arc<AtomicBool>,
    subscriptions: &Arc<Mutex<Vec<UnixStream>>>,
) {
    // What the connection asked: 1 the subscription, 2 the terminals after it.
    let asked = Arc::new(Mutex::new(0));
    let (from, mut to) = (client.try_clone().unwrap(), server.try_clone().unwrap());
    let (kind, seen) = (asked.clone(), subscribed.clone());
    let (down, kept) = (client.try_clone().unwrap(), subscriptions.clone());
    thread::spawn(move || {
        for line in BufReader::new(from).lines().map_while(Result::ok) {
            if line.contains("\"events.subscribe\"") {
                *kind.lock().unwrap() = 1;
                kept.lock().unwrap().push(down.try_clone().unwrap());
            } else if line.contains("\"terminal.list\"") && seen.load(Ordering::SeqCst) {
                *kind.lock().unwrap() = 2;
            }
            if writeln!(to, "{line}").is_err() {
                break;
            }
        }
        let _ = to.shutdown(Shutdown::Both);
    });
    let (read, seen, mute) = (read.clone(), subscribed.clone(), mute.clone());
    let mut to = client;
    thread::spawn(move || {
        let mut answered = false;
        for line in BufReader::new(server).lines().map_while(Result::ok) {
            let kind = *asked.lock().unwrap();
            if kind == 1 && answered && mute.load(Ordering::SeqCst) {
                continue;
            }
            if writeln!(to, "{line}").is_err() {
                break;
            }
            if kind == 1 {
                seen.store(true, Ordering::SeqCst);
            } else if kind == 2 && !answered {
                let _ = read.send(());
            }
            answered = true;
        }
        let _ = to.shutdown(Shutdown::Both);
    });
}

#[test]
fn wait_agent_holds_a_done_until_the_verify_ends_and_returns_it() {
    let f = fixture("agent");
    let a = f.reported("a", None);

    let r = f.ask("wait_agent", json!({"terminal": a, "timeout_s": 0}));
    assert_eq!(r["status"], "done", "{r}");
    assert_eq!(r["timed_out"], true);
    assert_eq!(r["report"]["summary"], "Shipped.");
    assert_eq!(r["verify"]["status"], "running");
    assert_eq!(f.get(&a).report.unwrap().outcome, "succeeded");

    let proxy = Proxy::new(&f);
    let waiting = proxy.wait(&f, "wait_agent", json!({"terminal": a, "timeout_s": 30}));
    f.release(0);
    let r = waiting.join().unwrap();
    assert_eq!(r["status"], "done", "{r}");
    assert_eq!(r["timed_out"], false);
    assert_eq!(r["report"]["summary"], "Shipped.");
    assert_eq!(r["verify"]["status"], "passed");
    assert_eq!(r["verify"]["exit_code"], 0);
    assert!(r["verify"]["command"].as_str().unwrap().contains("job.sh"));
    let tail = r["verify"]["tail"].as_array().unwrap();
    assert!(tail.contains(&json!("job done")), "{r}");
}

#[test]
fn a_report_is_read_only_once_its_verify_ended() {
    let f = fixture("read");
    let lead = f.lead();
    f.status(&lead, 1, AgentStatus::Working);
    let a = f.reported("a", Some(&lead));
    f.ask("wait_agent", json!({"terminal": a, "timeout_s": 0}));
    assert!(!f.read(&a));
    f.release(0);
    let r = f.ask("wait_agent", json!({"terminal": a, "timeout_s": 30}));
    assert_eq!(r["verify"]["status"], "passed", "{r}");
    assert!(f.read(&a));
}

#[test]
fn wait_any_holds_a_done_until_the_verify_ends() {
    let f = fixture("any");
    let a = f.reported("a", None);
    let b = f.terminal("b", "sleep 60", None);
    f.status(&b, 1, AgentStatus::Working);

    let r = f.ask("wait_any", json!({"terminals": [a, b], "timeout_s": 0}));
    assert_eq!(r["timed_out"], true, "{r}");
    assert_eq!(r["fired"], Value::Null);
    assert_eq!(r["others"][0]["status"], "done");
    assert_eq!(r["others"][0]["verify"], "running");
    assert_eq!(r["others"][1].get("verify"), None);

    let proxy = Proxy::new(&f);
    let waiting = proxy.wait(
        &f,
        "wait_any",
        json!({"terminals": [a, b], "timeout_s": 30}),
    );
    f.release(1);
    let r = waiting.join().unwrap();
    assert_eq!(r["fired"]["terminal"], a.as_str(), "{r}");
    assert_eq!(r["fired"]["report"]["summary"], "Shipped.");
    assert_eq!(r["fired"]["verify"]["status"], "failed");
    assert_eq!(r["fired"]["verify"]["exit_code"], 1);
}

#[test]
fn an_agent_blocked_while_its_verify_runs_ends_both_waits() {
    let f = fixture("blocked");
    let lead = f.lead();
    f.status(&lead, 1, AgentStatus::Working);
    let a = f.reported("a", Some(&lead));
    let proxy = Proxy::new(&f);
    let one = proxy.wait(&f, "wait_agent", json!({"terminal": a, "timeout_s": 30}));
    let any = proxy.wait(&f, "wait_any", json!({"terminals": [a], "timeout_s": 30}));
    f.status(&a, 3, AgentStatus::Blocked);
    let (one, any) = (one.join().unwrap(), any.join().unwrap());
    assert_eq!(one["status"], "blocked", "{one}");
    assert_eq!(one["timed_out"], false);
    assert_eq!(one["verify"]["status"], "running");
    assert_eq!(any["fired"]["status"], "blocked", "{any}");
    assert_eq!(any["fired"]["verify"]["status"], "running");
    assert!(!f.read(&a));
}

#[test]
fn a_new_subscription_reads_the_verify_again() {
    let f = fixture("again");
    let a = f.reported("a", None);
    let proxy = Proxy::new(&f);
    let one = proxy.wait(&f, "wait_agent", json!({"terminal": a, "timeout_s": 30}));
    let any = proxy.wait(&f, "wait_any", json!({"terminals": [a], "timeout_s": 30}));
    // The end of the verify is lost with the old streams.
    proxy.mute.store(true, Ordering::SeqCst);
    f.release(0);
    eventually("the verify ends", || !f.get(&a).verify.unwrap().pending());
    proxy.cut();
    let (one, any) = (one.join().unwrap(), any.join().unwrap());
    assert_eq!(one["timed_out"], false, "{one}");
    assert_eq!(one["verify"]["status"], "passed");
    assert_eq!(any["timed_out"], false, "{any}");
    assert_eq!(any["fired"]["verify"]["status"], "passed");
}

#[test]
fn the_line_waits_for_the_verify_and_names_its_result() {
    for (code, said) in [(0, "verify passed"), (1, "verify failed (exit 1)")] {
        let f = fixture("line");
        let lead = f.lead();
        f.status(&lead, 1, AgentStatus::Idle);
        let a = f.reported("worker", Some(&lead));
        // The report and the call that starts the verify have returned with an idle lead.
        assert!(!f.read(&a));
        assert_eq!(f.typed(), "");
        f.release(code);
        let line = format!(
            "poimen: terminal {a} (worker) reported succeeded, {said}. Read it with wait_agent or read_agent."
        );
        eventually("the line", || f.typed().contains(&line));
    }
}

#[test]
fn the_line_names_a_verify_that_timed_out() {
    let f = fixture("late");
    let lead = f.lead();
    f.status(&lead, 1, AgentStatus::Idle);
    let a = f.reported("worker", Some(&lead));
    (f.sweep)(u64::MAX);
    let line = format!("terminal {a} (worker) reported succeeded, verify timed out.");
    eventually("the line", || f.typed().contains(&line));
}

#[test]
fn the_line_names_a_failed_verify_without_an_exit_code() {
    let f = fixture("lost");
    let lead = f.lead();
    f.status(&lead, 1, AgentStatus::Idle);
    let a = f.reported("worker", Some(&lead));
    let verify = f.get(&a).verify.unwrap().terminal.unwrap();
    f.client
        .request("terminal.close", json!({"terminal_id": verify}))
        .unwrap();
    (f.sweep)(f.get(&a).verify.unwrap().started_at);
    let line = format!("terminal {a} (worker) reported succeeded, verify failed. Read it");
    eventually("the line", || f.typed().contains(&line));
}

/// `holds_done` takes only an open verify of a dispatch, so a verify of no dispatch (one on
/// demand) holds no wait.
#[test]
fn only_an_open_verify_of_a_dispatch_holds_a_done() {
    let verify = |status, dispatch: Option<&str>| Verify {
        status,
        command: "make".into(),
        exit_code: None,
        tail: Vec::new(),
        terminal: None,
        started_at: 0,
        ended_at: None,
        timeout_ms: 1,
        dispatch: dispatch.map(str::to_owned),
        send_back: false,
        returns: 0,
        return_sent_at: None,
        on_demand: false,
    };
    assert!(holds_done(&verify(VerifyStatus::Running, Some("d1"))));
    assert!(holds_done(&verify(VerifyStatus::Returned, Some("d1"))));
    assert!(!holds_done(&verify(VerifyStatus::Running, None)));
    assert!(!holds_done(&verify(VerifyStatus::Passed, Some("d1"))));
}
