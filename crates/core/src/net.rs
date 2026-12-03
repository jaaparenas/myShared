//! Endpoint construction and ticket addresses (`docs/ARCHITECTURE.md` §3.11).

use iroh::endpoint::{presets, Builder, Endpoint, QuicTransportConfig};
use iroh::EndpointAddr;

use crate::error::{CoreError, ErrorCode};
use crate::limits::ALPN;
use crate::room::NetworkMode;

fn transport() -> QuicTransportConfig {
    QuicTransportConfig::builder()
        .max_concurrent_uni_streams(256u32.into())
        .build()
}

pub async fn bind(mode: &NetworkMode) -> Result<Endpoint, CoreError> {
    let ep = match mode {
        NetworkMode::Public => {
            let ep = Endpoint::builder(presets::N0)
                .alpns(vec![ALPN.to_vec()])
                .transport_config(transport())
                .bind()
                .await
                .map_err(|_| CoreError::Code(ErrorCode::ConnectFailed))?;
            // Wait (max 10 s) until we have a relay/direct address so the
            // ticket is useful; offline is not fatal (direct addrs still work).
            let _ = tokio::time::timeout(std::time::Duration::from_secs(10), ep.online()).await;
            ep
        }
        NetworkMode::Local { bind } => Builder::empty()
            .crypto_provider(iroh::tls::default_provider())
            .alpns(vec![ALPN.to_vec()])
            .transport_config(transport())
            .bind_addr(*bind)
            .map_err(|_| CoreError::Code(ErrorCode::Internal))?
            .bind()
            .await
            .map_err(|_| CoreError::Code(ErrorCode::Internal))?,
    };
    Ok(ep)
}

/// Address to put in the ticket. Local mode: endpoint id + the bound IPv4 socket.
pub fn ticket_addr(ep: &Endpoint, mode: &NetworkMode) -> EndpointAddr {
    match mode {
        NetworkMode::Public => ep.addr(),
        NetworkMode::Local { .. } => {
            let mut addr = EndpointAddr::new(ep.id());
            for s in ep.bound_sockets() {
                if s.is_ipv4() {
                    addr = addr.with_ip_addr(s);
                }
            }
            addr
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::SocketAddr;

    #[tokio::test]
    async fn local_bind_has_ipv4_addr() {
        let mode = NetworkMode::Local {
            bind: SocketAddr::from(([127, 0, 0, 1], 0)),
        };
        let ep = bind(&mode).await.expect("bind");
        let addr = ticket_addr(&ep, &mode);
        assert_eq!(addr.id, ep.id());
        assert!(!addr.addrs.is_empty(), "ticket address must have an addr");
        let ipv4 = addr.addrs.iter().filter(|a| a.is_ip()).count();
        assert_eq!(ipv4, 1);
        ep.close().await;
    }
}
