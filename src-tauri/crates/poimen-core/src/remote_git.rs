//! The git calls that talk to a remote: each ends within [`LIMIT`], so a dead connection or a
//! prompt for credentials gives an error and not a request or a sweep that never ends.

use std::cell::Cell;
use std::io::ErrorKind;
use std::path::Path;
use std::time::Duration;

use crate::sandbox_roots::Records;

/// How long one call to a remote may take.
pub(crate) const LIMIT: Duration = Duration::from_secs(60);

/// What the error of a call that ran out of time says.
const TIMED_OUT: &str = "did not answer within";

thread_local! {
    static OVERRIDE: Cell<Option<Duration>> = const { Cell::new(None) };
}

/// Runs `f` with `limit` in place of [`LIMIT`] on this thread; for tests.
#[doc(hidden)]
pub fn with_limit<T>(limit: Duration, f: impl FnOnce() -> T) -> T {
    let before = OVERRIDE.replace(Some(limit));
    let result = f();
    OVERRIDE.set(before);
    result
}

/// Whether `reason` holds the error of a call that ran out of time.
pub fn timed_out(reason: &str) -> bool {
    reason.contains(TIMED_OUT)
}

/// `git -C dir <args>` for a call that talks to a remote: without a terminal prompt, and killed
/// with what it started after the limit. The output is trimmed stdout; the error names the command.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<String, String> {
    git_with(&crate::sandbox_roots::load(), dir, args)
}

/// [`git`] with given records of the sandboxes.
pub(crate) fn git_with(records: &Records, dir: &Path, args: &[&str]) -> Result<String, String> {
    let limit = OVERRIDE.get().unwrap_or(LIMIT);
    let mut cmd = crate::git_command::git_with(records, dir, args)?;
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    let command = args.join(" ");
    let out = crate::bounded::tree_output_within(cmd, limit).map_err(|e| match e.kind() {
        ErrorKind::TimedOut => format!("git {command} {TIMED_OUT} {} s", limit.as_secs()),
        _ => format!("git could not be started: {e}"),
    })?;
    if out.status.success() {
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    } else {
        let err = String::from_utf8_lossy(&out.stderr);
        Err(format!("git {command} failed: {}", err.trim()))
    }
}

#[cfg(all(test, unix))]
pub(crate) mod tests {
    use super::*;

    /// Makes `origin` of the repository of `dir` a git that never ends for `fetch` and
    /// `ls-remote`: the program that serves them sleeps.
    pub(crate) fn hang_origin(dir: &Path) {
        let args = ["config", "remote.origin.uploadpack", "exec sleep 30 #"];
        crate::worktree::git(dir, &args).unwrap();
    }
}
