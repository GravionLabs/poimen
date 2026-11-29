//! `repoColors` of the user config (#1433): the color mark the user chose for a repository, keyed
//! by its git common dir. A repository without an entry gets a color derived in the frontend.

use std::collections::BTreeMap;

use serde_json::Value;

/// The palette, as `core/repo-color.ts` names it.
const COLORS: [&str; 6] = ["purple", "teal", "pink", "indigo", "amber", "cyan"];

/// Resolves the value of the `repoColors` key; an invalid entry warns and is skipped.
pub fn resolve(value: &Value, warnings: &mut Vec<String>) -> BTreeMap<String, String> {
    let Some(entries) = value.as_object() else {
        warnings.push("repoColors must be an object".into());
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (repo, color) in entries {
        match color.as_str().filter(|c| COLORS.contains(c)) {
            Some(color) => {
                out.insert(repo.clone(), color.to_owned());
            }
            None => warnings.push(format!(
                "repoColors[{repo:?}] must be one of {}; ignored",
                COLORS.join(", ")
            )),
        }
    }
    out
}

/// Returns `text` with `repoColors` replaced by `colors` after validating it like the loader does
/// (any warning rejects the write); other keys and comments stay.
pub fn set_text(text: &str, colors: &Value) -> Result<String, String> {
    let mut warnings = Vec::new();
    resolve(colors, &mut warnings);
    if !warnings.is_empty() {
        return Err(warnings.join("; "));
    }
    poimen_core::settings::set_key_text(text, "repoColors", &colors.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve as load;

    fn settings(json: &str) -> crate::settings::Settings {
        load(Some(json), || None)
    }

    #[test]
    fn choices_load_and_the_default_is_empty() {
        assert!(settings("{}").repo_colors.is_empty());
        let s = settings(r#"{"repoColors":{"/r/.git":"teal"}}"#);
        assert_eq!(s.repo_colors["/r/.git"], "teal");
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    }

    #[test]
    fn invalid_entries_warn_and_are_skipped() {
        assert_eq!(settings(r#"{"repoColors":[]}"#).warnings.len(), 1);
        let s = settings(r#"{"repoColors":{"/a":"red","/b":3,"/c":"cyan"}}"#);
        assert_eq!(s.repo_colors.keys().collect::<Vec<_>>(), ["/c"]);
        assert_eq!(s.warnings.len(), 2, "{:?}", s.warnings);
    }

    #[test]
    fn set_text_writes_only_the_key_and_refuses_invalid() {
        let value = serde_json::json!({"C:\\src\\r\\.git": "pink"});
        let text = "{\n  // keep\n  \"theme\": \"dark\"\n}\n";
        let out = set_text(text, &value).unwrap();
        assert!(out.contains("// keep"), "{out}");
        let back = settings(&out.replace("// keep", ""));
        assert_eq!(back.theme, "dark");
        assert_eq!(back.repo_colors["C:\\src\\r\\.git"], "pink");
        assert!(set_text("{}", &serde_json::json!({"/r": "red"})).is_err());
    }
}
