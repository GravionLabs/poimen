//! `poimen agent-log` (#2524).

use super::Command;
use crate::agent_log::{AgentLogArgs, Since};

pub fn parse(args: &[String]) -> Result<Command, String> {
    let mut parsed = AgentLogArgs::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut value = || it.next().cloned().ok_or(format!("{a} needs a value"));
        match a.as_str() {
            "--json" => parsed.json = true,
            "--since" => parsed.since = Some(Since::parse(&value()?)?),
            "--caller" => parsed.caller = Some(value()?),
            "--space" => parsed.space = Some(value()?),
            o if o.starts_with('-') => return Err(format!("unknown option `{o}`")),
            w => return Err(format!("unexpected argument `{w}`")),
        }
    }
    Ok(Command::AgentLog(parsed))
}
