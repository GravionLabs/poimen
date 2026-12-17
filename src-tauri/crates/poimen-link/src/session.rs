//! The session of a paired device (ADR 0037): Noise `IK`, the device as initiator, which knows
//! the server's static key from pairing.
//!
//! Message oriented: each handshake or transport message is one frame of the carrier (a binary
//! WebSocket frame on the relay), so nothing here adds a length.
//!
//! 1. Device → server: its ephemeral and static keys, encrypted to the server's key. The server
//!    learns the device key from it ([`SessionOffer::device_key`]) and decides whether it is
//!    paired before it answers.
//! 2. Server → device: its ephemeral key; both ends then hold the transport keys.
//!
//! After that each message is a ChaCha20-Poly1305 ciphertext with an implicit counter: a message
//! that is changed, dropped, repeated or reordered fails [`Session::open`], and the session is
//! over.

use std::fmt;

use snow::{Builder, HandshakeState, TransportState};

use crate::SESSION_PATTERN;
use crate::key::{PublicKey, StaticKey};

/// The largest Noise message.
const MAX_MESSAGE: usize = 65535;
/// The authentication tag of every transport message.
const TAG_LEN: usize = 16;
/// The most plaintext one transport message carries; [`Session::seal`] splits longer text.
pub const MAX_PLAINTEXT: usize = MAX_MESSAGE - TAG_LEN;

/// Why a session could not start or a message could not be read. The session is over then.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SessionError {
    /// A handshake message did not decrypt or verify, or is not a message of this pattern.
    Handshake,
    /// The server proved another static key than the one the device paired with.
    WrongServer,
    /// A transport message did not decrypt: changed, repeated, reordered or from someone else.
    Message,
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Handshake => f.write_str("the session handshake failed"),
            Self::WrongServer => f.write_str("the server's key is not the paired one"),
            Self::Message => f.write_str("a session message did not decrypt"),
        }
    }
}

impl std::error::Error for SessionError {}

/// The device's side between its first message and the server's answer.
pub struct SessionStart {
    state: HandshakeState,
    server_key: PublicKey,
}

/// Starts a session to the server whose static key is `server_key`: the state to keep and the
/// first message to send.
pub fn start_session(
    device_key: &StaticKey,
    server_key: &PublicKey,
) -> Result<(SessionStart, Vec<u8>), SessionError> {
    let mut state = Builder::new(params())
        .local_private_key(device_key.private_bytes())
        .and_then(|b| b.remote_public_key(server_key.as_bytes()))
        .and_then(Builder::build_initiator)
        .map_err(|_| SessionError::Handshake)?;
    let first = write(&mut state, &[])?;
    Ok((
        SessionStart {
            state,
            server_key: *server_key,
        },
        first,
    ))
}

impl SessionStart {
    /// Reads the server's answer; the session on success.
    pub fn finish(mut self, answer: &[u8]) -> Result<Session, SessionError> {
        read(&mut self.state, answer)?;
        let proven = self
            .state
            .get_remote_static()
            .and_then(|k| PublicKey::from_bytes(k).ok());
        if proven != Some(self.server_key) {
            return Err(SessionError::WrongServer);
        }
        Session::from_handshake(self.state)
    }
}

/// The server's side after the device's first message: who claims to be there, before the
/// server answers.
pub struct SessionOffer {
    state: HandshakeState,
    device_key: PublicKey,
}

/// Reads a device's first message with the server's static key.
pub fn receive_session(server_key: &StaticKey, first: &[u8]) -> Result<SessionOffer, SessionError> {
    let mut state = Builder::new(params())
        .local_private_key(server_key.private_bytes())
        .and_then(Builder::build_responder)
        .map_err(|_| SessionError::Handshake)?;
    read(&mut state, first)?;
    let device_key = state
        .get_remote_static()
        .and_then(|k| PublicKey::from_bytes(k).ok())
        .ok_or(SessionError::Handshake)?;
    Ok(SessionOffer { state, device_key })
}

impl SessionOffer {
    /// The static key the device proved in its first message.
    pub fn device_key(&self) -> PublicKey {
        self.device_key
    }

    /// Accepts the device: the session and the answer to send it.
    pub fn accept(mut self) -> Result<(Session, Vec<u8>), SessionError> {
        let answer = write(&mut self.state, &[])?;
        Ok((Session::from_handshake(self.state)?, answer))
    }
}

/// An established session: seals what goes out, opens what comes in.
pub struct Session {
    transport: TransportState,
}

impl fmt::Debug for Session {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Session(<keys redacted>)")
    }
}

impl Session {
    fn from_handshake(state: HandshakeState) -> Result<Self, SessionError> {
        state
            .into_transport_mode()
            .map(|transport| Self { transport })
            .map_err(|_| SessionError::Handshake)
    }

    /// Encrypts `plaintext` as one message per [`MAX_PLAINTEXT`] bytes, in order; none for an
    /// empty text.
    pub fn seal(&mut self, plaintext: &[u8]) -> Result<Vec<Vec<u8>>, SessionError> {
        plaintext
            .chunks(MAX_PLAINTEXT)
            .map(|chunk| {
                let mut out = vec![0u8; chunk.len() + TAG_LEN];
                let n = self
                    .transport
                    .write_message(chunk, &mut out)
                    .map_err(|_| SessionError::Message)?;
                out.truncate(n);
                Ok(out)
            })
            .collect()
    }

    /// Decrypts the next message of the other end.
    pub fn open(&mut self, message: &[u8]) -> Result<Vec<u8>, SessionError> {
        if message.len() > MAX_MESSAGE {
            return Err(SessionError::Message);
        }
        let mut out = vec![0u8; message.len()];
        let n = self
            .transport
            .read_message(message, &mut out)
            .map_err(|_| SessionError::Message)?;
        out.truncate(n);
        Ok(out)
    }
}

fn params() -> snow::params::NoiseParams {
    SESSION_PATTERN
        .parse()
        .expect("the session pattern is a valid Noise pattern")
}

fn write(state: &mut HandshakeState, payload: &[u8]) -> Result<Vec<u8>, SessionError> {
    let mut out = vec![0u8; MAX_MESSAGE];
    let n = state
        .write_message(payload, &mut out)
        .map_err(|_| SessionError::Handshake)?;
    out.truncate(n);
    Ok(out)
}

fn read(state: &mut HandshakeState, message: &[u8]) -> Result<(), SessionError> {
    if message.len() > MAX_MESSAGE {
        return Err(SessionError::Handshake);
    }
    let mut out = vec![0u8; MAX_MESSAGE];
    state
        .read_message(message, &mut out)
        .map(|_| ())
        .map_err(|_| SessionError::Handshake)
}

#[cfg(test)]
#[path = "session_tests.rs"]
mod tests;
