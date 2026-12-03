//! Room ticket: the invite code (`docs/PROTOCOL.md` §8).

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use iroh::EndpointAddr;
use serde::{Deserialize, Serialize};

use crate::error::{CoreError, ErrorCode};
use crate::limits::{PROTOCOL_VERSION, TICKET_PREFIX};

/// Decoded CBOR payload limit (bytes).
const MAX_TICKET_DECODED: usize = 4096;
/// Base64 limit corresponding to `MAX_TICKET_DECODED` (checked before decoding).
const MAX_TICKET_ENCODED: usize = MAX_TICKET_DECODED / 3 * 4 + 8;
const V1_PREFIX: &str = "myshared:v1:";

#[derive(Serialize, Deserialize, Clone)]
pub struct TicketData {
    pub v: u16,
    pub addr: EndpointAddr,
    #[serde(with = "crate::serdebytes::h32")]
    pub secret: [u8; 32],
}

#[derive(Clone)]
pub struct Ticket {
    data: TicketData,
}

impl Ticket {
    pub fn new(addr: EndpointAddr, secret: [u8; 32]) -> Self {
        Self {
            data: TicketData {
                v: PROTOCOL_VERSION,
                addr,
                secret,
            },
        }
    }

    pub fn encode(&self) -> String {
        let mut b = Vec::new();
        match ciborium::ser::into_writer(&self.data, &mut b) {
            Ok(()) => format!("{TICKET_PREFIX}{}", URL_SAFE_NO_PAD.encode(b)),
            Err(err) => {
                tracing::error!(error = %err, "ticket encode failed");
                String::new()
            }
        }
    }

    pub fn decode(s: &str) -> Result<Ticket, CoreError> {
        // Users paste tickets from chat apps: drop every ASCII whitespace.
        let cleaned: String = s.chars().filter(|c| !c.is_ascii_whitespace()).collect();
        if cleaned.starts_with(V1_PREFIX) {
            return Err(ErrorCode::UnsupportedVersion.into());
        }
        let body = cleaned
            .strip_prefix(TICKET_PREFIX)
            .ok_or(CoreError::Code(ErrorCode::BadTicket))?;
        if body.len() > MAX_TICKET_ENCODED {
            return Err(ErrorCode::BadTicket.into());
        }
        let raw = URL_SAFE_NO_PAD
            .decode(body)
            .map_err(|_| CoreError::Code(ErrorCode::BadTicket))?;
        if raw.len() > MAX_TICKET_DECODED {
            return Err(ErrorCode::BadTicket.into());
        }
        let data: TicketData = ciborium::de::from_reader(raw.as_slice())
            .map_err(|_| CoreError::Code(ErrorCode::BadTicket))?;
        if data.v != PROTOCOL_VERSION {
            return Err(ErrorCode::UnsupportedVersion.into());
        }
        Ok(Ticket { data })
    }

    pub fn addr(&self) -> &EndpointAddr {
        &self.data.addr
    }

    pub fn secret(&self) -> [u8; 32] {
        self.data.secret
    }
}

impl std::fmt::Debug for Ticket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Ticket")
            .field("v", &self.data.v)
            .field("addr", &self.data.addr)
            .field("secret", &"<redacted>")
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Ticket {
        let addr = EndpointAddr::new(iroh::SecretKey::generate().public());
        Ticket::new(addr, [7u8; 32])
    }

    #[test]
    fn roundtrip() {
        let t = sample();
        let enc = t.encode();
        assert!(enc.starts_with(TICKET_PREFIX));
        let back = Ticket::decode(&enc).expect("decode");
        assert_eq!(back.secret(), t.secret());
        assert_eq!(back.addr().id, t.addr().id);
    }

    #[test]
    fn decode_strips_whitespace() {
        let enc = sample().encode();
        let (a, b) = enc.split_at(20);
        let messy = format!("  {a}\n\t{b}  \r\n");
        assert!(Ticket::decode(&messy).is_ok());
    }

    #[test]
    fn decode_rejects_garbage() {
        for bad in [
            "hello",
            "myshared:v2:",
            "myshared:v2:!!!!",
            "myshared:v2:AAAA",
            "myshared:v3:AAAA",
        ] {
            let err = Ticket::decode(bad).expect_err("must fail");
            assert_eq!(err.code(), ErrorCode::BadTicket, "input {bad}");
        }
    }

    #[test]
    fn decode_rejects_v1_prefix() {
        let err = Ticket::decode("myshared:v1:AAAAAAAA").expect_err("must fail");
        assert_eq!(err.code(), ErrorCode::UnsupportedVersion);
    }

    #[test]
    fn debug_redacts_secret() {
        let s = format!("{:?}", sample());
        assert!(s.contains("<redacted>"));
        assert!(!s.contains("7, 7, 7"));
    }
}
