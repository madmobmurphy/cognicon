// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Accounts, sessions, two-factor codes and login throttling.
use anyhow::{anyhow, ensure, Result};
use argon2::password_hash::{phc::PasswordHash, PasswordHasher, PasswordVerifier};
use argon2::{Algorithm, Argon2, Params, Version};
use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::IpAddr;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use totp_rs::{Builder, Secret, Totp};

const SESSION_SECONDS: i64 = 7 * 24 * 3600;
const WINDOW: Duration = Duration::from_secs(15 * 60);
const MAX_PER_ADDRESS: usize = 8;
/// Backstop against guessing one account from many addresses.
const MAX_PER_ACCOUNT: usize = 100;

#[derive(Debug, Clone, Serialize)]
pub struct User {
    pub id: i64,
    pub name: String,
    /// The first account. It manages the others and can never be deleted.
    pub admin: bool,
    /// Has the GM role, which the admin gives and takes. Needs two-factor login to count.
    pub gm: bool,
    pub two_factor: bool,
    /// The GM set this password, so the player must choose their own first.
    pub must_change: bool,
}

#[derive(Debug, PartialEq)]
pub enum Login {
    Ok(String),
    NeedCode,
    Denied,
    Throttled,
}

pub struct Auth {
    db: Mutex<Connection>,
    failures: Mutex<HashMap<String, Vec<Instant>>>,
    dummy_hash: String,
    /// Each hash uses 64 MiB, so only a few may run at once.
    hashing: tokio::sync::Semaphore,
}

pub fn random_token() -> Result<String> {
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes).map_err(|e| anyhow!("no secure randomness: {e}"))?;
    Ok(hex(&bytes))
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn digest(token: &str) -> String {
    hex(&Sha256::digest(token.as_bytes()))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn argon() -> Argon2<'static> {
    let params = Params::new(64 * 1024, 3, 1, None).expect("valid Argon2 parameters");
    Argon2::new(Algorithm::Argon2id, Version::V0x13, params)
}

fn hash(password: &str) -> Result<String> {
    Ok(argon().hash_password(password.as_bytes()).map_err(|e| anyhow!("{e}"))?.to_string())
}

fn verify(password: &str, stored: &str) -> bool {
    PasswordHash::new(stored).is_ok_and(|h| argon().verify_password(password.as_bytes(), &h).is_ok())
}

fn totp(secret: &str, name: &str) -> Result<Totp> {
    Builder::new()
        .with_secret(Secret::try_from_base32(secret).map_err(|e| anyhow!("{e}"))?)
        .with_account_name(name)
        .with_issuer(Some("Cognicon"))
        .build()
        .map_err(|e| anyhow!("{e}"))
}

/// The current code for a secret, as an authenticator app would show it.
pub fn code_now(secret: &str) -> Result<String> {
    Ok(totp(secret, "user")?.generate_current().to_string())
}

fn check_password(password: &str) -> Result<()> {
    ensure!((12..=200).contains(&password.chars().count()), "the password must be at least 12 characters");
    Ok(())
}

fn check_account(name: &str, password: &str) -> Result<()> {
    let n = name.chars().count();
    ensure!((1..=40).contains(&n) && !name.contains(':'), "the name must be 1 to 40 characters, without a colon");
    check_password(password)
}

