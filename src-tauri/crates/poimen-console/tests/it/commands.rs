//! `poimen ls|status|new|send|prompt` against an in-process poimen-server on a temporary socket
//! (never the user's server). Unix-only: the terminals run POSIX shell scripts.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::thread;
use std::time::{Duration, Instant};

use poimen_client::Client;
use poimen_client::protocol::{AgentStatus, TerminalCreate};
use poimen_console::cli::{self, Command, Request};
use poimen_console::commands::{self, Failure};
use poimen_server::{Config, Server};
use serde_json::Value;

struct Fixture {
    dir: ServerDir,
    client: Client,
    space: String,
}

fn fixture(name: &str) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-cmd-{name}-"));
    std::fs::create_dir_all(dir.join("work")).unwrap();
    let config = Config {
        socket: dir.join("run").join("server.sock"),
        state_file: dir.join("state").join("server.json"),
        history_dir: dir
            .join("state")
            .join("server.json")
            .with_file_name("history"),
        scrollback: 1000,
        home: None,
        pty_host: crate::server_dir::pty_host(&dir),
    };
    let server = Server::bind(config.clone()).unwrap();
    dir.serve(server);
    let client = Client::new(&config.socket);
    let work = dir.join("work").canonicalize().unwrap();
    let space = client
        .create_space("work", &work.display().to_string())
        .unwrap()
        .id;
    Fixture { dir, client, space }
}

impl Fixture {
    fn terminal(&self, script: &str) -> String {
        self.client
            .create_terminal(&TerminalCreate {
                space_id: self.space.clone(),
                name: Some("shell".into()),
                command: Some(vec!["sh".into(), "-c".into(), script.into()]),
                ..Default::default()
            })
            .unwrap()
            .id
    }

    fn report(&self, terminal: &str, seq: u64, status: AgentStatus) {
        self.client
            .request(
                "terminal.report_agent",
                serde_json::json!({"terminal_id": terminal, "seq": seq,
                    "status": status, "agent": "claude"}),
            )
            .unwrap();
    }

    fn run(&self, args: &[&str]) -> Result<String, Failure> {
        let args: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        let Ok(Command::Request(r)) = cli::parse(&args) else {
            panic!("not a request: {args:?}")
        };
        self.run_request(&r, Duration::from_millis(300))
    }

    fn run_request(&self, r: &Request, wait: Duration) -> Result<String, Failure> {
        let mut out = Vec::new();
        commands::run(&self.client, r, wait, &mut out)?;
        Ok(String::from_utf8(out).unwrap())
    }
}

fn eventually(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(5);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn ls_lists_spaces_tabs_and_terminals_with_agent_status() {
    let f = fixture("ls");
    let t = f.terminal("sleep 30");
    f.report(&t, 1, AgentStatus::Working);
    let tab = f.client.list_layout().unwrap().tabs[0].tab_id.clone();
    let text = f.run(&["ls"]).unwrap();
    let mut lines = text.lines();
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with(&format!("{}  work  ", f.space))
    );
    assert_eq!(lines.next().unwrap(), format!("  tab {tab}  shell"));
    assert_eq!(
        lines.next().unwrap(),
        format!("    {t}  shell  running  claude:working")
    );
    assert_eq!(lines.next(), None);
}

#[test]
fn ls_json_nests_terminals_in_spaces() {
    let f = fixture("lsjson");
    let t = f.terminal("sleep 30");
    let v: Value = serde_json::from_str(&f.run(&["ls", "--json"]).unwrap()).unwrap();
    assert_eq!(v[0]["id"], f.space.as_str());
    assert_eq!(v[0]["name"], "work");
    assert_eq!(v[0]["terminals"][0]["id"], t.as_str());
    assert_eq!(v[0]["terminals"][0]["status"], "running");
    assert_eq!(v[0]["tabs"][0]["name"], "shell");
    assert_eq!(v[0]["tabs"][0]["root"]["terminal_id"], t.as_str());
}

