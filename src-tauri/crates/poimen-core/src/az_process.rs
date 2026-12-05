//! Process side of the `az` client: spawn, pipes and timeout (no tests here, see `azure_devops.rs`).

use std::io;
use std::process::Stdio;
use std::time::{Duration, Instant};

use crate::github::Output;
use crate::gui_path;

/// How long one `az` call may run before it is killed.
const AZ_TIMEOUT: Duration = Duration::from_secs(60);

pub(crate) fn run_az(args: &[String], input: Option<&str>) -> io::Result<Output> {
    let path = gui_path::child_path();
    // On Windows `az` is `az.cmd`; `resolve_program` honours PATHEXT.
    let program = gui_path::resolve_program("az", &path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "az not found"))?;
    let mut child = gui_path::command(program)
        .args(args)
        .env("PATH", &path)
        .env("NO_COLOR", "1")
        .env("AZURE_CORE_NO_COLOR", "true")
        // Never install an extension behind the user's back, never prompt.
        .env("AZURE_EXTENSION_USE_DYNAMIC_INSTALL", "no")
        .env("AZURE_CORE_COLLECT_TELEMETRY", "false")
        .stdin(if input.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    if let (Some(text), Some(mut pipe)) = (input, child.stdin.take()) {
        let text = text.to_owned();
        std::thread::spawn(move || {
            let _ = io::Write::write_all(&mut pipe, text.as_bytes());
        });
    }
    let read = |pipe: Option<Box<dyn io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut buf = Vec::new();
            if let Some(mut pipe) = pipe {
                let _ = pipe.read_to_end(&mut buf);
            }
            String::from_utf8_lossy(&buf).into_owned()
        })
    };
    let stdout = read(child.stdout.take().map(|p| Box::new(p) as _));
    let stderr = read(child.stderr.take().map(|p| Box::new(p) as _));
    let deadline = Instant::now() + AZ_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "az timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}
