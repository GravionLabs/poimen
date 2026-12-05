//! `spaces` of the user config: the default layout, and the lanes of the space board
//! (`spaces.board.lanes[]`, #1603, ADR 0028).

use poimen_protocol::is_lane_id;
use serde::Serialize;
use serde_json::Value;

use super::Settings;

/// Which pull request state a lane suggests; the board offers "Move to <lane>?" and never moves
/// a space by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Suggest {
    #[serde(rename = "pr_open")]
    Open,
    #[serde(rename = "pr_draft")]
    Draft,
    #[serde(rename = "pr_merged")]
    Merged,
}

/// One lane of the board, in the order shown.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct BoardLane {
    /// A slug (`[a-z0-9-]`, 1 to 32 characters); it never changes when the lane is renamed.
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    pub suggest: Option<Suggest>,
    /// The lane that a started task goes to (the task picker, ADR 0028).
    pub start: bool,
}

/// `todo`, `in-progress`, `in-review` and `done`; the first one is the default lane.
pub fn default_lanes() -> Vec<BoardLane> {
    [
        ("todo", "Todo", false),
        ("in-progress", "In progress", true),
        ("in-review", "In review", false),
        ("done", "Done", false),
    ]
    .map(|(id, name, start)| BoardLane {
        id: id.into(),
        name: name.into(),
        color: None,
        suggest: None,
        start,
    })
    .into()
}

/// `spaces.layout` and `spaces.board.lanes`; an invalid value warns and keeps the default.
pub(super) fn resolve_spaces(value: &Value, s: &mut Settings) {
    let Some(obj) = value.as_object() else {
        s.warnings.push("spaces must be an object".into());
        return;
    };
    if let Some(layout) = obj.get("layout") {
        match crate::layout::parse_layout_value(layout) {
            Ok(l) => s.spaces_layout = Some(l),
            Err(e) => s
                .warnings
                .push(format!("spaces.layout: {e}; using the default layout")),
        }
    }
    if let Some(lanes) = obj.get("board").and_then(|b| b.get("lanes"))
        && let Some(lanes) = parse_lanes(lanes, &mut s.warnings)
    {
        s.board_lanes = lanes;
    }
}

/// The lanes of the list; an invalid entry warns and is left out. `None` (so: the defaults) when
/// the value is not a list or no entry is valid, because at least one lane must remain.
fn parse_lanes(value: &Value, warnings: &mut Vec<String>) -> Option<Vec<BoardLane>> {
    let at = "spaces.board.lanes";
    let Some(entries) = value.as_array() else {
        warnings.push(format!("{at} must be a list; using the default lanes"));
        return None;
    };
    let mut out: Vec<BoardLane> = Vec::new();
    for (i, entry) in entries.iter().enumerate() {
        let text = |key: &str| entry.get(key).and_then(Value::as_str).map(str::trim);
        let Some(id) = text("id").filter(|id| is_lane_id(id)) else {
            warnings.push(format!(
                "{at}[{i}]: id must be 1 to 32 of a-z, 0-9 and -; ignored"
            ));
            continue;
        };
        if out.iter().any(|l| l.id == id) {
            warnings.push(format!("{at}[{i}]: the id {id:?} is already used; ignored"));
            continue;
        }
        let suggest = match text("suggest") {
            None => None,
            Some("pr_open") => Some(Suggest::Open),
            Some("pr_draft") => Some(Suggest::Draft),
            Some("pr_merged") => Some(Suggest::Merged),
            Some(other) => {
                warnings.push(format!(
                    "{at}[{i}]: suggest {other:?} must be pr_open, pr_draft or pr_merged; ignored"
                ));
                None
            }
        };
        out.push(BoardLane {
            id: id.to_owned(),
            name: text("name")
                .filter(|n| !n.is_empty())
                .unwrap_or(id)
                .to_owned(),
            color: text("color").filter(|c| !c.is_empty()).map(str::to_owned),
            suggest,
            start: entry.get("start").and_then(Value::as_bool).unwrap_or(false),
        });
    }
    if out.is_empty() {
        warnings.push(format!("{at} has no valid lane; using the default lanes"));
        return None;
    }
    Some(out)
}

