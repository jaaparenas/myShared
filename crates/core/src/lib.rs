//! myShared core: rooms, chat and file transfer over iroh/QUIC.

pub mod error;
pub mod files;
pub mod fsio;
pub mod index;
pub mod limits;
pub mod merkle;
pub mod proto;
#[allow(dead_code)] // used again from T12 on
pub(crate) mod serdebytes;
pub mod ticket;
pub mod util;

pub use error::{CoreError, ErrorCode, ProtoError};
pub use proto::messages::*;
pub use ticket::Ticket;
