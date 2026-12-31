// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
use axum::{body::Body, extract::ConnectInfo, http::{header, Request, StatusCode}, Router};
use cognicon_server::{app, auth, tls, App, Mode};
use serde_json::{json, Value};
use std::net::SocketAddr;
use tower::ServiceExt;

struct Client { router: Router, cookie: Option<String>, ip: [u8; 4] }
struct Reply { status: StatusCode, headers: axum::http::HeaderMap, body: Vec<u8> }
impl Reply {
    fn json(&self) -> Value { serde_json::from_slice(&self.body).unwrap_or(Value::Null) }
    fn text(&self) -> String { String::from_utf8_lossy(&self.body).into_owned() }
}

impl Client {
    fn new(router: &Router) -> Self { Client { router: router.clone(), cookie: None, ip: [10, 0, 0, 1] } }
    async fn send(&mut self, method: &str, path: &str, body: Option<Value>, extra: &[(&str, &str)]) -> Reply {
        let mut r = Request::builder().method(method).uri(path);
        if let Some(c) = &self.cookie { r = r.header(header::COOKIE, c); }
        for (k, v) in extra { r = r.header(*k, *v); }
        let body = match body {
            Some(b) => { r = r.header(header::CONTENT_TYPE, "application/json"); Body::from(b.to_string()) }
            None => Body::empty(),
        };
        let mut req = r.body(body).unwrap();
        req.extensions_mut().insert(ConnectInfo(SocketAddr::from((self.ip, 5000))));
        let res = self.router.clone().oneshot(req).await.unwrap();
        if let Some(c) = res.headers().get(header::SET_COOKIE) {
            self.cookie = Some(c.to_str().unwrap().split(';').next().unwrap().to_owned());
        }
        let (parts, body) = res.into_parts();
        Reply { status: parts.status, headers: parts.headers, body: axum::body::to_bytes(body, 1 << 24).await.unwrap().to_vec() }
    }
    async fn upload(&mut self, method: &str, path: &str, bytes: &[u8]) -> Reply {
        let r = Request::builder().method(method).uri(path).header("x-relations", "1").header(header::COOKIE, self.cookie.as_ref().unwrap());
        let res = self.router.clone().oneshot(r.body(Body::from(bytes.to_vec())).unwrap()).await.unwrap();
        let (parts, body) = res.into_parts();
        Reply { status: parts.status, headers: parts.headers, body: axum::body::to_bytes(body, 1 << 24).await.unwrap().to_vec() }
    }
    async fn get(&mut self, path: &str) -> Reply { self.send("GET", path, None, &[]).await }
    async fn post(&mut self, path: &str, body: Value) -> Reply {
        self.send("POST", path, Some(body), &[("x-relations", "1")]).await
    }
}

const PW: &str = "correct horse battery";
const TEMPORARY: &str = "from the gm 1234";

fn hosted() -> (tempfile::TempDir, App, Router) {
    let dir = tempfile::tempdir().unwrap();
    let state = App::open(dir.path(), Mode::Hosted { foundry: None, foundry_url: None }).unwrap();
    let router = app(state.clone());
    (dir, state, router)
}

async fn gm(state: &App, router: &Router) -> Client {
    gm_with_code(state, router).await.0
}

async fn gm_with_code(state: &App, router: &Router) -> (Client, String) {
    let mut c = Client::new(router);
    let code = state.setup_code().unwrap();
    let r = c.post("/api/setup", json!({"code": code, "name": "Gm", "password": PW})).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let secret = c.post("/api/2fa/enroll", json!({})).await.json()["secret"].as_str().unwrap().to_owned();
    let code = auth::code_now(&secret).unwrap();
    let r = c.post("/api/2fa/confirm", json!({"code": code})).await;
    assert_eq!(r.status, 200, "{}", r.text());
    (c, code)
}

async fn player(gm: &mut Client, router: &Router) -> Client {
    assert_eq!(gm.post("/api/users", json!({"name": "Pia", "password": TEMPORARY})).await.status, 200);
    let mut p = Client::new(router);
    assert_eq!(p.post("/api/login", json!({"name": "Pia", "password": TEMPORARY})).await.status, 200);
    assert_eq!(p.post("/api/password", json!({"password": PW})).await.status, 200);
    p
}

async fn id_of(gm: &mut Client, name: &str) -> i64 {
    gm.get("/api/users").await.json().as_array().unwrap().iter().find(|u| u["name"] == name).unwrap()["id"].as_i64().unwrap()
}

async fn log_in(router: &Router, name: &str, password: &str) -> (Client, u16) {
    let mut c = Client::new(router);
    let status = c.post("/api/login", json!({"name": name, "password": password})).await.status.as_u16();
    (c, status)
}

#[tokio::test]
async fn a_password_from_the_gm_must_be_replaced_first() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    g.post("/api/users", json!({"name": "Pia", "password": TEMPORARY})).await;
    let (mut p, status) = log_in(&router, "Pia", TEMPORARY).await;
    assert_eq!(status, 200);
    assert_eq!(p.get("/api/state").await.json()["user"]["must_change"], true);
    assert_eq!(p.get("/api/campaigns").await.status, 403);
    assert_eq!(p.post("/api/2fa/enroll", json!({})).await.status, 403);
    assert_eq!(p.post("/api/password", json!({"password": TEMPORARY})).await.status, 400, "the same password again");
    assert_eq!(p.post("/api/password", json!({"password": "short"})).await.status, 400);
    assert_eq!(p.post("/api/password", json!({"password": PW})).await.status, 200);
    assert_eq!(p.get("/api/campaigns").await.status, 200);
    assert_eq!(log_in(&router, "Pia", TEMPORARY).await.1, 401);
    assert_eq!(log_in(&router, "Pia", PW).await.1, 200);
}

#[tokio::test]
async fn changing_a_password_needs_the_current_one_and_ends_other_sessions() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let mut p = player(&mut g, &router).await;
    let (mut other, _) = log_in(&router, "Pia", PW).await;
    let new = "another good password";
    assert_eq!(p.post("/api/password", json!({"password": new})).await.status, 400);
    assert_eq!(p.post("/api/password", json!({"current": "wrong", "password": new})).await.status, 400);
    assert_eq!(other.get("/api/campaigns").await.status, 200);
    assert_eq!(p.post("/api/password", json!({"current": PW, "password": new})).await.status, 200);
    assert_eq!((p.get("/api/campaigns").await.status.as_u16(), other.get("/api/campaigns").await.status.as_u16()), (200, 401));
    assert_eq!(log_in(&router, "Pia", new).await.1, 200);
    // Guessing the current password is limited like the login.
    for _ in 0..8 {
        p.post("/api/password", json!({"current": "wrong", "password": PW})).await;
    }
    assert_eq!(p.post("/api/password", json!({"current": new, "password": PW})).await.status, 429);
    assert_eq!(Client::new(&router).post("/api/password", json!({"password": PW})).await.status, 401);
}

