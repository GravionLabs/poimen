//! The link between `poimen-server` and a paired phone (ADR 0037): the x25519 keys of the Noise
//! protocol, the pairing offer of the QR code, the pairing handshake and the session handshake, shared by the server and
//! the phone app. The cryptography comes from `snow`; nothing here is a construction of our own.

mod key;
mod offer;
mod pairing;
mod session;

pub use key::{KeyError, PublicKey, StaticKey, random_bytes};
pub use offer::{
    OFFER_TTL_MS, OfferBook, OfferError, OfferSecret, PairingOffer, SECRET_LEN, is_offer_id,
};
pub use pairing::{
    CheckCode, MAX_DEVICE_NAME, PairingError, PairingRequest, pair_as_device, pair_as_server,
};
pub use session::{
    MAX_PLAINTEXT, Session, SessionError, SessionOffer, SessionStart, receive_session,
    start_session,
};

/// The Noise pattern of a session between a paired device and the server (ADR 0037).
pub const SESSION_PATTERN: &str = "Noise_IK_25519_ChaChaPoly_BLAKE2s";
/// The Noise pattern of pairing, with the one-time secret of the QR code as the pre-shared key,
/// mixed in at the end of the server's message (`pairing.rs`).
pub const PAIRING_PATTERN: &str = "Noise_XXpsk2_25519_ChaChaPoly_BLAKE2s";
