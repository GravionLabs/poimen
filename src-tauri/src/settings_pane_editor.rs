//! `paneEditor.placement` (#1402): where a pane editor tab opens; the loader is
//! `settings::resolve`.

use serde::Serialize;
use serde_json::Value;

/// The editor group of a pane editor tab that opens.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Placement {
    /// The group to the right of the pane's group, split off when there is none.
    #[default]
    Beside,
    /// The group of the pane.
    SameGroup,
}

/// Reads `paneEditor.placement` of the settings `root`; anything else warns and is `beside`.
pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> Placement {
    let Some(value) = root.get("paneEditor") else {
        return Placement::default();
    };
    let Some(object) = value.as_object() else {
        warnings.push("paneEditor must be an object".into());
        return Placement::default();
    };
    match object.get("placement") {
        None => Placement::default(),
        Some(Value::String(v)) if v == "beside" => Placement::Beside,
        Some(Value::String(v)) if v == "same-group" => Placement::SameGroup,
        Some(other) => {
            warnings.push(format!(
                "paneEditor.placement {other} must be \"beside\" or \"same-group\"; using beside"
            ));
            Placement::default()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn read(root: Value) -> (Placement, usize) {
        let mut warnings = Vec::new();
        let placement = from_root(&root, &mut warnings);
        (placement, warnings.len())
    }

    #[test]
    fn the_placement_is_beside_unless_set_to_the_same_group() {
        assert_eq!(read(json!({})), (Placement::Beside, 0));
        assert_eq!(read(json!({ "paneEditor": {} })), (Placement::Beside, 0));
        let same = json!({ "paneEditor": { "placement": "same-group" } });
        assert_eq!(read(same), (Placement::SameGroup, 0));
        let beside = json!({ "paneEditor": { "placement": "beside" } });
        assert_eq!(read(beside), (Placement::Beside, 0));
    }

    #[test]
    fn an_invalid_value_warns_and_keeps_the_default() {
        let bad = json!({ "paneEditor": { "placement": "left" } });
        assert_eq!(read(bad), (Placement::Beside, 1));
        assert_eq!(read(json!({ "paneEditor": 1 })), (Placement::Beside, 1));
    }

    #[test]
    fn it_is_sent_to_the_frontend_in_the_spelling_of_the_file() {
        let sent = serde_json::to_value(Placement::SameGroup).unwrap();
        assert_eq!(sent, json!("same-group"));
    }
}