#[tokio::test]
async fn the_gm_resets_player_passwords() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let mut p = player(&mut g, &router).await;
    let own = [("x-relations", "1")];
    let (pia, boss) = (format!("/api/users/{}/password", id_of(&mut g, "Pia").await), format!("/api/users/{}/password", id_of(&mut g, "Gm").await));
    let body = || Some(json!({"password": "a new temporary one"}));
    assert_eq!(p.send("PUT", &pia, body(), &own).await.status, 403, "players cannot reset");
    assert_eq!(g.send("PUT", &boss, body(), &own).await.status, 400, "not the GM account");
    assert_eq!(g.send("PUT", &pia, Some(json!({"password": "short"})), &own).await.status, 400);
    assert_eq!(g.send("PUT", &pia, body(), &own).await.status, 200);
    assert_eq!(p.get("/api/campaigns").await.status, 401, "logged out");
    assert_eq!(log_in(&router, "Pia", PW).await.1, 401);
    let (mut p, status) = log_in(&router, "Pia", "a new temporary one").await;
    assert_eq!((status, p.get("/api/campaigns").await.status.as_u16()), (200, 403));
}

#[tokio::test]
async fn players_can_use_two_factor_login_and_the_gm_can_remove_it() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let mut p = player(&mut g, &router).await;
    let own = [("x-relations", "1")];
    let switch_on = async |p: &mut Client| {
        let secret = p.post("/api/2fa/enroll", json!({})).await.json()["secret"].as_str().unwrap().to_owned();
        assert_eq!(p.post("/api/2fa/confirm", json!({"code": "000"})).await.status, 400);
        p.post("/api/2fa/confirm", json!({"code": auth::code_now(&secret).unwrap()})).await.status.as_u16()
    };
    assert_eq!(switch_on(&mut p).await, 200);
    let mut c = Client::new(&router);
    let r = c.post("/api/login", json!({"name": "Pia", "password": PW})).await;
    assert_eq!((r.status.as_u16(), r.json()["need_code"].clone()), (401, json!(true)));
    assert_eq!(p.post("/api/2fa/disable", json!({"password": "wrong"})).await.status, 400);
    assert_eq!(p.post("/api/2fa/disable", json!({"password": PW})).await.status, 200);
    assert_eq!(log_in(&router, "Pia", PW).await.1, 200);
    assert_eq!(g.post("/api/2fa/disable", json!({"password": PW})).await.status, 403, "the GM must keep it");
    // A lost phone: the GM switches it off.
    let path = format!("/api/users/{}/2fa", id_of(&mut g, "Pia").await);
    let boss = format!("/api/users/{}/2fa", id_of(&mut g, "Gm").await);
    p.post("/api/2fa/enroll", json!({})).await;
    assert_eq!(p.send("DELETE", &path, None, &own).await.status, 403);
    assert_eq!(g.send("DELETE", &boss, None, &own).await.status, 400);
    assert_eq!(g.send("DELETE", &path, None, &own).await.status, 200);
    assert_eq!(p.post("/api/2fa/confirm", json!({"code": "123456"})).await.status, 400);
}

#[tokio::test]
async fn passwords_are_only_stored_as_argon2id_hashes() {
    let (d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    player(&mut g, &router).await;
    let mut files = 0;
    for f in std::fs::read_dir(d.path()).unwrap().map(|f| f.unwrap().path()).filter(|f| f.is_file()) {
        let bytes = std::fs::read(&f).unwrap();
        for secret in [PW, TEMPORARY] {
            assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "{} holds a password", f.display());
        }
        files += 1;
    }
    assert!(files >= 2);
    let db = rusqlite::Connection::open(d.path().join("accounts.sqlite")).unwrap();
    let hashes: Vec<String> = db.prepare("SELECT hash FROM users").unwrap().query_map([], |r| r.get(0)).unwrap().map(|h| h.unwrap()).collect();
    assert_eq!(hashes.len(), 2);
    assert!(hashes.iter().all(|h| h.starts_with("$argon2id$v=19$m=65536,t=3,p=1$")) && hashes[0] != hashes[1]);
}

#[tokio::test]
async fn accounts_from_0_8_keep_working() {
    let d = tempfile::tempdir().unwrap();
    let hosted = || App::open(d.path(), Mode::Hosted { foundry: None, foundry_url: None }).unwrap();
    {
        let s = hosted();
        let mut g = gm(&s, &app(s.clone())).await;
        player(&mut g, &app(s.clone())).await;
    }
    let old = rusqlite::Connection::open(d.path().join("accounts.sqlite")).unwrap();
    old.execute_batch("ALTER TABLE users DROP COLUMN must_change").unwrap();
    drop(old);
    let s = hosted();
    assert!(s.setup_code().is_none());
    let (mut p, status) = log_in(&app(s.clone()), "Pia", PW).await;
    assert_eq!((status, p.get("/api/campaigns").await.status.as_u16()), (200, 200));
}

#[tokio::test]
async fn everything_needs_a_login() {
    let (_d, _s, router) = hosted();
    let mut c = Client::new(&router);
    for p in ["/api/campaigns", "/api/campaigns/1/graph", "/api/users", "/api/campaigns/1/entities/1/image", "/api/foundry/worlds"] {
        assert_eq!(c.get(p).await.status, 401, "{p}");
    }
}

#[tokio::test]
async fn setup_needs_the_code_and_works_once() {
    let (_d, s, router) = hosted();
    let mut c = Client::new(&router);
    assert_eq!(c.post("/api/setup", json!({"code": "wrong", "name": "X", "password": PW})).await.status, 403);
    gm(&s, &router).await;
    assert!(s.setup_code().is_none());
    assert_eq!(c.post("/api/setup", json!({"code": "", "name": "X", "password": PW})).await.status, 403);
}

#[tokio::test]
async fn gm_is_powerless_until_two_factor_is_on() {
    let (_d, s, router) = hosted();
    let mut c = Client::new(&router);
    c.post("/api/setup", json!({"code": s.setup_code().unwrap(), "name": "Gm", "password": PW})).await;
    assert_eq!(c.post("/api/campaigns", json!({"name": "E"})).await.status, 403);
}

