//! Trust in the agent scripts of a repository (ADR 0019 "Storage and trust"): a project script may
//! run from a host only while the SHA-256 of its content equals the hash stored for it in
//! `trustedScripts` of the user `config.json`, which maps the repository root to the path of the
//! script relative to it to the hash.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::settings::{config_path, save_with, set_key_text, top_value};
use crate::trust::sha256_hex;

/// Repository root to relative script path (`/` separated) to trusted hash.
pub type TrustedScripts = BTreeMap<String, BTreeMap<String, String>>;

/// What the store says about one script file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum ScriptTrust {
    /// The stored hash is the hash of the content.
    Trusted,
    /// No hash is stored for the file.
    Untrusted,
    /// Another hash is stored: the file changed since the user trusted it.
    Changed,
}

/// The value of `trustedScripts`; anything that is not an object of objects of non-empty strings is
/// skipped, so a broken entry trusts nothing.
pub fn parse_trusted_scripts(value: &Value) -> TrustedScripts {
    let mut out = TrustedScripts::new();
    for (root, files) in value.as_object().into_iter().flatten() {
        for (path, hash) in files.as_object().into_iter().flatten() {
            if let Some(hash) = hash.as_str().filter(|h| !h.is_empty()) {
                out.entry(root.clone())
                    .or_default()
                    .insert(path.clone(), hash.to_owned());
            }
        }
    }
    out
}

/// The `trustedScripts` of the config file under `home`; a missing or unreadable file or value
/// gives none. Only that value is read, so comments elsewhere in the file do not matter.
pub fn trusted_scripts(home: &Path) -> TrustedScripts {
    let Ok(text) = std::fs::read_to_string(config_path(home)) else {
        return TrustedScripts::new();
    };
    match top_value(&text, "trustedScripts") {
        Ok(Some(value)) => parse_trusted_scripts(&value),
        _ => TrustedScripts::new(),
    }
}

