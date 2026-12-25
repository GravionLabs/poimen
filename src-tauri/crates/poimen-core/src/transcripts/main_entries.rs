//! The messages of the main agent, for a follower that asks for them (#1844).

use std::collections::VecDeque;

use serde_json::Value;

use super::{Block, Entry, Follow, Tracker, Update, parse_value};

/// Most entries of the first read of a transcript; older ones are left out.
const FIRST_LIMIT: usize = 500;

/// What a command run in the prompt (`/model`, `!ls`) printed; not part of the conversation.
const LOCAL_OUTPUT: [&str; 5] = [
    "<local-command-stdout>",
    "<local-command-stderr>",
    "<local-command-caveat>",
    "<bash-stdout>",
    "<bash-stderr>",
];

/// Collects the entries of one refresh.
#[derive(Debug, Default)]
pub(crate) struct MainEntries {
    new: VecDeque<Entry>,
    /// Entries of this file were sent: the next ones continue the list and are not limited.
    continued: bool,
    restarted: bool,
    truncated: bool,
}

impl MainEntries {
    /// The file starts over: so does the list.
    pub(crate) fn restart(&mut self) {
        *self = Self {
            restarted: true,
            ..Self::default()
        };
    }

    pub(crate) fn push(&mut self, entry: Entry) {
        if !self.continued && self.new.len() == FIRST_LIMIT {
            self.new.pop_front();
            self.truncated = true;
        }
        self.new.push_back(entry);
    }

    /// The new lines of a Claude Code main transcript.
    pub(super) fn read_claude(&mut self, restarted: bool, lines: &[String]) {
        if restarted {
            self.restart();
        }
        for entry in lines.iter().filter_map(|l| claude_entry(l)) {
            self.push(entry);
        }
    }

    /// The update of this refresh: `None` without new entries, unless the list was emptied.
    pub(crate) fn take(&mut self) -> Option<Update> {
        if self.new.is_empty() && !self.restarted {
            return None;
        }
        let fresh = !self.continued;
        self.restarted = false;
        self.continued |= !self.new.is_empty();
        Some(Update::MainEntries {
            entries: std::mem::take(&mut self.new).into(),
            fresh,
            truncated: std::mem::take(&mut self.truncated),
        })
    }
}

/// The message of a main transcript line; `None` for one that is no conversation.
fn claude_entry(line: &str) -> Option<Entry> {
    let value: Value = serde_json::from_str(line).ok()?;
    if value.get("isSidechain").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    // `isMeta` lines have no entry.
    let entry = parse_value(&value)?.entry?;
    let local_output = entry.role == "user"
        && entry.blocks.iter().all(|b| {
            matches!(b, Block::Text { text }
                if LOCAL_OUTPUT.iter().any(|tag| text.trim_start().starts_with(tag)))
        });
    (!local_output).then_some(entry)
}

impl Tracker {
    /// Whether [`refresh`](Self::refresh) also gives the main agent's messages; set before the
    /// first one.
    pub fn set_main_entries(&mut self, on: bool) {
        self.main_entries = on.then(MainEntries::default);
        if on {
            self.parent.detect_replaced();
        }
    }
}

impl Follow {
    /// The follow with the messages of the main agent on or off (off is the default).
    pub fn with_main_entries(mut self, on: bool) -> Self {
        match &mut self {
            Follow::Claude(t) => t.set_main_entries(on),
            Follow::Copilot(t) => t.set_main_entries(on),
            Follow::Codex(t) => t.set_main_entries(on),
        }
        self
    }
}

#[cfg(test)]
mod tests;
