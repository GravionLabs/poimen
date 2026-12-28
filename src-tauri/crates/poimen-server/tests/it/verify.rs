//! The verify of a report: the served server runs the project's `verify`, a shell script that
//! waits while `hold` exists and ends with the code in `code`, for a linked worktree of a
//! temporary repository. Never the user's server, home or repository.
//!
//! Unix-only like `schedule.rs`: the verify is a shell script.
#![cfg(unix)]
#![allow(clippy::disallowed_methods)] // Unix-only test: no console window to hide.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::verify::{Verify, VerifyStart, VerifyStarted, VerifyStatus};
use poimen_client::protocol::{Event, SpaceList, Terminal, TerminalStatus};
use poimen_core::{sandbox_roots, settings, trust};
use poimen_server::{Config, Dependencies, PtyHost};
use serde_json::{Value, json};

use crate::server_dir::ServerDir;
use crate::test_env;

mod send_back;

const LONG: Duration = Duration::from_secs(30);

/// The directories of one test; they outlive the servers started in it.
struct Dirs {
    root: PathBuf,
    dir: ServerDir,
}

impl Dirs {
    fn new() -> Self {
        let dir = ServerDir::new("poimen-ver-");
        let root = dir.canonicalize().unwrap();
        for sub in ["home", "repo/.poimen"] {
            std::fs::create_dir_all(root.join(sub)).unwrap();
        }
        // 30 numbered lines, so more than 20 are on the screen at the end.
        std::fs::write(
            root.join("job.sh"),
            "d=$(dirname \"$0\")\npwd >> \"$d/runs.log\"\n\
             while [ -e \"$d/hold\" ]; do sleep 0.05; done\n\
             i=1; while [ $i -le 30 ]; do echo \"line $i\"; i=$((i+1)); done\n\
             echo\necho job done\n\
             exit $(cat \"$d/code\" 2>/dev/null || echo 0)\n",
        )
        .unwrap();
        let d = Self { root, dir };
        d.config();
        d.git(&["init", "-q", "-b", "main", "."]);
        d.git(&["commit", "-q", "--allow-empty", "-m", "init"]);
        let tree = d.worktree();
        d.git(&[
            "worktree",
            "add",
            "-q",
            "-b",
            "task",
            tree.to_str().unwrap(),
        ]);
        d
    }

    fn git(&self, args: &[&str]) {
        let status = test_env::command("git", self.home())
            .current_dir(self.repo())
            .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
            .args(args)
            .status()
            .unwrap();
        assert!(status.success(), "git {args:?}");
    }

    fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    fn repo(&self) -> PathBuf {
        self.root.join("repo")
    }

    fn worktree(&self) -> PathBuf {
        self.root.join("tree")
    }

    fn command(&self) -> String {
        format!("sh '{}'", self.root.join("job.sh").display())
    }

    fn config(&self) {
        let path = settings::config_path(&self.home());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        // Without a layout the built-in one starts the real `claude` of this machine.
        let config = json!({"spaces": {"layout": {"panes": [{"name": "shell"}]}}});
        std::fs::write(path, config.to_string()).unwrap();
    }

    /// Writes the project file of the checkout `root`.
    fn project(root: &Path, text: &str) {
        std::fs::create_dir_all(root.join(".poimen")).unwrap();
        std::fs::write(root.join(".poimen/config.json"), text).unwrap();
    }

    fn trust(&self, text: &str) {
        let root = self.repo().display().to_string();
        settings::trust_project(&self.home(), &root, &trust::sha256_hex(text)).unwrap();
    }

    /// A trusted `verify` in the main checkout.
    fn verify(&self) {
        let text = json!({ "verify": self.command() }).to_string();
        Self::project(&self.repo(), &text);
        self.trust(&text);
    }

    fn file(&self, name: &str, text: &str) {
        std::fs::write(self.root.join(name), text).unwrap();
    }

    fn release(&self) {
        std::fs::remove_file(self.root.join("hold")).unwrap();
    }

    fn runs(&self) -> String {
        std::fs::read_to_string(self.root.join("runs.log")).unwrap_or_default()
    }