#[tokio::test]
async fn gm_login_needs_a_fresh_code() {
    let (_d, s, router) = hosted();
    let (_, used) = gm_with_code(&s, &router).await;
    let mut c = Client::new(&router);
    let r = c.post("/api/login", json!({"name": "gm", "password": PW})).await;
    assert_eq!((r.status.as_u16(), r.json()["need_code"].clone()), (401, json!(true)));
    // The code used for enrolment must not be replayable.
    assert_eq!(c.post("/api/login", json!({"name": "gm", "password": PW, "code": used})).await.status, 401);
    // Once the clock moves on, the next code works, and the used one still does not.
    let secret = s.auth.totp_secret_for_test("Gm");
    let mut fresh = auth::code_now(&secret).unwrap();
    while fresh == used {
        tokio::time::sleep(std::time::Duration::from_millis(500)).await;
        fresh = auth::code_now(&secret).unwrap();
    }
    assert_eq!(c.post("/api/login", json!({"name": "gm", "password": PW, "code": used})).await.status, 401);
    assert_eq!(c.post("/api/login", json!({"name": "gm", "password": PW, "code": fresh})).await.status, 200);
}

#[tokio::test]
async fn players_cannot_edit_or_see_secrets() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let e = g.post(&format!("/api/campaigns/{c}/entities"), json!({"name": "Lich", "kind": "enemy"})).await.json()["id"].as_i64().unwrap();
    let mut p = player(&mut g, &router).await;
    let graph = p.get(&format!("/api/campaigns/{c}/graph")).await;
    assert_eq!(graph.status, 200);
    assert!(!graph.text().contains("Lich"));
    assert_eq!(p.get(&format!("/api/campaigns/{c}/entities/{e}/image")).await.status, 404);
    assert_eq!(p.post(&format!("/api/campaigns/{c}/entities"), json!({"name": "X"})).await.status, 403);
    assert_eq!(p.post("/api/users", json!({"name": "Evil", "password": PW})).await.status, 403);
    assert_eq!(p.get("/api/foundry/worlds").await.status, 403);
}

#[tokio::test]
async fn cross_site_writes_are_refused() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let r = g.send("POST", "/api/campaigns", Some(json!({"name": "E"})), &[]).await;
    assert_eq!(r.status, 403);
}

#[tokio::test]
async fn password_guessing_is_throttled_per_address() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    player(&mut g, &router).await;
    let mut bot = Client::new(&router);
    bot.ip = [6, 6, 6, 6];
    for _ in 0..8 {
        assert_eq!(bot.post("/api/login", json!({"name": "Pia", "password": "wrong password"})).await.status, 401);
    }
    assert_eq!(bot.post("/api/login", json!({"name": "Pia", "password": PW})).await.status, 429);
    // The real player on another address is not locked out by the bot.
    let mut real = Client::new(&router);
    assert_eq!(real.post("/api/login", json!({"name": "Pia", "password": PW})).await.status, 200);
}

#[tokio::test]
async fn logout_and_user_removal_end_sessions() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let mut p = player(&mut g, &router).await;
    let id = g.get("/api/users").await.json().as_array().unwrap().iter().find(|u| u["name"] == "Pia").unwrap()["id"].as_i64().unwrap();
    assert_eq!(p.get("/api/campaigns").await.status, 200);
    let r = g.send("DELETE", &format!("/api/users/{id}"), None, &[("x-relations", "1")]).await;
    assert_eq!(r.status, 200);
    assert_eq!(p.get("/api/campaigns").await.status, 401);
    let old = g.cookie.clone();
    g.post("/api/logout", json!({})).await;
    g.cookie = old;
    assert_eq!(g.get("/api/campaigns").await.status, 401);
}

#[tokio::test]
async fn weak_passwords_are_rejected() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    assert_eq!(g.post("/api/users", json!({"name": "Bo", "password": "short"})).await.status, 400);
}

#[tokio::test]
async fn cookies_and_headers_are_hardened() {
    let (_d, s, router) = hosted();
    let mut c = Client::new(&router);
    let r = c.post("/api/setup", json!({"code": s.setup_code().unwrap(), "name": "Gm", "password": PW})).await;
    let cookie = r.headers[header::SET_COOKIE].to_str().unwrap();
    for part in ["__Host-", "HttpOnly", "Secure", "SameSite=Strict", "Path=/"] { assert!(cookie.contains(part), "{part}"); }
    let r = c.get("/api/state").await;
    for h in ["content-security-policy", "x-content-type-options", "strict-transport-security", "x-robots-tag", "referrer-policy"] {
        assert!(r.headers.contains_key(h), "{h}");
    }
}

#[tokio::test]
async fn known_ai_scrapers_are_refused() {
    let (_d, _s, router) = hosted();
    let mut c = Client::new(&router);
    for ua in ["GPTBot/1.2", "ClaudeBot/1.0", "CCBot/2.0"] {
        assert_eq!(c.send("GET", "/", None, &[("user-agent", ua)]).await.status, 403, "{ua}");
    }
}

#[tokio::test]
async fn secrets_are_not_stored_in_the_clear() {
    let (d, s, router) = hosted();
    let g = gm(&s, &router).await;
    let token = g.cookie.unwrap().split('=').nth(1).unwrap().to_owned();
    for f in std::fs::read_dir(d.path()).unwrap().flatten().filter(|f| f.path().is_file()) {
        let bytes = String::from_utf8_lossy(&std::fs::read(f.path()).unwrap()).into_owned();
        assert!(!bytes.contains(PW) && !bytes.contains(&token), "{:?}", f.path());
    }
}

#[tokio::test]
async fn local_mode_needs_its_launch_token() {
    let d = tempfile::tempdir().unwrap();
    let router = app(App::open(d.path(), Mode::Local { token: "launch-token".into() }).unwrap());
    let mut c = Client::new(&router);
    assert_eq!(c.get("/api/campaigns").await.status, 401);
    c.cookie = Some("cognicon-local=launch-token".into());
    assert_eq!(c.get("/api/campaigns").await.status, 200);
}

#[tokio::test]
async fn imports_a_foundry_folder_with_images() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/foundry");
    let d = tempfile::tempdir().unwrap();
    let state = App::open(d.path(), Mode::Hosted { foundry: Some(fixture.into()), foundry_url: None }).unwrap();
    let router = app(state.clone());
    let mut g = gm(&state, &router).await;
    assert_eq!(g.get("/api/foundry/worlds").await.json()[0]["id"], "emberfall");
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let r = g.post(&format!("/api/campaigns/{c}/import"), json!({"world": "emberfall"})).await;
    assert_eq!(r.json()["entities"], 504, "{}", r.text());
    let graph = g.get(&format!("/api/campaigns/{c}/graph")).await.json();
    let voss = graph["entities"].as_array().unwrap().iter().find(|e| e["name"] == "Voss").unwrap().clone();
    let img = g.get(&format!("/api/campaigns/{c}/entities/{}/image", voss["id"])).await;
    assert_eq!((img.status.as_u16(), img.headers[header::CONTENT_TYPE].to_str().unwrap()), (200, "image/png"));
}

