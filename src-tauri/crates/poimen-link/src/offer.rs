//! The pairing offer of ADR 0037: what the QR code on the machine carries, as one
//! `poimen-pair:` URI, and the server's book of open offers.

use std::collections::HashMap;
use std::fmt;

use base64::Engine as _;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;

use crate::key::{KeyError, PublicKey, random_bytes};

/// The scheme and version of the offer URI.
const URI_PREFIX: &str = "poimen-pair:v1?";
/// How long an offer can be used: five minutes (ADR 0037, "expires within minutes").
pub const OFFER_TTL_MS: u64 = 5 * 60 * 1000;
/// The length of the one-time secret: the Noise PSK length.
pub const SECRET_LEN: usize = 32;

/// The one-time secret of an offer, the pre-shared key of the pairing handshake. Its `Debug`
/// never shows it; it leaves only through [`PairingOffer::to_uri`].
#[derive(Clone, PartialEq, Eq)]
pub struct OfferSecret([u8; SECRET_LEN]);

impl OfferSecret {
    pub fn from_bytes(bytes: [u8; SECRET_LEN]) -> Self {
        Self(bytes)
    }

    pub fn as_bytes(&self) -> &[u8; SECRET_LEN] {
        &self.0
    }
}

impl fmt::Debug for OfferSecret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("OfferSecret(<redacted>)")
    }
}

/// An offer to pair one device: where to meet (the relay and the machine there), whom to expect
/// (the server's key), the one-time secret and until when it holds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingOffer {
    pub relay_url: String,
    /// The id the server registers under at the relay (`poimen_relay::wire::machine_id`): the
    /// device names it to reach the machine, and cannot derive it from `server_key`.
    pub machine_id: String,
    pub server_key: PublicKey,
    /// Sent in the clear in the first handshake message, so the server finds the secret.
    pub offer_id: String,
    pub secret: OfferSecret,
    /// Milliseconds since the epoch.
    pub expires_at: u64,
}

/// Why an offer URI could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferError {
    /// Not a `poimen-pair:v1?` URI.
    NotAnOffer,
    /// A field is missing, repeated or malformed; names the field.
    Field(&'static str),
}

impl fmt::Display for OfferError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAnOffer => f.write_str("not a poimen pairing offer"),
            Self::Field(name) => write!(f, "the offer's {name} is missing or malformed"),
        }
    }
}

impl std::error::Error for OfferError {}

impl PairingOffer {
    pub fn is_expired(&self, now_ms: u64) -> bool {
        now_ms >= self.expires_at
    }

    /// `poimen-pair:v1?relay=…&machine=…&key=…&id=…&secret=…&expires=…`; the key and the
    /// secret in unpadded base64url, the relay URL percent-encoded, the machine id in hex.
    pub fn to_uri(&self) -> String {
        format!(
            "{URI_PREFIX}relay={}&machine={}&key={}&id={}&secret={}&expires={}",
            percent_encode(&self.relay_url),
            percent_encode(&self.machine_id),
            URL_SAFE_NO_PAD.encode(self.server_key.as_bytes()),
            percent_encode(&self.offer_id),
            URL_SAFE_NO_PAD.encode(self.secret.as_bytes()),
            self.expires_at
        )
    }

    /// Reads [`PairingOffer::to_uri`]. Every field is required once; unknown ones are ignored,
    /// so a later version may add fields.
    pub fn parse(uri: &str) -> Result<Self, OfferError> {
        let query = uri
            .trim()
            .strip_prefix(URI_PREFIX)
            .ok_or(OfferError::NotAnOffer)?;
        let mut fields: HashMap<&str, String> = HashMap::new();
        for pair in query.split('&') {
            let (name, value) = pair.split_once('=').ok_or(OfferError::NotAnOffer)?;
            let field = field_name(name);
            let value = percent_decode(value).ok_or(OfferError::Field(field))?;
            if fields.insert(name, value).is_some() {
                return Err(OfferError::Field(field));
            }
        }
        let mut take = |name: &'static str| fields.remove(name).ok_or(OfferError::Field(name));
        let relay_url = take("relay")?;
        let machine_id = take("machine")?;
        let key = take("key")?;
        let offer_id = take("id")?;
        let secret = take("secret")?;
        let expires = take("expires")?;
        if relay_url.is_empty() || relay_url.chars().any(char::is_control) {
            return Err(OfferError::Field("relay"));
        }
        if !is_machine_id(&machine_id) {
            return Err(OfferError::Field("machine"));
        }
        if !is_offer_id(&offer_id) {
            return Err(OfferError::Field("id"));
        }
        let server_key = URL_SAFE_NO_PAD
            .decode(&key)
            .ok()
            .and_then(|b| PublicKey::from_bytes(&b).ok())
            .ok_or(OfferError::Field("key"))?;
        let secret = URL_SAFE_NO_PAD
            .decode(&secret)
            .ok()
            .and_then(|b| <[u8; SECRET_LEN]>::try_from(b).ok())
            .map(OfferSecret)
            .ok_or(OfferError::Field("secret"))?;
        let expires_at = expires.parse().map_err(|_| OfferError::Field("expires"))?;
        Ok(Self {
            relay_url,
            machine_id,
            server_key,
            offer_id,
            secret,
            expires_at,
        })
    }
}

