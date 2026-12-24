//! The secrets of a start: which `srt` masks for which hosts, and their values read with a fake
//! `op` for the engine's process only.

use std::os::unix::fs::PermissionsExt;

use crate::sandbox::secrets::environment;

use super::*;

/// An `op` that answers `read --no-newline <reference>` as 1Password's does.
const FAKE_OP: &str = r#"#!/bin/sh
if [ "$1 $2" != "read --no-newline" ]; then
  echo "[ERROR] 2026/12/20 10:00:00 unexpected arguments: $*" >&2; exit 2
fi
case "$3" in
  op://v/GH_TOKEN/f) printf 'ghp-value-1' ;;
  op://v/ART_TOKEN/f) printf 'art-value-2' ;;
  op://v/EMPTY/f) ;;
  op://v/LOCKED/f)
    echo "[ERROR] 2026/12/20 10:00:00 authorization prompt dismissed, please try again" >&2
    exit 1 ;;
  *) echo "[ERROR] 2026/12/20 10:00:00 could not read secret '$3': no item found" >&2; exit 1 ;;
esac
"#;

/// A directory with the fake `op`, as a search path.
fn op_dir(d: &Dirs, dir: &str) -> String {
    let dir = d.root.join(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let op = dir.join("op");
    std::fs::write(&op, FAKE_OP).unwrap();
    std::fs::set_permissions(&op, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir.display().to_string()
}

fn given(secrets: &[&str]) -> Wrapped {
    Wrapped {
        env: BTreeMap::from([("RUSTC_WRAPPER".to_owned(), String::new())]),
        secrets: secrets
            .iter()
            .map(|env| secret(env, &["h.example.com"]))
            .collect(),
        ..Wrapped::default()
    }
}

#[test]
fn a_secret_is_masked_for_the_terminated_hosts_it_covers_only() {
    let mut d = Dirs::new();
    d.secrets = vec![
        secret("GH_TOKEN", &["api.github.com"]),
        // Covers the user's host artifactory.example.com.
        secret("ART_TOKEN", &["*.example.com", "unlisted.example.org"]),
        // No host of it is reached.
        secret("NONE_TOKEN", &["unlisted.example.org"]),
    ];
    let wrapped = d
        .wrap(&d.engine("linux"), Profile::Worktree, "repo")
        .unwrap();
    let settings: Value =
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap();
    assert_eq!(
        settings["credentials"],
        json!({"envVars": [
            {"name": "GH_TOKEN", "mode": "mask", "injectHosts": ["api.github.com"]},
            {"name": "ART_TOKEN", "mode": "mask", "injectHosts": ["artifactory.example.com"]},
        ]})
    );
    assert_eq!(wrapped.secrets, d.secrets[..2]);
}

#[test]
fn a_secret_whose_host_stays_tunnelled_or_unreached_is_not_given() {
    let fixture = Dirs::new();
    let argv = ["claude".to_owned()];
    let hosts = [
        "*.jfrog.io".to_owned(),
        "secret.example.net:8443".to_owned(),
    ];
    let secrets = [
        // `*.jfrog.io` is wider, so it stays tunnelled and nothing could be injected.
        secret("JF_TOKEN", &["a.jfrog.io"]),
        secret("NET_TOKEN", &["secret.example.net"]),
    ];
    let engine = fixture.engine("linux");
    let cwd = fixture.root.join("repo");
    let start = |profile| SandboxStart {
        profile,
        id: "s6",
        argv: &argv,
        cwd: &cwd,
        env: &fixture.env,
        harness: "none",
        socket: Some(Path::new("/run/poimen/box/b1/s")),
        server_dir: Some(Path::new("/run/poimen")),
        root: None,
        events_dir: None,
        write: &[],
        hosts: &hosts,
        secrets: &secrets,
        denials: None,
    };
    let wrapped = wrap(&engine, &start(Profile::Worktree)).unwrap();
    let settings: Value =
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap();
    // The injected host carries no port, as srt wants it.
    assert_eq!(
        settings["credentials"],
        json!({"envVars": [
            {"name": "NET_TOKEN", "mode": "mask", "injectHosts": ["secret.example.net"]},
        ]})
    );
    assert_eq!(wrapped.secrets, secrets[1..]);

    let wrapped = wrap(&engine, &start(Profile::Offline)).unwrap();
    let settings: Value =
        serde_json::from_slice(&std::fs::read(&wrapped.files[0]).unwrap()).unwrap();
    assert_eq!(settings.get("credentials"), None);
    assert_eq!(wrapped.secrets, []);
}

#[test]
fn the_values_reach_the_engines_environment_and_nothing_the_command_is_given() {
    let mut d = Dirs::new();
    d.secrets = vec![
        secret("GH_TOKEN", &["api.github.com"]),
        secret("ART_TOKEN", &["artifactory.example.com"]),
    ];
    let wrapped = d
        .wrap(&d.engine("linux"), Profile::Worktree, "repo")
        .unwrap();
    let env = environment(&wrapped, &op_dir(&d, "op-bin"), false).unwrap();
    assert_eq!(
        env,
        BTreeMap::from([
            ("ART_TOKEN".to_owned(), "art-value-2".to_owned()),
            ("GH_TOKEN".to_owned(), "ghp-value-1".to_owned()),
            ("RUSTC_WRAPPER".to_owned(), String::new()),
        ])
    );
    let settings = std::fs::read_to_string(&wrapped.files[0]).unwrap();
    let typed = format!("{:?} {:?}", wrapped.argv, wrapped.env);
    for value in ["ghp-value-1", "art-value-2"] {
        assert!(!settings.contains(value) && !typed.contains(value));
    }
}

#[test]
fn a_secret_that_cannot_be_read_names_its_reference_and_the_cause() {
    let d = Dirs::new();
    let op = op_dir(&d, "op-bin");
    for (secrets, path, error) in [
        (
            &["GH_TOKEN"][..],
            d.path("bin"),
            "secret op://v/GH_TOKEN/f: op (the 1Password CLI) is not on the PATH",
        ),
        (
            &["LOCKED"],
            op.clone(),
            "secret op://v/LOCKED/f: op: authorization prompt dismissed, please try again",
        ),
        (
            &["GH_TOKEN", "GONE"],
            op.clone(),
            "secret op://v/GONE/f: op: could not read secret 'op://v/GONE/f': no item found",
        ),
        (
            &["EMPTY"],
            op.clone(),
            "secret op://v/EMPTY/f: op returned an empty value",
        ),
    ] {
        assert_eq!(
            environment(&given(secrets), &path, false).unwrap_err(),
            error
        );
    }
}

/// A directory with the Windows CLI `op.exe` as `script`, as a search path.
fn op_exe_dir(d: &Dirs, script: &str) -> String {
    let dir = d.root.join("windows");
    std::fs::create_dir_all(&dir).unwrap();
    let op = dir.join("op.exe");
    std::fs::write(&op, script).unwrap();
    std::fs::set_permissions(&op, std::fs::Permissions::from_mode(0o755)).unwrap();
    dir.display().to_string()
}

#[test]
fn in_wsl_without_a_linux_op_the_windows_op_exe_reads_the_secret() {
    let d = Dirs::new();
    let path = op_exe_dir(&d, FAKE_OP);
    let env = environment(&given(&["GH_TOKEN"]), &path, true).unwrap();
    assert_eq!(env["GH_TOKEN"], "ghp-value-1");
}

#[test]
fn in_wsl_a_linux_op_wins_over_an_earlier_op_exe() {
    let d = Dirs::new();
    let windows = op_exe_dir(&d, "#!/bin/sh\nprintf 'from-op-exe'\n");
    let path = format!("{windows}:{}", op_dir(&d, "op-bin"));
    let env = environment(&given(&["GH_TOKEN"]), &path, true).unwrap();
    assert_eq!(env["GH_TOKEN"], "ghp-value-1");
}

#[test]
fn outside_wsl_op_exe_is_never_tried() {
    let d = Dirs::new();
    let path = op_exe_dir(&d, FAKE_OP);
    assert_eq!(
        environment(&given(&["GH_TOKEN"]), &path, false).unwrap_err(),
        "secret op://v/GH_TOKEN/f: op (the 1Password CLI) is not on the PATH"
    );
}

#[test]
fn in_wsl_a_missing_or_failing_op_exe_is_named_with_the_cause() {
    let d = Dirs::new();
    let windows = op_exe_dir(&d, FAKE_OP);
    for (secret, path, error) in [
        (
            "GH_TOKEN",
            d.path("bin"),
            "secret op://v/GH_TOKEN/f: op or op.exe (the 1Password CLI) is not on the PATH",
        ),
        (
            "LOCKED",
            windows,
            "secret op://v/LOCKED/f: op.exe: authorization prompt dismissed, please try again",
        ),
    ] {
        assert_eq!(
            environment(&given(&[secret]), &path, true).unwrap_err(),
            error
        );
    }
}

#[test]
fn without_secrets_no_op_is_asked() {
    let d = Dirs::new();
    let env = environment(&given(&[]), &d.path("bin"), false).unwrap();
    assert_eq!(
        env,
        BTreeMap::from([("RUSTC_WRAPPER".to_owned(), String::new())])
    );
}

#[test]
fn the_op_program_on_the_path_is_not_readable_inside() {
    let d = Dirs::new();
    // `bin/op` is a link to the real program elsewhere.
    op_dir(&d, "opt/1password");
    std::fs::create_dir_all(d.root.join("bin")).unwrap();
    std::os::unix::fs::symlink(d.root.join("opt/1password/op"), d.root.join("bin/op")).unwrap();
    let settings = d.settings(&d.engine("linux"), Profile::Worktree, "repo");
    let deny = strings(&settings["filesystem"]["denyRead"]);
    for path in [d.path("bin/op"), d.path("opt/1password/op")] {
        assert!(deny.contains(&path.as_str()), "{path} in {deny:?}");
    }
}

#[test]
fn a_secret_cannot_replace_a_variable_of_the_engine() {
    let mut d = Dirs::new();
    d.secrets = vec![secret("RUSTC_WRAPPER", &["api.github.com"])];
    let why = d
        .wrap(&d.engine("linux"), Profile::Worktree, "repo")
        .unwrap_err();
    assert_eq!(
        why,
        "secret op://v/RUSTC_WRAPPER/f: RUSTC_WRAPPER is a variable of the sandbox itself"
    );
    assert!(!d.root.join("state/sandbox/s1.json").exists());
}
