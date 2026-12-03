//! Small serde helpers so 16/32-byte arrays travel as CBOR byte strings
//! instead of arrays of 32 integers.

use serde::{de, Deserializer, Serializer};

pub fn ser_bytes<S: Serializer>(v: &[u8], s: S) -> Result<S::Ok, S::Error> {
    serde_bytes::serialize(&v, s)
}

pub fn de_bytes<'de, const N: usize, D: Deserializer<'de>>(d: D) -> Result<[u8; N], D::Error> {
    let b: serde_bytes::ByteBuf = serde_bytes::deserialize(d)?;
    let v = b.into_vec();
    if v.len() != N {
        return Err(de::Error::custom(format!(
            "expected {N} bytes, got {}",
            v.len()
        )));
    }
    Ok(v.try_into().unwrap())
}

pub mod h16 {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[u8; 16], s: S) -> Result<S::Ok, S::Error> {
        ser_bytes(&v[..], s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 16], D::Error> {
        de_bytes::<16, D>(d)
    }
}

pub mod h32 {
    use super::*;
    pub fn serialize<S: Serializer>(v: &[u8; 32], s: S) -> Result<S::Ok, S::Error> {
        ser_bytes(&v[..], s)
    }
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[u8; 32], D::Error> {
        de_bytes::<32, D>(d)
    }
}
