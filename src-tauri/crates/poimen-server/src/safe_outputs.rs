//! The safe outputs of a local gh-aw run (#1889, ADR 0038): `poimen-server safe-outputs` is the
//! MCP server `safeoutputs` the run's `claude` gets (stdio JSON-RPC, one message per line, as
//! `poimen mcp`, ADR 0012). It lists exactly the declared outputs under gh-aw's tool names and
//! hands each call to the running server, which checks it against the declaration and keeps it as
//! an item of the run ([`Store`]). Nothing is written to GitHub here: the preview and the apply
//! are the app's.

use std::collections::VecDeque;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;

use poimen_client::{Client, ClientError};
use poimen_core::gui_path;
use poimen_protocol::{
    SafeOutputAdd, SafeOutputDeclared, SafeOutputItem, SafeOutputKind, SafeOutputResolve,
    SafeOutputRun, SafeOutputsList,
};
use serde_json::{Map, Value, json};

/// The name of the MCP server; its tools are `mcp__safeoutputs__<tool>` for the harness.
pub const SERVER_NAME: &str = "safeoutputs";

/// The server keeps the items of this many runs, the newest.
pub const MAX_RUNS: usize = 100;

/// An unapproved preview of a triggered run is discarded this long after the run ended (#2200).
pub const EXPIRE_MS: u64 = 7 * 24 * 60 * 60 * 1000;

/// The largest diff a `create_pull_request` keeps (gh-aw's default `max-patch-size`, 1024 KB).
pub const MAX_DIFF: usize = 1024 * 1024;

/// The longest title or body GitHub takes.
const MAX_TEXT: usize = 65_536;

/// Why an item was not resolved.
#[derive(Debug, PartialEq, Eq)]
pub enum ResolveError {
    NotFound,
    /// Expired, or applied or dropped already.
    Refused(String),
}

/// Why a call was not kept.
#[derive(Debug, PartialEq, Eq)]
pub enum AddError {
    NoRun,
    /// The message is the tool error the agent gets.
    Refused(String),
}

/// The runs with safe outputs of this server process, oldest first.
#[derive(Debug, Default)]
pub struct Store {
    runs: VecDeque<SafeOutputRun>,
}

impl Store {
    /// Registers a run before its harness starts; it begins without items.
    pub fn start(&mut self, mut run: SafeOutputRun) -> Result<(), String> {
        if self.runs.iter().any(|r| r.run == run.run) {
            return Err(format!("the run {} is registered already", run.run));
        }
        run.items.clear();
        run.ended_ms = None;
        run.expired = false;
        while self.runs.len() >= MAX_RUNS {
            // A run nobody waits for goes before an open preview.
            let idle = self
                .runs
                .iter()
                .position(|r| r.ended_ms.is_some() && r.items.iter().all(|i| i.done));
            self.runs.remove(idle.unwrap_or(0));
        }
        self.runs.push_back(run);
        Ok(())
    }

    /// Checks one call of the run and keeps it as an item.
    pub fn add(&mut self, add: &SafeOutputAdd) -> Result<SafeOutputItem, AddError> {
        let run = self
            .runs
            .iter_mut()
            .find(|r| r.run == add.run)
            .ok_or(AddError::NoRun)?;
        let item = check(run, add).map_err(AddError::Refused)?;
        run.items.push(item.clone());
        Ok(item)
    }

    /// The terminal `terminal_id` ended at `now`: the preview of its triggered run starts to age.
    pub fn ended(&mut self, terminal_id: &str, now: u64) {
        for run in &mut self.runs {
            if run.terminal_id.as_deref() == Some(terminal_id) && run.ended_ms.is_none() {
                run.ended_ms = Some(now);
            }
        }
    }

    /// The terminals of the triggered runs not noted as ended.
    pub fn open_terminals(&self) -> Vec<String> {
        self.runs
            .iter()
            .filter(|r| r.triggered && r.ended_ms.is_none())
            .filter_map(|r| r.terminal_id.clone())
            .collect()
    }

