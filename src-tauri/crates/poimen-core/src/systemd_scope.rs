//! Transient systemd user scopes: the `systemd-run` command line that starts a program in a
//! cgroup of its own. The app starts `poimen-server` in one (#1231), the server each
//! `poimen-pty-host` (#2097).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use crate::gui_path;
use crate::terminal_priority::TerminalPriority;

/// Where systemd announces that it runs as the init system (`sd_booted(3)`).
const BOOTED_MARKER: &str = "/run/systemd/system";

/// Whether this system runs systemd (always `false` off Linux).
pub fn booted() -> bool {
    cfg!(target_os = "linux") && Path::new(BOOTED_MARKER).is_dir()
}

/// `systemd-run` on `path`, when the system runs systemd.
pub fn find(path: &str) -> Option<PathBuf> {
    if !booted() {
        return None;
    }
    gui_path::resolve_program("systemd-run", path)
}

/// Whether `/proc/<pid>/cgroup` names a unit below the user manager (`user@<uid>.service`). A
/// process outside it (an SSH or console session scope) must not move its children in: the user
/// manager stops with the last session unless lingering is on, and ends its scopes.
pub fn under_user_manager(cgroup: &str) -> bool {
    cgroup.lines().any(|line| {
        line.split('/')
            .any(|part| part.starts_with("user@") && part.ends_with(".service"))
    })
}

/// The arguments of `systemd-run` that start `program` in a user scope named `unit`:
/// `--collect` removes the unit even when it failed, `--quiet` keeps its messages out of the
/// way. The scope runs `program` in the foreground, with the environment, directory and standard
/// streams of the caller. A `Low` `priority` gives the scope a fifth of the default CPU and I/O
/// weight.
pub fn scope_args(
    program: &Path,
    unit: &str,
    description: &str,
    priority: TerminalPriority,
) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["--user", "--scope", "--collect", "--quiet"]
        .iter()
        .map(OsString::from)
        .collect();
    args.push(format!("--description={description}").into());
    args.push(format!("--unit={unit}").into());
    if priority == TerminalPriority::Low {
        args.push("--property=CPUWeight=20".into());
        args.push("--property=IOWeight=20".into());
    }
    args.push("--".into());
    args.push(program.as_os_str().to_owned());
    args
}

/// `name` with every character a unit name should not hold replaced by `-`.
fn safe_name(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' {
                c
            } else {
                '-'
            }
        })
        .collect()
}

/// The unit name for a server of `program` started by the app with process id `pid`
/// (`poimen-server-1234`, `poimen-server-rc-1234`): unique per app process.
pub fn unit_name(program: &Path, pid: u32) -> String {
    let stem = program
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "poimen-server".into());
    format!("{}-{pid}", safe_name(&stem))
}

/// The unit name for the host of `terminal_id`, started by the server with process id `pid` as
/// its `nth` scope. Two servers can hand out the same terminal id, and a resumed terminal keeps
/// its id while a detached process of its first run may still hold the old unit.
pub fn terminal_unit_name(terminal_id: &str, pid: u32, nth: u64) -> String {
    format!("poimen-terminal-{}-{pid}-{nth}", safe_name(terminal_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args_for(priority: TerminalPriority) -> Vec<OsString> {
        scope_args(
            Path::new("/opt/poimen-pty-host"),
            "poimen-terminal-t1-7-0",
            "poimen terminal t1",
            priority,
        )
    }

    #[test]
    fn a_normal_scope_has_no_weights() {
        assert_eq!(
            args_for(TerminalPriority::Normal),
            [
                "--user",
                "--scope",
                "--collect",
                "--quiet",
                "--description=poimen terminal t1",
                "--unit=poimen-terminal-t1-7-0",
                "--",
                "/opt/poimen-pty-host"
            ]
        );
    }

    #[test]
    fn a_low_scope_has_a_low_cpu_and_io_weight() {
        assert_eq!(
            args_for(TerminalPriority::Low),
            [
                "--user",
                "--scope",
                "--collect",
                "--quiet",
                "--description=poimen terminal t1",
                "--unit=poimen-terminal-t1-7-0",
                "--property=CPUWeight=20",
                "--property=IOWeight=20",
                "--",
                "/opt/poimen-pty-host"
            ]
        );
    }

    #[test]
    fn the_unit_name_is_safe_and_per_channel() {
        assert_eq!(
            unit_name(Path::new("/x/poimen-server"), 12),
            "poimen-server-12"
        );
        assert_eq!(
            unit_name(Path::new("/x/poimen-server-rc.exe"), 3),
            "poimen-server-rc-3"
        );
        assert_eq!(unit_name(Path::new("/x/a b_c"), 1), "a-b-c-1");
    }

    #[test]
    fn a_terminal_unit_name_is_unique_per_id_server_and_start() {
        assert_eq!(terminal_unit_name("t1", 7, 0), "poimen-terminal-t1-7-0");
        assert_eq!(
            terminal_unit_name("a/b c", 7, 2),
            "poimen-terminal-a-b-c-7-2"
        );
    }

    #[test]
    fn only_a_cgroup_below_the_user_manager_counts() {
        assert!(under_user_manager(
            "0::/user.slice/user-1000.slice/user@1000.service/app.slice/poimen-server-1.scope\n"
        ));
        assert!(!under_user_manager(
            "0::/user.slice/user-1000.slice/session-3.scope\n"
        ));
        assert!(!under_user_manager("0::/system.slice/ssh.service\n"));
        assert!(!under_user_manager(""));
    }
}
