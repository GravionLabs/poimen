//! Where the app finds the `agent-scripts` runner (ADR 0019 "In the apps", #1316): a script pane
//! runs the binary, the app itself only uses the library. Releases ship it next to the app
//! (`bundle.externalBin`, `agent-scripts-rc` on rc, built by `scripts/prepare-sidecar.sh` from the
//! tag of the git dependency); `pnpm tauri dev` finds it in `target/debug/` after
//! `scripts/prepare-sidecar.sh --dev`. Like `poimen-server` ([`crate::poimen_server`]) it is looked
//! for beside the app's own executable first, then on the login-shell `PATH`.

use std::fmt;
use std::path::{Path, PathBuf};

use poimen_client::protocol::{CHANNEL, Channel};

use crate::gui_path;

/// The runner's name without the channel suffix: what `cargo install` and other packages install.
const BASE: &str = "agent-scripts";

/// Neither beside the app nor on `PATH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotFound;

impl fmt::Display for NotFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "agent-scripts not found next to poimen or on PATH")
    }
}

/// The file name of the bundled runner of `channel` next to the app executable:
/// `agent-scripts(.exe)`, `agent-scripts-rc(.exe)` on rc.
pub fn beside_name(windows: bool, channel: Channel) -> String {
    let name = channel.named(BASE);
    if windows { format!("{name}.exe") } else { name }
}

/// The runner: `beside_name` in `exe_dir` when that file exists, else the channel's name on
/// `path`, else (rc only) the plain `agent-scripts` on `path`, the same runner installed by hand.
pub fn locate_in(
    exe_dir: Option<&Path>,
    path: &str,
    windows: bool,
    channel: Channel,
    pathext: Option<&str>,
) -> Result<PathBuf, NotFound> {
    let beside = exe_dir
        .map(|dir| dir.join(beside_name(windows, channel)))
        .filter(|p| p.is_file());
    let mut names = vec![channel.named(BASE)];
    if !channel.suffix().is_empty() {
        names.push(BASE.to_owned());
    }
    beside
        .or_else(|| {
            names.iter().find_map(|name| {
                gui_path::resolve_program_with(name, path, windows, pathext, Path::is_file)
            })
        })
        .ok_or(NotFound)
}

/// The runner of this build: beside the running executable, else on the login-shell `PATH`.
pub fn locate() -> Result<PathBuf, NotFound> {
    let exe = std::env::current_exe().ok();
    let pathext = std::env::var("PATHEXT").ok();
    locate_in(
        exe.as_deref().and_then(Path::parent),
        &gui_path::child_path(),
        cfg!(windows),
        CHANNEL,
        pathext.as_deref(),
    )
}

/// The path of the `agent-scripts` runner a script pane starts, or "agent-scripts not found".
#[tauri::command]
pub(crate) async fn agent_scripts_program() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        locate()
            .map(|p| p.to_string_lossy().into_owned())
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let file = dir.join(name);
        std::fs::write(&file, b"").unwrap();
        file
    }

    fn path_of(dirs: &[&Path]) -> String {
        std::env::join_paths(dirs).unwrap().into_string().unwrap()
    }

    #[test]
    fn the_bundled_runner_is_named_for_the_channel_and_os() {
        assert_eq!(beside_name(false, Channel::Stable), "agent-scripts");
        assert_eq!(beside_name(true, Channel::Stable), "agent-scripts.exe");
        assert_eq!(beside_name(false, Channel::Rc), "agent-scripts-rc");
        assert_eq!(beside_name(true, Channel::Rc), "agent-scripts-rc.exe");
    }

    #[test]
    fn the_runner_beside_the_executable_comes_before_the_one_on_path() {
        let app = TestDir::new("poimen-as-app-");
        let bin = TestDir::new("poimen-as-path-");
        let beside = touch(&app, "agent-scripts");
        touch(&bin, "agent-scripts");
        let found = locate_in(Some(&app), &path_of(&[&bin]), false, Channel::Stable, None);
        assert_eq!(found, Ok(beside));
    }

    #[test]
    fn without_one_beside_the_executable_the_runner_on_path_is_used() {
        let app = TestDir::new("poimen-as-app-");
        let empty = TestDir::new("poimen-as-empty-");
        let bin = TestDir::new("poimen-as-path-");
        let on_path = touch(&bin, "agent-scripts");
        let path = path_of(&[&empty, &bin]);
        assert_eq!(
            locate_in(Some(&app), &path, false, Channel::Stable, None),
            Ok(on_path.clone())
        );
        assert_eq!(
            locate_in(None, &path, false, Channel::Stable, None),
            Ok(on_path)
        );
    }

    #[test]
    fn rc_prefers_its_own_runner_and_falls_back_to_the_plain_one() {
        let app = TestDir::new("poimen-as-app-");
        let bin = TestDir::new("poimen-as-path-");
        let plain = touch(&bin, "agent-scripts");
        // The stable sidecar beside an rc app is not the rc one.
        touch(&app, "agent-scripts");
        let path = path_of(&[&bin]);
        assert_eq!(
            locate_in(Some(&app), &path, false, Channel::Rc, None),
            Ok(plain)
        );
        let rc = touch(&bin, "agent-scripts-rc");
        assert_eq!(
            locate_in(Some(&app), &path, false, Channel::Rc, None),
            Ok(rc)
        );
        let beside = touch(&app, "agent-scripts-rc");
        assert_eq!(
            locate_in(Some(&app), &path, false, Channel::Rc, None),
            Ok(beside)
        );
    }

    #[test]
    fn a_missing_runner_is_reported_as_not_found() {
        let app = TestDir::new("poimen-as-app-");
        let bin = TestDir::new("poimen-as-path-");
        // A directory of that name is no runner.
        std::fs::create_dir(app.join("agent-scripts")).unwrap();
        let e = locate_in(Some(&app), &path_of(&[&bin]), false, Channel::Stable, None).unwrap_err();
        assert_eq!(e, NotFound);
        assert!(e.to_string().starts_with("agent-scripts not found"), "{e}");
        assert_eq!(
            locate_in(None, "", false, Channel::Stable, None),
            Err(NotFound)
        );
    }
}
