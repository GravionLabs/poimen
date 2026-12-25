//! The subscription of the TUI: every event asks for a new look at the server.

use super::*;
use poimen_client::agent::CANCEL_TICK;
use poimen_client::protocol::{ClientInfo, ClientKind};

/// Subscribes as a `tui` client and sends [`Msg::Changed`] for every event. A subscription that
/// ends is made again (the server removes one that fell behind, #2528, as after a suspend);
/// [`Msg::ServerGone`] only when there is no server to subscribe to.
pub(super) fn follow(client: &Client, tx: Sender<Msg>) -> Result<(), Error> {
    let client = client.clone();
    let subscribe = move |client: &Client| {
        client.subscribe_as(Some(ClientInfo {
            kind: ClientKind::Tui,
            pid: std::process::id(),
        }))
    };
    let mut events = subscribe(&client)?;
    thread::spawn(move || {
        loop {
            let ended = loop {
                match events.next() {
                    Some(Ok(_)) => {
                        if tx.send(Msg::Changed).is_err() {
                            return;
                        }
                    }
                    Some(Err(e)) => break e.to_string(),
                    None => break "connection ended".into(),
                }
            };
            thread::sleep(CANCEL_TICK);
            let Ok(again) = subscribe(&client) else {
                let _ = tx.send(Msg::ServerGone(ended));
                return;
            };
            events = again;
            // What changed while there was no subscription.
            if tx.send(Msg::Changed).is_err() {
                return;
            }
        }
    });
    Ok(())
}
