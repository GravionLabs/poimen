//! The entry of a machine in `machines[]` of the user config.

use serde_json::{Map, Value};

use super::{
    DEFAULT_REPOS_DIR, MachineConfig, check_server_path, entry_name, raw_machines, write_machines,
};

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

/// Records an install on `name`: where the server is (`serverPath`) when the non-interactive `PATH`
/// of ssh does not find it, and whether the machine runs Windows (`os`, ADR 0035). Only that entry changes; the settings watcher
/// restarts the machine's connection with the new command.
pub fn record_install(
    home: &std::path::Path,
    name: &str,
    path: Option<&str>,
    windows: bool,
) -> Result<(), String> {
    if let Some(path) = path {
        check_server_path(path)?;
    }
    poimen_core::settings::save_with(home, |text| {
        let mut list = raw_machines(text)?;
        let Some(entry) = list.iter_mut().find(|e| entry_name(e) == Some(name)) else {
            return Err(format!("machine {name:?} is not in config.json"));
        };
        let Some(obj) = entry.as_object_mut() else {
            return Err(format!("machine {name:?} is not an object"));
        };
        match path {
            Some(path) => obj.insert("serverPath".into(), path.into()),
            None => obj.remove("serverPath"),
        };
        if windows {
            obj.insert("os".into(), "windows".into());
        } else if obj.get("os").and_then(Value::as_str) == Some("windows") {
            // Another system answers at this target now.
            obj.remove("os");
        }
        write_machines(text, list)
    })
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

    #[test]
    fn an_install_records_windows_and_a_later_one_on_another_system_takes_it_back() {
        let home = tempfile::tempdir().unwrap();
        let file = poimen_core::settings::config_path(home.path());
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(
            &file,
            r#"{"machines": [{"name": "a", "ssh": "a", "serverPath": "/x"}, {"name": "b", "ssh": "b", "os": "linux"}]}"#,
        )
        .unwrap();
        let machines = || {
            let text = std::fs::read_to_string(&file).unwrap();
            serde_json::from_str::<Value>(&text).unwrap()["machines"].clone()
        };
        record_install(home.path(), "a", None, true).unwrap();
        record_install(home.path(), "b", None, false).unwrap();
        assert_eq!(
            machines(),
            json!([{"name": "a", "ssh": "a", "os": "windows"}, {"name": "b", "ssh": "b", "os": "linux"}])
        );
        record_install(home.path(), "a", None, false).unwrap();
        assert_eq!(machines()[0], json!({"name": "a", "ssh": "a"}));
    }
}
