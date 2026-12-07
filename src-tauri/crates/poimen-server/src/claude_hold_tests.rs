//! Tests of the pause hook's entry in `settings.json` (a module of `claude.rs`; `claude_tests.rs` is at
//! the line limit). The running hook is tested in `tests/hooks.rs`.

use std::path::{Path, PathBuf};

use poimen_protocol::Channel;
use serde_json::{Value, json};

use crate::claude::{
    EVENTS, HOLD_EVENTS, hold_entry, hold_marker, hold_status, install, install_hold, marker,
    status, uninstall,
};

const CHANNELS: [Channel; 2] = [Channel::Stable, Channel::Rc];

/// A directory with a settings file of the user and a stand-in for the server binary.
struct Setup {
    dir: PathBuf,
    settings: PathBuf,
    exe: PathBuf,
}

impl Setup {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("poimen-hold-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (settings, exe) = (dir.join("settings.json"), dir.join("poimen-server"));
        std::fs::write(&exe, "").unwrap();
        std::fs::write(&settings, own().to_string()).unwrap();
        Self { dir, settings, exe }
    }

    /// What `integration install claude` does with the pause on or off.
    fn install(&self, channel: Channel, pause: bool) {
        install(&self.settings, &self.exe, channel, None).unwrap();
        install_hold(&self.settings, &self.exe, channel, pause).unwrap();
    }

    fn read(&self) -> Value {
        serde_json::from_str(&std::fs::read_to_string(&self.settings).unwrap()).unwrap()
    }

    /// How many entries with `marker` the file has.
    fn count(&self, marker: &str) -> usize {
        let text = std::fs::read_to_string(&self.settings).unwrap();
        text.matches(marker).count()
    }

    fn status_hooks(&self, channel: Channel) -> Vec<&'static str> {
        status(&self.settings, channel, None).unwrap().installed
    }

    fn held(&self, channel: Channel) -> Vec<&'static str> {
        hold_status(&self.settings, channel).unwrap()
    }
}

impl Drop for Setup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// The hooks the user has.
fn own() -> Value {
    json!({"model": "opus", "hooks": {"PreToolUse": [
        {"matcher": "Bash", "hooks": [{"type": "command", "command": "mine"}]}
    ]}})
}

#[test]
fn with_the_pause_on_the_entry_is_written_next_to_the_status_hooks() {
    let s = Setup::new("on");
    s.install(Channel::Stable, true);
    assert_eq!(s.held(Channel::Stable), HOLD_EVENTS.to_vec());
    assert_eq!(s.status_hooks(Channel::Stable), EVENTS.to_vec());
    let hooks = &s.read()["hooks"];
    let entry = hold_entry(&s.exe, cfg!(windows), Channel::Stable);
    // The user's hook, then ours.
    assert_eq!(hooks["PreToolUse"][0], own()["hooks"]["PreToolUse"][0]);
    assert_eq!(hooks["PreToolUse"][1], json!({"hooks": [entry]}));
    assert_eq!(hooks["UserPromptSubmit"].as_array().unwrap().len(), 2);
    let first = s.read();
    s.install(Channel::Stable, true);
    assert_eq!(s.read(), first, "installing again changes nothing");
}

#[test]
fn with_the_pause_off_the_entry_is_removed_and_the_status_hooks_stay() {
    let s = Setup::new("off");
    s.install(Channel::Stable, false);
    let without = s.read();
    s.install(Channel::Stable, true);
    s.install(Channel::Stable, false);
    assert_eq!(s.read(), without);
    assert!(s.held(Channel::Stable).is_empty());
    assert_eq!(s.status_hooks(Channel::Stable), EVENTS.to_vec());
}

#[test]
fn uninstall_removes_both_entries_of_its_channel_only() {
    let s = Setup::new("uninstall");
    for channel in CHANNELS {
        s.install(channel, true);
    }
    assert!(uninstall(&s.settings, Channel::Rc).unwrap());
    assert_eq!(s.count(hold_marker(Channel::Rc)), 0);
    assert_eq!(s.count(hold_marker(Channel::Stable)), 2);
    assert_eq!(s.count(marker(Channel::Stable)), EVENTS.len());
    assert!(uninstall(&s.settings, Channel::Stable).unwrap());
    assert_eq!(s.read(), own());
}

#[test]
fn an_entry_whose_binary_is_gone_is_not_installed() {
    let s = Setup::new("gone");
    s.install(Channel::Stable, true);
    std::fs::remove_file(&s.exe).unwrap();
    assert!(s.held(Channel::Stable).is_empty());
}

#[test]
fn no_marker_contains_another() {
    let all = CHANNELS.map(|c| [marker(c), hold_marker(c)]).concat();
    for a in &all {
        assert_eq!(all.iter().filter(|b| b.contains(a)).count(), 1, "{a}");
    }
}

#[test]
fn the_entry_runs_the_hold_with_a_timeout_of_a_day() {
    let exe = Path::new("/opt/poimen-server");
    assert_eq!(
        hold_entry(exe, false, Channel::Stable),
        json!({
            "type": "command",
            "command": "'/opt/poimen-server' hook claude-hold # poimen-hold-hook",
            "timeout": 86400
        })
    );
    assert_eq!(
        hold_entry(exe, true, Channel::Rc),
        json!({
            "type": "command",
            "shell": "powershell",
            "command": "& '/opt/poimen-server' hook claude-hold # poimen-rc-hold-hook",
            "timeout": 86400
        })
    );
}
