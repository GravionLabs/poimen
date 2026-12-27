//! Builds a layout into a space: a new one ([`open_space`], [`fill_space`]) or an existing one
//! ([`build_tabs`]). The lock is free while each pane's host starts, so clients see the space grow
//! pane by pane and may close what is there already.

use std::sync::Arc;

use poimen_protocol::{
    self as proto, Event, Space, SpaceCreated, TabPlace, Terminal, TerminalCreate,
};

use crate::pty::PtyWriter;
use crate::space_ops::push_space;
use crate::tab_ops::{drop_terminal, publish_all};
use crate::tabs::{Failure, Layout};
use crate::typing::{self, Kind, Typing};
use crate::{Inner, Shared, create, held, host, lock, not_found, start_terminal};

/// What [`build_tabs`] built.
pub(crate) struct Built {
    tab_ids: Vec<String>,
    pub(crate) warnings: Vec<String>,
    pub(crate) setup_started: bool,
    pub(crate) typing: Vec<Typing>,
}

impl Built {
    pub(crate) fn tabs(&self, inner: &Inner) -> Vec<proto::Tab> {
        self.tab_ids
            .iter()
            .filter_map(|id| inner.layout.tab(id).ok().cloned())
            .collect()
    }
}

/// Creates the space of `build`, still without a pane; [`fill_space`] builds them.
pub(crate) fn open_space(shared: &Arc<Shared>, name: String, build: &create::Build) -> String {
    let mut inner = lock(&shared.inner);
    let space_id = shared.new_id("s");
    let space = Space {
        id: space_id.clone(),
        name,
        cwd: build.dir.clone(),
        issue: build.issue.clone(),
        repos: build.repos.clone(),
        ..Default::default()
    };
    let space = push_space(shared, &mut inner, space, build.status.as_deref());
    shared.publish(Event::SpaceCreated { space });
    space_id
}

/// Builds the panes of `build` in the space [`open_space`] made. When not even the root pane can
/// be made, the space goes again, unless somebody put a terminal into it meanwhile.
pub(crate) fn fill_space(
    shared: &Arc<Shared>,
    space_id: &str,
    build: create::Build,
) -> Result<(SpaceCreated, Vec<Typing>), Failure> {
    let built = build_tabs(shared, space_id, build);
    let mut inner = lock(&shared.inner);
    let built = match built {
        Ok(built) => built,
        Err(e) => {
            let used = inner.terminals.iter().any(|t| t.info.space_id == *space_id);
            // It may be closed already; that was announced then.
            if !used && inner.layout.remove_space(space_id).is_ok() {
                shared.persist(&inner);
                shared.publish(Event::SpaceClosed {
                    space_id: space_id.to_owned(),
                });
            }
            return Err(e);
        }
    };
    shared.persist(&inner);
    let space = inner.layout.space(space_id)?.clone();
    let tabs = space
        .tabs
        .iter()
        .filter_map(|id| inner.layout.tab(id).ok().cloned())
        .collect();
    Ok((
        SpaceCreated {
            space,
            tabs,
            warnings: built.warnings,
            setup_started: built.setup_started,
        },
        built.typing,
    ))
}

/// A pane that runs in its leaf.
struct Pane {
    terminal: Terminal,
    writer: Option<PtyWriter>,
}

impl Pane {
    /// What to type into it, when it has a command.
    fn typing(self, pane: &str, command: Option<&String>, kind: Kind) -> Option<Typing> {
        Some(Typing {
            pane: pane.to_string(),
            terminal: self.terminal.id,
            writer: self.writer?,
            command: command?.clone(),
            setup: kind == Kind::Setup,
            root: kind == Kind::Root,
        })
    }
}

/// Starts one terminal and puts it into the leaf `place` makes, under one lock. A terminal is
/// never left without a leaf.
fn start_pane(
    shared: &Arc<Shared>,
    p: TerminalCreate,
    ready: impl FnOnce(&Inner) -> Result<(), Failure>,
    place: impl FnOnce(&mut Layout, &Terminal) -> Result<Vec<Event>, Failure>,
) -> Result<Pane, Failure> {
    let (mut inner, terminal) = start_terminal(shared, lock(&shared.inner), p, None, ready)?;
    match place(&mut inner.layout, &terminal) {
        Ok(events) => publish_all(shared, events),
        Err(e) => {
            drop_terminal(shared, &mut inner, &terminal.id);
            return Err(e);
        }
    }
    let writer = inner
        .terminals
        .iter()
        .find(|t| t.info.id == terminal.id)
        .and_then(|t| t.host.as_ref())
        .map(host::Handle::writer);
    Ok(Pane { terminal, writer })
}

