//! The socket of one sandbox and what its processes may ask of the server (ADR 0044).
//!
//! A sandboxed process never reaches the server's own socket, only this one. Every method not
//! named in [`rule`] is refused, also a new one. Whatever such a process starts runs in a sandbox
//! at least as strict as its own, and it types only into terminals started that way.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use poimen_client::transport::{Conn, Listener};
use poimen_core::sandbox_profile::{self, Profile};
use poimen_core::sandbox_roots::{self, Roots};
use poimen_core::worktree_dir::place_of;
use poimen_core::{git, sandbox_profile::settings_of_home};
use poimen_protocol::sandbox::{SandboxSocket, TerminalReportSandbox};
use poimen_protocol::{
    ErrorCode, Event, Request, SpaceCreate, TerminalCreate, TerminalStatus, WorktreeCreate,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Wrapped;
use crate::connection::{Attachment, ConnectionContext, handle_connection};
use crate::device_allow::Role;
use crate::tabs::Failure;
use crate::{ApiResult, Inner, Shared, TerminalEntry, invalid, lock, parsed, pty, terminal_mut};

/// What the server knows of a running sandbox; stored with its terminal.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Access {
    /// Names the directory of its socket.
    pub key: String,
    pub profile: String,
    pub harness: String,
    /// The directory its processes write.
    pub root: PathBuf,
    /// The worktrees the server made for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub worktrees: Vec<PathBuf>,
    /// The spaces the server made for it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub spaces: Vec<String>,
    /// The script run whose safe outputs it collects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<String>,
}

impl Access {
    /// The directory a process started in `dir` may write: the sandbox's own, or a worktree made
    /// for it.
    fn root_for(&self, dir: &Path) -> Option<&Path> {
        let dir = dir.canonicalize().ok()?;
        std::iter::once(&self.root)
            .chain(&self.worktrees)
            .find(|root| dir.starts_with(root))
            .map(PathBuf::as_path)
    }
}

/// The keys of the open sockets.
pub(crate) type Open = Mutex<HashSet<String>>;

/// The directory of all sandbox sockets: in the one of the server's own socket, which a sandbox
/// hides except for its own directory here.
fn sockets_dir(server: &Path) -> PathBuf {
    server.parent().unwrap_or(Path::new("")).join("box")
}

/// The socket of the sandbox `key` of the server at `server`.
pub(crate) fn socket_of(server: &Path, key: &str) -> PathBuf {
    sockets_dir(server).join(key).join("s")
}

/// When a method may be called; the terminals are those the parameters name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Rule {
    /// Reads, or acts on an id only its owner knows.
    Free,
    /// `terminal_id` is the caller's terminal.
    Own,
    /// `caller_terminal_id` is the caller's terminal, and a `terminal_id` one it started.
    Asks,
    /// `terminal_id` is a terminal the caller started.
    Started,
    /// Either.
    OwnOrStarted,
    /// `run` is the script run of this sandbox.
    Run,
    /// An attachment that only watches.
    Watches,
    /// [`dispatch`] decides.
    Starts,
}

/// A match, so the list is one place in the code. `None`: refused.
fn rule(method: &str) -> Option<Rule> {
    Some(match method {
        "ping" | "space.list" | "terminal.list" | "terminal.processes" | "terminal.resources"
        | "limits.get" | "agent.grants" | "events.subscribe" | "terminal.detach" => Rule::Free,
        // By the id the caller got for its own question; the events that name one are kept back.
        "agent.confirm_take"
        | "agent.confirm_withdraw"
        | "agent.grant_take"
        | "agent.grant_withdraw" => Rule::Free,
        "terminal.report_agent"
        | "terminal.report_model"
        | "terminal.report_done"
        | "terminal.report_tokens"
        | "terminal.clear_tokens"
        | "limits.hold"
        | "limits.report" => Rule::Own,
        // The cost of a message by its id; names no terminal.
        "limits.spend" => Rule::Free,
        "agent.confirm"
        | "agent.confirm_open"
        | "agent.write_notice"
        | "agent.grant_request"
        | "agent.grant_open"
        | "agent.grant_check"
        | "agent.grant_revoke"
        | "agent.grant_add_worktree_space"
        | "agent.worktree_rule"
        | "agent.worktree_rule_ask"
        | "agent.worktree_register"
        | "agent.worktree_owned" => Rule::Asks,
        // Not the caller's own: once its sandbox ended, a plain shell reads there.
        "terminal.input" | "terminal.resize" | "terminal.close" | "agent.prompt" => Rule::Started,
        "terminal.dispatch" | "terminal.report_read" => Rule::OwnOrStarted,
        "terminal.attach" => Rule::Watches,
        "terminal.create"
        | "worktree.create"
        | "space.create"
        | "space.close"
        | "scripts.safe_outputs_start" => Rule::Starts,
        "scripts.safe_outputs_list" | "scripts.safe_output_add" => Rule::Run,
        _ => return None,
    })
}