impl Auth {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;
             CREATE TABLE IF NOT EXISTS users(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE,
               hash TEXT NOT NULL, gm INTEGER NOT NULL, totp TEXT, pending_totp TEXT, last_step INTEGER NOT NULL DEFAULT 0);
             CREATE TABLE IF NOT EXISTS sessions(token TEXT PRIMARY KEY,
               user INTEGER NOT NULL REFERENCES users(id) ON DELETE CASCADE, expires INTEGER NOT NULL);",
        )?;
        // Added in 0.9. Existing accounts keep working with the password they have.
        let current: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('users') WHERE name='must_change')", [], |r| r.get(0))?;
        if !current {
            db.execute_batch("ALTER TABLE users ADD COLUMN must_change INTEGER NOT NULL DEFAULT 0")?;
        }
        // Added in 0.12. The column `gm` marks the admin, `game_master` who has the GM role.
        let current: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info('users') WHERE name='game_master')", [], |r| r.get(0))?;
        if !current {
            db.execute_batch("BEGIN; ALTER TABLE users ADD COLUMN game_master INTEGER NOT NULL DEFAULT 0; UPDATE users SET game_master=gm; COMMIT;")?;
        }
        Ok(Self {
            db: Mutex::new(db),
            failures: Mutex::default(),
            dummy_hash: hash("no such account")?,
            hashing: tokio::sync::Semaphore::new(4),
        })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn has_users(&self) -> Result<bool> {
        Ok(self.db().query_row("SELECT EXISTS(SELECT 1 FROM users)", [], |r| r.get(0))?)
    }

    pub async fn create_user(&self, name: &str, password: &str, admin: bool) -> Result<i64> {
        let name = name.trim();
        check_account(name, password)?;
        let hash = self.hash(password).await?;
        let db = self.db();
        // The first account and only the first is created by setup.
        let sql = if admin {
            "INSERT INTO users(name,hash,gm,game_master) SELECT ?1,?2,1,1 WHERE NOT EXISTS(SELECT 1 FROM users)"
        } else {
            "INSERT INTO users(name,hash,gm,must_change) VALUES(?1,?2,0,1)"
        };
        let added = db.execute(sql, params![name, hash]).map_err(|_| anyhow!("that name is already taken"))?;
        ensure!(added == 1, "setup is already done");
        Ok(db.last_insert_rowid())
    }

    pub fn users(&self) -> Result<Vec<User>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,name,gm,totp IS NOT NULL,must_change,game_master FROM users ORDER BY name")?;
        let rows = q.query_map([], |r| Ok(User { id: r.get(0)?, name: r.get(1)?, admin: r.get(2)?, two_factor: r.get(3)?, must_change: r.get(4)?, gm: r.get(5)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_player(&self, id: i64) -> Result<()> {
        ensure!(self.db().execute("DELETE FROM users WHERE id=?1 AND gm=0", [id])? == 1, "player not found");
        Ok(())
    }

    async fn hash(&self, password: &str) -> Result<String> {
        let _permit = self.hashing.acquire().await?;
        let password = password.to_owned();
        tokio::task::spawn_blocking(move || hash(&password)).await?
    }

    async fn verify(&self, password: &str, stored: String) -> Result<bool> {
        if password.len() > 1000 {
            return Ok(false);
        }
        let _permit = self.hashing.acquire().await?;
        let password = password.to_owned();
        Ok(tokio::task::spawn_blocking(move || verify(&password, &stored)).await?)
    }

    pub async fn password_is(&self, user: i64, password: &str) -> Result<bool> {
        let stored = self.db().query_row("SELECT hash FROM users WHERE id=?1", [user], |r| r.get(0))?;
        self.verify(password, stored).await
    }

    /// Sets a password for a player and logs them out everywhere.
    pub async fn reset_password(&self, id: i64, password: &str) -> Result<()> {
        check_password(password)?;
        let hash = self.hash(password).await?;
        let mut db = self.db();
        let tx = db.transaction()?;
        let found = tx.execute("UPDATE users SET hash=?2,must_change=1 WHERE id=?1 AND gm=0", params![id, hash])?;
        ensure!(found == 1, "player not found");
        tx.execute("DELETE FROM sessions WHERE user=?1", [id])?;
        Ok(tx.commit()?)
    }

    /// Sets someone's own password. Only the session that asked for it stays logged in.
    pub async fn change_password(&self, user: i64, password: &str, session: &str) -> Result<()> {
        check_password(password)?;
        ensure!(!self.password_is(user, password).await?, "choose a password different from the current one");
        let hash = self.hash(password).await?;
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("UPDATE users SET hash=?2,must_change=0 WHERE id=?1", params![user, hash])?;
        tx.execute("DELETE FROM sessions WHERE user=?1 AND token<>?2", params![user, digest(session)])?;
        Ok(tx.commit()?)
    }

    pub fn set_gm(&self, id: i64, gm: bool) -> Result<()> {
        ensure!(self.db().execute("UPDATE users SET game_master=?2 WHERE id=?1", params![id, gm])? == 1, "player not found");
        Ok(())
    }

    /// Not for the admin, who always needs a second factor.
    pub fn switch_off_two_factor(&self, id: i64) -> Result<()> {
        let found = self.db().execute("UPDATE users SET totp=NULL,pending_totp=NULL WHERE id=?1 AND gm=0", [id])?;
        ensure!(found == 1, "player not found");
        Ok(())
    }

    fn blocked(&self, key: &str, max: usize) -> bool {
        let mut all = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        let Some(list) = all.get_mut(key) else { return false };
        list.retain(|t| t.elapsed() < WINDOW);
        list.len() >= max
    }

    pub fn throttled(&self, ip: IpAddr) -> bool {
        self.blocked(&address_key(ip), MAX_PER_ADDRESS)
    }

    pub fn fail(&self, ip: IpAddr, name: &str) {
        let mut all = self.failures.lock().unwrap_or_else(|e| e.into_inner());
        if all.len() > 10_000 {
            all.retain(|_, l| l.last().is_some_and(|t| t.elapsed() < WINDOW));
        }
        for key in [address_key(ip), format!("user:{}", digest(&name.trim().to_lowercase()))] {
            all.entry(key).or_default().push(Instant::now());
        }
    }

    pub async fn login(&self, ip: IpAddr, name: &str, password: &str, code: Option<&str>) -> Result<Login> {
        let account = format!("user:{}", digest(&name.trim().to_lowercase()));
        if self.throttled(ip) || self.blocked(&account, MAX_PER_ACCOUNT) {
            return Ok(Login::Throttled);
        }
        if password.len() > 1000 {
            return Ok(Login::Denied);
        }
        let row = self
            .db()
            .query_row("SELECT id,name,hash,totp FROM users WHERE name=?1", [name.trim()], |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, Option<String>>(3)?))
            })
            .optional()?;
        // Unknown names cost the same time as known ones.
        let stored = row.as_ref().map_or(self.dummy_hash.clone(), |r| r.2.clone());
        let correct = self.verify(password, stored).await?;
        let Some((id, name, _, secret)) = row.filter(|_| correct) else {
            self.fail(ip, name);
            return Ok(Login::Denied);
        };
        if let Some(secret) = secret {
            let Some(code) = code.filter(|c| !c.is_empty()) else { return Ok(Login::NeedCode) };
            if !self.use_code(id, &name, &secret, code)? {
                self.fail(ip, &name);
                return Ok(Login::Denied);
            }
        }
        Ok(Login::Ok(self.start_session(id)?))
    }

    /// Each time step is accepted once, so an observed code cannot be replayed.
    fn use_code(&self, id: i64, name: &str, secret: &str, code: &str) -> Result<bool> {
        let Some(step) = totp(secret, name)?.check_current(code.trim()) else { return Ok(false) };
        Ok(self.db().execute("UPDATE users SET last_step=?2 WHERE id=?1 AND last_step<?2", params![id, step as i64])? == 1)
    }

    pub fn start_session(&self, user: i64) -> Result<String> {
        let token = random_token()?;
        let db = self.db();
        db.execute("DELETE FROM sessions WHERE expires<?1", [now()])?;
        db.execute("INSERT INTO sessions VALUES(?1,?2,?3)", params![digest(&token), user, now() + SESSION_SECONDS])?;
        Ok(token)
    }

    pub fn session(&self, token: &str) -> Result<Option<User>> {
        Ok(self
            .db()
            .query_row(
                "SELECT u.id,u.name,u.gm,u.totp IS NOT NULL,u.must_change,u.game_master FROM sessions s JOIN users u ON u.id=s.user
                 WHERE s.token=?1 AND s.expires>?2",
                params![digest(token), now()],
                |r| Ok(User { id: r.get(0)?, name: r.get(1)?, admin: r.get(2)?, two_factor: r.get(3)?, must_change: r.get(4)?, gm: r.get(5)? }),
            )
            .optional()?)
    }

    pub fn end_session(&self, token: &str) -> Result<()> {
        self.db().execute("DELETE FROM sessions WHERE token=?1", [digest(token)])?;
        Ok(())
    }

    /// Returns the secret and a QR code (base64 PNG) for the authenticator app.
    pub fn enroll(&self, user: &User) -> Result<(String, String)> {
        ensure!(!user.two_factor, "two-factor login is already on");
        let secret = Secret::generate().to_base32();
        let qr = totp(&secret, &user.name)?.to_qr_base64().map_err(|e| anyhow!("{e}"))?;
        self.db().execute("UPDATE users SET pending_totp=?2 WHERE id=?1", params![user.id, secret])?;
        Ok((secret, qr))
    }

    pub fn confirm(&self, user: &User, code: &str) -> Result<bool> {
        let secret: Option<String> =
            self.db().query_row("SELECT pending_totp FROM users WHERE id=?1", [user.id], |r| r.get(0))?;
        let Some(secret) = secret else { return Ok(false) };
        if !self.use_code(user.id, &user.name, &secret, code)? {
            return Ok(false);
        }
        self.db().execute("UPDATE users SET totp=pending_totp,pending_totp=NULL WHERE id=?1", [user.id])?;
        Ok(true)
    }

    #[doc(hidden)]
    pub fn totp_secret_for_test(&self, name: &str) -> String {
        self.db().query_row("SELECT totp FROM users WHERE name=?1", [name], |r| r.get(0)).unwrap()
    }
}

/// IPv6 users control a whole /64, so count that as one address.
fn address_key(ip: IpAddr) -> String {
    match ip.to_canonical() {
        IpAddr::V4(v4) => format!("ip:{v4}"),
        IpAddr::V6(v6) => format!("ip:{:x?}", &v6.segments()[..4]),
    }
}
