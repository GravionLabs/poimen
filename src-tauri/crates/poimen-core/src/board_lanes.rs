//! The start lane of the space board (#1605, ADR 0028): the lane a space made for a started task
//! begins in. Lanes are user configuration (`spaces.board.lanes[]`); the server does not know them.

use std::path::Path;

use serde_json::Value;

use crate::settings::config_path;

/// The id of the default start lane, used when `spaces.board.lanes` is absent.
pub const DEFAULT_START_LANE: &str = "in-progress";

/// The id of the lane flagged `start` in `spaces.board.lanes[]` of a parsed `config.json`; the
/// first flagged one wins. Without the key the default lanes apply (`in-progress`). With a lane
/// list that flags none, or one that is not a list, there is no start lane (`None`) and no status
/// is sent. A lane id is checked by the server's form rule only, so an id of another form is
/// skipped here too.
pub fn start_lane(root: &Value) -> Option<String> {
    match root
        .get("spaces")
        .and_then(|s| s.get("board"))
        .and_then(|b| b.get("lanes"))
    {
        None | Some(Value::Null) => Some(DEFAULT_START_LANE.to_owned()),
        Some(Value::Array(lanes)) => lanes
            .iter()
            .filter(|l| l.get("start").and_then(Value::as_bool) == Some(true))
            .filter_map(|l| l.get("id").and_then(Value::as_str))
            .find(|id| poimen_protocol::is_lane_id(id))
            .map(str::to_owned),
        Some(_) => None,
    }
}

/// [`start_lane`] of the `config.json` of `home`. A missing file is the default lanes; an
/// unreadable or invalid one has no start lane, so a started task still creates its space.
pub fn start_lane_of_home(home: Option<&Path>) -> Option<String> {
    let Some(home) = home else {
        return Some(DEFAULT_START_LANE.to_owned());
    };
    match std::fs::read_to_string(config_path(home)) {
        Ok(text) => crate::jsonc::from_str::<Value>(&text)
            .ok()
            .filter(Value::is_object)
            .and_then(|root| start_lane(&root)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(DEFAULT_START_LANE.to_owned()),
        Err(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_default_lanes_start_in_progress() {
        assert_eq!(start_lane(&json!({})).as_deref(), Some("in-progress"));
        assert_eq!(
            start_lane(&json!({"spaces": {"layout": {}}})).as_deref(),
            Some("in-progress")
        );
    }

    #[test]
    fn the_flagged_lane_is_the_start_lane() {
        let root = json!({"spaces": {"board": {"lanes": [
            {"id": "todo", "name": "Todo"},
            {"id": "doing", "name": "Doing", "start": true},
            {"id": "late", "name": "Late", "start": true},
        ]}}});
        assert_eq!(start_lane(&root).as_deref(), Some("doing"));
    }

    #[test]
    fn lanes_without_a_flag_have_no_start_lane() {
        let root = json!({"spaces": {"board": {"lanes": [{"id": "in-progress"}]}}});
        assert_eq!(start_lane(&root), None);
        assert_eq!(
            start_lane(&json!({"spaces": {"board": {"lanes": []}}})),
            None
        );
        assert_eq!(
            start_lane(&json!({"spaces": {"board": {"lanes": 3}}})),
            None
        );
    }

    #[test]
    fn an_id_the_server_would_refuse_is_not_sent() {
        let root = json!({"spaces": {"board": {"lanes": [{"id": "Bad Id", "start": true}]}}});
        assert_eq!(start_lane(&root), None);
    }

    #[test]
    fn the_config_of_a_home_is_read() {
        let dir = crate::test_dir::TestDir::new("board-lanes");
        assert_eq!(
            start_lane_of_home(Some(&*dir)).as_deref(),
            Some("in-progress")
        );
        let path = config_path(&dir);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(
            &path,
            r#"{"spaces":{"board":{"lanes":[{"id":"a","start":true}]}}}"#,
        )
        .unwrap();
        assert_eq!(start_lane_of_home(Some(&*dir)).as_deref(), Some("a"));
        std::fs::write(&path, "not json").unwrap();
        assert_eq!(start_lane_of_home(Some(&*dir)), None);
    }
}
