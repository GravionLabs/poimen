//! The pairing handshake of ADR 0037: Noise `XXpsk2` with the offer's one-time secret as the
//! pre-shared key, over any byte stream (the relay, or a pipe in a test).
//!
//! 1. Device → server: its ephemeral key; the payload is the offer id, readable before the PSK
//!    is mixed in, so the server can find the secret (and take the offer).
//! 2. Server → device: ephemeral and static keys, then the PSK. A device whose secret differs
//!    cannot read it, and the device refuses a static key other than the offer's.
//! 3. Device → server: its static key (the device key) and its name, under the PSK.
//!
//! Each message is framed with a two-byte big-endian length. The check code that both ends show
//! comes from the handshake hash, which binds every key and the secret: a party in the middle
//! without the secret completes no handshake, and with other keys gets another hash.

use std::fmt;
use std::io::{self, Read, Write};

use serde::{Deserialize, Serialize};
use snow::{Builder, HandshakeState};

use crate::PAIRING_PATTERN;
use crate::key::{PublicKey, StaticKey};
use crate::offer::{OfferSecret, PairingOffer, is_offer_id};

/// The largest Noise message.
const MAX_MESSAGE: usize = 65535;
/// The location of the PSK in `XXpsk2`: at the end of the second message.
const PSK_LOCATION: u8 = 2;
/// The longest device name, in characters.
pub const MAX_DEVICE_NAME: usize = 64;

/// Why a pairing handshake failed. Each one leaves no device and no secret behind.
#[derive(Debug)]
pub enum PairingError {
    /// The stream failed or ended early.
    Io(io::Error),
    /// The offer's time is over (checked by the device before it starts).
    Expired,
    /// The server knows no open offer of that id: unknown, used or expired.
    UnknownOffer,
    /// The server proved another static key than the offer's.
    WrongServer,
    /// A message did not decrypt or verify: the other end used another secret, or is not who it
    /// claims.
    Handshake,
    /// A payload broke the format (offer id, name).
    Malformed(&'static str),
}

impl fmt::Display for PairingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "the pairing connection failed: {e}"),
            Self::Expired => f.write_str("the pairing offer has expired"),
            Self::UnknownOffer => f.write_str("no open pairing offer has that id"),
            Self::WrongServer => f.write_str("the server's key is not the offer's"),
            Self::Handshake => f.write_str("the pairing handshake failed"),
            Self::Malformed(what) => write!(f, "the pairing {what} is malformed"),
        }
    }
}

impl std::error::Error for PairingError {}

impl From<io::Error> for PairingError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// The short code both ends show, to be compared by the user: six digits.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckCode(String);

