//! Grants survive a `poimen-server` restart within their duration (ADR 0018 amendment, #1453):
//! a lead gets a grant, the server stops keeping its terminals, a second server on the same state
//! file adopts the lead's host and restores the grant with its id and end. A grant that ran out,
//! was revoked, or whose lead did not come back is not restored.
//!
//! The lead runs in the scripted fake host of `tests/it/adopt.rs` (an in-process endpoint speaking
//! the host protocol). Every server lives in a temp directory: no test touches the user's server.

use crate::server_dir::ServerDir;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use poimen_client::Client;
use poimen_client::protocol::host::{
    ClientMessage, HostMessage, HostStart, Size, parse_client_line, to_line,
};
use poimen_client::protocol::{
    AgentGrantAddWorktreeSpace, AgentGrantCheck, AgentGrantRequest, AgentGrantRevoke,
    AgentWriteAction, ClientInfo, ClientKind, Event, EventsSubscribe, GrantEndReason, GrantVerdict,
    TerminalCreate,
};
use poimen_client::transport::{Conn, Listener};
use poimen_server::{Config, PtyHost};
use serde_json::{Value, json};

const WAIT: Duration = Duration::from_secs(10);

struct Env {
    dir: ServerDir,
}

impl Env {
    fn new(name: &str) -> Self {
        let dir = ServerDir::new(&format!("poimen-grants-{name}-"));
        for d in ["work", "api"] {
            std::fs::create_dir_all(dir.join(d)).unwrap();
        }
        Self { dir }
    }

    /// Server number `n`: a socket of its own, the one state file all of them share.
    fn config(&self, n: u32, pty_host: PtyHost) -> Config {
        Config {
            socket: self.dir.join(format!("run{n}")).join("server.sock"),
            state_file: self.state_file(),
            history_dir: self.state_file().with_file_name("history"),
            scrollback: 100,
            home: None,
            pty_host,
        }
    }

    /// `(grant, event, reason)` of the lines of `agents.log` about a grant (#2524).
    fn grant_log(&self) -> Vec<(String, String, String)> {
        let log = self.state_file().with_file_name("agents.log");
        std::fs::read_to_string(log)
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str::<Value>(l).unwrap())
            .filter(|l| l["event"] != "grant_request")
            .map(|l| {
                let text = |k: &str| l[k].as_str().unwrap_or_default().to_owned();
                (text("grant"), text("event"), text("reason"))
            })
            .collect()
    }

    fn state_file(&self) -> PathBuf {
        self.dir.join("state").join("server.json")
    }

    fn state(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(self.state_file()).unwrap()).unwrap()
    }

    fn path(&self, name: &str) -> String {
        let p = self.dir.join(name);
        if cfg!(windows) {
            p.display().to_string()
        } else {
            p.canonicalize().unwrap().display().to_string()
        }
    }
}

fn start(dir: &ServerDir, config: &Config) -> (Client, Receiver<()>) {
    let server = ServerDir::bind_after_restart(config);
    let (tx, rx) = mpsc::channel();
    server.on_shutdown(move || {
        let _ = tx.send(());
    });
    dir.serve(server);
    (Client::new(&config.socket), rx)
}

/// One connection of the fake host: says `hello` and reads until the server goes, or ends on a
/// `kill` as a host does.
fn serve_peer(conn: Conn, endpoint: &Path) {
    let hello = HostMessage::Hello {
        host_version: 1,
        version: "fake".into(),
        pid: 1,
        child_pid: Some(2),
        size: Size { cols: 80, rows: 24 },
        endpoint: endpoint.to_path_buf(),
        seq: 0,
    };
    let _ = (&conn).write_all(&to_line(&hello));
    let mut lines = BufReader::new(conn);
    let mut line = String::new();
    while matches!(lines.read_line(&mut line), Ok(n) if n > 0) {
        if matches!(parse_client_line(&line), Ok(ClientMessage::Kill)) {
            let exit = HostMessage::Exit {
                code: None,
                tree: None,
            };
            let _ = std::fs::remove_file(endpoint);
            let _ = lines.get_ref().write_all(&to_line(&exit));
            return;
        }
        line.clear();
    }
}