    /// Discards the items of the previews that are too old at `now`.
    fn expire(&mut self, now: u64) {
        for run in &mut self.runs {
            let old = run
                .ended_ms
                .is_some_and(|ended| now >= ended.saturating_add(EXPIRE_MS));
            if run.triggered && old && !run.items.is_empty() {
                run.expired = run.items.iter().any(|i| !i.done);
                run.items.clear();
            }
        }
    }

    /// Marks an item applied or dropped, or opens it again.
    pub fn resolve(&mut self, params: &SafeOutputResolve, now: u64) -> Result<(), ResolveError> {
        self.expire(now);
        let run = self
            .runs
            .iter_mut()
            .find(|r| r.run == params.run)
            .ok_or(ResolveError::NotFound)?;
        if run.expired {
            return Err(ResolveError::Refused(
                "the preview expired: it was not approved within 7 days".into(),
            ));
        }
        let item = run
            .items
            .iter_mut()
            .find(|i| i.id == params.item)
            .ok_or(ResolveError::NotFound)?;
        if params.done && item.done {
            return Err(ResolveError::Refused(
                "the item was applied or dropped already".into(),
            ));
        }
        item.done = params.done;
        Ok(())
    }

    /// One run, or all of them, as they are at `now`.
    pub fn list(&mut self, run: Option<&str>, now: u64) -> Vec<SafeOutputRun> {
        self.expire(now);
        self.runs
            .iter()
            .filter(|r| run.is_none_or(|id| r.run == id))
            .cloned()
            .collect()
    }
}

/// A text argument; `required` refuses a missing or blank one.
fn text(args: &Map<String, Value>, key: &str, required: bool) -> Result<Option<String>, String> {
    match args.get(key) {
        None | Some(Value::Null) if required => Err(format!("{key} is required")),
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if required && s.trim().is_empty() => {
            Err(format!("{key} must not be empty"))
        }
        Some(Value::String(s)) if s.chars().count() > MAX_TEXT => {
            Err(format!("{key} is longer than {MAX_TEXT} characters"))
        }
        Some(Value::String(s)) => Ok(Some(s.clone())),
        Some(_) => Err(format!("{key} must be a string")),
    }
}

/// A list of label names.
fn labels(args: &Map<String, Value>) -> Result<Vec<String>, String> {
    match args.get("labels") {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| match v.as_str().map(str::trim) {
                Some(label) if !label.is_empty() => Ok(label.to_owned()),
                _ => Err("labels must be non-empty strings".to_owned()),
            })
            .collect(),
        Some(_) => Err("labels must be a list of strings".into()),
    }
}

/// The issue or pull request a comment or labels go to, by the `target` of the declaration.
fn target(
    declared: &SafeOutputDeclared,
    args: &Map<String, Value>,
    run: &SafeOutputRun,
) -> Result<u64, String> {
    let triggering = || {
        run.number.ok_or_else(|| {
            "the run was not started on an issue or pull request, and the workflow's target is the triggering one".to_owned()
        })
    };
    match declared.target.as_deref() {
        None | Some("triggering") => triggering(),
        Some("*") => match args.get("item_number") {
            None | Some(Value::Null) => run.number.ok_or_else(|| {
                "item_number is required: the run has no issue or pull request".into()
            }),
            Some(Value::Number(n)) => n
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or_else(|| "item_number must be a positive whole number".into()),
            Some(Value::String(s)) => s
                .parse::<u64>()
                .ok()
                .filter(|n| *n > 0)
                .ok_or_else(|| "item_number must be a positive whole number".into()),
            Some(_) => Err("item_number must be a positive whole number".into()),
        },
        Some(other) => other
            .parse::<u64>()
            .map_err(|_| format!("the workflow's target {other:?} is not supported")),
    }
}

