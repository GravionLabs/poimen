//! A session file of Codex CLI as a transcript: its lines as the messages of the main agent, in
//! the wire types of [`transcripts`](crate::transcripts). The format is internal to Codex CLI and
//! may change, so unknown types and fields are skipped and a broken line is ignored. Reads only.

use std::collections::HashSet;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::user_text;
use crate::transcripts::{
    self, Block, Entry, INPUT_LIMIT, MainEntries, Sample, TEXT_LIMIT, Tailer, Totals, Update,
    Usage, UsageSample, UsageSum, WatchHandle, truncate,
};

fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

/// The `text` fields of the array `key` of `value`, of the parts of `kind` when given, joined by a
/// newline.
fn joined(value: &Value, key: &str, kind: Option<&str>) -> String {
    value
        .get(key)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter(|part| kind.is_none_or(|k| str_of(part, "type") == Some(k)))
        .filter_map(|part| str_of(part, "text"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The JSON text of a field; a string is that text already.
fn json_text(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(other) => other.to_string(),
    }
}

/// The sample of a `token_usage_record` payload; `None` without an id or without the counts, so an
/// unknown usage is never zeros. Codex counts the cached tokens as part of the input.
fn sample(payload: &Value, timestamp: Option<String>) -> Option<UsageSample> {
    let usage = payload.get("usage")?;
    let count = |key: &str| usage.get(key).and_then(Value::as_u64);
    let cache_read = count("cached_input_tokens").unwrap_or(0);
    Some(UsageSample {
        id: str_of(payload, "response_id")?.to_owned(),
        timestamp,
        model: str_of(payload, "model").map(str::to_owned),
        usage: Usage {
            input: count("input_tokens")?.saturating_sub(cache_read),
            output: count("output_tokens")?,
            cache_read,
            cache_creation: 0,
        },
    })
}

/// What the lines read so far hold; started over with the file.
#[derive(Debug, Default)]
struct State {
    /// The history mode of the first `session_meta`.
    paginated: Option<bool>,
    model: Option<String>,
    /// Lines read; the next entry is `codex-<lines>`.
    lines: u64,
    tools: HashSet<String>,
    usage: Vec<UsageSample>,
    last_message: Option<String>,
    last_prompt: Option<String>,
}

/// Follows one session file.
pub struct Tracker {
    file: Tailer,
    state: State,
    /// Something of [`Update::Main`] changed since it was sent.
    changed: bool,
    main_entries: Option<MainEntries>,
}

impl Tracker {
    pub fn new(file: PathBuf) -> Self {
        let mut file = Tailer::new(file);
        file.detect_replaced();
        Self {
            file,
            state: State::default(),
            changed: false,
            main_entries: None,
        }
    }

    /// Whether [`refresh`](Self::refresh) also gives the main agent's messages; set before the
    /// first one.
    pub fn set_main_entries(&mut self, on: bool) {
        self.main_entries = on.then(MainEntries::default);
    }

    /// Reads what the file gained; the updates are empty when nothing changed.
    pub fn refresh(&mut self) -> Vec<Update> {
        let lines = self.file.read_new();
        if self.file.restarted() {
            self.state = State::default();
            self.changed = true;
            if let Some(main) = &mut self.main_entries {
                main.restart();
            }
        }
        for line in lines {
            self.apply(&line);
            self.state.lines += 1;
        }
        let mut updates = Vec::new();
        if std::mem::take(&mut self.changed) {
            updates.push(Update::Main {
                calls: Vec::new(),
                tools: u32::try_from(self.state.tools.len()).unwrap_or(u32::MAX),
                usage: self.state.usage.clone(),
                last_message: self.state.last_message.clone(),
                last_prompt: self.state.last_prompt.clone(),
            });
        }
        updates.extend(self.main_entries.as_mut().and_then(MainEntries::take));
        updates
    }

    fn apply(&mut self, line: &str) {
        let Ok(value) = serde_json::from_str::<Value>(line) else {
            return;
        };
        let (Some(kind), Some(payload)) = (str_of(&value, "type"), value.get("payload")) else {
            return;
        };
        let timestamp = str_of(&value, "timestamp").map(str::to_owned);
        match kind {
            "session_meta" => {
                let paginated = str_of(payload, "history_mode") == Some("paginated");
                self.state.paginated.get_or_insert(paginated);
            }
            "turn_context" => {
                if let Some(model) = str_of(payload, "model") {
                    self.state.model = Some(model.to_owned());
                }
            }
            "event_msg" => {
                if let Some(prompt) = user_text(&value, self.state.paginated == Some(true)) {
                    let text = truncate(&prompt, TEXT_LIMIT);
                    self.state.last_prompt = Some(text.clone());
                    self.changed = true;
                    self.push("user", timestamp, Block::Text { text });
                }
            }
            "response_item" => self.item(payload, timestamp),
            "token_usage_record" => {
                if let Some(sample) = sample(payload, timestamp) {
                    self.state.usage.push(sample);
                    self.changed = true;
                }
            }
            _ => {}
        }
    }

    fn item(&mut self, payload: &Value, timestamp: Option<String>) {
        let call_id = str_of(payload, "call_id").filter(|id| !id.is_empty());
        match str_of(payload, "type").unwrap_or_default() {
            "message" if str_of(payload, "role") == Some("assistant") => {
                let text = joined(payload, "content", Some("output_text"));
                if !text.trim().is_empty() {
                    let text = truncate(&text, TEXT_LIMIT);
                    self.state.last_message = Some(text.clone());
                    self.changed = true;
                    self.push("assistant", timestamp, Block::Text { text });
                }
            }
            "reasoning" => {
                let mut text = joined(payload, "summary", None);
                if text.trim().is_empty() {
                    text = joined(payload, "content", None);
                }
                if !text.trim().is_empty() {
                    let text = truncate(&text, TEXT_LIMIT);
                    self.push("assistant", timestamp, Block::Thinking { text });
                }
            }
            kind @ ("function_call" | "custom_tool_call" | "local_shell_call") => {
                let (name, input) = match kind {
                    "local_shell_call" => ("local_shell", json_text(payload.get("action"))),
                    "function_call" => (
                        str_of(payload, "name").unwrap_or_default(),
                        json_text(payload.get("arguments")),
                    ),
                    _ => (
                        str_of(payload, "name").unwrap_or_default(),
                        json_text(payload.get("input")),
                    ),
                };
                if name.is_empty() {
                    return;
                }
                let id = call_id.map_or_else(|| self.uuid(), str::to_owned);
                self.changed |= self.state.tools.insert(id.clone());
                let block = Block::ToolUse {
                    id,
                    name: name.to_owned(),
                    input: truncate(&input, INPUT_LIMIT),
                };
                self.push("assistant", timestamp, block);
            }
            "function_call_output" | "custom_tool_call_output" => {
                let Some(id) = call_id else {
                    return;
                };
                let text = match payload.get("output") {
                    Some(Value::String(s)) => s.clone(),
                    _ => joined(payload, "output", None),
                };
                let block = Block::ToolResult {
                    tool_use_id: id.to_owned(),
                    text: truncate(&text, TEXT_LIMIT),
                    is_error: false,
                };
                self.push("user", timestamp, block);
            }
            _ => {}
        }
    }

    /// The id of the entry of the line being read, the same for every reader of the file.
    fn uuid(&self) -> String {
        format!("codex-{}", self.state.lines)
    }

    fn push(&mut self, role: &str, timestamp: Option<String>, block: Block) {
        let uuid = self.uuid();
        let Some(main) = &mut self.main_entries else {
            return;
        };
        main.push(Entry {
            uuid,
            role: role.to_owned(),
            timestamp,
            blocks: vec![block],
            message_id: None,
            model: self.state.model.clone().filter(|_| role == "assistant"),
            usage: None,
        });
    }
}

/// The canonical folder of `file` and the file in it, as file system events name them.
fn resolved(file: &Path) -> Result<(PathBuf, PathBuf), String> {
    let (Some(dir), Some(name)) = (file.parent(), file.file_name()) else {
        return Err(format!("not a session file: {}", file.display()));
    };
    let dir = dir.canonicalize().map_err(|e| e.to_string())?;
    let file = dir.join(name);
    Ok((dir, file))
}

/// Watches the session file `file` and calls `emit` with every update, first with what the file
/// already holds; with the messages of the main agent when `main_entries` is set.
pub fn watch_with(
    file: &Path,
    main_entries: bool,
    emit: impl Fn(Update) + Send + 'static,
) -> Result<WatchHandle, String> {
    let (dir, file) = resolved(file)?;
    let mut tracker = Tracker::new(file.clone());
    tracker.set_main_entries(main_entries);
    transcripts::watch_dir(&dir, move |p| p == file, move || tracker.refresh(), emit)
}

/// Watches the usage of the session file `file`; `emit` gets the totals first (when the file holds
/// usage) and after every change.
pub fn watch_usage(
    file: &Path,
    emit: impl Fn(Totals, Vec<Sample>) + Send + 'static,
) -> Result<WatchHandle, String> {
    let (dir, file) = resolved(file)?;
    let mut tracker = Tracker::new(file.clone());
    let mut sum = UsageSum::default();
    transcripts::watch_dir(
        &dir,
        move |p| p == file,
        move || {
            let mut changed = false;
            for update in tracker.refresh() {
                changed |= sum.apply(&update);
            }
            changed
                .then(|| (sum.totals(), sum.samples()))
                .into_iter()
                .collect()
        },
        move |(totals, samples)| emit(totals, samples),
    )
}

#[cfg(test)]
mod tests;
