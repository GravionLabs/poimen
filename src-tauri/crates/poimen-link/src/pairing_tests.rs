use std::collections::VecDeque;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread;

use super::*;
use crate::offer::{OFFER_TTL_MS, OfferBook};

/// One end of an in-process byte stream; the other end dropped reads as the end of the stream.
struct End {
    tx: Sender<Vec<u8>>,
    rx: Receiver<Vec<u8>>,
    buf: VecDeque<u8>,
}

fn pipe() -> (End, End) {
    let (a_tx, b_rx) = channel();
    let (b_tx, a_rx) = channel();
    (
        End {
            tx: a_tx,
            rx: a_rx,
            buf: VecDeque::new(),
        },
        End {
            tx: b_tx,
            rx: b_rx,
            buf: VecDeque::new(),
        },
    )
}

impl Read for End {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.buf.is_empty() {
            match self.rx.recv() {
                Ok(bytes) => self.buf.extend(bytes),
                Err(_) => return Ok(0),
            }
        }
        let n = out.len().min(self.buf.len());
        for (slot, byte) in out.iter_mut().zip(self.buf.drain(..n)) {
            *slot = byte;
        }
        Ok(n)
    }
}

impl Write for End {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.tx
            .send(bytes.to_vec())
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

const NOW: u64 = 1_000_000;

struct Machine {
    key: StaticKey,
    book: Arc<Mutex<OfferBook>>,
}

impl Machine {
    fn new() -> Self {
        Self {
            key: StaticKey::generate().unwrap(),
            book: Arc::default(),
        }
    }

    fn offer(&self) -> PairingOffer {
        self.book
            .lock()
            .unwrap()
            .issue(
                "wss://relay.example",
                &"a".repeat(64),
                self.key.public(),
                NOW,
            )
            .unwrap()
    }