#[tokio::test]
async fn tls_negotiates_hybrid_post_quantum_and_refuses_classical() {
    use rustls::{crypto::aws_lc_rs, pki_types::ServerName, ClientConfig, ClientConnection, NamedGroup, RootCertStore, ServerConnection};
    use std::sync::Arc;
    let d = tempfile::tempdir().unwrap();
    let (cert, key) = tls::self_signed(d.path(), &["localhost".into()]).unwrap();
    let server = Arc::new(tls::server_config(&cert, &key, false).unwrap());
    let mut roots = RootCertStore::empty();
    for c in tls::read_certs(&cert).unwrap() { roots.add(c).unwrap(); }
    let handshake = |groups: Vec<&'static dyn rustls::crypto::SupportedKxGroup>| {
        let provider = rustls::crypto::CryptoProvider { kx_groups: groups, ..aws_lc_rs::default_provider() };
        let cfg = ClientConfig::builder_with_provider(Arc::new(provider)).with_safe_default_protocol_versions().unwrap()
            .with_root_certificates(roots.clone()).with_no_client_auth();
        let mut c = ClientConnection::new(Arc::new(cfg), ServerName::try_from("localhost").unwrap()).unwrap();
        let mut s = ServerConnection::new(server.clone()).unwrap();
        for _ in 0..6 {
            let mut buf = Vec::new();
            while c.wants_write() { c.write_tls(&mut buf).unwrap(); }
            let mut r = &buf[..];
            while !r.is_empty() { s.read_tls(&mut r).unwrap(); s.process_new_packets().map_err(|_| ())?; }
            let mut buf = Vec::new();
            while s.wants_write() { s.write_tls(&mut buf).unwrap(); }
            let mut r = &buf[..];
            while !r.is_empty() { c.read_tls(&mut r).unwrap(); c.process_new_packets().map_err(|_| ())?; }
        }
        s.negotiated_key_exchange_group().map(|g| g.name()).ok_or(())
    };
    assert_eq!(handshake(vec![aws_lc_rs::kx_group::X25519MLKEM768]), Ok(NamedGroup::X25519MLKEM768));
    assert!(handshake(vec![aws_lc_rs::kx_group::X25519]).is_err());
}

#[tokio::test]
async fn licence_notice_is_public() {
    let (_d, _s, router) = hosted();
    let mut c = Client::new(&router);
    let page = c.get("/").await.text();
    assert!(page.contains("Cognicon") && page.contains("2027 Ultima Nobis"));
    let r = c.get("/licenses.txt").await;
    assert_eq!(r.status, 200);
    for part in ["GNU AFFERO GENERAL PUBLIC LICENSE", "Copyright (C) 2027 Ultima Nobis", "cytoscape", "SIL OPEN FONT LICENSE"] {
        assert!(r.text().to_lowercase().contains(&part.to_lowercase()), "{part}");
    }
}

#[tokio::test]
async fn gm_can_preview_a_player_view_without_leaks() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let mira = g.post(&format!("{base}/entities"), json!({"name": "Mira", "kind": "player"})).await.json()["id"].as_i64().unwrap();
    g.post(&format!("{base}/entities"), json!({"name": "Lich", "kind": "enemy"})).await;
    assert!(g.get(&format!("{base}/graph")).await.text().contains("Lich"));
    let party = g.get(&format!("{base}/graph?player=true")).await.text();
    assert!(!party.contains("Lich") && !party.contains("Mira"));
    let own = g.get(&format!("{base}/graph?player=true&character={mira}")).await.text();
    assert!(own.contains("Mira") && !own.contains("Lich"));
    // A player must not use it to look up a hidden character.
    let mut p = player(&mut g, &router).await;
    let r = p.get(&format!("{base}/graph?character={mira}")).await;
    assert!(r.status == 403 && !r.text().contains("Mira"));
}

#[tokio::test]
async fn campaign_files_carry_pictures_and_are_gm_only() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let c = g.post("/api/campaigns", json!({"name": "Emberfall / 1"})).await.json()["id"].as_i64().unwrap();
    let e = g.post(&format!("/api/campaigns/{c}/entities"), json!({"name": "Voss", "kind": "npc"})).await.json()["id"].as_i64().unwrap();
    let png = include_bytes!("../../core/tests/fixtures/foundry/Data/worlds/emberfall/art/voss-token.png");
    assert_eq!(g.upload("PUT", &format!("/api/campaigns/{c}/entities/{e}/image"), png).await.status, 200);

    let file = g.get(&format!("/api/campaigns/{c}/export")).await;
    assert_eq!(file.status, 200);
    let name = file.headers[header::CONTENT_DISPOSITION].to_str().unwrap();
    assert!(name.contains("Emberfall-1.cognicon"), "{name}");

    let r = g.upload("POST", "/api/campaigns/import-file", &file.body).await;
    assert_eq!(r.status, 200, "{}", r.text());
    let copy = r.json()["ids"][0].as_i64().unwrap();
    assert_ne!(copy, c);
    let id = g.get(&format!("/api/campaigns/{copy}/graph")).await.json()["entities"][0]["id"].clone();
    assert_eq!(g.get(&format!("/api/campaigns/{copy}/entities/{id}/image")).await.body, png);

    assert_eq!(g.upload("POST", "/api/campaigns/import-file", b"not a campaign").await.status, 400);
    let mut p = player(&mut g, &router).await;
    assert_eq!(p.get(&format!("/api/campaigns/{c}/export")).await.status, 403);
    assert_eq!(p.upload("POST", "/api/campaigns/import-file", &file.body).await.status, 403);
    assert_eq!(g.get("/api/campaigns").await.json().as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn gm_chooses_what_to_import() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/foundry");
    let d = tempfile::tempdir().unwrap();
    let state = App::open(d.path(), Mode::Hosted { foundry: Some(fixture.into()), foundry_url: None }).unwrap();
    let router = app(state.clone());
    let mut g = gm(&state, &router).await;
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let find = |p: &Value, n: &str| p["entities"].as_array().unwrap().iter().find(|e| e["name"] == n).unwrap().clone();
    let preview = g.post(&format!("{base}/import/preview"), json!({"world": "emberfall"})).await.json();
    assert_eq!(preview["entities"].as_array().unwrap().len(), 504);
    assert_eq!(find(&preview, "Voss")["status"], "new");
    assert_eq!(g.get(&format!("{base}/graph")).await.json()["entities"], json!([]), "a preview must not import");
    let r = g.post(&format!("{base}/import"), json!({"world": "emberfall", "only": [find(&preview, "Voss")["id"]]})).await.json();
    assert_eq!(r, json!({"entities": 1, "folders": 2, "images": 1}));
    let preview = g.post(&format!("{base}/import/preview"), json!({"world": "emberfall"})).await.json();
    assert_eq!((&find(&preview, "Voss")["status"], &find(&preview, "Mira")["status"]), (&json!("present"), &json!("skipped")));
    let folder = format!("{base}/folders/{}", g.get(&format!("{base}/graph")).await.json()["folders"][0]["id"]);
    let mut p = player(&mut g, &router).await;
    assert_eq!(p.post(&format!("{base}/import/preview"), json!({"world": "emberfall"})).await.status, 403);
    assert_eq!(p.send("DELETE", &folder, None, &[("x-relations", "1")]).await.status, 403);
    assert_eq!(g.send("DELETE", &folder, None, &[("x-relations", "1")]).await.status, 200);
}