/// Whether a subscription from a sandbox gets `event`: not the ids that answer a question.
pub(crate) fn shows(event: &Event) -> bool {
    !matches!(
        event,
        Event::AgentConfirmRequested { .. }
            | Event::AgentGrantRequested { .. }
            | Event::AgentWorktreeRuleRequested { .. }
            | Event::DevicePairRequested { .. }
    )
}

fn refused(why: impl std::fmt::Display) -> Failure {
    (
        ErrorCode::NotAllowed,
        format!("not allowed from a sandbox: {why}"),
    )
}

/// The terminal whose sandbox has the socket `key`.
fn caller<'a>(inner: &'a Inner, key: &str) -> Result<&'a TerminalEntry, Failure> {
    let of_key = |t: &&TerminalEntry| t.access.as_ref().is_some_and(|a| a.key == key);
    let found = inner.terminals.iter().find(of_key);
    found.ok_or_else(|| refused("this sandbox has ended"))
}

/// Whether the sandbox of terminal `ancestor` started `id`, itself or through one it started.
fn started_by(inner: &Inner, id: &str, ancestor: &str) -> bool {
    let mut id = id;
    // Each step goes to an older terminal; the bound only guards against a damaged state file.
    for _ in 0..inner.terminals.len() {
        let entry = inner.terminals.iter().find(|t| t.info.id == id);
        match entry.and_then(|t| t.boxed_by.as_deref()) {
            Some(by) if by == ancestor => return true,
            Some(by) => id = by,
            None => return false,
        }
    }
    false
}

/// Whether the sandbox `key` may make `request` at all; before every other branch of the
/// connection.
pub(crate) fn admit(shared: &Shared, key: &str, request: &Request) -> Result<(), Failure> {
    let method = request.method.as_str();
    let rule = rule(method).ok_or_else(|| refused(method))?;
    let inner = lock(&shared.inner);
    let me = caller(&inner, key)?.info.id.as_str();
    let text = |name: &str| request.params.get(name).and_then(Value::as_str);
    let own = |name: &str| text(name) == Some(me);
    let started = |id: &str| started_by(&inner, id, me);
    let allowed = match rule {
        Rule::Free | Rule::Starts => true,
        Rule::Own => own("terminal_id"),
        Rule::Asks => {
            let target = request.params.get("terminal_id").filter(|v| !v.is_null());
            own("caller_terminal_id")
                && target.is_none_or(|t| t.as_str().is_some_and(started))
                && text("action") != Some("create_space")
        }
        Rule::Started => text("terminal_id").is_some_and(started),
        Rule::OwnOrStarted => own("terminal_id") || text("terminal_id").is_some_and(started),
        Rule::Watches => text("mode") == Some("observe"),
        Rule::Run => {
            let run = caller(&inner, key)?.access.as_ref();
            text("run").is_some_and(|r| run.and_then(|a| a.run.as_deref()) == Some(r))
        }
    };
    if allowed {
        return Ok(());
    }
    Err(refused(match rule {
        Rule::Own => format!("{method} for another terminal"),
        Rule::Watches => "taking control of a terminal".to_owned(),
        Rule::Run => format!("{method} for another run"),
        Rule::Asks if text("action") == Some("create_space") => {
            "a space for a project; ask the user to open it".to_owned()
        }
        _ => format!("{method} reaches only terminals this agent started from its sandbox"),
    }))
}

/// An admitted request of the sandbox `key`.
pub(crate) fn dispatch(
    shared: &Arc<Shared>,
    key: &str,
    request: &Request,
    ctx: Option<&Attachment>,
    conn: &ConnectionContext,
) -> ApiResult {
    match request.method.as_str() {
        "terminal.create" => create(shared, key, parsed(request)?),
        "worktree.create" => create_worktree(shared, key, parsed(request)?),
        "space.create" => create_space(shared, key, parsed(request)?),
        "space.close" => close_space(shared, key, request),
        "scripts.safe_outputs_start" => start_outputs(shared, key, request),
        _ => crate::dispatch_method(shared, request, ctx, conn),
    }
}

