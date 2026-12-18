//! Where the device key lives. ADR 0037 puts it in the platform's key store (Android Keystore,
//! iOS Keychain); until that adapter exists, the key is kept in memory only, so a restart of the
//! app needs pairing again.

use std::sync::Mutex;

use poimen_link::{KeyError, StaticKey};

/// The one key pair of this device, the same for every machine it pairs with.
pub trait DeviceKeyStore: Send + Sync {
    /// The device key; created on the first call.
    fn device_key(&self) -> Result<StaticKey, KeyError>;
}

/// A key that lives as long as the app.
#[derive(Default)]
pub struct MemoryKeyStore {
    key: Mutex<Option<StaticKey>>,
}

impl DeviceKeyStore for MemoryKeyStore {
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
}
