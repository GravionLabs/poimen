//! The store of `devices.rs`: the key and device files, revoke and the live sessions.

use std::sync::atomic::AtomicUsize;

use super::*;
use crate::test_dir::TestDir;

/// `server.json` in a not yet existing `state` directory of `dir`.
fn state_file(dir: &TestDir) -> PathBuf {
    dir.join("state").join("server.json")
}

fn load(dir: &TestDir) -> Arc<Devices> {
    Arc::new(Devices::load(&state_file(dir), |_| {}))
}

fn device_key(byte: u8) -> PublicKey {
    PublicKey::from_bytes(&[byte; 32]).unwrap()
}

/// A fake session of `device_id` that counts how often it was closed.
fn fake_session(devices: &Arc<Devices>, device_id: &str) -> (SessionGuard, Arc<AtomicUsize>) {
    let closed = Arc::new(AtomicUsize::new(0));
    let counter = Arc::clone(&closed);
    let guard = devices
        .open_session(
            device_id,
            Box::new(move || {
                counter.fetch_add(1, Ordering::SeqCst);
            }),
        )
        .unwrap_or_else(|(_, m)| panic!("{m}"));
    (guard, closed)
}

#[cfg(unix)]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[cfg(unix)]
#[test]
fn the_key_and_the_device_list_are_0600_in_a_0700_directory() {
    let dir = TestDir::new("devices-mode");
    let devices = load(&dir);
    devices.server_key().unwrap();
    devices.add("phone", device_key(1)).unwrap();

    assert_eq!(mode(&dir.join("state")), 0o700);
    assert_eq!(mode(&dir.join("state").join("server-key")), 0o600);
    assert_eq!(mode(&dir.join("state").join("devices.json")), 0o600);
}

#[test]
fn the_key_is_created_once_and_read_again_by_the_next_server() {
    let dir = TestDir::new("devices-key");
    let first = load(&dir).server_key().unwrap().public();
    let again = load(&dir).server_key().unwrap().public();
    assert_eq!(again, first);
}

#[test]
fn a_damaged_key_file_is_an_error_and_is_never_replaced() {
    let dir = TestDir::new("devices-bad-key");
    let path = dir.join("state").join("server-key");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "not a key").unwrap();

    assert!(load(&dir).server_key().is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), "not a key");
}

#[test]
fn a_device_is_stored_without_approvals_and_read_again() {
    let dir = TestDir::new("devices-add");
    let device = load(&dir).add("  Pixel  ", device_key(2)).unwrap();
    assert!(device.id.starts_with("dev-"), "{}", device.id);

    let listed = load(&dir).list();
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].name, "Pixel");
    assert_eq!(
        listed[0].public_key,
        "AgICAgICAgICAgICAgICAgICAgICAgICAgICAgICAgI="
    );
    assert!(!listed[0].allow_approvals);
    // Written whole through a temp file, which is gone.
    assert!(!dir.join("state").join("devices.json.tmp").exists());
}

#[test]
fn a_key_is_paired_only_once() {
    let dir = TestDir::new("devices-twice");
    let devices = load(&dir);
    devices.add("a", device_key(3)).unwrap();
    let err = devices.add("b", device_key(3)).unwrap_err();
    assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(devices.list().len(), 1);
}

#[test]
fn a_revoke_closes_the_sessions_of_that_device_only_and_it_cannot_open_one_again() {
    let dir = TestDir::new("devices-revoke");
    let devices = load(&dir);
    let phone = devices.add("phone", device_key(4)).unwrap();
    let tablet = devices.add("tablet", device_key(5)).unwrap();
    let (_a, phone_a) = fake_session(&devices, &phone.id);
    let (_b, phone_b) = fake_session(&devices, &phone.id);
    let (_c, tablet_c) = fake_session(&devices, &tablet.id);

    assert_eq!(devices.revoke(&phone.id).unwrap(), Some(2));

    assert_eq!(phone_a.load(Ordering::SeqCst), 1);
    assert_eq!(phone_b.load(Ordering::SeqCst), 1);
    assert_eq!(tablet_c.load(Ordering::SeqCst), 0);
    assert!(!devices.is_paired(&phone.id));
    let refused = devices
        .open_session(&phone.id, Box::new(|| {}))
        .err()
        .unwrap();
    assert_eq!(refused.0, ErrorCode::NotAllowed);
    // Also for the next server.
    assert_eq!(load(&dir).list(), vec![devices.list()[0].clone()]);
    assert_eq!(devices.revoke(&phone.id).unwrap(), None);
}

#[test]
fn an_ended_session_is_not_closed_by_a_later_revoke() {
    let dir = TestDir::new("devices-ended");
    let devices = load(&dir);
    let phone = devices.add("phone", device_key(6)).unwrap();
    let (guard, closed) = fake_session(&devices, &phone.id);
    drop(guard);

    assert_eq!(devices.revoke(&phone.id).unwrap(), Some(0));
    assert_eq!(closed.load(Ordering::SeqCst), 0);
}

#[test]
fn a_session_notes_when_the_device_was_seen() {
    let dir = TestDir::new("devices-seen");
    let devices = load(&dir);
    let phone = devices.add("phone", device_key(7)).unwrap();
    assert_eq!(phone.last_seen, None);
    let _session = fake_session(&devices, &phone.id);
    assert!(load(&dir).list()[0].last_seen.is_some());
}

#[test]
fn allow_approvals_is_changed_and_stored() {
    let dir = TestDir::new("devices-set");
    let devices = load(&dir);
    let phone = devices.add("phone", device_key(8)).unwrap();

    let changed = devices.set_allow_approvals(&phone.id, true).unwrap();
    assert!(changed.unwrap().allow_approvals);
    assert!(load(&dir).list()[0].allow_approvals);
    assert_eq!(devices.set_allow_approvals("dev-none", true).unwrap(), None);
}

#[test]
fn an_unreadable_device_list_pairs_nothing_and_is_left_as_it_is() {
    let dir = TestDir::new("devices-unreadable");
    let path = dir.join("state").join("devices.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text = r#"{"version":1,"devices":[{"id":"dev-1","name":"x"#;
    fs::write(&path, text).unwrap();
    let mut logged = Vec::new();
    let devices = Arc::new(Devices::load(&state_file(&dir), |m| {
        logged.push(m.to_string())
    }));

    assert!(devices.list().is_empty());
    assert!(!devices.is_paired("dev-1"));
    assert!(devices.add("phone", device_key(9)).is_err());
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
    assert_eq!(logged.len(), 1, "{logged:?}");
}

#[test]
fn a_newer_device_list_pairs_nothing() {
    let dir = TestDir::new("devices-newer");
    let path = dir.join("state").join("devices.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let text =
        r#"{"version":2,"devices":[{"id":"dev-1","name":"x","public_key":"k","paired_at":1}]}"#;
    fs::write(&path, text).unwrap();

    let devices = load(&dir);
    assert!(!devices.is_paired("dev-1"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);
}
