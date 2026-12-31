// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
pub mod auth;
mod bundle;
pub mod live;
pub mod tls;

use anyhow::Result;
use auth::{Auth, Login, User};
use axum::body::Bytes;
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path as UrlPath, Query, Request, State};
use axum::http::{header, request::Parts, HeaderMap, HeaderName, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use cognicon_core::foundry;
use cognicon_core::store::{Anchor, Branch, EntityInput, NoteInput, RelationInput, StanceInput, Store, Viewer, VisibilityInput};
use serde::Deserialize;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use subtle::ConstantTimeEq;

const COOKIE: &str = "__Host-cognicon";
const LOCAL_COOKIE: &str = "cognicon-local";
const MAX_IMAGE: usize = 10 * 1024 * 1024;

pub enum Mode {
    /// Network server with accounts. Foundry is only read from the configured folder.
    Hosted { foundry: Option<PathBuf>, foundry_url: Option<String> },
    /// Desktop app: loopback only, unlocked by a random token made at launch.
    Local { token: String },
}

pub struct Inner {
    pub store: Store,
    pub auth: Auth,
    mode: Mode,
    images: PathBuf,
    setup: Mutex<Option<String>>,
}

#[derive(Clone)]
pub struct App(Arc<Inner>);

impl std::ops::Deref for App {
    type Target = Inner;
    fn deref(&self) -> &Inner {
        &self.0
    }
}

pub fn write_private(path: &Path, bytes: &[u8]) -> Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    std::io::Write::write_all(&mut options.open(path)?, bytes)?;
    Ok(())
}

impl App {
    pub fn open(dir: &Path, mode: Mode) -> Result<Self> {
        let images = dir.join("images");
        std::fs::create_dir_all(&images)?;
        #[cfg(unix)]
        std::fs::set_permissions(dir, std::os::unix::fs::PermissionsExt::from_mode(0o700))?;
        let auth = Auth::open(&dir.join("accounts.sqlite"))?;
        let setup = match mode {
            Mode::Hosted { .. } if !auth.has_users()? => Some(auth::random_token()?),
            _ => None,
        };
        Ok(App(Arc::new(Inner {
            store: Store::open(&dir.join("campaigns.sqlite"))?,
            auth,
            mode,
            images,
            setup: Mutex::new(setup),
        })))
    }

    /// One-time code for creating the GM account, shown in the server log.
    pub fn setup_code(&self) -> Option<String> {
        self.setup.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

pub struct Failure(StatusCode, Value);

fn fail(status: StatusCode, message: &str) -> Failure {
    Failure(status, json!({ "error": message }))
}

impl From<anyhow::Error> for Failure {
    fn from(e: anyhow::Error) -> Self {
        // Database internals stay in the log; validation messages go to the user.
        if e.chain().any(|c| c.is::<rusqlite::Error>() || c.is::<std::io::Error>()) {
            eprintln!("error: {e:#}");
            return fail(StatusCode::INTERNAL_SERVER_ERROR, "something went wrong, see the server log");
        }
        fail(StatusCode::BAD_REQUEST, &e.to_string())
    }
}

impl IntoResponse for Failure {
    fn into_response(self) -> Response {
        (self.0, Json(self.1)).into_response()
    }
}

type Reply<T = Json<Value>> = Result<T, Failure>;

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| {
        let (key, value) = c.trim().split_once('=')?;
        (key == name).then(|| value.to_owned())
    })
}

fn current_user(app: &App, headers: &HeaderMap) -> Result<Option<User>> {
    match &app.mode {
        Mode::Local { token } => Ok(cookie(headers, LOCAL_COOKIE)
            .filter(|c| bool::from(c.as_bytes().ct_eq(token.as_bytes())))
            .map(|_| User { id: 0, name: "GM".into(), admin: true, gm: true, two_factor: true, must_change: false })),
        Mode::Hosted { .. } => cookie(headers, COOKIE).map_or(Ok(None), |t| app.auth.session(&t)),
    }
}

/// Any signed-in account, even one that still has to choose its own password.
struct SignedIn(User);
/// A signed-in account that may use the app.
struct Member(User);
/// Someone with the GM role and two-factor login switched on.
struct Gm;
/// The admin, with or without the GM role.
struct Admin;
/// A GM or the admin: both import from Foundry and link characters.
struct Manager(User);

impl FromRequestParts<App> for SignedIn {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        current_user(app, &parts.headers)?.map(SignedIn).ok_or_else(|| fail(StatusCode::UNAUTHORIZED, "please log in"))
    }
}

impl FromRequestParts<App> for Member {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let SignedIn(user) = SignedIn::from_request_parts(parts, app).await?;
        if user.must_change {
            return Err(fail(StatusCode::FORBIDDEN, "choose your own password first"));
        }
        Ok(Member(user))
    }
}

impl FromRequestParts<App> for Gm {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let Member(user) = Member::from_request_parts(parts, app).await?;
        if !user.gm {
            return Err(fail(StatusCode::FORBIDDEN, "only the GM can do that"));
        }
        if !user.two_factor {
            return Err(fail(StatusCode::FORBIDDEN, "switch on two-factor login first"));
        }
        Ok(Gm)
    }
}

