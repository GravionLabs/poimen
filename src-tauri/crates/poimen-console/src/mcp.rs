//! `poimen mcp` (ADR 0012, #613): a stdio MCP server with read-only tools, so an agent can ask
//! poimen about its environment. JSON-RPC 2.0, one message per line; it ends when the input
//! closes. It is a client of `poimen-server` through `poimen-client` and reads the server on
//! every call; it keeps nothing but the caller's terminal id. Failures of a tool are tool errors
//! (`isError`), never a crash of the process.
//!
//! The write tools `start_agent` and `prompt_agent` (#615) act freely in the space of the
//! calling terminal. For any other space the server asks the connected app (`agent.confirm`) and
//! the call waits for the user's answer; declined, timed out, no app and no calling terminal all
//! refuse with the reason. The target space is the id the server holds for the target, never a
//! name the agent supplies.

mod confirm_task;
mod discover;
mod events;
mod events_stream;
mod grant;
mod group;
mod lead;
mod limit_gate;
pub(crate) mod limits;
mod prompt;
mod ready;
mod report;
mod run_files;
mod run_writer;
mod runs;
mod screen;
mod serve;
mod shell;
mod skills;
mod space;
mod start;
mod start_cwd;
mod stop;
mod tasks;
mod terminal;
mod wait_any;
mod worktree;
mod write;

use serve::Wire;
pub use serve::serve_with;
use start::start_agent;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Duration;
use terminal::{space_totals, terminal_detail, terminal_json, with_resources};

use poimen_client::Client;
use poimen_client::agent::{
    self, AgentError, Authorized, WriteAsk, WriteError, authorize_write_with,
};
use poimen_client::protocol::{
    AgentStatus, AgentWriteAction, AgentWriteNotice, TranscriptState, WriteAllowance,
};
use poimen_core::{agent_events, harness};
use serde_json::{Value, json};

/// The MCP revisions this server speaks, newest first.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// The cancel flag of a call that nothing cancels.
static NEVER: AtomicBool = AtomicBool::new(false);

/// The stateless revision (ADR 0021, #1300): no `initialize`, the revision in each request's `_meta`.
const STATELESS_VERSION: &str = "2026-07-28";
const META_VERSION: &str = "io.modelcontextprotocol/protocolVersion";
/// `UnsupportedProtocolVersion` of `2026-07-28`.
const UNSUPPORTED_VERSION: i64 = -32022;

/// How long a write into another space waits for the user.
pub const CONFIRM_WAIT: Duration = agent::CONFIRM_WAIT;

/// How long `wait_agent` waits when the caller gives no `timeout_s`, and the longest it waits.
const WAIT_DEFAULT_S: f64 = 300.0;
const WAIT_MAX_S: f64 = 3600.0;

/// What the process knows about its caller and its machine.
pub struct Env<'a> {
    /// `POIMEN_TERMINAL_ID` of the caller; `None` outside a poimen terminal.
    pub terminal_id: Option<&'a str>,
    /// The home directory whose `config.json` lists the `harnesses`; the defaults without.
    pub home: Option<PathBuf>,
    /// How long a confirmation in the app may take.
    pub confirm_wait: Duration,
    /// The shared event directory of the run tools (`AGENT_EVENTS_DIR`, else the per-user
    /// default: `poimen_core::agent_events::shared_dir`); `None` when there is none.
    pub events_dir: Option<PathBuf>,
}

/// Runs the server until `input` closes, with the default harnesses. `terminal_id` is
/// `POIMEN_TERMINAL_ID` of the caller.
pub fn serve(
    client: &Client,
    terminal_id: Option<&str>,
    input: impl BufRead + Send + 'static,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    let env = Env {
        terminal_id,
        home: None,
        confirm_wait: CONFIRM_WAIT,
        events_dir: agent_events::shared_dir_here(),
    };
    serve_with(client, &env, input, out)
}

/// The answer to one message; `None` for a notification.
pub fn handle(client: &Client, env: &Env, message: &Value) -> Option<Value> {
    answer(client, env, message, &NEVER)
}

