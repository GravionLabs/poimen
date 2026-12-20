//! Lookup and setup of `srt` with a fake fetcher and a fake release: the asset is a tar of a text
//! file that holds the version it "reports". Nothing runs it and nothing touches the network.

use std::sync::Mutex;

use super::*;

struct Release {
    archive: Vec<u8>,
    sums: String,
    urls: Mutex<Vec<String>>,
}

impl Fetch for Release {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        self.urls.lock().unwrap().push(url.to_owned());
        if url.ends_with("/SHA256SUMS") {
            Ok(self.sums.clone().into_bytes())
        } else {
            Ok(self.archive.clone())
        }
    }
}

/// The fake program "prints" the content of its file; `broken` fails to start.
fn version_of(program: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(program).map_err(|e| e.to_string())?;
    match text.trim() {
        "broken" => Err("No such file or directory (os error 2)".into()),
        _ => Ok(text),
    }
}

struct Fixture {
    dir: tempfile::TempDir,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("bin")).unwrap();
        Self { dir }
    }

    fn data(&self) -> PathBuf {
        self.dir.path().join("data")
    }

    fn root(&self) -> PathBuf {
        self.data().join("srt")
    }

    /// `PATH`: the fake `bin`, then the system's for `tar`.
    fn search_path(&self) -> String {
        format!("{}:/usr/bin:/bin", self.dir.path().join("bin").display())
    }

    fn on_path(&self, content: &str) -> PathBuf {
        let file = self.dir.path().join("bin").join("srt");
        std::fs::write(&file, content).unwrap();
        file
    }

    fn downloaded(&self, version: &str, content: &str) -> PathBuf {
        let dir = self.root().join(version);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("srt"), content).unwrap();
        dir.join("srt")
    }

    /// A release whose `srt-linux-x64.tar.gz` holds a file `name` with `content`.
    fn release(&self, name: &str, content: &str) -> Release {
        let stage = self.dir.path().join("release");
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(stage.join(name), content).unwrap();
        let tar = gui_path::command(Path::new("tar"))
            .arg("-C")
            .arg(&stage)
            .args(["-czf", "-", name])
            .output()
            .unwrap();
        assert!(tar.status.success());
        Release {
            sums: format!("{}  srt-linux-x64.tar.gz\n", sha256_hex(&tar.stdout)),
            archive: tar.stdout,
            urls: Mutex::default(),
        }
    }

    fn lookup(&self) -> Result<Srt, Missing> {
        lookup(
            "linux",
            Some(&self.data()),
            &self.search_path(),
            &version_of,
        )
    }

    fn setup_on(&self, os: &str, arch: &str, release: &Release) -> Result<Outcome, String> {
        setup(&Setup {
            os,
            arch,
            data_dir: Some(&self.data()),
            search_path: &self.search_path(),
            release: "1.2.3",
            fetch: release,
            version_of: &version_of,
        })
    }

    fn setup(&self, release: &Release) -> Result<Outcome, String> {
        self.setup_on("linux", "x86_64", release)
    }
}

#[test]
fn the_pinned_version_is_that_of_package_json() {
    let manifest: serde_json::Value =
        serde_json::from_str(include_str!("../../../../../package.json")).unwrap();
    assert_eq!(
        manifest["devDependencies"]["@anthropic-ai/sandbox-runtime"],
        PINNED_VERSION
    );
}

#[test]
fn the_platforms_are_those_of_the_release_assets() {
    assert_eq!(platform("linux", "x86_64"), Some("linux-x64"));
    assert_eq!(platform("linux", "aarch64"), Some("linux-arm64"));
    assert_eq!(platform("macos", "x86_64"), Some("macos-x64"));
    assert_eq!(platform("macos", "aarch64"), Some("macos-arm64"));
    assert_eq!(platform("linux", "riscv64"), None);
    assert_eq!(platform("windows", "x86_64"), None);
}

#[cfg(unix)]
#[test]
fn the_data_dir_follows_xdg_and_the_channel() {
    let dir = |xdg: Option<&str>, channel| {
        data_dir_from(xdg.map(Into::into), Some("/home/jo".into()), channel)
    };
    assert_eq!(
        dir(None, Channel::Stable),
        Some("/home/jo/.local/share/poimen".into())
    );
    assert_eq!(
        dir(Some("/data"), Channel::Rc),
        Some("/data/poimen-rc".into())
    );
    assert_eq!(
        dir(Some("relative"), Channel::Stable),
        Some("/home/jo/.local/share/poimen".into())
    );
    assert_eq!(data_dir_from(None, None, Channel::Stable), None);
}

