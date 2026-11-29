//! Trust in the agent scripts of a repository (ADR 0019 "Storage and trust"): a project script may
//! run from a host only while the SHA-256 of its content equals the hash stored for it in
//! `trustedScripts` of the user `config.json`, which maps the repository root to the path of the
//! script relative to it to the hash. This module only reads the store.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::Value;

use crate::settings::{config_path, top_value};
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
