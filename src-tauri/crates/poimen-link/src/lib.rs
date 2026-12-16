//! The link between `poimen-server` and a paired phone (ADR 0037): the x25519 keys of the Noise
//! protocol, shared by the server and the phone app. The keys come from `snow`; nothing here is a
//! construction of our own.

mod key;

pub use key::{KeyError, PublicKey, StaticKey, random_bytes};

/// The Noise pattern of a session between a paired device and the server (ADR 0037).
pub const SESSION_PATTERN: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
/// The Noise pattern of pairing, with the one-time secret of the QR code as the pre-shared key.
pub const PAIRING_PATTERN: &str = "Noise_XXpsk3_25519_ChaChaPoly_BLAKE2s";