#[test]
fn the_download_of_the_pinned_version_comes_before_the_path() {
    let f = Fixture::new();
    f.on_path(PINNED_VERSION);
    let path = f.downloaded(PINNED_VERSION, PINNED_VERSION);
    let srt = f.lookup().unwrap();
    assert_eq!((srt.path, srt.source), (path, Source::DataDir));
}

#[cfg(unix)]
#[test]
fn a_path_srt_counts_only_with_the_pinned_version() {
    let f = Fixture::new();
    f.downloaded("0.0.1", "0.0.1");
    let path = f.on_path(&format!("{PINNED_VERSION}\n"));
    let srt = f.lookup().unwrap();
    assert_eq!((srt.path, srt.source), (path.clone(), Source::Path));
    f.on_path("0.0.1");
    assert_eq!(
        f.lookup(),
        Err(Missing::WrongVersion {
            path,
            found: "0.0.1".into()
        })
    );
}

#[cfg(unix)]
#[test]
fn missing_names_why() {
    let f = Fixture::new();
    assert_eq!(f.lookup(), Err(Missing::NotFound));
    let path = f.downloaded(PINNED_VERSION, "broken");
    let why = f.lookup().unwrap_err();
    assert!(matches!(&why, Missing::DoesNotRun { path: p, .. } if *p == path));
    assert!(why.reason(true).contains("os error 2"));
    assert!(!why.reason(false).contains(&path.display().to_string()));
    // A working one on the PATH still serves.
    f.on_path(PINNED_VERSION);
    assert_eq!(f.lookup().unwrap().source, Source::Path);
}

#[test]
fn a_relative_path_entry_is_not_searched() {
    let found = lookup("linux", None, "src:.", &|_| Ok(PINNED_VERSION.into()));
    assert_eq!(found, Err(Missing::NotFound));
}

#[cfg(unix)]
#[test]
fn setup_downloads_checks_installs_and_removes_other_versions() {
    let f = Fixture::new();
    f.downloaded("0.0.1", "0.0.1");
    let release = f.release("srt", PINNED_VERSION);
    let target = f.root().join(PINNED_VERSION).join("srt");
    assert_eq!(
        f.setup(&release).unwrap(),
        Outcome::Installed {
            path: target.clone(),
            removed: vec!["0.0.1".into()]
        }
    );
    assert_eq!(
        *release.urls.lock().unwrap(),
        [
            format!("{RELEASES}/v1.2.3/SHA256SUMS"),
            format!("{RELEASES}/v1.2.3/srt-linux-x64.tar.gz"),
        ]
    );
    assert_eq!(f.lookup().unwrap().path, target);
    use std::os::unix::fs::PermissionsExt;
    let mode = std::fs::metadata(&target).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o755);
    let entries: Vec<_> = std::fs::read_dir(f.root())
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(entries, [PINNED_VERSION]);
}

#[cfg(unix)]
#[test]
fn a_broken_download_is_replaced() {
    let f = Fixture::new();
    f.downloaded(PINNED_VERSION, "broken");
    let release = f.release("srt", PINNED_VERSION);
    f.setup(&release).unwrap();
    assert_eq!(f.lookup().unwrap().source, Source::DataDir);
}

#[cfg(unix)]
#[test]
fn setup_with_a_matching_path_srt_downloads_nothing() {
    let f = Fixture::new();
    let path = f.on_path(PINNED_VERSION);
    let release = f.release("srt", PINNED_VERSION);
    assert_eq!(
        f.setup(&release).unwrap(),
        Outcome::Present(Srt {
            path,
            source: Source::Path
        })
    );
    assert!(release.urls.lock().unwrap().is_empty());
    assert!(!f.data().exists());
}

#[test]
fn a_wrong_checksum_installs_nothing() {
    let f = Fixture::new();
    let mut release = f.release("srt", PINNED_VERSION);
    release.archive.push(0);
    let error = f.setup(&release).unwrap_err();
    assert!(error.contains("does not match SHA256SUMS"), "{error}");
    assert!(!f.data().exists());
}

#[test]
fn an_asset_missing_from_the_sums_is_not_downloaded() {
    let f = Fixture::new();
    let mut release = f.release("srt", PINNED_VERSION);
    release.sums = format!("{}  other.tar.gz\n", "0".repeat(64));
    let error = f.setup(&release).unwrap_err();
    assert!(error.contains("lists no srt-linux-x64.tar.gz"), "{error}");
    assert_eq!(release.urls.lock().unwrap().len(), 1);
}

