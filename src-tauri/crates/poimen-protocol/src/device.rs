//! Paired devices of ADR 0037: `device.list`, `device.revoke` and `device.set`, local-only.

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
}