    /// Runs the server's side on a thread of its own, taking offers from the book at `now`.
    fn serve(
        &self,
        mut end: End,
        now: u64,
    ) -> thread::JoinHandle<Result<PairingRequest, PairingError>> {
        let key = self.key.clone();
        let book = Arc::clone(&self.book);
        thread::spawn(move || {
            pair_as_server(&mut end, &key, |id| book.lock().unwrap().take(id, now))
        })
    }
}

/// Runs the device's side against `machine` with `offer`, both at `now`.
fn pair(
    machine: &Machine,
    offer: &PairingOffer,
    device_key: &StaticKey,
    now: u64,
) -> (
    Result<CheckCode, PairingError>,
    Result<PairingRequest, PairingError>,
) {
    let (mut device_end, server_end) = pipe();
    let server = machine.serve(server_end, now);
    let device = pair_as_device(&mut device_end, offer, device_key, "Pixel", now);
    drop(device_end);
    (device, server.join().unwrap())
}

#[test]
fn the_right_secret_pairs_and_both_ends_show_the_same_check_code() {
    let machine = Machine::new();
    let offer = machine.offer();
    let device_key = StaticKey::generate().unwrap();
    let (device, server) = pair(&machine, &offer, &device_key, NOW);
    let code = device.unwrap();
    let request = server.unwrap();
    assert_eq!(request.check_code, code);
    assert_eq!(code.as_str().len(), 6);
    assert!(code.as_str().bytes().all(|b| b.is_ascii_digit()), "{code}");
    assert_eq!(request.device_key, device_key.public());
    assert_eq!(request.device_name, "Pixel");
    assert_eq!(request.offer_id, offer.offer_id);
}

#[test]
fn a_wrong_secret_fails_on_both_ends() {
    let machine = Machine::new();
    let mut offer = machine.offer();
    offer.secret = OfferSecret::from_bytes([1u8; 32]);
    let (device, server) = pair(&machine, &offer, &StaticKey::generate().unwrap(), NOW);
    assert!(matches!(device, Err(PairingError::Handshake)), "{device:?}");
    assert!(server.is_err(), "{server:?}");
}

#[test]
fn an_expired_offer_fails_on_both_ends() {
    let machine = Machine::new();
    let offer = machine.offer();
    let key = StaticKey::generate().unwrap();
    let later = NOW + OFFER_TTL_MS;
    let mut end = pipe().0;
    assert!(matches!(
        pair_as_device(&mut end, &offer, &key, "Pixel", later),
        Err(PairingError::Expired)
    ));
    // A device with a wrong clock still meets a server that refuses the offer.
    let (mut device_end, server_end) = pipe();
    let server = machine.serve(server_end, later);
    let device = pair_as_device(&mut device_end, &offer, &key, "Pixel", NOW);
    drop(device_end);
    assert!(device.is_err(), "{device:?}");
    assert!(matches!(
        server.join().unwrap(),
        Err(PairingError::UnknownOffer)
    ));
}

#[test]
fn an_offer_is_used_once_even_when_the_first_handshake_failed() {
    let machine = Machine::new();
    let offer = machine.offer();
    let mut guess = offer.clone();
    guess.secret = OfferSecret::from_bytes([2u8; 32]);
    let key = StaticKey::generate().unwrap();
    let (_, first) = pair(&machine, &guess, &key, NOW);
    assert!(first.is_err());
    let (device, server) = pair(&machine, &offer, &key, NOW);
    assert!(device.is_err(), "{device:?}");
    assert!(
        matches!(server, Err(PairingError::UnknownOffer)),
        "{server:?}"
    );
}

#[test]
fn a_server_with_another_key_is_refused_even_with_the_secret() {
    let machine = Machine::new();
    let offer = machine.offer();
    // The impostor read the QR code: it has the secret, not the machine's private key.
    let impostor = Machine {
        key: StaticKey::generate().unwrap(),
        book: Arc::clone(&machine.book),
    };
    let (device, server) = pair(&impostor, &offer, &StaticKey::generate().unwrap(), NOW);
    assert!(
        matches!(device, Err(PairingError::WrongServer)),
        "{device:?}"
    );
    assert!(server.is_err(), "{server:?}");
}

#[test]
fn a_man_in_the_middle_without_the_secret_gets_no_matching_check_code() {
    let machine = Machine::new();
    let offer = machine.offer();
    let device_key = StaticKey::generate().unwrap();
    // Mallory answers the device with her own key and relays to the machine with her own device
    // key; she knows the server's public key and the offer id, but not the secret.
    let mallory_server = StaticKey::generate().unwrap();
    let mallory_device = StaticKey::generate().unwrap();
    let mut forged = offer.clone();
    forged.secret = OfferSecret::from_bytes([3u8; 32]);

    let (mut device_end, mut mallory_from_device) = pipe();
    let (mut mallory_to_server, server_end) = pipe();
    let server = machine.serve(server_end, NOW);
    let toward_server = {
        let forged = forged.clone();
        thread::spawn(move || {
            pair_as_device(
                &mut mallory_to_server,
                &forged,
                &mallory_device,
                "Pixel",
                NOW,
            )
        })
    };
    let toward_device = thread::spawn(move || {
        pair_as_server(&mut mallory_from_device, &mallory_server, |_| {
            Some(forged.secret.clone())
        })
    });
    let device = pair_as_device(&mut device_end, &offer, &device_key, "Pixel", NOW);
    drop(device_end);

    assert!(device.is_err(), "{device:?}");
    assert!(toward_device.join().unwrap().is_err());
    assert!(toward_server.join().unwrap().is_err());
    assert!(server.join().unwrap().is_err());
}

#[test]
fn a_name_must_be_short_and_printable() {
    let machine = Machine::new();
    let key = StaticKey::generate().unwrap();
    let mut end = pipe().0;
    for name in ["", "  ", "a\nb", &"x".repeat(MAX_DEVICE_NAME + 1)] {
        assert!(matches!(
            pair_as_device(&mut end, &machine.offer(), &key, name, NOW),
            Err(PairingError::Malformed("name"))
        ));
    }
}
