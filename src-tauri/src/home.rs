//! The home directory of the user as state of the app: read once in `run` and passed on to the
//! code that needs it, so a test can give a directory of its own, or none.

use std::path::{Path, PathBuf};

use tauri::ipc::{CommandArg, CommandItem, InvokeError};
use tauri::{Runtime, State};

/// The home directory, or the fact that there is none. A command takes it by value: Tauri fills
/// it from the managed state.
#[derive(Clone, Debug)]
pub(crate) struct Home(Option<PathBuf>);

impl Home {
    pub(crate) fn new(dir: Option<PathBuf>) -> Self {
        Self(dir)
    }

    /// The directory, for what goes on without one.
    pub(crate) fn dir(&self) -> Option<&Path> {
        self.0.as_deref()
    }

    /// The directory, for what cannot go on without one.
    pub(crate) fn path(&self) -> Result<&Path, String> {
        self.dir()
            .ok_or_else(|| "the home directory is not known (HOME or USERPROFILE)".into())
    }
}

impl<'de, R: Runtime> CommandArg<'de, R> for Home {
    fn from_command(command: CommandItem<'de, R>) -> Result<Self, InvokeError> {
        State::<Home>::from_command(command).map(|home| home.inner().clone())
    }
}
