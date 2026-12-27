//! [`output_within`] and [`full_output_within`]: the output of a child process that has a deadline,
//! for the reads that must not wait for a tool that hangs.

use std::io::{self, ErrorKind, Read};
use std::process::{Command, ExitStatus, Output, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Runs `cmd` without stdin and stderr for at most `limit` and gives its exit status and stdout.
/// `None` when it cannot start or does not end in time; it is killed then.
pub fn output_within(mut cmd: Command, limit: Duration) -> Option<(ExitStatus, Vec<u8>)> {
    cmd.stderr(Stdio::null());
    let out = run(cmd, limit, false).ok()?;
    Some((out.status, out.stdout))
}

/// [`output_within`] with stderr, and with the reason when there is no output: a child that did not
/// end in time is [`ErrorKind::TimedOut`].
pub fn full_output_within(mut cmd: Command, limit: Duration) -> io::Result<Output> {
    cmd.stderr(Stdio::piped());
    run(cmd, limit, false)
}

/// [`full_output_within`] that also kills what the child started (the transport of a `git fetch`).
pub(crate) fn tree_output_within(mut cmd: Command, limit: Duration) -> io::Result<Output> {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);
    cmd.stderr(Stdio::piped());
    run(cmd, limit, true)
}

/// Reads `stream` to its end on a thread of its own; no stream is empty output.
fn read(stream: Option<impl Read + Send + 'static>) -> mpsc::Receiver<io::Result<Vec<u8>>> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stream.map_or(Ok(0), |mut s| s.read_to_end(&mut bytes));
        let _ = tx.send(read.map(|_| bytes));
    });
    rx
}

fn run(mut cmd: Command, limit: Duration, tree: bool) -> io::Result<Output> {
    let deadline = Instant::now() + limit;
    let mut child = cmd.stdin(Stdio::null()).stdout(Stdio::piped()).spawn()?;
    let stdout = read(child.stdout.take());
    let stderr = read(child.stderr.take());
    let left = || deadline.saturating_duration_since(Instant::now());
    if let Ok(Ok(stdout)) = stdout.recv_timeout(left())
        && let Ok(Ok(stderr)) = stderr.recv_timeout(left())
    {
        // The end of the output comes just before the exit.
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(status)) => {
                    return Ok(Output {
                        status,
                        stdout,
                        stderr,
                    });
                }
                Ok(None) => thread::park_timeout(Duration::from_millis(1)),
                Err(_) => break,
            }
        }
    }
    if tree {
        crate::headless::kill_tree(child.id());
    }
    let _ = child.kill();
    // Reaped aside: a child in an uninterruptible wait ends only when that does.
    thread::spawn(move || child.wait());
    Err(ErrorKind::TimedOut.into())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use crate::gui_path::command;

    fn sh(script: &str) -> Command {
        let mut cmd = command("sh");
        cmd.args(["-c", script]);
        cmd
    }

    #[test]
    fn gives_the_output_and_status_of_a_child_that_ends() {
        let (status, out) =
            output_within(sh("printf hi; exit 3"), Duration::from_secs(20)).unwrap();
        assert_eq!((status.code(), out.as_slice()), (Some(3), b"hi".as_slice()));
    }

    #[test]
    fn a_missing_program_gives_nothing() {
        let cmd = command("/nonexistent-poimen-tool");
        assert!(output_within(cmd, Duration::from_secs(20)).is_none());
    }

    #[test]
    fn the_full_output_has_stderr_and_tells_a_timeout_from_a_missing_program() {
        let out = full_output_within(sh("echo no >&2; exit 3"), Duration::from_secs(20)).unwrap();
        assert_eq!(
            (out.status.code(), out.stderr.as_slice()),
            (Some(3), b"no\n".as_slice())
        );
        let slow = full_output_within(sh("exec sleep 60"), Duration::from_millis(200));
        assert_eq!(slow.unwrap_err().kind(), ErrorKind::TimedOut);
        let missing = command("/nonexistent-poimen-tool");
        let missing = full_output_within(missing, Duration::from_secs(20));
        assert_eq!(missing.unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn what_the_child_started_is_killed_with_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let script = format!("sleep 60 & echo $! > '{}'; wait", file.display());
        let out = tree_output_within(sh(&script), Duration::from_secs(1));
        assert_eq!(out.unwrap_err().kind(), ErrorKind::TimedOut);
        gone(&std::fs::read_to_string(&file).unwrap());
    }

    /// Waits until process `pid` is gone; 20 s is far below the 60 it would sleep.
    fn gone(pid: &str) {
        let end = Instant::now() + Duration::from_secs(20);
        while sh(&format!("kill -0 {} 2>/dev/null", pid.trim()))
            .status()
            .unwrap()
            .success()
        {
            assert!(Instant::now() < end, "the child still runs");
            thread::yield_now();
        }
    }

    #[test]
    fn a_child_past_the_deadline_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let script = format!("echo $$ > '{}'; exec sleep 60", file.display());
        assert!(output_within(sh(&script), Duration::from_secs(1)).is_none());
        // `kill -0` fails once the child is gone and reaped.
        gone(&std::fs::read_to_string(&file).unwrap());
    }
}
