//! `poimen sandbox setup` with a fake fetcher and a fake release (no network). Unix only.
#![cfg(unix)]

use std::path::Path;

use poimen_console::sandbox_setup;
use poimen_core::release_download::{Fetch, sha256_hex};
use poimen_core::sandbox_runtime::{PINNED_VERSION, Setup};

struct Release(Vec<u8>);

impl Fetch for Release {
    fn get(&self, url: &str) -> Result<Vec<u8>, String> {
        Ok(if url.ends_with("/SHA256SUMS") {
            format!("{}  srt-linux-x64.tar.gz\n", sha256_hex(&self.0)).into_bytes()
        } else {
            self.0.clone()
        })
    }
}

#[test]
fn setup_says_what_it_installed_and_then_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("srt"), PINNED_VERSION).unwrap();
    let tar = crate::test_env::command(Path::new("tar"), dir.path())
        .arg("-C")
        .arg(dir.path())
        .args(["-czf", "-", "srt"])
        .output()
        .unwrap();
    let release = Release(tar.stdout);
    let data = dir.path().join("data");
    let version_of = |p: &Path| std::fs::read_to_string(p).map_err(|e| e.to_string());
    let run = || {
        let mut out = Vec::new();
        sandbox_setup::run(
            &Setup {
                os: "linux",
                arch: "x86_64",
                data_dir: Some(&data),
                search_path: "/usr/bin:/bin",
                release: "1.2.3",
                fetch: &release,
                version_of: &version_of,
            },
            &mut out,
        )
        .unwrap();
        String::from_utf8(out).unwrap()
    };
    let target = data.join("srt").join(PINNED_VERSION).join("srt");
    let target = target.display();
    assert_eq!(run(), format!("installed srt {PINNED_VERSION}: {target}\n"));
    assert_eq!(
        run(),
        format!("srt {PINNED_VERSION} already installed: {target}\n")
    );
}
