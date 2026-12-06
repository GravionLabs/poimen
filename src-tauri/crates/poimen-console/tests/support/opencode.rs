//! A stand-in for opencode: it reports itself idle as opencode's plugin does when it loads
//! (#1382; here through OSC 7501, so the test needs no `poimen-server` binary), writes its
//! arguments and stays.

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// A home under `dir` whose `opencode` harness runs the stand-in; returns the home and the file
/// the stand-in writes.
pub fn home(dir: &Path) -> (PathBuf, PathBuf) {
    let (home, program, seen) = (dir.join("home"), dir.join("opencode"), dir.join("seen"));
    let script = format!(
        "#!/bin/sh\nprintf '\\033]7501;state=idle:app=opencode\\007'\nprintf '%s\\n' \"$@\" > '{}'\nsleep 20\n",
        seen.display()
    );
    std::fs::write(&program, script).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    let config = poimen_core::settings::config_path(&home);
    std::fs::create_dir_all(config.parent().unwrap()).unwrap();
    // An entry of the config replaces the built-in one as a whole.
    let harnesses = serde_json::json!({"harnesses": {"opencode": {
        "command": [program],
        "modelArgs": ["--model", "{model}"],
        "promptArgs": ["--prompt", "{prompt}"],
    }}});
    std::fs::write(config, harnesses.to_string()).unwrap();
    (home, seen)
}

/// The arguments the stand-in was started with, once it runs.
#[allow(
    dead_code,
    reason = "not every test crate that includes this file reads them"
)]
pub fn arguments(seen: &Path) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        match std::fs::read_to_string(seen) {
            Ok(s) if s.ends_with('\n') => return s,
            _ => assert!(Instant::now() < deadline, "opencode did not run"),
        }
        thread::yield_now();
    }
}
