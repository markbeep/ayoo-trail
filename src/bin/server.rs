//! `trail-calc-server`: serves the API and the static client.

use std::net::SocketAddr;
use std::path::PathBuf;
use tracing_subscriber::EnvFilter;
use trail_calc::server::{app, ServerConfig};

#[tokio::main]
async fn main() -> std::io::Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let addr: SocketAddr = std::env::var("BIND")
        .unwrap_or_else(|_| "0.0.0.0:8080".into())
        .parse()
        .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidInput, e))?;
    let static_dir = std::env::var_os("STATIC_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("web/dist"));

    let data = std::env::var_os("DATA_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("data"));
    let world = std::sync::Arc::new(trail_calc::world::World::open(&data)?);
    if world.countries.is_empty() {
        tracing::warn!(data = %data.display(), "no cells/ and countries found, running without routing");
    }

    let listener = tokio::net::TcpListener::bind(addr).await?;
    tracing::info!(%addr, static_dir = %static_dir.display(), "trail-calc-server listening");
    axum::serve(
        listener,
        app(ServerConfig {
            static_dir,
            world,
            windy_key: std::env::var("WINDY_API_KEY").ok(),
        }),
    )
    .with_graceful_shutdown(async {
        // Ctrl-C locally; SIGTERM is how Docker and Kubernetes stop the container.
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
            .expect("install SIGTERM handler");
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            _ = term.recv() => {}
        }
    })
    .await
}
