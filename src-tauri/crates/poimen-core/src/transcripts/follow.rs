//! Which transcript a session has and how it is followed.

use std::fs::File;
use std::path::Path;

use super::{Tracker, Update, is_safe_session_id, locate_project_dir, projects_root};
use crate::{codex, copilot};

/// Why [`open`] found no transcript to follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpenError {
    /// Not an agent whose transcript can be read (or an unusable session id).
    NoAgent,
    /// The agent reported a session but its transcript file is not there (yet).
    Missing,
    /// The transcript is there but cannot be opened; carries the reason.
    Unreadable(String),
}

/// A followed session of one of the agents, read incrementally with [`Follow::refresh`].
pub enum Follow {
    Claude(Tracker),
    Copilot(copilot::Tracker),
    Codex(codex::Tracker),
}

impl Follow {
    /// What the files gained since the last call; empty when nothing changed.
    pub fn refresh(&mut self) -> Vec<Update> {
        match self {
            Follow::Claude(t) => t.refresh(),
            Follow::Copilot(t) => t.refresh(),
            Follow::Codex(t) => t.refresh(),
        }
    }
}

/// Locates the transcript of the `agent` (`claude`, `copilot` or `codex`) session `session` below
/// `home` (`cwd` is the directory it ran in; Claude Code groups its transcripts by it) and
/// prepares to follow it. This is what a server does for the panes of its machine, with the files of its own
/// home.
pub fn open(home: &Path, agent: &str, session: &str, cwd: &str) -> Result<Follow, OpenError> {
    if !is_safe_session_id(session) {
        return Err(OpenError::NoAgent);
    }
    let (follow, file) = match agent {
        "claude" => {
            if cwd.is_empty() {
                return Err(OpenError::NoAgent);
            }
            let dir =
                locate_project_dir(&projects_root(home), cwd, session).ok_or(OpenError::Missing)?;
            let tracker = Tracker::new(&dir, session).ok_or(OpenError::NoAgent)?;
            (
                Follow::Claude(tracker),
                dir.join(format!("{session}.jsonl")),
            )
        }
        "copilot" => {
            let dir = copilot::locate_session_dir(&copilot::sessions_root(home), session)
                .ok_or(OpenError::Missing)?;
            let file = dir.join(copilot::EVENTS);
            (Follow::Copilot(copilot::Tracker::new(&dir)), file)
        }
        "codex" => {
            let file =
                codex::locate(&codex::sessions_root(home), session).ok_or(OpenError::Missing)?;
            (Follow::Codex(codex::Tracker::new(file.clone())), file)
        }
        _ => return Err(OpenError::NoAgent),
    };
    File::open(&file).map_err(|e| OpenError::Unreadable(format!("{}: {e}", file.display())))?;
    Ok(follow)
}
