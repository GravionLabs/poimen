//! What the profiles hide of Windows when the server runs in WSL.

use poimen_core::wsl::Hidden;

use super::*;

/// WSL with drive C at `/mnt/c` and drive D mounted by hand at `/d`.
fn windows() -> Hidden {
    Hidden {
        paths: ["/mnt", "/d", "/run/WSL", "/init"]
            .map(PathBuf::from)
            .to_vec(),
        var: Some("WSL_INTEROP"),
    }
}

fn wsl_engine(d: &Dirs) -> SrtEngine {
    SrtEngine {
        windows: windows(),
        ..d.engine("linux")
    }
}

fn start<'a>(
    d: &'a Dirs,
    argv: &'a [String],
    cwd: &'a Path,
    write: &'a [PathBuf],
) -> SandboxStart<'a> {
    SandboxStart {
        profile: Profile::Worktree,
        id: "s4",
        argv,
        cwd,
        env: &d.env,
        harness: "claude",
        socket: Some(Path::new("/run/poimen/box/b1/s")),
        server_dir: Some(Path::new("/run/poimen")),
        root: None,
        events_dir: None,
        write,
        hosts: &[],
        secrets: &[],
        denials: None,
    }
}

#[test]
fn in_wsl_worktree_and_offline_hide_every_windows_mount_and_the_interop() {
    let d = Dirs::new();
    let engine = wsl_engine(&d);
    for profile in [Profile::Worktree, Profile::Offline] {
        let settings = d.settings(&engine, profile, "repo");
        let deny_read = strings(&settings["filesystem"]["denyRead"]);
        for hidden in ["/mnt", "/d", "/run/WSL", "/init"] {
            assert!(
                deny_read.contains(&hidden),
                "{profile:?} {hidden}: {deny_read:?}"
            );
        }
        // The tmpfs of `denyRead` hides them; a `denyWrite` entry would bind them back read-only.
        let deny_write = strings(&settings["filesystem"]["denyWrite"]);
        assert!(!deny_write.contains(&"/mnt"), "{profile:?}: {deny_write:?}");

        let wrapped = d.wrap(&engine, profile, "repo").unwrap();
        let command = &wrapped.argv[wrapped.argv.iter().position(|a| a == "--").unwrap() + 1..];
        assert_eq!(
            command,
            ["env", "-u", "WSL_INTEROP", "--", "claude", "fix it"],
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
fn in_wsl_a_worktree_on_any_windows_drive_is_refused() {
    let d = Dirs::new();
    let argv = ["claude".to_owned()];
    for cwd in ["/mnt/c/src/repo", "/d/src/repo"] {
        let why = wrap(&wsl_engine(&d), &start(&d, &argv, Path::new(cwd), &[])).unwrap_err();
        assert!(why.contains("Windows drive"), "{cwd}: {why}");
    }
}

#[test]
fn in_wsl_a_write_path_on_a_windows_drive_is_refused() {
    let d = Dirs::new();
    let argv = ["claude".to_owned()];
    let cwd = d.root.join("repo");
    let write = [PathBuf::from("/d/shared")];
    let why = wrap(&wsl_engine(&d), &start(&d, &argv, &cwd, &write)).unwrap_err();
    assert!(
        why.contains("/d/shared") && why.contains("Windows drive"),
        "{why}"
    );

    let mut engine = wsl_engine(&d);
    engine.var = Box::new(|name| (name == "CARGO_HOME").then(|| "/mnt/c/cargo".to_owned()));
    let why = wrap(&engine, &start(&d, &argv, &cwd, &[])).unwrap_err();
    assert!(why.contains("/mnt/c/cargo"), "{why}");
}

#[test]
fn in_wsl_a_program_with_an_equals_sign_is_refused() {
    let d = Dirs::new();
    let argv = ["A=b".to_owned(), "claude".to_owned()];
    let cwd = d.root.join("repo");
    let why = wrap(&wsl_engine(&d), &start(&d, &argv, &cwd, &[])).unwrap_err();
    assert!(why.contains("A=b"), "{why}");
}

#[test]
fn the_engine_of_a_wsl_machine_hides_windows() {
    let d = Dirs::new();
    let read = |path: &Path| match path.to_str() {
        Some("/proc/sys/kernel/osrelease") => Some("6.6.87.2-microsoft-standard-WSL2".to_owned()),
        Some("/proc/self/mounts") => Some("D: /d drvfs rw 0 0\n".to_owned()),
        _ => None,
    };
    let engine = SrtEngine::on(
        "linux",
        Some(d.root.clone()),
        d.root.join("s"),
        &read,
        &|_| None,
    );
    assert_eq!(engine.windows, windows());
    let engine = SrtEngine::on(
        "macos",
        Some(d.root.clone()),
        d.root.join("s"),
        &read,
        &|_| None,
    );
    assert_eq!(engine.windows, Hidden::default());
}
