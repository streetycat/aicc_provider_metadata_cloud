use crate::config::AppConfig;
use anyhow::{Context, Result};
use buckyos_http_server::Runner;
use jsonwebtoken::EncodingKey;
use named_store::NamedDataMgr;
use ndn_toolkit::{NdnDirServer, NdnDirServerConfig, NdnDirServerMode};
use std::collections::HashMap;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::Arc;
use std::time::Duration;

pub async fn build(config: &AppConfig) -> Result<NdnDirServer> {
    config.validate_runtime()?;
    let store = NamedDataMgr::get_store_mgr(&config.store_layout_path, &HashMap::new())
        .await
        .map_err(|err| anyhow::anyhow!(err.to_string()))?;
    let key_bytes = std::fs::read(&config.signing_key_path)?;
    let key =
        EncodingKey::from_ed_pem(&key_bytes).context("parse PathObject Ed25519 signing key")?;
    let ndn_config = NdnDirServerConfig::new(
        &config.publish_dir,
        Arc::new(store),
        NdnDirServerMode::LocalLink,
    )
    .host(config.host.clone())
    .signing_key(key, Some(config.signing_kid.clone()))
    .scan_interval(Duration::from_secs(config.ndn_scan_interval_secs));
    Ok(NdnDirServer::new(ndn_config))
}

pub async fn objectify(config: &AppConfig) -> Result<usize> {
    let server = build(config).await?;
    server
        .scan_and_objectify()
        .await
        .map_err(|err| anyhow::anyhow!(err.to_string()))
}

pub async fn serve(config: &AppConfig) -> Result<()> {
    let server = Arc::new(build(config).await?);
    server
        .scan_and_objectify()
        .await
        .map_err(|err| anyhow::anyhow!(err.to_string()))?;
    let _scanner = server.spawn_scanner();
    let runner = Runner::with_addr(SocketAddr::V4(SocketAddrV4::new(
        Ipv4Addr::LOCALHOST,
        config.listen_port,
    )));
    runner
        .add_http_server("/".to_string(), server)
        .map_err(|err| anyhow::anyhow!(err.to_string()))?;
    log::info!(
        "NDN metadata server listening on local port {} for {}",
        config.listen_port,
        config.host
    );
    runner
        .run()
        .await
        .map_err(|err| anyhow::anyhow!(err.to_string()))
}
