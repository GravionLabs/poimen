//! `poimen doctor` against an in-process poimen-server on a temporary socket, a temporary state
//! directory and a temporary `PATH` of fake programs (never the user's server or home). Unix only.
#![cfg(unix)]

use crate::server_dir::ServerDir;
use std::path::{Path, PathBuf};

use poimen_client::Client;
use poimen_console::doctor::bundle;
use poimen_console::doctor::collect::{Env, Runner, collect};
use poimen_console::doctor::{self, Inputs, Status};
use poimen_core::sandbox_runtime::PINNED_VERSION;
use poimen_protocol::panic_line::panic_line;
use poimen_server::{Config, Server};

struct Fixture {
    dir: ServerDir,
    state_file: PathBuf,
    client: Client,
}

fn fixture(name: &str, serve: bool) -> Fixture {
    let dir = ServerDir::new(&format!("poimen-doctor-{name}-"));
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("work-secret")).unwrap();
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
    let client = Client::new(&config.socket);
    let state_file = config.state_file.clone();
    if serve {
        let server = Server::bind(config).unwrap();
        dir.serve(server);
        let cwd = dir.join("work-secret").canonicalize().unwrap();
        client
            .create_space("project-secret", &cwd.display().to_string())
            .unwrap();
    }
    Fixture {
        dir,
        state_file,
        client,
    }
}

/// Fake programs on the `PATH`: `gh`, `git`, and the agent CLIs of `HOOK_KINDS`.
fn programs(f: &Fixture, names: &[&str]) {
    for n in names {
        std::fs::write(f.dir.join("bin").join(n), "#!/bin/sh\n").unwrap();
        std::os::unix::fs::PermissionsExt::set_mode(
            &mut std::fs::metadata(f.dir.join("bin").join(n))
                .unwrap()
                .permissions(),
            0o755,
        );
        let p = f.dir.join("bin").join(n);
        let mut perm = std::fs::metadata(&p).unwrap().permissions();
        std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
        std::fs::set_permissions(&p, perm).unwrap();
    }
}

/// Answers `integration status` and `--version` like the real programs.
struct Fake {
    hooks: &'static str,
    bwrap: &'static str,
    /// The stderr of a failing `srt` test run.
    srt_error: Option<&'static str>,
    /// The system is a WSL distribution whose drive `C:` is mounted at `<dir>/work-secret`.
    wsl: bool,
}

impl Runner for Fake {
    fn run(&self, program: &Path, args: &[&str]) -> Result<String, String> {
        match program.file_name().and_then(|n| n.to_str()) {
            Some("bwrap") => return Ok(format!("bubblewrap {}\n", self.bwrap)),
            // The test run of the sandbox, with the settings poimen uses on Linux.
            Some("srt") if args == ["--version"] => return Ok(format!("{PINNED_VERSION}\n")),
            Some("cmd.exe") => return Ok(String::new()),
            // The interop test run in WSL: the sandbox blocks `cmd.exe`.
            Some("srt") if args.get(3).is_some_and(|c| c.contains("cmd.exe")) => {
                return Ok("blocked\n".into());
            }
            Some("srt") => {
                let ["--settings", settings, "-c", "true"] = args else {
                    return Err(format!("unexpected {args:?}"));
                };
                let text = std::fs::read_to_string(settings).map_err(|e| e.to_string())?;
                if !text.contains("\"allowAllUnixSockets\":true") {
                    return Err("apply-seccomp: Permission denied".into());
                }
                return self.srt_error.map_or(Ok(String::new()), |e| Err(e.into()));
            }
            _ => {}
        }
        match args {
            ["--version"] => Ok("poimen-pty-host 0.0.0 (host protocol 1)\n".into()),
            ["integration", "status", _] => Ok(format!("{}\nmcp: installed\n", self.hooks)),
            _ => Err("unexpected".into()),
        }
    }
}