#[tokio::test]
async fn only_the_gm_manages_campaigns_and_deleting_removes_pictures() {
    let (d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let e = g.post(&format!("/api/campaigns/{c}/entities"), json!({"name": "Voss"})).await.json()["id"].as_i64().unwrap();
    let png = include_bytes!("../../core/tests/fixtures/foundry/Data/worlds/emberfall/art/voss-token.png");
    g.upload("PUT", &format!("/api/campaigns/{c}/entities/{e}/image"), png).await;
    let pictures = || std::fs::read_dir(d.path().join("images")).unwrap().count();
    assert_eq!(pictures(), 1);
    let (path, own) = (format!("/api/campaigns/{c}"), [("x-relations", "1")]);
    let mut p = player(&mut g, &router).await;
    assert_eq!(p.send("PUT", &path, Some(json!({"name": "Mine"})), &own).await.status, 403);
    assert_eq!(p.send("DELETE", &path, None, &own).await.status, 403);
    assert_eq!(g.send("PUT", &path, Some(json!({"name": "New"})), &own).await.status, 200);
    assert_eq!(g.get("/api/campaigns").await.json()[0]["name"], "New");
    assert_eq!(g.send("DELETE", &path, None, &own).await.status, 200);
    assert_eq!((g.get("/api/campaigns").await.json(), pictures()), (json!([]), 0));
}

#[tokio::test]
async fn chosen_campaigns_travel_in_one_file() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let png = include_bytes!("../../core/tests/fixtures/foundry/Data/worlds/emberfall/art/voss-token.png");
    for name in ["A", "B", "C"] {
        let c = g.post("/api/campaigns", json!({"name": name})).await.json()["id"].as_i64().unwrap();
        let e = g.post(&format!("/api/campaigns/{c}/entities"), json!({"name": format!("Hero {name}")})).await.json()["id"].as_i64().unwrap();
        g.upload("PUT", &format!("/api/campaigns/{c}/entities/{e}/image"), png).await;
    }
    let file = g.get("/api/campaigns/export?ids=1,3").await;
    assert_eq!(file.status, 200, "{}", file.text());
    let r = g.upload("POST", "/api/campaigns/import-file", &file.body).await;
    assert_eq!(r.json(), json!({"ids": [4, 5]}), "{}", r.text());
    let graph = g.get("/api/campaigns/5/graph").await.json();
    assert_eq!(graph["entities"][0]["name"], "Hero C");
    assert_eq!(g.get(&format!("/api/campaigns/5/entities/{}/image", graph["entities"][0]["id"])).await.body, png);
    assert_eq!(g.get("/api/campaigns/export?ids=").await.status, 400);
    assert_eq!(g.get("/api/campaigns/export?ids=1,99").await.status, 400);
    let mut p = player(&mut g, &router).await;
    assert_eq!(p.get("/api/campaigns/export?ids=1").await.status, 403);
    assert_eq!(p.post("/api/campaigns/1/folders", json!({"name": "x"})).await.status, 403);
    assert_eq!(p.post("/api/campaigns/1/move", json!({"ids": [1], "folder": null})).await.status, 403);
    assert_eq!(p.post("/api/campaigns/1/place", json!({"what": "entry", "ids": [1], "parent": null})).await.status, 403);
    assert_eq!(p.post("/api/campaigns/1/sort", json!({"folder": null})).await.status, 403);
    assert_eq!(p.send("PUT", "/api/campaigns/1/folders/1", Some(json!({"name": "X"})), &[("x-relations", "1")]).await.status, 403);
    assert_eq!(p.post("/api/campaigns/1/categories", json!({"name": "Gods", "color": "#2fa39a"})).await.status, 403);
}

#[tokio::test]
async fn importing_again_does_not_bring_back_folders_of_moved_entries() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/foundry");
    let d = tempfile::tempdir().unwrap();
    let state = App::open(d.path(), Mode::Hosted { foundry: Some(fixture.into()), foundry_url: None }).unwrap();
    let router = app(state.clone());
    let mut g = gm(&state, &router).await;
    g.post("/api/campaigns", json!({"name": "E"})).await;
    let preview = g.post("/api/campaigns/1/import/preview", json!({"world": "emberfall"})).await.json();
    let voss = preview["entities"].as_array().unwrap().iter().find(|e| e["name"] == "Voss").unwrap()["id"].clone();
    let import = json!({"world": "emberfall", "only": [voss]});
    g.post("/api/campaigns/1/import", import.clone()).await;
    let before = g.get("/api/campaigns/1/graph").await.json();
    let own = g.post("/api/campaigns/1/folders", json!({"name": "Mine"})).await.json()["id"].clone();
    assert_eq!(g.post("/api/campaigns/1/move", json!({"ids": [before["entities"][0]["id"]], "folder": own})).await.status, 200);
    for f in before["folders"].as_array().unwrap() {
        g.send("DELETE", &format!("/api/campaigns/1/folders/{}", f["id"]), None, &[("x-relations", "1")]).await;
    }
    g.post("/api/campaigns/1/import", import).await;
    let after = g.get("/api/campaigns/1/graph").await.json();
    assert_eq!((after["folders"].as_array().unwrap().len(), after["entities"][0]["folder"].clone()), (1, own));
}

