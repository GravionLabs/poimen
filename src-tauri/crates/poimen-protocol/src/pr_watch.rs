//! `pr_watch.set` and `pr_watch.list` (#2581, ADR 0040): the watch of a space on its pull request,
//! which the server polls. Additive, no `PROTOCOL_VERSION` step: an older server answers
//! `unknown_method`.

use serde::{Deserialize, Serialize};

/// `pr_watch.set`: with `number` the watch of the space is switched on, without it off.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrWatchSet {
    pub space_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<u64>,
}

/// What `pr_watch.list` and `pr_watch.set` answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrWatchList {
    pub watches: Vec<PrWatchInfo>,
}

/// Why a watch is over. It is not polled any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PrWatchEnd {
    Closed,
    Merged,
    /// The head of the pull request is in another repository than its base, or is gone.
    Fork,
    NotFound,
    /// Not set yet.
    NoNewCommit,
    /// Not set yet.
    PromptLimit,
}

/// The watch of one space.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrWatchInfo {
    pub space_id: String,
    pub host: String,
    /// `owner/name`.
    pub repo: String,
    pub number: u64,
    /// When the watch was switched on, milliseconds since the epoch.
    pub since_ms: u64,
    /// The head commit last read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ended: Option<PrWatchEnd>,
    /// Why the last poll, or the last delivery of a prompt, failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// The terminal of the agent of the space, which gets the prompts; absent when it has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub terminal_id: Option<String>,
    /// How many prompts the watch has sent.
    #[serde(default)]
    pub prompts: u32,
    /// Why a prompt that is due is not typed; absent when none is due.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub waiting: Option<String>,
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_set_without_a_number_switches_off() {
        let off: PrWatchSet = serde_json::from_value(json!({"space_id": "s1"})).unwrap();
        assert_eq!(off.number, None);
        assert_eq!(
            serde_json::to_value(&off).unwrap(),
            json!({"space_id": "s1"})
        );
        let on: PrWatchSet =
            serde_json::from_value(json!({"space_id": "s1", "number": 7})).unwrap();
        assert_eq!(on.number, Some(7));
    }

    #[test]
    fn a_watch_omits_what_is_not_set() {
        let bare = json!({"space_id": "s1", "host": "github.com", "repo": "o/r",
                          "number": 7, "since_ms": 5, "prompts": 0});
        let mut info: PrWatchInfo = serde_json::from_value(bare.clone()).unwrap();
        assert_eq!(serde_json::to_value(&info).unwrap(), bare);
        info.head = Some("abc".into());
        info.ended = Some(PrWatchEnd::NotFound);
        info.error = Some("why".into());
        info.terminal_id = Some("t1".into());
        info.prompts = 2;
        info.waiting = Some("the agent is working".into());
        let full = serde_json::to_value(&info).unwrap();
        assert_eq!(full["head"], "abc");
        assert_eq!(full["ended"], "not_found");
        assert_eq!(full["error"], "why");
        assert_eq!(full["terminal_id"], "t1");
        assert_eq!(full["prompts"], 2);
        assert_eq!(full["waiting"], "the agent is working");
        assert_eq!(serde_json::from_value::<PrWatchInfo>(full).unwrap(), info);
    }

    #[test]
    fn the_list_names_its_watches() {
        let list: PrWatchList = serde_json::from_value(json!({"watches": []})).unwrap();
        assert_eq!(list, PrWatchList::default());
        assert_eq!(serde_json::to_value(&list).unwrap(), json!({"watches": []}));
    }

    #[test]
    fn the_reasons_of_an_end_are_snake_case() {
        use PrWatchEnd::*;
        let all = [Closed, Merged, Fork, NotFound, NoNewCommit, PromptLimit];
        assert_eq!(
            serde_json::to_value(all).unwrap(),
            json!([
                "closed",
                "merged",
                "fork",
                "not_found",
                "no_new_commit",
                "prompt_limit"
            ])
        );
    }
}
