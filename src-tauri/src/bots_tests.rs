use super::*;
use crate::test_dir::TestDir;
use poimen_core::script_trust::{ScriptTrust, script_trust, trust_script, trusted_scripts};

#[test]
fn the_script_of_a_new_bot_is_valid_scheduled_and_not_trusted() {
    let dir = TestDir::new("poimen-app-bots-");
    let user = dir.join("home");
    std::fs::create_dir(&user).expect("a home");
    let reserved = Reserved {
        home: Some(user.clone()),
        config: vec![user.join(".claude")],
    };
    let bot = NewBot {
        parent: dir.join("bots").to_string_lossy().into_owned(),
        name: "true".into(),
        identity: "I say \"hello\": {twice}.".into(),
        cron: "*/5 * * * *".into(),
        timezone: "UTC".into(),
    };
    // What an earlier bot at this place left in the config.
    let root = dir.join("bots/true");
    let root = root.to_string_lossy();
    let path = ".agents/scripts/true.md";
    trust_script(&user, &root, path, b"old", true).expect("stored");

    let made = create(&bot, &user, &reserved).expect("a bot");
    assert_eq!(made.file, "true.md");
    let file = Path::new(&made.dir).join(path);
    let bytes = std::fs::read(&file).expect("the script");
    let Ok(script) = dir::load_bytes(&file, bytes.clone()).expect("readable") else {
        panic!("the runner's library refuses the script of a new bot");
    };
    assert_eq!(script.name, "true");
    assert_eq!(script.harness, "claude");
    assert_eq!(script.tools, ["Read", "Grep", "Glob", "Edit", "Write"]);
    assert_eq!(script.triggers.len(), 1);
    // Forgotten, not merely changed: the dialog asks as for a new script.
    let store = trusted_scripts(&user);
    assert_eq!(
        script_trust(&store, &root, path, &bytes),
        ScriptTrust::Untrusted
    );
}

#[cfg(unix)]
#[test]
fn a_trust_that_cannot_be_forgotten_writes_nothing() {
    use std::os::unix::fs::PermissionsExt;

    let dir = TestDir::new("poimen-app-bots-");
    let user = dir.join("home");
    std::fs::create_dir(&user).expect("a home");
    let reserved = Reserved {
        home: Some(user.clone()),
        config: vec![user.join(".claude")],
    };
    let bot = NewBot {
        parent: dir.join("bots").to_string_lossy().into_owned(),
        name: "watcher".into(),
        identity: "I watch.".into(),
        cron: "0 9 * * *".into(),
        timezone: "UTC".into(),
    };
    let root = dir.join("bots/watcher");
    let path = ".agents/scripts/watcher.md";
    trust_script(&user, &root.to_string_lossy(), path, b"old", true).expect("stored");
    // The config is written beside itself and renamed: a read-only directory refuses that.
    let config = poimen_core::settings::config_path(&user);
    let folder = config.parent().expect("a directory");
    let mode = |mode| {
        std::fs::set_permissions(folder, std::fs::Permissions::from_mode(mode)).expect("mode");
    };
    mode(0o500);

    let made = create(&bot, &user, &reserved);
    mode(0o700);
    assert!(made.is_err());
    assert!(!dir.join("bots").exists());
}