#[tokio::test]
async fn a_linked_player_sees_only_their_characters_and_their_ties() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let own = [("x-relations", "1")];
    let c = g.post("/api/campaigns", json!({"name": "Emberfall"})).await.json()["id"].as_i64().unwrap();
    let elsewhere = g.post("/api/campaigns", json!({"name": "Secret Sequel"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let mut id = std::collections::HashMap::new();
    for (name, kind, revealed) in [("Mira", "player", true), ("Wolfshape", "player", false), ("Borin", "player", true), ("Voss", "npc", true), ("Smith", "npc", true), ("Lich", "enemy", false), ("Guard", "npc", true)] {
        let r = g.post(&format!("{base}/entities"), json!({"name": name, "kind": kind, "revealed": revealed, "gm_notes": "gm only"})).await;
        id.insert(name, r.json()["id"].as_i64().unwrap());
    }
    let png = include_bytes!("../../core/tests/fixtures/foundry/Data/worlds/emberfall/art/voss-token.png");
    for name in ["Voss", "Smith"] {
        g.upload("PUT", &format!("{base}/entities/{}/image", id[name]), png).await;
    }
    // Voss is tied to Mira, the guard to her other form, the smith only to Borin.
    for (from, to, revealed) in [("Voss", "Mira", true), ("Wolfshape", "Guard", true), ("Smith", "Borin", true), ("Mira", "Lich", true), ("Mira", "Borin", false), ("Voss", "Smith", true)] {
        let r = g.post(&format!("{base}/relations"), json!({"from": id[from], "to": id[to], "attitude": 1, "label": format!("{from}-{to}"), "revealed": revealed})).await;
        assert_eq!(r.status, 200, "{}", r.text());
    }
    // Showing a relation can also reveal its ends, so hide these again.
    for (name, kind) in [("Lich", "enemy"), ("Wolfshape", "player")] {
        g.send("PUT", &format!("{base}/entities/{}", id[name]), Some(json!({"name": name, "kind": kind, "revealed": false})), &own).await;
    }
    let mut p = player(&mut g, &router).await;
    let names = |v: Value| { let mut n: Vec<String> = v["entities"].as_array().unwrap().iter().map(|e| e["name"].as_str().unwrap().to_owned()).collect(); n.sort(); n };
    let graph = p.get(&format!("{base}/graph")).await.json();
    assert_eq!((names(graph.clone()), graph["own"].clone()), (["Borin", "Guard", "Mira", "Smith", "Voss"].map(String::from).to_vec(), Value::Null), "without a link: the whole party's view");

    let link = format!("/api/users/{}/characters", id_of(&mut g, "Pia").await);
    assert_eq!(p.send("PUT", &link, Some(json!({"ids": [id["Borin"]]})), &own).await.status, 403, "players cannot link themselves");
    assert_eq!(p.get("/api/characters").await.status, 403);
    assert_eq!(g.send("PUT", &link, Some(json!({"ids": [id["Lich"]]})), &own).await.status, 400, "not a player character");
    let boss = format!("/api/users/{}/characters", id_of(&mut g, "Gm").await);
    assert_eq!(g.send("PUT", &boss, Some(json!({"ids": [id["Mira"]]})), &own).await.status, 200, "the admin can play too");
    assert!(g.get(&format!("{base}/graph")).await.text().contains("Lich"), "and still sees all as GM");
    assert_eq!(g.send("PUT", "/api/users/999/characters", Some(json!({"ids": [id["Mira"]]})), &own).await.status, 400);

    assert_eq!(g.send("PUT", &link, Some(json!({"ids": [id["Mira"]]})), &own).await.status, 200);
    let r = p.get(&format!("{base}/graph")).await;
    assert_eq!(names(r.json()), ["Mira", "Voss"]);
    for secret in ["Borin", "Smith", "Lich", "Guard", "Wolfshape", "gm only"] {
        assert!(!r.text().contains(secret), "{secret} leaked");
    }
    assert_eq!(p.get(&format!("{base}/entities/{}/image", id["Voss"])).await.status, 200);
    assert_eq!(p.get(&format!("{base}/entities/{}/image", id["Smith"])).await.status, 404);
    assert!(!p.get("/api/campaigns").await.text().contains("Sequel"));
    assert_eq!(names(p.get(&format!("/api/campaigns/{elsewhere}/graph")).await.json()), Vec::<String>::new());
    assert_eq!(p.get("/api/state").await.json()["limited"], true);

    // A second form adds its own ties, even while it is hidden from the others.
    assert_eq!(g.send("PUT", &link, Some(json!({"ids": [id["Mira"], id["Wolfshape"]]})), &own).await.status, 200);
    let graph = p.get(&format!("{base}/graph")).await.json();
    assert_eq!(names(graph.clone()), ["Guard", "Mira", "Voss", "Wolfshape"]);
    assert_eq!(graph["own"].as_array().unwrap().len(), 2);
    let users = g.get("/api/users").await.json();
    assert_eq!(users.as_array().unwrap().iter().find(|u| u["name"] == "Pia").unwrap()["characters"].as_array().unwrap().len(), 2);

    // Losing the characters must not open up the rest.
    for name in ["Mira", "Wolfshape"] {
        g.send("DELETE", &format!("{base}/entities/{}", id[name]), None, &own).await;
    }
    assert_eq!(names(p.get(&format!("{base}/graph")).await.json()), Vec::<String>::new());
    assert_eq!(p.get("/api/campaigns").await.json(), json!([]));
    assert_eq!(g.send("PUT", &link, Some(json!({"ids": []})), &own).await.status, 200);
    assert_eq!(names(p.get(&format!("{base}/graph")).await.json()), ["Borin", "Guard", "Smith", "Voss"]);
}

#[tokio::test]
async fn a_new_account_never_inherits_characters() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let own = [("x-relations", "1")];
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let mira = g.post(&format!("/api/campaigns/{c}/entities"), json!({"name": "Mira", "kind": "player"})).await.json()["id"].as_i64().unwrap();
    player(&mut g, &router).await;
    let old = id_of(&mut g, "Pia").await;
    g.send("PUT", &format!("/api/users/{old}/characters"), Some(json!({"ids": [mira]})), &own).await;
    assert_eq!(g.send("DELETE", &format!("/api/users/{old}"), None, &own).await.status, 200);
    let mut p = player(&mut g, &router).await;
    assert_eq!(id_of(&mut g, "Pia").await, old, "the number is used again");
    assert!(!p.get(&format!("/api/campaigns/{c}/graph")).await.text().contains("Mira"));
}

#[tokio::test]
async fn players_set_their_own_feelings_and_nothing_else() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let own = [("x-relations", "1")];
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let mut id = std::collections::HashMap::new();
    for (name, kind) in [("Mira", "player"), ("Borin", "player"), ("Lich", "enemy")] {
        id.insert(name, g.post(&format!("{base}/entities"), json!({"name": name, "kind": kind, "revealed": name != "Lich"})).await.json()["id"].as_i64().unwrap());
    }
    let (stance, visibility) = (format!("{base}/stance"), format!("{base}/visibility"));
    let feel = |from: &str, to: &str| json!({"from": id[from], "to": id[to], "attitude": -2, "label": "owes me money", "revealed": false});
    let mut p = player(&mut g, &router).await;
    assert_eq!(p.post(&stance, feel("Mira", "Borin")).await.status, 400, "no character linked yet");
    let link = format!("/api/users/{}/characters", id_of(&mut g, "Pia").await);
    g.send("PUT", &link, Some(json!({"ids": [id["Mira"]]})), &own).await;
    assert_eq!(p.post(&stance, feel("Mira", "Borin")).await.status, 400, "cannot see Borin yet");
    let shown = json!({"ids": [id["Borin"]], "revealed": true, "introduced": true, "audience": [id["Mira"]]});
    assert_eq!(p.send("PUT", &visibility, Some(shown.clone()), &own).await.status, 403);
    assert_eq!(g.send("PUT", &visibility, Some(shown), &own).await.status, 200);
    assert_eq!(p.post(&stance, feel("Mira", "Borin")).await.status, 200);
    assert!(p.get(&format!("{base}/graph")).await.text().contains("owes me money"));
    assert!(g.get(&format!("{base}/graph")).await.text().contains("owes me money"), "the GM always sees it");
    assert!(!g.get(&format!("{base}/graph?player=true")).await.text().contains("owes me money"), "the others do not");
    for (from, to) in [("Borin", "Mira"), ("Mira", "Lich"), ("Lich", "Mira")] {
        let r = p.post(&stance, feel(from, to)).await;
        assert!(r.status == 400 && !r.text().contains("Lich"), "{from} to {to}");
    }
    assert_eq!(p.post(&format!("{base}/relations"), feel("Mira", "Borin")).await.status, 403);
    assert_eq!(p.send("POST", &stance, Some(feel("Mira", "Borin")), &[]).await.status, 403, "cross-site");
    assert_eq!(Client::new(&router).post(&stance, feel("Mira", "Borin")).await.status, 401);
    // Taking it back works only for their own character.
    let gone = |from: &str, to: &str| format!("{stance}/{}/{}", id[from], id[to]);
    assert_eq!(Client::new(&router).send("DELETE", &gone("Mira", "Borin"), None, &own).await.status, 401);
    assert_eq!(p.send("DELETE", &gone("Mira", "Borin"), None, &[]).await.status, 403, "cross-site");
    assert_eq!(p.send("DELETE", &gone("Borin", "Mira"), None, &own).await.status, 400);
    assert_eq!(p.send("DELETE", &gone("Mira", "Borin"), None, &own).await.status, 200);
    assert!(!g.get(&format!("{base}/graph")).await.text().contains("owes me money"));
    // In a character's player view the GM can answer for the player.
    assert_eq!(g.post(&stance, feel("Borin", "Mira")).await.status, 400, "Borin cannot see Mira yet");
    g.send("PUT", &visibility, Some(json!({"ids": [id["Mira"]], "revealed": true, "introduced": true})), &own).await;
    assert_eq!(g.post(&stance, feel("Borin", "Mira")).await.status, 200);
    assert_eq!(g.post(&stance, feel("Lich", "Mira")).await.status, 400);
}

