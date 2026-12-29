// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Reads the running world from a Foundry server, the way its own web client does.
use anyhow::{bail, ensure, Context, Result};
use futures_util::{SinkExt, StreamExt};
use cognicon_core::foundry::WorldData;
use reqwest::{redirect::Policy, Client, Url};
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::time::Duration;
use tokio_tungstenite::tungstenite::{client::IntoClientRequest, protocol::WebSocketConfig, Message};

const MAX_WORLD: usize = 512 * 1024 * 1024;

pub struct Live {
    http: Client,
    base: Url,
    cookie: String,
}

impl Live {
    pub async fn login(address: &str, user: &str, password: &str) -> Result<Self> {
        let mut base = Url::parse(address.trim()).context("that is not a valid address")?;
        ensure!(matches!(base.scheme(), "http" | "https"), "the address must start with http:// or https://");
        if !base.path().ends_with('/') {
            base.set_path(&format!("{}/", base.path()));
        }
        let http = Client::builder().redirect(Policy::none()).timeout(Duration::from_secs(60)).build()?;
        let page = http.get(base.join("join")?).send().await.context("could not reach the Foundry server")?;
        let cookie = page
            .headers()
            .get_all("set-cookie")
            .iter()
            .filter_map(|v| v.to_str().ok()?.split(';').next())
            .find(|c| c.starts_with("session="))
            .context("this does not look like a Foundry server with a running world")?
            .to_owned();
        let live = Self { http, base, cookie };
        let join = live.request("getJoinData").await?;
        let id = join["users"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|u| u["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(user.trim())))
            .and_then(|u| u["_id"].as_str())
            .context("Foundry has no user with that name")?;
        let answer = live
            .http
            .post(live.base.join("join")?)
            .header("cookie", &live.cookie)
            .json(&json!({ "action": "join", "userid": id, "password": password }))
            .send()
            .await?;
        ensure!(answer.status().is_success(), "Foundry refused that password");
        Ok(live)
    }

    /// One Socket.IO request with an acknowledgement, over a plain WebSocket.
    async fn request(&self, event: &str) -> Result<Value> {
        let mut url = self.base.join("socket.io/")?;
        let scheme = if self.base.scheme() == "https" { "wss" } else { "ws" };
        url.set_scheme(scheme).ok().context("invalid address")?;
        let session = self.cookie.trim_start_matches("session=");
        url.query_pairs_mut().append_pair("session", session).append_pair("EIO", "4").append_pair("transport", "websocket");
        let mut request = url.as_str().into_client_request()?;
        request.headers_mut().insert("cookie", self.cookie.parse()?);
        let config = WebSocketConfig::default().max_message_size(Some(MAX_WORLD)).max_frame_size(Some(MAX_WORLD));
        let work = async {
            let (mut socket, _) = tokio_tungstenite::connect_async_with_config(request, Some(config), false)
                .await
                .context("could not open the Foundry data connection")?;
            while let Some(message) = socket.next().await {
                let Message::Text(text) = message? else { continue };
                let text = text.as_str();
                if text.starts_with('0') {
                    socket.send(Message::text("40")).await?;
                } else if text == "2" {
                    socket.send(Message::text("3")).await?;
                } else if text.starts_with("42[\"session\"") {
                    socket.send(Message::text(format!("420{}", json!([event])))).await?;
                } else if let Some(body) = text.strip_prefix("430") {
                    let mut answer: Vec<Value> = serde_json::from_str(body)?;
                    socket.close(None).await.ok();
                    ensure!(!answer.is_empty(), "Foundry sent an empty answer");
                    return Ok(answer.swap_remove(0));
                } else if text.starts_with("44") {
                    bail!("Foundry refused the data connection");
                }
            }
            bail!("Foundry closed the connection early")
        };
        tokio::time::timeout(Duration::from_secs(120), work).await.context("Foundry took too long to answer")?
    }

    pub async fn world(&self) -> Result<WorldData> {
        let world = self.request("world").await?;
        let list = |key: &str| world[key].as_array().cloned();
        let actors = list("actors").context("Foundry did not send a world, check that one is running")?;
        Ok(WorldData::from_documents(&list("folders").unwrap_or_default(), &actors, &list("items").unwrap_or_default()))
    }

    /// Downloads each distinct picture once. Pictures on other servers are skipped.
    pub async fn images(&self, paths: HashSet<String>, max: usize) -> HashMap<String, Vec<u8>> {
        futures_util::stream::iter(paths)
            .map(|path| async move {
                let url = self.base.join(path.trim_start_matches('/')).ok()?;
                if url.origin() != self.base.origin() {
                    return None;
                }
                let mut answer = self.http.get(url).header("cookie", &self.cookie).send().await.ok()?;
                if !answer.status().is_success() {
                    return None;
                }
                let mut bytes = Vec::new();
                while let Some(chunk) = answer.chunk().await.ok()? {
                    bytes.extend_from_slice(&chunk);
                    if bytes.len() > max {
                        return None;
                    }
                }
                Some((path, bytes))
            })
            .buffer_unordered(8)
            .filter_map(|r| async { r })
            .collect()
            .await
    }
}