/// [`handle`] of a call that `cancel` ends early when it is a wait.
fn answer(client: &Client, env: &Env, message: &Value, cancel: &AtomicBool) -> Option<Value> {
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response or garbage: nothing to answer.
        return message
            .get("id")
            .is_none()
            .then(|| error(Value::Null, -32600, "invalid request"));
    };
    let id = message.get("id").cloned()?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    let wanted = params
        .get("_meta")
        .and_then(|m| m.get(META_VERSION))
        .and_then(Value::as_str);
    if method == "server/discover" {
        return Some(result(id, stateless(discover::discover(env))));
    }
    let Some(wanted) = wanted else {
        return Some(handle_legacy(client, env, id, method, &params, cancel));
    };
    if wanted != STATELESS_VERSION {
        let mut e = error(
            id,
            UNSUPPORTED_VERSION,
            &format!("unsupported protocol version `{wanted}`"),
        );
        e["error"]["data"] = json!({"supported": discover::supported_versions()});
        return Some(e);
    }
    Some(match method {
        "tools/list" => result(id, stateless(json!({"tools": tools()}))),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            if tasks::declared(&params) && tasks::is_task_tool(name) {
                return Some(tasks::create(id, &params));
            }
            let args = params.get("arguments").unwrap_or(&Value::Null);
            if tasks::declared(&params) && confirm_task::is_task_tool(name, args) {
                return Some(confirm_task::tools_call(client, env, id, &params));
            }
            match tools_call(client, env, &params, cancel) {
                Ok(v) => result(id, stateless(v)),
                Err(m) => error(id, -32602, &m),
            }
        }
        m if skills::handles(env, m) => skills::answer(id, m, &params, stateless),
        "events/list" => result(id, stateless(events::list())),
        "events/poll" => match events::poll(env, &params) {
            Ok(v) => result(id, stateless(v)),
            Err(e) => e.response(id),
        },
        "tasks/get" | "tasks/cancel" if tasks::declared(&params) && confirm_task::owns(&params) => {
            match method {
                "tasks/get" => confirm_task::get(client, env, id, &params),
                _ => confirm_task::cancel(client, env, id, &params),
            }
        }
        "tasks/get" => tasks::get(client, env, id, &params),
        "tasks/cancel" => tasks::cancel(id, &params),
        other => error(id, -32601, &format!("method `{other}` not found")),
    })
}

/// A result of `2026-07-28`: `resultType` and the cache fields (nothing is cached).
fn stateless(mut v: Value) -> Value {
    v["resultType"] = json!("complete");
    v["ttlMs"] = json!(0);
    v["cacheScope"] = json!("private");
    v
}

fn tools_call(
    client: &Client,
    env: &Env,
    params: &Value,
    cancel: &AtomicBool,
) -> Result<Value, String> {
    let name = params.get("name").and_then(Value::as_str).unwrap_or("");
    let args = params.get("arguments").cloned().unwrap_or(json!({}));
    match call(client, env, name, &args, cancel) {
        Ok(v) => Ok(tool_ok(&v)),
        Err(Fail::Unknown) => Err(format!("unknown tool `{name}`")),
        Err(Fail::Tool(m)) => Ok(tool_error(&m)),
        // Only a call that declared the Tasks extension opens a question (`confirm_task`).
        Err(Fail::Pending(_)) => Ok(tool_error("the write waits for the user's answer")),
    }
}

/// The revisions before `2026-07-28`: `initialize` handshake, `ping`.
fn handle_legacy(
    client: &Client,
    env: &Env,
    id: Value,
    method: &str,
    params: &Value,
    cancel: &AtomicBool,
) -> Value {
    match method {
        "initialize" => {
            let wanted = params.get("protocolVersion").and_then(Value::as_str);
            let version = PROTOCOL_VERSIONS
                .iter()
                .find(|v| Some(**v) == wanted)
                .unwrap_or(&PROTOCOL_VERSIONS[0]);
            result(
                id,
                json!({
                    "protocolVersion": version,
                    "capabilities": skills::legacy_capabilities(env),
                    "serverInfo": {"name": "poimen", "version": env!("CARGO_PKG_VERSION")},
                }),
            )
        }
        "ping" => result(id, json!({})),
        m if skills::handles(env, m) => skills::answer(id, m, params, |v| v),
        "tools/list" => result(id, json!({"tools": tools()})),
        "tools/call" => match tools_call(client, env, params, cancel) {
            Ok(v) => result(id, v),
            Err(m) => error(id, -32602, &m),
        },
        other => error(id, -32601, &format!("method `{other}` not found")),
    }
}

fn result(id: Value, result: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "result": result})
}

fn error(id: Value, code: i64, message: &str) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "error": {"code": code, "message": message}})
}

fn tool_ok(v: &Value) -> Value {
    json!({
        "content": [{"type": "text", "text": serde_json::to_string_pretty(v).unwrap_or_default()}],
        "structuredContent": v,
    })
}