    fn start(&self) -> Env {
        self.start_with("run", Some(self.home()))
    }

    fn start_with(&self, run: &str, home: Option<PathBuf>) -> Env {
        // A host that does not start while `no-host` exists.
        let PtyHost::Launch(host) = crate::server_dir::pty_host(&self.root) else {
            panic!("the test host is a function");
        };
        let refuse = self.root.join("no-host");
        let config = Config {
            socket: self.root.join(run).join("server.sock"),
            scrollback: 100,
            home,
            pty_host: PtyHost::launch(move |start| match refuse.exists() {
                true => Err("no\nhost".into()),
                false => host(start),
            }),
            ..crate::server_dir::config_in(&self.root)
        };
        let dependencies = Dependencies {
            events_dir: Some(self.root.join("events")),
            ..Dependencies::default()
        };
        let server = ServerDir::bind_after_restart_with(&config, &dependencies);
        let sweep = Box::new(server.verify_sweeper());
        let (stop_tx, stopped) = mpsc::channel();
        server.on_shutdown(move || {
            let _ = stop_tx.send(());
        });
        self.dir.serve(server);
        let client = Client::new(&config.socket);
        let subscription = client.subscribe().unwrap();
        let (tx, events) = mpsc::channel();
        thread::spawn(move || {
            for event in subscription.flatten() {
                if tx.send(event).is_err() {
                    return;
                }
            }
        });
        Env {
            client,
            sweep,
            events,
            stopped,
        }
    }
}

struct Env {
    client: Client,
    sweep: Box<dyn Fn(u64) + Send + Sync>,
    events: Receiver<Event>,
    stopped: Receiver<()>,
}

impl Env {
    fn request(&self, method: &str, params: Value) -> Value {
        self.client.request(method, params).unwrap()
    }

    /// A space on `cwd` with one shell; answers its terminal.
    fn space(&self, cwd: &Path) -> Terminal {
        self.request("space.create", json!({"name": "s", "cwd": cwd}));
        self.terminals().pop().unwrap()
    }

    fn terminals(&self) -> Vec<Terminal> {
        self.client.list_terminals(None).unwrap()
    }

    fn terminal(&self, id: &str) -> Option<Terminal> {
        self.terminals().into_iter().find(|t| t.id == id)
    }

    fn verify_of(&self, id: &str) -> Option<Verify> {
        self.terminal(id).unwrap().verify
    }

    /// `terminal.verify`.
    fn demand(&self, id: &str) -> VerifyStarted {
        let answer = self.request("terminal.verify", json!({"terminal_id": id}));
        serde_json::from_value(answer).unwrap()
    }

    fn report(&self, id: &str, outcome: &str) {
        self.request(
            "terminal.report_done",
            json!({"terminal_id": id, "outcome": outcome, "summary": "Done."}),
        );
    }

    /// The terminals of the tabs, in tab order.
    fn leaves(&self) -> Vec<String> {
        let list: SpaceList =
            serde_json::from_value(self.request("space.list", json!({}))).unwrap();
        list.tabs
            .iter()
            .flat_map(|t| t.root.terminal_ids())
            .map(str::to_owned)
            .collect()
    }

    /// The next `terminal.verify_changed`.
    fn changed(&self) -> Verify {
        loop {
            if let Event::TerminalVerifyChanged { verify, .. } = self
                .events
                .recv_timeout(LONG)
                .expect("a change of the verify")
            {
                return verify;
            }
        }
    }

    /// The next `terminal.verify_changed` that ends a verify.
    fn ended(&self) -> (String, Verify) {
        loop {
            if let Event::TerminalVerifyChanged {
                terminal_id,
                verify,
            } = self.events.recv_timeout(LONG).expect("the verify ends")
                && verify.status != VerifyStatus::Running
            {
                return (terminal_id, verify);
            }
        }
    }

    /// Waits for `terminal.closed` of `id`.
    fn closed(&self, id: &str) {
        loop {
            let event = self.events.recv_timeout(LONG).expect("terminal.closed");
            if matches!(&event, Event::TerminalClosed { terminal_id, .. } if terminal_id == id) {
                return;
            }
        }
    }

