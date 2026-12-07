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
