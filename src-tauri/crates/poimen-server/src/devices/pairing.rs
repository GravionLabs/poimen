//! Pairing a device, steps 1 to 3 of ADR 0037: `device.pair.start` issues an offer for the QR
//! code, [`DeviceLink::accept_pairing`] runs the handshake of `poimen-link` on a stream from the
//! relay, and `device.pair.confirm` adds the pending device or drops it.
//!
//! An offer is taken by the first handshake that names it, whatever its outcome. A pending
//! device is only held in memory and has no access: it is in `devices.json`, and so may open a
//! session, only after the user confirms.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::sync::Mutex;

use poimen_link::{OfferBook, PairingError, PairingRequest, pair_as_server};
use poimen_protocol::{
    DevicePairConfirm, DevicePairConfirmResult, DevicePairOffer, DevicePairStart, ErrorCode, Event,
    Request,
};
use serde_json::json;

use super::{DeviceLink, write_failed};
use crate::{ApiResult, Shared, lock, not_found, now_millis, parsed};

/// The open offers and the devices that ran a handshake and wait for the user.
#[derive(Default)]
pub(crate) struct Pairing {
    offers: Mutex<OfferBook>,
    pending: Mutex<HashMap<String, PairingRequest>>,
}

/// `device.pair.start` and `device.pair.confirm`; local-only, as every `device.*`.
pub(crate) fn dispatch(method: &str, shared: &Shared, request: &Request) -> ApiResult {
    match method {
        "device.pair.start" => start(shared, &parsed(request)?),
        "device.pair.confirm" => confirm(shared, &parsed(request)?),
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

fn start(shared: &Shared, p: &DevicePairStart) -> ApiResult {
    let relay_url = p.relay_url.trim();
    if relay_url.is_empty()
        || relay_url
            .chars()
            .any(|c| c.is_control() || c.is_whitespace())
    {
        return Err((
            ErrorCode::InvalidParams,
            "relay_url is empty or malformed".into(),
        ));
    }
    let key = shared.devices.server_key().map_err(|e| {
        shared.log("devices", &format!("server key unavailable: {e}"));
        (ErrorCode::Internal, "the server key is unavailable".into())
    })?;
    let offer = lock(&shared.devices.pairing.offers)
        .issue(relay_url, key.public(), now_millis())
        .map_err(|e| (ErrorCode::Internal, format!("no offer: {e}")))?;
    // The URI holds the secret: it goes to the answer only, never to the log.
    shared.log(
        "devices",
        &format!("pairing offer {} issued", offer.offer_id),
    );
    Ok(json!(DevicePairOffer {
        uri: offer.to_uri(),
        offer_id: offer.offer_id,
        relay_url: offer.relay_url,
        server_public_key: offer.server_key.to_base64(),
        expires_at: offer.expires_at,
    }))
}

fn confirm(shared: &Shared, p: &DevicePairConfirm) -> ApiResult {
    let devices = &shared.devices;
    let mut pending = lock(&devices.pairing.pending);
    let request = pending
        .remove(&p.offer_id)
        .ok_or_else(|| not_found("pairing", &p.offer_id))?;
    let device = if p.accept {
        let device = devices
            .add(&request.device_name, request.device_key)
            .map_err(|e| match e.kind() {
                std::io::ErrorKind::AlreadyExists => (ErrorCode::Conflict, e.to_string()),
                _ => write_failed(shared, &e),
            })?;
        shared.log(
            "devices",
            &format!(
                "paired {} ({}) by offer {}",
                device.id, device.name, p.offer_id
            ),
        );
        Some(device)
    } else {
        shared.log("devices", &format!("pairing {} dropped", p.offer_id));
        None
    };
    shared.publish(Event::DevicePairResolved {
        offer_id: p.offer_id.clone(),
        device_id: device.as_ref().map(|d| d.id.clone()),
    });
    Ok(json!(DevicePairConfirmResult { device }))
}

impl DeviceLink {
    /// Runs the server's side of a pairing handshake on `stream` (a relay connection) and holds
    /// the device as pending until `device.pair.confirm`; an event tells the local clients its
    /// name and the check code. Blocks until the handshake ends.
    pub fn accept_pairing<S: Read + Write>(
        &self,
        stream: &mut S,
    ) -> Result<PairingRequest, PairingError> {
        let shared = &self.shared;
        let key = shared.devices.server_key()?;
        let book = &shared.devices.pairing.offers;
        let result = pair_as_server(stream, &key, |id| lock(book).take(id, now_millis()));
        let request = result.inspect_err(|e| {
            shared.log("devices", &format!("pairing handshake failed: {e}"));
        })?;
        let mut pending = lock(&shared.devices.pairing.pending);
        pending.insert(request.offer_id.clone(), request.clone());
        shared.log(
            "devices",
            &format!("pairing {} waits for confirmation", request.offer_id),
        );
        shared.publish(Event::DevicePairRequested {
            offer_id: request.offer_id.clone(),
            name: request.device_name.clone(),
            check_code: request.check_code.to_string(),
        });
        Ok(request)
    }
}