    fn shutdown(&self, keep: bool) {
        self.request("server.shutdown", json!({"keep_terminals": keep}));
        self.stopped.recv_timeout(LONG).expect("the shutdown");
    }
}

/// A held, running verify of a shell in the worktree: the reporter and the verify terminal.
fn running(d: &Dirs, env: &Env) -> (Terminal, String) {
    d.verify();
    d.file("hold", "");
    let reporter = env.space(&d.worktree());
    env.report(&reporter.id, "succeeded");
    let verify = env.verify_of(&reporter.id).expect("a verify");
    assert_eq!(verify.status, VerifyStatus::Running);
    let id = verify.terminal.expect("a verify terminal");
    (reporter, id)
}

#[test]
fn a_succeeded_report_runs_the_verify_in_the_worktree_and_closes_a_passed_one() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    // Stored as running before the terminal starts, then with its id.
    let (first, second) = (env.changed(), env.changed());
    assert_eq!(
        (first.status, first.terminal),
        (VerifyStatus::Running, None)
    );
    assert_eq!(second.terminal.as_ref(), Some(&id));

    let terminal = env.terminal(&id).unwrap();
    assert_eq!(terminal.name, "verify");
    assert_eq!(terminal.started_by.as_deref(), Some(reporter.id.as_str()));
    assert_eq!(terminal.space_id, reporter.space_id);
    assert_eq!(terminal.cwd, d.worktree().display().to_string());
    assert_eq!(terminal.args, ["-lc".to_owned(), d.command()]);
    assert_eq!(env.leaves(), [reporter.id.clone(), id.clone()]);
    let verify = env.verify_of(&reporter.id).unwrap();
    assert_eq!(verify.command, d.command());
    assert_eq!(verify.timeout_ms, 600_000);
    assert!(!verify.send_back && !verify.on_demand);

    d.release();
    let (of, verify) = env.ended();
    assert_eq!(of, reporter.id);
    assert_eq!(verify.status, VerifyStatus::Passed);
    assert_eq!(verify.exit_code, Some(0));
    assert!(verify.ended_at.is_some());
    assert_eq!(verify.tail.len(), 20, "{:?}", verify.tail);
    assert_eq!(verify.tail.last().unwrap(), "job done");
    assert!(verify.tail.iter().all(|l| !l.is_empty()));
    env.closed(&id);
    assert!(env.terminal(&id).is_none());
    assert_eq!(env.leaves(), std::slice::from_ref(&reporter.id));
    assert_eq!(env.verify_of(&reporter.id), Some(verify));
    assert_eq!(d.runs().trim(), d.worktree().display().to_string());
}

#[test]
fn a_failed_verify_keeps_its_tab_until_the_next_one() {
    let d = Dirs::new();
    let env = d.start();
    d.file("code", "3");
    let (reporter, id) = running(&d, &env);
    d.release();
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Failed);
    assert_eq!(verify.exit_code, Some(3));
    assert_eq!(verify.tail.last().unwrap(), "job done");
    assert_eq!(env.terminal(&id).unwrap().status, TerminalStatus::Exited);
    assert_eq!(env.leaves(), [reporter.id.clone(), id.clone()]);

    d.file("hold", "");
    env.request("terminal.dispatch", json!({"terminal_id": reporter.id}));
    env.report(&reporter.id, "succeeded");
    let next = env.verify_of(&reporter.id).unwrap();
    assert_eq!(next.status, VerifyStatus::Running);
    assert!(next.dispatch.is_some());
    let next = next.terminal.unwrap();
    assert!(env.terminal(&id).is_none(), "the earlier one is closed");
    assert_eq!(env.leaves(), [reporter.id.clone(), next]);
}

