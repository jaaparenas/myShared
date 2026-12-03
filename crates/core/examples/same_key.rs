//! Demuestra por qué "misma clave = misma sala" no funciona.
//!
//! Dos endpoints con el MISMO SecretKey tienen el MISMO EndpointId. Son la
//! misma identidad de red: el relay no puede distinguirlos y cualquier tercero
//! con el mismo código es indistinguible del par legítimo.
//!
//! Ejecutar: cargo run -p myshared-core --example same_key

use std::net::SocketAddr;
use std::time::Duration;

use anyhow::Result;
use iroh::endpoint::Builder;
use iroh::{EndpointAddr, SecretKey};

fn free_port() -> u16 {
    let s = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
    s.local_addr().unwrap().port()
}

fn builder(sk: &SecretKey, port: u16) -> Builder {
    Builder::empty()
        .crypto_provider(iroh::tls::default_provider())
        .secret_key(sk.clone())
        .alpns(vec![b"demo".to_vec()])
        .bind_addr(SocketAddr::from(([127, 0, 0, 1], port)))
        .unwrap()
}

#[tokio::main]
async fn main() -> Result<()> {
    let sk = SecretKey::generate();

    let a = builder(&sk, free_port()).bind().await?;
    let b = builder(&sk, free_port()).bind().await?;

    let id_a = a.addr().id;
    let id_b = b.addr().id;
    println!("A id = {id_a}");
    println!("B id = {id_b}");
    println!("mismo EndpointId? {}", id_a == id_b);
    println!();

    // A intenta conectar con "la sala", que es su propia identidad.
    let port_b = free_port();
    let b = builder(&sk, port_b).bind().await?;
    let target =
        EndpointAddr::new(sk.public()).with_ip_addr(SocketAddr::from(([127, 0, 0, 1], port_b)));

    match tokio::time::timeout(Duration::from_secs(5), a.connect(target, b"demo")).await {
        Ok(Ok(_)) => println!("RESULTADO: conecta. Pero A no puede saber si habla con B o consigo mismo, y un tercero con el mismo código es indistinguible."),
        Ok(Err(e)) => println!("RESULTADO: iroh rechaza la conexión: {e}"),
        Err(_) => println!("RESULTADO: timeout"),
    }

    a.close().await;
    b.close().await;
    Ok(())
}
