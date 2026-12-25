//! The trust anchors of ADR 0037: the server's static key (`server-key`), the paired devices
//! (`devices.json`), the live sessions of those devices and the local-only `device.*` requests;
//! pairing a new device is in `devices/pairing.rs`.
//!
//! Both files are written with mode 0600 in a 0700 directory, atomically (temp file and rename).
//! The private key never goes to a log or an answer: only [`StaticKey::to_file_text`] writes it.

use std::collections::HashMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use poimen_link::{PublicKey, StaticKey};
use poimen_protocol::files::{devices_file, server_key_file};
use poimen_protocol::{Device, DeviceListResult, DeviceRevoke, DeviceSet, ErrorCode, Request};
use serde::{Deserialize, Serialize};
use serde_json::json;

use poimen_client::transport::Conn;

use crate::connection::{ConnectionContext, handle_connection};
use crate::device_allow::Role;
use crate::store::{create_private_dir, sync_dir, write_private};
use crate::{ApiResult, Server, Shared, lock, not_found, now_millis, parsed};

mod pairing;

/// The version of `devices.json`; a newer one is not read (and so not overwritten by a pairing).
const VERSION: u32 = 1;

/// Whether `role` is a device that is no longer paired: its connection gets nothing more, also
/// one opened before the revoke.
pub(crate) fn revoked(shared: &Shared, role: &Role) -> bool {
    matches!(role, Role::Device { device_id } if !shared.devices.is_paired(device_id))
}

/// `device.list`, `device.revoke`, `device.set` and `device.pair.*`; `device_allow` keeps device
/// connections out.
pub(crate) fn dispatch(method: &str, shared: &Shared, request: &Request) -> ApiResult {
    let devices = &shared.devices;
    match method {
        m if m.starts_with("device.pair.") => pairing::dispatch(m, shared, request),
        "device.list" => {
            let key = devices.server_key().map_err(|e| {
                shared.log("devices", &format!("server key unavailable: {e}"));
                (ErrorCode::Internal, "the server key is unavailable".into())
            })?;
            Ok(json!(DeviceListResult {
                server_public_key: key.public().to_base64(),
                devices: devices.list(),
            }))
        }
        "device.revoke" => {
            let p: DeviceRevoke = parsed(request)?;
            let closed = devices
                .revoke(&p.id)
                .map_err(|e| write_failed(shared, &e))?
                .ok_or_else(|| not_found("device", &p.id))?;
            shared.log(
                "devices",
                &format!("revoked {}, closed {closed} connections", p.id),
            );
            Ok(json!({ "revoked": true, "closed": closed }))
        }
        "device.set" => {
            let p: DeviceSet = parsed(request)?;
            let device = devices
                .set_allow_approvals(&p.id, p.allow_approvals)
                .map_err(|e| write_failed(shared, &e))?
                .ok_or_else(|| not_found("device", &p.id))?;
            Ok(json!({ "device": device }))
        }
        other => Err((ErrorCode::UnknownMethod, format!("unknown method {other}"))),
    }
}

fn write_failed(shared: &Shared, e: &io::Error) -> (ErrorCode, String) {
    shared.log("devices", &format!("devices.json not written: {e}"));
    (
        ErrorCode::Internal,
        format!("devices.json not written: {e}"),
    )
}

impl Server {
    /// The way in for paired devices: pairing adds them, the relay client serves their
    /// connections. Taken before [`Server::serve`], which consumes the server.
    pub fn devices(&self) -> DeviceLink {
        DeviceLink {
            shared: Arc::clone(&self.shared),
        }
    }
}

/// Adds paired devices and serves their connections (ADR 0037). Nothing on the local socket
/// reaches it: a device connection exists only where the server's own code opens one.
#[derive(Clone)]
pub struct DeviceLink {
    pub(crate) shared: Arc<Shared>,
}

impl DeviceLink {
    /// Pairs a device with its public key; the end of a pairing. The device may not approve
    /// permission requests until `device.set` allows it.
    pub fn pair(&self, name: &str, public_key: PublicKey) -> io::Result<Device> {
        let device = self.shared.devices.add(name, public_key)?;
        self.shared.log(
            "devices",
            &format!("paired {} ({})", device.id, device.name),
        );
        Ok(device)
    }

    /// The server's public key, creating the key pair on first need.
    pub fn server_public_key(&self) -> io::Result<PublicKey> {
        self.shared.devices.server_key().map(|k| k.public())
    }

    /// Serves `conn` as a connection of the paired device `device_id`, on a thread of its own.
    /// Refused when the device is not paired; a revoke shuts the connection down at once.
    pub fn serve(&self, device_id: &str, conn: Conn) -> Result<(), (ErrorCode, String)> {
        let closer = conn.clone();
        self.serve_with(
            device_id,
            conn,
            Box::new(move || {
                let _ = closer.shutdown();
            }),
        )
    }

    /// As [`DeviceLink::serve`], with a connection that a revoke cannot shut down, like a named
    /// pipe: what then ends its events is the server's own check.
    #[cfg(test)]
    pub(crate) fn serve_without_shutdown(
        &self,
        device_id: &str,
        conn: Conn,
    ) -> Result<(), (ErrorCode, String)> {
        self.serve_with(device_id, conn, Box::new(|| {}))
    }

