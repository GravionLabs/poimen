//! Opening the command palette, and input while it is open: the palette takes every key, but a
//! detach must not wait for what the palette waits for (#1355). What was started is remembered.

use std::sync::mpsc::Sender;

use crossterm::event::Event as InputEvent;
use poimen_client::Client;

use super::input::{Modes, Routed, Router};
use super::recent::{self, Used};
use super::{App, Msg, Outcome, actions, focused_space, home_path, palette, run_command};

pub(super) fn open(app: &mut App) {
    let space = focused_space(app);
    let home = home_path(app);
    let ctx = palette::Context {
        space: space.is_some(),
        terminal: app.selected.is_some(),
        project: space
            .as_ref()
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

/// Runs `command` and remembers the picked entry, unless it still waits for the user or for the
/// background: a cancelled dialog leaves nothing behind.
fn run(app: &mut App, client: &Client, tx: &Sender<Msg>, command: palette::Command) {
    let picked = app.command_palette.as_ref().and_then(|p| {
        let cwd = focused_space(app).map(|(_, cwd, _)| cwd);
        Some((p.used()?, cwd, p.keys()))
    });
    let loading = command == palette::Command::LoadIssues;
    run_command(app, client, tx, command);
    let waiting = app.command_palette.as_ref().is_some_and(|p| p.is_waiting());
    if let (Some((used, cwd, keys)), Some(home)) = (picked, home_path(app))
        && !loading
        && !waiting
    {
        recent::record(&home, used, cwd.as_deref().map(|c| (c, keys.as_slice())));
    }
}

/// A task start ended in the background: it counts as used unless it now asks for trust.
pub(super) fn task_result(
    app: &App,
    result: &Result<(actions::Prepared, actions::Started), String>,
) {
    if matches!(result, Ok((_, actions::Started::Trust(_)))) {
        return;
    }
    if let Some(home) = home_path(app) {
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
                Some(palette::Out::Run(command)) => run(app, client, tx, command),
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
