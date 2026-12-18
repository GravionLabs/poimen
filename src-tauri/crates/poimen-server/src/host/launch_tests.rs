//! The start of a host binary with and without a scope, against shell scripts in place of the
//! host and of `systemd-run`.

use std::os::unix::fs::PermissionsExt;

use super::*;

/// Answers `hello` after the start line, as the host does.
const HOST: &str = r#"read -r start
echo '{"type":"hello","host_version":1,"version":"0","pid":1,"size":{"cols":80,"rows":24},"endpoint":"/e","seq":0}'"#;

struct Fixture {
    dir: tempfile::TempDir,
    host: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::TempDir::new().unwrap();
        let host = script(dir.path(), "poimen-pty-host", HOST);
        Fixture { dir, host }
    }

    /// A `systemd-run` that writes its arguments to `args` and then does `body`.
    fn systemd_run(&self, body: &str) -> Scoping {
        let record = format!(
            "printf '%s\\n' \"$@\" >> '{}'\n{body}",
            self.path("args").display()
        );
        Scoping::new(SystemdRun::At(script(
            self.dir.path(),
            "systemd-run",
            &record,
        )))
    }

    fn path(&self, name: &str) -> PathBuf {
        self.dir.path().join(name)
    }

    fn read(&self, name: &str) -> String {
        std::fs::read_to_string(self.path(name)).unwrap_or_default()
    }

    fn run(&self, scoping: &Scoping, timeout: Duration) -> Result<(), String> {
        self.run_at(TerminalPriority::Low, scoping, timeout)
    }

    fn run_at(
        &self,
        priority: TerminalPriority,
        scoping: &Scoping,
        timeout: Duration,
    ) -> Result<(), String> {
        let log = self.path("server.log");
        let target = Target {
            program: &self.host,
            terminal_id: "t1",
            log: &log,
            timeout,
            priority,
        };
        let start = start_of_nothing(self.path("t1"));
        let mut child = run_binary(&target, scoping, &start, None)?;
        let _ = child.wait();
        Ok(())
    }
}

fn start_of_nothing(endpoint: PathBuf) -> HostStart {
    serde_json::from_value(serde_json::json!({
        "endpoint": endpoint,
        "spawn": {"argv": ["true"], "cwd": "/", "cols": 80, "rows": 24},
    }))
    .unwrap()
}

fn script(dir: &Path, name: &str, body: &str) -> PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

#[test]
fn a_host_is_started_through_systemd_run_in_a_unit_of_its_own() {
    let fixture = Fixture::new();
    // The real one becomes the program after `--`.
    let scoping = fixture.systemd_run("while [ \"$1\" != -- ]; do shift; done\nshift\nexec \"$@\"");
    fixture.run(&scoping, START_TIMEOUT).unwrap();
    fixture.run(&scoping, START_TIMEOUT).unwrap();

    let args = fixture.read("args");
    let units: Vec<&str> = args.lines().filter(|a| a.starts_with("--unit=")).collect();
    let pid = std::process::id();
    assert_eq!(
        units,
        [
            format!("--unit=poimen-terminal-t1-{pid}-0"),
            format!("--unit=poimen-terminal-t1-{pid}-1")
        ]
    );
    assert!(args.contains(&format!("--\n{}\n", fixture.host.display())));
    assert_eq!(fixture.read("server.log"), "");
}

#[test]
fn the_priority_decides_the_weight_of_the_scope() {
    for (priority, weighted) in [
        (TerminalPriority::Low, true),
        (TerminalPriority::Normal, false),
    ] {
        let fixture = Fixture::new();
        // Records its arguments and fails, so the host starts directly.
        let scoping = fixture.systemd_run("exit 1");
        fixture.run_at(priority, &scoping, START_TIMEOUT).unwrap();

        let args = fixture.read("args");
        for property in ["--property=CPUWeight=20", "--property=IOWeight=20"] {
            assert_eq!(args.lines().any(|a| a == property), weighted, "{args}");
        }
    }
}

#[test]
fn a_failing_systemd_run_starts_the_host_directly_and_says_so_once() {
    let fixture = Fixture::new();
    let scoping = fixture.systemd_run("exit 1");
    fixture.run(&scoping, START_TIMEOUT).unwrap();
    fixture.run(&scoping, START_TIMEOUT).unwrap();

    let log = fixture.read("server.log");
    assert_eq!(log.matches("systemd-run failed").count(), 1, "{log}");
}

#[test]
fn a_hanging_systemd_run_starts_the_host_directly() {
    let fixture = Fixture::new();
    // Waits on its standard input, which the server closed after the start line.
    let scoping = fixture.systemd_run("while :; do :; done");
    fixture.run(&scoping, Duration::from_millis(300)).unwrap();

    assert!(fixture.read("server.log").contains("within"));
}

#[test]
fn without_systemd_run_the_host_starts_directly_and_the_log_says_why_once() {
    let fixture = Fixture::new();
    let scoping = Scoping::new(SystemdRun::Missing("no systemd here"));
    fixture.run(&scoping, START_TIMEOUT).unwrap();
    fixture.run(&scoping, START_TIMEOUT).unwrap();

    let log = fixture.read("server.log");
    assert_eq!(log.matches("no systemd here").count(), 1, "{log}");
}

#[test]
fn an_error_of_the_host_in_a_scope_is_not_tried_again() {
    let fixture = Fixture::new();
    let scoping = fixture.systemd_run(
        "read -r start\necho '{\"type\":\"error\",\"message\":\"could not start fake-shell\"}'",
    );
    let error = fixture.run(&scoping, START_TIMEOUT).unwrap_err();

    assert_eq!(error, "could not start fake-shell");
    assert_eq!(fixture.read("server.log"), "");
}