impl CheckCode {
    /// The first four bytes of the handshake hash, as six decimal digits.
    fn from_handshake(state: &HandshakeState) -> Self {
        let hash = state.get_handshake_hash();
        let n = u32::from_be_bytes([hash[0], hash[1], hash[2], hash[3]]) % 1_000_000;
        Self(format!("{n:06}"))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for CheckCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// What the device tells the server in the third message.
#[derive(Serialize, Deserialize)]
struct Hello {
    name: String,
}

/// What the server learned from a pairing: the device asks to be added. It is not paired until
/// the user confirms on the machine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingRequest {
    pub offer_id: String,
    pub device_key: PublicKey,
    pub device_name: String,
    pub check_code: CheckCode,
}

/// The device's side: runs the handshake for `offer` with the device's own key and name, and
/// returns the check code to show.
pub fn pair_as_device<S: Read + Write>(
    stream: &mut S,
    offer: &PairingOffer,
    device_key: &StaticKey,
    device_name: &str,
    now_ms: u64,
) -> Result<CheckCode, PairingError> {
    if offer.is_expired(now_ms) {
        return Err(PairingError::Expired);
    }
    let name = valid_name(device_name)?;
    let mut state = Builder::new(params())
        .local_private_key(device_key.private_bytes())
        .and_then(|b| b.psk(PSK_LOCATION, offer.secret.as_bytes()))
        .and_then(Builder::build_initiator)
        .map_err(|_| PairingError::Handshake)?;
    send(stream, &mut state, offer.offer_id.as_bytes())?;
    receive(stream, &mut state)?;
    let server = state
        .get_remote_static()
        .ok_or(PairingError::Handshake)
        .and_then(|k| PublicKey::from_bytes(k).map_err(|_| PairingError::Handshake))?;
    if server != offer.server_key {
        return Err(PairingError::WrongServer);
    }
    let hello = serde_json::to_vec(&Hello { name }).map_err(|_| PairingError::Malformed("name"))?;
    send(stream, &mut state, &hello)?;
    Ok(CheckCode::from_handshake(&state))
}

/// The server's side: reads the offer id, gets its secret from `take_secret` (which must also
/// consume the offer, so it is used once whatever follows), and returns the device's request.
pub fn pair_as_server<S: Read + Write>(
    stream: &mut S,
    server_key: &StaticKey,
    take_secret: impl FnOnce(&str) -> Option<OfferSecret>,
) -> Result<PairingRequest, PairingError> {
    let mut state = Builder::new(params())
        .local_private_key(server_key.private_bytes())
        .and_then(Builder::build_responder)
        .map_err(|_| PairingError::Handshake)?;
    let offer_id = String::from_utf8(receive(stream, &mut state)?)
        .ok()
        .filter(|id| is_offer_id(id))
        .ok_or(PairingError::Malformed("offer id"))?;
    let secret = take_secret(&offer_id).ok_or(PairingError::UnknownOffer)?;
    state
        .set_psk(usize::from(PSK_LOCATION), secret.as_bytes())
        .map_err(|_| PairingError::Handshake)?;
    send(stream, &mut state, &[])?;
    let hello: Hello = serde_json::from_slice(&receive(stream, &mut state)?)
        .map_err(|_| PairingError::Malformed("name"))?;
    let device_name = valid_name(&hello.name)?;
    let device_key = state
        .get_remote_static()
        .ok_or(PairingError::Handshake)
        .and_then(|k| PublicKey::from_bytes(k).map_err(|_| PairingError::Handshake))?;
    Ok(PairingRequest {
        offer_id,
        device_key,
        device_name,
        check_code: CheckCode::from_handshake(&state),
    })
}

fn params() -> snow::params::NoiseParams {
    PAIRING_PATTERN
        .parse()
        .expect("the pairing pattern is a valid Noise pattern")
}

/// A trimmed name of 1 to [`MAX_DEVICE_NAME`] characters without control characters.
fn valid_name(name: &str) -> Result<String, PairingError> {
    let name = name.trim();
    let count = name.chars().count();
    if count == 0 || count > MAX_DEVICE_NAME || name.chars().any(char::is_control) {
        return Err(PairingError::Malformed("name"));
    }
    Ok(name.to_string())
}

fn send<S: Write>(
    stream: &mut S,
    state: &mut HandshakeState,
    payload: &[u8],
) -> Result<(), PairingError> {
    let mut message = vec![0u8; MAX_MESSAGE];
    let len = state
        .write_message(payload, &mut message)
        .map_err(|_| PairingError::Handshake)?;
    let frame_len = u16::try_from(len).map_err(|_| PairingError::Handshake)?;
    stream.write_all(&frame_len.to_be_bytes())?;
    stream.write_all(&message[..len])?;
    stream.flush()?;
    Ok(())
}

fn receive<S: Read>(stream: &mut S, state: &mut HandshakeState) -> Result<Vec<u8>, PairingError> {
    let mut len = [0u8; 2];
    stream.read_exact(&mut len)?;
    let mut message = vec![0u8; usize::from(u16::from_be_bytes(len))];
    stream.read_exact(&mut message)?;
    let mut payload = vec![0u8; MAX_MESSAGE];
    let n = state
        .read_message(&message, &mut payload)
        .map_err(|_| PairingError::Handshake)?;
    payload.truncate(n);
    Ok(payload)
}

#[cfg(test)]
#[path = "pairing_tests.rs"]
mod tests;
