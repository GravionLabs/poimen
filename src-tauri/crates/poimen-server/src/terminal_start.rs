//! The start of a terminal (`terminal.create`, the panes of a layout, a scheduled run).
//!
//! A host may take seconds to start, so it starts without the `inner` lock, and only its own
//! terminal waits: [`start_terminal`] reserves the id under the lock, gives the lock back while
//! the host starts and lists the terminal under the lock again. Nobody reads the host before
//! that, so its output and exit come after `terminal.created`. What the terminal belongs to may
//! be closed meanwhile; then the host is ended and nothing was announced ([`host::Connected`]).

use std::collections::BTreeMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

use poimen_protocol::{ErrorCode, Event, Terminal, TerminalCreate, TerminalStatus};
use serde_json::json;

use crate::adopt::{exit_to, fresh_stream, output_to};
use crate::tabs::Failure;
use crate::{
    ApiResult, Inner, Shared, TerminalEntry, host, lock, log, pty, records, resources, sandbox,
};

/// What starts right now without `inner`, by the id of its terminal or, for a whole layout, its
/// space. Taken after `inner`, never before it.
#[derive(Default)]
pub(crate) struct Starts {
    running: Mutex<Vec<String>>,
    ended: Condvar,
}

/// A start in [`Starts`] until it is dropped.
pub(crate) struct Starting {
    shared: Arc<Shared>,
    key: String,
}

impl Drop for Starting {
    fn drop(&mut self) {
        let mut running = lock(&self.shared.starts.running);
        if let Some(i) = running.iter().position(|k| *k == self.key) {
            running.swap_remove(i);
        }
        self.shared.starts.ended.notify_all();
    }
}

impl Shared {
    /// Notes a start. Refused once `server.shutdown` took the terminals: nobody would end the
    /// host or keep it for the next server.
    pub(crate) fn starting(self: &Arc<Self>, _: &Inner, key: &str) -> Result<Starting, Failure> {
        if self.stopped.load(Ordering::SeqCst) {
            let why = "the server is shutting down".to_owned();
            return Err((ErrorCode::Internal, why));
        }
        lock(&self.starts.running).push(key.to_owned());
        Ok(Starting {
            shared: Arc::clone(self),
            key: key.to_owned(),
        })
    }

    /// Whether a start under `key` runs.
    pub(crate) fn is_starting(&self, key: &str) -> bool {
        lock(&self.starts.running).iter().any(|k| k == key)
    }

    /// The `inner` lock at a moment when none of the starts `which` names runs: for who must not
    /// miss a terminal that is about to be listed.
    pub(crate) fn lock_after_starts(&self, which: impl Fn(&str) -> bool) -> MutexGuard<'_, Inner> {
        let runs = |running: &Vec<String>| running.iter().any(|k| which(k));
        loop {
            let running = lock(&self.starts.running);
            drop(
                self.starts
                    .ended
                    .wait_while(running, |r| runs(r))
                    .unwrap_or_else(|e| e.into_inner()),
            );
            let inner = lock(&self.inner);
            if !runs(&lock(&self.starts.running)) {
                return inner;
            }
        }
    }

    /// Starts the host of `terminal_id`; takes as long as the host does.
    pub(crate) fn connect_host(
        &self,
        terminal_id: &str,
        command: &[String],
        cwd: &str,
        (cols, rows): (u16, u16),
        env: &BTreeMap<String, String>,
        access: Option<&sandbox::Access>,
    ) -> Result<host::Connected, String> {
        let sandbox_socket = access.map(|a| sandbox::socket_of(&self.socket, &a.key));
        let term = std::env::var("TERM").ok();
        let events_dir = lock(&self.events_dir).clone();
        host::connect(
            &self.pty_host,
            &host::Spec {
                terminal_id,
                log: &log::path(&self.state_file),
                socket: &self.socket,
                child_socket: sandbox_socket.as_deref().unwrap_or(&self.socket),
                command,
                cwd,
                cols,
                rows,
                term: term.as_deref(),
                locale_set: host::locale_set(|name| std::env::var(name).ok()),
                events_dir: events_dir.as_deref(),
                env,
                priority: self.terminal_priority(),
            },
        )
    }
}

/// `terminal.create`: the terminal gets a tab of its own at the end of its space (named like
/// the terminal), so callers that know nothing of tabs keep working.
pub(crate) fn terminal_create(
    shared: &Arc<Shared>,
    p: TerminalCreate,
    wrapped: Option<&sandbox::Wrapped>,
) -> ApiResult {
    let worktree = p.worker_worktree.clone();
    let (mut inner, terminal) =
        start_terminal(shared, lock(&shared.inner), p, wrapped, |_| Ok(()))?;
    let events = inner.layout.add_tab(
        &terminal.space_id,
        shared.new_id("tab"),
        terminal.name.clone(),
        &terminal.id,
    )?;
    shared.apply(&inner, events);
    drop(inner);
    if let Some(worktree) = worktree {
        shared.worker_started(&terminal.id, &terminal.space_id, &worktree);
    }
    Ok(json!({ "terminal": terminal }))
}

