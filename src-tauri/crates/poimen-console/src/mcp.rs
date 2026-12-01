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

mod grant;
mod group;
mod lead;
mod prompt;
mod report;
mod run_files;
mod run_writer;
mod runs;
mod screen;
mod shell;
mod space;
mod stop;
mod terminal;
mod wait_any;
mod worktree;
mod write;

use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::time::Duration;
use terminal::{terminal_detail, terminal_json};
use worktree::{WorktreeSpace, WorktreeSpec, make_worktree_space, reuse_is_covered};

use poimen_client::Client;
use poimen_client::agent::{
    self, AgentError, Authorized, WriteAsk, WriteError, authorize_write_as,
};
use poimen_client::protocol::{
    AgentGrantAddWorktreeSpace, AgentStatus, AgentWriteAction, AgentWriteNotice, TerminalCreate,
    TranscriptState,
};
use poimen_core::{agent_events, harness};
use serde_json::{Value, json};

/// The MCP revisions this server speaks, newest first.
const PROTOCOL_VERSIONS: [&str; 3] = ["2025-06-18", "2025-03-26", "2024-11-05"];

/// How long a write into another space waits for the user.
pub const CONFIRM_WAIT: Duration = agent::CONFIRM_WAIT;

/// How long `start_agent` waits for the agent's first report.
const START_WAIT: Duration = Duration::from_secs(30);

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
    input: impl BufRead,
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

/// [`serve`] with an explicit environment.
pub fn serve_with(
    client: &Client,
    env: &Env,
    input: impl BufRead,
    out: &mut dyn Write,
) -> std::io::Result<()> {
    for line in input.lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(&line) {
            Ok(message) => handle(client, env, &message),
            Err(e) => Some(error(Value::Null, -32700, &format!("parse error: {e}"))),
        };
        if let Some(reply) = reply {
            writeln!(out, "{reply}")?;
            out.flush()?;
        }
    }
    Ok(())
}

