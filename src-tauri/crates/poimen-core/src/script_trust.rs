//! Trust in the agent scripts of a repository (ADR 0019 "Storage and trust"): a project script may
//! run from a host only while the SHA-256 of its content equals the hash stored for it in
//! `trustedScripts` of the user `config.json`, which maps the repository root to the path of the
//! script relative to it to the hash. The schedule consent of ADR 0020 "Limits and consent" (#1357)
//! is stored with the hash as `{ "sha256": <hash>, "schedule": true }`; a plain hash string (the
//! form before the consent, and the form of a trust for manual runs only) means no consent.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};

use crate::settings::{config_path, save_with, set_key_text, top_value};
use crate::trust::sha256_hex;

/// What is stored for one trusted script.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrustedScript {
    /// The SHA-256 of the content the user trusted.
    pub sha256: String,
    /// The user consented to its schedule (ADR 0020): it may run without a user action.
    pub schedule: bool,
}

/// Repository root to relative script path (`/` separated) to what the user trusted.
pub type TrustedScripts = BTreeMap<String, BTreeMap<String, TrustedScript>>;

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

/// One entry: a non-empty hash string (no consent), or an object with a non-empty `sha256` whose
/// `schedule` counts only as `true`.
fn parse_entry(value: &Value) -> Option<TrustedScript> {
    let (hash, schedule) = match value {
        Value::String(hash) => (hash.as_str(), false),
        Value::Object(entry) => (
            entry.get("sha256")?.as_str()?,
            entry.get("schedule") == Some(&Value::Bool(true)),
        ),
        _ => return None,
    };
    (!hash.is_empty()).then(|| TrustedScript {
        sha256: hash.to_owned(),
        schedule,
    })
}

/// The value of `trustedScripts`; anything that is not an object of objects of entries is
/// skipped, so a broken entry trusts nothing.
pub fn parse_trusted_scripts(value: &Value) -> TrustedScripts {
    let mut out = TrustedScripts::new();
    for (root, files) in value.as_object().into_iter().flatten() {
        for (path, entry) in files.as_object().into_iter().flatten() {
            if let Some(entry) = parse_entry(entry) {
                out.entry(root.clone())
                    .or_default()
                    .insert(path.clone(), entry);
            }
        }
    }
    out
}

