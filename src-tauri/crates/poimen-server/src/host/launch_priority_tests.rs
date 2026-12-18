//! The priority of a host per `terminalPriority`: the chosen values on every OS, the nice value of
//! a started host on macOS.

use super::*;

#[test]
fn low_adds_the_below_normal_class_to_the_creation_flags() {
    assert_eq!(creation_flags(TerminalPriority::Low), 0x0800_4200);
    assert_eq!(creation_flags(TerminalPriority::Normal), 0x0800_0200);
}

#[test]
fn low_is_nice_10_and_normal_is_left_alone() {
    assert_eq!(nice_value(TerminalPriority::Low), Some(10));
    assert_eq!(nice_value(TerminalPriority::Normal), None);
}

/// A shell script in place of the host: it reads the start line, as the host does before it starts
/// its command, then records the nice value its child has.
#[cfg(target_os = "macos")]
#[test]
fn a_started_host_and_its_child_have_the_nice_value_of_the_setting() {
    use std::os::unix::fs::PermissionsExt;

    let own = rustix::process::getpriority_process(None).unwrap();
    for (priority, nice) in [(TerminalPriority::Low, 10), (TerminalPriority::Normal, own)] {
        let dir = tempfile::TempDir::new().unwrap();
        let host = dir.path().join("poimen-pty-host");
        let seen = dir.path().join("nice");
        let body = format!(
            "#!/bin/sh\nread -r start\nsh -c 'ps -o nice= -p $$' > '{}'\necho '{}'\n",
            seen.display(),
            r#"{"type":"hello","host_version":1,"version":"0","pid":1,"size":{"cols":80,"rows":24},"endpoint":"/e","seq":0}"#
        );
        std::fs::write(&host, body).unwrap();
        std::fs::set_permissions(&host, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = dir.path().join("server.log");
        let target = Target {
            program: &host,
            terminal_id: "t1",
            log: &log,
            timeout: START_TIMEOUT,
            priority,
        };
        let start: HostStart = serde_json::from_value(serde_json::json!({
            "endpoint": dir.path().join("t1"),
            "spawn": {"argv": ["true"], "cwd": "/", "cols": 80, "rows": 24},
        }))
        .unwrap();
        let mut child =
            run_binary(&target, &Scoping::new(SystemdRun::NotLinux), &start, None).unwrap();
        let _ = child.wait();

        let seen = std::fs::read_to_string(&seen).unwrap();
        assert_eq!(seen.trim(), nice.to_string(), "{priority:?}");
    }
}
