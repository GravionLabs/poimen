//! The machines this device paired with, kept in a JSON file of the app's data. The file holds
//! no secret: the server's key is public, and the device key lives in a [`DeviceKeyStore`].
//!
//! [`DeviceKeyStore`]: crate::keystore::DeviceKeyStore

use std::io;
use std::path::{Path, PathBuf};

use poimen_link::{PairingOffer, PublicKey};
use serde::{Deserialize, Serialize};

/// One paired machine: whom to reach (the server's key), where (the relay and the machine id
/// there) and when it was last reached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedMachine {
    pub machine_id: String,
    pub name: String,
    pub relay_url: String,
    pub server_key: PublicKey,
    /// Milliseconds since the epoch; `None` before the first session.
    pub last_seen: Option<u64>,
}

impl PairedMachine {
    /// The machine an accepted offer pairs with, named after the start of its id.
    pub fn from_offer(offer: &PairingOffer) -> Self {
        Self {
            machine_id: offer.machine_id.clone(),
            name: format!("Machine {}", offer.machine_id.get(..8).unwrap_or_default()),
            relay_url: offer.relay_url.clone(),
            server_key: offer.server_key,
            last_seen: None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
struct BookFile {
    machines: Vec<PairedMachine>,
}

/// The paired machines and the file they are kept in.
pub struct MachineBook {
    path: PathBuf,
    machines: Vec<PairedMachine>,
}

impl MachineBook {
    /// Reads the book at `path`; a missing or unreadable file is an empty book, which the next
    /// save replaces.
    pub fn load(path: &Path) -> Self {
        let machines = std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<BookFile>(&text).ok())
            .map(|file| file.machines)
            .unwrap_or_default();
        Self {
            path: path.to_path_buf(),
            machines,
        }
    }

    pub fn machines(&self) -> &[PairedMachine] {
        &self.machines
    }

    pub fn get(&self, machine_id: &str) -> Option<&PairedMachine> {
        self.machines.iter().find(|m| m.machine_id == machine_id)
    }

    /// Adds a machine, or replaces the one of the same id (a machine paired again) keeping its
    /// name.
    pub fn add(&mut self, machine: PairedMachine) -> io::Result<()> {
        match self
            .machines
            .iter_mut()
            .find(|m| m.machine_id == machine.machine_id)
        {
            Some(known) => {
                let name = std::mem::take(&mut known.name);
                *known = PairedMachine { name, ..machine };
            }
            None => self.machines.push(machine),
        }
        self.save()
    }

    /// Notes that the machine was reached at `now_ms`; unknown ids are ignored.
    pub fn seen(&mut self, machine_id: &str, now_ms: u64) -> io::Result<()> {
        let Some(machine) = self
            .machines
            .iter_mut()
            .find(|m| m.machine_id == machine_id)
        else {
            return Ok(());
        };
        machine.last_seen = Some(now_ms);
        self.save()
    }

    /// Deletes the machine with its public key; whether the book had it. When the book cannot be
    /// written it keeps the machine.
    pub fn remove(&mut self, machine_id: &str) -> io::Result<bool> {
        let Some(at) = self
            .machines
            .iter()
            .position(|m| m.machine_id == machine_id)
        else {
            return Ok(false);
        };
        let machine = self.machines.remove(at);
        if let Err(e) = self.save() {
            self.machines.insert(at, machine);
            return Err(e);
        }
        Ok(true)
    }

    /// Writes the book to a temporary file next to it and renames that over the old one, so a
    /// crash leaves the old or the new book, never half of one.
    fn save(&self) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let file = BookFile {
            machines: self.machines.clone(),
        };
        let text = serde_json::to_string_pretty(&file).map_err(io::Error::other)?;
        let partial = self.path.with_extension("json.partial");
        std::fs::write(&partial, text)?;
        std::fs::rename(&partial, &self.path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACHINE: &str = "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925";

    fn machine(relay: &str) -> PairedMachine {
        PairedMachine {
            machine_id: MACHINE.into(),
            name: "Machine 66687aad".into(),
            relay_url: relay.into(),
            server_key: PublicKey::from_bytes(&[9u8; 32]).unwrap(),
            last_seen: None,
        }
    }

    #[test]
    fn an_offer_gives_a_machine_named_after_its_id() {
        let uri = format!(
            "poimen-pair:v1?relay=wss%3A%2F%2Fr&machine={MACHINE}&key=CQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQkJCQk&id=pair-1&secret=BwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwcHBwc&expires=1"
        );
        let offer = PairingOffer::parse(&uri).unwrap();
        assert_eq!(PairedMachine::from_offer(&offer), machine("wss://r"));
    }

    #[test]
    fn a_saved_book_is_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("data").join("machines.json");
        let mut book = MachineBook::load(&path);
        assert!(book.machines().is_empty());
        book.add(machine("wss://r")).unwrap();
        book.seen(MACHINE, 1234).unwrap();

        let again = MachineBook::load(&path);
        assert_eq!(
            again.machines(),
            [PairedMachine {
                last_seen: Some(1234),
                ..machine("wss://r")
            }]
        );
        assert!(!path.with_extension("json.partial").exists());
    }

    #[test]
    fn the_file_holds_the_public_fields_only() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        MachineBook::load(&path).add(machine("wss://r")).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        let file: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut keys: Vec<&str> = file["machines"][0]
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(
            keys,
            ["lastSeen", "machineId", "name", "relayUrl", "serverKey"]
        );
    }

    #[test]
    fn pairing_again_replaces_the_machine_and_keeps_its_name() {
        let dir = tempfile::tempdir().unwrap();
        let mut book = MachineBook::load(&dir.path().join("machines.json"));
        book.add(PairedMachine {
            name: "Studio".into(),
            ..machine("wss://old")
        })
        .unwrap();
        book.add(machine("wss://new")).unwrap();
        assert_eq!(book.machines().len(), 1);
        assert_eq!(book.get(MACHINE).unwrap().relay_url, "wss://new");
        assert_eq!(book.get(MACHINE).unwrap().name, "Studio");
    }

    #[test]
    fn an_unreadable_file_is_an_empty_book() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        std::fs::write(&path, "{ half").unwrap();
        assert!(MachineBook::load(&path).machines().is_empty());
    }

