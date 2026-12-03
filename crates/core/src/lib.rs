//! myShared core: rooms, chat and file transfer over iroh/QUIC.

pub mod fsio;
pub mod index;
pub mod merkle;
#[allow(dead_code)] // used again from T12 on
pub(crate) mod serdebytes;