#[test]
fn status_text_and_json() {
    let f = fixture("status");
    let t = f.terminal("sleep 30");
    assert_eq!(
        f.run(&["status", &t]).unwrap(),
        format!("{t}  shell  running  -\n")
    );
    f.report(&t, 1, AgentStatus::Blocked);
    let v: Value = serde_json::from_str(&f.run(&["status", "--json", &t]).unwrap()).unwrap();
    assert_eq!(v["agent"]["status"], "blocked");
    assert_eq!(v["agent"]["agent"], "claude");
}

#[test]
fn status_of_an_unknown_terminal_fails() {
    let f = fixture("nostatus");
    let Failure(m) = f.run(&["status", "nope"]).unwrap_err();
    assert!(m.contains("not found"), "{m}");
}

#[test]
fn new_creates_a_terminal_in_a_space_by_name_or_id() {
    let f = fixture("new");
    let id = f
        .run(&["new", "work", "--name", "build", "--", "sleep", "30"])
        .unwrap();
    let id = id.trim();
    let t = f.client.list_terminals(None).unwrap();
    let t = t.iter().find(|t| t.id == id).unwrap();
    assert_eq!(
        (t.name.as_str(), t.space_id.as_str()),
        ("build", f.space.as_str())
    );
    assert!(f.run(&["new", &f.space, "--", "sleep", "30"]).is_ok());
    assert_eq!(f.client.list_terminals(None).unwrap().len(), 2);
}

#[test]
fn new_in_an_unknown_space_fails() {
    let f = fixture("nospace");
    let Failure(m) = f.run(&["new", "missing"]).unwrap_err();
    assert!(m.contains("not found"), "{m}");
}

#[test]
fn send_types_the_text_and_enter() {
    let f = fixture("send");
    let out = f.dir.join("typed");
    let t = f.terminal(&format!(
        "read l; echo \"got:$l\" > '{}'; sleep 30",
        out.display()
    ));
    f.run(&["send", &t, "--enter", "hello", "world"]).unwrap();
    eventually("typed line", || {
        std::fs::read_to_string(&out).is_ok_and(|s| s == "got:hello world\n")
    });
}

#[test]
fn prompt_is_refused_without_agent_while_working_and_blocked() {
    let f = fixture("refuse");
    let t = f.terminal("sleep 30");
    let Failure(m) = f.run(&["prompt", &t, "go"]).unwrap_err();
    assert!(m.contains("no agent"), "{m}");
    f.report(&t, 1, AgentStatus::Working);
    let Failure(m) = f.run(&["prompt", &t, "go"]).unwrap_err();
    assert!(m.contains("working"), "{m}");
    f.report(&t, 2, AgentStatus::Blocked);
    let Failure(m) = f.run(&["prompt", &t, "go"]).unwrap_err();
    assert!(m.contains("blocked"), "{m}");
}

#[test]
fn prompt_types_the_text_when_the_agent_is_idle() {
    let f = fixture("prompt");
    let out = f.dir.join("typed");
    let t = f.terminal(&format!(
        "read l; echo \"$l\" > '{}'; sleep 30",
        out.display()
    ));
    f.report(&t, 1, AgentStatus::Idle);
    let client = f.client.clone();
    let id = t.clone();
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(200));
        client
            .request(
                "terminal.report_agent",
                serde_json::json!({"terminal_id": id, "seq": 2, "status": "working"}),
            )
            .unwrap();
    });
    let text = f
        .run_request(
            &Request::Prompt {
                terminal: t,
                text: "fix it".into(),
            },
            Duration::from_secs(5),
        )
        .unwrap();
    assert_eq!(text, "started: agent is working\n");
    eventually("typed prompt", || {
        std::fs::read_to_string(&out).is_ok_and(|s| s == "fix it\n")
    });
}

#[test]
fn an_unreachable_server_is_an_error_naming_it() {
    // A relative path that nothing creates.
    let client = Client::new("poimen-cmd-none/x.sock");
    let mut out = Vec::new();
    let Failure(m) = commands::run(
        &client,
        &Request::Ls { json: false },
        Duration::ZERO,
        &mut out,
    )
    .unwrap_err();
    assert!(m.contains("not reachable"), "{m}");
}