/// `terminal.create`: the command runs under `sandbox-run`, which the server starts, so neither
/// the command nor its variables act outside a sandbox.
fn create(shared: &Arc<Shared>, key: &str, mut p: TerminalCreate) -> ApiResult {
    let (me, access, cwd) = {
        let inner = lock(&shared.inner);
        let entry = caller(&inner, key)?;
        let space = inner.layout.space(&p.space_id)?;
        let cwd = p.cwd.clone().unwrap_or_else(|| space.cwd.clone());
        let access = entry.access.clone().unwrap_or_default();
        (entry.info.id.clone(), access, cwd)
    };
    let root = access.root_for(Path::new(&cwd)).ok_or_else(|| {
        refused(format!(
            "{cwd} is neither in the agent's own worktree nor in one poimen made for it"
        ))
    })?;
    // An unknown name gives the strictest.
    let parse = |name: &str| Profile::parse(name).unwrap_or(Profile::Offline);
    let mut profile = parse(&access.profile);
    if let Some(wish) = p.sandbox.take() {
        profile = profile.max(parse(&wish.profile));
        if let Some(other) = wish.harness.filter(|h| *h != access.harness) {
            return Err(refused(format!(
                "a {other} agent needs another sandbox than this one, made for {}; \
                 ask the user to start it",
                access.harness
            )));
        }
    }
    // The server removes a worktree of a worker, so only one it made for this sandbox.
    p.worker_worktree = p.worker_worktree.filter(|w| {
        let path = Path::new(&w.path).canonicalize();
        path.is_ok_and(|path| access.worktrees.contains(&path))
    });
    p.started_by = Some(me.clone());
    let (command, _) = pty::command_of(p.command.clone())?;
    let hosts = settings_of_home(shared.home.as_deref()).hosts;
    let mut argv = vec![shared.server_program()];
    argv.extend(sandbox_profile::run_args_in(
        profile,
        &access.harness,
        &hosts,
        root,
    ));
    let env = std::mem::take(&mut p.env);
    if !env.is_empty() {
        argv.push("env".to_owned());
        argv.extend(
            env.into_iter()
                .map(|(name, value)| format!("{name}={value}")),
        );
    }
    argv.extend(command);
    let wrapped = Wrapped {
        argv,
        profile,
        boxed_by: Some(me),
        ..Wrapped::default()
    };
    crate::terminal_start::terminal_create(shared, p, Some(&wrapped))
}

/// `worktree.create` for the caller's own repository; a worktree made here is one it may start
/// agents in.
fn create_worktree(shared: &Arc<Shared>, key: &str, mut p: WorktreeCreate) -> ApiResult {
    let root = {
        let inner = lock(&shared.inner);
        let access = caller(&inner, key)?.access.clone();
        access.unwrap_or_default().root
    };
    let root = root.to_string_lossy().into_owned();
    let repository = |dir: &str| git::roots(dir).map(|(_, common)| common);
    let own = repository(&root);
    if own.is_none() || repository(&p.repo_dir) != own {
        return Err(refused("a worktree of another repository"));
    }
    // Not the directory it named: that one it may have changed meanwhile.
    p.repo_dir = root;
    let settings = shared.sandbox_dir();
    sandbox_roots::with_dir(&settings, || {
        let made = crate::worktree_requests::worktree_create(shared, p)?;
        if made["created"] == true
            && let Some(path) = made["path"].as_str()
        {
            let failed = |e: String| (ErrorCode::Internal, e);
            let path = place_of(Path::new(path)).map_err(failed)?;
            // Its files are of a branch the caller may have written, also before an agent starts.
            let roots = Roots {
                write: vec![path.clone()],
                ..Roots::default()
            };
            crate::sealed::record_roots(&settings, &path, roots, Vec::new())
                .map_err(|e| failed(format!("the sandbox record cannot be written: {e}")))?;
            change(shared, key, |access| access.worktrees.push(path));
        }
        Ok(made)
    })
}

