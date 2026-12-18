//! Paired devices of ADR 0037: `device.list`, `device.revoke`, `device.set` and the pairing
//! requests `device.pair.start` and `device.pair.confirm`, all local-only.

use serde::{Deserialize, Serialize};

/// A paired device as `devices.json` keeps it and `device.list` returns it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// The device's x25519 public key, standard base64.
    pub public_key: String,
    /// Milliseconds since the epoch.
    pub paired_at: u64,
    /// When a connection of the device was last served, milliseconds since the epoch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<u64>,
    /// The device may approve a permission request of an agent (off by default, ADR 0037).
    #[serde(default)]
    pub allow_approvals: bool,
}

/// Result of `device.list`: the server's public key (its private key is never in an answer) and
/// the paired devices.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceListResult {
    pub server_public_key: String,
    pub devices: Vec<Device>,
}

/// Params of `device.revoke`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRevoke {
    pub id: String,
}

/// Params of `device.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSet {
    pub id: String,
    pub allow_approvals: bool,
}

/// Params of `device.pair.start`: the relay the device meets the server at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePairStart {
    pub relay_url: String,
}

/// Result of `device.pair.start`: the offer, whole in `uri` (`poimen-pair:v1?…`, for the QR
/// code; it holds the one-time secret) and its public parts beside it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePairOffer {
    pub offer_id: String,
    pub uri: String,
    pub relay_url: String,
    /// The id the server registers under at the relay, in hex; empty from a server before it.
    #[serde(default)]
    pub machine_id: String,
    pub server_public_key: String,
    /// Milliseconds since the epoch.
    pub expires_at: u64,
}

/// Params of `device.pair.confirm`: add the pending device of the offer, or drop it; a reject
/// before any device used the offer withdraws the offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePairConfirm {
    pub offer_id: String,
    pub accept: bool,
}

/// Result of `device.pair.confirm`: the device when it was added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DevicePairConfirmResult {
    #[serde(default)]
    pub device: Option<Device>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_device_without_approvals_or_a_visit_reads_with_the_defaults() {
        let device: Device =
            serde_json::from_str(r#"{"id":"dev-1","name":"phone","public_key":"k","paired_at":5}"#)
                .unwrap();
        assert!(!device.allow_approvals);
        assert_eq!(device.last_seen, None);
        assert_eq!(
            serde_json::to_string(&device).unwrap(),
            r#"{"id":"dev-1","name":"phone","public_key":"k","paired_at":5,"allow_approvals":false}"#
        );
    }

    #[test]
    fn the_device_requests_parse_from_their_documented_shapes() {
        let set: DeviceSet =
            serde_json::from_str(r#"{"id":"dev-1","allow_approvals":true}"#).unwrap();
        assert_eq!(
            set,
            DeviceSet {
                id: "dev-1".into(),
                allow_approvals: true
            }
        );
        let revoke: DeviceRevoke = serde_json::from_str(r#"{"id":"dev-1"}"#).unwrap();
        assert_eq!(revoke.id, "dev-1");
        let list: DeviceListResult =
            serde_json::from_str(r#"{"server_public_key":"pk","devices":[]}"#).unwrap();
        assert_eq!(list.server_public_key, "pk");
        assert!(list.devices.is_empty());
    }

    #[test]
    fn the_pairing_requests_parse_from_their_documented_shapes() {
        let start: DevicePairStart =
            serde_json::from_str(r#"{"relay_url":"wss://relay.example"}"#).unwrap();
        assert_eq!(start.relay_url, "wss://relay.example");
        let confirm: DevicePairConfirm =
            serde_json::from_str(r#"{"offer_id":"pair-1","accept":true}"#).unwrap();
        assert_eq!(
            confirm,
            DevicePairConfirm {
                offer_id: "pair-1".into(),
                accept: true
            }
        );
        let dropped: DevicePairConfirmResult = serde_json::from_str(r#"{"device":null}"#).unwrap();
        assert_eq!(dropped.device, None);
        let offer: DevicePairOffer = serde_json::from_str(
            r#"{"offer_id":"pair-1","uri":"poimen-pair:v1?id=pair-1","relay_url":"wss://r","server_public_key":"pk","expires_at":9}"#,
        )
        .unwrap();
        assert_eq!(offer.expires_at, 9);
        // An older server sends no machine id.
        assert_eq!(offer.machine_id, "");
    }
}