/// Builds the panes of `build` into the space `space_id`: the root pane in a new tab at the end of
/// the space, every later pane as a split of its `from`, then the `setup` tab. A pane after the
/// root that cannot be made stops the layout with a warning; the space keeps what was built. `Err`
/// only when the root pane (or its tab) cannot be made; nothing was built then. The caller
/// persists.
pub(crate) fn build_tabs(
    shared: &Arc<Shared>,
    space_id: &str,
    build: create::Build,
) -> Result<Built, Failure> {
    // For the whole layout: a shutdown keeps all of it or ends all of it.
    let _starting = {
        let inner = lock(&shared.inner);
        shared.starting(&inner, space_id)?
    };
    let shell = |name: &str| TerminalCreate {
        space_id: space_id.to_owned(),
        cwd: Some(build.dir.clone()),
        name: Some(name.to_string()).filter(|n| !n.is_empty()),
        env: build.env.clone(),
        ..Default::default()
    };
    let mut warnings = build.warnings;
    let mut typing = Vec::new();
    let mut tab_ids = Vec::new();
    // Every tab of the layout (a parent before its children) as the panes that build it; a space
    // with no layout gets one tab with one terminal. The server has no parent link of a tab yet
    // (ADR 0011), so a child tab is a tab of the space after its parent.
    let places = build
        .layout
        .as_ref()
        .map(|l| l.tab_places())
        .unwrap_or_default();
    let mut tab_panes = build.layout.map(|l| l.tab_plan()).unwrap_or_default();
    if tab_panes.is_empty() {
        tab_panes.push((None, Vec::new()));
    }
    // The tab id each tab of the plan got (the plan lists a parent before its children).
    let mut built_ids: Vec<String> = Vec::new();
    for (index, (parent, panes)) in tab_panes.iter().enumerate() {
        let root_name = panes.first().map(|p| p.name.clone()).unwrap_or_default();
        let root_tab = shared.new_id("tab");
        let started = start_pane(
            shared,
            shell(&root_name),
            |_| Ok(()),
            |layout, root| {
                // A child of a tab closed meanwhile is top level, as when it is closed later.
                let parent = parent
                    .and_then(|p| built_ids.get(p))
                    .filter(|id| layout.tab(id).is_ok())
                    .cloned();
                layout.add_child_tab(
                    space_id,
                    root_tab.clone(),
                    root.name.clone(),
                    &root.id,
                    parent.as_deref(),
                )
            },
        );
        let root = match started {
            Ok(root) => root,
            Err(e) if index == 0 => return Err(e),
            Err((_, e)) => {
                warnings.push(format!(
                    "layout not fully applied: tab \"{root_name}\": {e}"
                ));
                break;
            }
        };
        built_ids.push(root_tab.clone());
        tab_ids.push(root_tab);
        let (name, id) = (root.terminal.name.clone(), root.terminal.id.clone());
        let kind = if index == 0 { Kind::Root } else { Kind::Pane };
        let command = panes.first().and_then(|p| p.command.as_ref());
        typing.extend(root.typing(&name, command, kind));
        let mut ids = vec![(root_name, id)];
        for spec in panes.iter().skip(1) {
            let Some(split) = &spec.split else { continue };
            let Some(from) = ids
                .iter()
                .find(|(n, _)| *n == split.from)
                .map(|(_, id)| id.clone())
            else {
                warnings.push(format!(
                    "layout not fully applied: pane \"{}\": unknown split.from \"{}\"",
                    spec.name, split.from
                ));
                break;
            };
            let started = start_pane(
                shared,
                shell(&spec.name),
                |inner| match inner.layout.tab_of(&from) {
                    Some(_) => Ok(()),
                    None => Err(not_found("leaf of terminal", &from)),
                },
                |layout, terminal| {
                    layout.split(
                        &from,
                        &terminal.id,
                        create::direction(split.direction),
                        split.ratio,
                        shared.new_id("split"),
                    )
                },
            );
            match started {
                Ok(pane) => {
                    ids.push((spec.name.clone(), pane.terminal.id.clone()));
                    typing.extend(pane.typing(&spec.name, spec.command.as_ref(), Kind::Pane));
                }
                Err((_, e)) => {
                    warnings.push(format!(
                        "layout not fully applied: pane \"{}\": {e}",
                        spec.name
                    ));
                    break;
                }
            }
        }
    }
    // The app-only placements, now that every tab of the plan has its id.
    for (index, place) in places.iter().enumerate() {
        let (Some(place), Some(id)) = (place, built_ids.get(index)) else {
            continue;
        };
        let Some(of) = built_ids.get(place.of) else {
            continue;
        };
        let mut inner = lock(&shared.inner);
        let events = inner.layout.set_place(
            id,
            TabPlace {
                direction: create::direction(place.direction),
                of: of.clone(),
                ratio: place.ratio,
            },
        );
        publish_all(shared, events);
    }
    let mut setup_terminal: Option<String> = None;
    if let Some(setup) = &build.setup {
        let label = poimen_core::project::SETUP_LABEL;
        let tab_id = shared.new_id("tab");
        let started = start_pane(
            shared,
            shell(label),
            |_| Ok(()),
            |layout, t| layout.add_tab(space_id, tab_id.clone(), label.to_string(), &t.id),
        );
        match started {
            Ok(pane) => {
                tab_ids.push(tab_id);
                setup_terminal = Some(pane.terminal.id.clone());
                typing.extend(pane.typing(label, Some(setup), Kind::Setup));
            }
            Err((_, e)) => warnings.push(format!("setup not started: {e}")),
        }
    }
    // Held before the caller saves the space, so the file has it from the start.
    if let (true, Some(id)) = (build.setup_wait, &setup_terminal)
        && let Some((terminal, held)) = typing::hold_root(&mut typing, id)
    {
        held::hold(shared, &terminal, held);
    }
    Ok(Built {
        tab_ids,
        warnings,
        setup_started: setup_terminal.is_some(),
        typing,
    })
}