#[tokio::test]
async fn private_notes_reach_only_their_author_and_the_gm() {
    let (_d, s, router) = hosted();
    let mut g = gm(&s, &router).await;
    let own = [("x-relations", "1")];
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let mut id = std::collections::HashMap::new();
    for (name, kind) in [("Mira", "player"), ("Voss", "npc"), ("Lich", "enemy")] {
        id.insert(name, g.post(&format!("{base}/entities"), json!({"name": name, "kind": kind, "revealed": name != "Lich"})).await.json()["id"].as_i64().unwrap());
    }
    let mut pia = player(&mut g, &router).await;
    g.post("/api/users", json!({"name": "Bo", "password": TEMPORARY})).await;
    let (mut bo, _) = log_in(&router, "Bo", TEMPORARY).await;
    bo.post("/api/password", json!({"password": PW})).await;
    let on = |name: &str| format!("{base}/entities/{}/notes", id[name]);
    let note = pia.post(&on("Voss"), json!({"text": "I stole his ring", "public": false})).await.json()["id"].as_i64().unwrap();
    let open = pia.post(&on("Voss"), json!({"text": "Runs the harbour", "public": true})).await.json()["id"].as_i64().unwrap();
    for (to, status) in [("Lich", 400), ("Voss", 400)] {
        let text = if to == "Voss" { "  " } else { "x" };
        assert_eq!(pia.post(&on(to), json!({"text": text})).await.status, status, "{to}");
    }
    let graph = format!("{base}/graph");
    let mine = pia.get(&graph).await.json();
    assert_eq!((mine["notes"].as_array().unwrap().len(), &mine["notes"][0]["mine"]), (2, &json!(true)));
    let r = bo.get(&graph).await;
    assert!(r.text().contains("Runs the harbour") && !r.text().contains("ring"));
    assert_eq!((&r.json()["notes"][0]["author"], &r.json()["notes"][0]["mine"]), (&json!("Pia"), &json!(false)));
    assert!(g.get(&graph).await.text().contains("ring"));
    assert!(!g.get(&format!("{graph}?player=true")).await.text().contains("ring"), "safe to share on screen");

    let path = |n: i64| format!("{base}/notes/{n}");
    let edit = |text: &str, public: bool| Some(json!({"text": text, "public": public}));
    assert_eq!(bo.send("PUT", &path(open), edit("Hacked", true), &own).await.status, 400);
    assert_eq!(bo.send("DELETE", &path(open), None, &own).await.status, 400);
    assert_eq!(g.send("PUT", &path(open), edit("Hacked", true), &own).await.status, 400, "the GM does not rewrite players");
    assert_eq!(pia.send("PUT", &path(open), edit("Runs the harbour", false), &own).await.status, 200);
    assert!(!bo.get(&graph).await.text().contains("harbour"), "private now");
    pia.send("PUT", &path(open), edit("Runs the harbour", true), &own).await;

    // Hiding the entry takes its notes along, even public ones.
    let voss = |revealed: bool| Some(json!({"ids": [id["Voss"]], "revealed": revealed}));
    g.send("PUT", &format!("{base}/visibility"), voss(false), &own).await;
    assert!(!bo.get(&graph).await.text().contains("harbour") && !pia.get(&graph).await.text().contains("ring"));
    g.send("PUT", &format!("{base}/visibility"), voss(true), &own).await;

    // Campaign files carry notes with the name of their author.
    let file = g.get(&format!("{base}/export")).await;
    let copy = g.upload("POST", "/api/campaigns/import-file", &file.body).await.json()["ids"][0].as_i64().unwrap();
    assert!(g.get(&format!("/api/campaigns/{copy}/graph")).await.text().contains("ring"));
    assert!(!pia.get(&format!("/api/campaigns/{copy}/graph")).await.text().contains("ring"));

    // A new account with the same number does not get the old one's private notes.
    let old = id_of(&mut g, "Bo").await;
    bo.post(&on("Voss"), json!({"text": "Bo's secret"})).await;
    g.send("DELETE", &format!("/api/users/{old}"), None, &own).await;
    g.post("/api/users", json!({"name": "Eve", "password": TEMPORARY})).await;
    assert_eq!(id_of(&mut g, "Eve").await, old);
    let (mut eve, _) = log_in(&router, "Eve", TEMPORARY).await;
    eve.post("/api/password", json!({"password": PW})).await;
    assert!(!eve.get(&graph).await.text().contains("Bo's secret"));
    assert!(g.get(&graph).await.text().contains("Bo's secret"));
    assert_eq!(g.send("DELETE", &path(note), None, &own).await.status, 200, "the GM can remove notes");
}

