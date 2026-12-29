// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Runs the desktop mode in a normal browser, for UI work.
use cognicon_server::{app, App, Mode};
use std::net::SocketAddr;

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).expect("usage: local <data folder>");
    let state = App::open(dir.as_ref(), Mode::Local { token: "dev".into() })?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:8765").await?;
    println!("http://127.0.0.1:8765/unlock/dev");
    axum::serve(listener, app(state).into_make_service_with_connect_info::<SocketAddr>()).await?;
    Ok(())
}
