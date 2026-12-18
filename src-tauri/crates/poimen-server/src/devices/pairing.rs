//! Pairing a device, steps 1 to 3 of ADR 0037: `device.pair.start` issues an offer for the QR
//! code, [`DeviceLink::accept_pairing`] runs the handshake of `poimen-link` on a stream from the
//! relay, and `device.pair.confirm` adds the pending device or drops it.
//!
//! An offer is taken by the first handshake that names it, whatever its outcome. A pending
//! device is only held in memory and has no access: it is in `devices.json`, and so may open a
//! session, only after the user confirms. It waits until its offer's end, as the clients that
//! show the offer give up then; a later confirm finds nothing.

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
use crate::{ApiResult, Shared, lock, not_found, now_millis, parsed, relay_client};

/// The open offers and the devices that ran a handshake and wait for the user.
#[derive(Default)]
pub(crate) struct Pairing {
    pub(super) offers: Mutex<OfferBook>,
    pending: Mutex<Pending<PairingRequest>>,
}

/// What waits for the user, by offer id, each until the end of its offer (epoch ms).
struct Pending<T> {
    held: HashMap<String, (T, u64)>,
}

impl<T> Default for Pending<T> {
    fn default() -> Self {
        Self {
            held: HashMap::new(),
        }
    }
}

impl<T> Pending<T> {
    fn hold(&mut self, offer_id: String, value: T, until: u64) {
        self.held.insert(offer_id, (value, until));
    }

    /// Removes the entry of `offer_id`; `None` when there is none or its offer has ended.
    fn take(&mut self, offer_id: &str, now: u64) -> Option<T> {
        let (value, until) = self.held.remove(offer_id)?;
        (now < until).then_some(value)
    }

    /// Removes the entries whose offer has ended and returns their offer ids.
    fn drop_ended(&mut self, now: u64) -> Vec<String> {
        let ended: Vec<String> = self
            .held
            .iter()
            .filter(|(_, (_, until))| now >= *until)
            .map(|(id, _)| id.clone())
            .collect();
        for id in &ended {
            self.held.remove(id);
        }
        ended
    }
}

/// Drops the pending devices whose offer has ended and tells the clients that show them.
fn drop_ended(shared: &Shared, now: u64) {
    let ended = lock(&shared.devices.pairing.pending).drop_ended(now);
    for offer_id in ended {
        shared.log(
            "devices",
            &format!("pairing {offer_id} dropped: its offer ended"),
        );
        shared.publish(Event::DevicePairResolved {
            offer_id,
            device_id: None,
        });
    }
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
    let now = now_millis();
    drop_ended(shared, now);
    let offer = lock(&shared.devices.pairing.offers)
        .issue(
            relay_url,
            &relay_client::machine_id(&key),
            key.public(),
            now,
        )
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
        machine_id: offer.machine_id,
        server_public_key: offer.server_key.to_base64(),
        expires_at: offer.expires_at,
    }))
}

fn confirm(shared: &Shared, p: &DevicePairConfirm) -> ApiResult {
    let devices = &shared.devices;
    let now = now_millis();
    drop_ended(shared, now);
    let Some(request) = lock(&devices.pairing.pending).take(&p.offer_id, now) else {
        // No device waits yet: a reject withdraws the open offer, so no handshake can use it.
        if !p.accept && lock(&devices.pairing.offers).withdraw(&p.offer_id) {
            shared.log(
                "devices",
                &format!("pairing offer {} withdrawn", p.offer_id),
            );
            resolved(shared, &p.offer_id, None);
            return Ok(json!(DevicePairConfirmResult { device: None }));
        }
        return Err(not_found("pairing", &p.offer_id));
    };
    if !p.accept {
        shared.log("devices", &format!("pairing {} dropped", p.offer_id));
        resolved(shared, &p.offer_id, None);
        return Ok(json!(DevicePairConfirmResult { device: None }));
    }
    let added = devices.add(&request.device_name, request.device_key);
    // The request is gone either way: a failed add is not tried again, so the clients that show
    // it drop it as well.
    let device = added.as_ref().ok();
    resolved(shared, &p.offer_id, device.map(|d| d.id.clone()));
    let device = added.map_err(|e| {
        shared.log("devices", &format!("pairing {} failed: {e}", p.offer_id));
        match e.kind() {
            std::io::ErrorKind::AlreadyExists => (ErrorCode::Conflict, e.to_string()),
            _ => write_failed(shared, &e),
        }
    })?;
    shared.log(
        "devices",
        &format!(
            "paired {} ({}) by offer {}",
            device.id, device.name, p.offer_id
        ),
    );
    Ok(json!(DevicePairConfirmResult {
        device: Some(device)
    }))
}

fn resolved(shared: &Shared, offer_id: &str, device_id: Option<String>) {
    shared.publish(Event::DevicePairResolved {
        offer_id: offer_id.to_string(),
        device_id,
    });
}

impl DeviceLink {
    /// Runs the server's side of a pairing handshake on `stream` (a relay connection) and holds
    /// the device as pending until `device.pair.confirm`; an event tells the local clients its
    /// name and the check code. Blocks until the handshake ends.
    pub fn accept_pairing<S: Read + Write>(
        &self,
        stream: &mut S,
    ) -> Result<PairingRequest, PairingError> {
        self.accept_pairing_of(None, stream)
    }

    /// [`DeviceLink::accept_pairing`] for the offer `expected` names (the one of a pairing
    /// stream); a handshake that names another offer is refused and takes none.
    pub(crate) fn accept_pairing_of<S: Read + Write>(
        &self,
        expected: Option<&str>,
        stream: &mut S,
    ) -> Result<PairingRequest, PairingError> {
        let shared = &self.shared;
        let key = shared.devices.server_key()?;
        let book = &shared.devices.pairing.offers;
        let mut until = 0;
        let result = pair_as_server(stream, &key, |id| {
            if expected.is_some_and(|expected| expected != id) {
                return None;
            }
            let mut book = lock(book);
            until = book.expires_at(id).unwrap_or(0);
            book.take(id, now_millis())
        });
        let request = result.inspect_err(|e| {
            shared.log("devices", &format!("pairing handshake failed: {e}"));
        })?;
        drop_ended(shared, now_millis());
        let mut pending = lock(&shared.devices.pairing.pending);
        pending.hold(request.offer_id.clone(), request.clone(), until);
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

#[cfg(test)]
mod tests {
    use super::Pending;

    #[test]
    fn a_pending_entry_waits_until_its_offer_ends() {
        let mut pending = Pending::default();
        pending.hold("pair-a".into(), "Pixel", 1000);
        assert_eq!(pending.take("pair-a", 999), Some("Pixel"));
        assert_eq!(pending.take("pair-a", 999), None);
        pending.hold("pair-b".into(), "Pixel", 1000);
        assert_eq!(pending.take("pair-b", 1000), None);
        assert_eq!(pending.take("pair-b", 1), None);
    }

    #[test]
    fn the_entries_of_ended_offers_are_dropped() {
        let mut pending = Pending::default();
        pending.hold("pair-a".into(), "Pixel", 1000);
        pending.hold("pair-b".into(), "iPhone", 2000);
        assert_eq!(pending.drop_ended(999), Vec::<String>::new());
        assert_eq!(pending.drop_ended(1000), vec!["pair-a".to_string()]);
        assert_eq!(pending.take("pair-b", 1500), Some("iPhone"));
    }
}