/// A fake host per terminal. With `adoptable` it also answers the next server; without, it stops
/// listening once the first server is connected, so the next one cannot adopt it.
fn fake(adoptable: bool) -> PtyHost {
    PtyHost::launch(move |start: &HostStart| {
        let listener = Listener::bind(&start.endpoint).map_err(|e| e.to_string())?;
        let endpoint = start.endpoint.clone();
        thread::spawn(move || {
            let first = listener.accept().unwrap();
            if !adoptable {
                drop(listener);
                serve_peer(first, &endpoint);
                return;
            }
            let mut conn = Ok(first);
            // The first server, the next one, then the guard of the test, which ends the host.
            while let Ok(next) = conn {
                let endpoint = endpoint.clone();
                thread::spawn(move || serve_peer(next, &endpoint));
                conn = listener.accept();
            }
        });
        Ok(())
    })
}

/// A host the second server must not start: adopted terminals already have theirs.
fn no_new_host() -> PtyHost {
    PtyHost::launch(|_: &HostStart| Err("no host is started on adoption".into()))
}

struct Lead {
    lead: String,
    work: String,
    api: String,
}

fn lead(client: &Client, env: &Env) -> Lead {
    let work = client.create_space("work", &env.path("work")).unwrap().id;
    let api = client.create_space("api", &env.path("api")).unwrap().id;
    let lead = client
        .create_terminal(&TerminalCreate {
            space_id: work.clone(),
            name: Some("lead".into()),
            command: Some(vec!["fake-agent".into()]),
            ..Default::default()
        })
        .unwrap()
        .id;
    Lead { lead, work, api }
}

/// The lead's grant over both spaces, confirmed by a stand-in for the app; returns its id.
fn grant(client: &Client, l: &Lead) -> String {
    let events = client
        .subscribe_with(EventsSubscribe {
            client: Some(ClientInfo {
                kind: ClientKind::App,
                pid: std::process::id(),
            }),
            confirms: true,
            ..Default::default()
        })
        .unwrap();
    let app = client.clone();
    let answered = thread::spawn(move || {
        for event in events.flatten() {
            if let Event::AgentGrantRequested { id, .. } = event {
                app.request("agent.grant_answer", json!({"id": id, "approve": true}))
                    .unwrap();
                return;
            }
        }
    });
    let request: AgentGrantRequest = serde_json::from_value(json!({
        "caller_terminal_id": l.lead,
        "plan": "ship the milestone overnight",
        "spaces": [l.work, l.api],
        "tools": ["start_agent", "prompt_agent"],
        "max_agents": 2,
        "worktrees": true,
        "duration_s": 3600,
    }))
    .unwrap();
    let result = client.request_agent_grant(&request, WAIT).unwrap();
    answered.join().unwrap();
    assert!(result.granted, "{result:?}");
    result.grant.unwrap().id
}

fn check(client: &Client, lead: &str, space: &str) -> GrantVerdict {
    check_held(client, lead, space, None)
}

/// [`check`] for a lead whose run records the grant `held` (#1454).
fn check_held(client: &Client, lead: &str, space: &str, held: Option<&str>) -> GrantVerdict {
    client
        .check_agent_grant(&AgentGrantCheck {
            caller_terminal_id: lead.into(),
            action: AgentWriteAction::PromptAgent,
            space_id: space.into(),
            grant: held.map(str::to_owned),
            worktree: false,
        })
        .unwrap()
}

/// The grants of the state file that are active, not kept as ended (#1454).
fn active(state: &Value) -> Vec<Value> {
    let all = state.get("grants").and_then(Value::as_array).cloned();
    let active = all.unwrap_or_default().into_iter();
    active.filter(|g| g.get("ended").is_none()).collect()
}

fn ended(reason: GrantEndReason, id: &str) -> GrantVerdict {
    GrantVerdict::Ended {
        grant: id.into(),
        reason,
    }
}

fn end_line(id: &str, reason: &str) -> (String, String, String) {
    (id.into(), "grant_end".into(), reason.into())
}

fn stop(client: &Client, down: &Receiver<()>) {
    client.shutdown_keeping_terminals().unwrap();
    down.recv_timeout(WAIT).unwrap();
}

#[test]
fn a_grant_comes_back_with_its_id_and_end_after_a_restart() {
    let env = Env::new("restored");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    // On disk before the request answered, in the private state file.
    let state = env.state();
    assert_eq!(state["grants"][0]["id"], id.as_str(), "{state}");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(env.state_file())
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    let before = a.agent_grants().unwrap().grants;
    stop(&a, &a_down);

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    let after = b.agent_grants().unwrap().grants;
    assert_eq!(after.len(), 1, "{after:?}");
    assert_eq!(after[0].id, id);
    assert_eq!(after[0].expires_at, before[0].expires_at);
    assert_eq!(after[0].lead_terminal_id, l.lead);
    assert_eq!(after[0].max_agents, 2);
    assert!(after[0].worktrees, "the worktree line comes back too");
    assert_eq!(after[0].spaces.len(), 2);
    assert_eq!(
        check(&b, &l.lead, &l.api),
        GrantVerdict::Covered { grant: id }
    );
    assert_eq!(
        check(&b, "t-other", &l.api),
        GrantVerdict::NeedsConfirmation
    );
}