/// The title with the declared prefix in front, once.
fn prefixed(declared: &SafeOutputDeclared, title: String) -> String {
    match &declared.title_prefix {
        Some(prefix) if !title.starts_with(prefix.as_str()) => format!("{prefix}{title}"),
        _ => title,
    }
}

/// Checks a call of `run` against its declaration: the item it becomes, or the tool error.
pub fn check(run: &SafeOutputRun, add: &SafeOutputAdd) -> Result<SafeOutputItem, String> {
    let tool = add.tool.as_str();
    let declared = SafeOutputKind::of_tool(tool)
        .and_then(|kind| run.declared.iter().find(|d| d.kind == kind))
        .ok_or_else(|| format!("{tool} is not a safe output of this workflow"))?;
    let kind = declared.kind;
    let used = run.items.iter().filter(|i| i.kind == kind).count();
    if used >= declared.max as usize {
        return Err(format!(
            "{tool}: the workflow allows at most {} per run",
            declared.max
        ));
    }
    let empty = Map::new();
    let args = match &add.arguments {
        Value::Object(args) => args,
        Value::Null => &empty,
        _ => return Err("the arguments must be an object".into()),
    };
    let mut item = SafeOutputItem {
        id: run.items.len() as u64 + 1,
        kind,
        repository: run.repository.clone(),
        number: None,
        title: None,
        body: None,
        labels: Vec::new(),
        branch: None,
        diff: None,
        done: false,
    };
    match kind {
        SafeOutputKind::CreateIssue | SafeOutputKind::CreatePullRequest => {
            let title = text(args, "title", true)?.unwrap_or_default();
            item.title = Some(prefixed(declared, title));
            item.body = Some(text(args, "body", false)?.unwrap_or_default());
            let mut all = declared.labels.clone();
            all.extend(
                labels(args)?
                    .into_iter()
                    .filter(|l| !declared.labels.contains(l)),
            );
            item.labels = all;
            if kind == SafeOutputKind::CreatePullRequest {
                item.branch = text(args, "branch", false)?;
                let diff = add.diff.clone().unwrap_or_default();
                if diff.trim().is_empty() {
                    return Err("create_pull_request: the run's directory has no changes".into());
                }
                item.diff = Some(diff);
            }
        }
        SafeOutputKind::AddComment => {
            item.body = text(args, "body", true)?;
            item.number = Some(target(declared, args, run)?);
        }
        SafeOutputKind::AddLabels => {
            let given = labels(args)?;
            if given.is_empty() {
                return Err("labels is required".into());
            }
            if let Some(refused) = given
                .iter()
                .find(|l| !declared.allowed.is_empty() && !declared.allowed.contains(l))
            {
                return Err(format!(
                    "the label {refused:?} is not allowed; allowed: {}",
                    declared.allowed.join(", ")
                ));
            }
            item.labels = given;
            item.number = Some(target(declared, args, run)?);
        }
    }
    Ok(item)
}

fn string(description: &str) -> Value {
    json!({"type": "string", "description": description})
}

fn label_list(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": description})
}

fn item_number() -> Value {
    json!({"type": "number", "description": "The issue or pull request; only where the workflow's target is \"*\"."})
}

/// The MCP tool of a declared output, with gh-aw's name and arguments.
pub fn tool(declared: &SafeOutputDeclared) -> Value {
    let (what, properties, required): (&str, Value, &[&str]) = match declared.kind {
        SafeOutputKind::CreateIssue => (
            "Create a GitHub issue.",
            json!({"title": string("The title."), "body": string("The body, Markdown."), "labels": label_list("Labels to add.")}),
            &["title", "body"],
        ),
        SafeOutputKind::AddComment => (
            "Add a comment to the issue or pull request.",
            json!({"body": string("The comment, Markdown."), "item_number": item_number()}),
            &["body"],
        ),
        SafeOutputKind::AddLabels => (
            "Add labels to the issue or pull request.",
            json!({"labels": label_list("The labels."), "item_number": item_number()}),
            &["labels"],
        ),
        SafeOutputKind::CreatePullRequest => (
            "Create a pull request with the changes of the working directory.",
            json!({"title": string("The title."), "body": string("The body, Markdown."), "branch": string("The branch name."), "labels": label_list("Labels to add.")}),
            &["title", "body"],
        ),
    };
    json!({
        "name": declared.kind.tool(),
        "description": format!(
            "{what} The call is collected for the user's review; nothing is written to GitHub yet. At most {} per run.",
            declared.max
        ),
        "inputSchema": {"type": "object", "properties": properties, "required": required},
    })
}

