//! Where the device key lives (ADR 0037): in the platform's key store, the Android Keystore
//! (`android`) or the iOS Keychain (`ios`), so a paired phone stays paired after a restart and the
//! key lies in no app file and no backup. Elsewhere, and in the tests, it is kept in memory.
//!
//! [`PlatformKeyStore`] holds the logic of both platforms, generic over a [`KeySlot`], so it is
//! tested with fakes on every platform; the bindings compile only on their targets.
//!
//! No error and no log line carries the key or a text of the platform that could quote it.

mod android;
mod ios;

use std::sync::{Arc, Mutex};

use poimen_link::{KeyError, StaticKey};

/// The one key pair of this device, the same for every machine it pairs with.
/// Both calls may wait for the platform's key store: call them off the async runtime.
pub trait DeviceKeyStore: Send + Sync {
    /// The stored device key, never a new one: `None` when there is none or it cannot be read,
    /// and then the machines paired with the old key must pair again.
    fn stored_key(&self) -> Result<Option<StaticKey>, KeyError>;
    /// The device key; made and stored when there is none or it cannot be read.
    fn device_key(&self) -> Result<StaticKey, KeyError>;
}

/// A key that lives as long as the app.
#[derive(Default)]
pub struct MemoryKeyStore {
    key: Mutex<Option<StaticKey>>,
}

impl DeviceKeyStore for MemoryKeyStore {
    fn stored_key(&self) -> Result<Option<StaticKey>, KeyError> {
        Ok(self.key.lock().unwrap_or_else(|e| e.into_inner()).clone())
    }

    fn device_key(&self) -> Result<StaticKey, KeyError> {
        let mut key = self.key.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(key) = key.as_ref() {
            return Ok(key.clone());
        }
        let created = StaticKey::generate()?;
        *key = Some(created.clone());
        Ok(created)
    }
}

/// What the platform's key store holds.
#[derive(PartialEq, Eq)]
pub enum Stored {
    /// The key as [`StaticKey::to_file_text`] wrote it.
    Key(String),
    Missing,
    /// There is an entry, and it cannot be decrypted (its Keystore key is gone, the app's data
    /// was restored on another device) or read.
    Unreadable,
}

/// The one entry of the platform's key store that holds the device key. Error texts are fixed:
/// they never quote the key.
pub trait KeySlot: Send + Sync {
    fn load(&self) -> Result<Stored, String>;
    /// Replaces the entry with `key`.
    fn store(&self, key: &str) -> Result<(), String>;
}

/// The device key in a [`KeySlot`], read once and then kept for the run of the app.
pub struct PlatformKeyStore<S> {
    slot: S,
    key: Mutex<Option<StaticKey>>,
}

impl<S: KeySlot> PlatformKeyStore<S> {
    pub fn new(slot: S) -> Self {
        Self {
            slot,
            key: Mutex::default(),
        }
    }
}

impl<S: KeySlot> PlatformKeyStore<S> {
    /// The key in the slot; `None` for no key and for one that cannot be read or is no key.
    /// A store that fails to answer may still hold a good key: that is an error, never `None`,
    /// so it is never a reason to replace the key and lose every pairing.
    fn load(&self) -> Result<Option<StaticKey>, KeyError> {
        Ok(match self.slot.load().map_err(KeyError::Crypto)? {
            Stored::Key(text) => StaticKey::from_file_text(&text).ok(),
            Stored::Missing | Stored::Unreadable => None,
        })
    }
}

impl<S: KeySlot> DeviceKeyStore for PlatformKeyStore<S> {
    fn stored_key(&self) -> Result<Option<StaticKey>, KeyError> {
        let mut key = self.key.lock().unwrap_or_else(|e| e.into_inner());
        if key.is_none() {
            *key = self.load()?;
        }
        Ok(key.clone())
    }

    fn device_key(&self) -> Result<StaticKey, KeyError> {
        // Held across the platform's calls: two first calls must not make two keys.
        let mut key = self.key.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(key) = key.as_ref() {
            return Ok(key.clone());
        }
        if let Some(found) = self.load()? {
            *key = Some(found.clone());
            return Ok(found);
        }
        let created = StaticKey::generate()?;
        // Only a stored key is used: a key in memory alone would pair a machine for this run.
        self.slot
            .store(&created.to_file_text())
            .map_err(KeyError::Crypto)?;
        *key = Some(created.clone());
        Ok(created)
    }
}

/// Registers what the key store of the platform needs in the app: the Android plugin.
pub fn with_platform_plugin(builder: tauri::Builder<tauri::Wry>) -> tauri::Builder<tauri::Wry> {
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    builder
}