#[test]
fn a_revoked_grant_stays_revoked_after_a_restart() {
    let env = Env::new("revoked");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let revoke = AgentGrantRevoke {
        id: Some(id),
        caller_terminal_id: None,
    };
    let id = revoke.id.clone().unwrap();
    assert!(a.revoke_agent_grant(&revoke).unwrap());
    // Written before the revoke answered, kept as ended with its reason (#1454).
    let state = env.state();
    assert_eq!(active(&state), Vec::<Value>::new());
    assert_eq!(state["grants"][0]["ended"], "revoked", "{state}");
    stop(&a, &a_down);

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    assert!(b.agent_grants().unwrap().grants.is_empty());
    assert_eq!(check(&b, &l.lead, &l.work), GrantVerdict::NeedsConfirmation);
    let held = Some(id.as_str());
    let verdict = check_held(&b, &l.lead, &l.work, held);
    assert_eq!(verdict, ended(GrantEndReason::Revoked, &id));
    let logged = env.grant_log();
    assert_eq!(logged, [end_line(&id, "revoked")], "not logged again");
}

#[test]
fn a_grant_that_ran_out_during_the_downtime_is_not_restored() {
    let env = Env::new("expired");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    stop(&a, &a_down);
    // The downtime outlasts the grant: its end is now in the past by the wall clock.
    let mut state = env.state();
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    state["grants"][0]["expires_at"] = json!(now_ms - 1000);
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    assert_eq!(b.list_terminals(None).unwrap().len(), 1, "the lead is back");
    assert!(b.agent_grants().unwrap().grants.is_empty());
    assert_eq!(check(&b, &l.lead, &l.work), GrantVerdict::NeedsConfirmation);
    assert_eq!(
        active(&env.state()),
        Vec::<Value>::new(),
        "the file drops it"
    );
    let verdict = check_held(&b, &l.lead, &l.work, Some(&id));
    assert_eq!(verdict, ended(GrantEndReason::Expired, &id), "and says why");
    assert_eq!(env.grant_log(), [end_line(&id, "expired")]);
}

#[test]
fn a_grant_whose_lead_was_not_adopted_is_not_restored() {
    let env = Env::new("lead-gone");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(false)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    stop(&a, &a_down);
    crate::adopt::forget_hosts(&env.state_file());

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    assert!(b.agent_grants().unwrap().grants.is_empty());
    assert_eq!(check(&b, &l.lead, &l.work), GrantVerdict::NeedsConfirmation);
    let verdict = check_held(&b, &l.lead, &l.work, Some(&id));
    assert_eq!(verdict, ended(GrantEndReason::LeadGone, &id));
    assert_eq!(env.grant_log(), [end_line(&id, "lead_gone")]);
}

/// An ended grant is kept for a day past its end, then forgotten (#1454).
#[test]
fn an_ended_grant_is_forgotten_a_day_after_its_end() {
    let env = Env::new("ended-old");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let revoke = AgentGrantRevoke {
        id: Some(id.clone()),
        caller_terminal_id: None,
    };
    assert!(a.revoke_agent_grant(&revoke).unwrap());
    stop(&a, &a_down);
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let mut state = env.state();
    state["grants"][0]["expires_at"] = json!(now_ms - 25 * 3600 * 1000);
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    let verdict = check_held(&b, &l.lead, &l.work, Some(&id));
    assert_eq!(verdict, GrantVerdict::Lost { grant: id });
    assert_eq!(env.state().get("grants"), None, "dropped from the file");
}

/// A grant the server knows nothing of is `lost` (#1454): a damaged state file, a grant this
/// server would not give, an id nobody was given. An active grant of the id is never lost.
#[test]
fn a_grant_the_server_does_not_know_is_lost() {
    let env = Env::new("lost");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let lost = |id: &str| GrantVerdict::Lost { grant: id.into() };
    assert_eq!(
        check_held(&a, &l.lead, "s-outside", Some("grant-x")),
        lost("grant-x")
    );
    // Covered wins over the record (the grant has both spaces); the id of a live grant of
    // another lead only asks.
    let covered = GrantVerdict::Covered { grant: id.clone() };
    assert_eq!(check_held(&a, &l.lead, &l.api, Some("grant-x")), covered);
    let other = check_held(&a, "t-other", &l.api, Some(&id));
    assert_eq!(other, GrantVerdict::NeedsConfirmation);
    stop(&a, &a_down);
    // A newer server's field makes the grants unreadable: none come back, none is ended.
    let mut state = env.state();
    state["grants"][0]["narrowed_by"] = json!("a newer server");
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    assert!(b.agent_grants().unwrap().grants.is_empty());
    assert_eq!(check_held(&b, &l.lead, &l.api, Some(&id)), lost(&id));
    assert_eq!(check(&b, &l.lead, &l.api), GrantVerdict::NeedsConfirmation);
}