/// The static name of a known field, for an error; `"field"` for an unknown one.
fn field_name(name: &str) -> &'static str {
    ["relay", "machine", "key", "id", "secret", "expires"]
        .into_iter()
        .find(|n| *n == name)
        .unwrap_or("field")
}

/// An offer id: what [`OfferBook::issue`] makes, 1 to 64 ASCII letters, digits or `-`.
pub fn is_offer_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// A machine id of the relay: 64 lowercase hex digits, a SHA-256.
fn is_machine_id(id: &str) -> bool {
    id.len() == 64
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn percent_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = std::str::from_utf8(bytes.get(i + 1..i + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The server's open offers. An offer is taken by the first handshake that names it, whether
/// the handshake then succeeds or not, so a secret can be tried once.
#[derive(Default)]
pub struct OfferBook {
    open: HashMap<String, (OfferSecret, u64)>,
}

impl OfferBook {
    /// A new offer with a random id and secret, valid for [`OFFER_TTL_MS`] from `now_ms`.
    pub fn issue(
        &mut self,
        relay_url: &str,
        machine_id: &str,
        server_key: PublicKey,
        now_ms: u64,
    ) -> Result<PairingOffer, KeyError> {
        self.open.retain(|_, (_, expires)| now_ms < *expires);
        let id = random_bytes::<8>()?;
        let offer = PairingOffer {
            relay_url: relay_url.to_string(),
            machine_id: machine_id.to_string(),
            server_key,
            offer_id: format!(
                "pair-{}",
                id.iter().map(|b| format!("{b:02x}")).collect::<String>()
            ),
            secret: OfferSecret(random_bytes::<SECRET_LEN>()?),
            expires_at: now_ms + OFFER_TTL_MS,
        };
        self.open.insert(
            offer.offer_id.clone(),
            (offer.secret.clone(), offer.expires_at),
        );
        Ok(offer)
    }

    /// Removes the offer and returns its secret; `None` for an unknown, used or expired offer.
    pub fn take(&mut self, offer_id: &str, now_ms: u64) -> Option<OfferSecret> {
        let (secret, expires) = self.open.remove(offer_id)?;
        (now_ms < expires).then_some(secret)
    }

    /// When the open offer ends; `None` for an unknown or used offer.
    pub fn expires_at(&self, offer_id: &str) -> Option<u64> {
        self.open.get(offer_id).map(|(_, expires)| *expires)
    }

    /// Whether an offer is open at `now_ms`: the relay connection is kept for it (ADR 0037).
    pub fn has_open(&self, now_ms: u64) -> bool {
        self.open.values().any(|(_, expires)| now_ms < *expires)
    }

    /// Removes the open offer, so no handshake can use it; `false` for an unknown or used offer.
    pub fn withdraw(&mut self, offer_id: &str) -> bool {
        self.open.remove(offer_id).is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MACHINE: &str = "66687aadf862bd776c8fc18b8e9f8e20089714856ee233b3902a591d0d5f2925";

    fn offer() -> PairingOffer {
        PairingOffer {
            relay_url: "wss://relay.example:8443/p?a=1&b=ä".into(),
            machine_id: MACHINE.into(),
            server_key: PublicKey::from_bytes(&[9u8; 32]).unwrap(),
            offer_id: "pair-0123456789abcdef".into(),
            secret: OfferSecret([7u8; SECRET_LEN]),
            expires_at: 1_765_000_000_000,
        }
    }

    #[test]
    fn an_offer_round_trips_through_its_uri() {
        let offer = offer();
        let uri = offer.to_uri();
        assert!(uri.starts_with("poimen-pair:v1?"), "{uri}");
        assert!(!uri.contains(' ') && !uri.contains("&b="), "{uri}");
        assert!(uri.contains(&format!("&machine={MACHINE}&")), "{uri}");
        assert_eq!(PairingOffer::parse(&uri).unwrap(), offer);
    }

    #[test]
    fn an_offer_without_a_valid_machine_id_is_refused() {
        let uri = offer().to_uri();
        let without: String = uri
            .split('&')
            .filter(|p| !p.starts_with("machine="))
            .collect::<Vec<_>>()
            .join("&");
        assert_eq!(
            PairingOffer::parse(&without),
            Err(OfferError::Field("machine"))
        );
        for bad in [
            "",
            "abc",
            MACHINE.to_uppercase().as_str(),
            MACHINE.replace('6', "g").as_str(),
        ] {
            let uri = uri.replace(MACHINE, bad);
            assert_eq!(
                PairingOffer::parse(&uri),
                Err(OfferError::Field("machine")),
                "{bad}"
            );
        }
    }

    #[test]
    fn an_unknown_field_is_ignored() {
        let uri = offer().to_uri() + "&later=1";
        assert_eq!(PairingOffer::parse(&uri).unwrap(), offer());
    }

    #[test]
    fn a_missing_repeated_or_malformed_field_is_refused() {
        let uri = offer().to_uri();
        assert_eq!(
            PairingOffer::parse("https://example.org"),
            Err(OfferError::NotAnOffer)
        );
        let without_secret: String = uri
            .split('&')
            .filter(|p| !p.starts_with("secret="))
            .collect::<Vec<_>>()
            .join("&");
        assert_eq!(
            PairingOffer::parse(&without_secret),
            Err(OfferError::Field("secret"))
        );
        assert_eq!(
            PairingOffer::parse(&(uri.clone() + "&id=pair-1")),
            Err(OfferError::Field("id"))
        );
        let short_key = uri.replace("key=", "key=AA");
        assert_eq!(
            PairingOffer::parse(&short_key),
            Err(OfferError::Field("key"))
        );
        let bad_time = uri.replace("expires=", "expires=x");
        assert_eq!(
            PairingOffer::parse(&bad_time),
            Err(OfferError::Field("expires"))
        );
    }

    #[test]
    fn debug_never_shows_the_secret() {
        let shown = format!("{:?}", offer());
        assert!(shown.contains("<redacted>"), "{shown}");
        assert!(!shown.contains("[7, 7"), "{shown}");
    }

    #[test]
    fn a_taken_offer_is_gone() {
        let mut book = OfferBook::default();
        let offer = book
            .issue("wss://r", MACHINE, offer().server_key, 1000)
            .unwrap();
        assert_eq!(offer.expires_at, 1000 + OFFER_TTL_MS);
        assert!(is_offer_id(&offer.offer_id), "{}", offer.offer_id);
        assert_eq!(book.take(&offer.offer_id, 1001), Some(offer.secret));
        assert_eq!(book.take(&offer.offer_id, 1002), None);
    }

    #[test]
    fn an_expired_offer_gives_no_secret_and_is_gone() {
        let mut book = OfferBook::default();
        let offer = book
            .issue("wss://r", MACHINE, offer().server_key, 0)
            .unwrap();
        assert_eq!(book.take(&offer.offer_id, OFFER_TTL_MS), None);
        assert_eq!(book.take(&offer.offer_id, 1), None);
    }

    #[test]
    fn a_withdrawn_offer_gives_no_secret() {
        let mut book = OfferBook::default();
        let offer = book
            .issue("wss://r", MACHINE, offer().server_key, 1000)
            .unwrap();
        assert_eq!(book.expires_at(&offer.offer_id), Some(1000 + OFFER_TTL_MS));
        assert!(book.withdraw(&offer.offer_id));
        assert!(!book.withdraw(&offer.offer_id));
        assert_eq!(book.expires_at(&offer.offer_id), None);
        assert_eq!(book.take(&offer.offer_id, 1001), None);
    }

    #[test]
    fn an_offer_is_open_until_it_is_taken_or_ends() {
        let mut book = OfferBook::default();
        assert!(!book.has_open(0));
        let offer = book
            .issue("wss://r", MACHINE, offer().server_key, 1000)
            .unwrap();
        assert!(book.has_open(1000 + OFFER_TTL_MS - 1));
        assert!(!book.has_open(1000 + OFFER_TTL_MS));
        book.take(&offer.offer_id, 1001);
        assert!(!book.has_open(1001));
    }

    #[test]
    fn two_offers_have_different_ids_and_secrets() {
        let mut book = OfferBook::default();
        let a = book
            .issue("wss://r", MACHINE, offer().server_key, 0)
            .unwrap();
        let b = book
            .issue("wss://r", MACHINE, offer().server_key, 0)
            .unwrap();
        assert_ne!(a.offer_id, b.offer_id);
        assert_ne!(a.secret, b.secret);
    }
}