#[tokio::test]
async fn the_admin_hands_the_gm_role_to_a_player() {
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/../core/tests/fixtures/foundry");
    let d = tempfile::tempdir().unwrap();
    let state = App::open(d.path(), Mode::Hosted { foundry: Some(fixture.into()), foundry_url: None }).unwrap();
    let router = app(state.clone());
    let mut g = gm(&state, &router).await;
    let own = [("x-relations", "1")];
    let c = g.post("/api/campaigns", json!({"name": "E"})).await.json()["id"].as_i64().unwrap();
    let base = format!("/api/campaigns/{c}");
    let graph = format!("{base}/graph");
    g.post(&format!("{base}/entities"), json!({"name": "Lich", "kind": "enemy"})).await;
    let voss = g.post(&format!("{base}/entities"), json!({"name": "Voss", "revealed": true, "gm_notes": "is the lich"})).await.json()["id"].as_i64().unwrap();
    let mut p = player(&mut g, &router).await;
    let note = p.post(&format!("{base}/entities/{voss}/notes"), json!({"text": "Pia's secret"})).await.json()["id"].as_i64().unwrap();
    let (pia, boss) = (id_of(&mut g, "Pia").await, id_of(&mut g, "Gm").await);
    let role = |id: i64| format!("/api/users/{id}/role");
    let to = |gm: bool| Some(json!({"gm": gm}));
    assert_eq!(p.send("PUT", &role(pia), to(true), &own).await.status, 403, "nobody promotes themselves");
    assert_eq!(g.send("PUT", &role(pia), to(true), &own).await.status, 200);

    // Without two-factor login the role does not count yet.
    let r = p.get(&graph).await;
    assert!(!r.text().contains("Lich") && r.json()["gm"] == true);
    assert_eq!(p.post(&format!("{base}/entities"), json!({"name": "X"})).await.status, 403);
    let secret = p.post("/api/2fa/enroll", json!({})).await.json()["secret"].as_str().unwrap().to_owned();
    p.post("/api/2fa/confirm", json!({"code": auth::code_now(&secret).unwrap()})).await;
    let r = p.get(&graph).await;
    assert!(r.text().contains("Lich") && r.text().contains("is the lich") && r.json()["notes"][0]["mine"] == true);
    assert_eq!(p.post(&format!("{base}/entities"), json!({"name": "X"})).await.status, 200);
    assert_eq!(p.get("/api/foundry/worlds").await.status, 200);
    assert_eq!(p.post("/api/2fa/disable", json!({"password": PW})).await.status, 403);

    // All GM features, but nothing of the admin.
    for (method, path, body) in [
        ("PUT", role(pia), to(true)), ("PUT", role(boss), to(false)), ("DELETE", format!("/api/users/{boss}"), None),
        ("PUT", format!("/api/users/{boss}/password"), Some(json!({"password": PW}))), ("DELETE", format!("/api/users/{boss}/2fa"), None),
        ("POST", "/api/users".into(), Some(json!({"name": "Eve", "password": PW}))),
    ] {
        assert_eq!(p.send(method, &path, body, &own).await.status, 403, "{method} {path}");
    }
    let list = p.get("/api/users").await;
    assert!(list.status == 200 && !list.text().contains("two_factor") && !list.text().contains("must_change"));

    // The admin steps down: only what players see, but accounts and import stay.
    assert_eq!(g.send("PUT", &role(boss), to(false), &own).await.status, 200);
    let r = g.get(&graph).await;
    assert_eq!(r.json()["gm"], false);
    for hidden in ["Lich", "is the lich", "Pia's secret"] {
        assert!(!r.text().contains(hidden), "{hidden}");
    }
    assert_eq!(g.get(&format!("{base}/export")).await.status, 403);
    assert_eq!(g.get(&format!("{graph}?player=true&character={voss}")).await.status, 403);
    assert_eq!(g.send("DELETE", &format!("{base}/notes/{note}"), None, &own).await.status, 400);
    assert_eq!(g.post(&format!("{base}/entities"), json!({"name": "X"})).await.status, 403);
    assert_eq!(g.post("/api/2fa/disable", json!({"password": PW})).await.status, 403);
    assert_eq!(g.get("/api/users").await.status, 200);
    assert_eq!(g.post(&format!("{base}/import"), json!({"world": "emberfall"})).await.status, 200);
    assert!(!g.get(&graph).await.text().contains("Goblin Boss"), "imported entries start hidden");
    assert_eq!(g.post("/api/campaigns/999/import", json!({"world": "emberfall"})).await.status, 400);

    // And back again.
    assert_eq!(g.send("PUT", &role(boss), to(true), &own).await.status, 200);
    assert_eq!(g.send("PUT", &role(pia), to(false), &own).await.status, 200);
    assert!(g.get(&graph).await.text().contains("Lich") && !p.get(&graph).await.text().contains("Lich"));
}

#[tokio::test]
async fn the_gm_from_0_10_becomes_admin_and_stays_gm() {
    let d = tempfile::tempdir().unwrap();
    let hosted = || App::open(d.path(), Mode::Hosted { foundry: None, foundry_url: None }).unwrap();
    let cookie = {
        let s = hosted();
        let mut g = gm(&s, &app(s.clone())).await;
        player(&mut g, &app(s.clone())).await;
        g.cookie
    };
    let old = rusqlite::Connection::open(d.path().join("accounts.sqlite")).unwrap();
    old.execute_batch("ALTER TABLE users DROP COLUMN game_master").unwrap();
    drop(old);
    let s = hosted();
    let mut g = Client::new(&app(s.clone()));
    g.cookie = cookie;
    let users = g.get("/api/users").await.json();
    let roles: Vec<_> = users.as_array().unwrap().iter().map(|u| (u["name"].as_str().unwrap(), u["admin"] == true, u["gm"] == true)).collect();
    assert_eq!(roles, [("Gm", true, true), ("Pia", false, false)]);
    assert_eq!(g.post("/api/campaigns", json!({"name": "E"})).await.status, 200);
}
