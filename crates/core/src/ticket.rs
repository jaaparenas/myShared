//! Share ticket: the capability string handed to the receiver.

use anyhow::{bail, Context, Result};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use iroh::EndpointAddr;
use serde::{Deserialize, Serialize};

use crate::chunk::Hash;
use crate::serdebytes as sb;

pub const PREFIX: &str = "myshared:v1:";

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct Ticket {
    pub v: u8,
    pub ep: EndpointAddr,
    #[serde(with = "sb::h16")]
    pub sid: [u8; 16],
    #[serde(with = "sb::h32")]
    pub mh: Hash,
}

impl Ticket {
    pub fn new(ep: EndpointAddr, sid: [u8; 16], mh: Hash) -> Self {
        Self { v: 1, ep, sid, mh }
    }

    pub fn encode(&self) -> Result<String> {
        let mut b = Vec::new();
        ciborium::ser::into_writer(self, &mut b)?;
        Ok(format!("{PREFIX}{}", URL_SAFE_NO_PAD.encode(b)))
    }

    pub fn decode(s: &str) -> Result<Self> {
        let body = s.trim();
        let body = body
            .strip_prefix(PREFIX)
            .with_context(|| format!("ticket must start with {PREFIX}"))?;
        let raw = URL_SAFE_NO_PAD
            .decode(body.trim())
            .context("ticket is not valid base64url")?;
        let t: Ticket = ciborium::de::from_reader(raw.as_slice()).context("malformed ticket")?;
        if t.v != 1 {
            bail!("unsupported ticket version {}", t.v);
        }
        Ok(t)
    }
}
