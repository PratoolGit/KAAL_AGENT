use std::net::SocketAddr;
use std::sync::Arc;

use kaal_api::{AppState, default_data_dir, router};
use tokio::net::TcpListener;
use tracing_subscriber::EnvFilter;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let data_dir = default_data_dir();
    let token = std::env::var("KAAL_TOKEN").unwrap_or_else(|_| uuid::Uuid::new_v4().to_string());
    let port: u16 = std::env::var("KAAL_PORT")
        .ok()
        .and_then(|p| p.parse().ok())
        .unwrap_or(12_345);
    let state = AppState::bootstrap(data_dir.clone(), token.clone()).await?;
    let app = router(Arc::clone(&state));
    // Loopback by default. `KAAL_BIND` exists only for development containers
    // and preview proxies; the session token is still required on every route.
    let host: std::net::IpAddr = std::env::var("KAAL_BIND")
        .ok()
        .and_then(|value| value.parse().ok())
        .unwrap_or(std::net::IpAddr::V4(std::net::Ipv4Addr::LOCALHOST));
    let address = SocketAddr::from((host, port));
    let listener = TcpListener::bind(address).await?;
    // The desktop shell reads this line to discover the port and token.
    println!(
        "{}",
        serde_json::json!({
            "event": "listening",
            "url": format!("http://{address}"),
            "token": token,
            "dataDir": data_dir.display().to_string(),
        })
    );
    axum::serve(listener, app).await?;
    Ok(())
}
