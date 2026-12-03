//! Endpoint construction helpers.

use std::net::SocketAddr;

use std::time::Duration;

use anyhow::Result;
use iroh::endpoint::{presets, Endpoint};
use iroh::EndpointAddr;

use crate::wire::ALPN;

/// Public-network endpoint using the n0 defaults (relays + discovery).
pub async fn bind_default() -> Result<Endpoint> {
    let ep = Endpoint::builder(presets::N0)
        .alpns(vec![ALPN.to_vec()])
        .bind()
        .await?;
    // Do not block forever when the machine is offline: direct addresses in the
    // ticket still work if the peer can be reached.
    let _ = tokio::time::timeout(Duration::from_secs(10), ep.online()).await;
    Ok(ep)
}

/// Local-only endpoint for tests: no relay, no address lookup.
pub async fn bind_local(addr: SocketAddr) -> Result<Endpoint> {
    let ep = iroh::endpoint::Builder::empty()
        .crypto_provider(iroh::tls::default_provider())
        .alpns(vec![ALPN.to_vec()])
        .bind_addr(addr)?
        .bind()
        .await?;
    Ok(ep)
}

pub fn address_of(ep: &Endpoint, bind: Option<SocketAddr>) -> EndpointAddr {
    match bind {
        // When we bound a specific socket we know exactly how to reach it.
        Some(a) => EndpointAddr::new(ep.addr().id).with_ip_addr(a),
        None => ep.addr(),
    }
}