fn tool_error(message: &str) -> Value {
    json!({"content": [{"type": "text", "text": message}], "isError": true})
}

fn tools() -> Value {
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    json!([
        {
            "name": "list_spaces",
            "description": "The poimen spaces: id, name, directory and tab ids; a multi-repo task space also has `repos`, its repositories (`owner`, `repo`, `path` of the worktree, `branch`, `base`).",
            "inputSchema": none,
        },
        {
            "name": "list_terminals",
            "description": "The poimen terminals: id, space, name, state, agent kind and status, tokens, and `memory_bytes`, `memory_kind` (`pss` or `rss`) and `cpu_percent` (percent of one core) where the server reports them (absent otherwise, never zero). Optionally of one space, then with `totals` of that space. Compact: `get_terminal` has the source of a status, its times and its recent changes.",
            "inputSchema": {"type": "object", "properties": {
                "space": {"type": "string", "description": "Space id; all spaces when absent."}
            }, "additionalProperties": false},
        },
        {
            "name": "get_terminal",
            "description": "One terminal in full: what list_terminals has, plus where the agent status came from (`source`: `osc7501` or the hook kind), its times, title, progress, tone, hibernation, `processes` (the tree with memory and CPU), `memory_peak` and `cpu_peak` (the highest values since the server sampled the terminal, with their three largest processes; absent before a sample), the OSC 7501 child records and the last status changes (at most 20, newest last; only since the server started). A read tool: any space, no confirmation.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."}
            }, "required": ["terminal"], "additionalProperties": false},
        },
        {
            "name": "read_terminal",
            "description": "The last lines of any terminal as plain text (its screen and scrollback: a shell, a build, a scripted run), with whether it still runs. Observes only: no input, no control. Cut to 64 KiB with a note. Terminal output can hold secrets; a read tool: any space, no confirmation (ADR 0012).",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."},
                "lines": {"type": "integer", "minimum": 1, "maximum": 500, "description": "How many lines from the end (default 50, at most 500)."}
            }, "required": ["terminal"], "additionalProperties": false},
        },
        {
            "name": "whoami",
            "description": "The terminal and space this agent runs in (from POIMEN_TERMINAL_ID); empty outside a poimen terminal. In a multi-repo task the space has `repos`: each repository with the `path` of its worktree, `branch` and `base`.",
            "inputSchema": none,
        },
        {
            "name": "list_runs",
            "description": "The runs (agent-events) of all repositories in the per-user event directory (AGENT_EVENTS_DIR when set), each with its `origin` (repo, branch, worktree, host), newest first, at most `limit` (default 20). `repository` (optional) keeps the runs of the repository containing that directory, `repo` (optional) those of `owner/repo` without a local checkout.",
            "inputSchema": {"type": "object", "properties": {
                "repository": {"type": "string", "description": "Optional: only the runs of the repository containing this directory, also those in its legacy `.agents/events`."},
                "repo": {"type": "string", "description": "Optional: only the runs whose origin is this repository (`owner/repo`)."},
                "status": {"type": "string", "enum": ["running", "finished", "needs-you"], "description": "Only runs with this status; `needs-you` is the runs with an attention that needs the user."},
                "limit": {"type": "integer", "minimum": 1, "description": "At most this many runs (default 20, newest first)."},
                "compact": {"type": "boolean", "description": "Leave out the `finished` and `links` lists of each run."}
            }, "additionalProperties": false},
        },
        {
            "name": "get_events",
            "description": "The raw agent-events of one run after a `seq`, in order. The run is found by its id among the runs of all repositories; `repository` is optional. Read-only.",
            "inputSchema": {"type": "object", "properties": {
                "repository": {"type": "string", "description": "Optional: a directory inside the run's repository, to also read its legacy `.agents/events`."},
                "run": {"type": "string", "description": "The run id (`run` of list_runs)."},
                "after": {"type": "integer", "minimum": 0, "description": "Only events with a greater seq (default: from the start)."},
                "type": {"type": "string", "description": "Only events of this type, e.g. `attention.raised`."},
                "limit": {"type": "integer", "minimum": 1, "description": "At most this many events (default 100, at most 1000)."}
            }, "required": ["run"], "additionalProperties": false},
        },
        {
            "name": "start_agent",
            "description": "Starts an agent in a new terminal of a space. A harness without hooks returns once its command is typed, with status `unknown`, and always asks where a grant would cover it. With a `prompt` the answer names its `dispatch` id, which the prompt carries for `report_done`. Without `worktree`, in your own space it just runs; in any other space the user must confirm in the poimen app (waits up to 60 s, refused when declined, not answered, or poimen is not open). With `worktree` see there: a new worktree needs no confirmation once the user allowed that. Refused, with the reset time, while the Claude account is near its usage limit: wait until then, do not retry before.",
            "inputSchema": {"type": "object", "properties": {
                "space": {"type": "string", "description": "Space id; your own space when absent."},
                "harness": {"type": "string", "description": "A harness id of the user's config, e.g. claude or copilot."},
                "model": {"type": "string", "description": "A model of the harness."},
                "prompt": {"type": "string", "description": "The first prompt of the agent."},
                "name": {"type": "string", "description": "The name of the new terminal; the harness id by default."},
                "cwd": {"type": "string", "description": "Working directory: an absolute path of an existing directory inside the directory of `space`, e.g. a repository below a space on a root folder; the space directory by default. Not with `worktree`."},
                "worktree": {"type": "object", "description": "Start in a task worktree of the repository of `space` (or your own space): {issue: number, title?, mode?} (the task mode, `agent` by default), {branch: name}, or {ref: commit or ref} for a new worktree detached at that commit with no branch (a reviewer's start on the head of a pull request; a ref not known locally, e.g. refs/pull/N/head, is fetched from origin first, a ref still unknown is refused and nothing is created). An existing worktree of that branch is reused, never changed. The agent opens in `space` itself, in a tab of its own with the worktree as its directory (ADR 0025); give it a `name` such as `#12 implement`. With `new_space` it opens in a new space on the worktree instead. A start that creates a new worktree needs no confirmation and no grant, in any space, once the user allowed it: the first worktree start asks the user once (the answer is saved; a setting of poimen changes it and the limit). Such a worker counts as yours: prompt_agent and stop_terminal on it need no confirmation. At most the set number (default 4) of agents started this way, with the agents those workers start, run at once; a start over the limit is refused, wait for one to finish or close its terminal. Every such start shows in the user's notification center. A start your grant (request_grant with `worktrees`) covers follows the grant instead, and its new space joins the grant. Reusing an existing worktree needs no question only when everything open on it is your own worker (or, under a grant, already in the grant); any other reuse asks per call. When the user did not allow it, a worktree start asks per call, also from your own space. Close the agent's terminal with stop_terminal when its work is done. A worktree this start created is also cleaned up by poimen (setting agents.removeFinishedWorktrees): two minutes after its agents are done and it is detached, or its branch is merged or deleted on the remote, its terminals are closed (wait_any answers `gone`) and it is removed with the local branch, so read a report_done report right away; with uncommitted changes, unpushed commits or a terminal that still works it stays. The answer names the space, the worktree path and the branch (null for a detached one).",
                    "properties": {
                        "issue": {"type": "integer"},
                        "title": {"type": "string"},
                        "mode": {"type": "string"},
                        "branch": {"type": "string"},
                        "ref": {"type": "string"}
                    }, "additionalProperties": false},
                "new_space": {"type": "boolean", "default": false, "description": "With `worktree`: open the agent in a new space on the worktree instead of in `space`."}
            }, "required": ["harness"], "additionalProperties": false},
        },
        {
            "name": "start_shell",
            "description": "Runs a long-running command in a new shell pane of the user, e.g. a scripted run (`node run.mts`) or a build watcher. Not for short commands: use your own shell for those. `command` is an argv list, never a shell string. Returns the terminal id; the pane stays after the command ends. Watch it with read_terminal (output), get_terminal (status, exit code), get_events and list_runs (agent runs it writes); wait for it with wait_any: a wait on a scripted run ends when its process exits, with `gone` and the `exit_code`; end it with stop_terminal. For another repository first find its directory with list_repositories and make a space with create_space, and ask once for request_grant when you start several runs. In your own space it just runs; in any other space the user must confirm in the poimen app (waits up to 60 s).",
            "inputSchema": {"type": "object", "properties": {
                "command": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "Program and arguments, e.g. [\"node\", \"run.mts\"]."},
                "cwd": {"type": "string", "description": "Working directory; the directory of the space by default."},
                "name": {"type": "string", "description": "The name of the new terminal; the program by default."},
                "space": {"type": "string", "description": "Space id; your own space when absent."},
                "env": {"type": "object", "additionalProperties": {"type": "string"}, "description": "Extra environment variables."}
            }, "required": ["command"], "additionalProperties": false},
        },
        stop::tool(),
        write::tool(),
        space::create_tool(),
        space::list_tool(),
        grant::request_tool(),
        grant::revoke_tool(),
        lead::record_tool(),
        lead::read_tool(),
        limits::tool(),
        {
            "name": "prompt_agent",
            "description": "Types a prompt into the agent of a terminal. Refused: a `text` with a control character other than newline and tab or with an invisible format character (U+200D inside an emoji is allowed; the error names the character and its position), and one that starts with `!` (shell mode). Also refused while that agent is working or blocked, and, with the reset time, while its account is near its usage limit (also slash commands; wait until then). The answer has `started: false` and a `note` when the agent started no turn in time; its status is then still that of the previous turn. It names the `dispatch` id of the prompt, which is appended to it for `report_done`; an earlier dispatch is then stale. A slash command is typed unchanged and gets none. In another space than your own the user must confirm in the poimen app (waits up to 60 s), unless your grant covers it or you started that agent on a new worktree without asking (see start_agent). Instead of `terminal`, `to` prompts a group of the other agents in your own space only: `@all`, `@idle` (those done or idle) or `@<kind>` (e.g. `@codex`); the answer has one entry per prompted terminal in `results`, each with its own `dispatch`, and lists the ones left out (e.g. working or blocked) in `skipped`.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id. Give this or `to`."},
                "to": {"type": "string", "description": "A group in your own space: `@all`, `@idle` or `@<agent kind>`."},
                "text": {"type": "string", "description": "The prompt."},
                "space": {"type": "string", "description": "With `to`: your own space, the only one a group resolves in; ignored with `terminal`."}
            }, "required": ["text"], "additionalProperties": false},
        },
        {
            "name": "wait_agent",
            "description": "Waits until the agent of a terminal is done, blocked, in error or gone, or the timeout passed. A terminal started with a command (start_shell, a scripted run) that reports no agent status is waited for until its process exits: then `gone` with the `exit_code` (absent when a signal killed it), and `running` on timeout. A wait covers the verify: a `done` whose verify of the reported result still runs does not end it; on timeout it answers `done` with `timed_out` true. Returns the status, the `dispatch` it waited for (the latest when the wait started), when blocked the notification text, and the agent's `report_done` report on that dispatch when there is one, with `verify` (`status` passed, failed, timed_out, running or returned, `exit_code`, `tail`, `command`) when the project's verify checks that report. A read tool: any space, no confirmation. Uses the server's events, no polling.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."},
                "timeout_s": {"type": "number", "description": "Seconds to wait (default 300, at most 3600). On timeout the current status is returned with timed_out true."}
            }, "required": ["terminal"], "additionalProperties": false},
        },
        wait_any::tool(),
        {
            "name": "report_done",
            "description": "Call once at the very end of your work when another agent started you: reports the result to the agent that started you (poimen types a line into it when it is idle) and closes your run in the Runs view. Report once per dispatch, with the `dispatch` your prompt names and a summary of at most three sentences. A stale dispatch is refused with the current one: then you were prompted again, report on that prompt. poimen may ask for a second report: when the verify command of the project fails after `succeeded`, it can type the failure into your terminal; fix the cause and call this again with the same dispatch.",
            "inputSchema": {"type": "object", "properties": {
                "dispatch": {"type": "string", "description": "The dispatch id your prompt names. Without it the report still works for one release (deprecated)."},
                "outcome": {"type": "string", "enum": ["succeeded", "failed", "cancelled"]},
                "summary": {"type": "string", "description": "What came out, at most three sentences."},
                "files": {"type": "array", "items": {"type": "string"}, "description": "The files you changed."}
            }, "required": ["outcome", "summary"], "additionalProperties": false},
        },
        {
            "name": "read_agent",
            "description": "The last assistant message of the agent's transcript in a terminal (Claude Code, Copilot CLI and Codex CLI), with the session id. An error when the terminal has no agent transcript. A read tool: any space, no confirmation.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."}
            }, "required": ["terminal"], "additionalProperties": false},
        },
    ])
}

