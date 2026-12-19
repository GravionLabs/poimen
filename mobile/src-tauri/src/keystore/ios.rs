//! The key store of iOS: one generic password in the Keychain, readable only while the device is
//! unlocked and only on this device (`kSecAttrAccessibleWhenUnlockedThisDeviceOnly`), so it goes
//! into no backup and no device transfer.
//!
//! The logic is generic over [`Keychain`], so it is tested with a fake on every platform; the
//! binding to `security-framework` compiles only on Apple targets and is built by the iOS build.

#![cfg_attr(not(target_os = "ios"), allow(dead_code))]

use super::{KeySlot, Stored};

/// The service of the item: the app's identifier.
const SERVICE: &str = "dev.gravionlabs.poimen.mobile";
/// The account of the item.
const ACCOUNT: &str = "device-key";

/// When the item can be read (`kSecAttrAccessible…`). A mode without `ThisDeviceOnly` would put
/// the key into backups and device transfers: none is offered here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Accessible {
    WhenUnlockedThisDeviceOnly,
}

/// The mode of the device key's item.
const ACCESSIBLE: Accessible = Accessible::WhenUnlockedThisDeviceOnly;

/// The one item of the device key. Error texts never contain the key.
pub trait Keychain: Send + Sync {
    fn find(&self) -> Result<Option<Vec<u8>>, String>;
    /// Adds the item, readable as `accessible` says.
    fn add(&self, secret: &[u8], accessible: Accessible) -> Result<(), String>;
    /// Deleting an item that is not stored succeeds.
    fn delete(&self) -> Result<(), String>;
}

pub struct KeychainSlot<K>(pub K);

impl<K: Keychain> KeySlot for KeychainSlot<K> {
    fn load(&self) -> Result<Stored, String> {
        Ok(match self.0.find()? {
            None => Stored::Missing,
            Some(bytes) => String::from_utf8(bytes).map_or(Stored::Unreadable, Stored::Key),
        })
    }

    fn store(&self, key: &str) -> Result<(), String> {
        // Delete, then add: an update would keep the accessibility of an older item.
        self.0.delete()?;
        self.0.add(key.as_bytes(), ACCESSIBLE)
    }
}

/// The iOS Keychain through `security-framework`.
#[cfg(target_vendor = "apple")]
pub struct IosKeychain;

#[cfg(target_vendor = "apple")]
mod apple {
    use security_framework::access_control::{ProtectionMode, SecAccessControl};
    use security_framework::passwords::{
        PasswordOptions, delete_generic_password_options, generic_password,
        set_generic_password_options,
    };

    use super::{ACCOUNT, Accessible, Keychain, SERVICE};

    /// `errSecItemNotFound`.
    const NOT_FOUND: i32 = -25300;

    fn options() -> PasswordOptions {
        PasswordOptions::new_generic_password(SERVICE, ACCOUNT)
    }

    fn protection(accessible: Accessible) -> ProtectionMode {
        match accessible {
            Accessible::WhenUnlockedThisDeviceOnly => {
                ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly
            }
        }
    }

    /// Runs on an Apple target only (the iOS build).
    #[cfg(test)]
    #[test]
    fn the_mode_maps_to_its_keychain_constant() {
        assert!(matches!(
            protection(Accessible::WhenUnlockedThisDeviceOnly),
            ProtectionMode::AccessibleWhenUnlockedThisDeviceOnly
        ));
    }

    /// The text of a Keychain error: its code only, never a message that could quote a value.
    fn failed(action: &str, code: i32) -> String {
        format!("the iOS Keychain could not {action} the device key ({code})")
    }

    impl Keychain for super::IosKeychain {
        fn find(&self) -> Result<Option<Vec<u8>>, String> {
            match generic_password(options()) {
                Ok(bytes) => Ok(Some(bytes)),
                Err(e) if e.code() == NOT_FOUND => Ok(None),
                Err(e) => Err(failed("read", e.code())),
            }
        }

        fn add(&self, secret: &[u8], accessible: Accessible) -> Result<(), String> {
            let access = SecAccessControl::create_with_protection(Some(protection(accessible)), 0)
                .map_err(|e| failed("protect", e.code()))?;
            let mut options = options();
            options.set_access_control(access);
            set_generic_password_options(secret, options).map_err(|e| failed("store", e.code()))
        }