/// Starts a terminal in its space and publishes `terminal.created`; the caller puts it into a
/// leaf under the lock it gets back. `inner` is free while the host starts, so nothing the caller
/// read under it before holds after: `ready` checks again what the leaf needs, and when it fails
/// (or the space is gone) the new host is ended. `wrapped` starts in place of the command; the
/// terminal still names the command.
pub(crate) fn start_terminal<'a>(
    shared: &'a Arc<Shared>,
    inner: MutexGuard<'a, Inner>,
    p: TerminalCreate,
    wrapped: Option<&sandbox::Wrapped>,
    ready: impl FnOnce(&Inner) -> Result<(), Failure>,
) -> Result<(MutexGuard<'a, Inner>, Terminal), Failure> {
    let space = inner.layout.space(&p.space_id)?;
    let cwd = p.cwd.clone().unwrap_or_else(|| space.cwd.clone());
    // `POIMEN_ROOT_PATH`, `POIMEN_WORKTREE_PATH` and `POIMEN_SPACE` for every terminal of a space
    // (the project's setup, teardown and commands read them); the client adds the task's
    // `POIMEN_ISSUE` and `POIMEN_BRANCH` and cannot override these three.
    let mut env = p.env.clone();
    let space_dir = if space.cwd.is_empty() {
        &cwd
    } else {
        &space.cwd
    };
    env.extend(poimen_core::project::dir_env(space_dir, &space.name));
    env.extend(wrapped.into_iter().flat_map(|w| w.env.clone()));
    // What a typed `sandbox-run` line names (ADR 0044).
    if let Ok(exe) = std::env::current_exe() {
        let exe = exe.to_string_lossy().into_owned();
        env.insert(poimen_core::sandbox_profile::ENV_SERVER.to_owned(), exe);
    }
    let (command, from_command) = pty::command_of(p.command)?;
    let program = command[0].clone();
    let id = shared.new_id("t");
    let (cols, rows) = (p.cols.unwrap_or(80).max(1), p.rows.unwrap_or(24).max(1));
    let name = p
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| pty::program_name(&command[0]));
    let _starting = shared.starting(&inner, &id)?;
    drop(inner);

    let argv = wrapped.map_or(command.as_slice(), |w| &w.argv);
    let access = wrapped.and_then(|w| w.access.as_ref());
    let connected = shared
        .connect_host(&id, argv, &cwd, (cols, rows), &env, access)
        .map_err(|e| (ErrorCode::SpawnFailed, e))?;

    let mut inner = lock(&shared.inner);
    inner.layout.space(&p.space_id)?;
    ready(&inner)?;
    let stream = fresh_stream(shared, &id, cols, rows);
    let host = connected.follow(output_to(&stream), exit_to(shared, &id));
    stream.set_writer(host.writer());
    let info = Terminal {
        id,
        space_id: p.space_id,
        name,
        cwd,
        cols,
        rows,
        status: TerminalStatus::Running,
        exit_code: None,
        program: Some(program),
        args: command[1..].to_vec(),
        from_command,
        agent: None,
        tokens: Default::default(),
        survives_restart: true,
        host_version: Some(host.version().to_string()),
        host_bundled_version: Some(host::bundled_version()),
        records: Vec::new(),
        hibernated: None,
        started_by: p.started_by,
        run: p.run,
        task: p.task,
        report: None,
        verify: None,
        dispatch: None,
        agent_source: None,
        hook_agent: None,
        status_history: Vec::new(),
        memory_bytes: None,
        memory_kind: None,
        cpu_percent: None,
        listening_ports: None,
        from_history: false,
        account: None,
        sandbox: wrapped
            .filter(|w| w.profile != sandbox::Profile::None)
            .map(|w| w.profile.name().to_owned()),
        paused: None,
    };
    inner.terminals.push(TerminalEntry {
        info: info.clone(),
        host: Some(host),
        hostless: None,
        stream,
        agent_seq: None,
        agent_persisted: None,
        osc: None,
        hook_agent: None,
        records: records::Records::default(),
        tokens: Default::default(),
        sandboxed: wrapped.is_some(),
        access: access.cloned(),
        boxed_by: wrapped.and_then(|w| w.boxed_by.clone()),
        resuming: false,
        last_input_ms: None,
        last_typed_ms: None,
        question_reported_ms: None,
        last_agent: None,
        held: None,
    });
    shared.publish(Event::TerminalCreated {
        terminal: info.clone(),
    });
    resources::start(shared);
    Ok((inner, info))
}