#[test]
fn the_sweep_times_a_verify_out_after_its_limit() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    let verify = env.verify_of(&reporter.id).unwrap();
    let limit = verify.started_at + verify.timeout_ms;

    (env.sweep)(limit);
    let status = env.verify_of(&reporter.id).unwrap().status;
    assert_eq!(status, VerifyStatus::Running);

    (env.sweep)(limit + 1);
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::TimedOut);
    assert_eq!(verify.exit_code, None);
    env.closed(&id);
    assert!(env.terminal(&id).is_none());
    assert_eq!(env.leaves(), std::slice::from_ref(&reporter.id));
    // The exit of the ended process changes nothing.
    env.request("ping", json!({}));
    assert_eq!(env.verify_of(&reporter.id), Some(verify));
}

#[test]
fn a_closed_verify_terminal_fails_the_verify() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    env.request("terminal.close", json!({"terminal_id": id}));
    (env.sweep)(env.verify_of(&reporter.id).unwrap().started_at);
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Failed);
    assert_eq!(verify.exit_code, None);
}

#[test]
fn a_verify_whose_reporter_is_closed_keeps_its_time_limit() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    let verify = env.verify_of(&reporter.id).unwrap();
    let limit = verify.started_at + verify.timeout_ms;
    env.request("terminal.close", json!({"terminal_id": reporter.id}));
    (env.sweep)(limit);
    assert!(env.terminal(&id).is_some());
    (env.sweep)(limit + 1);
    assert!(env.terminal(&id).is_none());
}

#[test]
fn a_verify_that_cannot_start_fails_with_the_error() {
    let d = Dirs::new();
    let env = d.start();
    d.verify();
    let reporter = env.space(&d.worktree());
    d.file("no-host", "");
    env.report(&reporter.id, "succeeded");
    let verify = env.verify_of(&reporter.id).unwrap();
    assert_eq!(verify.status, VerifyStatus::Failed);
    assert_eq!(verify.exit_code, None);
    assert_eq!(verify.terminal, None);
    assert_eq!(verify.tail.len(), 1, "{:?}", verify.tail);
    assert!(verify.tail[0].contains("no host"), "{:?}", verify.tail);
    assert_eq!(env.terminals().len(), 1);
}

#[test]
fn a_running_verify_goes_on_after_a_restart() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    env.shutdown(true);

    let env = d.start_with("next", Some(d.home()));
    let verify = env.verify_of(&reporter.id).expect("the verify is kept");
    assert_eq!(verify.status, VerifyStatus::Running);
    assert_eq!(verify.terminal.as_deref(), Some(id.as_str()));
    (env.sweep)(verify.started_at);
    let status = env.verify_of(&reporter.id).unwrap().status;
    assert_eq!(status, VerifyStatus::Running);
    d.release();
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Passed);
}

/// Restarts the server of a running verify with `change` made to its stored form.
fn restarted_with(d: &Dirs, env: Env, reporter: &str, change: (&str, Value)) -> Env {
    env.shutdown(true);
    let path = d.root.join("state/server.json");
    let mut state: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let terminals = state["terminals"].as_array_mut().unwrap();
    let stored = terminals.iter_mut().find(|t| t["id"] == reporter).unwrap();
    stored["verify"][change.0] = change.1;
    std::fs::write(&path, state.to_string()).unwrap();
    d.start_with("next", Some(d.home()))
}

#[test]
fn a_passed_verify_on_demand_keeps_its_terminal() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, id) = running(&d, &env);
    let env = restarted_with(&d, env, &reporter.id, ("on_demand", json!(true)));
    d.release();
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Passed);
    assert_eq!(env.terminal(&id).unwrap().status, TerminalStatus::Exited);
    assert_eq!(env.leaves(), [reporter.id.clone(), id]);
}

#[test]
fn a_verify_terminal_lost_over_a_restart_fails_the_verify() {
    let d = Dirs::new();
    let env = d.start();
    let (reporter, _) = running(&d, &env);
    let env = restarted_with(&d, env, &reporter.id, ("terminal", json!("t999")));
    (env.sweep)(env.verify_of(&reporter.id).unwrap().started_at);
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Failed);
    assert_eq!(verify.exit_code, None);
}

