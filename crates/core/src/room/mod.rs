//! Public room API: configuration, events and the `Room` handle.
//!
//! Most of this module is filled in from T20 on.

#[allow(dead_code)] // used by the hub from T21 on
pub(crate) mod bucket;

use std::net::SocketAddr;

/// How the endpoint binds (`docs/ARCHITECTURE.md` §3.3).
#[derive(Clone, Debug)]
pub enum NetworkMode {
    /// Real internet: n0 relays + discovery (default for the app and CLI).
    Public,
    /// No relays, no discovery, bind to this address (tests, LAN debugging).
    /// Use "127.0.0.1:0" in tests.
    Local { bind: SocketAddr },
}
