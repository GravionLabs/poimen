//! `poimen agent-log` (#2524): prints `agents.log` of the local state directory, where
//! poimen-server records what agents wrote and who or what allowed it.

use std::io::{self, Write};
use std::path::Path;

use poimen_protocol::files::{AGENT_LOG, utc};
use serde_json::Value;

/// The arguments of `poimen agent-log`.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AgentLogArgs {
    pub since: Option<Since>,
    /// A terminal id.
    pub caller: Option<String>,
    /// A space id or name.
    pub space: Option<String>,
    pub json: bool,
}

/// `--since`: a time, or how long ago.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Since {
    /// `YYYY-MM-DDTHH:MM:SSZ`.
    Time(String),
    Ago {
        secs: u64,
    },
}

impl Since {
    /// `30s`, `15m`, `2h`, `7d`, a day `2026-12-27` or a UTC time `2026-12-27T13:05[:09]Z`.
    pub fn parse(text: &str) -> Result<Self, String> {
        let bad = || {
            format!(
                "--since takes a duration (30s, 15m, 2h, 7d) or a UTC time (2026-12-27 or \
                 2026-12-27T13:05:00Z), not `{text}`"
            )
        };
        let unit = |u| match u {
            's' => Some(1),
            'm' => Some(60),
            'h' => Some(3600),
            'd' => Some(86_400),
            _ => None,
        };
        if let Some(unit) = text.chars().last().and_then(unit) {
            let n: u64 = text[..text.len() - 1].parse().map_err(|_| bad())?;
            let secs = n.checked_mul(unit).ok_or_else(bad)?;
            return Ok(Self::Ago { secs });
        }
        // `#` stands for a digit.
        let fits = |shape: &str| {
            text.len() == shape.len()
                && text.bytes().zip(shape.bytes()).all(|(t, s)| match s {
                    b'#' => t.is_ascii_digit(),
                    _ => t == s,
                })
        };
        let time = if fits("####-##-##") {
            format!("{text}T00:00:00Z")
        } else if fits("####-##-##T##:##Z") {
            format!("{}:00Z", &text[..16])
        } else if fits("####-##-##T##:##:##Z") {
            text.to_owned()
        } else {
            return Err(bad());
        };
        Ok(Self::Time(time))
    }

    /// The first time that counts; the form of the log's times, so they compare as text.
    fn from(&self, now_secs: u64) -> String {
        match self {
            Self::Time(t) => t.clone(),
            Self::Ago { secs } => utc(now_secs.saturating_sub(*secs)),
        }
    }
}

/// Whether `space` (`{id, name}`) is the one asked for.
fn is_space(space: &Value, wanted: &str) -> bool {
    space["id"] == wanted || space["name"] == wanted
}

fn matches(line: &Value, args: &AgentLogArgs, from: Option<&str>) -> bool {
    let Some(time) = line["time"].as_str() else {
        return false;
    };
    if from.is_some_and(|from| time < from) {
        return false;
    }
    if args.caller.as_deref().is_some_and(|c| line["caller"] != c) {
        return false;
    }
    args.space.as_deref().is_none_or(|wanted| {
        let lists = [&line["spaces"], &line["granted"]["spaces"]];
        is_space(&line["space"], wanted)
            || lists
                .iter()
                .filter_map(|l| l.as_array())
                .flatten()
                .any(|s| is_space(s, wanted))
    })
}

/// A value on one line of a terminal: no control characters (a space name is free text).
fn shown(value: &Value) -> String {
    let text = match value {
        Value::String(s) => s.clone(),
        Value::Array(a) => return a.iter().map(shown).collect::<Vec<_>>().join(","),
        Value::Object(o) if o.contains_key("name") => {
            let id = shown(&value["id"]);
            return match value["name"].as_str() {
                Some(_) => format!("{}({id})", shown(&value["name"])),
                None => id,
            };
        }
        Value::Object(o) => {
            let fields = o.iter().map(|(k, v)| format!("{k}={}", shown(v)));
            return format!("{{{}}}", fields.collect::<Vec<_>>().join(" "));
        }
        other => other.to_string(),
    };
    text.chars()
        .map(|c| if c.is_control() { '?' } else { c })
        .collect()
}

/// `<time> <event> key=value..`, the keys in a fixed order; keys without a value are left out.
fn human(line: &Value) -> String {
    const KEYS: [&str; 16] = [
        "question",
        "action",
        "caller",
        "space",
        "spaces",
        "terminal",
        "answer",
        "allowed_by",
        "grant",
        "reason",
        "tools",
        "max_agents",
        "worktrees",
        "granted",
        "text_len",
        "plan_len",
    ];
    let mut out = format!("{} {}", shown(&line["time"]), shown(&line["event"]));
    for key in KEYS {
        if !line[key].is_null() {
            out.push_str(&format!(" {key}={}", shown(&line[key])));
        }
    }
    out
}

/// Prints the lines of `agents.log.1`, then `agents.log`, in `dir` that pass the filters; with
/// `--json` as they are. A line that cannot be read is skipped, a missing file is empty.
pub fn run(dir: &Path, args: &AgentLogArgs, now_secs: u64, out: &mut dyn Write) -> io::Result<()> {
    let from = args.since.as_ref().map(|s| s.from(now_secs));
    for name in [format!("{AGENT_LOG}.1"), AGENT_LOG.to_owned()] {
        let bytes = match std::fs::read(dir.join(&name)) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
            Err(e) => return Err(io::Error::new(e.kind(), format!("{name}: {e}"))),
        };
        for raw in bytes.split(|b| *b == b'\n') {
            let Ok(text) = std::str::from_utf8(raw) else {
                continue;
            };
            let Ok(line) = serde_json::from_str::<Value>(text) else {
                continue;
            };
            if !matches(&line, args, from.as_deref()) {
                continue;
            }
            if args.json {
                writeln!(out, "{text}")?;
            } else {
                writeln!(out, "{}", human(&line))?;
            }
        }
    }
    Ok(())
}