/// Reports `outcome` for `reporter`, a shell in the worktree, and checks that nothing runs.
fn nothing_runs(d: &Dirs, env: &Env, reporter: &Terminal, outcome: &str) {
    env.request("terminal.dispatch", json!({"terminal_id": reporter.id}));
    let before = env.terminals().len();
    env.report(&reporter.id, outcome);
    assert_eq!(env.verify_of(&reporter.id), None);
    assert_eq!(env.terminals().len(), before);
    assert_eq!(d.runs(), "");
}

#[test]
fn a_failed_or_cancelled_report_runs_nothing() {
    let d = Dirs::new();
    let env = d.start();
    d.verify();
    let reporter = env.space(&d.worktree());
    nothing_runs(&d, &env, &reporter, "failed");
    nothing_runs(&d, &env, &reporter, "cancelled");
}

#[test]
fn an_untrusted_or_changed_project_file_runs_nothing() {
    let d = Dirs::new();
    let env = d.start();
    let reporter = env.space(&d.worktree());
    Dirs::project(&d.repo(), &json!({ "verify": d.command() }).to_string());
    nothing_runs(&d, &env, &reporter, "succeeded");
    d.trust("{}");
    nothing_runs(&d, &env, &reporter, "succeeded");
}

#[test]
fn a_verify_of_the_worktree_copy_only_or_of_another_platform_runs_nothing() {
    let d = Dirs::new();
    let env = d.start();
    // Before the project files: a space on a repository with one asks for its trust.
    let reporter = env.space(&d.worktree());
    let copy = json!({ "verify": d.command() }).to_string();
    Dirs::project(&d.worktree(), &copy);
    d.trust(&copy);
    nothing_runs(&d, &env, &reporter, "succeeded");
    let other = r#"{"verify": {"windows": "exit 0"}}"#;
    Dirs::project(&d.repo(), other);
    d.trust(other);
    nothing_runs(&d, &env, &reporter, "succeeded");
}

#[test]
fn a_worktree_a_sandbox_could_write_runs_nothing() {
    let d = Dirs::new();
    let env = d.start();
    d.verify();
    let reporter = env.space(&d.worktree());
    let common = d.repo().join(".git");
    let roots = sandbox_roots::Roots {
        write: vec![d.worktree(), common.clone()],
        common: vec![common],
    };
    let settings = d.root.join("state/sandbox");
    sandbox_roots::record(&settings, &d.worktree(), roots, Vec::new()).unwrap();
    nothing_runs(&d, &env, &reporter, "succeeded");
}

#[test]
fn a_server_without_a_home_runs_nothing() {
    let d = Dirs::new();
    d.verify();
    let env = d.start_with("run", None);
    let cwd = d.worktree();
    env.request(
        "space.create",
        json!({"name": "s", "cwd": cwd, "layout": false}),
    );
    let spaces: SpaceList = serde_json::from_value(env.request("space.list", json!({}))).unwrap();
    env.request("terminal.create", json!({"space_id": spaces.spaces[0].id}));
    let reporter = env.terminals().pop().unwrap();
    nothing_runs(&d, &env, &reporter, "succeeded");
}

/// Asks for the verify of `id` and checks that `state` is the answer and nothing starts.
fn demand_starts_nothing(d: &Dirs, env: &Env, id: &str, state: VerifyStart) {
    let before = (env.terminals().len(), env.verify_of(id), d.runs());
    let answer = env.demand(id);
    assert_eq!((answer.state, answer.terminal), (state, None));
    assert_eq!((env.terminals().len(), env.verify_of(id), d.runs()), before);
}