const ALL: [&str; 9] = [
    "gh", "git", "claude", "copilot", "gemini", "codex", "opencode", "socat", "rg",
];

fn fake(hooks: &'static str) -> Fake {
    Fake {
        hooks,
        bwrap: "0.11.1",
        srt_error: None,
        wsl: false,
    }
}

fn inputs(f: &Fixture, hooks: &'static str) -> Inputs {
    let server = poimen_protocol::CHANNEL.server_program(false);
    let host = poimen_protocol::CHANNEL.host_program(false);
    let mut names = vec![server.as_str(), host.as_str(), "bwrap", "srt"];
    names.extend(ALL);
    inputs_on(f, "linux", &names, &fake(hooks))
}

fn inputs_on(f: &Fixture, os: &'static str, names: &[&str], fake: &Fake) -> Inputs {
    let bin = f.dir.join("bin");
    programs(f, names);
    let work = f.dir.join("work-secret").canonicalize().unwrap();
    // Never the real `/proc`, so the tests do not change on a WSL machine.
    let read_system = |p: &Path| match p.to_str()? {
        "/etc/os-release" => Some("ID=fedora\n".into()),
        _ if !fake.wsl => None,
        "/proc/sys/kernel/osrelease" => Some("5.15.167.4-microsoft-standard-WSL2".into()),
        "/proc/sys/fs/binfmt_misc/WSLInterop" => Some("enabled\n".into()),
        "/proc/self/mounts" => Some(format!(
            "C:\\134 {} 9p rw,aname=drvfs 0 0\n",
            work.display()
        )),
        _ => None,
    };
    let env = Env {
        client: &f.client,
        state_file: f.state_file.clone(),
        hosts: f.dir.join("run").join("hosts"),
        bin_dir: Some(bin.clone()),
        console: Some(bin.join("poimen")),
        path: bin.display().to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        os,
        data_dir: Some(f.dir.join("data")),
        system: poimen_console::doctor::wsl::System {
            read: &read_system,
            var: &|_| None,
            sandbox_off: false,
        },
    };
    collect(&env, fake)
}

fn status(r: &doctor::Report, id: &str) -> Status {
    r.checks.iter().find(|c| c.id == id).unwrap().status
}

#[test]
fn everything_ok_exits_zero() {
    let f = fixture("ok", true);
    let r = doctor::report(&inputs(&f, "installed"), true);
    for c in &r.checks {
        assert_eq!(c.status, Status::Ok, "{c:?}");
    }
    assert_eq!(r.exit_code(), 0);
    let state = r.checks.iter().find(|c| c.id == "state").unwrap();
    assert!(state.detail.contains("1 spaces"), "{}", state.detail);
}

#[test]
fn without_a_server_it_still_reports_everything_it_can_read() {
    let f = fixture("noserver", false);
    let r = doctor::report(&inputs(&f, "installed"), true);
    assert_eq!(status(&r, "server"), Status::Warning);
    assert_eq!(status(&r, "pty-host"), Status::Ok);
    assert_eq!(status(&r, "tool-git"), Status::Ok);
    assert_eq!(r.exit_code(), 0);
}

#[test]
fn missing_hooks_are_warnings() {
    let f = fixture("hooks", true);
    let r = doctor::report(&inputs(&f, "not installed"), true);
    assert_eq!(status(&r, "agent-claude"), Status::Warning);
    assert_eq!(r.exit_code(), 0);
}

