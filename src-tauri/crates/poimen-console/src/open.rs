//! `poimen open`: hands a checked `poimen://` link to the opener of the system, which starts the
//! installed app or passes the link to the running one. No server is involved.

use std::ffi::OsString;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

use poimen_core::gui_path;

/// How long the opener may run before it counts as having taken the link: the generic `xdg-open`
/// runs the app itself and returns only when the app ends.
const OPENER_WAIT: Duration = Duration::from_secs(10);

/// Said after every failure: only an installed app registers the scheme.
const HINT: &str = "poimen:// links need the installed poimen app (the AppImage does not register them): https://gravionlabs.github.io/poimen/guide/installation";

/// The program that opens a link, the arguments before it and how long it is waited for.
#[derive(Debug)]
pub struct Opener {
    pub program: OsString,
    pub args: Vec<OsString>,
    pub wait: Duration,
}

impl Opener {
    /// `open`, `xdg-open`, or on Windows the URL handler without `cmd`, which would read the `&` of
    /// a link.
    pub fn system() -> Self {
        let (program, args): (&str, &[&str]) = if cfg!(target_os = "macos") {
            ("/usr/bin/open", &[])
        } else if cfg!(windows) {
            ("rundll32.exe", &["url.dll,FileProtocolHandler"])
        } else {
            ("xdg-open", &[])
        };
        Self {
            program: program.into(),
            args: args.iter().map(Into::into).collect(),
            wait: OPENER_WAIT,
        }
    }

    /// Runs the opener with `link` as one argument; the error is the message for the user.
    pub fn open(&self, link: &str) -> Result<(), String> {
        let name = self.program.to_string_lossy();
        let failed = |reason: String| format!("could not open the link: {reason}\n{HINT}");
        let mut command = gui_path::command(&self.program);
        command
            .args(&self.args)
            .arg(link)
            // The app it may start must not write into this terminal.
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Nor end with it: Ctrl+C and a closing terminal signal the process group.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command
            .spawn()
            .map_err(|e| failed(format!("{name}: {e}")))?;
        let started = Instant::now();
        loop {
            match child.try_wait() {
                Ok(Some(status)) if status.success() => return Ok(()),
                Ok(Some(status)) => return Err(failed(format!("{name} ended with {status}"))),
                Ok(None) if started.elapsed() >= self.wait => return Ok(()),
                Ok(None) => thread::sleep(Duration::from_millis(20)),
                Err(e) => return Err(failed(format!("{name}: {e}"))),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LINK: &str = "poimen://task?repo=acme/app&issue=12&pr=34";

    /// A fake opener: `sh` runs `script`, which gets the link as `$1`.
    #[cfg(unix)]
    fn fake(dir: &std::path::Path, script: &str, wait: Duration) -> Opener {
        let path = dir.join("opener.sh");
        std::fs::write(&path, script).unwrap();
        Opener {
            program: "/bin/sh".into(),
            args: vec![path.into()],
            wait,
        }
    }

    #[cfg(unix)]
    #[test]
    fn the_opener_gets_the_link_as_one_argument() {
        let dir = tempfile::tempdir().unwrap();
        let seen = dir.path().join("seen");
        let script = format!("printf '%s|%s' \"$#\" \"$1\" > '{}'", seen.display());
        let opener = fake(dir.path(), &script, Duration::from_secs(30));
        assert_eq!(opener.open(LINK), Ok(()));
        assert_eq!(std::fs::read_to_string(seen).unwrap(), format!("1|{LINK}"));
    }

    #[cfg(unix)]
    #[test]
    fn a_failing_opener_is_an_error_with_the_hint() {
        let dir = tempfile::tempdir().unwrap();
        let error = fake(dir.path(), "exit 4", Duration::from_secs(30))
            .open(LINK)
            .unwrap_err();
        assert!(error.contains("exit status: 4"), "{error}");
        assert!(error.contains("installed poimen app"), "{error}");
    }

    #[cfg(unix)]
    #[test]
    fn an_opener_that_keeps_running_has_taken_the_link() {
        let dir = tempfile::tempdir().unwrap();
        // It would fail only after the wait is over; it ends on its own.
        let opener = fake(dir.path(), "sleep 5; exit 1", Duration::ZERO);
        assert_eq!(opener.open(LINK), Ok(()));
    }

    #[test]
    fn a_missing_opener_is_an_error_with_the_hint() {
        let dir = tempfile::tempdir().unwrap();
        let opener = Opener {
            program: dir.path().join("no-opener").into(),
            args: Vec::new(),
            wait: OPENER_WAIT,
        };
        let error = opener.open(LINK).unwrap_err();
        assert!(error.contains("no-opener"), "{error}");
        assert!(error.contains("installed poimen app"), "{error}");
    }
}