impl FromRequestParts<App> for Admin {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let Manager(user) = Manager::from_request_parts(parts, app).await?;
        if !user.admin {
            return Err(fail(StatusCode::FORBIDDEN, "only the admin can do that"));
        }
        Ok(Admin)
    }
}

impl FromRequestParts<App> for Manager {
    type Rejection = Failure;
    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, Failure> {
        let Member(user) = Member::from_request_parts(parts, app).await?;
        if !user.gm && !user.admin {
            return Err(fail(StatusCode::FORBIDDEN, "only the GM can do that"));
        }
        if !user.two_factor {
            return Err(fail(StatusCode::FORBIDDEN, "switch on two-factor login first"));
        }
        Ok(Manager(user))
    }
}

fn viewer(user: &User) -> Viewer {
    if user.gm && user.two_factor { Viewer::Gm } else { Viewer::Player }
}

fn session_cookie(token: &str, age: i64) -> [(HeaderName, String); 1] {
    [(header::SET_COOKIE, format!("{COOKIE}={token}; Path=/; Secure; HttpOnly; SameSite=Strict; Max-Age={age}"))]
}

const SCRAPERS: [&str; 20] = [
    "gptbot", "chatgpt-user", "oai-searchbot", "claudebot", "claude-web", "anthropic-ai", "ccbot", "google-extended",
    "bytespider", "perplexitybot", "amazonbot", "applebot-extended", "meta-externalagent", "facebookbot", "cohere-ai",
    "diffbot", "omgili", "imagesiftbot", "scrapy", "python-requests",
];

async fn guard(request: Request, next: Next) -> Response {
    let agent = request.headers().get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("").to_lowercase();
    let safe = matches!(*request.method(), Method::GET | Method::HEAD);
    let mut response = if SCRAPERS.iter().any(|s| agent.contains(s)) {
        fail(StatusCode::FORBIDDEN, "automated access is not allowed").into_response()
    } else if !safe && !request.headers().contains_key("x-relations") {
        // Other sites cannot add this header without a CORS permission we never give.
        fail(StatusCode::FORBIDDEN, "cross-site request refused").into_response()
    } else {
        next.run(request).await
    };
    let headers = response.headers_mut();
    for (name, value) in [
        ("content-security-policy", "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; font-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"),
        ("x-content-type-options", "nosniff"),
        ("x-frame-options", "DENY"),
        ("strict-transport-security", "max-age=31536000"),
        ("x-robots-tag", "noindex, nofollow, noarchive, noai, noimageai"),
        ("referrer-policy", "no-referrer"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cache-control", "no-store"),
    ] {
        headers.entry(name).or_insert(HeaderValue::from_static(value));
    }
    response
}

#[derive(Deserialize)]
struct Setup { code: String, name: String, password: String }
#[derive(Deserialize)]
struct Credentials { name: String, password: String, code: Option<String> }
#[derive(Deserialize)]
struct Code { code: String }
#[derive(Deserialize)]
struct Password { password: String }
#[derive(Deserialize)]
struct NewPassword { current: Option<String>, password: String }
#[derive(Deserialize)]
struct Name { name: String }
#[derive(Deserialize)]
struct Position { x: f64, y: f64 }
#[derive(Deserialize)]
struct FolderQuery { path: Option<PathBuf> }
#[derive(Deserialize)]
struct Import { world: String, path: Option<PathBuf>, only: Option<HashSet<String>> }

/// Translations. English is written in the page itself.
pub const LANGUAGES: [(&str, &str); 13] = [
    ("de", include_str!("../web/lang/de.json")),
    ("nl", include_str!("../web/lang/nl.json")),
    ("fr", include_str!("../web/lang/fr.json")),
    ("es", include_str!("../web/lang/es.json")),
    ("it", include_str!("../web/lang/it.json")),
    ("sv", include_str!("../web/lang/sv.json")),
    ("da", include_str!("../web/lang/da.json")),
    ("nb", include_str!("../web/lang/nb.json")),
    ("fi", include_str!("../web/lang/fi.json")),
    ("ru", include_str!("../web/lang/ru.json")),
    ("uk", include_str!("../web/lang/uk.json")),
    ("zh", include_str!("../web/lang/zh.json")),
    ("ja", include_str!("../web/lang/ja.json")),
];

async fn language(UrlPath(file): UrlPath<String>) -> Reply<Response> {
    let found = LANGUAGES.iter().find(|(code, _)| file.strip_suffix(".json") == Some(code));
    let (_, text) = found.ok_or_else(|| fail(StatusCode::NOT_FOUND, "not found"))?;
    Ok(([(header::CONTENT_TYPE, "application/json")], *text).into_response())
}

/// The AGPL requires offering the source to people who use a hosted copy.
fn source_url() -> String {
    let own = std::env::var("SOURCE_URL").ok().filter(|u| u.starts_with("https://"));
    own.unwrap_or_else(|| "https://github.com/madmobmurphy/cognicon".into())
}

async fn state(State(app): State<App>, headers: HeaderMap) -> Reply {
    let user = current_user(&app, &headers)?;
    let limited = match &user {
        Some(u) if viewer(u) == Viewer::Player => app.store.linked_characters(u.id)?.is_some(),
        _ => false,
    };
    Ok(Json(json!({
        "local": matches!(app.mode, Mode::Local { .. }),
        "needs_setup": app.setup_code().is_some(),
        "user": user,
        "limited": limited,
        "version": env!("CARGO_PKG_VERSION"),
        "source": source_url(),
    })))
}

async fn setup(State(app): State<App>, ConnectInfo(from): ConnectInfo<SocketAddr>, Json(b): Json<Setup>) -> Reply<Response> {
    if app.auth.throttled(from.ip()) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again in 15 minutes"));
    }
    if !app.setup_code().is_some_and(|c| bool::from(c.as_bytes().ct_eq(b.code.trim().as_bytes()))) {
        app.auth.fail(from.ip(), "");
        return Err(fail(StatusCode::FORBIDDEN, "that setup code is not valid"));
    }
    let id = app.auth.create_user(&b.name, &b.password, true).await?;
    *app.setup.lock().unwrap_or_else(|e| e.into_inner()) = None;
    let token = app.auth.start_session(id)?;
    Ok((session_cookie(&token, 7 * 24 * 3600), Json(json!({ "ok": true }))).into_response())
}

