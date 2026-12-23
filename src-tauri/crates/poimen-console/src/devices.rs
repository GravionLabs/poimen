//! `poimen devices`: pairs, lists and revokes the phones of the local server (ADR 0037).

use std::io::{BufRead, Write};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use poimen_client::protocol::{
    Device, DeviceListResult, DevicePairConfirmResult, DevicePairOffer, ErrorCode, Event,
};
use poimen_client::{Client, ClientError};
use qrcode::QrCode;
use qrcode::render::unicode::Dense1x2;
use serde_json::{Value, json};

use crate::cli::DevicesCommand;
use crate::commands::Failure;

/// Runs `command` against the server. `home` has the config with `relay.url`; `input` answers
/// the question of `pair`. `terminal` says that stdin and stdout both are terminals: `pair`
/// refuses without one, as the offer holds a secret and the answer must come from a person.
pub fn run(
    client: &Client,
    home: Option<&Path>,
    command: &DevicesCommand,
    terminal: bool,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    match command {
        DevicesCommand::Pair { relay } => {
            if !terminal {
                return Err(Failure(NO_TERMINAL.into()));
            }
            let relay = match relay {
                Some(url) => url.clone(),
                None => configured_relay(home)?,
            };
            pair(client, &relay, input, out)
        }
        DevicesCommand::List { json } => list(client, *json, out),
        DevicesCommand::Revoke { device } => {
            let device = find(client, device)?;
            client.request("device.revoke", json!({ "id": device.id }))?;
            writeln!(out, "revoked {} ({})", printable(&device.name), device.id)?;
            Ok(())
        }
        DevicesCommand::Approvals { device, allow } => {
            let device = find(client, device)?;
            client.request(
                "device.set",
                json!({ "id": device.id, "allow_approvals": allow }),
            )?;
            let may = if *allow { "may" } else { "may not" };
            writeln!(
                out,
                "{} ({}) {may} approve permission requests",
                printable(&device.name),
                device.id
            )?;
            Ok(())
        }
    }
}

