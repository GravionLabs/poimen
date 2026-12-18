//! What the profiles hide of Windows when the server runs in WSL.

use super::super::srt::in_wsl;
use super::*;

fn wsl_engine(d: &Dirs) -> SrtEngine {
    SrtEngine {
        wsl: true,
        ..d.engine("linux")
    }
}

#[test]
fn in_wsl_worktree_and_offline_hide_the_drives_and_the_interop() {
    let d = Dirs::new();
    let engine = wsl_engine(&d);
    for profile in [Profile::Worktree, Profile::Offline] {
        let settings = d.settings(&engine, profile, "repo");
        let deny_read = strings(&settings["filesystem"]["denyRead"]);
        assert!(deny_read.contains(&"/mnt"), "{profile:?}: {deny_read:?}");
        assert!(
            deny_read.contains(&"/run/WSL"),
            "{profile:?}: {deny_read:?}"
        );
        let deny_write = strings(&settings["filesystem"]["denyWrite"]);
        assert!(deny_write.contains(&"/mnt"), "{profile:?}: {deny_write:?}");

        let wrapped = d.wrap(&engine, profile, "repo").unwrap();
        let command = &wrapped.argv[wrapped.argv.iter().position(|a| a == "--").unwrap() + 1..];
        assert_eq!(
            command,
            ["env", "-u", "WSL_INTEROP", "claude", "fix it"],
            "{profile:?}"
        );
    }
}

#[test]
fn outside_wsl_the_profiles_leave_windows_alone() {
    let d = Dirs::new();
    let engine = d.engine("linux");
    for profile in [Profile::Worktree, Profile::Offline] {
        let settings = d.settings(&engine, profile, "repo");
        let filesystem = settings["filesystem"].to_string();
        assert!(
            !filesystem.contains("\"/mnt\""),
            "{profile:?}: {filesystem}"
        );
        assert!(
            !filesystem.contains("/run/WSL"),
            "{profile:?}: {filesystem}"
        );
        let wrapped = d.wrap(&engine, profile, "repo").unwrap();
        assert!(!wrapped.argv.contains(&"WSL_INTEROP".to_owned()));
    }
}

#[test]
fn in_wsl_none_is_unchanged() {
    let d = Dirs::new();
    let mut engine = wsl_engine(&d);
    engine.srt = Box::new(|| panic!("`none` looks for no srt"));
    let wrapped = d.wrap(&engine, Profile::None, "repo").unwrap();
    assert_eq!(wrapped.argv, ["claude", "fix it"]);
    assert!(wrapped.env.is_empty() && wrapped.files.is_empty());
}

#[test]
fn in_wsl_a_worktree_on_a_windows_drive_is_refused() {
    let d = Dirs::new();
    let argv = ["claude".to_owned()];
    let why = wrap(
        &wsl_engine(&d),
        &SandboxStart {
            profile: Profile::Worktree,
            id: "s4",
            argv: &argv,
            cwd: Path::new("/mnt/c/src/repo"),
            env: &d.env,
            harness: "claude",
            socket: Path::new("/run/poimen/server.sock"),
            events_dir: None,
            write: &[],
            hosts: &[],
            denials: None,
        },
    )
    .unwrap_err();
    assert!(why.contains("Windows drive"), "{why}");
}

#[test]
fn wsl_is_known_by_its_interop_handler_or_its_distribution() {
    let dir = tempfile::tempdir().unwrap();
    let binfmt = dir.path();
    assert!(!in_wsl(binfmt, None));
    assert!(!in_wsl(binfmt, Some("")));
    assert!(in_wsl(binfmt, Some("Ubuntu")));
    for name in ["WSLInterop", "WSLInterop-late"] {
        std::fs::write(binfmt.join(name), "enabled").unwrap();
        assert!(in_wsl(binfmt, None), "{name}");
        std::fs::remove_file(binfmt.join(name)).unwrap();
    }
}
