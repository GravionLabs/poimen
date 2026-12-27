//! The arguments of `wait`, `read` and `close`.

use super::{Command, Request, exactly, switch};
use crate::mcp::READ_LINES_MAX;

/// The arguments of `poimen wait`.
#[derive(Debug, PartialEq, Eq)]
pub struct WaitArgs {
    pub terminals: Vec<String>,
    /// Seconds; without it the wait has no deadline.
    pub timeout: Option<u64>,
    pub json: bool,
}

pub(super) fn parse_wait(args: &[String]) -> Result<Command, String> {
    let (mut terminals, mut timeout, mut json) = (Vec::new(), None, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => json = true,
            "--timeout" => {
                let value = it.next().ok_or("--timeout needs a value")?;
                timeout = Some(
                    value
                        .parse()
                        .map_err(|_| format!("--timeout needs whole seconds, got `{value}`"))?,
                );
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            id => terminals.push(id.to_string()),
        }
    }
    if terminals.is_empty() {
        return Err("missing terminal id".into());
    }
    Ok(Command::Wait(WaitArgs {
        terminals,
        timeout,
        json,
    }))
}

pub(super) fn parse_read(args: &[String]) -> Result<Command, String> {
    let (mut words, mut lines, mut agent, mut json) = (Vec::new(), None, false, false);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--agent" => agent = true,
            "--json" => json = true,
            "--lines" => {
                let value = it.next().ok_or("--lines needs a value")?;
                let n = value.parse().ok();
                lines = Some(
                    n.filter(|n| (1..=READ_LINES_MAX).contains(n))
                        .ok_or_else(|| {
                            format!("--lines needs 1 to {READ_LINES_MAX}, got `{value}`")
                        })?,
                );
            }
            flag if flag.starts_with('-') => return Err(format!("unknown option `{flag}`")),
            word => words.push(word.to_string()),
        }
    }
    if agent && lines.is_some() {
        return Err("--lines is for the screen; it cannot be used with --agent".into());
    }
    let [terminal] = exactly(words, "terminal id")?;
    Ok(Command::Request(Request::Read {
        terminal,
        lines,
        agent,
        json,
    }))
}

pub(super) fn parse_close(args: &[String]) -> Result<Command, String> {
    let (yes, words) = switch(args, "--yes")?;
    let [terminal] = exactly(words, "terminal id")?;
    Ok(Command::Request(Request::Close { terminal, yes }))
}