/// The stored form of `entry`: the plain hash without a consent, so that an older app still reads
/// a trust for manual runs.
fn entry_value(entry: &TrustedScript) -> Value {
    if entry.schedule {
        serde_json::json!({ "sha256": entry.sha256, "schedule": true })
    } else {
        Value::String(entry.sha256.clone())
    }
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

/// Returns the config `text` with the entry of `relative` in `root` set to `entry`, or removed with
/// `None`; only `trustedScripts` changes. A value that cannot be read is an error, so a write never
/// drops entries it did not understand.
fn set_script_trust_text(
    text: &str,
    root: &str,
    relative: &str,
    entry: Option<&TrustedScript>,
) -> Result<String, String> {
    let unreadable =
        || "trustedScripts in config.json is not an object; it was not changed".to_owned();
    let mut store = match top_value(text, "trustedScripts")? {
        None => Map::new(),
        Some(Value::Object(map)) => map,
        Some(_) => return Err(unreadable()),
    };
    match entry {
        Some(entry) => {
            let files = store
                .entry(root.to_owned())
                .or_insert_with(|| Value::Object(Map::new()));
            let files = files.as_object_mut().ok_or_else(unreadable)?;
            files.insert(relative.to_owned(), entry_value(entry));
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

/// Trusts the content `bytes` of the script at `relative` in the repository `root`, with the
/// schedule consent when `schedule` is set; without it a consent stored before is withdrawn.
pub fn trust_script(
    home: &Path,
    root: &str,
    relative: &str,
    bytes: &[u8],
    schedule: bool,
) -> Result<(), String> {
    trust_script_hash(home, root, relative, &sha256_hex(bytes), schedule)
}

/// Trusts the content whose SHA-256 is `hash`: a script read elsewhere (a machine's server, #1097),
/// whose bytes this process never had.
pub fn trust_script_hash(
    home: &Path,
    root: &str,
    relative: &str,
    hash: &str,
    schedule: bool,
) -> Result<(), String> {
    let entry = TrustedScript {
        sha256: hash.to_string(),
        schedule,
    };
    save_with(home, |text| {
        set_script_trust_text(text, root, relative, Some(&entry))
    })
}

/// The `trustedScripts` key of the repository `root` on the machine `machine` (#1097):
/// `<machine>::<root>`, the root as the machine names it. A local root never has `::`, so a local
/// trust never trusts a script of a machine, nor the trust of one machine a script of another.
pub fn machine_root(machine: &str, root: &str) -> String {
    format!("{machine}::{root}")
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
    script_trust_hash(store, root, relative, &sha256_hex(content))
}

/// [`script_trust`] of the content whose SHA-256 is `hash`.
pub fn script_trust_hash(
    store: &TrustedScripts,
    root: &str,
    relative: &str,
    hash: &str,
) -> ScriptTrust {
    match store.get(root).and_then(|files| files.get(relative)) {
        None => ScriptTrust::Untrusted,
        Some(stored) if stored.sha256 == hash => ScriptTrust::Trusted,
        Some(_) => ScriptTrust::Changed,
    }
}

/// Whether the script at `relative` in `root` whose content is `content` may run on its schedule:
/// that content is trusted with the schedule consent.
pub fn schedule_consent(
    store: &TrustedScripts,
    root: &str,
    relative: &str,
    content: &[u8],
) -> bool {
    store
        .get(root)
        .and_then(|files| files.get(relative))
        .is_some_and(|stored| stored.schedule && stored.sha256 == sha256_hex(content))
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
    fn a_trust_of_a_machine_is_keyed_by_machine_and_root_and_trusts_nothing_else() {
        let home = tempfile::tempdir().unwrap();
        let key = machine_root("build", ROOT);
        assert_eq!(key, "build::/work/app");
        trust_script_hash(home.path(), &key, FILE, ABC, false).unwrap();
        let store = trusted_scripts(home.path());
        assert_eq!(
            script_trust_hash(&store, &key, FILE, ABC),
            ScriptTrust::Trusted
        );
        assert_eq!(
            script_trust_hash(&store, &key, FILE, "other"),
            ScriptTrust::Changed
        );
        // The same root on this machine or on another machine is another repository.
        assert_eq!(
            script_trust(&store, ROOT, FILE, b"abc"),
            ScriptTrust::Untrusted
        );
        assert_eq!(
            script_trust_hash(&store, &machine_root("other", ROOT), FILE, ABC),
            ScriptTrust::Untrusted
        );
        // And a local trust of that root trusts nothing on the machine.
        let local = parse_trusted_scripts(&json!({ ROOT: { FILE: ABC } }));
        assert_eq!(
            script_trust_hash(&local, &key, FILE, ABC),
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
            json!({ ROOT: { FILE: { "schedule": true } } }),
            json!({ ROOT: { FILE: { "sha256": "", "schedule": true } } }),
            json!({ ROOT: { FILE: { "sha256": 1 } } }),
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
        trust_script(home.path(), ROOT, FILE, b"abc", false).unwrap();
        assert_eq!(trusted_scripts(home.path())[ROOT][FILE].sha256, ABC);

        let other = ".agents/scripts/b.md";
        let text = format!(
            "{{\n  // mine\n  \"theme\": \"dark\",\n  \"trustedScripts\": {{\"{ROOT}\": {{\"{other}\": \"h\"}}}}\n}}\n"
        );
        std::fs::write(&path, text).unwrap();
        trust_script(home.path(), ROOT, FILE, b"abc", false).unwrap();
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
            assert!(trust_script(home.path(), ROOT, FILE, b"abc", true).is_err());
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
        assert_eq!(trusted_scripts(home.path())[ROOT][FILE].sha256, ABC);
        std::fs::write(&path, "not json").unwrap();
        assert!(trusted_scripts(home.path()).is_empty());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "not json");
    }

    #[test]
    fn a_plain_hash_is_a_trust_without_the_schedule_consent() {
        let store = parse_trusted_scripts(&json!({ ROOT: { FILE: ABC } }));
        assert_eq!(
            store[ROOT][FILE],
            TrustedScript {
                sha256: ABC.into(),
                schedule: false
            }
        );
        assert!(!schedule_consent(&store, ROOT, FILE, b"abc"));
    }

    #[test]
    fn the_consent_form_holds_for_that_content_only() {
        let store =
            parse_trusted_scripts(&json!({ ROOT: { FILE: { "sha256": ABC, "schedule": true } } }));
        assert_eq!(
            script_trust(&store, ROOT, FILE, b"abc"),
            ScriptTrust::Trusted
        );
        assert!(schedule_consent(&store, ROOT, FILE, b"abc"));
        assert!(!schedule_consent(&store, ROOT, FILE, b"abd"));
        assert_eq!(
            script_trust(&store, ROOT, FILE, b"abd"),
            ScriptTrust::Changed
        );
        assert!(!schedule_consent(
            &store,
            ROOT,
            ".agents/scripts/b.md",
            b"abc"
        ));
        // Only `true` consents; the trust for manual runs stays.
        for schedule in [json!(false), json!("true"), json!(1), json!(null)] {
            let store = parse_trusted_scripts(
                &json!({ ROOT: { FILE: { "sha256": ABC, "schedule": schedule } } }),
            );
            assert_eq!(
                script_trust(&store, ROOT, FILE, b"abc"),
                ScriptTrust::Trusted
            );
            assert!(!schedule_consent(&store, ROOT, FILE, b"abc"), "{schedule}");
        }
    }

    #[test]
    fn the_consent_is_written_as_an_object_and_withdrawn_as_a_plain_hash() {
        let home = tempfile::tempdir().unwrap();
        trust_script(home.path(), ROOT, FILE, b"abc", true).unwrap();
        let text = std::fs::read_to_string(config_path(home.path())).unwrap();
        let stored = top_value(&text, "trustedScripts").unwrap().unwrap();
        assert_eq!(
            stored,
            json!({ ROOT: { FILE: { "sha256": ABC, "schedule": true } } })
        );
        assert!(trusted_scripts(home.path())[ROOT][FILE].schedule);

        trust_script(home.path(), ROOT, FILE, b"abc", false).unwrap();
        let text = std::fs::read_to_string(config_path(home.path())).unwrap();
        let stored = top_value(&text, "trustedScripts").unwrap().unwrap();
        assert_eq!(stored, json!({ ROOT: { FILE: ABC } }));
    }
}
