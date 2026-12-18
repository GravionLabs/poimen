//! The pinned version of `srt` (ADR 0044): the exact devDependency of the root `package.json`,
//! which the release compiles into the `srt-<platform>.tar.gz` assets.

use std::path::PathBuf;

const PACKAGE: &str = "@anthropic-ai/sandbox-runtime";

fn main() {
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo");
    let file = PathBuf::from(manifest_dir).join("../../../package.json");
    println!("cargo:rerun-if-changed={}", file.display());
    let text = std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", file.display()));
    let manifest: serde_json::Value = serde_json::from_str(&text).expect("package.json is JSON");
    let version = manifest["devDependencies"][PACKAGE]
        .as_str()
        .unwrap_or_else(|| panic!("package.json has no devDependency {PACKAGE}"));
    assert!(
        version.starts_with(|c: char| c.is_ascii_digit()),
        "{PACKAGE} must be pinned to one version, not {version:?}"
    );
    println!("cargo:rustc-env=POIMEN_SRT_VERSION={version}");
}