#[test]
fn a_restored_grant_loses_the_spaces_that_are_gone() {
    let env = Env::new("space-gone");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    stop(&a, &a_down);
    // The api space went while no server ran.
    let mut state = env.state();
    let spaces = state["spaces"].as_array_mut().unwrap();
    spaces.retain(|s| s["id"] != l.api.as_str());
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    let after = b.agent_grants().unwrap().grants;
    assert_eq!(after.len(), 1);
    let ids: Vec<&str> = after[0].spaces.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, [l.work.as_str()]);
    assert_eq!(
        check(&b, &l.lead, &l.work),
        GrantVerdict::Covered { grant: id }
    );
    assert_eq!(check(&b, &l.lead, &l.api), GrantVerdict::NeedsConfirmation);
}

/// An earlier version granted `create_space` (#2657): the stored grant comes back with its other
/// tools, and no check of `create_space` is covered by it.
#[test]
fn a_restored_grant_that_lists_create_space_never_covers_it() {
    let env = Env::new("create-space");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    stop(&a, &a_down);
    let mut state = env.state();
    state["grants"][0]["tools"] = json!(["prompt_agent", "create_space"]);
    std::fs::write(env.state_file(), state.to_string()).unwrap();

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    assert_eq!(b.agent_grants().unwrap().grants.len(), 1);
    assert_eq!(
        check(&b, &l.lead, &l.work),
        GrantVerdict::Covered { grant: id.clone() }
    );
    let create = AgentGrantCheck {
        caller_terminal_id: l.lead.clone(),
        action: AgentWriteAction::CreateSpace,
        space_id: l.work.clone(),
        grant: Some(id),
        worktree: false,
    };
    assert_eq!(
        b.check_agent_grant(&create).unwrap(),
        GrantVerdict::NeedsConfirmation
    );
}

/// A change of a stored grant at a time (ms since the epoch).
type Edit = fn(&mut Value, u64);

#[test]
fn a_stored_grant_no_request_could_get_is_not_restored() {
    let now_ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as u64;
    let edits: [(&str, Edit); 3] = [
        ("longer", |g, now| {
            g["expires_at"] = json!(now + 25 * 3600 * 1000)
        }),
        ("write", |g, _| g["tools"] = json!(["write_terminal"])),
        ("zero", |g, _| g["max_agents"] = json!(0)),
    ];
    for (name, edit) in edits {
        let env = Env::new(name);
        let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
        let l = lead(&a, &env);
        let id = grant(&a, &l);
        stop(&a, &a_down);
        let mut state = env.state();
        edit(&mut state["grants"][0], now_ms);
        std::fs::write(env.state_file(), state.to_string()).unwrap();

        let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
        assert!(b.agent_grants().unwrap().grants.is_empty(), "{name}");
        assert_eq!(
            check(&b, &l.lead, &l.work),
            GrantVerdict::NeedsConfirmation,
            "{name}"
        );
        let verdict = check_held(&b, &l.lead, &l.work, Some(&id));
        let lost = GrantVerdict::Lost { grant: id };
        assert_eq!(verdict, lost, "{name}: not restored, not ended");
    }
}

/// Once `server.shutdown` wrote the file for the next server, a revoke or a new grant would not
/// reach that file: it is refused instead of answered as done. A second link to the socket
/// reaches the stopping server after the socket path is removed.
#[cfg(unix)]
#[test]
fn a_revoke_after_the_shutdown_wrote_the_file_is_refused_not_lost() {
    let env = Env::new("revoke-stopping");
    let config = env.config(1, fake(true));
    let (a, a_down) = start(&env.dir, &config);
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let side = config.socket.with_file_name("side.sock");
    std::fs::hard_link(&config.socket, &side).unwrap();
    stop(&a, &a_down);

    let late = Client::new(&side);
    let revoke = AgentGrantRevoke {
        id: Some(id.clone()),
        caller_terminal_id: None,
    };
    let refused = format!("{:?}", late.revoke_agent_grant(&revoke).unwrap_err());
    assert!(refused.contains("shutting down"), "{refused}");
    let by_lead = AgentGrantRevoke {
        id: None,
        caller_terminal_id: Some(l.lead.clone()),
    };
    assert!(late.revoke_agent_grant(&by_lead).is_err());
    assert_eq!(env.state()["grants"][0]["id"], id.as_str());

    // The next server has what the refused revoke left: the grant.
    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    let after = b.agent_grants().unwrap().grants;
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, id);
}

