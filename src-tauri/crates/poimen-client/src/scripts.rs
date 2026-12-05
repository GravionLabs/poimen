//! `scripts.list` and `scripts.read` (#1097): the project scripts of a repository of the server's
//! spaces. A server that predates them answers `unknown_method`.

use poimen_protocol::{ScriptListing, ScriptReadResult, ScriptsList, ScriptsRead};
use serde_json::Value;

use crate::{Client, ClientError};

impl Client {
    /// `scripts.list`: the scripts of `.agents/scripts/` of the repository of `root` (a directory
    /// of one of the server's spaces). The server watches the root from then on and publishes
    /// `scripts.changed` when a file there changes.
    pub fn scripts_list(&self, root: &str) -> Result<ScriptListing, ClientError> {
        let params = serde_json::to_value(ScriptsList {
            root: root.to_owned(),
        })
        .unwrap_or(Value::Null);
        self.typed("scripts.list", params, None)
    }

    /// `scripts.read`: one read of the script `path` (`.agents/scripts/<file>.md`) of the
    /// repository of `root`, with the runner of the server's machine.
    pub fn scripts_read(&self, root: &str, path: &str) -> Result<ScriptReadResult, ClientError> {
        let params = serde_json::to_value(ScriptsRead {
            root: root.to_owned(),
            path: path.to_owned(),
        })
        .unwrap_or(Value::Null);
        self.typed("scripts.read", params, None)
    }
}