/// The answer to one message; `None` for a notification.
pub fn handle(client: &Client, env: &Env, message: &Value) -> Option<Value> {
    let Some(method) = message.get("method").and_then(Value::as_str) else {
        // A response or garbage: nothing to answer.
        return message
            .get("id")
            .is_none()
            .then(|| error(Value::Null, -32600, "invalid request"));
    };
    let id = message.get("id").cloned()?;
    let params = message.get("params").cloned().unwrap_or(Value::Null);
    Some(match method {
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
                    "capabilities": {"tools": {}},
                    "serverInfo": {"name": "poimen", "version": env!("CARGO_PKG_VERSION")},
                }),
            )
        }
        "ping" => result(id, json!({})),
        "tools/list" => result(id, json!({"tools": tools()})),
        "tools/call" => {
            let name = params.get("name").and_then(Value::as_str).unwrap_or("");
            let args = params.get("arguments").cloned().unwrap_or(json!({}));
            match call(client, env, name, &args) {
                Ok(v) => result(id, tool_ok(&v)),
                Err(Fail::Unknown) => error(id, -32602, &format!("unknown tool `{name}`")),
                Err(Fail::Tool(m)) => result(id, tool_error(&m)),
            }
        }
        other => error(id, -32601, &format!("method `{other}` not found")),
    })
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
    let none = json!({"type": "object", "properties": {}});
    json!([
        {
            "name": "list_spaces",
            "description": "The poimen spaces: id, name, directory and tab ids.",
            "inputSchema": none,
        },
        {
            "name": "list_terminals",
            "description": "The poimen terminals: id, space, name, state, agent kind and status, tokens. Optionally of one space. Compact: `get_terminal` has the source of a status, its times and its recent changes.",
            "inputSchema": {"type": "object", "properties": {
                "space": {"type": "string", "description": "Space id; all spaces when absent."}
            }},
        },
        {
            "name": "get_terminal",
            "description": "One terminal in full: what list_terminals has, plus where the agent status came from (`source`: `osc7501` or the hook kind), its times, title, progress, tone, hibernation, the OSC 7501 child records and the last status changes (at most 20, newest last; only since the server started). A read tool: any space, no confirmation.",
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
            "description": "The terminal and space this agent runs in (from POIMEN_TERMINAL_ID); empty outside a poimen terminal.",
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
            "description": "Starts an agent in a new terminal of a space. A harness without hooks (opencode) returns once its command is typed, with status `unknown`, and always asks where a grant would cover it. With a `prompt` the answer names its `dispatch` id, which the prompt carries for `report_done`. In your own space it just runs; in any other space the user must confirm in the poimen app (waits up to 60 s, refused when declined, not answered, or poimen is not open).",
            "inputSchema": {"type": "object", "properties": {
                "space": {"type": "string", "description": "Space id; your own space when absent."},
                "harness": {"type": "string", "description": "A harness id of the user's config, e.g. claude or copilot."},
                "model": {"type": "string", "description": "A model of the harness."},
                "prompt": {"type": "string", "description": "The first prompt of the agent."},
                "name": {"type": "string", "description": "The name of the new terminal; the harness id by default."},
                "worktree": {"type": "object", "description": "Start in a task worktree of the repository of `space` (or your own space): {issue: number, title?, mode?} (the task mode, `agent` by default) or {branch: name}. An existing worktree of that branch is reused, never changed. The agent opens in `space` itself, in a tab of its own with the worktree as its directory (ADR 0025); give it a `name` such as `#12 implement`. With `new_space` it opens in a new space on the worktree instead. A worktree start needs the user's confirmation in the poimen app, also from your own space, unless your grant (request_grant with `worktrees`) covers worktree starts in `space`: then it needs none, and a new space joins that grant, so prompt_agent and stop_terminal there need none either. Reusing an existing worktree is covered only when everything open on it (spaces on it, terminals working in it) is already in your grant (your own worker); any other reuse asks per call and a new space joins no grant. Close the agent's terminal with stop_terminal when its work is done. A worktree this start created is also cleaned up by poimen (setting agents.removeFinishedWorktrees): two minutes after its agents are done and it is detached, or its branch is merged or deleted on the remote, its terminals are closed (wait_any answers `gone`) and it is removed with the local branch, so read a report_done report right away; with uncommitted changes, unpushed commits or a terminal that still works it stays. The answer names the space, the worktree path and the branch.",
                    "properties": {
                        "issue": {"type": "integer"},
                        "title": {"type": "string"},
                        "mode": {"type": "string"},
                        "branch": {"type": "string"}
                    }},
                "new_space": {"type": "boolean", "default": false, "description": "With `worktree`: open the agent in a new space on the worktree instead of in `space`."}
            }, "required": ["harness"]},
        },
        {
            "name": "start_shell",
            "description": "Runs a long-running command in a new shell pane of the user, e.g. a scripted run (`node run.mts`) or a build watcher. Not for short commands: use your own shell for those. `command` is an argv list, never a shell string. Returns the terminal id; the pane stays after the command ends. Watch it with read_terminal (output), get_terminal (status, exit code), get_events and list_runs (agent runs it writes); wait for it with wait_any; end it with stop_terminal. For another repository first find its directory with list_repositories and make a space with create_space, and ask once for request_grant when you start several runs. In your own space it just runs; in any other space the user must confirm in the poimen app (waits up to 60 s).",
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
        {
            "name": "prompt_agent",
            "description": "Types a prompt into the agent of a terminal. Refused while that agent is working or blocked. The answer names the `dispatch` id of the prompt, which is appended to it for `report_done`; an earlier dispatch is then stale. A slash command is typed unchanged and gets none. In another space than your own the user must confirm in the poimen app (waits up to 60 s). Instead of `terminal`, `to` prompts a group of the other agents in your own space only: `@all`, `@idle` (those done or idle) or `@<kind>` (e.g. `@codex`); the answer has one entry per prompted terminal in `results`, each with its own `dispatch`, and lists the ones left out (e.g. working or blocked) in `skipped`.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id. Give this or `to`."},
                "to": {"type": "string", "description": "A group in your own space: `@all`, `@idle` or `@<agent kind>`."},
                "text": {"type": "string", "description": "The prompt."}
            }, "required": ["text"]},
        },
        {
            "name": "wait_agent",
            "description": "Waits until the agent of a terminal is done, blocked, in error or gone, or the timeout passed. Returns the status, the `dispatch` it waited for (the latest when the wait started), when blocked the notification text, and the agent's `report_done` report on that dispatch when there is one. A read tool: any space, no confirmation. Uses the server's events, no polling.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."},
                "timeout_s": {"type": "number", "description": "Seconds to wait (default 300, at most 3600). On timeout the current status is returned with timed_out true."}
            }, "required": ["terminal"]},
        },
        wait_any::tool(),
        {
            "name": "report_done",
            "description": "Call once at the very end of your work when another agent started you: reports the result to the agent that started you (poimen types a line into it when it is idle) and closes your run in the Runs view. Report once per dispatch, with the `dispatch` your prompt names and a summary of at most three sentences. A stale dispatch is refused with the current one: then you were prompted again, report on that prompt.",
            "inputSchema": {"type": "object", "properties": {
                "dispatch": {"type": "string", "description": "The dispatch id your prompt names. Without it the report still works for one release (deprecated)."},
                "outcome": {"type": "string", "enum": ["succeeded", "failed", "cancelled"]},
                "summary": {"type": "string", "description": "What came out, at most three sentences."},
                "files": {"type": "array", "items": {"type": "string"}, "description": "The files you changed."}
            }, "required": ["outcome", "summary"]},
        },
        {
            "name": "read_agent",
            "description": "The last assistant message of the agent's transcript in a terminal (Claude Code and Copilot CLI), with the session id. An error when the terminal has no agent transcript. A read tool: any space, no confirmation.",
            "inputSchema": {"type": "object", "properties": {
                "terminal": {"type": "string", "description": "Terminal id."}
            }, "required": ["terminal"]},
        },
    ])
}