/// What the MCP server needs of the running server.
pub trait Sink {
    /// The declared outputs of the run.
    fn declared(&self) -> Result<Vec<SafeOutputDeclared>, String>;
    /// Keeps a call; the error is the tool error of the agent.
    fn add(&self, tool: &str, arguments: Value) -> Result<SafeOutputItem, String>;
}

fn reply(id: &Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: &Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool_result(text: &str, is_error: bool) -> Value {
    json!({"content": [{"type": "text", "text": text}], "isError": is_error})
}

/// The answer to one JSON-RPC message; `None` for a notification or a response.
pub fn handle(sink: &dyn Sink, message: &Value) -> Option<Value> {
    let method = message.get("method")?.as_str()?;
    let id = message.get("id")?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
        "initialize" => reply(
            id,
            json!({
                "protocolVersion": params.get("protocolVersion").cloned().unwrap_or(json!("2025-06-18")),
                "capabilities": {"tools": {}},
                "serverInfo": {"name": SERVER_NAME, "version": env!("CARGO_PKG_VERSION")},
            }),
        ),
        "ping" => reply(id, json!({})),
        "tools/list" => match sink.declared() {
            Ok(declared) => reply(
                id,
                json!({"tools": declared.iter().map(tool).collect::<Vec<_>>()}),
            ),
            Err(e) => error(id, -32603, &e),
        },
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let arguments = params.get("arguments").cloned().unwrap_or(Value::Null);
            let result = match sink.add(name, arguments) {
                Ok(item) => tool_result(
                    &format!(
                        "Collected as item {} of the run for the user's review; nothing was written to GitHub.",
                        item.id
                    ),
                    false,
                ),
                Err(e) => tool_result(&e, true),
            };
            reply(id, result)
        }
        other => error(id, -32601, &format!("unknown method {other}")),
    })
}

/// Answers the messages of `input` on `output` until the input ends.
pub fn serve(sink: &dyn Sink, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let answer = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(sink, &message),
            Err(e) => Some(error(&Value::Null, -32700, &e.to_string())),
        };
        if let Some(answer) = answer {
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
    }
    Ok(())
}

fn git(dir: &Path, args: &[&str]) -> Result<std::process::Output, String> {
    gui_path::command("git")
        // The agent writes in `dir`: no monitor or hook of the checkout runs for it.
        .args([
            "-c",
            "core.fsmonitor=false",
            "-c",
            "core.hooksPath=/dev/null",
        ])
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("git: {e}"))
}

/// `git diff` of `dir` against `HEAD`, the untracked files (not ignored) as new files. Reads only:
/// the index is not touched.
pub fn diff(dir: &Path) -> Result<String, String> {
    let options = ["--no-color", "--no-ext-diff", "--no-textconv", "--binary"];
    let tracked = git(dir, &[&["diff"][..], &options, &["HEAD", "--"]].concat())?;
    if !tracked.status.success() {
        let reason = String::from_utf8_lossy(&tracked.stderr);
        return Err(format!("git diff: {}", reason.trim()));
    }
    let mut out = String::from_utf8_lossy(&tracked.stdout).into_owned();
    let listed = git(dir, &["ls-files", "--others", "--exclude-standard", "-z"])?;
    for file in listed.stdout.split(|b| *b == 0).filter(|f| !f.is_empty()) {
        let file = String::from_utf8_lossy(file);
        let args = [
            &["diff", "--no-index"][..],
            &options,
            &["--", "/dev/null", &file],
        ]
        .concat();
        // `--no-index` exits 1 when the files differ, which a new file always does.
        let added = git(dir, &args)?;
        out.push_str(&String::from_utf8_lossy(&added.stdout));
        if out.len() > MAX_DIFF {
            break;
        }
    }
    if out.len() > MAX_DIFF {
        return Err(format!(
            "create_pull_request: the changes are larger than {} KiB",
            MAX_DIFF / 1024
        ));
    }
    Ok(out)
}