/// `relay.url` of the user's config.json, the setting the app writes.
fn configured_relay(home: Option<&Path>) -> Result<String, Failure> {
    let root = match home.map(|h| std::fs::read_to_string(poimen_core::settings::config_path(h))) {
        Some(Ok(text)) => poimen_core::jsonc::from_str::<Value>(&text)
            .map_err(|e| Failure(format!("config.json is not valid JSON ({e})")))?,
        Some(Err(e)) if e.kind() != std::io::ErrorKind::NotFound => {
            return Err(Failure(format!("config.json cannot be read ({e})")));
        }
        _ => Value::Null,
    };
    root.pointer("/relay/url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| !url.is_empty())
        .map(String::from)
        .ok_or_else(|| {
            Failure("no relay: pass --relay <url> or set `relay.url` in config.json".into())
        })
}

fn devices(client: &Client) -> Result<Vec<Device>, Failure> {
    let answer = client.request("device.list", json!({}))?;
    let result: DeviceListResult = serde_json::from_value(answer).map_err(parse_error)?;
    Ok(result.devices)
}

fn parse_error(e: serde_json::Error) -> Failure {
    Failure(format!("unexpected answer: {e}"))
}

/// The device with the id `wanted`, else the only one with that name.
fn find(client: &Client, wanted: &str) -> Result<Device, Failure> {
    let mut all = devices(client)?;
    if let Some(i) = all.iter().position(|d| d.id == wanted) {
        return Ok(all.swap_remove(i));
    }
    all.retain(|d| d.name == wanted);
    match all.len() {
        0 => Err(Failure(format!(
            "no paired device {wanted:?} (see `poimen devices list`)"
        ))),
        1 => Ok(all.remove(0)),
        _ => {
            let ids: Vec<&str> = all.iter().map(|d| d.id.as_str()).collect();
            Err(Failure(format!(
                "several devices are called {wanted:?}; use an id: {}",
                ids.join(", ")
            )))
        }
    }
}

fn list(client: &Client, json: bool, out: &mut dyn Write) -> Result<(), Failure> {
    let all = devices(client)?;
    if json {
        writeln!(out, "{}", json!(all))?;
    } else if all.is_empty() {
        writeln!(
            out,
            "no paired devices (pair one with `poimen devices pair`)"
        )?;
    } else {
        let now = now_millis();
        for d in &all {
            let seen = match d.last_seen {
                Some(at) => format!("seen {}", ago(now, at)),
                None => "never seen".into(),
            };
            let approvals = if d.allow_approvals { "on" } else { "off" };
            writeln!(
                out,
                "{}  {}  paired {}  {seen}  approvals {approvals}",
                d.id,
                printable(&d.name),
                ago(now, d.paired_at)
            )?;
        }
    }
    Ok(())
}

fn ago(now: u64, at: u64) -> String {
    let minutes = now.saturating_sub(at) / 60_000;
    match minutes {
        0 => "just now".into(),
        1..60 => format!("{minutes} min ago"),
        60..1440 => format!("{} h ago", minutes / 60),
        _ => format!("{} d ago", minutes / 1440),
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// A device names itself: no escape sequences or direction overrides reach the terminal, where
/// they could change what the user reads before confirming.
fn printable(name: &str) -> String {
    name.chars()
        .map(|c| match c {
            '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' => '\u{fffd}',
            '\u{2060}'..='\u{2069}' | '\u{feff}' => '\u{fffd}',
            c if c.is_control() => '\u{fffd}',
            c => c,
        })
        .collect()
}

/// `uri` as a QR code in half blocks, light modules drawn, for the usual dark terminal.
fn qr(uri: &str) -> Result<String, Failure> {
    let code = QrCode::new(uri.as_bytes()).map_err(|e| Failure(format!("no QR code: {e}")))?;
    Ok(code
        .render::<Dense1x2>()
        .dark_color(Dense1x2::Light)
        .light_color(Dense1x2::Dark)
        .build())
}

fn pair(
    client: &Client,
    relay: &str,
    input: &mut dyn BufRead,
    out: &mut dyn Write,
) -> Result<(), Failure> {
    // Before the offer exists, so the device's event cannot be missed.
    let events = client.subscribe()?;
    let answer = client.request("device.pair.start", json!({ "relay_url": relay }))?;
    let offer: DevicePairOffer = serde_json::from_value(answer).map_err(parse_error)?;
    writeln!(out, "{}\n{}\n", qr(&offer.uri)?, offer.uri)?;
    writeln!(
        out,
        "Scan the code with the poimen app on your phone. It holds a one-time secret and \
         expires in 5 minutes.\nWaiting for the device (Ctrl+C cancels)..."
    )?;
    out.flush()?;

    let (tx, rx) = mpsc::channel();
    let offer_id = offer.offer_id.clone();
    thread::spawn(move || {
        for event in events {
            let found = match event {
                Ok(Event::DevicePairRequested {
                    offer_id: id,
                    name,
                    check_code,
                }) if id == offer_id => Ok(Some((name, check_code))),
                Ok(Event::DevicePairResolved { offer_id: id, .. }) if id == offer_id => Ok(None),
                Ok(_) => continue,
                Err(e) => Err(e.to_string()),
            };
            let _ = tx.send(found);
            return;
        }
    });
    let left = Duration::from_millis(offer.expires_at.saturating_sub(now_millis()));
    let (name, check_code) = match rx.recv_timeout(left) {
        Ok(Ok(Some(request))) => request,
        Ok(Ok(None)) => return Err(Failure(ANSWERED_ELSEWHERE.into())),
        Ok(Err(e)) => return Err(Failure(format!("connection to poimen-server ended: {e}"))),
        Err(RecvTimeoutError::Disconnected) => {
            return Err(Failure("connection to poimen-server ended".into()));
        }
        Err(RecvTimeoutError::Timeout) => {
            return Err(Failure(
                "no device answered before the offer expired; run `poimen devices pair` again"
                    .into(),
            ));
        }
    };

    writeln!(out, "\nDevice:     {}", printable(&name))?;
    writeln!(out, "Check code: {}", printable(&check_code))?;
    write!(out, "Pair it only if the phone shows the same code. [y/N] ")?;
    out.flush()?;
    let mut line = String::new();
    // No answer (end of input, a read error) is a no.
    let accept = input.read_line(&mut line).is_ok() && matches!(line.trim(), "y" | "Y");
    let answer = client.request(
        "device.pair.confirm",
        json!({ "offer_id": offer.offer_id, "accept": accept }),
    );
    let result: DevicePairConfirmResult = match answer {
        Ok(value) => serde_json::from_value(value).map_err(parse_error)?,
        Err(ClientError::Server {
            code: ErrorCode::NotFound,
            ..
        }) => return Err(Failure(gone(now_millis(), offer.expires_at).into())),
        Err(e) => return Err(e.into()),
    };
    match result.device {
        Some(device) => {
            writeln!(out, "paired {} ({})", printable(&device.name), device.id)?;
            Ok(())
        }
        None => Err(Failure("rejected, the device is not paired".into())),
    }
}

const ANSWERED_ELSEWHERE: &str =
    "another client already answered this pairing (see `poimen devices list`)";

const NO_TERMINAL: &str = "`poimen devices pair` needs a terminal: it prints a one-time secret \
     and asks you to compare a check code (over ssh, use `ssh -t`)";

/// Why the server no longer knows the offer.
fn gone(now: u64, expires_at: u64) -> &'static str {
    if now >= expires_at {
        "the offer expired before you answered; run `poimen devices pair` again"
    } else {
        ANSWERED_ELSEWHERE
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qr_code_is_drawn_in_half_blocks() {
        let drawn = qr("poimen-pair:v1?id=pair-1").unwrap();
        assert!(drawn.lines().count() > 10, "{drawn}");
        assert!(drawn.chars().all(|c| " ▀▄█\n".contains(c)), "{drawn}");
        assert!(drawn.contains('▀') || drawn.contains('▄'), "{drawn}");
    }

    #[test]
    fn an_offer_gone_after_its_end_has_expired() {
        assert_eq!(gone(999, 1000), ANSWERED_ELSEWHERE);
        assert!(gone(1000, 1000).contains("offer expired"));
    }

    #[test]
    fn a_device_name_cannot_write_to_the_terminal() {
        assert_eq!(
            printable("a\x1b[2Jb\r\u{202e}c"),
            "a\u{fffd}[2Jb\u{fffd}\u{fffd}c"
        );
        assert_eq!(printable("Jérôme's Pixel 9"), "Jérôme's Pixel 9");
    }
}