    #[test]
    fn a_removed_machine_and_its_key_are_gone_after_a_reload() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        let other = PairedMachine {
            machine_id: "other".into(),
            server_key: PublicKey::from_bytes(&[5u8; 32]).unwrap(),
            ..machine("wss://r")
        };
        let mut book = MachineBook::load(&path);
        book.add(machine("wss://r")).unwrap();
        book.add(other.clone()).unwrap();
        let key = serde_json::to_value(machine("wss://r")).unwrap()["serverKey"]
            .as_str()
            .unwrap()
            .to_owned();

        assert!(book.remove(MACHINE).unwrap());
        assert!(!book.remove(MACHINE).unwrap(), "removed once");

        assert_eq!(MachineBook::load(&path).machines(), [other]);
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(!text.contains(MACHINE) && !text.contains(&key), "{text}");
    }

    #[test]
    fn a_remove_that_cannot_be_written_keeps_the_machine() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        let mut book = MachineBook::load(&path);
        book.add(machine("wss://r")).unwrap();
        // A directory where the partial file goes: the write fails on every platform.
        std::fs::create_dir(path.with_extension("json.partial")).unwrap();

        assert!(book.remove(MACHINE).is_err());

        assert_eq!(book.machines(), [machine("wss://r")]);
        assert_eq!(MachineBook::load(&path).machines(), [machine("wss://r")]);
    }

    #[test]
    fn seen_of_an_unknown_machine_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("machines.json");
        let mut book = MachineBook::load(&path);
        book.seen(MACHINE, 1).unwrap();
        assert!(!path.exists());
    }
}