/// `space.create`: an empty space on a directory it may start in. A layout runs commands.
fn create_space(shared: &Arc<Shared>, key: &str, p: SpaceCreate) -> ApiResult {
    let plain = !p.layout && p.trust.is_none() && p.command.is_none() && p.env.is_empty();
    let inside = {
        let inner = lock(&shared.inner);
        let access = caller(&inner, key)?.access.as_ref();
        access.is_some_and(|a| a.root_for(Path::new(p.cwd.trim())).is_some())
    };
    if !plain || !p.repos.is_empty() || !inside {
        return Err(refused("a space for a project; ask the user to open it"));
    }
    let made = crate::space_create(shared, p)?;
    if let Some(id) = made["space"]["id"].as_str() {
        change(shared, key, |access| access.spaces.push(id.to_owned()));
    }
    Ok(made)
}

/// `scripts.safe_outputs_start`: the one run of this sandbox, in its own terminal and directory.
/// `script-run` names it before its harness starts, so an agent cannot declare a run of its own.
fn start_outputs(shared: &Arc<Shared>, key: &str, request: &Request) -> ApiResult {
    let p: poimen_protocol::SafeOutputRun = parsed(request)?;
    let own = {
        let inner = lock(&shared.inner);
        let me = caller(&inner, key)?;
        let dir = p.dir.as_deref().map(Path::new);
        me.access
            .as_ref()
            .is_some_and(|a| a.run.is_none() && dir.is_some_and(|dir| a.root_for(dir).is_some()))
            && p.terminal_id.as_deref() == Some(&me.info.id)
    };
    if !own {
        return Err(refused("the safe outputs of another run"));
    }
    let started = crate::scripts::dispatch(shared, request)?;
    change(shared, key, |access| access.run = Some(p.run));
    Ok(started)
}

/// `space.close`: one it made, without a terminal of somebody else in it.
fn close_space(shared: &Arc<Shared>, key: &str, request: &Request) -> ApiResult {
    let p: poimen_protocol::SpaceClose = parsed(request)?;
    {
        let inner = lock(&shared.inner);
        let me = caller(&inner, key)?;
        let made = (me.access.as_ref()).is_some_and(|a| a.spaces.contains(&p.space_id));
        let mut inside = inner
            .terminals
            .iter()
            .filter(|t| t.info.space_id == p.space_id);
        if !made || !inside.all(|t| started_by(&inner, &t.info.id, &me.info.id)) {
            return Err(refused("closing a space it did not make for itself"));
        }
    }
    crate::space_ops::space_close(shared, p)
}

fn change(shared: &Shared, key: &str, f: impl FnOnce(&mut Access)) {
    let mut inner = lock(&shared.inner);
    let mut all = inner.terminals.iter_mut().filter_map(|t| t.access.as_mut());
    if let Some(access) = all.find(|a| a.key == key) {
        f(access);
        shared.persist(&inner);
    }
}

impl Shared {
    /// Opens the socket of a new sandbox; [`Access`] is then kept with its terminal.
    pub(crate) fn open_access(
        self: &Arc<Self>,
        profile: Profile,
        harness: &str,
        root: &Path,
    ) -> io::Result<Access> {
        let access = Access {
            key: self.new_id("b"),
            profile: profile.name().to_owned(),
            harness: harness.to_owned(),
            root: root.canonicalize()?,
            ..Access::default()
        };
        self.listen_for(&access.key)?;
        Ok(access)
    }