    /// Serves `conn` as [`DeviceLink::serve`] does, with `close` as what a revoke runs.
    pub(crate) fn serve_with(
        &self,
        device_id: &str,
        conn: Conn,
        close: Box<dyn Fn() + Send + Sync>,
    ) -> Result<(), (ErrorCode, String)> {
        let guard = self.shared.devices.open_session(device_id, close)?;
        let shared = Arc::clone(&self.shared);
        let context = ConnectionContext {
            role: Role::Device {
                device_id: device_id.to_string(),
            },
        };
        std::thread::spawn(move || {
            handle_connection(&shared, conn, &context);
            drop(guard);
        });
        Ok(())
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    devices: Vec<Device>,
}

/// A live connection of a device and what ends it.
struct Session {
    device_id: String,
    close: Box<dyn Fn() + Send + Sync>,
}

/// The server key, the paired devices and their live sessions.
pub(crate) struct Devices {
    key_file: PathBuf,
    devices_file: PathBuf,
    /// Created on first need and then kept.
    key: Mutex<Option<StaticKey>>,
    /// `None` when `devices.json` could not be read: no device is paired then, and nothing is
    /// written over the file.
    list: Mutex<Option<Vec<Device>>>,
    sessions: Mutex<HashMap<u64, Session>>,
    next_session: AtomicU64,
    /// Open offers and devices waiting for `device.pair.confirm`.
    pairing: pairing::Pairing,
}

impl Devices {
    /// Reads `devices.json` next to `state_file`; a missing file is no device. An unreadable or
    /// newer one pairs no device and is kept as it is; the reason goes to `log`.
    pub(crate) fn load(state_file: &Path, mut log: impl FnMut(&str)) -> Self {
        let devices_file = devices_file(state_file);
        let list = match fs::read_to_string(&devices_file) {
            Ok(text) => match serde_json::from_str::<File>(&text) {
                Ok(file) if file.version <= VERSION => Some(file.devices),
                Ok(file) => {
                    log(&format!(
                        "devices.json has version {}, newer than {VERSION}: no device is paired",
                        file.version
                    ));
                    None
                }
                Err(e) => {
                    log(&format!(
                        "devices.json is unreadable ({e}): no device is paired"
                    ));
                    None
                }
            },
            Err(e) if e.kind() == io::ErrorKind::NotFound => Some(Vec::new()),
            Err(e) => {
                log(&format!(
                    "devices.json is unreadable ({e}): no device is paired"
                ));
                None
            }
        };
        Self {
            key_file: server_key_file(state_file),
            devices_file,
            key: Mutex::new(None),
            list: Mutex::new(list),
            sessions: Mutex::default(),
            next_session: AtomicU64::new(1),
            pairing: pairing::Pairing::default(),
        }
    }

    /// The server's static key: read from `server-key`, or created there on first need. A file
    /// that exists but cannot be read is an error and is never replaced (the paired devices know
    /// its public key).
    pub(crate) fn server_key(&self) -> io::Result<StaticKey> {
        let mut key = lock(&self.key);
        if let Some(key) = key.as_ref() {
            return Ok(key.clone());
        }
        let loaded = match fs::read_to_string(&self.key_file) {
            Ok(text) => StaticKey::from_file_text(&text).map_err(io::Error::other)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                let new = StaticKey::generate().map_err(io::Error::other)?;
                write_atomic(&self.key_file, new.to_file_text().as_bytes())?;
                new
            }
            Err(e) => return Err(e),
        };
        *key = Some(loaded.clone());
        Ok(loaded)
    }

    pub(crate) fn list(&self) -> Vec<Device> {
        lock(&self.list).clone().unwrap_or_default()
    }

    pub(crate) fn is_paired(&self, device_id: &str) -> bool {
        lock(&self.list)
            .as_ref()
            .is_some_and(|l| l.iter().any(|d| d.id == device_id))
    }

    /// The id of the paired device with `key`; `None` for a key that is not paired.
    pub(crate) fn device_of_key(&self, key: &PublicKey) -> Option<String> {
        let key = key.to_base64();
        lock(&self.list)
            .as_ref()
            .and_then(|l| l.iter().find(|d| d.public_key == key))
            .map(|d| d.id.clone())
    }

    /// Whether the relay connection is needed at `now`: a device is paired or a pairing offer is
    /// open (ADR 0037).
    pub(crate) fn wants_relay(&self, now: u64) -> bool {
        !self.list().is_empty() || lock(&self.pairing.offers).has_open(now)
    }

    /// Whether the offer `offer_id` is open at `now`: a pairing stream is opened only for one.
    pub(crate) fn offer_is_open(&self, offer_id: &str, now: u64) -> bool {
        lock(&self.pairing.offers)
            .expires_at(offer_id)
            .is_some_and(|expires| now < expires)
    }