/// `api` as a repository with a linked worktree `api-wt`, and a space on the worktree.
fn worktree_space(client: &Client, env: &Env) -> String {
    let git = |dir: &Path, args: &[&str]| {
        let ok = crate::test_env::command("git", dir)
            .arg("-C")
            .arg(dir)
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(args)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    };
    let api = env.dir.join("api");
    git(&api, &["init", "-q", "-b", "main"]);
    git(&api, &["commit", "-q", "--allow-empty", "-m", "init"]);
    let wt = env.dir.join("api-wt");
    git(
        &api,
        &["worktree", "add", "-q", "-b", "w1", wt.to_str().unwrap()],
    );
    client
        .create_space("api-wt", &env.path("api-wt"))
        .unwrap()
        .id
}

fn add_worktree(client: &Client, l: &Lead, grant: &str, space: &str) -> Result<(), String> {
    client
        .add_worktree_space_to_grant(&AgentGrantAddWorktreeSpace {
            caller_terminal_id: l.lead.clone(),
            grant: grant.into(),
            source_space_id: l.api.clone(),
            space_id: space.into(),
        })
        .map_err(|e| format!("{e:?}"))
}

/// A worktree space that joined a grant (#1452) is in `server.json` before the add answers, and
/// a restarted server restores the grant with it.
#[test]
fn a_worktree_space_that_joined_a_grant_comes_back_after_a_restart() {
    let env = Env::new("worktree-space");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let wt = worktree_space(&a, &env);
    add_worktree(&a, &l, &id, &wt).unwrap();
    add_worktree(&a, &l, &id, &wt).unwrap();
    let added = (id.clone(), "grant_space_added".into(), String::new());
    assert_eq!(env.grant_log(), [added], "once");
    let state = env.state();
    assert_eq!(state["grants"][0]["spaces"][2], wt.as_str(), "{state}");
    stop(&a, &a_down);

    let (b, _) = start(&env.dir, &env.config(2, no_new_host()));
    let after = b.agent_grants().unwrap().grants;
    assert_eq!(after.len(), 1, "{after:?}");
    assert!(after[0].spaces.iter().any(|s| s.id == wt), "{after:?}");
    assert_eq!(check(&b, &l.lead, &wt), GrantVerdict::Covered { grant: id });
}

/// An add that reaches the server after its shutdown wrote `server.json` is refused, so the
/// next server never misses a space the add answered (#1452).
#[cfg(unix)]
#[test]
fn a_worktree_add_after_the_shutdown_wrote_the_file_is_refused() {
    let env = Env::new("worktree-stopping");
    let config = env.config(1, fake(true));
    let (a, a_down) = start(&env.dir, &config);
    let l = lead(&a, &env);
    let id = grant(&a, &l);
    let wt = worktree_space(&a, &env);
    let side = config.socket.with_file_name("side.sock");
    std::fs::hard_link(&config.socket, &side).unwrap();
    stop(&a, &a_down);

    let refused = add_worktree(&Client::new(&side), &l, &id, &wt).unwrap_err();
    assert!(refused.contains("shutting down"), "{refused}");
    let state = env.state();
    assert_eq!(
        state["grants"][0]["spaces"].as_array().unwrap().len(),
        2,
        "{state}"
    );
}

/// A server that shut down writes nothing more, so its directory can be removed (#1479): the
/// report sweeper would otherwise drop the grant of the ended lead and write the file again.
#[test]
fn a_shut_down_server_does_not_write_the_state_file_again() {
    let env = Env::new("silent");
    let (a, a_down) = start(&env.dir, &env.config(1, fake(true)));
    let l = lead(&a, &env);
    grant(&a, &l);
    a.shutdown().unwrap();
    a_down.recv_timeout(WAIT).unwrap();
    std::fs::remove_file(env.state_file()).unwrap();
    // Nothing happens to wait for: longer than two rounds of the sweeper (1 s).
    let (_quiet, never) = mpsc::channel::<()>();
    assert!(never.recv_timeout(Duration::from_millis(2500)).is_err());
    assert!(!env.state_file().exists());
}