#[test]
fn a_damaged_state_file_is_an_error_and_a_backup_a_warning() {
    let f = fixture("damaged", false);
    std::fs::create_dir_all(f.state_file.parent().unwrap()).unwrap();
    std::fs::write(&f.state_file, "{ not json").unwrap();
    let r = doctor::report(&inputs(&f, "installed"), true);
    assert_eq!(status(&r, "state"), Status::Error);
    assert_eq!(r.exit_code(), 1);

    // The file is gone and the previous copy is left: a save was interrupted.
    std::fs::remove_file(&f.state_file).unwrap();
    std::fs::write(f.state_file.with_extension("json.bak"), r#"{"spaces":[]}"#).unwrap();
    let r = doctor::report(&inputs(&f, "installed"), true);
    assert_eq!(status(&r, "state"), Status::Warning);
    assert_eq!(r.exit_code(), 0);
}

#[test]
fn the_bundle_holds_no_directory_or_name_and_is_private_and_never_overwritten() {
    let f = fixture("bundle", true);
    // A log with a path in it, as the real ones can have.
    let log = f.state_file.with_file_name("server.log");
    std::fs::write(&log, format!("t server saved {}\n", f.state_file.display())).unwrap();
    for name in ["agents.log", "agents.log.1"] {
        let agents = f.state_file.with_file_name(name);
        std::fs::write(agents, "{\"caller\":\"agent-log-marker\"}\n").unwrap();
    }
    let i = inputs(&f, "installed");
    let hosts = f.dir.join("run").join("hosts");
    let value = bundle::build(&i, &f.state_file, &hosts, Some(&f.dir));
    let text = value.to_string();
    for leak in [
        "agent-log-marker",
        f.dir.to_str().unwrap(),
        "project-secret",
        "work-secret",
        "poimen-doctor-",
    ] {
        assert!(!text.contains(leak), "{leak} in {text}");
    }
    assert!(
        text.contains("<state>"),
        "log kept, directory hidden: {text}"
    );
    assert_eq!(value["state"]["spaces"].as_array().unwrap().len(), 1);

    let out = f.dir.join("bundle.json");
    bundle::write(&out, &value).unwrap();
    let mode =
        std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(&out).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600);
    assert!(bundle::write(&out, &value).is_err());
}

#[test]
fn the_newest_panic_of_all_logs_is_a_warning_and_the_bundle_lists_them_without_directories() {
    let f = fixture("panic", false);
    let state = f.state_file.parent().unwrap();
    let hosts = f.dir.join("run").join("hosts");
    std::fs::create_dir_all(state).unwrap();
    std::fs::create_dir_all(&hosts).unwrap();
    let panic = |second: u8, message: &str| {
        let time = format!("2026-01-02T03:04:0{second}Z");
        panic_line(&time, "main", Some(("src/a.rs", 7)), message)
    };
    let check = |i: &Inputs| {
        let r = doctor::report(i, true);
        r.checks.into_iter().find(|c| c.id == "panic").unwrap()
    };

    let log = state.join("server.log");
    std::fs::write(&log, "2026-01-02T03:04:09Z server started\n").unwrap();
    let none = check(&inputs(&f, "installed"));
    assert_eq!(none.status, Status::Ok, "{}", none.detail);

    let rotated = panic(1, "rotated");
    std::fs::write(state.join("server.log.1"), format!("{rotated}\n")).unwrap();
    let c = check(&inputs(&f, "installed"));
    assert_eq!(c.status, Status::Warning);
    assert!(c.detail.ends_with(&rotated), "{}", c.detail);

    let server = panic(2, &format!("cannot read {}", log.display()));
    std::fs::write(&log, format!("{server}\n2026-01-02T03:04:09Z server x\n")).unwrap();
    let host = panic(3, "host gone");
    std::fs::write(hosts.join("t1.log"), format!("{host}\n")).unwrap();
    let i = inputs(&f, "installed");
    let c = check(&i);
    assert!(c.detail.ends_with(&host), "{}", c.detail);
    assert_eq!(i.panics, [rotated.clone(), server, host.clone()]);
    assert_eq!(doctor::report(&i, true).exit_code(), 0);

    let value = bundle::build(&i, &f.state_file, &hosts, Some(&f.dir));
    let listed = value["panics"].as_array().unwrap();
    assert_eq!(listed.len(), 3, "{value}");
    assert_eq!(listed[0], rotated.as_str());
    assert_eq!(listed[2], host.as_str());
    assert!(listed[1].as_str().unwrap().contains("cannot read <state>"));
    assert!(value["report"].to_string().contains("host gone"), "{value}");
}

