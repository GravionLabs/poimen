//! The relay's wire format: JSON control messages in text frames, payloads in binary frames.
//!
//! A machine connects to `/v1/machine`, a device to `/v1/device`.
//!
//! Machine: the relay sends [`RelayToMachine::Challenge`]; the machine answers
//! [`MachineToRelay::Register`] with the relay's access token, its Ed25519 public key and a signature
//! over [`signed_challenge`]; the relay answers [`RelayToMachine::Registered`] with the machine id,
//! the hex SHA-256 of the public key ([`machine_id`]).
//! Each device that reaches the machine opens a stream ([`RelayToMachine::Open`]); a binary frame on
//! the machine's connection is the stream id (4 bytes, big endian) followed by the payload.
//!
//! Device: its first frame is [`DeviceToRelay::Connect`] with the machine id and an opaque session id;
//! the relay answers [`RelayToDevice::Connected`], and from then on each binary frame is a payload,
//! passed unchanged.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// The path a machine connects to.
pub const MACHINE_PATH: &str = "/v1/machine";
/// The path a device connects to.
pub const DEVICE_PATH: &str = "/v1/device";
/// The longest session id the relay accepts, in bytes.
pub const MAX_SESSION_LEN: usize = 128;
/// The bytes of a stream id in front of a payload on the machine's connection.
pub const STREAM_ID_LEN: usize = 4;

const CHALLENGE_CONTEXT: &[u8] = b"poimen-relay register v1\0";

/// A stream of one device on a machine's connection.
pub type StreamId = u32;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayToMachine {
    /// `nonce`: 32 random bytes in hex.
    Challenge {
        nonce: String,
    },
    Registered {
        machine: String,
    },
    Open {
        stream: StreamId,
        session: String,
    },
    Close {
        stream: StreamId,
    },
    Error {
        reason: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MachineToRelay {
    /// `public_key`: 32 bytes in hex; `signature`: 64 bytes in hex over [`signed_challenge`].
    Register {
        token: String,
        public_key: String,
        signature: String,
    },
    Close {
        stream: StreamId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum DeviceToRelay {
    Connect { machine: String, session: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum RelayToDevice {
    Connected,
    Error { reason: String },
}

/// The id a machine is registered under: the lowercase hex SHA-256 of its public key.
pub fn machine_id(public_key: &[u8; 32]) -> String {
    hex::encode(Sha256::digest(public_key))
}

/// The bytes a machine signs to prove its key: a fixed context and the relay's nonce.
pub fn signed_challenge(nonce: &[u8]) -> Vec<u8> {
    [CHALLENGE_CONTEXT, nonce].concat()
}

/// A binary frame of the machine's connection: the stream id, then the payload.
pub fn stream_frame(stream: StreamId, payload: &[u8]) -> Vec<u8> {
    [&stream.to_be_bytes()[..], payload].concat()
}

/// Splits a binary frame of the machine's connection into stream id and payload.
pub fn split_stream_frame(frame: &[u8]) -> Option<(StreamId, &[u8])> {
    let (id, payload) = frame.split_at_checked(STREAM_ID_LEN)?;
    Some((StreamId::from_be_bytes(id.try_into().ok()?), payload))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Frozen: a machine id is what a paired phone stores and names, so it must not change.
    #[test]
    fn machine_id_is_the_hex_sha256_of_the_key() {
        assert_eq!(
            machine_id(&[0u8; 32]),
            "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925"
        );
    }

    #[test]
    fn stream_frame_prefixes_the_big_endian_stream_id() {
        assert_eq!(stream_frame(258, b"ab"), vec![0, 0, 1, 2, b'a', b'b']);
        assert_eq!(
            split_stream_frame(&[0, 0, 1, 2, b'a']),
            Some((258, &b"a"[..]))
        );
        assert_eq!(split_stream_frame(&[0, 0, 1]), None);
    }

    #[test]
    fn control_messages_are_tagged_json() {
        let open = RelayToMachine::Open {
            stream: 7,
            session: "s".into(),
        };
        assert_eq!(
            serde_json::to_string(&open).unwrap(),
            r#"{"type":"open","stream":7,"session":"s"}"#
        );
        assert_eq!(
            serde_json::to_string(&RelayToDevice::Connected).unwrap(),
            r#"{"type":"connected"}"#
        );
    }
}
