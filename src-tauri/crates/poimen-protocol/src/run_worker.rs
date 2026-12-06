//! Wire shape of the worker of a `deliver.worker` run row (#1738): the optional `worker` field of
//! `RunEvent` in `Run.events`. Additive: a client that does not know it ignores it, and a row
//! without it is unchanged, so the protocol version stays.

use serde::{Deserialize, Serialize};

/// The worker session a `deliver.worker` event names (`data.deliver`, as `recordWorker` of the
/// deliver skill writes it).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Worker {
    pub name: String,
    pub role: String,
    pub handle: String,
    /// The agent session id, once the skill knows it (skills#1527).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session: Option<String>,
}
