use std::cell::RefCell;

use serde_json::json;

use super::*;
use crate::test_dir::TestDir;

/// Records the `integration` calls; tests never run the real binary.
struct Fake {
    calls: RefCell<Vec<String>>,
    answer: Result<String, String>,
}

impl Exec for Fake {
    fn run(&self, args: &[&str]) -> Result<String, String> {
        self.calls.borrow_mut().push(args.join(" "));
        self.answer.clone()
    }
}

fn fake(answer: Result<&str, &str>) -> Fake {
    Fake {
        calls: RefCell::new(vec![]),
        answer: answer.map(str::to_owned).map_err(str::to_owned),
    }
}

fn accounts_in(home: &Path) -> Value {
    let text = std::fs::read_to_string(poimen_core::settings::config_path(home)).unwrap();
    serde_json::from_str::<Value>(&text).unwrap()["accounts"].clone()
}

fn write_config(home: &Path, root: &Value) {
    let path = poimen_core::settings::config_path(home);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, root.to_string()).unwrap();
}

#[test]
fn add_creates_the_directory_installs_the_hooks_there_and_writes_the_account() {
    let home = TestDir::new("poimen-account-add-");
    write_config(&home, &json!({"theme": "dark"}));
    let exec = fake(Ok("installed"));
    let added = add(&exec, &home, "claude", "work", "~/.claude-work").unwrap();
    let dir = home.join(".claude-work");
    assert_eq!(added.dir, dir);
    assert!(dir.is_dir());
    assert_eq!(
        *exec.calls.borrow(),
        [format!(
            "integration install claude --settings {}",
            dir.join("settings.json").display()
        )]
    );
    assert_eq!(
        accounts_in(&home),
        json!({"claude": [{"name": "work", "dir": "~/.claude-work"}]})
    );
}

#[test]
fn add_keeps_what_an_existing_directory_holds() {
    let home = TestDir::new("poimen-account-existing-");
    let dir = home.join("cw");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".credentials.json"), "secret").unwrap();
    add(
        &fake(Ok("")),
        &home,
        "claude",
        "work",
        &dir.display().to_string(),
    )
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(dir.join(".credentials.json")).unwrap(),
        "secret"
    );
}

#[test]
fn an_invalid_account_creates_nothing_and_runs_nothing() {
    let home = TestDir::new("poimen-account-invalid-");
    write_config(
        &home,
        &json!({"accounts": {"claude": [{"name": "work", "dir": "~/cw"}]}}),
    );
    let exec = fake(Ok(""));
    for (agent, name, dir) in [
        ("claude", "work", "~/other"),
        ("copilot", "x", "~/cp"),
        ("claude", "x", "relative"),
        ("claude", "", "~/empty"),
    ] {
        assert!(
            add(&exec, &home, agent, name, dir).is_err(),
            "{agent} {name} {dir}"
        );
    }
    assert!(exec.calls.borrow().is_empty());
    for dir in ["other", "cp", "empty"] {
        assert!(!home.join(dir).exists(), "{dir}");
    }
}

#[test]
fn a_failed_hook_install_writes_no_account() {
    let home = TestDir::new("poimen-account-fail-");
    let err = add(&fake(Err("boom")), &home, "claude", "work", "~/cw").unwrap_err();
    assert_eq!(err, "boom");
    assert!(!poimen_core::settings::config_path(&home).exists());
}

#[test]
fn remove_uninstalls_the_hooks_and_leaves_the_directory_and_its_login() {
    let home = TestDir::new("poimen-account-remove-");
    let dir = home.join("cw");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(".credentials.json"), "secret").unwrap();
    write_config(
        &home,
        &json!({"accounts": {"claude": [
            {"name": "work", "dir": "~/cw"},
            {"name": "home", "dir": "~/ch"}
        ]}}),
    );
    let exec = fake(Ok("removed"));
    remove(&exec, &home, "claude", "work").unwrap();
    assert_eq!(
        *exec.calls.borrow(),
        [format!(
            "integration uninstall claude --settings {}",
            dir.join("settings.json").display()
        )]
    );
    assert_eq!(
        accounts_in(&home),
        json!({"claude": [{"name": "home", "dir": "~/ch"}]})
    );
    assert_eq!(
        std::fs::read_to_string(dir.join(".credentials.json")).unwrap(),
        "secret"
    );

    // The directory of `home` does not exist: nothing to uninstall, the entry still goes.
    let exec = fake(Ok(""));
    remove(&exec, &home, "claude", "home").unwrap();
    assert!(exec.calls.borrow().is_empty());
    assert_eq!(accounts_in(&home), json!({"claude": []}));
    assert!(remove(&exec, &home, "claude", "home").is_err());
}

#[test]
fn a_failed_uninstall_keeps_the_account() {
    let home = TestDir::new("poimen-account-keep-");
    std::fs::create_dir_all(home.join("cw")).unwrap();
    let root = json!({"accounts": {"claude": [{"name": "work", "dir": "~/cw"}]}});
    write_config(&home, &root);
    assert_eq!(
        remove(&fake(Err("not a JSON object")), &home, "claude", "work"),
        Err("not a JSON object".into())
    );
    assert_eq!(accounts_in(&home), root["accounts"]);
}