fn sandbox_checks(r: &doctor::Report) -> Vec<(&str, Status)> {
    r.checks
        .iter()
        .filter(|c| c.id.starts_with("sandbox-"))
        .map(|c| (c.id.as_str(), c.status))
        .collect()
}

#[test]
fn the_sandbox_dependencies_are_all_ok_after_a_test_run_of_srt() {
    let f = fixture("sandbox-ok", false);
    let r = doctor::report(&inputs(&f, "installed"), true);
    assert_eq!(
        sandbox_checks(&r),
        [
            ("sandbox-srt", Status::Ok),
            ("sandbox-bwrap", Status::Ok),
            ("sandbox-socat", Status::Ok),
            ("sandbox-rg", Status::Ok),
            ("sandbox-userns", Status::Ok),
        ]
    );
}

#[test]
fn a_missing_sandbox_dependency_shows_its_fix_on_a_line_of_its_own_and_exits_zero() {
    let f = fixture("sandbox-missing", false);
    let i = inputs_on(&f, "linux", &["git"], &fake("installed"));
    let r = doctor::report(&i, true);
    for (id, status) in sandbox_checks(&r) {
        assert_eq!(status, Status::Warning, "{id}");
    }
    for (id, package) in [
        ("sandbox-bwrap", "bubblewrap"),
        ("sandbox-socat", "socat"),
        ("sandbox-rg", "ripgrep"),
    ] {
        let text = r.to_text();
        let mut lines = text.lines().skip_while(|l| !l.contains(id));
        assert!(!lines.next().unwrap().contains("install"), "{text}");
        let fix = lines.next().unwrap();
        assert!(fix.starts_with(' '), "{text}");
        assert_eq!(fix.trim(), format!("sudo dnf install {package}"), "{text}");
    }
    let userns = r.checks.iter().find(|c| c.id == "sandbox-userns").unwrap();
    assert!(userns.detail.starts_with("not tested"), "{}", userns.detail);
    assert_eq!(r.exit_code(), 0);
}

#[test]
fn an_old_bubblewrap_is_a_warning_and_is_not_test_run() {
    let f = fixture("sandbox-old", false);
    let mut names = vec!["bwrap", "srt"];
    names.extend(ALL);
    let old = Fake {
        bwrap: "0.4.1",
        ..fake("installed")
    };
    let r = doctor::report(&inputs_on(&f, "linux", &names, &old), true);
    assert_eq!(status(&r, "sandbox-bwrap"), Status::Warning);
    assert_eq!(status(&r, "sandbox-userns"), Status::Warning);
    let bwrap = r.checks.iter().find(|c| c.id == "sandbox-bwrap").unwrap();
    assert!(bwrap.detail.contains("0.4.1"), "{}", bwrap.detail);
    assert_eq!(bwrap.fix.as_deref(), Some("sudo dnf install bubblewrap"));
}

#[test]
fn a_failed_test_run_says_why_but_not_in_the_bundle() {
    let f = fixture("sandbox-userns", false);
    let mut names = vec!["bwrap", "srt"];
    names.extend(ALL);
    let broken = Fake {
        srt_error: Some("bwrap: setting up uid map: Permission denied /home/secret"),
        ..fake("installed")
    };
    let i = inputs_on(&f, "linux", &names, &broken);
    let r = doctor::report(&i, true);
    assert_eq!(status(&r, "sandbox-userns"), Status::Warning);
    assert!(r.to_text().contains("setting up uid map"));
    assert!(!doctor::report(&i, false).to_text().contains("secret"));
}

