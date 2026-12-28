//! The feature that makes the records of sandboxes empty is in no crate that ships. Each crate that
//! ships and has the feature in its tests includes this file with `#[path]` and is asked about
//! itself, so the check runs whenever its own dependencies change.

/// Makes `poimen_core::sandbox_roots::load` find nothing, so nothing a sandboxed agent wrote is
/// kept from running.
const FEATURE: &str = "poimen-core feature \"empty-sandbox-records\"";

/// What `cargo tree -e <edges>` prints for this crate, from what the build already downloaded.
fn tree(edges: &str) -> String {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    // The home of the user, not one of the test: cargo finds its downloads through it.
    let home = std::env::home_dir().unwrap();
    let out = crate::test_env::command(cargo, home)
        .args(["tree", "--locked", "--offline", "-e", edges])
        .args(["-p", env!("CARGO_PKG_NAME")])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .unwrap();
    let errors = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "cargo tree: {errors}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

#[test]
fn the_feature_for_empty_sandbox_records_is_only_in_the_tests() {
    let tests = tree("features");
    assert!(tests.contains(FEATURE), "the tests lack {FEATURE}");
    let shipped = tree("features,no-dev");
    assert!(
        !shipped.contains(FEATURE),
        "name {FEATURE} only in [dev-dependencies]"
    );
}
