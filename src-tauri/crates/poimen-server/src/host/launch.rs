//! Starting a host binary or an in-process host.

use poimen_core::systemd_scope::{scope_args, terminal_unit_name};
use poimen_core::terminal_priority::TerminalPriority;

use super::scope::{Scoping, SystemdRun};
use super::*;

#[cfg(all(test, target_os = "linux"))]
#[path = "launch_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "launch_priority_tests.rs"]
mod priority_tests;

/// The flags the host is created with on Windows: `CREATE_NEW_PROCESS_GROUP | CREATE_NO_WINDOW`,
/// plus `BELOW_NORMAL_PRIORITY_CLASS` at low priority, which its children inherit.
#[cfg(any(test, windows))]
fn creation_flags(priority: TerminalPriority) -> u32 {
    let flags = 0x0000_0200 | 0x0800_0000;
    match priority {
        TerminalPriority::Low => flags | 0x0000_4000,
        TerminalPriority::Normal => flags,
    }
}

/// The nice value the host gets on macOS; `None` leaves the server's. Not a background QoS,
/// which would keep builds on the efficiency cores even without load.
#[cfg(any(test, target_os = "macos"))]
fn nice_value(priority: TerminalPriority) -> Option<i32> {
    match priority {
        TerminalPriority::Low => Some(10),
        TerminalPriority::Normal => None,
    }
}

/// Renices the host, which has one process yet: it starts its command only after the start line,
/// so the command inherits the value. Not a `pre_exec`, which needs `unsafe`. A failure leaves
/// the host at normal priority and is logged once per server.
#[cfg(target_os = "macos")]
fn lower_priority(pid: u32, target: &Target<'_>) {
    static SAID: AtomicBool = AtomicBool::new(false);
    let Some(nice) = nice_value(target.priority) else {
        return;
    };
    let pid = i32::try_from(pid)
        .ok()
        .and_then(rustix::process::Pid::from_raw);
    if let Err(e) = rustix::process::setpriority_process(pid, nice)
        && !SAID.swap(true, Ordering::SeqCst)
    {
        crate::log::line(
            target.log,
            "host",
            &format!("hosts run at normal priority: could not set nice {nice}: {e}"),
        );
    }
}

/// Creates the private `hosts` directory and removes a stale entry at the endpoint (a host of an
/// earlier server that ended); a host that still answers there is an error.
pub(super) fn prepare_endpoint(endpoint: &Path) -> Result<(), String> {
    if let Some(dir) = endpoint.parent().filter(|d| !d.as_os_str().is_empty()) {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder
            .create(dir)
            .map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    }
    match transport::inspect(endpoint) {
        Ok(Entry::Socket) if transport::is_listening(endpoint) => {
            Err(format!("a host already listens on {}", endpoint.display()))
        }
        Ok(Entry::Socket) => std::fs::remove_file(endpoint)
            .map_err(|e| format!("could not remove {}: {e}", endpoint.display())),
        _ => Ok(()),
    }
}

/// Starts the host; for a binary also the process, to reap it (or kill it when it cannot be
/// reached).
pub(super) fn launch(
    host: &PtyHost,
    spec: &Spec<'_>,
    start: &HostStart,
    stderr: Option<std::fs::File>,
) -> Result<Option<std::process::Child>, String> {
    match host {
        PtyHost::Launch(f) => f(start).map(|()| None),
        PtyHost::Binary(program) => {
            if !program.is_file() {
                return Err(format!(
                    "poimen-pty-host is missing: {} (it ships next to poimen-server)",
                    program.display()
                ));
            }
            let target = Target {
                program,
                terminal_id: spec.terminal_id,
                log: spec.log,
                timeout: START_TIMEOUT,
                priority: spec.priority,
            };
            run_binary(&target, Scoping::of_this_server(), start, stderr).map(Some)
        }
    }
}

/// The host to start and where to say what went wrong.
struct Target<'a> {
    program: &'a Path,
    terminal_id: &'a str,
    /// The server's `server.log`.
    log: &'a Path,
    timeout: Duration,
    /// The weight of the scope, the nice value or the priority class.
    priority: TerminalPriority,
}

/// Why a command did not give a host.
struct Failure {
    message: String,
    /// The host never ran or never said a line, so it can be started another way.
    silent: bool,
}

