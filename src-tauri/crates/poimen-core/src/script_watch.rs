//! A watch of agent script directories (ADR 0019): says when a file of one of them was added,
//! changed or removed. The app follows the scripts of a space with it (`scripts_watch`), and
//! `poimen-server` the scripts of its spaces' repositories (`scripts.changed`, #1097). A directory
//! that does not exist (yet) is followed through its ancestors.

use notify::{EventKind, RecursiveMode, Watcher};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::time::Duration;

/// `path` with its deepest existing ancestor (or itself) resolved, as events carry resolved paths.
pub fn resolved(path: &Path) -> PathBuf {
    for ancestor in path.ancestors() {
        if let Ok(real) = ancestor.canonicalize() {
            return match path.strip_prefix(ancestor) {
                Ok(rest) if !rest.as_os_str().is_empty() => real.join(rest),
                _ => real,
            };
        }
    }
    path.to_owned()
}

/// What to watch for `target`: the directory and its parent when it exists (so that its removal is
/// seen), else its deepest existing ancestor, in which its parents appear.
fn watch_points(target: &Path) -> Vec<PathBuf> {
    if target.is_dir() {
        return [Some(target), target.parent()]
            .into_iter()
            .flatten()
            .map(Path::to_owned)
            .collect();
    }
    let existing = target.ancestors().skip(1).find(|a| a.is_dir());
    existing.map(Path::to_owned).into_iter().collect()
}

/// Whether a change of `path` can change what `target` holds: the directory, a file in it, or one
/// of its ancestors.
fn concerns(path: &Path, target: &Path) -> bool {
    target.starts_with(path) || path.parent() == Some(target)
}

enum Msg {
    Changed,
    Stop,
}

/// A running watch of the script directories; dropping it stops the thread and the watcher.
pub struct Handle {
    stop: Sender<Msg>,
}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = self.stop.send(Msg::Stop);
    }
}

/// Watches what exists of `targets`, dropping the watches of `before`. Returns what is watched.
fn arm(watcher: &mut impl Watcher, targets: &[PathBuf], before: &[PathBuf]) -> Vec<PathBuf> {
    for path in before {
        // Fails for a removed directory, whose watch is gone already.
        let _ = watcher.unwatch(path);
    }
    let mut points: Vec<PathBuf> = targets.iter().flat_map(|t| watch_points(t)).collect();
    points.sort();
    points.dedup();
    points.retain(|p| watcher.watch(p, RecursiveMode::NonRecursive).is_ok());
    points
}

/// Calls `changed` after a file of one of the directories `targets` is added, changed or removed
/// (bursts coalesced). A directory that does not exist (yet) is followed through its ancestors.
pub fn watch(targets: &[PathBuf], changed: impl Fn() + Send + 'static) -> Option<Handle> {
    let targets: Vec<PathBuf> = targets.iter().map(|t| resolved(t)).collect();
    let (tx, rx) = mpsc::channel();
    let notifier = tx.clone();
    let filter = targets.clone();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        // Reading a file is an access event: reacting to it would reload forever.
        if let Ok(event) = event
            && !matches!(event.kind, EventKind::Access(_))
            && event
                .paths
                .iter()
                .any(|p| filter.iter().any(|t| concerns(p, t)))
        {
            let _ = notifier.send(Msg::Changed);
        }
    })
    .ok()?;
    let mut armed = arm(&mut watcher, &targets, &[]);
    std::thread::spawn(move || {
        while let Ok(Msg::Changed) = rx.recv() {
            // A burst of writes becomes one call: wait until the channel is quiet for a moment.
            let mut stopped = false;
            loop {
                match rx.recv_timeout(Duration::from_millis(60)) {
                    Ok(Msg::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                        stopped = true;
                        break;
                    }
                    Ok(Msg::Changed) => {}
                    Err(mpsc::RecvTimeoutError::Timeout) => break,
                }
            }
            if stopped {
                break;
            }
            // Directories may have appeared or gone: watch them before the list is read again.
            armed = arm(&mut watcher, &targets, &armed);
            changed();
        }
    });
    Some(Handle { stop: tx })
}