fn skills(args: &[&str]) -> std::process::Output {
    let home = tempfile::tempdir().unwrap();
    crate::test_env::command(env!("CARGO_BIN_EXE_poimen"), home.path())
        .arg("skills")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn skills_list_names_the_topic_and_its_references() {
    let o = skills(&["list"]);
    assert!(o.status.success());
    let text = String::from_utf8(o.stdout).unwrap();
    assert!(text.contains("poimen  "), "{text}");
    assert!(text.contains("--reference mcp"), "{text}");
    assert!(text.contains(&format!("poimen {}", env!("CARGO_PKG_VERSION"))));
}

#[test]
fn skills_get_ends_with_the_next_step_and_the_version() {
    let o = skills(&["get", "poimen"]);
    assert!(o.status.success());
    let text = String::from_utf8(o.stdout).unwrap();
    let mut lines = text.lines().rev();
    assert_eq!(
        lines.next(),
        Some(format!("poimen {}", env!("CARGO_PKG_VERSION")).as_str())
    );
    assert!(
        lines
            .next()
            .unwrap()
            .starts_with("Next: poimen skills get poimen --reference ")
    );

    let j: Value = serde_json::from_slice(&skills(&["get", "poimen", "--json"]).stdout).unwrap();
    assert_eq!(j["topic"], "poimen");
    assert_eq!(j["version"], env!("CARGO_PKG_VERSION"));
    assert!(j["text"].as_str().unwrap().starts_with("# poimen"));
}

#[test]
fn skills_get_a_reference_and_full() {
    let o = skills(&["get", "poimen", "--reference", "sessions"]);
    assert!(o.status.success());
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .starts_with("# poimen sessions")
    );
    let full = String::from_utf8(skills(&["get", "poimen", "--full"]).stdout).unwrap();
    assert!(full.contains("# poimen mcp") && full.contains("# poimen commands"));
}

#[test]
fn skills_unknown_topic_or_reference_exits_2_with_the_list() {
    let o = skills(&["get", "nope"]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(
        err.contains("unknown topic `nope`") && err.contains("poimen  "),
        "{err}"
    );

    let o = skills(&["get", "poimen", "--reference", "nope"]);
    assert_eq!(o.status.code(), Some(2));
    let err = String::from_utf8(o.stderr).unwrap();
    assert!(
        err.contains("unknown reference `nope`") && err.contains("commands, sessions, mcp"),
        "{err}"
    );
}

/// `poimen skills <args>` with `home` as the home directory and no config file (#1345).
fn skills_in(home: &std::path::Path, args: &[&str]) -> std::process::Output {
    crate::test_env::command(env!("CARGO_BIN_EXE_poimen"), home)
        .arg("skills")
        .args(args)
        .env("HOME", home)
        .output()
        .unwrap()
}

fn stub_of(home: &std::path::Path) -> std::path::PathBuf {
    home.join(".claude/skills/poimen/SKILL.md")
}

fn manifest_of(home: &std::path::Path) -> Value {
    let text = std::fs::read_to_string(home.join(".claude/skills/.poimen-skills.json")).unwrap();
    serde_json::from_str(&text).unwrap()
}

#[test]
fn skills_install_writes_the_stubs_of_present_agents_only() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let dry = skills_in(home.path(), &["install", "--dry-run", "--json"]);
    assert!(dry.status.success());
    let plan: Value = serde_json::from_slice(&dry.stdout).unwrap();
    assert_eq!(plan["agents"][0]["agent"], "claude");
    assert_eq!(plan["agents"][0]["files"][0]["action"], "write");
    assert!(!stub_of(home.path()).exists(), "a dry run writes nothing");

    let o = skills_in(home.path(), &["install"]);
    assert!(o.status.success(), "{o:?}");
    let text = std::fs::read_to_string(stub_of(home.path())).unwrap();
    assert!(text.contains("poimen skills get poimen"), "{text}");
    assert_eq!(
        manifest_of(home.path())["files"]["poimen/SKILL.md"],
        poimen_core::trust::sha256_hex(&text)
    );
    assert!(
        !home.path().join(".copilot").exists(),
        "copilot is not set up"
    );
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(out.contains("write"), "{out}");

    let again = String::from_utf8(skills_in(home.path(), &["install"]).stdout).unwrap();
    assert!(again.contains("unchanged"), "{again}");
}

