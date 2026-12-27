//! Opening the command palette, and input while it is open: the palette takes every key, but a
//! detach must not wait for what the palette waits for (#1355). What was started is remembered.

use std::sync::mpsc::Sender;
use std::time::Duration;

use crossterm::event::Event as InputEvent;
use poimen_client::Client;
use poimen_client::agent::PromptResult;

use super::input::{Modes, Routed, Router};
use super::recent::{self, Used};
use super::{App, Msg, Outcome, actions, finish, focused_space, home_path, palette, run_command};

pub(super) fn open(app: &mut App) {
    let space = focused_space(app);
    let home = home_path(app);
    let ctx = palette::Context {
        space: space.is_some(),
        terminal: app.selected.is_some(),
        machine: app.machine,
        // The directory of a space of a machine is not on this disk: a file found at the same
        // path here would type its commands into a terminal there.
        project: space
            .as_ref()
            .filter(|_| !app.machine)
            .map(|(_, cwd, _)| actions::project_entries(cwd, home.as_deref()))
            .unwrap_or_default(),
    };
    let (cwd, name) = space.map(|(_, cwd, name)| (cwd, name)).unwrap_or_default();
    let recent = home.as_deref().map(recent::load).unwrap_or_default();
    let palette = palette::Palette::open(
        &ctx,
        home.as_deref(),
        (&cwd, &name),
        app.selected_name().unwrap_or_default(),
    );
    app.command_palette = Some(palette.with_recent(recent.into_iter().map(|u| u.key).collect()));
}

/// Remembers the entry picked from the open palette: its command was started.
pub(super) fn remember(app: &App) {
    let picked = app.command_palette.as_ref();
    let picked = picked.and_then(|p| Some((p.used()?, p.space_cwd(), p.keys())));
    if let (Some((used, cwd, keys)), Some(home)) = (picked, home_path(app)) {
        // On a machine no project entry is offered, so `keys` says nothing about which of them
        // the local project at the same path still lists.
        let here = (!app.machine && !cwd.is_empty()).then_some((cwd, keys.as_slice()));
        recent::record(&home, used, here);
    }
}

/// [`finish`] for a command that was started; a failed or declined one calls `finish` alone.
pub(super) fn started(app: &mut App, text: impl Into<String>) {
    remember(app);
    finish(app, text);
}

/// Types an `agent` command into the agent of terminal `id`; it counts as used once sent.
pub(super) fn send_to_agent(app: &mut App, client: &Client, id: &str, command: &str) {
    let result = client.prompt_agent(id, command, Duration::from_millis(1500));
    if let Ok(PromptResult::Started(_) | PromptResult::Stalled) = result {
        remember(app);
    }
    let note = match result {
        Ok(PromptResult::Started(_)) => format!("sent {command}"),
        Ok(PromptResult::Stalled) => format!("sent {command}; the agent has not reacted yet"),
        Ok(PromptResult::Blocked) => "the agent waits for you; nothing was sent".into(),
        Ok(PromptResult::Working) => "the agent is working; nothing was sent".into(),
        Ok(PromptResult::NoAgent) => "no agent in the focused terminal; nothing was sent".into(),
        Err(e) => format!("cannot send to the agent: {e}"),
    };
    finish(app, note);
}

/// A task start ended in the background: it counts as used when the task started, also after
/// the palette was closed meanwhile.
pub(super) fn task_result(
    app: &App,
    result: &Result<(actions::Prepared, actions::Started), String>,
) {
    if let (Ok((_, actions::Started::Done { .. })), Some(home)) = (result, home_path(app)) {
        let used = Used {
            key: palette::Action::StartTask.key(),
            dir: None,
        };
        recent::record(&home, used, None);
    }
}

/// Hands `ev` to the open palette. While it is busy (reading the issues, starting a task) it has
/// nothing to answer, so the detach keys end the TUI; a prefix pressed then stays good when the
/// result changes the palette before the next key.
pub(super) fn on_input(
    app: &mut App,
    router: &mut Router,
    client: &Client,
    tx: &Sender<Msg>,
    ev: &InputEvent,
) -> Option<Outcome> {
    let busy = app.command_palette.as_ref().is_some_and(|p| p.is_busy());
    if busy || router.pending() {
        let routed = router.route(ev, Modes::default());
        app.prefix_pending = router.pending();
        if matches!(routed, Some(Routed::Detach)) {
            return Some(Outcome::Detached);
        }
    }
    match ev {
        InputEvent::Key(key) => {
            let out = app.command_palette.as_mut().and_then(|p| p.key(key));
            match out {
                Some(palette::Out::Close) => app.command_palette = None,
                Some(palette::Out::Run(command)) => run_command(app, client, tx, command),
                None => {}
            }
        }
        InputEvent::Paste(text) => {
            if let Some(p) = app.command_palette.as_mut() {
                p.paste(text);
            }
        }
        _ => {}
    }
    None
}