enum Fail {
    Unknown,
    Tool(String),
    /// The question is open in the app; the call answers a task (#1601).
    Pending(confirm_task::Pending),
}

impl Fail {
    /// The message of a failed read, for the commands of the CLI.
    fn into_message(self) -> String {
        match self {
            Fail::Tool(message) => message,
            Fail::Unknown | Fail::Pending(_) => "the request failed".into(),
        }
    }
}

impl<E: std::fmt::Display> From<E> for Fail {
    fn from(e: E) -> Self {
        Fail::Tool(e.to_string())
    }
}

fn call(
    client: &Client,
    env: &Env,
    name: &str,
    args: &Value,
    cancel: &AtomicBool,
) -> Result<Value, Fail> {
    let terminal_id = env.terminal_id;
    match name {
        "list_spaces" => {
            runs::only_keys(args, &[])?;
            let spaces = client.list_spaces().map_err(server_error)?;
            let list: Vec<Value> = spaces
                .iter()
                .map(|s| {
                    let mut v =
                        json!({"id": s.id, "name": s.name, "directory": s.cwd, "tabs": s.tabs});
                    space::with_repos(&mut v, &s.cwd);
                    v
                })
                .collect();
            Ok(json!({"spaces": list}))
        }
        "list_terminals" => {
            runs::only_keys(args, &["space"])?;
            let space = args.get("space").and_then(Value::as_str);
            let terminals = client.list_terminals(space).map_err(server_error)?;
            let mut v =
                json!({"terminals": terminals.iter().map(terminal_json).collect::<Vec<_>>()});
            if space.is_some()
                && let Some(totals) = space_totals(&terminals)
            {
                v["totals"] = totals;
            }
            Ok(v)
        }
        "get_terminal" => {
            runs::only_keys(args, &["terminal"])?;
            let id = args
                .get("terminal")
                .and_then(Value::as_str)
                .filter(|i| !i.is_empty())
                .ok_or_else(|| Fail::Tool("terminal is required".into()))?;
            let terminals = client.list_terminals(None).map_err(server_error)?;
            let t = terminals
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(|| Fail::Tool(format!("terminal {id} is not known to the server")))?;
            let mut v = terminal_detail(t);
            with_resources(&mut v, client, id);
            Ok(v)
        }
        "read_terminal" => screen::read_terminal(client, args),
        "whoami" => {
            runs::only_keys(args, &[])?;
            let Some(id) = terminal_id.filter(|i| !i.is_empty()) else {
                return Ok(json!({"in_poimen": false}));
            };
            let terminals = client.list_terminals(None).map_err(server_error)?;
            let t = terminals
                .iter()
                .find(|t| t.id == id)
                .ok_or_else(|| Fail::Tool(format!("terminal {id} is not known to the server")))?;
            let spaces = client.list_spaces().map_err(server_error)?;
            let space = spaces.iter().find(|s| s.id == t.space_id);
            Ok(json!({
                "in_poimen": true,
                "terminal": terminal_json(t),
                "space": space.map(|s| {
                    let mut v = json!({"id": s.id, "name": s.name, "directory": s.cwd});
                    space::with_repos(&mut v, &s.cwd);
                    v
                }),
            }))
        }
        "list_runs" => runs::list_runs(env.events_dir.as_deref(), args),
        "get_events" => runs::get_events(env.events_dir.as_deref(), args),
        "start_agent" => start_agent(client, env, args),
        "start_shell" => shell::start_shell(client, env, args),
        "create_space" => space::create_space(client, env, args),
        "list_repositories" => space::list_repositories(client, env, args),
        "request_grant" => grant::request_grant(client, env, args),
        "revoke_grant" => grant::revoke_grant(client, env, args),
        "record_run" => lead::record_run(client, env, args),
        "read_run" => lead::read_run(client, env, args),
        "limit_state" => limits::limit_state(client, env, args),
        "stop_terminal" => stop::stop_terminal(client, env, args),
        "write_terminal" => write::write_terminal(client, env, args),
        "prompt_agent" => {
            runs::only_keys(args, &["terminal", "to", "text", "space"])?;
            if args.get("to").is_some_and(|to| !to.is_null()) {
                group::prompt_group(client, env, args)
            } else {
                prompt::prompt_agent(client, env, args)
            }
        }
        "wait_agent" => {
            prompt::wait_agent(client, args, cancel).map(|v| report::with_report(client, v))
        }
        "wait_any" => wait_any::wait_any(client, env, args, cancel),
        "report_done" => report::report_done(client, env, args),
        "read_agent" => read_agent(client, args),
        _ => Err(Fail::Unknown),
    }
}

