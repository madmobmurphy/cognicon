// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
use anyhow::{Context, Result};
use axum_server::tls_rustls::RustlsConfig;
use cognicon_server::{app, tls, App, Mode};
use std::env;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

#[tokio::main]
async fn main() -> Result<()> {
    let data = PathBuf::from(env::var("DATA_DIR").unwrap_or_else(|_| "data".into()));
    let address: SocketAddr =
        env::var("LISTEN").unwrap_or_else(|_| "0.0.0.0:8443".into()).parse().context("LISTEN must look like 0.0.0.0:8443")?;
    let foundry = env::var_os("FOUNDRY_DATA").map(PathBuf::from);
    let state = App::open(&data, Mode::Hosted { foundry, foundry_url: env::var("FOUNDRY_URL").ok() })?;
    let (cert, key) = match (env::var_os("TLS_CERT"), env::var_os("TLS_KEY")) {
        (Some(cert), Some(key)) => (cert.into(), key.into()),
        _ => {
            let names = env::var("HOSTNAMES").unwrap_or_else(|_| "localhost".into());
            tls::self_signed(&data, &names.split(',').map(|s| s.trim().to_owned()).collect::<Vec<_>>())?
        }
    };
    let allow_classical = env::var("ALLOW_CLASSICAL_TLS").is_ok_and(|v| v == "1");
    let config = RustlsConfig::from_config(Arc::new(tls::server_config(&cert, &key, allow_classical)?));
    if let Some(code) = state.setup_code() {
        println!("First start. Create the GM account with this setup code: {code}");
    }
    println!("Listening on https://{address}");
    let handle = axum_server::Handle::new();
    tokio::spawn(stop_on_signal(handle.clone()));
    axum_server::bind_rustls(address, config)
        .handle(handle)
        .serve(app(state).into_make_service_with_connect_info::<SocketAddr>())
        .await?;
    Ok(())
}

/// As the first process in a container, nothing else handles the stop signal for us.
async fn stop_on_signal(handle: axum_server::Handle<SocketAddr>) {
    #[cfg(unix)]
    {
        let mut term = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).expect("signal handler");
        tokio::select! { _ = term.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
    }
    #[cfg(not(unix))]
    tokio::signal::ctrl_c().await.ok();
    handle.graceful_shutdown(Some(std::time::Duration::from_secs(5)));
}