#[test]
fn skills_install_updates_an_untouched_copy_and_keeps_a_changed_one() {
    let home = tempfile::tempdir().unwrap();
    let skills = home.path().join(".claude/skills");
    std::fs::create_dir_all(skills.join("poimen")).unwrap();
    // The stub of an older version, untouched since poimen wrote it.
    let old = "old stub\n";
    std::fs::write(stub_of(home.path()), old).unwrap();
    let manifest =
        serde_json::json!({"files": {"poimen/SKILL.md": poimen_core::trust::sha256_hex(old)}});
    std::fs::write(skills.join(".poimen-skills.json"), manifest.to_string()).unwrap();
    let o = skills_in(home.path(), &["install", "--agent", "claude"]);
    assert!(String::from_utf8(o.stdout).unwrap().contains("update"));
    let current = std::fs::read_to_string(stub_of(home.path())).unwrap();
    assert!(current.contains("poimen skills get poimen"));

    // Changed by the user: kept with a note, by install and by uninstall.
    std::fs::write(stub_of(home.path()), "my own text\n").unwrap();
    let o = skills_in(home.path(), &["install", "--agent", "claude"]);
    assert!(o.status.success());
    let out = String::from_utf8(o.stdout).unwrap();
    assert!(
        out.contains("skip") && out.contains("changed since poimen wrote it"),
        "{out}"
    );
    assert_eq!(
        std::fs::read_to_string(stub_of(home.path())).unwrap(),
        "my own text\n"
    );
    let o = skills_in(home.path(), &["uninstall"]);
    assert!(String::from_utf8(o.stdout).unwrap().contains("skip"));
    assert!(stub_of(home.path()).exists());
}

#[test]
fn skills_uninstall_removes_only_unchanged_stubs() {
    let home = tempfile::tempdir().unwrap();
    assert!(
        skills_in(home.path(), &["install", "--agent", "copilot"])
            .status
            .success()
    );
    assert!(
        skills_in(home.path(), &["install", "--agent", "claude"])
            .status
            .success()
    );
    let user_file = home.path().join(".claude/skills/poimen/notes.md");
    std::fs::write(&user_file, "mine").unwrap();

    let o = skills_in(home.path(), &["uninstall", "--json"]);
    assert!(o.status.success());
    let j: Value = serde_json::from_slice(&o.stdout).unwrap();
    let agents: Vec<_> = j["agents"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["agent"].clone())
        .collect();
    assert_eq!(agents, ["claude", "copilot"]);
    assert!(!stub_of(home.path()).exists());
    assert!(user_file.exists(), "a file poimen did not write stays");
    assert!(!home.path().join(".copilot/skills/poimen").exists());
    assert!(
        !home
            .path()
            .join(".claude/skills/.poimen-skills.json")
            .exists()
    );

    let o = skills_in(home.path(), &["uninstall"]);
    assert!(
        String::from_utf8(o.stdout)
            .unwrap()
            .contains("no poimen skill stubs installed")
    );
    let o = skills_in(home.path(), &["install", "--agent", "nope"]);
    assert_eq!(o.status.code(), Some(2));
}