#[test]
fn macos_needs_only_srt_and_windows_has_no_sandbox_checks() {
    let f = fixture("sandbox-os", false);
    let i = inputs_on(&f, "macos", &["srt"], &fake("installed"));
    assert_eq!(
        sandbox_checks(&doctor::report(&i, true)),
        [("sandbox-srt", Status::Ok)]
    );
    let i = inputs_on(&f, "windows", &["srt"], &fake("installed"));
    assert!(sandbox_checks(&doctor::report(&i, true)).is_empty());
}

#[test]
fn a_missing_srt_names_the_setup_command_and_the_one_it_installed_counts() {
    let f = fixture("sandbox-srt", false);
    let r = doctor::report(&inputs_on(&f, "macos", &["git"], &fake("installed")), true);
    let srt = r.checks.iter().find(|c| c.id == "sandbox-srt").unwrap();
    assert_eq!(srt.status, Status::Warning);
    assert_eq!(srt.fix.as_deref(), Some("poimen sandbox setup"));

    let dir = f.dir.join("data").join("srt").join(PINNED_VERSION);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("srt"), "").unwrap();
    let r = doctor::report(&inputs_on(&f, "macos", &["git"], &fake("installed")), true);
    let srt = r.checks.iter().find(|c| c.id == "sandbox-srt").unwrap();
    assert_eq!(srt.status, Status::Ok, "{}", srt.detail);
    assert!(srt.detail.contains("installed by poimen"), "{}", srt.detail);
}

#[test]
fn in_wsl_the_doctor_tests_interop_in_the_sandbox_and_finds_spaces_on_a_windows_drive() {
    let f = fixture("sandbox-wsl", true);
    let server = poimen_protocol::CHANNEL.server_program(false);
    let host = poimen_protocol::CHANNEL.host_program(false);
    let mut names = vec![server.as_str(), host.as_str(), "bwrap", "srt", "cmd.exe"];
    names.extend(ALL);
    let wsl = Fake {
        wsl: true,
        ..fake("installed")
    };
    let i = inputs_on(&f, "linux", &names, &wsl);
    let r = doctor::report(&i, true);
    assert_eq!(status(&r, "sandbox-userns"), Status::Ok);
    assert_eq!(status(&r, "sandbox-wsl-interop"), Status::Ok);
    let repos = r
        .checks
        .iter()
        .find(|c| c.id == "sandbox-wsl-repos")
        .unwrap();
    assert_eq!(repos.status, Status::Warning);
    assert!(repos.detail.contains("work-secret"), "{}", repos.detail);
    assert!(!doctor::report(&i, false).to_text().contains("work-secret"));
    assert_eq!(r.exit_code(), 0);

    // Plain Linux has no WSL lines.
    let i = inputs_on(&f, "linux", &names, &fake("installed"));
    let r = doctor::report(&i, true);
    assert!(!r.checks.iter().any(|c| c.id.starts_with("sandbox-wsl")));
}

#[test]
fn a_probe_that_hangs_is_killed_after_the_timeout() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("hangs.sh");
    std::fs::write(&script, "#!/bin/sh\necho started\nexec sleep 60\n").unwrap();
    let mut perm = std::fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&script, perm).unwrap();
    let runner = poimen_console::doctor::collect::SystemRunner {
        path: "/usr/bin:/bin".into(),
        timeout: std::time::Duration::from_millis(300),
    };
    let started = std::time::Instant::now();
    let err = runner.run(&script, &[]).unwrap_err();
    assert!(err.contains("did not answer"), "{err}");
    assert!(started.elapsed() < std::time::Duration::from_secs(30));
    // A program that ends in time gives its stdout, a failing one its stderr.
    let sh = Path::new("/bin/sh");
    assert_eq!(runner.run(sh, &["-c", "echo hi"]).unwrap(), "hi\n");
    assert_eq!(
        runner.run(sh, &["-c", "echo no >&2; exit 1"]).unwrap_err(),
        "no"
    );
}