fn text_arg<'a>(args: &'a Value, key: &str) -> Option<&'a str> {
    args.get(key)
        .and_then(Value::as_str)
        .filter(|v| !v.trim().is_empty())
}

/// Allows a write into `space_id`: freely in the caller's own space, else only with the user's yes
/// in the app. Returns what allowed it.
fn authorize(
    client: &Client,
    env: &Env,
    space_id: &str,
    action: AgentWriteAction,
    terminal_id: Option<&str>,
    text: &str,
    always_ask: bool,
) -> Result<WriteAllowance, Fail> {
    let ask = WriteAsk {
        space_id,
        action,
        terminal_id,
        text,
        always_ask,
        worktree: false,
        grant: None,
    };
    authorize_as(client, env, &ask).map(Into::into)
}

/// [`authorize`], saying how the write was allowed (a covered one names its grant). A write the
/// server checks against grants carries the grant the caller's lead run records (#1454): one the
/// server does not know refuses with `grant_lost` and raises the attention on that run.
fn authorize_as(client: &Client, env: &Env, ask: &WriteAsk<'_>) -> Result<Authorized, Fail> {
    let held = if ask.always_ask && !ask.worktree {
        None
    } else {
        lead::held_grant(client, env)
    };
    let ask = WriteAsk {
        grant: held.as_ref().map(|h| h.grant.as_str()),
        ..*ask
    };
    let mut confirm = |asked: &_| confirm_task::confirm(client, env, asked);
    let allowed = authorize_write_with(
        client,
        env.terminal_id,
        &ask,
        env.confirm_wait,
        &mut confirm,
    );
    allowed.map_err(|e| match e {
        WriteError::Refused(m) => Fail::Tool(m),
        WriteError::Pending(id) => confirm_task::pending_confirm(&id, env),
        WriteError::GrantLost { message, .. } => Fail::Tool(match held.as_ref() {
            // The refusal stands whether or not the attention could be written.
            Some(h) => match lead::raise_grant_lost(client, env, h) {
                Ok(_) => format!(
                    "{message}. The attention grant-lost-{} is on your lead run {}.",
                    h.grant, h.run
                ),
                Err(e) => format!("{message}. The attention on your lead run was not written: {e}"),
            },
            None => message,
        }),
        WriteError::Client(e) => server_error(e),
    })
}

