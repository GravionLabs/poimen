//! `agents.keepAwake` (#987): hold a sleep inhibitor while an agent works or a run runs.

use std::io;
use std::process::{Child, Stdio};

use serde_json::Value;

use crate::gui_path;

/// Absent and `null` are off; anything but a boolean is an error with the reason (the setting
/// then counts as off).
pub fn keep_awake(root: &Value) -> Result<bool, String> {
    match root.get("agents").and_then(|a| a.get("keepAwake")) {
        None | Some(Value::Null) => Ok(false),
        Some(Value::Bool(b)) => Ok(*b),
        Some(_) => Err("agents.keepAwake must be true or false".into()),
    }
}

/// The command line of the sleep inhibitor helper for this platform; it waits until its standard
/// input closes.
pub fn platform_command() -> Vec<String> {
    let words = |w: &[&str]| w.iter().map(|s| (*s).to_owned()).collect();
    if cfg!(target_os = "macos") {
        words(&["caffeinate", "-i", "sh", "-c", "cat >/dev/null"])
    } else if cfg!(windows) {
        words(&[
            "powershell",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            "Add-Type -Name P -Namespace W -MemberDefinition '[DllImport(\"kernel32.dll\")] \
             public static extern uint SetThreadExecutionState(uint f);'; \
             [void][W.P]::SetThreadExecutionState(0x80000001); \
             [void][Console]::In.ReadToEnd()",
        ])
    } else {
        words(&[
            "systemd-inhibit",
            "--what=sleep:idle",
            "--who=poimen",
            "--why=An agent is working",
            "--mode=block",
            "sh",
            "-c",
            "cat >/dev/null",
        ])
    }
}

/// Starts the helper of `command` with a piped standard input: dropping that pipe (or the
/// process holding it ending) ends the hold.
pub fn spawn(command: &[String]) -> io::Result<Child> {
    let (program, args) = command
        .split_first()
        .ok_or_else(|| io::Error::other("empty command"))?;
    let mut c = gui_path::command(program);
    c.args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    c.spawn()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keep_awake_is_a_boolean_and_off_by_default() {
        let v = |t: &str| serde_json::from_str::<Value>(t).unwrap();
        assert_eq!(keep_awake(&v("{}")), Ok(false));
        assert_eq!(
            keep_awake(&v(r#"{"agents":{"keepAwake":null}}"#)),
            Ok(false)
        );
        assert_eq!(keep_awake(&v(r#"{"agents":{"keepAwake":true}}"#)), Ok(true));
        assert_eq!(
            keep_awake(&v(r#"{"agents":{"keepAwake":false}}"#)),
            Ok(false)
        );
        assert!(keep_awake(&v(r#"{"agents":{"keepAwake":"yes"}}"#)).is_err());
    }
}
