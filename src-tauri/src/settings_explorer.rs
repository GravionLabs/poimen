//! The `explorer` settings; the loader is `settings::resolve`.

use serde_json::Value;

use super::{Settings, is_root_path};

/// `explorer.roots` (non-empty list of absolute or `~` paths) and `explorer.showHidden`; invalid
/// entries warn and keep the default.
pub(super) fn resolve_explorer(value: &Value, s: &mut Settings) {
    let Some(obj) = value.as_object() else {
        s.warnings.push("explorer must be an object".into());
        return;
    };
    match obj.get("roots") {
        None => {}
        Some(Value::Array(items)) => {
            let roots: Option<Vec<String>> = items
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::trim)
                        .filter(|p| is_root_path(p))
                        .map(str::to_owned)
                })
                .collect();
            match roots {
                Some(r) if !r.is_empty() => s.explorer_roots = r,
                _ => s.warnings.push(
                    "explorer.roots must be a non-empty list of absolute paths (or ~); using the home directory"
                        .into(),
                ),
            }
        }
        Some(_) => s
            .warnings
            .push("explorer.roots must be a list; using the home directory".into()),
    }
    match obj.get("showHidden") {
        None => {}
        Some(Value::Bool(b)) => s.explorer_show_hidden = *b,
        Some(_) => s
            .warnings
            .push("explorer.showHidden must be true or false".into()),
    }
}

#[cfg(test)]
mod tests {
    use crate::settings::resolve;

    fn rows(json: &str) -> crate::settings::Settings {
        resolve(Some(json), || None)
    }

    #[test]
    fn explorer_settings_invalid_warn_and_keep_defaults() {
        for json in [
            r#"{"explorer":{"roots":[]}}"#,
            r#"{"explorer":{"roots":["relative"]}}"#,
            r#"{"explorer":{"roots":"/srv"}}"#,
            r#"{"explorer":"x"}"#,
        ] {
            let s = rows(json);
            assert_eq!(s.explorer_roots, ["~"], "{json}");
            assert_eq!(s.warnings.len(), 1, "{json}");
        }
        assert_eq!(rows(r#"{"explorer":{"showHidden":1}}"#).warnings.len(), 1);
    }
}
