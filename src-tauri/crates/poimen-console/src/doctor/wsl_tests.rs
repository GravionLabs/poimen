use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::*;

const OS_RELEASE: &str = "/proc/sys/kernel/osrelease";
const MOUNTS: &str = "/proc/self/mounts";

const WSL2_MOUNTS: &str = "\
/dev/sdc / ext4 rw,relatime 0 0
C:\\134 /mnt/c 9p rw,noatime,aname=drvfs;path=C:\\;uid=1000 0 0
none /run/user tmpfs rw 0 0
";

/// The files of a system: a WSL 2 distribution with interop on, or plain Linux.
fn system(wsl: bool) -> HashMap<PathBuf, String> {
    let mut files = HashMap::new();
    let release = if wsl {
        "5.15.167.4-microsoft-standard-WSL2"
    } else {
        "6.8.0-45-generic"
    };
    files.insert(PathBuf::from(OS_RELEASE), release.to_string());
    files.insert(
        PathBuf::from(MOUNTS),
        if wsl {
            WSL2_MOUNTS
        } else {
            "/dev/sda1 / ext4 rw 0 0\n"
        }
        .to_string(),
    );
    if wsl {
        files.insert(
            PathBuf::from(INTEROP[0]),
            "enabled\ninterpreter /init\n".to_string(),
        );
    }
    files
}

fn reader(files: &HashMap<PathBuf, String>) -> impl Fn(&Path) -> Option<String> + '_ {
    |p| files.get(p).cloned()
}

/// `cmd.exe` and `srt` as they answer on a machine; records the sandbox runs.
struct Fake {
    /// `cmd.exe /c exit 0` outside the sandbox works.
    outside: bool,
    /// What the shell in the sandbox printed, or how `srt` failed.
    inside: Result<&'static str, &'static str>,
    sandbox_runs: std::cell::RefCell<Vec<(String, String)>>,
}

impl Runner for Fake {
    fn run(&self, program: &Path, args: &[&str]) -> Result<String, String> {
        match program.file_name().and_then(|n| n.to_str()) {
            Some("cmd.exe") if args == ["/c", "exit 0"] => self
                .outside
                .then(String::new)
                .ok_or("exec format error".into()),
            Some("srt") => {
                let ["--settings", settings, "-c", command] = args else {
                    return Err(format!("unexpected {args:?}"));
                };
                let text = std::fs::read_to_string(settings).map_err(|e| e.to_string())?;
                self.sandbox_runs
                    .borrow_mut()
                    .push((text, (*command).to_string()));
                self.inside
                    .map(|out| format!("{out}\n"))
                    .map_err(Into::into)
            }
            _ => Err(format!("unexpected {program:?}")),
        }
    }
}

fn fake(outside: bool, inside: Result<&'static str, &'static str>) -> Fake {
    Fake {
        outside,
        inside,
        sandbox_runs: Default::default(),
    }
}

/// A `PATH` with an executable `cmd.exe`, as WSL appends the Windows `PATH`.
fn windows_path() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let cmd = dir.path().join("cmd.exe");
    std::fs::write(&cmd, "").unwrap();
    let mut perm = std::fs::metadata(&cmd).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perm, 0o755);
    std::fs::set_permissions(&cmd, perm).unwrap();
    dir
}

fn no_var(_: &str) -> Option<String> {
    None
}

fn on<'a>(read: &'a ReadFile<'a>, sandbox_off: bool) -> System<'a> {
    System {
        read,
        var: &no_var,
        sandbox_off,
    }
}

fn run(files: &HashMap<PathBuf, String>, path: &Path, dirs: &[&str], fake: &Fake) -> Option<Probe> {
    run_with(files, path, dirs, fake, false)
}

fn run_with(
    files: &HashMap<PathBuf, String>,
    path: &Path,
    dirs: &[&str],
    fake: &Fake,
    sandbox_off: bool,
) -> Option<Probe> {
    let dirs: Vec<String> = dirs.iter().map(|d| (*d).to_string()).collect();
    let read = reader(files);
    probe(
        "linux",
        &on(&read, sandbox_off),
        Some(Path::new("/opt/srt")),
        &path.display().to_string(),
        &dirs,
        fake,
    )
}

fn statuses(p: Option<&Probe>) -> Vec<(String, Status)> {
    checks(p, true)
        .into_iter()
        .map(|c| (c.id, c.status))
        .collect()
}

#[test]
fn plain_linux_and_other_systems_have_no_wsl_checks() {
    let bin = windows_path();
    let linux = system(false);
    let any = fake(true, Ok("reachable"));
    assert_eq!(run(&linux, bin.path(), &["/mnt/c/src"], &any), None);
    let wsl = system(true);
    let read = reader(&wsl);
    let on_mac = probe("macos", &on(&read, false), None, "", &[], &any);
    assert_eq!(on_mac, None);
    assert!(checks(None, true).is_empty());
    assert!(any.sandbox_runs.borrow().is_empty());
}

