//! myShared core: encrypted, resumable P2P file transfer over iroh/QUIC.

pub mod bitmap;
pub mod chunk;
pub mod fsio;
pub mod index;
pub mod manifest;
pub mod net;
pub mod progress;
pub mod receiver;
pub mod room;
pub mod sender;
pub(crate) mod serdebytes;
pub mod state;
pub mod ticket;
pub mod wire;

pub use manifest::Manifest;
pub use progress::{Phase, Progress, TransferEvent};
pub use receiver::{fetch, fetch_on, RecvOptions, RecvStats};
pub use sender::{SendOptions, Sender};
pub use ticket::Ticket;
