//! The entry of a machine in `machines[]` of the user config.

use serde_json::{Map, Value};

use super::{
    DEFAULT_REPOS_DIR, MachineConfig, check_server_path, entry_name, raw_machines, write_machines,
};

/// The entry to store for `m`. An edit of the entry `old` keeps the `serverPath` an install recorded.
pub(super) fn entry_value(m: &MachineConfig, old: Option<&Value>) -> Value {
    let mut o = Map::new();
    o.insert("name".into(), m.name.clone().into());
    o.insert("ssh".into(), m.ssh.clone().into());
    if m.repos_dir != DEFAULT_REPOS_DIR {
        o.insert("reposDir".into(), m.repos_dir.clone().into());
    }
    if let Some(path) = old.and_then(|e| e.get("serverPath")) {
        o.insert("serverPath".into(), path.clone());
    }
    Value::Object(o)
}

/// Records where the server of `name` is (`serverPath`), after an install that put it where the
/// non-interactive `PATH` of ssh does not look. Only that entry changes; the settings watcher
/// restarts the machine's connection with the new command.
pub fn record_install(
    home: &std::path::Path,
    name: &str,
    path: Option<&str>,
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
        write_machines(text, list)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_edit_keeps_the_server_path_only() {
        let old = json!({"name": "box", "ssh": "box.lan", "os": "windows", "serverPath": "/x"});
        let machine = super::super::validate("pc", "box.lan", "").unwrap();
        assert_eq!(
            entry_value(&machine, Some(&old)),
            json!({"name": "pc", "ssh": "box.lan", "serverPath": "/x"})
        );
    }
}
