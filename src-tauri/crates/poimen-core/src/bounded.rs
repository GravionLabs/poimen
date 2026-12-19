//! [`output_within`]: the output of a child process that has a deadline, for the reads that must
//! not wait for a tool that hangs.

use std::io::Read;
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

/// Runs `cmd` without stdin and stderr for at most `limit` and gives its exit status and stdout.
/// `None` when it cannot start or does not end in time; it is killed then.
pub fn output_within(mut cmd: Command, limit: Duration) -> Option<(ExitStatus, Vec<u8>)> {
    let deadline = Instant::now() + limit;
    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    let mut stdout = child.stdout.take()?;
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut bytes = Vec::new();
        let read = stdout.read_to_end(&mut bytes);
        let _ = tx.send(read.map(|_| bytes));
    });
    if let Ok(Ok(bytes)) = rx.recv_timeout(limit) {
        // The end of the output comes just before the exit.
        while Instant::now() < deadline {
            match child.try_wait() {
                Ok(Some(status)) => return Some((status, bytes)),
                Ok(None) => thread::park_timeout(Duration::from_millis(1)),
                Err(_) => break,
            }
        }
    }
    let _ = child.kill();
    // Reaped aside: a child in an uninterruptible wait ends only when that does.
    thread::spawn(move || child.wait());
    None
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
    fn a_child_past_the_deadline_is_killed() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pid");
        let script = format!("echo $$ > '{}'; exec sleep 60", file.display());
        assert!(output_within(sh(&script), Duration::from_secs(1)).is_none());
        let pid = std::fs::read_to_string(&file).unwrap();
        // `kill -0` fails once the child is gone and reaped; 20 s is far below its 60.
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
}
