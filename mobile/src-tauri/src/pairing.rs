//! Pairing through the relay (ADR 0037 steps 2 and 3): the handshake of `pair_as_device` on the
//! stream `pair:<offer id>`, then the wait for the user's confirmation on the machine, which
//! shows as the first session the machine accepts.

use std::io::{self, Read, Write};
use std::sync::mpsc as std_mpsc;
use std::time::Duration;

use poimen_link::{CheckCode, PairingError, PairingOffer, StaticKey, pair_as_device};
use tokio::sync::mpsc;
use tokio::time::{sleep, timeout};
use tokio_tungstenite::tungstenite::Bytes;

use crate::link::{self, Link};
use crate::machines::PairedMachine;
use crate::relay::{self, LinkError, STEP_TIMEOUT};

/// How often the phone tries a session while the machine waits for the user.
pub const CONFIRM_RETRY: Duration = Duration::from_secs(2);

/// Why a pairing did not reach a check code.
#[derive(Debug)]
pub enum PairFailure {
    /// The offer's five minutes are over: the machine shows a new one.
    Expired,
    /// The machine did not take the offer (unknown, used, withdrawn) or the handshake failed.
    Refused(String),
    /// The relay or the machine could not be reached.
    Link(LinkError),
}

impl std::fmt::Display for PairFailure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Expired => {
                f.write_str("the pairing code has expired; show a new one on the machine")
            }
            Self::Refused(e) => write!(f, "the machine refused the pairing: {e}"),
            Self::Link(e) => e.fmt(f),
        }
    }
}

/// Runs the pairing handshake for `offer` through its relay; the check code to show.
pub async fn pair(
    offer: &PairingOffer,
    key: &StaticKey,
    device_name: &str,
    now_ms: u64,
) -> Result<CheckCode, PairFailure> {
    if offer.is_expired(now_ms) {
        return Err(PairFailure::Expired);
    }
    let session = format!("pair:{}", offer.offer_id);
    let mut ws = relay::connect(&offer.relay_url, &offer.machine_id, &session)
        .await
        .map_err(PairFailure::Link)?;
    let (in_tx, in_rx) = std_mpsc::channel::<Bytes>();
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<Vec<u8>>();
    let (offer, key, name) = (offer.clone(), key.clone(), device_name.to_string());
    // `pair_as_device` reads and writes a blocking stream; the frames cross to it by channels.
    let handshake = tokio::task::spawn_blocking(move || {
        let mut stream = FrameStream {
            inbound: in_rx,
            outbound: out_tx,
            inbox: Vec::new(),
            out: Vec::new(),
        };
        pair_as_device(&mut stream, &offer, &key, &name, now_ms)
    });
    loop {
        tokio::select! {
            frame = out_rx.recv() => match frame {
                Some(frame) => {
                    if relay::send_binary(&mut ws, frame).await.is_err() {
                        break;
                    }
                }
                // The handshake is over and has dropped its stream.
                None => break,
            },
            payload = timeout(STEP_TIMEOUT, relay::next_binary(&mut ws)) => match payload {
                Ok(Some(payload)) => {
                    let _ = in_tx.send(payload);
                }
                Ok(None) | Err(_) => break,
            },
        }
    }
    // The handshake reads the end of the stream from here on.
    drop(in_tx);
    let _ = timeout(STEP_TIMEOUT, ws.close(None)).await;
    let result = handshake
        .await
        .map_err(|e| PairFailure::Refused(e.to_string()))?;
    result.map_err(|e| match e {
        PairingError::Expired => PairFailure::Expired,
        PairingError::Io(_) => PairFailure::Refused("the machine closed the pairing".into()),
        other => PairFailure::Refused(other.to_string()),
    })
}

/// Waits until the machine accepts a session of `key`, which it does once the user confirmed;
/// tries every [`CONFIRM_RETRY`] until `deadline_ms` (the end of the offer), then gives the last
/// error. `now_ms` is the wall clock.
pub async fn await_confirmation(
    machine: &PairedMachine,
    key: &StaticKey,
    deadline_ms: u64,
    now_ms: impl Fn() -> u64,
) -> Result<Link, LinkError> {
    loop {
        match link::open(machine, key).await {
            Ok(link) => return Ok(link),
            Err(error) if now_ms() >= deadline_ms => return Err(error),
            Err(_) => sleep(CONFIRM_RETRY).await,
        }
    }
}

/// The device's pairing stream as a blocking byte stream: written bytes go out as one frame per
/// flush, received frames are read in order, and the end of the channel reads as end of file.
struct FrameStream {
    inbound: std_mpsc::Receiver<Bytes>,
    outbound: mpsc::UnboundedSender<Vec<u8>>,
    inbox: Vec<u8>,
    out: Vec<u8>,
}

impl Read for FrameStream {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.inbox.is_empty() {
            match self.inbound.recv() {
                Ok(payload) => self.inbox.extend_from_slice(&payload),
                Err(_) => return Ok(0),
            }
        }
        let n = buf.len().min(self.inbox.len());
        buf[..n].copy_from_slice(&self.inbox[..n]);
        self.inbox.drain(..n);
        Ok(n)
    }
}

impl Write for FrameStream {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.out.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        let frame = std::mem::take(&mut self.out);
        self.outbound
            .send(frame)
            .map_err(|_| io::Error::from(io::ErrorKind::BrokenPipe))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_stream_sends_one_frame_per_flush_and_reads_frames_in_order() {
        let (in_tx, in_rx) = std_mpsc::channel();
        let (out_tx, mut out_rx) = mpsc::unbounded_channel();
        let mut stream = FrameStream {
            inbound: in_rx,
            outbound: out_tx,
            inbox: Vec::new(),
            out: Vec::new(),
        };
        stream.write_all(b"ab").unwrap();
        stream.write_all(b"c").unwrap();
        stream.flush().unwrap();
        assert_eq!(out_rx.try_recv().unwrap(), b"abc");
        assert!(out_rx.try_recv().is_err());

        in_tx.send(Bytes::from_static(b"12")).unwrap();
        in_tx.send(Bytes::from_static(b"345")).unwrap();
        drop(in_tx);
        let mut read = Vec::new();
        stream.read_to_end(&mut read).unwrap();
        assert_eq!(read, b"12345");
    }

    #[test]
    fn a_flush_after_the_pump_ended_is_a_broken_pipe() {
        let (_in_tx, in_rx) = std_mpsc::channel();
        let (out_tx, out_rx) = mpsc::unbounded_channel();
        drop(out_rx);
        let mut stream = FrameStream {
            inbound: in_rx,
            outbound: out_tx,
            inbox: Vec::new(),
            out: Vec::new(),
        };
        stream.write_all(b"x").unwrap();
        assert_eq!(
            stream.flush().unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
    }
}
