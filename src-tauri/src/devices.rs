//! The commands of the settings page "Phones" (ADR 0037): the relay setting `relay.url` of
//! config.json and the local-only `device.*` requests of the local poimen-server. Pairing a remote
//! machine's server is out of scope, so every request goes to the local backend.

use std::path::Path;

use poimen_client::protocol::{
    Device, DeviceListResult, DevicePairConfirm, DevicePairConfirmResult, DevicePairOffer,
    DevicePairStart, DeviceRevoke, DeviceSet,
};
use serde::de::DeserializeOwned;
use serde_json::Value;
use tauri::State;

use crate::{Shared, on_backend};

const RELAY_URL: [&str; 2] = ["relay", "url"];

/// Sends `method` with `params` to the local server and reads its result as `T`.
fn device_request<T: DeserializeOwned>(
    backend: &dyn crate::backend::Backend,
    method: &str,
    params: Value,
) -> Result<T, String> {
    let client = backend
        .agent_client()
        .ok_or("this backend has no paired devices")?;
    let value = client.request(method, params).map_err(|e| e.to_string())?;
    serde_json::from_value(value).map_err(|e| format!("{method}: {e}"))
}

fn to_params(value: impl serde::Serialize) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

/// The server's public key and the paired devices.
#[tauri::command]
pub async fn device_list(backend: State<'_, Shared>) -> Result<DeviceListResult, String> {
    on_backend(backend.inner(), |b| {
        device_request(b, "device.list", Value::Null)
    })
    .await
}

/// A pairing offer for the QR code; it holds a one-time secret and is valid for minutes.
#[tauri::command]
pub async fn device_pair_start(
    backend: State<'_, Shared>,
    relay_url: String,
) -> Result<DevicePairOffer, String> {
    let params = to_params(DevicePairStart { relay_url });
    on_backend(backend.inner(), move |b| {
        device_request(b, "device.pair.start", params)
    })
    .await
}

/// Adds the device that paired with the offer (`accept`) or drops it.
#[tauri::command]
pub async fn device_pair_confirm(
    backend: State<'_, Shared>,
    offer_id: String,
    accept: bool,
) -> Result<DevicePairConfirmResult, String> {
    let params = to_params(DevicePairConfirm { offer_id, accept });
    on_backend(backend.inner(), move |b| {
        device_request(b, "device.pair.confirm", params)
    })
    .await
}

/// Removes a paired device; the server ends its open connections at once.
#[tauri::command]
pub async fn device_revoke(backend: State<'_, Shared>, id: String) -> Result<(), String> {
    let params = to_params(DeviceRevoke { id });
    on_backend(backend.inner(), move |b| {
        device_request::<Value>(b, "device.revoke", params).map(drop)
    })
    .await
}

/// Whether the device may approve permission requests of agents; returns the changed device.
#[tauri::command]
pub async fn device_set(
    backend: State<'_, Shared>,
    id: String,
    allow_approvals: bool,
) -> Result<Device, String> {
    let params = to_params(DeviceSet {
        id,
        allow_approvals,
    });
    on_backend(backend.inner(), move |b| {
        let answer: Value = device_request(b, "device.set", params)?;
        serde_json::from_value(answer.get("device").cloned().unwrap_or(Value::Null))
            .map_err(|e| format!("device.set: {e}"))
    })
    .await
}

/// `relay.url` of the config `text`; `None` when it is missing, empty or not a text.
pub(crate) fn relay_url_of(text: &str) -> Option<String> {
    use poimen_core::settings::{find_value, root_open};
    let (start, _) = find_value(text, root_open(text).ok()?, RELAY_URL[0])?;
    let relay: Value = serde_json::Deserializer::from_str(&text[start..])
        .into_iter::<Value>()
        .next()?
        .ok()?;
    let url = relay.get(RELAY_URL[1])?.as_str()?.trim();
    (!url.is_empty()).then(|| url.to_owned())
}

/// `text` with `relay.url` set to `url`, or without it when `url` is empty. A URL with whitespace
/// or a control character is refused, as `device.pair.start` refuses it.
fn set_relay_url_text(text: &str, url: &str) -> Result<String, String> {
    let url = url.trim();
    if url.is_empty() {
        return poimen_core::settings::remove_path_text(text, &RELAY_URL);
    }
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("The relay URL has a space or a control character.".into());
    }
    let value = serde_json::to_string(url).map_err(|e| e.to_string())?;
    poimen_core::settings::set_path_text(text, &RELAY_URL, &value)
}

fn read_relay_url(home: &Path) -> Option<String> {
    relay_url_of(&std::fs::read_to_string(poimen_core::settings::config_path(home)).ok()?)
}

fn home() -> Result<std::path::PathBuf, String> {
    crate::home_dir().ok_or_else(|| "the home directory is not known (HOME or USERPROFILE)".into())
}

/// `relay.url` of this computer's config.json; `None` when no relay is set.
#[tauri::command]
pub fn get_relay_url() -> Result<Option<String>, String> {
    Ok(read_relay_url(&home()?))
}

/// Writes only `relay.url` (an empty text removes it) and returns the stored value.
#[tauri::command]
pub fn set_relay_url(url: String) -> Result<Option<String>, String> {
    let home = home()?;
    poimen_core::settings::save_with(&home, |text| set_relay_url_text(text, &url))?;
    Ok(read_relay_url(&home))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_relay_url_is_read_from_the_relay_object() {
        assert_eq!(
            relay_url_of(r#"{"relay": {"url": " wss://relay.example ", "tokenFile": "t"}}"#),
            Some("wss://relay.example".into())
        );
        assert_eq!(relay_url_of("{}"), None);
        assert_eq!(relay_url_of(r#"{"relay": {"url": ""}}"#), None);
        assert_eq!(relay_url_of(r#"{"relay": {"url": 5}}"#), None);
        assert_eq!(relay_url_of("not json"), None);
    }

    #[test]
    fn setting_the_relay_url_keeps_the_other_keys() {
        let text = "{\n  // mine\n  \"theme\": \"dark\",\n  \"relay\": {\"tokenFile\": \"t\"}\n}";
        let next = set_relay_url_text(text, " wss://relay.example ").unwrap();
        assert!(next.contains("// mine"));
        assert!(next.contains("\"tokenFile\": \"t\""));
        assert_eq!(relay_url_of(&next), Some("wss://relay.example".into()));
        let cleared = set_relay_url_text(&next, "  ").unwrap();
        assert_eq!(relay_url_of(&cleared), None);
        assert!(cleared.contains("\"tokenFile\": \"t\""));
    }

    #[test]
    fn a_relay_url_with_whitespace_or_a_control_character_is_refused() {
        for url in ["wss://a b", "wss://a\u{7}b"] {
            assert!(set_relay_url_text("{}", url).is_err(), "{url:?}");
        }
    }

    #[test]
    fn a_text_without_the_relay_object_gets_one() {
        let next = set_relay_url_text("{}", "wss://r").unwrap();
        let value: Value = serde_json::from_str(&next).unwrap();
        assert_eq!(value["relay"]["url"], "wss://r");
    }
}