/// Runs the host binary, in a transient systemd scope of its own where there is one (#2097).
/// When the scope cannot be made, the binary is run directly, and the log says why, once per
/// server.
#[allow(clippy::disallowed_methods)] // `run_host` sets CREATE_NO_WINDOW; gui_path is the app's
fn run_binary(
    target: &Target<'_>,
    scoping: &Scoping,
    start: &HostStart,
    stderr: Option<std::fs::File>,
) -> Result<std::process::Child, String> {
    use std::process::Command;
    let why = match &scoping.systemd_run {
        SystemdRun::NotLinux => None,
        SystemdRun::Missing(reason) => Some((*reason).to_string()),
        SystemdRun::At(systemd_run) => {
            let unit =
                terminal_unit_name(target.terminal_id, std::process::id(), scoping.next_unit());
            let description = format!("poimen terminal {}", target.terminal_id);
            let mut command = Command::new(systemd_run);
            command.args(scope_args(
                target.program,
                &unit,
                &description,
                target.priority,
            ));
            let log = stderr.as_ref().and_then(|f| f.try_clone().ok());
            match run_host(command, start, log, target) {
                Ok(child) => return Ok(child),
                Err(Failure {
                    message,
                    silent: true,
                }) => Some(format!("systemd-run failed: {message}")),
                Err(failure) => return Err(failure.message),
            }
        }
    };
    let child = run_host(Command::new(target.program), start, stderr, target)
        .map_err(|failure| failure.message)?;
    if let Some(why) = why
        && !scoping.said.swap(true, Ordering::SeqCst)
    {
        crate::log::line(
            target.log,
            "host",
            &format!(
                "hosts share the server's cgroup, without a systemd scope of their own: {why}"
            ),
        );
    }
    Ok(child)
}

/// Runs `command` (the host, or `systemd-run` that becomes it) in its own process group without
/// a terminal, writes the start line and waits for `hello` (or the host's `error`) on its stdout.
fn run_host(
    mut command: std::process::Command,
    start: &HostStart,
    stderr: Option<std::fs::File>,
    target: &Target<'_>,
) -> Result<std::process::Child, Failure> {
    use std::process::Stdio;
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(stderr.map_or_else(Stdio::null, Stdio::from));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        // Signals to the server's group (a Ctrl+C in the terminal that started it) do not reach
        // the host, which is meant to outlive the server.
        command.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(creation_flags(target.priority));
    }
    let mut child = command.spawn().map_err(|e| Failure {
        message: format!(
            "could not start {}: {e}",
            Path::new(command.get_program()).display()
        ),
        silent: true,
    })?;
    // Before the start line: see `lower_priority`.
    #[cfg(target_os = "macos")]
    lower_priority(child.id(), target);
    let fail = |child: &mut std::process::Child, message: String, silent: bool| {
        let _ = child.kill();
        let _ = child.wait();
        Err(Failure { message, silent })
    };
    let written = child
        .stdin
        .take()
        .map(|mut stdin| stdin.write_all(&to_line(start)));
    if let Some(Err(e)) = written {
        return fail(&mut child, format!("could not start the host: {e}"), true);
    }
    let Some(stdout) = child.stdout.take() else {
        return fail(&mut child, "the host has no stdout".into(), true);
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let _ = tx.send(first_line(stdout));
    });
    let line = match rx.recv_timeout(target.timeout) {
        Ok(Ok(line)) => line,
        Ok(Err(e)) => return fail(&mut child, format!("the host did not answer: {e}"), true),
        Err(_) => {
            let message = format!(
                "the host did not answer within {} s",
                target.timeout.as_secs()
            );
            // A `systemd-run` that still waits for the user manager has not run the host; a
            // host that is only slow may have started the command, which must not run twice.
            let silent = still_systemd_run(child.id());
            return fail(&mut child, message, silent);
        }
    };
    match poimen_protocol::host::parse_host_line(&line) {
        Ok(HostMessage::Hello { .. }) => Ok(child),
        Ok(HostMessage::Error { message }) => fail(&mut child, message, false),
        _ => fail(
            &mut child,
            format!("the host answered {:?}", line.trim_end()),
            false,
        ),
    }
}

/// Whether process `pid` has not yet become the program `systemd-run` executes (Linux).
fn still_systemd_run(pid: u32) -> bool {
    std::fs::read_to_string(format!("/proc/{pid}/comm"))
        .is_ok_and(|name| name.trim_end() == "systemd-run")
}

fn first_line(input: impl Read) -> io::Result<String> {
    let mut line = String::new();
    BufReader::new(input).read_line(&mut line)?;
    if line.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "it ended without a line",
        ));
    }
    Ok(line)
}