#[test]
fn a_verify_on_demand_runs_like_that_of_a_report_and_stays_when_it_passed() {
    let d = Dirs::new();
    let env = d.start();
    // `return` would send a failed verify of a report back.
    let text = json!({"verify": d.command(), "verifyPolicy": "return"}).to_string();
    Dirs::project(&d.repo(), &text);
    d.trust(&text);
    d.file("hold", "");
    let pane = env.space(&d.worktree());

    let answer = env.demand(&pane.id);
    assert_eq!(answer.state, VerifyStart::Started);
    let id = answer.terminal.expect("the verify terminal");
    let verify = env.verify_of(&pane.id).unwrap();
    assert_eq!(verify.status, VerifyStatus::Running);
    assert_eq!(verify.terminal.as_ref(), Some(&id));
    assert!(verify.on_demand && !verify.send_back);
    assert_eq!(verify.dispatch, None);
    assert_eq!(verify.timeout_ms, 600_000);
    let terminal = env.terminal(&id).unwrap();
    assert_eq!(terminal.name, "verify");
    assert_eq!(terminal.cwd, d.worktree().display().to_string());
    assert_eq!(env.leaves(), [pane.id.clone(), id.clone()]);
    // While it is pending a second request starts nothing.
    let again = env.demand(&pane.id);
    assert_eq!((again.state, again.terminal), (VerifyStart::Running, None));
    assert_eq!(env.terminals().len(), 2);

    d.release();
    let (_, verify) = env.ended();
    assert_eq!(verify.status, VerifyStatus::Passed);
    assert_eq!(env.terminal(&id).unwrap().status, TerminalStatus::Exited);
    assert_eq!(env.leaves(), [pane.id.clone(), id.clone()]);

    // The next verify of the pane closes it.
    let next = env.demand(&pane.id).terminal.expect("the next one");
    assert!(env.terminal(&id).is_none(), "the earlier one is closed");
    assert_eq!(env.leaves(), [pane.id.clone(), next]);
}

#[test]
fn a_verify_on_demand_has_the_dispatch_of_a_report_on_the_latest_one_only() {
    let d = Dirs::new();
    let env = d.start();
    d.verify();
    let pane = env.space(&d.worktree());
    let dispatch = || {
        let answer = env.request("terminal.dispatch", json!({"terminal_id": pane.id}));
        answer["dispatch"].as_str().unwrap().to_owned()
    };
    let demanded = || {
        assert_eq!(env.demand(&pane.id).state, VerifyStart::Started);
        let dispatch = env.verify_of(&pane.id).unwrap().dispatch;
        env.ended();
        dispatch
    };
    let first = dispatch();
    // A dispatch without a report.
    assert_eq!(demanded(), None);
    env.report(&pane.id, "failed");
    assert_eq!(demanded(), Some(first));
    // The report is now on an earlier dispatch.
    dispatch();
    assert_eq!(demanded(), None);
}

#[test]
fn a_verify_on_demand_that_cannot_run_says_why_and_starts_nothing() {
    let d = Dirs::new();
    let env = d.start();
    let pane = env.space(&d.worktree());
    demand_starts_nothing(&d, &env, &pane.id, VerifyStart::None);
    Dirs::project(&d.repo(), r#"{"verify": {"windows": "exit 0"}}"#);
    demand_starts_nothing(&d, &env, &pane.id, VerifyStart::None);
    Dirs::project(&d.repo(), &json!({ "verify": d.command() }).to_string());
    demand_starts_nothing(&d, &env, &pane.id, VerifyStart::Untrusted);

    d.verify();
    let common = d.repo().join(".git");
    let roots = sandbox_roots::Roots {
        write: vec![d.worktree(), common.clone()],
        common: vec![common],
    };
    let settings = d.root.join("state/sandbox");
    sandbox_roots::record(&settings, &d.worktree(), roots, Vec::new()).unwrap();
    demand_starts_nothing(&d, &env, &pane.id, VerifyStart::Sandboxed);
}

#[test]
fn a_verify_on_demand_of_an_unknown_terminal_or_a_failed_start_is_an_error() {
    let d = Dirs::new();
    let env = d.start();
    d.verify();
    let pane = env.space(&d.worktree());
    let unknown = env
        .client
        .request("terminal.verify", json!({"terminal_id": "t999"}));
    assert!(unknown.is_err(), "{unknown:?}");

    d.file("no-host", "");
    let failed = env
        .client
        .request("terminal.verify", json!({"terminal_id": pane.id}))
        .unwrap_err();
    assert!(failed.to_string().contains("no host"), "{failed}");
    let verify = env.verify_of(&pane.id).unwrap();
    assert_eq!(verify.status, VerifyStatus::Failed);
    assert_eq!(env.terminals().len(), 1);
}