/// Whether the caller started `terminal` on a new worktree without a question (ADR 0026): it
/// prompts and stops that one without one.
fn owns(client: &Client, env: &Env, terminal: &str) -> bool {
    env.terminal_id
        .filter(|i| !i.is_empty())
        .is_some_and(|caller| client.owns_worktree_worker(caller, terminal))
}

/// Tells the apps about a write that happened; a failure does not undo the write.
fn announce(
    client: &Client,
    env: &Env,
    space_id: &str,
    action: AgentWriteAction,
    terminal_id: Option<&str>,
    text: &str,
    allowed: WriteAllowance,
) {
    let Some(caller) = env.terminal_id.filter(|i| !i.is_empty()) else {
        return;
    };
    let _ = client.notice_agent_write(&AgentWriteNotice {
        caller_terminal_id: caller.to_owned(),
        action,
        space_id: space_id.to_owned(),
        terminal_id: terminal_id.map(str::to_owned),
        text: text.to_owned(),
        confirmed: allowed == WriteAllowance::Dialog,
        repository: None,
        allowed_by: Some(allowed),
    });
}

fn harnesses_of(env: &Env) -> Vec<harness::Harness> {
    agent::harnesses_of(env.home.as_deref())
}

fn agent_error(e: AgentError) -> Fail {
    Fail::Tool(e.to_string())
}

