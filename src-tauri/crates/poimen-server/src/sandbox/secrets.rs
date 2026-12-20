//! The values of the secrets a sandboxed start masks (ADR 0044): read with 1Password's `op`
//! (in WSL also the Windows `op.exe`) outside the sandbox, held in memory and handed to the
//! engine's process only.

use std::collections::BTreeMap;
use std::process::{Command, Stdio};

use poimen_core::gui_path;

use super::{Secret, Wrapped};

/// The environment of the engine's process: [`Wrapped::env`] and the value of each of its
/// secrets, read with the `op` found on `path`; in `wsl` without one, with the Windows `op.exe`
/// through interop. The first secret that cannot be read is the error, naming its reference and
/// the cause; nothing is to be started then.
pub fn environment(
    wrapped: &Wrapped,
    path: &str,
    wsl: bool,
) -> Result<BTreeMap<String, String>, String> {
    let mut env = wrapped.env.clone();
    if wrapped.secrets.is_empty() {
        return Ok(env);
    }
    let names: &[&str] = if wsl { &["op", "op.exe"] } else { &["op"] };
    let op = (names.iter()).find_map(|name| Some((*name, gui_path::resolve_program(name, path)?)));
    for secret in &wrapped.secrets {
        let failed = |cause: String| format!("secret {}: {cause}", secret.reference);
        let Some((name, op)) = &op else {
            let names = names.join(" or ");
            return Err(failed(format!(
                "{names} (the 1Password CLI) is not on the PATH"
            )));
        };
        let value = read(&mut gui_path::command(op), name, secret).map_err(failed)?;
        env.insert(secret.env.clone(), value);
    }
    Ok(env)
}

/// `op read` of the reference; errors call the program `name`. No input: an `op` that would ask
/// in the terminal fails instead, and the 1Password app asks for its own unlock.
fn read(op: &mut Command, name: &str, secret: &Secret) -> Result<String, String> {
    let out = op
        .args(["read", "--no-newline", &secret.reference])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
        .map_err(|e| format!("{name} cannot be started: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let line = stderr.lines().map(str::trim).rfind(|l| !l.is_empty());
        return Err(line.map_or_else(
            || format!("{name} failed ({})", out.status),
            |line| format!("{name}: {}", without_log_prefix(line)),
        ));
    }
    let value = String::from_utf8(out.stdout).map_err(|_| format!("{name} returned no text"))?;
    if value.is_empty() {
        return Err(format!("{name} returned an empty value"));
    }
    if value.contains('\0') {
        return Err("the value holds a NUL byte, which no variable can".into());
    }
    Ok(value)
}

/// `op`'s errors start with `[ERROR] <date> <time> `.
fn without_log_prefix(line: &str) -> &str {
    let Some(rest) = line.strip_prefix("[ERROR] ") else {
        return line;
    };
    let mut words = rest.splitn(3, ' ');
    let (date, time, message) = (words.next(), words.next(), words.next());
    let stamped = date.is_some_and(|d| d.contains('/')) && time.is_some_and(|t| t.contains(':'));
    match message {
        Some(message) if stamped => message,
        _ => rest,
    }
}
