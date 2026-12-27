//! Runs a headless harness call (`harness::PrintCall`): the prompt goes to stdin when the harness
//! reads it there, the call has a deadline and can be cancelled.

use std::io::{Read, Write};
use std::path::Path;
use std::process::Stdio;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::gui_path;
use crate::harness::PrintCall;

/// The start of `text` with at most `max` bytes, cut at a character boundary.
pub fn cut(text: &str, max: usize) -> &str {
    let mut end = text.len().min(max);
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    &text[..end]
}

/// Why `program` cannot run a call that carries the prompt as an argument. On Windows a `.cmd` or
/// `.bat` (every npm install) runs through `cmd.exe`, which takes no newline in an argument.
fn batch_refusal(call: &PrintCall, program: &Path, windows: bool) -> Option<String> {
    let extension = program.extension()?.to_str()?.to_ascii_lowercase();
    if !windows || call.input.is_some() || !matches!(extension.as_str(), "cmd" | "bat") {
        return None;
    }
    Some(format!(
        "{} is a .{extension} shim and takes the prompt only as an argument; \
         install its native .exe, or set printStdin in harnesses if it reads stdin",
        call.id
    ))
}

/// Kills the process `pid` and what it started (its own process group on Unix, `taskkill /T` on
/// Windows).
pub(crate) fn kill_tree(pid: u32) {
    #[cfg(unix)]
    let _ = gui_path::command("kill")
        .args(["-KILL", "--", &format!("-{pid}")])
        .stderr(Stdio::null())
        .status();
    #[cfg(windows)]
    let _ = gui_path::command("taskkill")
        .args(["/T", "/F", "/PID", &pid.to_string()])
        .status();
}

fn drain(mut pipe: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
    std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = pipe.read_to_end(&mut buf);
        buf
    })
}

/// Runs `call` in `dir` and returns its stdout. Stops it with what it started when `cancelled` is
/// set or after `timeout`.
pub fn run(
    call: &PrintCall,
    dir: &str,
    cancelled: &AtomicBool,
    timeout: Duration,
) -> Result<String, String> {
    let (program, args) = call
        .argv
        .split_first()
        .ok_or("The harness has no command")?;
    let resolved = gui_path::resolve_program(program, &gui_path::child_path())
        .ok_or_else(|| format!("{program} was not found on the PATH"))?;
    if let Some(refusal) = batch_refusal(call, Path::new(&resolved), cfg!(windows)) {
        return Err(refusal);
    }
    let mut command = gui_path::command(resolved);
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .args(args)
        .current_dir(dir)
        .env("PATH", gui_path::child_path())
        .stdin(if call.input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program} could not be started: {e}"))?;
    // Written beside the reads, so a large prompt and a talkative child cannot block each other.
    // A child that exits without reading all of it is judged by its exit status.
    if let (Some(input), Some(mut pipe)) = (call.input.clone(), child.stdin.take()) {
        std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
    }
    let out = drain(child.stdout.take().expect("piped"));
    let err = drain(child.stderr.take().expect("piped"));
    let pid = child.id();
    let (done, exited) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(child.wait());
    });
    let started = Instant::now();
    let status = loop {
        if cancelled.load(Ordering::SeqCst) {
            kill_tree(pid);
            return Err("Cancelled".into());
        }
        if started.elapsed() >= timeout {
            kill_tree(pid);
            return Err(format!("{program} timed out after {} s", timeout.as_secs()));
        }
        match exited.recv_timeout(Duration::from_millis(50)) {
            Ok(Ok(status)) => break status,
            Ok(Err(e)) => return Err(format!("{program} failed: {e}")),
            Err(_) => {}
        }
    };
    let out = String::from_utf8_lossy(&out.join().unwrap_or_default()).into_owned();
    let err = String::from_utf8_lossy(&err.join().unwrap_or_default()).into_owned();
    if !status.success() {
        let text = if err.trim().is_empty() {
            out.trim()
        } else {
            err.trim()
        };
        return Err(format!("{program} failed: {}", cut(text, 2_000)));
    }
    Ok(out)
}

#[cfg(test)]
#[path = "headless_tests.rs"]
mod tests;