    fn listen_for(self: &Arc<Self>, key: &str) -> io::Result<()> {
        let socket = socket_of(&self.socket, key);
        // The directory stays the same over a restart: a running sandbox has it mounted.
        crate::store::create_private_dir(socket.parent().unwrap_or(&socket))?;
        match std::fs::remove_file(&socket) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
            _ => {}
        }
        let listener = Listener::bind(&socket)?;
        lock(&self.open_access).insert(key.to_owned());
        let shared = Arc::clone(self);
        let key = key.to_owned();
        thread::spawn(move || {
            for stream in listener.incoming() {
                if !lock(&shared.open_access).contains(&key) {
                    return;
                }
                let Ok(stream) = stream else { continue };
                let shared = Arc::clone(&shared);
                let role = Role::Sandbox { key: key.clone() };
                let context = ConnectionContext { role };
                thread::spawn(move || handle_connection(&shared, stream, &context));
            }
        });
        Ok(())
    }

    /// The sandbox ended: its socket goes, and a connection still open is refused.
    pub(crate) fn close_access(&self, access: Option<&Access>) {
        let Some(access) = access else { return };
        if !lock(&self.open_access).remove(&access.key) {
            return;
        }
        let socket = socket_of(&self.socket, &access.key);
        // Wakes the listener's thread, which then ends.
        let _ = Conn::connect(&socket);
        if let Some(dir) = socket.parent() {
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Whether the sandbox `key` still runs.
    pub(crate) fn has_access(&self, key: &str) -> bool {
        lock(&self.open_access).contains(key)
    }

    /// After a restart: the sandboxes that still run get their sockets back, others lose them.
    pub(crate) fn restore_access(self: &Arc<Self>, inner: &Inner) {
        let running: HashSet<&str> = (inner.terminals.iter())
            .filter(|t| t.info.status == TerminalStatus::Running)
            .filter_map(|t| Some(t.access.as_ref()?.key.as_str()))
            .collect();
        for key in &running {
            if let Err(e) = self.listen_for(key) {
                self.log(
                    "sandbox",
                    &format!("{key}: no socket after the restart: {e}"),
                );
            }
        }
        let dirs = std::fs::read_dir(sockets_dir(&self.socket));
        for dir in dirs.into_iter().flatten().flatten() {
            if !dir
                .file_name()
                .to_str()
                .is_some_and(|n| running.contains(n))
            {
                let _ = std::fs::remove_dir_all(dir.path());
            }
        }
    }

    /// `terminal.report_sandbox`: before `sandbox-run` starts a process in the terminal, and at
    /// its end.
    pub(crate) fn report_sandbox(self: &Arc<Self>, p: TerminalReportSandbox) -> ApiResult {
        let profile = match p.profile.as_deref() {
            None => None,
            Some(name) => match Profile::parse(name) {
                Some(Profile::None) => None,
                Some(profile) => Some(profile),
                None => return Err(invalid(format!("unknown sandbox profile {name}"))),
            },
        };
        let access = match (profile, &p.root) {
            (None, _) => None,
            (Some(_), None) => return Err(invalid("a sandbox needs its root")),
            (Some(profile), Some(root)) => {
                // Its process may be faster than the start of its terminal.
                let mut inner = self.lock_after_starts(|id| id == p.terminal_id);
                terminal_mut(&mut inner, &p.terminal_id)?;
                drop(inner);
                let harness = p.harness.as_deref().unwrap_or_default();
                let opened = self.open_access(profile, harness, root);
                Some(opened.map_err(|e| (ErrorCode::Internal, format!("the socket: {e}")))?)
            }
        };
        let mut inner = lock(&self.inner);
        let entry = match terminal_mut(&mut inner, &p.terminal_id) {
            Ok(entry) => entry,
            Err(e) => {
                self.close_access(access.as_ref());
                return Err(e);
            }
        };
        let socket = access.as_ref().map(|a| socket_of(&self.socket, &a.key));
        let before = std::mem::replace(&mut entry.access, access);
        // A terminal a sandbox started is never a plain one again.
        let stays = profile.is_none() && entry.boxed_by.is_some();
        if !stays {
            entry.sandboxed = profile.is_some();
            entry.info.sandbox = profile.map(|p| p.name().to_owned());
        }
        if profile.is_none() {
            entry.forget_session();
        }
        self.persist(&inner);
        drop(inner);
        self.close_access(before.as_ref());
        if !stays {
            self.publish(Event::TerminalSandboxChanged {
                terminal_id: p.terminal_id,
                profile: profile.map(|p| p.name().to_owned()),
            });
        }
        Ok(json!(SandboxSocket { socket }))
    }

    /// The `poimen-server` that runs `sandbox-run`.
    fn server_program(&self) -> String {
        let own = || std::env::current_exe().map(|exe| exe.to_string_lossy().into_owned());
        let set = lock(&self.program).clone();
        set.unwrap_or_else(|| own().unwrap_or_else(|_| "poimen-server".to_owned()))
    }
}

impl TerminalEntry {
    /// A session a sandboxed process reported is not resumed: the resume would run outside.
    fn forget_session(&mut self) {
        self.last_agent = None;
        self.info.hibernated = None;
        let agents = [&mut self.info.agent, &mut self.hook_agent, &mut self.osc];
        for agent in agents.into_iter().flatten() {
            agent.session_id = None;
        }
    }
}

impl crate::Server {
    /// Replaces the `poimen-server` that runs `sandbox-run`; for tests.
    #[doc(hidden)]
    pub fn set_program(&self, program: String) {
        *lock(&self.shared.program) = Some(program);
    }
}

#[cfg(test)]
#[path = "access_tests.rs"]
mod tests;