async fn login(State(app): State<App>, ConnectInfo(from): ConnectInfo<SocketAddr>, Json(b): Json<Credentials>) -> Reply<Response> {
    match app.auth.login(from.ip(), &b.name, &b.password, b.code.as_deref()).await? {
        Login::Ok(token) => Ok((session_cookie(&token, 7 * 24 * 3600), Json(json!({ "ok": true }))).into_response()),
        Login::NeedCode => Err(Failure(StatusCode::UNAUTHORIZED, json!({ "need_code": true, "error": "enter your two-factor code" }))),
        Login::Denied => Err(fail(StatusCode::UNAUTHORIZED, "name, password or code is wrong")),
        Login::Throttled => Err(fail(StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again in 15 minutes")),
    }
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> Reply<Response> {
    if let Some(token) = cookie(&headers, COOKIE) {
        app.auth.end_session(&token)?;
    }
    Ok((session_cookie("", 0), Json(json!({ "ok": true }))).into_response())
}

async fn enroll(State(app): State<App>, Member(user): Member) -> Reply {
    let (secret, qr) = app.auth.enroll(&user)?;
    Ok(Json(json!({ "secret": secret, "qr": qr })))
}

async fn confirm(State(app): State<App>, ConnectInfo(from): ConnectInfo<SocketAddr>, Member(user): Member, Json(b): Json<Code>) -> Reply {
    if app.auth.throttled(from.ip()) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again in 15 minutes"));
    }
    if !app.auth.confirm(&user, &b.code)? {
        app.auth.fail(from.ip(), &user.name);
        return Err(fail(StatusCode::BAD_REQUEST, "that code is not valid"));
    }
    Ok(Json(json!({ "ok": true })))
}

/// Asks for the password again, so a forgotten open browser is not enough to change an account.
async fn check_again(app: &App, from: SocketAddr, user: &User, password: &str) -> Result<(), Failure> {
    if app.auth.throttled(from.ip()) {
        return Err(fail(StatusCode::TOO_MANY_REQUESTS, "too many attempts, try again in 15 minutes"));
    }
    if !app.auth.password_is(user.id, password).await? {
        app.auth.fail(from.ip(), &user.name);
        return Err(fail(StatusCode::BAD_REQUEST, "the current password is wrong"));
    }
    Ok(())
}

async fn change_password(State(app): State<App>, ConnectInfo(from): ConnectInfo<SocketAddr>, SignedIn(user): SignedIn, headers: HeaderMap, Json(b): Json<NewPassword>) -> Reply {
    let Some(session) = cookie(&headers, COOKIE).filter(|_| matches!(app.mode, Mode::Hosted { .. })) else {
        return Err(fail(StatusCode::NOT_FOUND, "not found"));
    };
    // With a temporary password they have only just logged in with it.
    if !user.must_change {
        check_again(&app, from, &user, b.current.as_deref().unwrap_or("")).await?;
    }
    app.auth.change_password(user.id, &b.password, &session).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn two_factor_off(State(app): State<App>, ConnectInfo(from): ConnectInfo<SocketAddr>, Member(user): Member, Json(b): Json<Password>) -> Reply {
    if user.gm || user.admin {
        return Err(fail(StatusCode::FORBIDDEN, "GM and admin accounts need two-factor login"));
    }
    check_again(&app, from, &user, &b.password).await?;
    app.auth.switch_off_two_factor(user.id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn reset_password(State(app): State<App>, _: Admin, UrlPath(id): UrlPath<i64>, Json(b): Json<Password>) -> Reply {
    app.auth.reset_password(id, &b.password).await?;
    Ok(Json(json!({ "ok": true })))
}

async fn reset_two_factor(State(app): State<App>, _: Admin, UrlPath(id): UrlPath<i64>) -> Reply {
    app.auth.switch_off_two_factor(id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn users(State(app): State<App>, Manager(me): Manager) -> Reply {
    let mut all = Vec::new();
    for user in app.auth.users()? {
        // A GM links characters and needs no more than this. The rest is for the admin.
        let mut row = if me.admin { json!(user) } else { json!({ "id": user.id, "name": user.name, "gm": user.gm, "admin": user.admin }) };
        row["characters"] = json!(app.store.linked_characters(user.id)?);
        all.push(row);
    }
    Ok(Json(json!(all)))
}

#[derive(Deserialize)]
struct Role { gm: bool }

async fn set_role(State(app): State<App>, _: Admin, UrlPath(id): UrlPath<i64>, Json(b): Json<Role>) -> Reply {
    app.auth.set_gm(id, b.gm)?;
    Ok(Json(json!({ "ok": true })))
}

async fn characters(State(app): State<App>, _: Manager) -> Reply {
    Ok(Json(json!(app.store.characters()?)))
}

#[derive(Deserialize)]
struct Characters { ids: Vec<i64> }

async fn link_characters(State(app): State<App>, _: Manager, UrlPath(id): UrlPath<i64>, Json(b): Json<Characters>) -> Reply {
    if !app.auth.users()?.iter().any(|u| u.id == id) {
        return Err(fail(StatusCode::BAD_REQUEST, "player not found"));
    }
    app.store.link_characters(id, &b.ids)?;
    Ok(Json(json!({ "ok": true })))
}

async fn add_user(State(app): State<App>, _: Admin, Json(b): Json<Credentials>) -> Reply {
    let id = app.auth.create_user(&b.name, &b.password, false).await?;
    // The number of a deleted account can be used again; never take over its characters or notes.
    app.store.forget_user(id)?;
    Ok(Json(json!({ "id": id })))
}

async fn remove_user(State(app): State<App>, _: Admin, UrlPath(id): UrlPath<i64>) -> Reply {
    app.auth.delete_player(id)?;
    app.store.forget_user(id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn campaigns(State(app): State<App>, Member(user): Member) -> Reply {
    Ok(Json(json!(if viewer(&user) == Viewer::Gm { app.store.campaigns()? } else { app.store.player_campaigns(user.id)? })))
}

async fn add_campaign(State(app): State<App>, _: Gm, Json(b): Json<Name>) -> Reply {
    Ok(Json(json!({ "id": app.store.create_campaign(&b.name)? })))
}

async fn rename_campaign(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<Name>) -> Reply {
    app.store.rename_campaign(c, &b.name)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_campaign(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>) -> Reply {
    for image in app.store.delete_campaign(c)? {
        // The campaign is gone either way; a leftover file only costs space.
        if let Err(e) = std::fs::remove_file(app.images.join(&image)) {
            eprintln!("could not remove picture {image}: {e}");
        }
    }
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct GraphQuery {
    /// Lets the GM see exactly what players get.
    #[serde(default)]
    player: bool,
    character: Option<i64>,
}

async fn graph(State(app): State<App>, Member(user): Member, UrlPath(c): UrlPath<i64>, Query(q): Query<GraphQuery>) -> Reply {
    let real = viewer(&user);
    if let Some(character) = q.character {
        if real != Viewer::Gm {
            return Err(fail(StatusCode::FORBIDDEN, "only the GM can do that"));
        }
        return Ok(Json(json!(app.store.character_graph(c, character)?)));
    }
    if real == Viewer::Player {
        let (graph, own) = app.store.player_graph(c, user.id)?;
        let mut answer = json!(graph);
        answer["own"] = json!(own);
        // Tells an open page that its role has changed.
        answer["gm"] = json!(user.gm);
        return Ok(Json(answer));
    }
    if q.player {
        return Ok(Json(json!(app.store.graph(c, Viewer::Player)?)));
    }
    let mut answer = json!(app.store.gm_graph(c, user.id)?);
    answer["gm"] = json!(true);
    Ok(Json(answer))
}

#[derive(Deserialize)]
struct Active { active: bool }

async fn switch_folder(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<Active>) -> Reply {
    app.store.set_folder_active(c, id, b.active)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Chosen { ids: String }

async fn export_campaign(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>) -> Reply<Response> {
    send_export(app, vec![c]).await
}

async fn export_chosen(State(app): State<App>, _: Gm, Query(q): Query<Chosen>) -> Reply<Response> {
    let ids = q.ids.split(',').filter(|s| !s.is_empty()).map(str::parse).collect::<Result<Vec<i64>, _>>();
    send_export(app, ids.map_err(|_| fail(StatusCode::BAD_REQUEST, "that list of campaigns is not valid"))?).await
}

async fn send_export(app: App, campaigns: Vec<i64>) -> Reply<Response> {
    let (name, file) = tokio::task::spawn_blocking(move || bundle::write(&app, &campaigns)).await.map_err(anyhow::Error::from)??;
    let size = file.metadata().map_err(anyhow::Error::from)?.len();
    let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { ' ' }).collect();
    let safe = safe.split_whitespace().collect::<Vec<_>>().join("-");
    let safe = if safe.is_empty() { "campaign" } else { &safe };
    let chunks = futures_util::stream::try_unfold(tokio::fs::File::from_std(file), |mut file| async move {
        let mut chunk = vec![0; 64 * 1024];
        let n = tokio::io::AsyncReadExt::read(&mut file, &mut chunk).await?;
        chunk.truncate(n);
        Ok::<_, std::io::Error>((n > 0).then_some((chunk, file)))
    });
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream".to_owned()),
        (header::CONTENT_LENGTH, size.to_string()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{safe}.cognicon\"")),
    ];
    Ok((headers, axum::body::Body::from_stream(chunks)).into_response())
}

async fn import_campaign(State(app): State<App>, _: Gm, body: axum::body::Body) -> Reply {
    use futures_util::StreamExt;
    use tokio::io::AsyncWriteExt;
    let mut file = tokio::fs::File::from_std(tempfile::tempfile().map_err(anyhow::Error::from)?);
    let (mut chunks, mut size) = (body.into_data_stream(), 0);
    while let Some(chunk) = chunks.next().await {
        let chunk = chunk.map_err(|_| fail(StatusCode::BAD_REQUEST, "the upload was interrupted"))?;
        size += chunk.len() as u64;
        if size > bundle::MAX_FILE {
            return Err(fail(StatusCode::PAYLOAD_TOO_LARGE, "campaign files can be up to 4 GB"));
        }
        file.write_all(&chunk).await.map_err(anyhow::Error::from)?;
    }
    file.flush().await.map_err(anyhow::Error::from)?;
    let file = file.into_std().await;
    let ids = tokio::task::spawn_blocking(move || bundle::read(&app, file)).await.map_err(anyhow::Error::from)??;
    Ok(Json(json!({ "ids": ids })))
}

async fn add_entity(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<EntityInput>) -> Reply {
    Ok(Json(json!({ "id": app.store.create_entity(c, &b)? })))
}

async fn edit_entity(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<EntityInput>) -> Reply {
    app.store.update_entity(c, id, &b)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_entity(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply {
    app.store.delete_entity(c, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn move_entity(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<Position>) -> Reply {
    app.store.move_entity(c, id, b.x, b.y)?;
    Ok(Json(json!({ "ok": true })))
}

async fn set_relation(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<RelationInput>) -> Reply {
    app.store.set_relation(c, &b)?;
    Ok(Json(json!({ "ok": true })))
}

async fn set_visibility(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<VisibilityInput>) -> Reply {
    app.store.set_visibility(c, &b)?;
    Ok(Json(json!({ "ok": true })))
}

/// The characters someone can decide for, when they want to do so for `from`.
fn speaks_for(app: &App, user: &User, c: i64, from: i64) -> Result<Vec<i64>, Failure> {
    if viewer(user) == Viewer::Gm {
        app.store.character_graph(c, from)?;
        return Ok(vec![from]);
    }
    Ok(app.store.player_graph(c, user.id)?.1.unwrap_or_default())
}

async fn remove_stance(State(app): State<App>, Member(user): Member, UrlPath((c, from, to)): UrlPath<(i64, i64, i64)>) -> Reply {
    app.store.remove_stance(c, &speaks_for(&app, &user, c, from)?, from, to)?;
    Ok(Json(json!({ "ok": true })))
}

/// Players decide for their own characters. The GM can do it in the player view of a character.
async fn set_stance(State(app): State<App>, Member(user): Member, UrlPath(c): UrlPath<i64>, Json(b): Json<StanceInput>) -> Reply {
    let own = speaks_for(&app, &user, c, b.from)?;
    app.store.set_stance(c, &own, &b)?;
    Ok(Json(json!({ "ok": true })))
}

/// Notes belong to accounts, which only the hosted version has.
async fn add_note(State(app): State<App>, Member(user): Member, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<NoteInput>) -> Reply {
    if matches!(app.mode, Mode::Local { .. }) || user.gm {
        return Err(fail(StatusCode::NOT_FOUND, "not found"));
    }
    Ok(Json(json!({ "id": app.store.add_note(c, id, user.id, &user.name, &b)? })))
}

async fn edit_note(State(app): State<App>, Member(user): Member, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<NoteInput>) -> Reply {
    app.store.edit_note(c, id, user.id, &b)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_note(State(app): State<App>, Member(user): Member, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply {
    app.store.delete_note(c, id, (viewer(&user) != Viewer::Gm).then_some(user.id))?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_relation(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply {
    app.store.delete_relation(c, id)?;
    Ok(Json(json!({ "ok": true })))
}

/// Type is decided by content, never by file name.
fn image_type(bytes: &[u8]) -> Option<(&'static str, &'static str)> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some(("png", "image/png")),
        [0xFF, 0xD8, 0xFF, ..] => Some(("jpg", "image/jpeg")),
        [b'G', b'I', b'F', b'8', ..] => Some(("gif", "image/gif")),
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => Some(("webp", "image/webp")),
        [_, _, _, _, b'f', b't', b'y', b'p', b'a', b'v', b'i', b'f', ..] => Some(("avif", "image/avif")),
        _ if std::str::from_utf8(bytes).is_ok_and(|s| s.contains("<svg")) => Some(("svg", "image/svg+xml")),
        _ => None,
    }
}

/// Returns the stored name, or nothing if this is not an accepted picture.
fn store_image(app: &App, bytes: &[u8]) -> Result<Option<String>> {
    let Some((extension, _)) = image_type(bytes).filter(|_| bytes.len() <= MAX_IMAGE) else { return Ok(None) };
    let name = format!("{}.{extension}", auth::hex(&Sha256::digest(bytes)));
    let path = app.images.join(&name);
    if !path.exists() {
        std::fs::write(path, bytes)?;
    }
    Ok(Some(name))
}

fn save_image(app: &App, campaign: i64, id: i64, bytes: &[u8]) -> Result<bool> {
    let Some(name) = store_image(app, bytes)? else { return Ok(false) };
    app.store.set_image(campaign, id, Some(&name))?;
    Ok(true)
}

async fn upload_image(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, body: Bytes) -> Reply {
    if !save_image(&app, c, id, &body)? {
        return Err(fail(StatusCode::BAD_REQUEST, "use a PNG, JPG, WebP, GIF, AVIF or SVG image up to 10 MB"));
    }
    Ok(Json(json!({ "ok": true })))
}

async fn image(State(app): State<App>, Member(user): Member, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply<Response> {
    let missing = || fail(StatusCode::NOT_FOUND, "no image");
    let graph = if viewer(&user) == Viewer::Gm { app.store.graph(c, Viewer::Gm)? } else { app.store.player_graph(c, user.id)?.0 };
    let name = graph.entities.into_iter().find(|e| e.id == id).and_then(|e| e.image).ok_or_else(missing)?;
    let bytes = std::fs::read(app.images.join(name)).map_err(|_| missing())?;
    let (_, mime) = image_type(&bytes).ok_or_else(missing)?;
    let headers = [
        (header::CONTENT_TYPE, mime),
        (header::CACHE_CONTROL, "private, max-age=3600"),
        // An SVG opened directly must not run scripts.
        (header::CONTENT_SECURITY_POLICY, "default-src 'none'; style-src 'unsafe-inline'; sandbox"),
    ];
    Ok((headers, bytes).into_response())
}

/// The hosted server never lets the browser choose a path on its disk.
fn foundry_root(app: &App, asked: Option<PathBuf>) -> Reply<PathBuf> {
    match &app.mode {
        Mode::Hosted { foundry, .. } => foundry.clone(),
        Mode::Local { .. } => asked,
    }
    .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "no Foundry folder is set"))
}

/// The admin keeps the import without the GM role, but only for campaigns they can see.
fn may_import_into(app: &App, user: &User, campaign: i64) -> Result<(), Failure> {
    if viewer(user) == Viewer::Gm || app.store.player_campaigns(user.id)?.iter().any(|c| c.id == campaign) {
        return Ok(());
    }
    Err(fail(StatusCode::BAD_REQUEST, "that campaign does not exist"))
}

async fn worlds(State(app): State<App>, _: Manager, Query(q): Query<FolderQuery>) -> Reply {
    let root = foundry_root(&app, q.path)?;
    let found = tokio::task::spawn_blocking(move || foundry::list_worlds(&root)).await.map_err(anyhow::Error::from)??;
    Ok(Json(json!(found)))
}

async fn import(State(app): State<App>, Manager(user): Manager, UrlPath(c): UrlPath<i64>, Json(b): Json<Import>) -> Reply {
    may_import_into(&app, &user, c)?;
    let root = foundry_root(&app, b.path)?;
    let result = tokio::task::spawn_blocking(move || -> Result<Value> {
        let mut world = foundry::read_world(&root, &b.world)?;
        let left_out = narrow(&app, c, &mut world, b.only)?;
        let ids = app.store.import_world(c, &world)?;
        app.store.remember_skipped(c, &left_out)?;
        let mut images = 0;
        for e in &world.entities {
            // Prefer the portrait; fall back to the token.
            let bytes = [&e.image, &e.token].into_iter().flatten()
                .find_map(|p| std::fs::read(foundry::resolve_image(&root, p)?).ok());
            if let Some(bytes) = bytes {
                images += save_image(&app, c, ids[&e.id], &bytes)? as usize;
            }
        }
        Ok(json!({ "entities": world.entities.len(), "folders": world.folders.len(), "images": images }))
    })
    .await
    .map_err(anyhow::Error::from)??;
    Ok(Json(result))
}

async fn asset(mime: &'static str, bytes: &'static [u8]) -> Response {
    ([(header::CONTENT_TYPE, mime)], bytes).into_response()
}

/// The desktop window opens this once to receive its cookie.
async fn unlock(State(app): State<App>, UrlPath(given): UrlPath<String>) -> Reply<Response> {
    match &app.mode {
        Mode::Local { token } if bool::from(given.as_bytes().ct_eq(token.as_bytes())) => Ok((
            [(header::SET_COOKIE, format!("{LOCAL_COOKIE}={token}; Path=/; HttpOnly; SameSite=Strict"))],
            axum::response::Redirect::to("/"),
        )
            .into_response()),
        _ => Err(fail(StatusCode::NOT_FOUND, "not found")),
    }
}

#[derive(Deserialize)]
struct LiveImport { url: Option<String>, user: String, password: String, only: Option<HashSet<String>> }

/// Reduces a world to what the GM chose. Returns the ids left out.
fn narrow(app: &App, campaign: i64, world: &mut foundry::WorldData, only: Option<HashSet<String>>) -> Result<Vec<String>> {
    // What the GM moved no longer needs its Foundry folder, so that is not recreated for it.
    let known = app.store.import_state(campaign)?;
    for e in world.entities.iter_mut().filter(|e| known.moved.contains(&e.id)) {
        e.folder = None;
    }
    for f in world.folders.iter_mut().filter(|f| known.moved_folders.contains(&f.id)) {
        f.parent = None;
    }
    Ok(only.map(|only| world.select(&only)).unwrap_or_default())
}

/// Lists what an import would find, without changing anything.
fn preview(app: &App, campaign: i64, world: &foundry::WorldData) -> Result<Value> {
    let known = app.store.import_state(campaign)?;
    let entities: Vec<Value> = world.entities.iter().map(|e| {
        let kind = known.present.get(&e.id);
        let status = if kind.is_some() { "present" } else if known.skipped.contains(&e.id) { "skipped" } else { "new" };
        json!({ "id": e.id, "name": e.name, "kind": kind.unwrap_or(&e.kind), "item": e.kind == foundry::Kind::Item, "folder": e.folder, "status": status })
    }).collect();
    Ok(json!({ "folders": world.folders, "entities": entities }))
}

async fn preview_folder(State(app): State<App>, Manager(user): Manager, UrlPath(c): UrlPath<i64>, Json(b): Json<Import>) -> Reply {
    may_import_into(&app, &user, c)?;
    let root = foundry_root(&app, b.path)?;
    let found = tokio::task::spawn_blocking(move || preview(&app, c, &foundry::read_world(&root, &b.world)?));
    Ok(Json(found.await.map_err(anyhow::Error::from)??))
}

/// As with folders, the hosted server only contacts the address set by its owner.
fn live_address(app: &App, asked: Option<String>) -> Reply<String> {
    match &app.mode {
        Mode::Hosted { foundry_url, .. } => foundry_url.clone(),
        Mode::Local { .. } => asked,
    }
    .ok_or_else(|| fail(StatusCode::BAD_REQUEST, "no Foundry address is set"))
}

async fn preview_live(State(app): State<App>, Manager(user): Manager, UrlPath(c): UrlPath<i64>, Json(b): Json<LiveImport>) -> Reply {
    may_import_into(&app, &user, c)?;
    let url = live_address(&app, b.url)?;
    let world = live::Live::login(&url, &b.user, &b.password).await?.world().await?;
    Ok(Json(preview(&app, c, &world)?))
}

#[derive(Deserialize)]
struct NewFolder { name: String, parent: Option<i64> }
#[derive(Deserialize)]
struct Move { ids: Vec<i64>, folder: Option<i64> }

async fn add_folder(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<NewFolder>) -> Reply {
    Ok(Json(json!({ "id": app.store.create_folder(c, &b.name, b.parent)? })))
}

async fn move_to_folder(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<Move>) -> Reply {
    app.store.move_to_folder(c, &b.ids, b.folder)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct Place { what: Branch, ids: Vec<i64>, parent: Option<i64>, anchor: Option<Anchor> }
#[derive(Deserialize)]
struct Sort { folder: Option<i64> }

async fn place(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<Place>) -> Reply {
    app.store.place(c, b.what, &b.ids, b.parent, b.anchor)?;
    Ok(Json(json!({ "ok": true })))
}

async fn sort_folder(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<Sort>) -> Reply {
    app.store.sort_folder(c, b.folder)?;
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct CategoryInput { name: String, color: String }

async fn add_category(State(app): State<App>, _: Gm, UrlPath(c): UrlPath<i64>, Json(b): Json<CategoryInput>) -> Reply {
    Ok(Json(json!({ "id": app.store.create_category(c, &b.name, &b.color)? })))
}

async fn edit_category(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<CategoryInput>) -> Reply {
    app.store.update_category(c, id, &b.name, &b.color)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_category(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply {
    app.store.delete_category(c, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn rename_folder(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>, Json(b): Json<Name>) -> Reply {
    app.store.rename_folder(c, id, &b.name)?;
    Ok(Json(json!({ "ok": true })))
}

async fn remove_folder(State(app): State<App>, _: Gm, UrlPath((c, id)): UrlPath<(i64, i64)>) -> Reply {
    app.store.delete_folder(c, id)?;
    Ok(Json(json!({ "ok": true })))
}

async fn import_live(State(app): State<App>, Manager(user): Manager, UrlPath(c): UrlPath<i64>, Json(b): Json<LiveImport>) -> Reply {
    may_import_into(&app, &user, c)?;
    let url = live_address(&app, b.url)?;
    let live = live::Live::login(&url, &b.user, &b.password).await?;
    let mut world = live.world().await?;
    let left_out = narrow(&app, c, &mut world, b.only)?;
    let paths = world.entities.iter().flat_map(|e| [&e.image, &e.token]).flatten().cloned().collect();
    let pictures = live.images(paths, MAX_IMAGE).await;
    let ids = app.store.import_world(c, &world)?;
    app.store.remember_skipped(c, &left_out)?;
    let mut images = 0;
    for e in &world.entities {
        if let Some(bytes) = [&e.image, &e.token].into_iter().flatten().find_map(|p| pictures.get(p)) {
            images += save_image(&app, c, ids[&e.id], bytes)? as usize;
        }
    }
    Ok(Json(json!({ "entities": world.entities.len(), "folders": world.folders.len(), "images": images })))
}

async fn robots() -> &'static str {
    "User-agent: *\nDisallow: /\n"
}

pub fn app(state: App) -> Router {
    Router::new()
        .route("/", get(|| async { Html(include_str!("../web/index.html")) }))
        .route("/app.js", get(|| asset("text/javascript", include_bytes!("../web/app.js"))))
        .route("/style.css", get(|| asset("text/css", include_bytes!("../web/style.css"))))
        .route("/cytoscape.js", get(|| asset("text/javascript", include_bytes!("../web/vendor/cytoscape.js"))))
        .route("/cinzel.woff2", get(|| asset("font/woff2", include_bytes!("../web/vendor/cinzel.woff2"))))
        .route("/nunito.woff2", get(|| asset("font/woff2", include_bytes!("../web/vendor/nunito.woff2"))))
        .route("/nunito-bold.woff2", get(|| asset("font/woff2", include_bytes!("../web/vendor/nunito-bold.woff2"))))
        .route("/nunito-cyrillic.woff2", get(|| asset("font/woff2", include_bytes!("../web/vendor/nunito-cyrillic.woff2"))))
        .route("/nunito-cyrillic-bold.woff2", get(|| asset("font/woff2", include_bytes!("../web/vendor/nunito-cyrillic-bold.woff2"))))
        .route("/icon.png", get(|| asset("image/png", include_bytes!("../web/icon.png"))))
        .route("/licenses.txt", get(|| asset("text/plain; charset=utf-8", include_bytes!("../web/licenses.txt"))))
        .route("/lang/{file}", get(language))
        .route("/unlock/{token}", get(unlock))
        .route("/robots.txt", get(robots))
        .route("/api/state", get(self::state))
        .route("/api/setup", post(setup))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/2fa/enroll", post(enroll))
        .route("/api/2fa/confirm", post(confirm))
        .route("/api/users", get(users).post(add_user))
        .route("/api/users/{id}", delete(remove_user))
        .route("/api/users/{id}/password", put(reset_password))
        .route("/api/users/{id}/role", put(set_role))
        .route("/api/users/{id}/characters", put(link_characters))
        .route("/api/characters", get(characters))
        .route("/api/users/{id}/2fa", delete(reset_two_factor))
        .route("/api/password", post(change_password))
        .route("/api/2fa/disable", post(two_factor_off))
        .route("/api/campaigns", get(campaigns).post(add_campaign))
        .route("/api/campaigns/{c}/graph", get(graph))
        .route("/api/campaigns/export", get(export_chosen))
        .route("/api/campaigns/{c}/folders", post(add_folder))
        .route("/api/campaigns/{c}/move", post(move_to_folder))
        .route("/api/campaigns/{c}/place", post(place))
        .route("/api/campaigns/{c}/categories", post(add_category))
        .route("/api/campaigns/{c}/categories/{id}", put(edit_category).delete(remove_category))
        .route("/api/campaigns/{c}/sort", post(sort_folder))
        .route("/api/campaigns/import-file", post(import_campaign))
        .route("/api/campaigns/{c}", put(rename_campaign).delete(remove_campaign))
        .route("/api/campaigns/{c}/export", get(export_campaign))
        .route("/api/campaigns/{c}/folders/{id}/active", put(switch_folder))
        .route("/api/campaigns/{c}/import", post(import))
        .route("/api/campaigns/{c}/import-live", post(import_live))
        .route("/api/campaigns/{c}/import/preview", post(preview_folder))
        .route("/api/campaigns/{c}/import-live/preview", post(preview_live))
        .route("/api/campaigns/{c}/folders/{id}", put(rename_folder).delete(remove_folder))
        .route("/api/campaigns/{c}/entities", post(add_entity))
        .route("/api/campaigns/{c}/entities/{id}", put(edit_entity).delete(remove_entity))
        .route("/api/campaigns/{c}/entities/{id}/position", put(move_entity))
        .route("/api/campaigns/{c}/entities/{id}/image", get(image).put(upload_image))
        .route("/api/campaigns/{c}/relations", post(set_relation))
        .route("/api/campaigns/{c}/entities/{id}/notes", post(add_note))
        .route("/api/campaigns/{c}/notes/{id}", put(edit_note).delete(remove_note))
        .route("/api/campaigns/{c}/stance", post(set_stance))
        .route("/api/campaigns/{c}/stance/{from}/{to}", delete(remove_stance))
        .route("/api/campaigns/{c}/visibility", put(set_visibility))
        .route("/api/campaigns/{c}/relations/{id}", delete(remove_relation))
        .route("/api/foundry/worlds", get(worlds))
        .layer(DefaultBodyLimit::max(MAX_IMAGE))
        .layer(middleware::from_fn(guard))
        .with_state(state)
}
