//! `start_agent` (#615): a new terminal running a harness, in a space or on a task worktree.

use std::path::Path;
use std::time::Duration;

use poimen_client::agent::{self, Authorized, WriteAsk};
use poimen_client::protocol::sandbox::SandboxWish;
use poimen_client::protocol::{
    AgentGrantAddWorktreeSpace, AgentWorktreeRegister, AgentWriteAction, AgentWriteNotice,
    SplitDirection, TabSplit, TerminalCreate, WorktreeStartMode,
};
use poimen_client::{Client, ClientError};
use poimen_core::harness::{self, Reach};
use poimen_core::sandbox_profile::{self, Profile};
use poimen_core::task_reach;
use serde_json::{Value, json};

use super::worktree::{
    WorktreeSpace, WorktreeSpec, make_worktree_space, own_worker_worktree, reuse_is_covered,
    running_in,
};
use super::{
    Env, Fail, agent_error, announce, authorize_as, harnesses_of, report, server_error, text_arg,
};
use super::{limit_gate, ready, runs, start_cwd};

/// How long `start_agent` waits for the agent's first report.
const START_WAIT: Duration = Duration::from_secs(30);

/// `start_agent {space?, harness, model?, prompt?, name?, cwd?, worktree?, new_space?}`: a new terminal in the
/// space (the caller's by default) running the harness, in `cwd` (inside the space, #1771) or the
/// space directory.
pub(super) fn start_agent(client: &Client, env: &Env, args: &Value) -> Result<Value, Fail> {
    runs::only_keys(
        args,
        &[
            "space",
            "harness",
            "model",
            "prompt",
            "name",
            "cwd",
            "worktree",
            "new_space",
        ],
    )?;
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
    // What the user is asked about: the dispatch exists only once there is a terminal, the
    // directory (and so a task's worktrees to add) only once the space is known.
    let argv = harness::build_argv(found, text_arg(args, "model"), prompt, &Reach::default());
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
    if worktree.is_some() && text_arg(args, "cwd").is_some() {
        return Err(Fail::Tool(
            "`cwd` and `worktree` cannot be combined: the worktree is the directory".into(),
        ));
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
    let space = spaces
        .iter()
        .find(|s| s.id == space_id)
        .ok_or_else(|| Fail::Tool(format!("space {space_id} not found")))?;
    let cwd = text_arg(args, "cwd")
        .map(|c| start_cwd::inside(c, &space.cwd))
        .transpose()?;
    limit_gate::check(client, env, &argv, None)?;
    let command_line = argv.join(" ");
    let confirm_text = match &worktree {
        Some(spec) if new_space => format!(
            "{command_line} (in a new space on a worktree: {})",
            spec.describe()
        ),
        Some(spec) => format!("{command_line} (in a worktree: {})", spec.describe()),
        None => match &cwd {
            Some(dir) => format!("{command_line} (in {dir})"),
            None => command_line.clone(),
        },
    };
    // A worktree start asks per call, also in the own space, unless a grant with `worktrees`
    // covers it (#1452) or the user allowed worktree starts without asking (ADR 0026).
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
        // The rule's limit counts such a terminal, so a worktree start it allows stays free.
        if worktree.is_some() && rule_has_room(client, env) {
            allowed = Authorized::Rule;
        }
    }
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
    // The directory of the repository of a worktree start.
    let repository = worktree
        .as_ref()
        .and_then(|_| spaces.iter().find(|s| s.id == space_id))
        .map(|s| s.cwd.clone());
    // What a sandboxed agent starts runs in a sandbox the server makes, not in a line it types.
    let caller = caller_profile(client, env);
    let (space_id, made) = match &worktree {
        Some(spec) => {
            let source = spaces
                .iter()
                .find(|s| s.id == space_id)
                .ok_or_else(|| Fail::Tool(format!("space {space_id} not found")))?;
            // A start nobody is asked about reuses an existing worktree only when it is already
            // the grant's, or under the rule the caller's own workers'; else it asks per call
            // and the space joins no grant.
            let made = make_worktree_space(
                client,
                env,
                &source.cwd,
                spec,
                (new_space, caller != Profile::None),
                |path, created| {
                    let free = match &allowed {
                        _ if created => true,
                        Authorized::Covered { grant } => reuse_is_covered(client, grant, path),
                        Authorized::Rule => own_worker_worktree(client, env, path),
                        Authorized::Free | Authorized::Confirmed | Authorized::CrossSpace => true,
                    };
                    if !free {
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
    // A space made for this start does not outlive a failed start (the worktree stays).
    let drop_new_space = || {
        if made.as_ref().is_some_and(|m| m.space.is_some()) {
            let _ = client.close_space(&space_id);
        }
    };
    // In the source space the first worker of a worktree gets a tab of its own with the worktree
    // as its directory (#1515, ADR 0025); a later one splits the tab of a terminal still running
    // there (#1549).
    let in_place = made.as_ref().filter(|m| m.space.is_none());
    let name = text_arg(args, "name").unwrap_or(id).to_owned();
    let started_by = env.terminal_id.map(str::to_owned);
    let under = sandbox_of(env, worktree.as_ref(), repository.as_deref());
    let boxed = (caller != Profile::None).then(|| SandboxWish {
        profile: under.profile.max(caller).name().to_owned(),
        harness: Some(sandbox_profile::harness_name(&argv[0]).to_owned()),
    });
    let anchor = in_place
        .filter(|_| boxed.is_none())
        .and_then(|m| running_in(client, &space_id, &m.path));
    let terminal = match (anchor, in_place) {
        (Some(anchor), Some(m)) => client
            .split(&TabSplit {
                terminal_id: anchor,
                direction: SplitDirection::Right,
                cwd: Some(m.path.clone()),
                name: Some(name),
                started_by,
                worker_worktree: made.as_ref().map(WorktreeSpace::worker),
                ..Default::default()
            })
            .map(|(_, terminal)| terminal),
        _ => client.create_terminal(&TerminalCreate {
            space_id: space_id.clone(),
            cwd: in_place.map(|m| m.path.clone()).or(cwd),
            name: Some(name),
            started_by,
            worker_worktree: made.as_ref().map(WorktreeSpace::worker),
            sandbox: boxed.clone(),
            ..Default::default()
        }),
    }
    .map_err(|e| {
        drop_new_space();
        server_error(e)
    })?;
    // The server counts the terminal against the limit of the chain before its agent starts;
    // over the limit a start under the rule is refused (ADR 0026).
    let cross_space = allowed == Authorized::CrossSpace;
    let by_rule = allowed == Authorized::Rule || cross_space;
    let counted = env.terminal_id.filter(|i| !i.is_empty()).map(|caller| {
        client.register_worktree_worker(&AgentWorktreeRegister {
            caller_terminal_id: caller.to_owned(),
            terminal_id: terminal.id.clone(),
            by_rule,
            cross_space,
            uncounted: false,
        })
    });
    if by_rule && let Some(Err(e)) = counted {
        let _ = client.close_terminal(&terminal.id);
        drop_new_space();
        return Err(match e {
            ClientError::Server { message, .. } => Fail::Tool(message),
            other => server_error(other),
        });
    }
    // In a multi-repo task the agent gets the task's worktrees outside its cwd (ADR 0029).
    let reach = task_reach::reach_of(Path::new(&terminal.cwd));
    let under = match boxed {
        Some(_) => {
            ready::wait_ready(client, &terminal.id);
            String::new()
        }
        None => sandbox_profile::line_prefix(under.profile, &argv[0], &under.hosts),
    };
    let started = prompt
        .map(|p| report::dispatched(client, &terminal.id, p, "\n\n"))
        .transpose()
        .map_err(server_error)
        .and_then(|dispatched| {
            let (dispatch, prompt) = dispatched.unzip();
            let model = text_arg(args, "model");
            let argv = harness::build_argv(found, model, prompt.as_deref(), &reach);
            let (program, rest) = argv
                .split_first()
                .ok_or_else(|| Fail::Tool(format!("harness `{id}` has no command")))?;
            let none = Default::default();
            if unreported {
                client
                    .start_unreported_under(&terminal.id, &none, &under, program, rest)
                    .map(|_| (None, dispatch))
            } else {
                client
                    .start_agent_under(&terminal.id, &none, &under, program, rest, START_WAIT)
                    .map(|agent| (Some(agent), dispatch))
            }
            .map_err(agent_error)
        });
    match started {
        Ok((agent, dispatch)) => {
            // A start nobody was asked about shows the prompt too (ADR 0026, ADR 0034); a harness
            // may type it instead of taking it as an argument.
            let text = match prompt {
                Some(p) if by_rule && !command_line.contains(p) => {
                    format!("{command_line}\n{p}")
                }
                _ => command_line.clone(),
            };
            match &repository {
                // A worktree start names the repository (ADR 0026).
                Some(repository) if by_rule && !cross_space => {
                    announce_rule_start(client, env, &space_id, &terminal.id, &text, repository)
                }
                _ => announce(
                    client,
                    env,
                    &space_id,
                    AgentWriteAction::StartAgent,
                    Some(&terminal.id),
                    &text,
                    allowed.into(),
                ),
            }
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

/// The sandbox of the start (ADR 0044): the settings' default or the mode of the worktree's
/// issue.
fn sandbox_of(
    env: &Env,
    worktree: Option<&WorktreeSpec>,
    repository: Option<&str>,
) -> sandbox_profile::Settings {
    let settings = sandbox_profile::settings_of_home(env.home.as_deref());
    let mode = match (worktree, repository) {
        (Some(WorktreeSpec::Issue { mode, .. }), Some(dir)) => {
            let modes = poimen_core::tasks::for_dir(env.home.as_deref(), dir).modes;
            modes.modes.into_iter().find(|m| &m.name == mode)
        }
        _ => None,
    };
    let own = mode.as_ref().and_then(|m| m.sandbox);
    let project = mode.as_ref().and_then(|m| m.project_sandbox);
    sandbox_profile::Settings {
        profile: sandbox_profile::resolve(settings.profile, own, project),
        ..settings
    }
}

/// The profile the calling agent runs under.
fn caller_profile(client: &Client, env: &Env) -> Profile {
    let of = |id: &str| {
        let terminals = client.list_terminals(None).ok()?;
        terminals.into_iter().find(|t| t.id == id)?.sandbox
    };
    let name = env.terminal_id.and_then(of);
    name.and_then(|name| Profile::parse(&name))
        .unwrap_or_default()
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

/// Whether the user allowed worktree starts without asking and the caller's limit has room.
fn rule_has_room(client: &Client, env: &Env) -> bool {
    env.terminal_id
        .filter(|i| !i.is_empty())
        .and_then(|caller| client.worktree_rule(caller).ok())
        .is_some_and(|s| s.mode == WorktreeStartMode::Allow && s.running < s.limit)
}

/// The notification of a worktree start nobody was asked about.
fn announce_rule_start(
    client: &Client,
    env: &Env,
    space_id: &str,
    terminal_id: &str,
    text: &str,
    repository: &str,
) {
    let Some(caller) = env.terminal_id.filter(|i| !i.is_empty()) else {
        return;
    };
    let _ = client.notice_agent_write(&AgentWriteNotice {
        caller_terminal_id: caller.to_owned(),
        action: AgentWriteAction::StartAgent,
        space_id: space_id.to_owned(),
        terminal_id: Some(terminal_id.to_owned()),
        text: text.to_owned(),
        confirmed: false,
        repository: Some(repository.to_owned()),
        allowed_by: Some(Authorized::Rule.into()),
    });
}
