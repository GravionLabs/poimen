//! The side effects of the `gh` client: the `Runner` it is generic over and the real one that
//! starts `gh` (with `GH_HOST` for a GitHub Enterprise Server host).

use std::io::{self, Read};
use std::process::Stdio;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::gui_path;

/// How long one `gh` call may run before it is killed.
const GH_TIMEOUT: Duration = Duration::from_secs(60);

/// Output of a finished child process.
pub struct Output {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// The side effects the client needs; faked in tests.
pub trait Runner {
    /// Runs `gh` with `args`. `ErrorKind::NotFound` means `gh` is not installed.
    fn gh(&self, args: &[String]) -> io::Result<Output>;
    /// Runs `gh` with `args` and `input` on its standard input (a body that must not go through
    /// argv). A runner that cannot do this answers `ErrorKind::Unsupported`.
    fn gh_input(&self, _args: &[String], _input: &str) -> io::Result<Output> {
        Err(io::Error::from(io::ErrorKind::Unsupported))
    }
    /// Like [`gh`](Self::gh) against the GitHub Enterprise Server `host` (`GH_HOST`). A runner
    /// that knows no hosts runs it as plain `gh`.
    fn gh_on(&self, _host: &str, args: &[String]) -> io::Result<Output> {
        self.gh(args)
    }
    /// Like [`gh_input`](Self::gh_input) against the GitHub Enterprise Server `host`.
    fn gh_input_on(&self, _host: &str, args: &[String], input: &str) -> io::Result<Output> {
        self.gh_input(args, input)
    }
    /// Wall-clock time since the Unix epoch.
    fn now(&self) -> Duration;
}

/// Whether `host` is github.com (any case, a trailing dot): the host `gh` uses without `GH_HOST`.
pub fn is_github_com(host: &str) -> bool {
    host.trim_end_matches('.')
        .eq_ignore_ascii_case("github.com")
}

pub struct SystemRunner;

impl Runner for SystemRunner {
    fn gh(&self, args: &[String]) -> io::Result<Output> {
        run_gh(None, args, None)
    }

    fn gh_input(&self, args: &[String], input: &str) -> io::Result<Output> {
        run_gh(None, args, Some(input))
    }

    fn gh_on(&self, host: &str, args: &[String]) -> io::Result<Output> {
        run_gh(Some(host), args, None)
    }

    fn gh_input_on(&self, host: &str, args: &[String], input: &str) -> io::Result<Output> {
        run_gh(Some(host), args, Some(input))
    }

    fn now(&self) -> Duration {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
    }
}

fn run_gh(host: Option<&str>, args: &[String], input: Option<&str>) -> io::Result<Output> {
    let path = gui_path::child_path();
    let program = gui_path::resolve_program("gh", &path)
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "gh not found"))?;
    let mut command = gui_path::command(program);
    command
        .args(args)
        .env("PATH", &path)
        .env("GH_PROMPT_DISABLED", "1")
        .env("NO_COLOR", "1");
    if let Some(host) = host.filter(|h| !is_github_com(h)) {
        command.env("GH_HOST", host);
    }
    let mut child = command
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
        // A thread, so a large body cannot block on a full pipe; dropping `pipe` closes it.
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
    let deadline = Instant::now() + GH_TIMEOUT;
    let status = loop {
        if let Some(status) = child.try_wait()? {
            break status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, "gh timed out"));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    Ok(Output {
        code: status.code(),
        stdout: stdout.join().unwrap_or_default(),
        stderr: stderr.join().unwrap_or_default(),
    })
}