/// The key store of the platform the app runs on.
pub fn platform() -> Arc<dyn DeviceKeyStore> {
    #[cfg(target_os = "android")]
    return Arc::new(PlatformKeyStore::new(android::AndroidSlot(
        android::PluginBridge,
    )));
    #[cfg(target_os = "ios")]
    return Arc::new(PlatformKeyStore::new(ios::KeychainSlot(ios::IosKeychain)));
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    Arc::new(MemoryKeyStore::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_made_once_and_then_kept() {
        let store = MemoryKeyStore::default();
        let first = store.device_key().unwrap();
        assert_eq!(store.device_key().unwrap().public(), first.public());
    }

    #[test]
    fn a_new_store_has_a_new_key() {
        let a = MemoryKeyStore::default().device_key().unwrap();
        let b = MemoryKeyStore::default().device_key().unwrap();
        assert_ne!(a.public(), b.public());
    }

    /// A platform store in memory: what `load` answers next, and what was stored.
    #[derive(Default)]
    struct FakeSlot {
        stored: Mutex<Option<Stored>>,
        load_fails: bool,
        store_fails: bool,
        loads: Mutex<usize>,
        writes: Mutex<Vec<String>>,
    }

    impl FakeSlot {
        fn holding(stored: Stored) -> Self {
            Self {
                stored: Mutex::new(Some(stored)),
                ..Self::default()
            }
        }
    }

    impl KeySlot for FakeSlot {
        fn load(&self) -> Result<Stored, String> {
            *self.loads.lock().unwrap() += 1;
            if self.load_fails {
                return Err("the key store did not answer".into());
            }
            Ok(match &*self.stored.lock().unwrap() {
                Some(Stored::Key(text)) => Stored::Key(text.clone()),
                Some(Stored::Unreadable) => Stored::Unreadable,
                Some(Stored::Missing) | None => Stored::Missing,
            })
        }

        fn store(&self, key: &str) -> Result<(), String> {
            if self.store_fails {
                return Err("the key could not be stored".into());
            }
            self.writes.lock().unwrap().push(key.to_owned());
            *self.stored.lock().unwrap() = Some(Stored::Key(key.to_owned()));
            Ok(())
        }
    }

    #[test]
    fn a_missing_key_is_made_and_stored() {
        let store = PlatformKeyStore::new(FakeSlot::default());
        let key = store.device_key().unwrap();
        let writes = store.slot.writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        let written = StaticKey::from_file_text(&writes[0]).unwrap();
        assert_eq!(written.public(), key.public());
    }

    #[test]
    fn a_stored_key_is_loaded_and_not_replaced() {
        let kept = StaticKey::generate().unwrap();
        let store = PlatformKeyStore::new(FakeSlot::holding(Stored::Key(kept.to_file_text())));
        assert_eq!(store.device_key().unwrap().public(), kept.public());
        assert!(store.slot.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn a_restart_finds_the_key_of_the_last_run() {
        let first = PlatformKeyStore::new(FakeSlot::default());
        let key = first.device_key().unwrap();
        let stored = first.slot.stored.lock().unwrap().take().unwrap();
        let second = PlatformKeyStore::new(FakeSlot::holding(stored));
        assert_eq!(second.device_key().unwrap().public(), key.public());
    }

    #[test]
    fn the_key_is_read_once_per_run() {
        let store = PlatformKeyStore::new(FakeSlot::default());
        let a = store.device_key().unwrap();
        let b = store.device_key().unwrap();
        assert_eq!(a.public(), b.public());
        assert_eq!(*store.slot.loads.lock().unwrap(), 1);
    }

    #[test]
    fn an_undecryptable_key_counts_as_none_and_is_replaced() {
        let store = PlatformKeyStore::new(FakeSlot::holding(Stored::Unreadable));
        let key = store.device_key().unwrap();
        let writes = store.slot.writes.lock().unwrap();
        assert_eq!(writes.len(), 1);
        assert_eq!(
            StaticKey::from_file_text(&writes[0]).unwrap().public(),
            key.public()
        );
    }

    #[test]
    fn a_stored_text_that_is_no_key_counts_as_none() {
        // The private half of one key with the public half of another.
        let (a, b) = (
            StaticKey::generate().unwrap(),
            StaticKey::generate().unwrap(),
        );
        let mismatched = a
            .to_file_text()
            .replace(&a.public().to_base64(), &b.public().to_base64());
        for text in ["", "not json", mismatched.as_str()] {
            let store = PlatformKeyStore::new(FakeSlot::holding(Stored::Key(text.into())));
            store.device_key().unwrap();
            assert_eq!(store.slot.writes.lock().unwrap().len(), 1, "{text}");
        }
    }

    #[test]
    fn a_stored_key_is_only_read_never_made() {
        for stored in [
            Stored::Missing,
            Stored::Unreadable,
            Stored::Key("not json".into()),
        ] {
            let store = PlatformKeyStore::new(FakeSlot::holding(stored));
            assert!(store.stored_key().unwrap().is_none());
            assert!(store.slot.writes.lock().unwrap().is_empty());
        }
        let kept = StaticKey::generate().unwrap();
        let store = PlatformKeyStore::new(FakeSlot::holding(Stored::Key(kept.to_file_text())));
        assert_eq!(store.stored_key().unwrap().unwrap().public(), kept.public());
        assert_eq!(store.device_key().unwrap().public(), kept.public());
        assert_eq!(*store.slot.loads.lock().unwrap(), 1);
    }

    #[test]
    fn a_store_that_does_not_answer_is_an_error_for_the_stored_key_too() {
        let store = PlatformKeyStore::new(FakeSlot {
            load_fails: true,
            ..FakeSlot::default()
        });
        assert!(store.stored_key().is_err());
        assert!(store.slot.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn a_store_that_does_not_answer_is_an_error_and_keeps_its_key() {
        let store = PlatformKeyStore::new(FakeSlot {
            load_fails: true,
            ..FakeSlot::default()
        });
        let e = store.device_key().unwrap_err();
        assert_eq!(e, KeyError::Crypto("the key store did not answer".into()));
        assert!(store.slot.writes.lock().unwrap().is_empty());
    }

    #[test]
    fn a_key_that_cannot_be_stored_is_not_used() {
        let store = PlatformKeyStore::new(FakeSlot {
            store_fails: true,
            ..FakeSlot::default()
        });
        let e = store.device_key().unwrap_err();
        assert_eq!(e, KeyError::Crypto("the key could not be stored".into()));
        assert!(store.key.lock().unwrap().is_none());
    }
}