#[cfg(unix)]
#[test]
fn integration_of_codex_writes_reads_and_cleans_its_config_below_the_home() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    // The server the hooks call, unless one lies beside the console binary.
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let server = bin.join("poimen-server");
    std::fs::write(&server, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = home.path().join(".codex/config.toml");
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    let users = "# mine\nmodel = \"o3\"\n";
    std::fs::write(&config, users).unwrap();
    let console = std::path::Path::new(env!("CARGO_BIN_EXE_poimen"));
    let path = std::env::join_paths([bin.as_path(), console.parent().unwrap()]).unwrap();
    let integration = |action: &str| {
        let o = crate::test_env::command(console, home.path())
            .args(["integration", action, "codex"])
            .env("PATH", &path)
            .output()
            .unwrap();
        assert!(o.status.success(), "{o:?}");
        String::from_utf8(o.stdout).unwrap()
    };

    assert!(integration("install").contains("; mcp in "));
    let text = std::fs::read_to_string(&config).unwrap();
    assert!(
        text.contains("[mcp_servers.poimen]") || text.contains("[mcp_servers.poimen-rc]"),
        "{text}"
    );
    assert!(integration("status").contains("mcp: installed"));
    integration("uninstall");
    assert_eq!(std::fs::read_to_string(&config).unwrap(), users);
}

#[cfg(unix)]
#[test]
fn integration_of_opencode_writes_reads_and_cleans_its_config_below_the_home() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    // The server the hooks call, unless one lies beside the console binary.
    let bin = home.path().join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let server = bin.join("poimen-server");
    std::fs::write(&server, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&server, std::fs::Permissions::from_mode(0o755)).unwrap();
    let dir = home.path().join(".config/opencode");
    std::fs::create_dir_all(&dir).unwrap();
    // Kept elsewhere, as dotfiles are: the link stays.
    let target = home.path().join("dotfiles.jsonc");
    let users = "{\n  // mine\n  \"model\": \"a/b\",\n}\n";
    std::fs::write(&target, users).unwrap();
    let config = dir.join("opencode.jsonc");
    std::os::unix::fs::symlink(&target, &config).unwrap();
    let console = std::path::Path::new(env!("CARGO_BIN_EXE_poimen"));
    let path = std::env::join_paths([bin.as_path(), console.parent().unwrap()]).unwrap();
    let integration = |action: &str| {
        crate::test_env::command(console, home.path())
            .args(["integration", action, "opencode"])
            .env("PATH", &path)
            .output()
            .unwrap()
    };
    let succeeds = |action: &str| {
        let o = integration(action);
        assert!(o.status.success(), "{o:?}");
        String::from_utf8(o.stdout).unwrap()
    };

    assert!(succeeds("install").contains("; mcp in "));
    let text = std::fs::read_to_string(&target).unwrap();
    assert!(
        text.contains("// mine") && text.contains("\"servers\""),
        "{text}"
    );
    assert!(config.is_symlink());
    assert!(!dir.join("opencode.json").exists());
    assert!(succeeds("status").contains("mcp: installed"));
    succeeds("uninstall");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), users);

    // With both files neither is written, and the state of the plugin still shows.
    std::fs::write(dir.join("opencode.json"), "{}").unwrap();
    let o = integration("install");
    let error = String::from_utf8_lossy(&o.stderr);
    assert!(!o.status.success(), "{o:?}");
    assert!(
        error.contains("opencode.json") && error.contains("opencode.jsonc"),
        "{error}"
    );
    assert_eq!(std::fs::read_to_string(&target).unwrap(), users);
    assert_eq!(
        std::fs::read_to_string(dir.join("opencode.json")).unwrap(),
        "{}"
    );
    let status = succeeds("status");
    assert!(status.starts_with("installed\n"), "{status}");
    assert!(status.contains("mcp: not installed"), "{status}");
}

#[test]
fn machines_reads_a_commented_config_file() {
    let home = tempfile::TempDir::new().unwrap();
    let config = poimen_core::settings::config_path(home.path());
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    std::fs::write(&config, "{\n  // mine\n  \"theme\": /* t */ \"dark\"\n}\n").unwrap();
    let o = crate::test_env::command(env!("CARGO_BIN_EXE_poimen"), home.path())
        .args(["machines", "--json"])
        .env("HOME", home.path())
        .output()
        .unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "[]");
}
