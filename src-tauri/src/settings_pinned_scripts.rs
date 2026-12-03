//! `pinnedScripts` of the user config (#1317): per repository root, the names of the agent scripts
//! the user pinned as buttons in the space toolbar, in order. Never stored in the repository.

use std::collections::BTreeMap;

use serde_json::Value;

/// Resolves the value of the `pinnedScripts` key; an invalid entry warns and is skipped, and a
/// name that repeats is kept once.
pub fn resolve(value: &Value, warnings: &mut Vec<String>) -> BTreeMap<String, Vec<String>> {
    let Some(entries) = value.as_object() else {
        warnings.push("pinnedScripts must be an object".into());
        return BTreeMap::new();
    };
    let mut out = BTreeMap::new();
    for (root, names) in entries {
        let Some(names) = names.as_array() else {
            warnings.push(format!(
                "pinnedScripts[{root:?}] must be a list of names; ignored"
            ));
            continue;
        };
        let mut list: Vec<String> = Vec::new();
        for name in names {
            match name.as_str().filter(|n| !n.trim().is_empty()) {
                Some(n) if list.iter().any(|l| l == n) => {}
                Some(n) => list.push(n.to_owned()),
                None => warnings.push(format!(
                    "pinnedScripts[{root:?}]: every name must be a non-empty string; ignored"
                )),
            }
        }
        if !list.is_empty() {
            out.insert(root.clone(), list);
        }
    }
    out
}

/// Returns `text` with `pinnedScripts` replaced by `pinned` after validating it like the loader
/// does (any warning rejects the write); other keys and comments stay.
pub fn set_text(text: &str, pinned: &Value) -> Result<String, String> {
    let mut warnings = Vec::new();
    resolve(pinned, &mut warnings);
    if !warnings.is_empty() {
        return Err(warnings.join("; "));
    }
    poimen_core::settings::set_key_text(text, "pinnedScripts", &pinned.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::resolve as load;

    fn settings(json: &str) -> crate::settings::Settings {
        load(Some(json), || None)
    }

    #[test]
    fn pins_load_in_order_and_the_default_is_empty() {
        assert!(settings("{}").pinned_scripts.is_empty());
        let s = settings(r#"{"pinnedScripts":{"/r":["b","a","b"]}}"#);
        assert_eq!(s.pinned_scripts["/r"], ["b", "a"]);
        assert!(s.warnings.is_empty(), "{:?}", s.warnings);
    }

    #[test]
    fn invalid_entries_warn_and_are_skipped() {
        assert_eq!(settings(r#"{"pinnedScripts":[]}"#).warnings.len(), 1);
        let s = settings(r#"{"pinnedScripts":{"/a":"x","/b":["ok",3,""],"/c":[]}}"#);
        assert_eq!(s.pinned_scripts.keys().collect::<Vec<_>>(), ["/b"]);
        assert_eq!(s.pinned_scripts["/b"], ["ok"]);
        assert_eq!(s.warnings.len(), 3, "{:?}", s.warnings);
    }

    #[test]
    fn set_text_writes_only_the_key_and_refuses_invalid() {
        let value = serde_json::json!({"C:\\src\\r": ["a", "b"]});
        let text = "{\n  // keep\n  \"theme\": \"dark\"\n}\n";
        let out = set_text(text, &value).unwrap();
        assert!(out.contains("// keep"), "{out}");
        let back = settings(&out.replace("// keep", ""));
        assert_eq!(back.theme, "dark");
        assert_eq!(back.pinned_scripts["C:\\src\\r"], ["a", "b"]);
        assert!(set_text("{}", &serde_json::json!({"/r": "a"})).is_err());
    }
}
