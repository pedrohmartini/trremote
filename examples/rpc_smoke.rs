//! Teste rápido da RPC contra o servidor do `.env`:
//!   cargo run --example rpc_smoke
use trremote::{config::ConnectionConfig, rpc::*};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(ConnectionConfig::from_env());
    let session = client.session_get().await?;
    println!("Transmission {} (RPC v{})", session.version, session.rpc_version);
    println!("Pasta padrão: {}", session.download_dir);

    let stats = client.session_stats().await?;
    println!(
        "{} torrents ({} ativos) | ↓ {} B/s ↑ {} B/s",
        stats.torrent_count, stats.active_torrent_count, stats.download_speed, stats.upload_speed
    );

    let list = client.torrent_get(&Ids::All, LIST_FIELDS).await?;
    for t in list.torrents.iter().take(10) {
        println!("  [{:>3}] {:5.1}%  {:<22} {}", t.id, t.percent_done * 100.0, t.status.label(), t.name);
    }
    if let Some(t) = list.torrents.first() {
        let d = client.torrent_get(&Ids::List(vec![t.id]), DETAIL_FIELDS).await?;
        let d = &d.torrents[0];
        println!("Detalhes de #{}: {} arquivos, {} peers, {} trackers",
            t.id, d.files.len(), d.peers.len(), d.tracker_stats.len());
    }
    Ok(())
}
