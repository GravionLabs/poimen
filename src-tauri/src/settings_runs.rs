//! `runs.needsYouLabels`: the issue labels the Runs view shows as "needs you"; the loader is
//! `settings::resolve`.

use serde_json::Value;

/// The labels that ask for the user when the setting is absent or invalid.
pub fn default_labels() -> Vec<String> {
    ["needs-decision", "interactive", "release-test"]
        .map(String::from)
        .to_vec()
}

/// Reads `runs.needsYouLabels` of the settings `root`: a list of non-empty labels (empty means
/// none); anything else warns and keeps the default.
pub(super) fn from_root(root: &Value, warnings: &mut Vec<String>) -> Vec<String> {
    let Some(value) = root.get("runs") else {
        return default_labels();
    };
    let Some(object) = value.as_object() else {
        warnings.push("runs must be an object".into());
        return default_labels();
    };
    let Some(value) = object.get("needsYouLabels") else {
        return default_labels();
    };
    let labels: Option<Vec<String>> = value.as_array().and_then(|items| {
        items
            .iter()
            .map(|v| v.as_str().map(str::trim).filter(|l| !l.is_empty()))
            .map(|l| l.map(str::to_owned))
            .collect()
    });
    labels.unwrap_or_else(|| {
        warnings.push("runs.needsYouLabels must be a list of labels; using the default".into());
        default_labels()
    })
}

/// Returns `text` with `runs.needsYouLabels` set to `labels` (trimmed, without duplicates and
/// empty entries), touching nothing else.
pub fn set_text(text: &str, labels: &[String]) -> Result<String, String> {
    let mut clean: Vec<&str> = Vec::new();
    for label in labels.iter().map(|l| l.trim()).filter(|l| !l.is_empty()) {
        if !clean.contains(&label) {
            clean.push(label);
        }
    }
    let value = serde_json::to_string(&clean).map_err(|e| e.to_string())?;
    poimen_core::settings::set_path_text(text, &["runs", "needsYouLabels"], &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve;
    use serde_json::json;

    fn read(root: Value) -> (Vec<String>, usize) {
        let mut warnings = Vec::new();
        let labels = from_root(&root, &mut warnings);
        (labels, warnings.len())
    }

    #[test]
    fn the_default_is_the_three_labels_of_the_runs_view() {
        let expected = ["needs-decision", "interactive", "release-test"];
        assert_eq!(read(json!({})), (expected.map(String::from).to_vec(), 0));
        assert_eq!(read(json!({ "runs": {} })).0, expected);
    }

    #[test]
    fn a_list_replaces_the_default_and_an_empty_one_means_none() {
        let set = json!({ "runs": { "needsYouLabels": [" ask ", "review"] } });
        assert_eq!(read(set), (vec!["ask".to_owned(), "review".to_owned()], 0));
        assert_eq!(
            read(json!({ "runs": { "needsYouLabels": [] } })),
            (vec![], 0)
        );
    }

    #[test]
    fn an_invalid_value_warns_and_keeps_the_default() {
        for bad in [
            json!({ "runs": { "needsYouLabels": "ask" } }),
            json!({ "runs": { "needsYouLabels": [1] } }),
            json!({ "runs": { "needsYouLabels": [""] } }),
            json!({ "runs": "x" }),
        ] {
            assert_eq!(read(bad.clone()), (default_labels(), 1), "{bad}");
        }
    }

    #[test]
    fn set_text_writes_only_the_key_and_the_loader_reads_it_back() {
        let out = set_text(
            "{\"theme\": \"dark\"}",
            &["ask".into(), " ask ".into(), "".into(), "review".into()],
        )
        .unwrap();
        let back = resolve(Some(&out), || None);
        assert_eq!(back.theme, "dark");
        assert_eq!(back.needs_you_labels, ["ask", "review"]);
        assert!(set_text("[]", &[]).is_err());
    }
}