/// Returns the config `text` with the hash of `relative` in `root` set to `hash`, or removed with
/// `None`; only `trustedScripts` changes. A value that cannot be read is an error, so a write never
/// drops entries it did not understand.
fn set_script_trust_text(
    text: &str,
    root: &str,
    relative: &str,
    hash: Option<&str>,
) -> Result<String, String> {
    let unreadable =
        || "trustedScripts in config.json is not an object; it was not changed".to_owned();
    let mut store = match top_value(text, "trustedScripts")? {
        None => Map::new(),
        Some(Value::Object(map)) => map,
        Some(_) => return Err(unreadable()),
    };
    match hash {
        Some(hash) => {
            let files = store
                .entry(root.to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            let files = files.as_object_mut().ok_or_else(unreadable)?;
            files.insert(relative.to_owned(), Value::String(hash.to_owned()));
        }
        None => {
            let Some(files) = store.get_mut(root).and_then(Value::as_object_mut) else {
                return Ok(text.to_owned());
            };
            if files.remove(relative).is_none() {
                return Ok(text.to_owned());
            }
            if files.is_empty() {
                store.remove(root);
            }
        }
    }
    set_key_text(text, "trustedScripts", &Value::Object(store).to_string())
}

/// Trusts the content `bytes` of the script at `relative` in the repository `root`.
pub fn trust_script(home: &Path, root: &str, relative: &str, bytes: &[u8]) -> Result<(), String> {
    let hash = sha256_hex(bytes);
    save_with(home, |text| {
        set_script_trust_text(text, root, relative, Some(&hash))
    })
}

/// Drops the trust of a script; without an entry (or a config file) nothing is written.
pub fn forget_script(home: &Path, root: &str, relative: &str) -> Result<(), String> {
    let stored = trusted_scripts(home);
    if !stored.get(root).is_some_and(|f| f.contains_key(relative)) {
        return Ok(());
    }
    save_with(home, |text| {
        set_script_trust_text(text, root, relative, None)
    })
}

/// The trust of the script at `relative` in the repository `root` whose content is `content`.
pub fn script_trust(
    store: &TrustedScripts,
    root: &str,
    relative: &str,
    content: &[u8],
) -> ScriptTrust {
    match store.get(root).and_then(|files| files.get(relative)) {
        None => ScriptTrust::Untrusted,
        Some(stored) if *stored == sha256_hex(content) => ScriptTrust::Trusted,
        Some(_) => ScriptTrust::Changed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const ROOT: &str = "/work/app";
    const FILE: &str = ".agents/scripts/a.md";
    /// SHA-256 of `abc`.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    #[test]
    fn the_stored_hash_trusts_only_that_content() {
        let store = parse_trusted_scripts(&json!({ ROOT: { FILE: ABC } }));
        assert_eq!(
            script_trust(&store, ROOT, FILE, b"abc"),
            ScriptTrust::Trusted
        );
        assert_eq!(
            script_trust(&store, ROOT, FILE, b"abd"),
            ScriptTrust::Changed
        );
    }

    #[test]
    fn another_file_or_another_root_is_untrusted() {
        let store = parse_trusted_scripts(&json!({ ROOT: { FILE: ABC } }));
        let other = ".agents/scripts/b.md";
        assert_eq!(
            script_trust(&store, ROOT, other, b"abc"),
            ScriptTrust::Untrusted
        );
        assert_eq!(
            script_trust(&store, "/work/other", FILE, b"abc"),
            ScriptTrust::Untrusted
        );
    }

    #[test]
    fn broken_entries_trust_nothing() {
        for value in [
            json!(null),
            json!([ABC]),
            json!({ ROOT: ABC }),
            json!({ ROOT: { FILE: 1 } }),
            json!({ ROOT: { FILE: "" } }),
        ] {
            assert!(parse_trusted_scripts(&value).is_empty(), "{value}");
        }
    }

    #[test]
    fn trusting_and_forgetting_change_only_that_entry() {
        let home = tempfile::tempdir().unwrap();
        forget_script(home.path(), ROOT, FILE).unwrap();
        let path = config_path(home.path());
        assert!(!path.exists(), "nothing to forget writes nothing");
        trust_script(home.path(), ROOT, FILE, b"abc").unwrap();
        assert_eq!(trusted_scripts(home.path())[ROOT][FILE], ABC);

        let other = ".agents/scripts/b.md";
        let text = format!(
            "{{\n  // mine\n  \"theme\": \"dark\",\n  \"trustedScripts\": {{\"{ROOT}\": {{\"{other}\": \"h\"}}}}\n}}\n"
        );
        std::fs::write(&path, text).unwrap();
        trust_script(home.path(), ROOT, FILE, b"abc").unwrap();
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("// mine") && written.contains("\"theme\": \"dark\""));
        assert_eq!(trusted_scripts(home.path())[ROOT].len(), 2);
        forget_script(home.path(), ROOT, FILE).unwrap();
        assert_eq!(trusted_scripts(home.path())[ROOT].len(), 1);
        forget_script(home.path(), ROOT, other).unwrap();
        assert!(trusted_scripts(home.path()).is_empty());
    }

    #[test]
    fn a_store_that_is_not_an_object_is_not_overwritten() {
        let home = tempfile::tempdir().unwrap();
        let path = config_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for text in [
            r#"{"trustedScripts": [1]}"#.to_owned(),
            format!(r#"{{"trustedScripts": {{"{ROOT}": "x"}}}}"#),
        ] {
            std::fs::write(&path, &text).unwrap();
            assert!(trust_script(home.path(), ROOT, FILE, b"abc").is_err());
            assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
        }
    }

    #[test]
    fn the_store_is_read_from_the_user_config_with_comments() {
        let home = tempfile::tempdir().unwrap();
        assert!(trusted_scripts(home.path()).is_empty(), "no file");
        let path = config_path(home.path());
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = format!(
            "{{\n  // mine\n  \"theme\": \"dark\",\n  \"trustedScripts\": {{\"{ROOT}\": {{\"{FILE}\": \"{ABC}\"}}}}\n}}\n"
        );
        std::fs::write(&path, &text).unwrap();
        assert_eq!(trusted_scripts(home.path())[ROOT][FILE], ABC);
        std::fs::write(&path, "not json").unwrap();
        assert!(trusted_scripts(home.path()).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
    }
}