enum Fail {
    Unknown,
    Tool(String),
}

impl<E: std::fmt::Display> From<E> for Fail {
    fn from(e: E) -> Self {
        Fail::Tool(e.to_string())
    }
}

fn call(client: &Client, env: &Env, name: &str, args: &Value) -> Result<Value, Fail> {
    let terminal_id = env.terminal_id;
    match name {
        "list_spaces" => {
            let spaces = client.list_spaces().map_err(server_error)?;
            let list: Vec<Value> = spaces
                .iter()
                .map(|s| json!({"id": s.id, "name": s.name, "directory": s.cwd, "tabs": s.tabs}))
                .collect();
            Ok(json!({"spaces": list}))
        }
        "list_terminals" => {
            let space = args.get("space").and_then(Value::as_str);
            let terminals = client.list_terminals(space).map_err(server_error)?;
            Ok(json!({"terminals": terminals.iter().map(terminal_json).collect::<Vec<_>>()}))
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
            Ok(terminal_detail(t))
        }
        "read_terminal" => screen::read_terminal(client, args),
        "whoami" => {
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
                "space": space.map(|s| json!({"id": s.id, "name": s.name, "directory": s.cwd})),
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
        "stop_terminal" => stop::stop_terminal(client, env, args),
        "write_terminal" => write::write_terminal(client, env, args),
        "prompt_agent" if args.get("to").is_some_and(|to| !to.is_null()) => {
            group::prompt_group(client, env, args)
        }
        "prompt_agent" => prompt::prompt_agent(client, env, args),
        "wait_agent" => prompt::wait_agent(client, args).map(|v| report::with_report(client, v)),
        "wait_any" => wait_any::wait_any(client, env, args),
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
/// in the app. Returns whether the user confirmed.
fn authorize(
    client: &Client,
    env: &Env,
    space_id: &str,
    action: AgentWriteAction,
    terminal_id: Option<&str>,
    text: &str,
    always_ask: bool,
) -> Result<bool, Fail> {
    let ask = WriteAsk {
        space_id,
        action,
        terminal_id,
        text,
        always_ask,
        worktree: false,
        grant: None,
    };
    authorize_as(client, env, &ask).map(|a| a == Authorized::Confirmed)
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
    authorize_write_as(client, env.terminal_id, &ask, env.confirm_wait).map_err(|e| match e {
        WriteError::Refused(m) => Fail::Tool(m),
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

/// Tells the apps about a write that happened; a failure does not undo the write.
fn announce(
    client: &Client,
    env: &Env,
    space_id: &str,
    action: AgentWriteAction,
    terminal_id: Option<&str>,
    text: &str,
    confirmed: bool,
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
        confirmed,
    });
}

fn harnesses_of(env: &Env) -> Vec<harness::Harness> {
    agent::harnesses_of(env.home.as_deref())
}

fn agent_error(e: AgentError) -> Fail {
    Fail::Tool(e.to_string())
}

/// `start_agent {space?, harness, model?, prompt?, name?, worktree?}`: a new terminal in the space (the
/// caller's by default) running the harness.
fn start_agent(client: &Client, env: &Env, args: &Value) -> Result<Value, Fail> {
    let id =
        text_arg(args, "harness").ok_or_else(|| Fail::Tool("missing argument `harness`".into()))?;
    let harnesses = harnesses_of(env);
    let found = harnesses.iter().find(|h| h.id == id).ok_or_else(|| {
        let known: Vec<_> = harnesses.iter().map(|h| h.id.as_str()).collect();
        Fail::Tool(format!(
            "unknown harness `{id}`; known: {}",
            known.join(", ")
        ))
    })?;
    let prompt = text_arg(args, "prompt");
    // What the user is asked about: the dispatch exists only once there is a terminal.
    let argv = harness::build_argv(found, text_arg(args, "model"), prompt);
    if argv.is_empty() {
        return Err(Fail::Tool(format!("harness `{id}` has no command")));
    }
    let worktree = WorktreeSpec::parse(args.get("worktree"))?;
    let new_space = match args.get("new_space") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err(Fail::Tool("`new_space` is true or false".into())),
    };
    if new_space && worktree.is_none() {
        return Err(Fail::Tool("`new_space` needs `worktree`".into()));
    }
    let spaces = client.list_spaces().map_err(server_error)?;
    let space_id = match text_arg(args, "space") {
        Some(s) => s.to_owned(),
        None => {
            let caller = env.terminal_id.filter(|i| !i.is_empty()).ok_or_else(|| {
                Fail::Tool(
                    "refused: no `space` given and no calling terminal to take it from".into(),
                )
            })?;
            let terminals = client.list_terminals(None).map_err(server_error)?;
            terminals
                .iter()
                .find(|t| t.id == caller)
                .map(|t| t.space_id.clone())
                .ok_or_else(|| {
                    Fail::Tool(format!("terminal {caller} is not known to the server"))
                })?
        }
    };
    if !spaces.iter().any(|s| s.id == space_id) {
        return Err(Fail::Tool(format!("space {space_id} not found")));
    }
    let command_line = argv.join(" ");
    let confirm_text = match &worktree {
        Some(spec) if new_space => format!(
            "{command_line} (in a new space on a worktree: {})",
            spec.describe()
        ),
        Some(spec) => format!("{command_line} (in a worktree: {})", spec.describe()),
        None => command_line.clone(),
    };
    // A worktree start asks per call, also in the own space, unless a grant with `worktrees`
    // covers it (#1452).
    let first = WriteAsk {
        space_id: &space_id,
        action: AgentWriteAction::StartAgent,
        terminal_id: None,
        text: &confirm_text,
        always_ask: false,
        worktree: worktree.is_some(),
        grant: None,
    };
    let mut allowed = authorize_as(client, env, &first)?;
    // A grant's limit counts reporting agents only, so it cannot cover one that never reports.
    let unreported = agent::never_reports(&argv[0]);
    if unreported && matches!(allowed, Authorized::Covered { .. }) {
        let text = format!("{confirm_text} (reports no status, so a grant cannot count it)");
        let again = WriteAsk {
            text: &text,
            always_ask: true,
            worktree: false,
            ..first
        };
        allowed = authorize_as(client, env, &again)?;
    }
    let (space_id, made) = match &worktree {
        Some(spec) => {
            let source = spaces
                .iter()
                .find(|s| s.id == space_id)
                .ok_or_else(|| Fail::Tool(format!("space {space_id} not found")))?;
            // A covered start reuses an existing worktree without a question only when it is
            // already the grant's; else it asks per call and the space joins no grant.
            let made = make_worktree_space(
                client,
                env,
                &source.cwd,
                spec,
                new_space,
                |path, created| {
                    if let Authorized::Covered { grant } = &allowed
                        && !created
                        && !reuse_is_covered(client, grant, path)
                    {
                        let text = format!("{confirm_text} (reuses the existing worktree {path})");
                        let again = WriteAsk {
                            text: &text,
                            always_ask: true,
                            worktree: false,
                            ..first
                        };
                        allowed = authorize_as(client, env, &again)?;
                    }
                    Ok(())
                },
            )?;
            // Only a new space joins the grant; the source space is in it already (#1515).
            if let (Authorized::Covered { grant }, Some(space)) = (allowed.clone(), &made.space) {
                join_grant(client, env, grant, &space_id, &space.id)?;
            }
            let target = made.space.as_ref().map_or(space_id, |s| s.id.clone());
            (target, Some(made))
        }
        None => (space_id, None),
    };
    let confirmed = allowed == Authorized::Confirmed;
    // A space made for this start does not outlive a failed start (the worktree stays).
    let drop_new_space = || {
        if made.as_ref().is_some_and(|m| m.space.is_some()) {
            let _ = client.close_space(&space_id);
        }
    };
    // In the source space a worker gets a tab of its own with the worktree as its directory
    // (#1515, ADR 0025).
    let in_place = made.as_ref().filter(|m| m.space.is_none());
    let terminal = client
        .create_terminal(&TerminalCreate {
            space_id: space_id.clone(),
            cwd: in_place.map(|m| m.path.clone()),
            name: Some(text_arg(args, "name").unwrap_or(id).to_owned()),
            started_by: env.terminal_id.map(str::to_owned),
            worker_worktree: made.as_ref().map(WorktreeSpace::worker),
            ..Default::default()
        })
        .map_err(|e| {
            drop_new_space();
            server_error(e)
        })?;
    let started = prompt
        .map(|p| report::dispatched(client, &terminal.id, p, "\n\n"))
        .transpose()
        .map_err(server_error)
        .and_then(|dispatched| {
            let (dispatch, prompt) = dispatched.unzip();
            let argv = harness::build_argv(found, text_arg(args, "model"), prompt.as_deref());
            let (program, rest) = argv
                .split_first()
                .ok_or_else(|| Fail::Tool(format!("harness `{id}` has no command")))?;
            if unreported {
                client
                    .start_unreported(&terminal.id, program, rest)
                    .map(|()| (None, dispatch))
            } else {
                client
                    .start_agent(&terminal.id, program, rest, START_WAIT)
                    .map(|agent| (Some(agent), dispatch))
            }
            .map_err(agent_error)
        });
    match started {
        Ok((agent, dispatch)) => {
            announce(
                client,
                env,
                &space_id,
                AgentWriteAction::StartAgent,
                Some(&terminal.id),
                &command_line,
                confirmed,
            );
            let mut answer = json!({
                "terminal": terminal.id,
                "space": space_id,
                "agent": agent.as_ref().map_or(Some(id), |a| a.agent.as_deref()),
                "status": agent.as_ref().map_or(json!("unknown"), |a| json!(a.status)),
                "dispatch": dispatch,
            });
            if unreported {
                answer["note"] = json!(
                    "this harness reports no status: wait_agent and prompt_agent do not work \
                     for it; watch it with read_terminal"
                );
            }
            if let Some(made) = &made {
                answer["worktree"] = json!({
                    "path": made.path,
                    "branch": made.branch,
                    "created": made.created,
                });
            }
            Ok(answer)
        }
        Err(e) => {
            // The agent never started: the empty terminal is not left behind.
            let _ = client.close_terminal(&terminal.id);
            drop_new_space();
            Err(e)
        }
    }
}

/// Adds the space made for a covered worktree start to the grant that covered it; when the server
/// refuses, the new space is closed (the worktree stays) and the start fails (#1452).
fn join_grant(
    client: &Client,
    env: &Env,
    grant: String,
    source: &str,
    space: &str,
) -> Result<(), Fail> {
    let add = AgentGrantAddWorktreeSpace {
        caller_terminal_id: env.terminal_id.unwrap_or_default().to_owned(),
        grant,
        source_space_id: source.to_owned(),
        space_id: space.to_owned(),
    };
    client.add_worktree_space_to_grant(&add).map_err(|e| {
        let _ = client.close_space(space);
        Fail::Tool(format!(
            "refused: the new worktree space could not join your grant, so it was closed (the \
             worktree stays): {e}"
        ))
    })
}

/// The agent status a wait ends on: the agent finished a turn, needs the user, failed or ended.
fn is_final(status: AgentStatus) -> bool {
    matches!(
        status,
        AgentStatus::Done | AgentStatus::Blocked | AgentStatus::Error | AgentStatus::Gone
    )
}

/// `read_agent {terminal}`: the last assistant message of the agent's transcript, read by the
/// server of the terminal (`agent.transcript`), so it works for a remote machine too.
fn read_agent(client: &Client, args: &Value) -> Result<Value, Fail> {
    let terminal = text_arg(args, "terminal")
        .ok_or_else(|| Fail::Tool("missing argument `terminal`".into()))?;
    let known = client.list_terminals(None).map_err(server_error)?;
    if !known.iter().any(|t| t.id == terminal) {
        return Err(Fail::Tool(format!("terminal {terminal} not found")));
    }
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
            "terminal {terminal} has no agent with a readable transcript (Claude Code or Copilot CLI with poimen hooks reporting a session)"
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