    /// Whether the paired device may answer permission requests (`allow_approvals`, #1989); read
    /// at each answer, so a change or a revoke counts at once.
    pub(crate) fn allows_approvals(&self, device_id: &str) -> bool {
        lock(&self.list)
            .as_ref()
            .is_some_and(|l| l.iter().any(|d| d.id == device_id && d.allow_approvals))
    }

    /// Adds a device with a new random id; the end of a pairing (ADR 0037).
    pub(crate) fn add(&self, name: &str, public_key: PublicKey) -> io::Result<Device> {
        let bytes = poimen_link::random_bytes::<8>().map_err(io::Error::other)?;
        let id = format!(
            "dev-{}",
            bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()
        );
        let device = Device {
            id,
            name: name.trim().to_string(),
            public_key: public_key.to_base64(),
            paired_at: now_millis(),
            last_seen: None,
            allow_approvals: false,
        };
        self.change(|list| {
            if list.iter().any(|d| d.public_key == device.public_key) {
                return Err(io::Error::new(
                    io::ErrorKind::AlreadyExists,
                    "this key is already paired",
                ));
            }
            list.push(device.clone());
            Ok(())
        })?;
        Ok(device)
    }

    /// Removes the device and ends its live sessions; `None` when it is not paired. Returns how
    /// many sessions were ended.
    fn revoke(&self, id: &str) -> io::Result<Option<usize>> {
        let mut found = false;
        self.change(|list| {
            let before = list.len();
            list.retain(|d| d.id != id);
            found = list.len() != before;
            Ok(())
        })?;
        if !found {
            return Ok(None);
        }
        let ended: Vec<Session> = {
            let mut sessions = lock(&self.sessions);
            let ids: Vec<u64> = sessions
                .iter()
                .filter(|(_, s)| s.device_id == id)
                .map(|(k, _)| *k)
                .collect();
            ids.iter().filter_map(|k| sessions.remove(k)).collect()
        };
        for session in &ended {
            (session.close)();
        }
        Ok(Some(ended.len()))
    }

    fn set_allow_approvals(&self, id: &str, allow: bool) -> io::Result<Option<Device>> {
        let mut changed = None;
        self.change(|list| {
            if let Some(device) = list.iter_mut().find(|d| d.id == id) {
                device.allow_approvals = allow;
                changed = Some(device.clone());
            }
            Ok(())
        })?;
        Ok(changed)
    }

    /// Registers a live session of the device and notes when it was seen; refused when the device
    /// is not paired. Dropping the guard ends the registration.
    pub(crate) fn open_session(
        self: &Arc<Self>,
        device_id: &str,
        close: Box<dyn Fn() + Send + Sync>,
    ) -> Result<SessionGuard, (ErrorCode, String)> {
        let id = self.next_session.fetch_add(1, Ordering::Relaxed);
        // Under the list lock, so a revoke cannot fall between the check and the registration.
        let mut list = lock(&self.list);
        let device = list
            .as_mut()
            .and_then(|l| l.iter_mut().find(|d| d.id == device_id))
            .ok_or_else(|| {
                (
                    ErrorCode::NotAllowed,
                    format!("device {device_id} is not paired"),
                )
            })?;
        device.last_seen = Some(now_millis());
        lock(&self.sessions).insert(
            id,
            Session {
                device_id: device_id.to_string(),
                close,
            },
        );
        // `last_seen` is a note, not a grant: a failed write only loses it.
        if let Some(list) = list.as_ref() {
            let _ = self.write(list);
        }
        Ok(SessionGuard {
            devices: Arc::clone(self),
            id,
        })
    }

    /// Applies `f` to the list and writes it; the list stays as it was when the write fails.
    fn change(&self, f: impl FnOnce(&mut Vec<Device>) -> io::Result<()>) -> io::Result<()> {
        let mut guard = lock(&self.list);
        let Some(list) = guard.as_ref() else {
            return Err(io::Error::other(
                "devices.json is unreadable and is left as it is",
            ));
        };
        let mut next = list.clone();
        f(&mut next)?;
        self.write(&next)?;
        *guard = Some(next);
        Ok(())
    }

    fn write(&self, devices: &[Device]) -> io::Result<()> {
        let text = serde_json::to_string_pretty(&File {
            version: VERSION,
            devices: devices.to_vec(),
        })
        .map_err(io::Error::other)?;
        write_atomic(&self.devices_file, text.as_bytes())
    }
}

/// The registration of a live device session; dropped when the connection ends.
pub(crate) struct SessionGuard {
    devices: Arc<Devices>,
    id: u64,
}

impl Drop for SessionGuard {
    fn drop(&mut self) {
        lock(&self.devices.sessions).remove(&self.id);
    }
}

/// Writes `path` whole or not at all: a 0600 temp file in the 0700 directory, then a rename.
fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    let _writing = crate::sealed::writing(path)?;
    if let Some(dir) = path.parent() {
        create_private_dir(dir)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    write_private(&tmp, data)?;
    fs::rename(&tmp, path)?;
    sync_dir(path.parent());
    Ok(())
}

#[cfg(test)]
#[path = "devices_tests.rs"]
mod tests;