/// The agent status a wait ends on: the agent finished a turn, needs the user, failed or ended.
pub(crate) fn is_final(status: AgentStatus) -> bool {
    matches!(
        status,
        AgentStatus::Done | AgentStatus::Blocked | AgentStatus::Error | AgentStatus::Gone
    )
}

/// Whether `id` has the shape of an id the server gives a terminal (`t` and a number).
pub(crate) fn is_terminal_id(id: &str) -> bool {
    id.strip_prefix('t')
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The status a wait answers with: `running` for a command that reports no agent status.
fn status_of(status: AgentStatus, running: bool) -> Value {
    if running {
        return json!("running");
    }
    serde_json::to_value(status).unwrap_or_default()
}

/// `read_agent {terminal}`: the last assistant message of the agent's transcript, read by the
/// server of the terminal (`agent.transcript`), so it works for a remote machine too.
fn read_agent(client: &Client, args: &Value) -> Result<Value, Fail> {
    runs::only_keys(args, &["terminal"])?;
    let terminal = text_arg(args, "terminal")
        .ok_or_else(|| Fail::Tool("missing argument `terminal`".into()))?;
    let known = client.list_terminals(None).map_err(server_error)?;
    let Some(info) = known.iter().find(|t| t.id == terminal) else {
        return Err(Fail::Tool(format!("terminal {terminal} not found")));
    };
    // A report of the current dispatch counts as read from here on (#1574).
    if info
        .report
        .as_ref()
        .is_some_and(|r| r.dispatch == info.dispatch)
    {
        report::mark_read(client, terminal, info.dispatch.as_deref());
    }
    last_message(client, terminal)
}

/// The most lines `read_terminal` and `poimen read` give.
pub(crate) const READ_LINES_MAX: usize = 500;

/// The answer of `read_terminal` for `poimen read`, without its `lines` check of the tool call.
pub(crate) fn screen_text(
    client: &Client,
    terminal: &str,
    lines: Option<usize>,
) -> Result<Value, String> {
    let args = json!({"terminal": terminal, "lines": lines});
    screen::read_terminal(client, &args).map_err(Fail::into_message)
}

/// The answer of `read_agent` for `poimen read --agent`. It leaves the terminal's report unread.
pub(crate) fn agent_text(client: &Client, terminal: &str) -> Result<Value, String> {
    last_message(client, terminal).map_err(Fail::into_message)
}

/// The last assistant message of the transcript of the agent in `terminal`.
fn last_message(client: &Client, terminal: &str) -> Result<Value, Fail> {
    // One reader per terminal and process; `restart` makes every answer start at the beginning.
    let follower = format!("mcp-{}", std::process::id());
    let answer = client
        .agent_transcript(terminal, &follower, true)
        .map_err(server_error)?;
    match answer.state {
        TranscriptState::Ok => {
            let last = answer.updates.iter().rev().find_map(|u| {
                (u.get("kind").and_then(Value::as_str) == Some("main"))
                    .then(|| u.get("last_message").and_then(Value::as_str))
                    .flatten()
            });
            match last {
                Some(message) => Ok(json!({
                    "terminal": terminal,
                    "session": answer.session,
                    "message": message,
                })),
                None => Err(Fail::Tool(
                    "the agent's transcript has no assistant message yet".into(),
                )),
            }
        }
        TranscriptState::NoAgent => Err(Fail::Tool(format!(
            "terminal {terminal} has no agent with a readable transcript (Claude Code, Copilot CLI or Codex CLI with poimen hooks reporting a session)"
        ))),
        TranscriptState::Missing => Err(Fail::Tool(
            "the agent's transcript file is not there yet; try again later".into(),
        )),
        TranscriptState::Unreadable => Err(Fail::Tool(format!(
            "the agent's transcript cannot be read: {}",
            answer.reason.unwrap_or_default()
        ))),
    }
}

fn server_error(e: poimen_client::ClientError) -> Fail {
    Fail::Tool(format!("poimen-server: {e}"))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use poimen_server::integration::KINDS;

    use super::tools;

    /// The compiled guide's `poimen mcp` reference.
    fn guide() -> &'static str {
        let (_, text) = crate::skills::GUIDES[0]
            .references
            .iter()
            .find(|(name, _)| *name == "mcp")
            .expect("the mcp reference");
        text
    }

    /// The backticked names of the guide's line that starts with `label`.
    fn listed(label: &str) -> Vec<&'static str> {
        let line = guide()
            .lines()
            .find_map(|l| l.strip_prefix(label))
            .unwrap_or_else(|| panic!("no line `{label}`"));
        line.split('`').skip(1).step_by(2).collect()
    }

    #[test]
    fn the_guide_names_exactly_the_tools_of_the_server() {
        let mut named = listed("Read tools: ");
        named.extend(listed("Write tools: "));
        let tools = tools();
        let mut served: Vec<_> = tools
            .as_array()
            .expect("a list of tools")
            .iter()
            .map(|t| t["name"].as_str().expect("a tool name"))
            .collect();
        named.sort_unstable();
        served.sort_unstable();
        assert_eq!(named, served);
    }

    #[test]
    fn the_guide_names_exactly_the_kinds_with_an_mcp_entry() {
        let (_, rest) = guide()
            .split_once("`poimen integration install ")
            .expect("the install command");
        let (named, _) = rest.split_once('`').expect("the end of the command");
        let named: BTreeSet<_> = named.split('|').collect();
        let with_mcp: BTreeSet<_> = KINDS
            .iter()
            .filter(|k| k.mcp.is_some())
            .map(|k| k.name)
            .collect();
        assert_eq!(named, with_mcp);
    }
}
