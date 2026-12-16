//! x25519 keys of the Noise protocol, generated and derived by `snow`'s default resolver.

use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use snow::params::DHChoice;
use snow::resolvers::{CryptoResolver, DefaultResolver};
use snow::types::Dh;

/// The length of an x25519 key, private or public.
const KEY_LEN: usize = 32;

/// Why a key could not be made or read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KeyError {
    /// Not base64, or not 32 bytes.
    Malformed,
    /// `snow` could not generate or derive the key.
    Crypto(String),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed => f.write_str("the key is not 32 bytes of base64"),
            Self::Crypto(e) => write!(f, "the key could not be made: {e}"),
        }
    }
}

impl std::error::Error for KeyError {}

/// An x25519 public key, written as standard base64 (a device's key, or the server's).
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct PublicKey([u8; KEY_LEN]);

impl PublicKey {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, KeyError> {
        bytes.try_into().map(Self).map_err(|_| KeyError::Malformed)
    }

    pub fn from_base64(text: &str) -> Result<Self, KeyError> {
        let bytes = STANDARD
            .decode(text.trim())
            .map_err(|_| KeyError::Malformed)?;
        Self::from_bytes(&bytes)
    }

    pub fn to_base64(&self) -> String {
        STANDARD.encode(self.0)
    }

    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl fmt::Debug for PublicKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "PublicKey({})", self.to_base64())
    }
}

impl Serialize for PublicKey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.to_base64())
    }
}

impl<'de> Deserialize<'de> for PublicKey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let text = String::deserialize(d)?;
        Self::from_base64(&text).map_err(serde::de::Error::custom)
    }
}

/// A long-term x25519 key pair: the server's static key (ADR 0037). Its `Debug` never shows the
/// private half, and it has no `Display` or `Serialize`: the private key leaves only through
/// [`StaticKey::to_file_text`], for the file only its user can read.
#[derive(Clone)]
pub struct StaticKey {
    private: [u8; KEY_LEN],
    public: PublicKey,
}

/// The file form of a [`StaticKey`]: the public half is there for a reader, the private half is
/// what counts (the public one is derived from it again on reading).
#[derive(Serialize, Deserialize)]
struct KeyFile {
    public_key: String,
    private_key: String,
}

impl StaticKey {
    /// A new random key pair from `snow`'s random source.
    pub fn generate() -> Result<Self, KeyError> {
        let mut dh = curve25519()?;
        let mut rng = DefaultResolver
            .resolve_rng()
            .ok_or_else(|| KeyError::Crypto("no random source".into()))?;
        dh.generate(&mut *rng)
            .map_err(|e| KeyError::Crypto(e.to_string()))?;
        Self::from_dh(&*dh)
    }

    /// The key pair of a private key; the public key is derived from it.
    pub fn from_private(private: &[u8]) -> Result<Self, KeyError> {
        if private.len() != KEY_LEN {
            return Err(KeyError::Malformed);
        }
        let mut dh = curve25519()?;
        dh.set(private);
        Self::from_dh(&*dh)
    }

    fn from_dh(dh: &dyn Dh) -> Result<Self, KeyError> {
        Ok(Self {
            private: dh.privkey().try_into().map_err(|_| KeyError::Malformed)?,
            public: PublicKey::from_bytes(dh.pubkey())?,
        })
    }

    pub fn public(&self) -> PublicKey {
        self.public
    }

    /// The private half, for `snow::Builder::local_private_key`.
    pub fn private_bytes(&self) -> &[u8; KEY_LEN] {
        &self.private
    }

    /// The text of the key file (JSON with both halves in base64).
    pub fn to_file_text(&self) -> String {
        let file = KeyFile {
            public_key: self.public.to_base64(),
            private_key: STANDARD.encode(self.private),
        };
        serde_json::to_string_pretty(&file).expect("two strings serialize") + "\n"
    }

    /// Reads [`StaticKey::to_file_text`]; a public key that does not belong to the private one is
    /// refused.
    pub fn from_file_text(text: &str) -> Result<Self, KeyError> {
        let file: KeyFile = serde_json::from_str(text).map_err(|_| KeyError::Malformed)?;
        let private = STANDARD
            .decode(file.private_key.trim())
            .map_err(|_| KeyError::Malformed)?;
        let key = Self::from_private(&private)?;
        if key.public != PublicKey::from_base64(&file.public_key)? {
            return Err(KeyError::Malformed);
        }
        Ok(key)
    }
}

impl fmt::Debug for StaticKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StaticKey")
            .field("public", &self.public)
            .field("private", &"<redacted>")
            .finish()
    }
}

/// `N` bytes from `snow`'s random source, for ids that must not be guessed or reused.
pub fn random_bytes<const N: usize>() -> Result<[u8; N], KeyError> {
    let mut rng = DefaultResolver
        .resolve_rng()
        .ok_or_else(|| KeyError::Crypto("no random source".into()))?;
    let mut bytes = [0u8; N];
    rng.try_fill_bytes(&mut bytes)
        .map_err(|e| KeyError::Crypto(e.to_string()))?;
    Ok(bytes)
}

fn curve25519() -> Result<Box<dyn Dh>, KeyError> {
    DefaultResolver
        .resolve_dh(&DHChoice::Curve25519)
        .ok_or_else(|| KeyError::Crypto("no x25519".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn private_base64(key: &StaticKey) -> String {
        STANDARD.encode(key.private_bytes())
    }

    #[test]
    fn a_generated_key_survives_its_file_text() {
        let key = StaticKey::generate().unwrap();
        let back = StaticKey::from_file_text(&key.to_file_text()).unwrap();
        assert_eq!(back.public(), key.public());
        assert_eq!(back.private_bytes(), key.private_bytes());
    }

    #[test]
    fn two_generated_keys_differ() {
        let a = StaticKey::generate().unwrap();
        let b = StaticKey::generate().unwrap();
        assert_ne!(a.public(), b.public());
    }

    #[test]
    fn the_public_key_is_derived_from_the_private_one() {
        let key = StaticKey::generate().unwrap();
        let again = StaticKey::from_private(key.private_bytes()).unwrap();
        assert_eq!(again.public(), key.public());
    }

    #[test]
    fn a_file_whose_public_key_does_not_belong_to_the_private_one_is_refused() {
        let key = StaticKey::generate().unwrap();
        let other = StaticKey::generate().unwrap();
        let text = key
            .to_file_text()
            .replace(&key.public().to_base64(), &other.public().to_base64());
        assert_eq!(
            StaticKey::from_file_text(&text).unwrap_err(),
            KeyError::Malformed
        );
    }

    #[test]
    fn debug_never_shows_the_private_key() {
        let key = StaticKey::generate().unwrap();
        let shown = format!("{key:?}");
        assert!(!shown.contains(&private_base64(&key)), "{shown}");
        assert!(shown.contains("<redacted>"), "{shown}");
        assert!(shown.contains(&key.public().to_base64()), "{shown}");
    }

    #[test]
    fn a_public_key_is_32_bytes_of_base64() {
        assert_eq!(PublicKey::from_base64("abc"), Err(KeyError::Malformed));
        assert_eq!(
            PublicKey::from_base64(&STANDARD.encode([1u8; 31])),
            Err(KeyError::Malformed)
        );
        let key = PublicKey::from_bytes(&[7u8; 32]).unwrap();
        let json = serde_json::to_string(&key).unwrap();
        assert_eq!(serde_json::from_str::<PublicKey>(&json).unwrap(), key);
    }
}