#[cfg(unix)]
#[test]
fn a_download_that_does_not_run_leaves_nothing_and_keeps_the_old_version() {
    for (name, content, why) in [
        ("srt", "broken", "does not run"),
        ("srt", "0.0.1", "is version 0.0.1"),
        ("other", PINNED_VERSION, "holds no srt"),
    ] {
        let f = Fixture::new();
        let release = f.release(name, content);
        let error = f.setup(&release).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(!f.root().exists(), "{error}");

        let old = f.downloaded("0.0.1", "0.0.1");
        f.setup(&release).unwrap_err();
        assert!(old.is_file());
        assert_eq!(std::fs::read_dir(f.root()).unwrap().count(), 1);
    }
}

#[test]
fn windows_has_no_srt_even_with_one_there() {
    let f = Fixture::new();
    f.downloaded(PINNED_VERSION, PINNED_VERSION);
    f.on_path(PINNED_VERSION);
    let found = lookup("windows", Some(&f.data()), &f.search_path(), &version_of);
    assert_eq!(found, Err(Missing::Unsupported));
    assert!(Missing::Unsupported.reason(false).contains("not available"));
}

#[test]
fn unsupported_targets_download_nothing() {
    let f = Fixture::new();
    let release = f.release("srt", PINNED_VERSION);
    for (os, arch) in [("windows", "x86_64"), ("linux", "riscv64")] {
        let error = f.setup_on(os, arch, &release).unwrap_err();
        assert!(error.contains("not available"), "{error}");
    }
    assert!(release.urls.lock().unwrap().is_empty());
}

#[test]
fn a_beta_has_nothing_to_download() {
    let f = Fixture::new();
    let release = f.release("srt", PINNED_VERSION);
    let error = setup(&Setup {
        os: "linux",
        arch: "x86_64",
        data_dir: Some(&f.data()),
        search_path: &f.search_path(),
        release: "1.2.3-beta001",
        fetch: &release,
        version_of: &version_of,
    })
    .unwrap_err();
    assert!(error.contains("beta"), "{error}");
    assert!(release.urls.lock().unwrap().is_empty());
}

#[cfg(unix)]
#[test]
fn a_later_path_entry_with_the_pinned_version_is_used() {
    let f = Fixture::new();
    f.on_path("0.0.1");
    let later = f.dir.path().join("later");
    std::fs::create_dir(&later).unwrap();
    std::fs::write(later.join("srt"), PINNED_VERSION).unwrap();
    let path = format!("{}:{}", f.search_path(), later.display());
    let srt = lookup("linux", None, &path, &version_of).unwrap();
    assert_eq!((srt.path, srt.source), (later.join("srt"), Source::Path));
}

#[cfg(unix)]
#[test]
fn relative_entries_are_dropped_from_the_path_of_tar_and_curl() {
    assert_eq!(
        gui_path::absolute_entries("bin:/usr/bin:.::/bin"),
        "/usr/bin:/bin"
    );
}

#[cfg(unix)]
#[test]
fn an_install_directory_of_a_killed_setup_is_removed_by_the_next() {
    let f = Fixture::new();
    let stale = f.root().join(".install-1-0");
    let running = f.root().join(format!(".install-1-{}", u128::MAX));
    std::fs::create_dir_all(&stale).unwrap();
    std::fs::create_dir(&running).unwrap();
    f.setup(&f.release("srt", PINNED_VERSION)).unwrap();
    assert!(!stale.exists());
    assert!(running.exists());
}

#[cfg(unix)]
#[test]
fn an_srt_that_hangs_on_version_is_killed() {
    use std::os::unix::fs::PermissionsExt;
    let f = Fixture::new();
    let program = f.on_path("#!/bin/sh\nexec tail -f /dev/null\n");
    std::fs::set_permissions(&program, PermissionsExt::from_mode(0o755)).unwrap();
    let run = || {
        run_version_within(
            &program,
            &f.search_path(),
            std::time::Duration::from_millis(100),
        )
    };
    // Another test that starts a process while the script is written inherits the file open for
    // writing until its own exec, and the start here fails with ETXTBSY (26) meanwhile.
    let busy = Err(std::io::Error::from_raw_os_error(26).to_string());
    let mut why = run();
    for _ in 0..100 {
        if why != busy {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        why = run();
    }
    assert_eq!(why, Err("`--version` did not finish in time".into()));
}