#[test]
fn in_wsl_a_blocked_interop_and_linux_repositories_are_ok() {
    let bin = windows_path();
    let wsl = system(true);
    let fake = fake(true, Ok("blocked"));
    let p = run(&wsl, bin.path(), &["/home/me/src/app"], &fake).unwrap();
    assert_eq!(p.interop, Interop::Blocked);
    assert_eq!(
        statuses(Some(&p)),
        [
            ("sandbox-wsl-interop".to_string(), Status::Ok),
            ("sandbox-wsl-repos".to_string(), Status::Ok),
        ]
    );
    // The test run hides exactly what the profiles hide and tries the Windows program it found.
    let runs = fake.sandbox_runs.borrow();
    let [(settings, command)] = &runs[..] else {
        panic!("{runs:?}");
    };
    let settings: serde_json::Value = serde_json::from_str(settings).unwrap();
    let read = reader(&wsl);
    let profiles = wsl::hidden(&read, &no_var);
    assert!(
        profiles.paths.contains(&PathBuf::from("/init")),
        "{profiles:?}"
    );
    assert_eq!(
        settings["filesystem"]["denyRead"],
        serde_json::json!(profiles.paths)
    );
    assert_eq!(settings["network"]["allowAllUnixSockets"], true);
    assert!(command.contains("env -u WSL_INTEROP"), "{command}");
    assert!(command.contains(&bin.path().join("cmd.exe").display().to_string()));
}

#[test]
fn a_reachable_interop_is_a_warning_that_says_what_to_do() {
    let bin = windows_path();
    let wsl = system(true);
    let p = run(&wsl, bin.path(), &[], &fake(true, Ok("reachable"))).unwrap();
    let [interop, _] = &checks(Some(&p), true)[..] else {
        panic!()
    };
    assert_eq!(interop.status, Status::Warning);
    assert!(
        interop.detail.contains("/etc/wsl.conf"),
        "{}",
        interop.detail
    );
    assert!(
        interop.detail.contains("wsl --shutdown"),
        "{}",
        interop.detail
    );
}

#[test]
fn interop_off_needs_no_test_run() {
    let bin = windows_path();
    // Turned off for the distribution: the handler is disabled.
    let mut off = system(true);
    off.insert(PathBuf::from(INTEROP[0]), "disabled\n".into());
    let fake_off = fake(true, Ok("reachable"));
    let p = run(&off, bin.path(), &[], &fake_off).unwrap();
    assert_eq!(p.interop, Interop::Off);
    // Registered, but `cmd.exe` does not start even outside.
    let wsl = system(true);
    let broken = fake(false, Ok("reachable"));
    assert_eq!(
        run(&wsl, bin.path(), &[], &broken).unwrap().interop,
        Interop::Off
    );
    assert_eq!(statuses(Some(&p))[0].1, Status::Ok);
    assert!(fake_off.sandbox_runs.borrow().is_empty());
    assert!(broken.sandbox_runs.borrow().is_empty());
}

#[test]
fn without_a_working_sandbox_or_cmd_exe_interop_is_not_tested() {
    let bin = windows_path();
    let wsl = system(true);
    let read = reader(&wsl);
    let fake = fake(true, Ok("blocked"));
    let path = bin.path().display().to_string();
    let p = probe("linux", &on(&read, false), None, &path, &[], &fake).unwrap();
    assert_eq!(p.interop, Interop::NotTested);
    let c = &checks(Some(&p), true)[0];
    assert_eq!(c.status, Status::Warning);
    assert!(c.detail.starts_with("not tested"), "{}", c.detail);

    let empty = tempfile::tempdir().unwrap();
    let p = run(&wsl, empty.path(), &[], &fake).unwrap();
    assert_eq!(p.interop, Interop::NoWindowsProgram);
    assert_eq!(checks(Some(&p), true)[0].status, Status::Warning);
}

#[test]
fn cmd_exe_is_found_on_a_windows_drive_without_the_windows_path() {
    let drive = tempfile::tempdir().unwrap();
    let system32 = drive.path().join("c/Windows/System32");
    std::fs::create_dir_all(&system32).unwrap();
    std::fs::write(system32.join("cmd.exe"), "").unwrap();
    let mut wsl = system(true);
    let mounts = format!("C: {}/c drvfs rw 0 0\n", drive.path().display());
    wsl.insert(PathBuf::from(MOUNTS), mounts);
    let empty = tempfile::tempdir().unwrap();
    let fake = fake(true, Ok("blocked"));
    assert_eq!(
        run(&wsl, empty.path(), &[], &fake).unwrap().interop,
        Interop::Blocked
    );
}

#[test]
fn a_failed_sandbox_run_says_why_but_not_in_the_bundle() {
    let bin = windows_path();
    let wsl = system(true);
    let p = run(
        &wsl,
        bin.path(),
        &[],
        &fake(true, Err("bwrap: /home/secret: denied")),
    )
    .unwrap();
    let text = |paths| checks(Some(&p), paths)[0].detail.clone();
    assert!(text(true).contains("bwrap: /home/secret"), "{}", text(true));
    assert!(!text(false).contains("secret"), "{}", text(false));
    assert_eq!(checks(Some(&p), true)[0].status, Status::Warning);
}