        fn delete(&self) -> Result<(), String> {
            match delete_generic_password_options(options()) {
                Err(e) if e.code() != NOT_FOUND => Err(failed("delete", e.code())),
                _ => Ok(()),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    use poimen_link::StaticKey;

    use crate::keystore::{DeviceKeyStore, PlatformKeyStore};

    /// The Keychain in memory, with its refusal of a second item.
    #[derive(Default)]
    struct FakeKeychain {
        item: Mutex<Option<Vec<u8>>>,
        accessible: Mutex<Option<Accessible>>,
        find_fails: bool,
        calls: Mutex<Vec<&'static str>>,
    }

    impl Keychain for FakeKeychain {
        fn find(&self) -> Result<Option<Vec<u8>>, String> {
            self.calls.lock().unwrap().push("find");
            if self.find_fails {
                return Err("the iOS Keychain could not read the device key (-25308)".into());
            }
            Ok(self.item.lock().unwrap().clone())
        }

        fn add(&self, secret: &[u8], accessible: Accessible) -> Result<(), String> {
            self.calls.lock().unwrap().push("add");
            *self.accessible.lock().unwrap() = Some(accessible);
            let mut item = self.item.lock().unwrap();
            if item.is_some() {
                return Err("errSecDuplicateItem".into());
            }
            *item = Some(secret.to_vec());
            Ok(())
        }

        fn delete(&self) -> Result<(), String> {
            self.calls.lock().unwrap().push("delete");
            *self.item.lock().unwrap() = None;
            Ok(())
        }
    }

    fn holding(item: &[u8]) -> FakeKeychain {
        FakeKeychain {
            item: Mutex::new(Some(item.to_vec())),
            ..FakeKeychain::default()
        }
    }

    #[test]
    fn a_stored_item_is_the_key() {
        let slot = KeychainSlot(holding(b"k1"));
        assert!(slot.load() == Ok(Stored::Key("k1".into())));
    }

    #[test]
    fn no_item_is_a_missing_key() {
        let slot = KeychainSlot(FakeKeychain::default());
        assert!(slot.load() == Ok(Stored::Missing));
    }

    #[test]
    fn an_item_that_is_no_text_is_unreadable() {
        let slot = KeychainSlot(holding(&[0xff, 0xfe]));
        assert!(slot.load() == Ok(Stored::Unreadable));
    }

    #[test]
    fn a_failed_read_is_an_error() {
        let slot = KeychainSlot(FakeKeychain {
            find_fails: true,
            ..FakeKeychain::default()
        });
        assert!(slot.load().is_err());
    }

    #[test]
    fn storing_replaces_the_item() {
        let slot = KeychainSlot(holding(b"old"));
        slot.store("new").unwrap();
        assert_eq!(slot.0.item.lock().unwrap().as_deref(), Some(&b"new"[..]));
        assert_eq!(*slot.0.calls.lock().unwrap(), ["delete", "add"]);
    }

    #[test]
    fn the_item_is_readable_only_while_unlocked_on_this_device() {
        let slot = KeychainSlot(FakeKeychain::default());
        slot.store("k1").unwrap();
        assert_eq!(
            *slot.0.accessible.lock().unwrap(),
            Some(Accessible::WhenUnlockedThisDeviceOnly)
        );
    }

    #[test]
    fn the_key_store_keeps_the_key_in_the_keychain() {
        let first = PlatformKeyStore::new(KeychainSlot(FakeKeychain::default()));
        let key = first.device_key().unwrap();
        let item = first.slot.0.item.lock().unwrap().clone().unwrap();
        let second = PlatformKeyStore::new(KeychainSlot(holding(&item)));
        assert_eq!(second.device_key().unwrap().public(), key.public());
        assert_eq!(*second.slot.0.calls.lock().unwrap(), ["find"]);
    }

    #[test]
    fn an_unreadable_item_is_replaced_by_a_new_key() {
        let store = PlatformKeyStore::new(KeychainSlot(holding(&[0xff])));
        let key = store.device_key().unwrap();
        let item = store.slot.0.item.lock().unwrap().clone().unwrap();
        let text = String::from_utf8(item).unwrap();
        assert_eq!(
            StaticKey::from_file_text(&text).unwrap().public(),
            key.public()
        );
    }

    #[test]
    fn a_locked_keychain_keeps_its_item() {
        let store = PlatformKeyStore::new(KeychainSlot(FakeKeychain {
            item: Mutex::new(Some(b"k1".to_vec())),
            find_fails: true,
            ..FakeKeychain::default()
        }));
        assert!(store.device_key().is_err());
        assert_eq!(*store.slot.0.calls.lock().unwrap(), ["find"]);
    }
}