/// The run in the running server, reached over its socket.
struct Server {
    client: Client,
    run: String,
    dir: PathBuf,
}

fn message(e: ClientError) -> String {
    match e {
        ClientError::Server { message, .. } => message,
        other => other.to_string(),
    }
}

impl Sink for Server {
    fn declared(&self) -> Result<Vec<SafeOutputDeclared>, String> {
        let params = SafeOutputsList {
            run: Some(self.run.clone()),
        };
        let value = self
            .client
            .request("scripts.safe_outputs_list", json!(params))
            .map_err(message)?;
        let runs: Vec<SafeOutputRun> = serde_json::from_value(value).map_err(|e| e.to_string())?;
        runs.into_iter()
            .next()
            .map(|r| r.declared)
            .ok_or_else(|| format!("the run {} is not registered", self.run))
    }

    fn add(&self, tool: &str, arguments: Value) -> Result<SafeOutputItem, String> {
        let diff = match SafeOutputKind::of_tool(tool) {
            Some(SafeOutputKind::CreatePullRequest) => Some(diff(&self.dir)?),
            _ => None,
        };
        let add = SafeOutputAdd {
            run: self.run.clone(),
            tool: tool.to_owned(),
            arguments,
            diff,
        };
        let value = self
            .client
            .request("scripts.safe_output_add", json!(add))
            .map_err(message)?;
        serde_json::from_value(value).map_err(|e| e.to_string())
    }
}

/// The run `run` of the server at `socket`; a `create_pull_request` diffs `dir`.
pub fn connect(run: String, dir: PathBuf, socket: PathBuf) -> impl Sink {
    Server {
        client: Client::new(socket),
        run,
        dir,
    }
}

/// The arguments of `poimen-server safe-outputs`, as `script-run` writes them.
pub fn args(run: &str, dir: &Path, socket: &Path) -> Vec<String> {
    vec![
        "safe-outputs".to_owned(),
        format!("--run={run}"),
        format!("--dir={}", dir.display()),
        format!("--socket={}", socket.display()),
    ]
}

/// Runs `poimen-server safe-outputs` with the arguments after the subcommand.
pub fn run(args: &[String]) -> u8 {
    let (mut run, mut dir, mut socket) = (None, None, None);
    for arg in args {
        if let Some(v) = arg.strip_prefix("--run=") {
            run = Some(v.to_owned());
        } else if let Some(v) = arg.strip_prefix("--dir=") {
            dir = Some(PathBuf::from(v));
        } else if let Some(v) = arg.strip_prefix("--socket=") {
            socket = Some(PathBuf::from(v));
        } else {
            eprintln!("poimen-server safe-outputs: unknown argument {arg}");
            return 2;
        }
    }
    let (Some(run), Some(dir), Some(socket)) = (run, dir, socket) else {
        eprintln!("usage: poimen-server safe-outputs --run=<id> --dir=<dir> --socket=<path>");
        return 2;
    };
    let server = connect(run, dir, socket);
    let stdin = io::stdin();
    match serve(&server, stdin.lock(), io::stdout()) {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("poimen-server safe-outputs: {e}");
            1
        }
    }
}

#[cfg(test)]
#[path = "safe_outputs_tests.rs"]
mod tests;
