//! The entry of a machine in `machines[]` of the user config.

use serde_json::{Map, Value};

use super::{DEFAULT_REPOS_DIR, MachineConfig};

/// The entry to store for `m`. An edit of the entry `old` keeps what poimen recorded in it: the
/// `serverPath` of an install and, while the ssh target is the same, the `os`.
pub(super) fn entry_value(m: &MachineConfig, old: Option<&Value>) -> Value {
    let mut o = Map::new();
    o.insert("name".into(), m.name.clone().into());
    o.insert("ssh".into(), m.ssh.clone().into());
    if m.repos_dir != DEFAULT_REPOS_DIR {
        o.insert("reposDir".into(), m.repos_dir.clone().into());
    }
    let mut keep = |key: &str| {
        if let Some(value) = old.and_then(|e| e.get(key)) {
            o.insert(key.into(), value.clone());
        }
    };
    keep("serverPath");
    let target = old.and_then(|e| e.get("ssh")?.as_str());
    if target.map(str::trim) == Some(m.ssh.as_str()) {
        keep("os");
    }
    Value::Object(o)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_keeps_the_system_of_the_same_target_only() {
        let old = json!({"name": "win", "ssh": "win.lan", "os": "windows", "serverPath": "/x"});
        let edit =
            |ssh: &str| entry_value(&super::super::validate("pc", ssh, "").unwrap(), Some(&old));
        assert_eq!(
            edit("win.lan"),
            json!({"name": "pc", "ssh": "win.lan", "os": "windows", "serverPath": "/x"})
        );
        assert_eq!(
            edit("other"),
            json!({"name": "pc", "ssh": "other", "serverPath": "/x"})
        );
    }
}