#[test]
fn repositories_on_a_windows_drive_are_a_warning_named_only_with_paths() {
    let bin = windows_path();
    let mut wsl = system(true);
    // A drive mounted outside `/mnt` (automount root `/`) counts as well.
    let mounts = format!("{WSL2_MOUNTS}D:\\134 /d 9p rw,aname=drvfs;path=D:\\ 0 0\n");
    wsl.insert(PathBuf::from(MOUNTS), mounts);
    let dirs = [
        "/home/me/src/api",
        "/mnt/c/Users/me/app",
        "/d/work/tool",
        "/mntx/ok",
    ];
    let p = run(&wsl, bin.path(), &dirs, &fake(true, Ok("blocked"))).unwrap();
    assert_eq!(p.hidden, ["/mnt/c/Users/me/app", "/d/work/tool"]);
    assert_eq!(p.on_windows, 2);
    let c = &checks(Some(&p), true)[1];
    assert_eq!(c.status, Status::Warning);
    assert!(
        c.detail.starts_with("2 of 4 space directories"),
        "{}",
        c.detail
    );
    assert!(c.detail.contains("/mnt/c/Users/me/app"), "{}", c.detail);
    assert!(c.detail.contains("on a Windows drive ("), "{}", c.detail);
    assert!(
        c.detail.contains("git on a Windows drive is slow"),
        "{}",
        c.detail
    );
    assert!(c.detail.contains("clone the repository"), "{}", c.detail);
    let hidden = &checks(Some(&p), false)[1].detail;
    assert!(!hidden.contains("/mnt/c/Users"), "{hidden}");
}

#[test]
fn a_linux_disk_under_mnt_is_hidden_but_not_called_a_windows_drive() {
    let bin = windows_path();
    let mut wsl = system(true);
    // `wsl --mount` and the user's own disks: ext4 under `/mnt`, hidden with all of it.
    let mounts = format!("{WSL2_MOUNTS}/dev/sdd /mnt/wsl/data ext4 rw 0 0\n");
    wsl.insert(PathBuf::from(MOUNTS), mounts);
    let dirs = ["/mnt/wsl/data/app", "/mnt/data/tool"];
    let p = run(&wsl, bin.path(), &dirs, &fake(true, Ok("blocked"))).unwrap();
    assert_eq!(p.on_windows, 0);
    let c = &checks(Some(&p), true)[1];
    assert_eq!(c.status, Status::Warning);
    assert!(c.detail.contains("lie under /mnt ("), "{}", c.detail);
    assert!(!c.detail.contains("Windows drive"), "{}", c.detail);

    let mixed = run(
        &wsl,
        bin.path(),
        &["/mnt/c/x", "/mnt/data/y"],
        &fake(true, Ok("blocked")),
    );
    let c = &checks(mixed.as_ref(), true)[1];
    assert!(
        c.detail.contains("on a Windows drive or under /mnt"),
        "{}",
        c.detail
    );
}

#[test]
fn with_the_sandbox_off_hidden_repositories_are_no_warning() {
    let bin = windows_path();
    let wsl = system(true);
    let fake = fake(true, Ok("blocked"));
    let p = run_with(&wsl, bin.path(), &["/mnt/c/app"], &fake, true).unwrap();
    let c = &checks(Some(&p), true)[1];
    assert_eq!(c.status, Status::Ok, "{}", c.detail);
    assert!(c.detail.contains("the sandbox is off"), "{}", c.detail);
}

#[test]
fn a_windows_mount_alone_counts_as_wsl_as_for_the_profiles() {
    // A systemd service: no Microsoft kernel name seen, no variable, but a drvfs mount.
    let bin = windows_path();
    let mut files = system(false);
    files.insert(PathBuf::from(MOUNTS), WSL2_MOUNTS.to_string());
    let p = run(
        &files,
        bin.path(),
        &["/mnt/c/app"],
        &fake(true, Ok("blocked")),
    );
    assert_eq!(p.map(|p| p.hidden), Some(vec!["/mnt/c/app".to_string()]));
}

#[test]
fn the_space_directories_come_from_the_cwd_and_the_task_repositories() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("server.json");
    std::fs::write(
        &file,
        r#"{"spaces":[
            {"id":"s1","cwd":"/mnt/c/a"},
            {"id":"s2","cwd":"/home/me/task","repos":[{"path":"/home/me/task/x"},{"path":"/mnt/d/y"}]},
            {"id":"s3","cwd":"/mnt/c/a"}
        ]}"#,
    )
    .unwrap();
    assert_eq!(
        space_dirs(&file),
        ["/home/me/task", "/home/me/task/x", "/mnt/c/a", "/mnt/d/y"]
    );
    assert!(space_dirs(&dir.path().join("missing.json")).is_empty());
}