/// Returns `text` with `spaces.board.lanes` replaced by `lanes` after validating it like the
/// loader: a list of at least one lane, each with a valid and unused id (no warning). Other keys,
/// `spaces.layout` and comments stay.
pub fn set_lanes_text(text: &str, lanes: &Value) -> Result<String, String> {
    let mut warnings = Vec::new();
    let parsed = parse_lanes(lanes, &mut warnings);
    let count = lanes.as_array().map_or(0, Vec::len);
    if warnings.is_empty() && parsed.as_ref().map_or(0, Vec::len) != count {
        warnings.push("a lane was not accepted".into());
    }
    if !warnings.is_empty() {
        return Err(warnings.join("; "));
    }
    poimen_core::settings::set_path_text(text, &["spaces", "board", "lanes"], &lanes.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn lanes(config: Value) -> (Vec<BoardLane>, Vec<String>) {
        let s = crate::settings::resolve(Some(&config.to_string()), || None);
        (s.board_lanes, s.warnings)
    }

    #[test]
    fn the_default_lanes_apply_without_the_key() {
        let (lanes, warnings) = lanes(json!({}));
        let ids: Vec<_> = lanes.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["todo", "in-progress", "in-review", "done"]);
        assert!(lanes[1].start && warnings.is_empty());
    }

    #[test]
    fn configured_lanes_replace_the_defaults() {
        let (lanes, warnings) = lanes(json!({"spaces": {"board": {"lanes": [
            {"id": "next", "name": "Next up", "color": "#336699"},
            {"id": "review", "suggest": "pr_open"},
        ]}}}));
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(lanes.len(), 2);
        assert_eq!(lanes[0].name, "Next up");
        assert_eq!(lanes[0].color.as_deref(), Some("#336699"));
        assert_eq!(
            (lanes[1].name.as_str(), lanes[1].suggest),
            ("review", Some(Suggest::Open))
        );
    }

    #[test]
    fn invalid_entries_warn_and_no_valid_lane_keeps_the_defaults() {
        let (lanes, warnings) = lanes(json!({"spaces": {"board": {"lanes": [
            {"id": "Bad Id"}, {"id": "a"}, {"id": "a"}, {"id": "b", "suggest": "x"},
        ]}}}));
        let ids: Vec<_> = lanes.iter().map(|l| l.id.as_str()).collect();
        assert_eq!(ids, ["a", "b"]);
        assert_eq!(warnings.len(), 3);

        let (lanes, warnings) = self::lanes(json!({"spaces": {"board": {"lanes": []}}}));
        assert_eq!(lanes, default_lanes());
        assert_eq!(warnings.len(), 1);
    }
    #[test]
    fn a_written_list_keeps_the_other_keys_and_reads_back() {
        let text = "{\n  // mine\n  \"spaces\": { \"layout\": { \"panes\": [{ \"name\": \"main\" }] } },\n  \"theme\": \"dark\"\n}";
        let lanes = json!([
            {"id": "next", "name": "Next", "color": "#336699", "start": true},
            {"id": "done", "name": "Done", "suggest": "pr_merged"},
        ]);
        let out = set_lanes_text(text, &lanes).unwrap();
        assert!(out.contains("// mine") && out.contains("\"theme\"") && out.contains("layout"));
        let (read, warnings) = self::lanes(serde_json::from_str(&strip(&out)).unwrap());
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(read.len(), 2);
        assert!(read[0].start && read[0].color.as_deref() == Some("#336699"));
        assert_eq!(read[1].suggest, Some(Suggest::Merged));
    }

    fn strip(text: &str) -> String {
        text.lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect()
    }

    #[test]
    fn a_list_the_loader_would_not_take_is_refused() {
        for bad in [
            json!([]),
            json!("x"),
            json!([{"id": "Bad Id", "name": "x"}]),
            json!([{"id": "a"}, {"id": "a"}]),
            json!([{"id": "a", "suggest": "x"}]),
        ] {
            assert!(set_lanes_text("{}", &bad).is_err(), "{bad}");
        }
    }
}
