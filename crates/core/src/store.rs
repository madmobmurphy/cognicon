// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Campaign storage. Everything a player may see is filtered here, not in the UI.
use crate::foundry::{Kind, WorldData};
use anyhow::{bail, ensure, Result};
use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Viewer {
    Gm,
    Player,
}

/// A player character and the campaign it belongs to.
#[derive(Debug, Clone, Serialize)]
pub struct Character {
    pub id: i64,
    pub name: String,
    pub campaign: i64,
    pub campaign_name: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct EntityInput {
    pub name: String,
    pub kind: Kind,
    /// One of the GM's own categories, shown instead of `kind`.
    pub category: Option<i64>,
    pub folder: Option<i64>,
    pub alignment: Option<String>,
    pub description: String,
    pub gm_notes: String,
    pub revealed: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RelationInput {
    pub from: i64,
    pub to: i64,
    /// -3 (hatred) to 3 (devotion): how `from` sees `to`.
    pub attitude: i64,
    pub label: String,
    pub gm_notes: String,
    pub revealed: bool,
    /// Together with `revealed`: also reveal both entries, as a relation needs them to show.
    pub reveal_entries: bool,
}

/// How a player says their character feels about someone.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct StanceInput {
    pub from: i64,
    pub to: i64,
    pub attitude: i64,
    pub label: String,
    /// Whether other players can see it. The GM always can.
    pub revealed: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct VisibilityInput {
    pub ids: Vec<i64>,
    pub revealed: bool,
    pub introduced: bool,
    pub audience: Option<Vec<i64>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Branch {
    Entry,
    Folder,
}

/// The neighbour that something is dropped next to.
#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Anchor {
    pub id: i64,
    pub after: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Campaign {
    pub id: i64,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Folder {
    pub id: i64,
    pub name: String,
    pub parent: Option<i64>,
    /// Switched-off folders stay in the list but leave the GM's map.
    pub active: bool,
}

/// A category the GM made, next to the built-in kinds.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Category {
    pub id: i64,
    pub name: String,
    /// As `#rrggbb`.
    pub color: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entity {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    pub category: Option<i64>,
    pub folder: Option<i64>,
    pub alignment: Option<String>,
    pub description: String,
    pub gm_notes: String,
    pub revealed: bool,
    /// Also shown to a character it has no relation with yet. What it feels for them
    /// stays back until their player has decided how they feel about it.
    pub introduced: bool,
    /// The only characters whose players may see it, or `None` for everyone.
    pub audience: Option<Vec<i64>>,
    pub image: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Relation {
    pub id: i64,
    pub from: i64,
    pub to: i64,
    pub attitude: i64,
    pub label: String,
    pub gm_notes: String,
    pub revealed: bool,
    /// Chosen by the player of `from`, who then always sees it.
    pub by_player: bool,
}

/// Something a player wrote about an entry.
#[derive(Debug, Clone, Serialize)]
pub struct Note {
    pub id: i64,
    pub entity: i64,
    pub author: String,
    pub text: String,
    /// Private notes are only for their author and the GM.
    pub public: bool,
    /// Whether the viewer wrote it.
    pub mine: bool,
    #[serde(skip)]
    user: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NoteInput {
    pub text: String,
    pub public: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Graph {
    pub categories: Vec<Category>,
    pub folders: Vec<Folder>,
    pub entities: Vec<Entity>,
    pub relations: Vec<Relation>,
    pub notes: Vec<Note>,
}

pub const FILE_FORMAT: &str = "cognicon-campaign";
const FILE_VERSION: u32 = 2;

/// A whole campaign as saved to a file. Ids only have meaning inside the file.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignFile {
    pub format: String,
    pub version: u32,
    pub name: String,
    #[serde(default)]
    pub categories: Vec<Category>,
    pub folders: Vec<ExportedFolder>,
    pub entities: Vec<ExportedEntity>,
    pub relations: Vec<ExportedRelation>,
    #[serde(default)]
    pub notes: Vec<ExportedNote>,
    /// Foundry ids that were deleted or left out.
    #[serde(default)]
    pub skipped: Vec<String>,
}

/// What a campaign already knows about Foundry entries.
#[derive(Debug, Clone, Default)]
pub struct ImportState {
    pub present: HashMap<String, Kind>,
    pub skipped: HashSet<String>,
    /// Entries the GM put in a folder, which then no longer follow Foundry's folders.
    pub moved: HashSet<String>,
    /// The same for folders the GM put elsewhere.
    pub moved_folders: HashSet<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedFolder {
    pub id: i64,
    pub name: String,
    pub parent: Option<i64>,
    pub active: bool,
    pub foundry_id: Option<String>,
    #[serde(default)]
    pub moved: bool,
    #[serde(default)]
    pub renamed: bool,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedEntity {
    pub id: i64,
    pub name: String,
    pub kind: Kind,
    #[serde(default)]
    pub category: Option<i64>,
    pub folder: Option<i64>,
    pub alignment: Option<String>,
    pub description: String,
    pub gm_notes: String,
    pub revealed: bool,
    #[serde(default)]
    pub introduced: bool,
    #[serde(default)]
    pub audience: Option<Vec<i64>>,
    pub image: Option<String>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub foundry_id: Option<String>,
    #[serde(default)]
    pub moved: bool,
    #[serde(default)]
    pub position: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedRelation {
    pub from: i64,
    pub to: i64,
    pub attitude: i64,
    pub label: String,
    pub gm_notes: String,
    pub revealed: bool,
    #[serde(default)]
    pub by_player: bool,
}

/// Accounts stay on their server, so a copied note only keeps the name of its author.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExportedNote {
    pub entity: i64,
    pub author: String,
    pub text: String,
    pub public: bool,
}

pub struct Store {
    db: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS campaigns(id INTEGER PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS folders(
  id INTEGER PRIMARY KEY, campaign INTEGER NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
  name TEXT NOT NULL, parent INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  active INTEGER NOT NULL DEFAULT 1, moved INTEGER NOT NULL DEFAULT 0, renamed INTEGER NOT NULL DEFAULT 0,
  position INTEGER, foundry_id TEXT, UNIQUE(campaign, foundry_id));
CREATE TABLE IF NOT EXISTS categories(
  id INTEGER PRIMARY KEY, campaign INTEGER NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
  name TEXT NOT NULL, color TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS entities(
  id INTEGER PRIMARY KEY, campaign INTEGER NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
  name TEXT NOT NULL, kind TEXT NOT NULL, folder INTEGER REFERENCES folders(id) ON DELETE SET NULL,
  alignment TEXT, description TEXT NOT NULL DEFAULT '', gm_notes TEXT NOT NULL DEFAULT '',
  revealed INTEGER NOT NULL DEFAULT 0, introduced INTEGER NOT NULL DEFAULT 0, limited INTEGER NOT NULL DEFAULT 0,
  image TEXT, x REAL, y REAL, moved INTEGER NOT NULL DEFAULT 0, position INTEGER,
  category INTEGER REFERENCES categories(id) ON DELETE SET NULL, foundry_id TEXT, UNIQUE(campaign, foundry_id));
CREATE TABLE IF NOT EXISTS relations(
  id INTEGER PRIMARY KEY, campaign INTEGER NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
  source INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
  target INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
  attitude INTEGER NOT NULL, label TEXT NOT NULL, gm_notes TEXT NOT NULL DEFAULT '',
  revealed INTEGER NOT NULL DEFAULT 0, by_player INTEGER NOT NULL DEFAULT 0, UNIQUE(source, target));
CREATE TABLE IF NOT EXISTS audience(
  entity INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
  character INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE, PRIMARY KEY(entity, character));
CREATE TABLE IF NOT EXISTS skipped(
  campaign INTEGER NOT NULL REFERENCES campaigns(id) ON DELETE CASCADE,
  foundry_id TEXT NOT NULL, PRIMARY KEY(campaign, foundry_id));
CREATE TABLE IF NOT EXISTS notes(
  id INTEGER PRIMARY KEY, entity INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE,
  user INTEGER, author TEXT NOT NULL, text TEXT NOT NULL, public INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS linked_users(user INTEGER PRIMARY KEY);
CREATE TABLE IF NOT EXISTS linked_characters(
  user INTEGER NOT NULL REFERENCES linked_users(user) ON DELETE CASCADE,
  entity INTEGER NOT NULL REFERENCES entities(id) ON DELETE CASCADE, PRIMARY KEY(user, entity));
";

fn kind_text(kind: Kind) -> &'static str {
    match kind {
        Kind::Player => "player",
        Kind::Npc => "npc",
        Kind::Enemy => "enemy",
        Kind::Item => "item",
    }
}

fn parse_kind(text: &str) -> Kind {
    match text {
        "player" => Kind::Player,
        "enemy" => Kind::Enemy,
        "item" => Kind::Item,
        _ => Kind::Npc,
    }
}

fn clean_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(!name.is_empty(), "a name is required");
    ensure!(name.chars().count() <= 200, "that name is too long");
    Ok(name)
}

fn check_note(n: &NoteInput) -> Result<&str> {
    let text = n.text.trim();
    ensure!(!text.is_empty(), "the note is empty");
    ensure!(text.chars().count() <= 4000, "that text is too long");
    Ok(text)
}

fn belongs(db: &Connection, table: &str, campaign: i64, id: i64) -> Result<()> {
    let sql = format!("SELECT 1 FROM {table} WHERE id=?1 AND campaign=?2");
    let found = db.query_row(&sql, [id, campaign], |_| Ok(())).optional()?;
    ensure!(found.is_some(), "not found in this campaign");
    Ok(())
}

fn check_category(name: &str, color: &str) -> Result<()> {
    ensure!(clean_name(name)?.chars().count() <= 40, "category names can have up to 40 characters");
    let digits = color.strip_prefix('#').unwrap_or("");
    ensure!(digits.len() == 6 && digits.bytes().all(|b| b.is_ascii_hexdigit()), "that colour is not valid");
    Ok(())
}

fn unused_category_name(db: &Connection, campaign: i64, name: &str, except: Option<i64>) -> Result<()> {
    let wanted = name.trim().to_lowercase();
    let mut q = db.prepare("SELECT name FROM categories WHERE campaign=?1 AND id IS NOT ?2")?;
    let names = q.query_map(params![campaign, except], |r| r.get(0))?.collect::<rusqlite::Result<Vec<String>>>()?;
    let taken = names.iter().any(|n| n.to_lowercase() == wanted)
        || ["player", "players", "npc", "npcs", "enemy", "enemies", "item", "items"].contains(&wanted.as_str());
    ensure!(!taken, "there is already a category with that name");
    Ok(())
}

/// Whether `folder` is `ancestor` or lies somewhere below it.
fn is_within(db: &Connection, folder: i64, ancestor: i64) -> Result<bool> {
    let sql = "WITH RECURSIVE up(id) AS (SELECT ?1 UNION SELECT f.parent FROM folders f JOIN up ON f.id=up.id WHERE f.parent IS NOT NULL)
               SELECT EXISTS(SELECT 1 FROM up WHERE id=?2)";
    Ok(db.query_row(sql, [folder, ancestor], |r| r.get(0))?)
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        let db = Connection::open(path)?;
        let columns = |table: &str| -> Result<HashSet<String>> {
            let mut q = db.prepare("SELECT name FROM pragma_table_info(?1)")?;
            let names = q.query_map([table], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(names)
        };
        let mut saved = false;
        for (version, table, column, kind) in [
            ("0.2", "folders", "active", "INTEGER NOT NULL DEFAULT 1"),
            ("0.5", "entities", "moved", "INTEGER NOT NULL DEFAULT 0"),
            ("0.6", "entities", "position", "INTEGER"),
            ("0.6", "folders", "moved", "INTEGER NOT NULL DEFAULT 0"),
            ("0.6", "folders", "position", "INTEGER"),
            ("0.7", "entities", "category", "INTEGER REFERENCES categories(id) ON DELETE SET NULL"),
            ("0.8", "folders", "renamed", "INTEGER NOT NULL DEFAULT 0"),
            ("0.11", "entities", "introduced", "INTEGER NOT NULL DEFAULT 0"),
            ("0.11", "entities", "limited", "INTEGER NOT NULL DEFAULT 0"),
            ("0.11", "relations", "by_player", "INTEGER NOT NULL DEFAULT 0"),
        ] {
            let existing = columns(table)?;
            if existing.is_empty() || existing.contains(column) {
                continue;
            }
            let backup = path.with_file_name(format!("campaigns-before-{version}.sqlite"));
            if !saved && !backup.exists() {
                db.execute("VACUUM INTO ?1", [backup.to_string_lossy()])?;
            }
            saved = true;
            db.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {column} {kind}"))?;
        }
        Self::setup(db)
    }

    pub fn in_memory() -> Result<Self> {
        Self::setup(Connection::open_in_memory()?)
    }

    fn setup(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON;")?;
        db.execute_batch(SCHEMA)?;
        Ok(Self { db: Mutex::new(db) })
    }

    fn db(&self) -> MutexGuard<'_, Connection> {
        self.db.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn create_campaign(&self, name: &str) -> Result<i64> {
        let db = self.db();
        db.execute("INSERT INTO campaigns(name) VALUES(?1)", [clean_name(name)?])?;
        Ok(db.last_insert_rowid())
    }

    pub fn rename_campaign(&self, id: i64, name: &str) -> Result<()> {
        let changed = self.db().execute("UPDATE campaigns SET name=?2 WHERE id=?1", params![id, clean_name(name)?])?;
        ensure!(changed == 1, "that campaign does not exist");
        Ok(())
    }

    /// Deletes a campaign with everything in it. Returns pictures that nothing uses any more.
    pub fn delete_campaign(&self, id: i64) -> Result<Vec<String>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let unused = tx
            .prepare(
                "SELECT DISTINCT image FROM entities WHERE campaign=?1 AND image IS NOT NULL
                 AND image NOT IN (SELECT image FROM entities WHERE campaign<>?1 AND image IS NOT NULL)",
            )?
            .query_map([id], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        ensure!(tx.execute("DELETE FROM campaigns WHERE id=?1", [id])? == 1, "that campaign does not exist");
        tx.commit()?;
        Ok(unused)
    }

    pub fn campaigns(&self) -> Result<Vec<Campaign>> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,name FROM campaigns ORDER BY name")?;
        let rows = q.query_map([], |r| Ok(Campaign { id: r.get(0)?, name: r.get(1)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn create_entity(&self, campaign: i64, e: &EntityInput) -> Result<i64> {
        let db = self.db();
        if let Some(folder) = e.folder {
            belongs(&db, "folders", campaign, folder)?;
        }
        if let Some(category) = e.category {
            belongs(&db, "categories", campaign, category)?;
        }
        db.execute(
            "INSERT INTO entities(campaign,name,kind,folder,alignment,description,gm_notes,revealed,category)
             VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![campaign, clean_name(&e.name)?, kind_text(e.kind), e.folder, e.alignment,
                e.description, e.gm_notes, e.revealed, e.category],
        )?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_entity(&self, campaign: i64, id: i64, e: &EntityInput) -> Result<()> {
        let db = self.db();
        belongs(&db, "entities", campaign, id)?;
        if let Some(folder) = e.folder {
            belongs(&db, "folders", campaign, folder)?;
        }
        if let Some(category) = e.category {
            belongs(&db, "categories", campaign, category)?;
        }
        db.execute(
            "UPDATE entities SET name=?2,kind=?3,folder=?4,alignment=?5,description=?6,gm_notes=?7,
             revealed=?8,category=?9,moved=moved OR folder IS NOT ?4,
             position=CASE WHEN folder IS ?4 THEN position END WHERE id=?1",
            params![id, clean_name(&e.name)?, kind_text(e.kind), e.folder, e.alignment,
                e.description, e.gm_notes, e.revealed, e.category],
        )?;
        Ok(())
    }

    pub fn move_entity(&self, campaign: i64, id: i64, x: f64, y: f64) -> Result<()> {
        ensure!(x.is_finite() && y.is_finite(), "invalid position");
        let db = self.db();
        belongs(&db, "entities", campaign, id)?;
        db.execute("UPDATE entities SET x=?2,y=?3 WHERE id=?1", params![id, x, y])?;
        Ok(())
    }

    pub fn set_image(&self, campaign: i64, id: i64, image: Option<&str>) -> Result<()> {
        let db = self.db();
        belongs(&db, "entities", campaign, id)?;
        db.execute("UPDATE entities SET image=?2 WHERE id=?1", params![id, image])?;
        Ok(())
    }

    pub fn delete_entity(&self, campaign: i64, id: i64) -> Result<()> {
        let db = self.db();
        belongs(&db, "entities", campaign, id)?;
        db.execute(
            "INSERT OR IGNORE INTO skipped SELECT campaign,foundry_id FROM entities WHERE id=?1 AND foundry_id IS NOT NULL",
            [id],
        )?;
        db.execute("DELETE FROM entities WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn create_category(&self, campaign: i64, name: &str, color: &str) -> Result<i64> {
        check_category(name, color)?;
        let db = self.db();
        unused_category_name(&db, campaign, name, None)?;
        db.execute("INSERT INTO categories(campaign,name,color) VALUES(?1,?2,?3)", params![campaign, name.trim(), color])?;
        Ok(db.last_insert_rowid())
    }

    pub fn update_category(&self, campaign: i64, id: i64, name: &str, color: &str) -> Result<()> {
        check_category(name, color)?;
        let db = self.db();
        belongs(&db, "categories", campaign, id)?;
        unused_category_name(&db, campaign, name, Some(id))?;
        db.execute("UPDATE categories SET name=?2,color=?3 WHERE id=?1", params![id, name.trim(), color])?;
        Ok(())
    }

    /// Its entries stay and go back to the kind they had before.
    pub fn delete_category(&self, campaign: i64, id: i64) -> Result<()> {
        let db = self.db();
        belongs(&db, "categories", campaign, id)?;
        db.execute("DELETE FROM categories WHERE id=?1", [id])?;
        Ok(())
    }

    pub fn create_folder(&self, campaign: i64, name: &str, parent: Option<i64>) -> Result<i64> {
        let db = self.db();
        if let Some(parent) = parent {
            belongs(&db, "folders", campaign, parent)?;
        }
        db.execute("INSERT INTO folders(campaign,name,parent) VALUES(?1,?2,?3)", params![campaign, clean_name(name)?, parent])?;
        Ok(db.last_insert_rowid())
    }

    /// Foundry imports keep a name the GM gave.
    pub fn rename_folder(&self, campaign: i64, id: i64, name: &str) -> Result<()> {
        let db = self.db();
        belongs(&db, "folders", campaign, id)?;
        db.execute("UPDATE folders SET renamed=renamed OR name<>?2,name=?2 WHERE id=?1", params![id, clean_name(name)?])?;
        Ok(())
    }

    /// Puts entries in a folder, or takes them out of theirs. Foundry imports respect this.
    pub fn move_to_folder(&self, campaign: i64, ids: &[i64], folder: Option<i64>) -> Result<()> {
        self.place(campaign, Branch::Entry, ids, folder, None)
    }

    /// Moves entries or folders under `parent`. With an anchor they go right next to it,
    /// otherwise they are listed by name after everything that was arranged by hand.
    pub fn place(&self, campaign: i64, what: Branch, ids: &[i64], parent: Option<i64>, anchor: Option<Anchor>) -> Result<()> {
        let (table, column) = match what {
            Branch::Entry => ("entities", "folder"),
            Branch::Folder => ("folders", "parent"),
        };
        let mut db = self.db();
        let tx = db.transaction()?;
        if let Some(parent) = parent {
            belongs(&tx, "folders", campaign, parent)?;
        }
        for id in ids {
            belongs(&tx, table, campaign, *id)?;
            if let (Branch::Folder, Some(parent)) = (what, parent) {
                ensure!(!is_within(&tx, parent, *id)?, "a folder cannot be moved into itself");
            }
            tx.execute(
                &format!("UPDATE {table} SET moved=moved OR {column} IS NOT ?2,{column}=?2,position=NULL WHERE id=?1"),
                params![id, parent],
            )?;
        }
        if let Some(anchor) = anchor {
            let mut order: Vec<i64> = tx
                .prepare(&format!("SELECT id FROM {table} WHERE campaign=?1 AND {column} IS ?2 ORDER BY position IS NULL,position,name COLLATE NOCASE"))?
                .query_map(params![campaign, parent], |r| r.get(0))?
                .collect::<rusqlite::Result<_>>()?;
            order.retain(|id| !ids.contains(id));
            let Some(at) = order.iter().position(|id| *id == anchor.id) else { bail!("that place no longer exists") };
            let at = at + usize::from(anchor.after);
            order.splice(at..at, ids.iter().copied());
            let mut update = tx.prepare(&format!("UPDATE {table} SET position=?2 WHERE id=?1"))?;
            for (position, id) in order.iter().enumerate() {
                update.execute(params![id, position as i64])?;
            }
        }
        tx.commit()?;
        Ok(())
    }

    /// Lists the direct contents of a folder, or the top level, by name again.
    pub fn sort_folder(&self, campaign: i64, folder: Option<i64>) -> Result<()> {
        let db = self.db();
        if let Some(folder) = folder {
            belongs(&db, "folders", campaign, folder)?;
        }
        db.execute("UPDATE entities SET position=NULL WHERE campaign=?1 AND folder IS ?2", params![campaign, folder])?;
        db.execute("UPDATE folders SET position=NULL WHERE campaign=?1 AND parent IS ?2", params![campaign, folder])?;
        Ok(())
    }

    /// Deletes a folder with all subfolders and every entry in them.
    pub fn delete_folder(&self, campaign: i64, id: i64) -> Result<()> {
        const TREE: &str = "WITH RECURSIVE tree(id) AS (SELECT ?1 UNION SELECT f.id FROM folders f JOIN tree t ON f.parent=t.id)";
        let mut db = self.db();
        let tx = db.transaction()?;
        belongs(&tx, "folders", campaign, id)?;
        for sql in [
            "INSERT OR IGNORE INTO skipped SELECT campaign,foundry_id FROM entities WHERE foundry_id IS NOT NULL AND folder IN (SELECT id FROM tree)",
            "DELETE FROM entities WHERE folder IN (SELECT id FROM tree)",
            "DELETE FROM folders WHERE id IN (SELECT id FROM tree)",
        ] {
            tx.execute(&format!("{TREE} {sql}"), [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn import_state(&self, campaign: i64) -> Result<ImportState> {
        let db = self.db();
        let mut q = db.prepare("SELECT foundry_id,kind FROM entities WHERE campaign=?1 AND foundry_id IS NOT NULL")?;
        let present = q.query_map([campaign], |r| Ok((r.get(0)?, parse_kind(&r.get::<_, String>(1)?))))?.collect::<rusqlite::Result<_>>()?;
        let mut q = db.prepare("SELECT foundry_id FROM skipped WHERE campaign=?1")?;
        let skipped = q.query_map([campaign], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
        let moved = |table: &str| -> Result<HashSet<String>> {
            let mut q = db.prepare(&format!("SELECT foundry_id FROM {table} WHERE campaign=?1 AND moved AND foundry_id IS NOT NULL"))?;
            let ids = q.query_map([campaign], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            Ok(ids)
        };
        Ok(ImportState { present, skipped, moved: moved("entities")?, moved_folders: moved("folders")? })
    }

    /// Notes what the GM did not pick, so the next import can suggest the same.
    pub fn remember_skipped(&self, campaign: i64, ids: &[String]) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for id in ids {
            tx.execute(
                "INSERT OR IGNORE INTO skipped SELECT ?1,?2 WHERE NOT EXISTS(SELECT 1 FROM entities WHERE campaign=?1 AND foundry_id=?2)",
                params![campaign, id],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    pub fn set_relation(&self, campaign: i64, r: &RelationInput) -> Result<()> {
        ensure!((-3..=3).contains(&r.attitude), "attitude must be between -3 and 3");
        if r.from == r.to {
            bail!("a relation needs two different entries");
        }
        let mut db = self.db();
        let db = db.transaction()?;
        belongs(&db, "entities", campaign, r.from)?;
        belongs(&db, "entities", campaign, r.to)?;
        db.execute(
            "INSERT INTO relations(campaign,source,target,attitude,label,gm_notes,revealed)
             VALUES(?1,?2,?3,?4,?5,?6,?7)
             ON CONFLICT(source,target) DO UPDATE SET attitude=excluded.attitude,
               label=excluded.label, gm_notes=excluded.gm_notes, revealed=excluded.revealed",
            params![campaign, r.from, r.to, r.attitude, r.label.trim(), r.gm_notes, r.revealed],
        )?;
        if r.revealed && r.reveal_entries {
            db.execute("UPDATE entities SET revealed=1 WHERE id IN (?1,?2)", [r.from, r.to])?;
        }
        db.commit()?;
        Ok(())
    }

    /// Sets who may see these entries.
    pub fn set_visibility(&self, campaign: i64, v: &VisibilityInput) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        for id in v.audience.iter().flatten() {
            belongs(&tx, "entities", campaign, *id)?;
            let playable: bool = tx.query_row("SELECT kind='player' AND category IS NULL FROM entities WHERE id=?1", [id], |r| r.get(0))?;
            ensure!(playable, "choose player characters only");
        }
        for id in &v.ids {
            belongs(&tx, "entities", campaign, *id)?;
            tx.execute("UPDATE entities SET revealed=?2,introduced=?3,limited=?4 WHERE id=?1", params![id, v.revealed, v.introduced, v.audience.is_some()])?;
            tx.execute("DELETE FROM audience WHERE entity=?1", [id])?;
            for character in v.audience.iter().flatten() {
                tx.execute("INSERT OR IGNORE INTO audience VALUES(?1,?2)", [id, character])?;
            }
        }
        Ok(tx.commit()?)
    }

    /// Lets the player of the characters in `own` decide how one of them sees someone.
    pub fn set_stance(&self, campaign: i64, own: &[i64], s: &StanceInput) -> Result<()> {
        ensure!(own.contains(&s.from), "choose one of your own characters");
        ensure!((-3..=3).contains(&s.attitude), "attitude must be between -3 and 3");
        ensure!(s.label.chars().count() <= 200, "that text is too long");
        ensure!(s.from != s.to, "a relation needs two different entries");
        // The same answer for hidden and missing entries, so nobody can search for secrets.
        let seen = self.graph(campaign, Viewer::Gm)?.for_characters(own);
        ensure!(seen.entities.iter().any(|e| e.id == s.to), "not found in this campaign");
        // If the GM had set something in secret, it moves to the GM notes.
        self.db().execute(
            "INSERT INTO relations(campaign,source,target,attitude,label,revealed,by_player) VALUES(?1,?2,?3,?4,?5,?6,1)
             ON CONFLICT(source,target) DO UPDATE SET
               gm_notes=CASE WHEN by_player OR revealed THEN gm_notes ELSE trim(gm_notes||char(10)||'\u{21a9} '||attitude||' '||label, char(10)||' ') END,
               attitude=excluded.attitude,label=excluded.label,revealed=excluded.revealed,by_player=1",
            params![campaign, s.from, s.to, s.attitude, s.label.trim(), s.revealed],
        )?;
        Ok(())
    }

    /// Lets the player of the characters in `own` forget how one of them sees someone, also if
    /// the GM had set it. GM notes are not theirs to delete, so with notes it only gets hidden.
    pub fn remove_stance(&self, campaign: i64, own: &[i64], from: i64, to: i64) -> Result<()> {
        ensure!(own.contains(&from), "choose one of your own characters");
        // The same answer for hidden and missing relations.
        let seen = self.graph(campaign, Viewer::Gm)?.for_characters(own);
        let Some(relation) = seen.relations.iter().find(|r| r.from == from && r.to == to) else { bail!("not found in this campaign") };
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("UPDATE relations SET revealed=0,by_player=0 WHERE id=?1 AND trim(gm_notes)<>''", [relation.id])?;
        tx.execute("DELETE FROM relations WHERE id=?1 AND trim(gm_notes)=''", [relation.id])?;
        Ok(tx.commit()?)
    }

    /// Adds a note of a player to an entry they can see.
    pub fn add_note(&self, campaign: i64, entity: i64, user: i64, author: &str, n: &NoteInput) -> Result<i64> {
        let text = check_note(n)?;
        let seen = self.player_graph(campaign, user)?.0;
        ensure!(seen.entities.iter().any(|e| e.id == entity), "not found in this campaign");
        let db = self.db();
        db.execute("INSERT INTO notes(entity,user,author,text,public) VALUES(?1,?2,?3,?4,?5)", params![entity, user, author, text, n.public])?;
        Ok(db.last_insert_rowid())
    }

    /// Only the author can change a note.
    pub fn edit_note(&self, campaign: i64, id: i64, user: i64, n: &NoteInput) -> Result<()> {
        let text = check_note(n)?;
        let changed = self.db().execute(
            "UPDATE notes SET text=?4,public=?5 WHERE id=?1 AND user=?3 AND entity IN (SELECT id FROM entities WHERE campaign=?2)",
            params![id, campaign, user, text, n.public],
        )?;
        ensure!(changed == 1, "not found in this campaign");
        Ok(())
    }

    /// Deletes a note, for its author or, without `user`, for the GM.
    pub fn delete_note(&self, campaign: i64, id: i64, user: Option<i64>) -> Result<()> {
        let changed = self.db().execute(
            "DELETE FROM notes WHERE id=?1 AND (?3 IS NULL OR user=?3) AND entity IN (SELECT id FROM entities WHERE campaign=?2)",
            params![id, campaign, user],
        )?;
        ensure!(changed == 1, "not found in this campaign");
        Ok(())
    }

    /// For a deleted account: its characters are free, and its notes keep only the name.
    pub fn forget_user(&self, user: i64) -> Result<()> {
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM linked_users WHERE user=?1", [user])?;
        tx.execute("UPDATE notes SET user=NULL WHERE user=?1", [user])?;
        Ok(tx.commit()?)
    }

    pub fn delete_relation(&self, campaign: i64, id: i64) -> Result<()> {
        let db = self.db();
        belongs(&db, "relations", campaign, id)?;
        db.execute("DELETE FROM relations WHERE id=?1", [id])?;
        Ok(())
    }

    /// Adds or refreshes Foundry records. Name, folder and alignment follow Foundry;
    /// kind, notes, position, visibility and relations stay as the GM left them.
    /// Returns Foundry id -> local id so the caller can attach images.
    pub fn import_world(&self, campaign: i64, world: &WorldData) -> Result<HashMap<String, i64>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let mut folders = HashMap::new();
        for f in &world.folders {
            let id: i64 = tx.query_row(
                "INSERT INTO folders(campaign,name,foundry_id) VALUES(?1,?2,?3)
                 ON CONFLICT(campaign,foundry_id) DO UPDATE SET name=CASE WHEN renamed THEN name ELSE excluded.name END RETURNING id",
                params![campaign, f.name, f.id],
                |r| r.get(0),
            )?;
            folders.insert(f.id.as_str(), id);
        }
        // Clear first, so that a parent and child swapped in Foundry do not block each other.
        for id in folders.values() {
            tx.execute("UPDATE folders SET parent=NULL WHERE id=?1 AND NOT moved", [id])?;
        }
        for f in &world.folders {
            let id = folders[f.id.as_str()];
            let Some(parent) = f.parent.as_deref().and_then(|p| folders.get(p)) else { continue };
            if !is_within(&tx, *parent, id)? {
                tx.execute("UPDATE folders SET parent=?2 WHERE id=?1 AND NOT moved", params![id, parent])?;
            }
        }
        let mut ids = HashMap::new();
        for e in &world.entities {
            let folder = e.folder.as_deref().and_then(|f| folders.get(f));
            let id: i64 = tx.query_row(
                "INSERT INTO entities(campaign,name,kind,folder,alignment,foundry_id)
                 VALUES(?1,?2,?3,?4,?5,?6)
                 ON CONFLICT(campaign,foundry_id) DO UPDATE SET name=excluded.name,
                   folder=CASE WHEN moved THEN folder ELSE excluded.folder END, alignment=excluded.alignment RETURNING id",
                params![campaign, e.name, kind_text(e.kind), folder, e.alignment, e.id],
                |r| r.get(0),
            )?;
            tx.execute("DELETE FROM skipped WHERE campaign=?1 AND foundry_id=?2", params![campaign, e.id])?;
            ids.insert(e.id.clone(), id);
        }
        tx.commit()?;
        Ok(ids)
    }

    pub fn graph(&self, campaign: i64, viewer: Viewer) -> Result<Graph> {
        let db = self.db();
        let mut q = db.prepare("SELECT id,name,parent,active FROM folders WHERE campaign=?1 ORDER BY position IS NULL,position,name COLLATE NOCASE")?;
        let folders = q
            .query_map([campaign], |r| Ok(Folder { id: r.get(0)?, name: r.get(1)?, parent: r.get(2)?, active: r.get(3)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut q = db.prepare(
            "SELECT id,name,kind,folder,alignment,description,gm_notes,revealed,image,x,y,category,introduced,limited
             FROM entities WHERE campaign=?1 ORDER BY position IS NULL,position,name COLLATE NOCASE",
        )?;
        let mut entities = q
            .query_map([campaign], |r| {
                Ok(Entity {
                    id: r.get(0)?,
                    name: r.get(1)?,
                    kind: parse_kind(&r.get::<_, String>(2)?),
                    folder: r.get(3)?,
                    alignment: r.get(4)?,
                    description: r.get(5)?,
                    gm_notes: r.get(6)?,
                    revealed: r.get(7)?,
                    image: r.get(8)?,
                    x: r.get(9)?,
                    y: r.get(10)?,
                    category: r.get(11)?,
                    introduced: r.get(12)?,
                    audience: r.get::<_, bool>(13)?.then(Vec::new),
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        let mut audiences: HashMap<i64, Vec<i64>> = HashMap::new();
        let mut q = db.prepare("SELECT a.entity,a.character FROM audience a JOIN entities e ON e.id=a.entity WHERE e.campaign=?1")?;
        for pair in q.query_map([campaign], |r| Ok((r.get(0)?, r.get(1)?)))? {
            let (entity, character) = pair?;
            audiences.entry(entity).or_default().push(character);
        }
        for e in &mut entities {
            if let (Some(audience), Some(found)) = (&mut e.audience, audiences.remove(&e.id)) {
                *audience = found;
            }
        }
        let mut q = db.prepare(
            "SELECT id,source,target,attitude,label,gm_notes,revealed,by_player FROM relations WHERE campaign=?1",
        )?;
        let relations = q
            .query_map([campaign], |r| {
                Ok(Relation {
                    id: r.get(0)?,
                    from: r.get(1)?,
                    to: r.get(2)?,
                    attitude: r.get(3)?,
                    label: r.get(4)?,
                    gm_notes: r.get(5)?,
                    revealed: r.get(6)?,
                    by_player: r.get(7)?,
                })
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut q = db.prepare("SELECT id,name,color FROM categories WHERE campaign=?1 ORDER BY name COLLATE NOCASE")?;
        let categories = q
            .query_map([campaign], |r| Ok(Category { id: r.get(0)?, name: r.get(1)?, color: r.get(2)? }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let mut q = db.prepare("SELECT n.id,n.entity,n.author,n.text,n.public,n.user FROM notes n JOIN entities e ON e.id=n.entity WHERE e.campaign=?1 ORDER BY n.id")?;
        let notes = q
            .query_map([campaign], |r| Ok(Note { id: r.get(0)?, entity: r.get(1)?, author: r.get(2)?, text: r.get(3)?, public: r.get(4)?, user: r.get(5)?, mine: false }))?
            .collect::<rusqlite::Result<Vec<_>>>()?;

        let graph = Graph { categories, folders, entities, relations, notes };
        Ok(if viewer == Viewer::Player { graph.seen_by(None, None) } else { graph })
    }

    /// Everything, for a GM who may have written notes as a player before.
    pub fn gm_graph(&self, campaign: i64, user: i64) -> Result<Graph> {
        let mut graph = self.graph(campaign, Viewer::Gm)?;
        for n in &mut graph.notes {
            n.mine = n.user == Some(user);
        }
        Ok(graph)
    }

    /// What the player of one character may see: that character and its revealed ties.
    pub fn character_graph(&self, campaign: i64, character: i64) -> Result<Graph> {
        let graph = self.graph(campaign, Viewer::Gm)?;
        let is_player = graph.entities.iter().any(|e| e.id == character && e.kind == Kind::Player && e.category.is_none());
        ensure!(is_player, "choose a player character");
        Ok(graph.seen_by(Some(&[character]), None))
    }

    /// Every player character in every campaign.
    pub fn characters(&self) -> Result<Vec<Character>> {
        let db = self.db();
        let mut q = db.prepare(
            "SELECT e.id,e.name,c.id,c.name FROM entities e JOIN campaigns c ON c.id=e.campaign
             WHERE e.kind='player' AND e.category IS NULL ORDER BY c.name COLLATE NOCASE,c.id,e.name COLLATE NOCASE",
        )?;
        let rows = q.query_map([], |r| Ok(Character { id: r.get(0)?, name: r.get(1)?, campaign: r.get(2)?, campaign_name: r.get(3)? }))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Limits an account to these characters. An empty list lifts the limit.
    pub fn link_characters(&self, user: i64, ids: &[i64]) -> Result<()> {
        let known: HashSet<i64> = self.characters()?.into_iter().map(|c| c.id).collect();
        ensure!(ids.iter().all(|id| known.contains(id)), "choose player characters only");
        let mut db = self.db();
        let tx = db.transaction()?;
        tx.execute("DELETE FROM linked_users WHERE user=?1", [user])?;
        if !ids.is_empty() {
            tx.execute("INSERT INTO linked_users VALUES(?1)", [user])?;
        }
        for id in ids {
            tx.execute("INSERT OR IGNORE INTO linked_characters VALUES(?1,?2)", [user, *id])?;
        }
        Ok(tx.commit()?)
    }

    /// The characters an account is limited to, or `None` if it sees everything revealed.
    /// The limit stays when its characters are deleted, so nobody suddenly sees more.
    pub fn linked_characters(&self, user: i64) -> Result<Option<Vec<Character>>> {
        let ids: HashSet<i64> = {
            let db = self.db();
            let limited: bool = db.query_row("SELECT EXISTS(SELECT 1 FROM linked_users WHERE user=?1)", [user], |r| r.get(0))?;
            if !limited {
                return Ok(None);
            }
            let mut q = db.prepare("SELECT entity FROM linked_characters WHERE user=?1")?;
            let ids = q.query_map([user], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            ids
        };
        Ok(Some(self.characters()?.into_iter().filter(|c| ids.contains(&c.id)).collect()))
    }

    /// What a player account may see, and which characters are its own if it is limited to some.
    pub fn player_graph(&self, campaign: i64, user: i64) -> Result<(Graph, Option<Vec<i64>>)> {
        let Some(linked) = self.linked_characters(user)? else {
            return Ok((self.graph(campaign, Viewer::Gm)?.seen_by(None, Some(user)), None));
        };
        let own: Vec<i64> = linked.into_iter().filter(|c| c.campaign == campaign).map(|c| c.id).collect();
        Ok((self.graph(campaign, Viewer::Gm)?.seen_by(Some(&own), Some(user)), Some(own)))
    }

    /// Campaign names can be spoilers too, so a limited account only gets those of its characters.
    pub fn player_campaigns(&self, user: i64) -> Result<Vec<Campaign>> {
        let mut all = self.campaigns()?;
        if let Some(linked) = self.linked_characters(user)? {
            all.retain(|c| linked.iter().any(|own| own.campaign == c.id));
        }
        Ok(all)
    }

    pub fn set_folder_active(&self, campaign: i64, id: i64, active: bool) -> Result<()> {
        let db = self.db();
        belongs(&db, "folders", campaign, id)?;
        db.execute("UPDATE folders SET active=?2 WHERE id=?1", params![id, active])?;
        Ok(())
    }

    pub fn export(&self, campaign: i64) -> Result<CampaignFile> {
        let graph = self.graph(campaign, Viewer::Gm)?;
        let ImportState { skipped, moved, moved_folders, .. } = self.import_state(campaign)?;
        let skipped = skipped.into_iter().collect();
        let db = self.db();
        let name = db.query_row("SELECT name FROM campaigns WHERE id=?1", [campaign], |r| r.get(0)).optional()?;
        let Some(name) = name else { bail!("that campaign does not exist") };
        let foundry = |table: &str| -> Result<HashMap<i64, String>> {
            let mut q = db.prepare(&format!("SELECT id,foundry_id FROM {table} WHERE campaign=?1 AND foundry_id IS NOT NULL"))?;
            let rows = q.query_map([campaign], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let positions = |table: &str| -> Result<HashMap<i64, i64>> {
            let mut q = db.prepare(&format!("SELECT id,position FROM {table} WHERE campaign=?1 AND position IS NOT NULL"))?;
            let rows = q.query_map([campaign], |r| Ok((r.get(0)?, r.get(1)?)))?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        };
        let (folder_at, entity_at) = (positions("folders")?, positions("entities")?);
        let renamed: HashSet<i64> = db
            .prepare("SELECT id FROM folders WHERE campaign=?1 AND renamed")?
            .query_map([campaign], |r| r.get(0))?
            .collect::<rusqlite::Result<_>>()?;
        let (mut folder_ids, mut entity_ids) = (foundry("folders")?, foundry("entities")?);
        Ok(CampaignFile {
            format: FILE_FORMAT.into(),
            // Older versions would show limited entries to everyone, so they must refuse the file.
            version: if graph.entities.iter().any(|e| e.introduced || e.audience.is_some()) { FILE_VERSION } else { 1 },
            name,
            skipped,
            categories: graph.categories,
            folders: graph.folders.into_iter().map(|f| ExportedFolder {
                moved: folder_ids.get(&f.id).is_some_and(|id| moved_folders.contains(id)), position: folder_at.get(&f.id).copied(), renamed: renamed.contains(&f.id),
                foundry_id: folder_ids.remove(&f.id), id: f.id, name: f.name, parent: f.parent, active: f.active,
            }).collect(),
            entities: graph.entities.into_iter().map(|e| ExportedEntity {
                position: entity_at.get(&e.id).copied(),
                moved: entity_ids.get(&e.id).is_some_and(|id| moved.contains(id)), foundry_id: entity_ids.remove(&e.id), id: e.id, name: e.name, kind: e.kind, category: e.category, folder: e.folder,
                alignment: e.alignment, description: e.description, gm_notes: e.gm_notes, revealed: e.revealed,
                introduced: e.introduced, audience: e.audience, image: e.image, x: e.x, y: e.y,
            }).collect(),
            relations: graph.relations.into_iter().map(|r| ExportedRelation {
                from: r.from, to: r.to, attitude: r.attitude, label: r.label, gm_notes: r.gm_notes, revealed: r.revealed, by_player: r.by_player,
            }).collect(),
            notes: graph.notes.into_iter().map(|n| ExportedNote { entity: n.entity, author: n.author, text: n.text, public: n.public }).collect(),
        })
    }

    /// Always adds a new campaign, so an existing one is never overwritten.
    pub fn import_campaign(&self, file: &CampaignFile) -> Result<i64> {
        Ok(self.import_campaigns(std::slice::from_ref(file))?[0])
    }

    /// Imports all of them, or none if one is damaged.
    pub fn import_campaigns(&self, files: &[CampaignFile]) -> Result<Vec<i64>> {
        let mut db = self.db();
        let tx = db.transaction()?;
        let ids = files.iter().map(|f| Self::add_campaign(&tx, f)).collect::<Result<_>>()?;
        tx.commit()?;
        Ok(ids)
    }

    fn add_campaign(tx: &Connection, file: &CampaignFile) -> Result<i64> {
        ensure!(file.format == FILE_FORMAT, "this is not a Cognicon campaign");
        ensure!(file.version <= FILE_VERSION, "this file was made by a newer version of Cognicon");
        tx.execute("INSERT INTO campaigns(name) VALUES(?1)", [clean_name(&file.name)?])?;
        let campaign = tx.last_insert_rowid();
        let mut folders: HashMap<i64, i64> = HashMap::new();
        for f in &file.folders {
            tx.execute(
                "INSERT INTO folders(campaign,name,active,foundry_id,moved,position,renamed) VALUES(?1,?2,?3,?4,?5,?6,?7)",
                params![campaign, f.name, f.active, f.foundry_id, f.moved, f.position, f.renamed],
            )?;
            ensure!(folders.insert(f.id, tx.last_insert_rowid()).is_none(), "a folder is listed twice");
        }
        let parents: HashMap<i64, i64> = file.folders.iter().filter_map(|f| Some((f.id, f.parent?))).collect();
        for f in &file.folders {
            let (mut above, mut steps) = (f.parent, 0);
            while let Some(id) = above {
                ensure!(folders.contains_key(&id) && steps < parents.len(), "the folder tree is broken");
                above = parents.get(&id).copied();
                steps += 1;
            }
            tx.execute("UPDATE folders SET parent=?2 WHERE id=?1", params![folders[&f.id], f.parent.map(|p| folders[&p])])?;
        }
        let mut categories: HashMap<i64, i64> = HashMap::new();
        for c in &file.categories {
            check_category(&c.name, &c.color)?;
            tx.execute("INSERT INTO categories(campaign,name,color) VALUES(?1,?2,?3)", params![campaign, c.name.trim(), c.color])?;
            ensure!(categories.insert(c.id, tx.last_insert_rowid()).is_none(), "a category is listed twice");
        }
        let mut entities: HashMap<i64, i64> = HashMap::new();
        for e in &file.entities {
            let folder = match e.folder {
                Some(id) => Some(*folders.get(&id).ok_or_else(|| anyhow::anyhow!("a folder is missing"))?),
                None => None,
            };
            let category = match e.category {
                Some(id) => Some(*categories.get(&id).ok_or_else(|| anyhow::anyhow!("a category is missing"))?),
                None => None,
            };
            tx.execute(
                "INSERT INTO entities(campaign,name,kind,folder,alignment,description,gm_notes,revealed,image,x,y,foundry_id,moved,position,category,introduced,limited)
                 VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17)",
                params![campaign, clean_name(&e.name)?, kind_text(e.kind), folder, e.alignment, e.description,
                    e.gm_notes, e.revealed, e.image, e.x, e.y, e.foundry_id, e.moved, e.position, category, e.introduced, e.audience.is_some()],
            )?;
            ensure!(entities.insert(e.id, tx.last_insert_rowid()).is_none(), "an entry is listed twice");
        }
        for e in &file.entities {
            for character in e.audience.iter().flatten() {
                let Some(character) = entities.get(character) else { bail!("a relation points nowhere") };
                tx.execute("INSERT OR IGNORE INTO audience VALUES(?1,?2)", [entities[&e.id], *character])?;
            }
        }
        for r in &file.relations {
            let (Some(from), Some(to)) = (entities.get(&r.from), entities.get(&r.to)) else { bail!("a relation points nowhere") };
            ensure!(from != to && (-3..=3).contains(&r.attitude), "a relation is not valid");
            tx.execute(
                "INSERT INTO relations(campaign,source,target,attitude,label,gm_notes,revealed,by_player) VALUES(?1,?2,?3,?4,?5,?6,?7,?8)",
                params![campaign, from, to, r.attitude, r.label, r.gm_notes, r.revealed, r.by_player],
            )?;
        }
        for n in &file.notes {
            let Some(entity) = entities.get(&n.entity) else { bail!("a relation points nowhere") };
            tx.execute("INSERT INTO notes(entity,author,text,public) VALUES(?1,?2,?3,?4)", params![entity, n.author, n.text, n.public])?;
        }
        for id in &file.skipped {
            tx.execute("INSERT OR IGNORE INTO skipped VALUES(?1,?2)", params![campaign, id])?;
        }
        Ok(campaign)
    }
}

impl Graph {
    /// The view of one account or screen: limited to some characters or not, with the public
    /// notes and those that `user` wrote.
    fn seen_by(mut self, own: Option<&[i64]>, user: Option<i64>) -> Self {
        let mut notes = std::mem::take(&mut self.notes);
        let mut graph = match own { Some(own) => self.for_characters(own), None => self.for_players(&[]) };
        let visible: HashSet<i64> = graph.entities.iter().map(|e| e.id).collect();
        for n in &mut notes {
            n.mine = user.is_some() && n.user == user;
        }
        notes.retain(|n| visible.contains(&n.entity) && (n.public || n.mine));
        graph.notes = notes;
        graph
    }

    /// What the players of these characters may see: the characters, their visible relations,
    /// whoever is at the other end, and entries shown without a relation.
    fn for_characters(self, own: &[i64]) -> Self {
        let introduced: HashSet<i64> = self.entities.iter().filter(|e| e.introduced).map(|e| e.id).collect();
        let mut graph = self.for_players(own);
        graph.relations.retain(|r| own.contains(&r.from) || own.contains(&r.to));
        let linked: HashSet<i64> = graph.relations.iter().flat_map(|r| [r.from, r.to]).collect();
        graph.entities.retain(|e| own.contains(&e.id) || linked.contains(&e.id) || introduced.contains(&e.id));
        graph.drop_unused_categories();
        graph
    }

    /// Drops everything these players may not see. `own` characters are visible to them regardless.
    /// Without any, only what is meant for everyone stays.
    fn for_players(mut self, own: &[i64]) -> Self {
        let ids = |keep: fn(&Entity) -> bool| self.entities.iter().filter(|e| keep(e)).map(|e| e.id).collect::<HashSet<i64>>();
        let characters = ids(|e| e.kind == Kind::Player && e.category.is_none());
        let introduced = ids(|e| e.introduced);
        let decided: HashSet<(i64, i64)> = self.relations.iter().filter(|r| r.revealed || r.by_player).map(|r| (r.from, r.to)).collect();
        self.entities.retain(|e| {
            let meant_for_them = e.audience.as_ref().is_none_or(|a| a.iter().any(|c| own.contains(c)));
            own.contains(&e.id) || (e.revealed && meant_for_them)
        });
        let visible: HashSet<i64> = self.entities.iter().map(|e| e.id).collect();
        self.relations.retain(|r| {
            let mine = own.contains(&r.from);
            let waits = introduced.contains(&r.from) && characters.contains(&r.to) && !decided.contains(&(r.to, r.from));
            visible.contains(&r.from) && visible.contains(&r.to) && (r.revealed || (r.by_player && mine)) && (mine || !waits)
        });
        // Added back by `seen_by`, which knows who is looking.
        self.notes.clear();
        // Folder names such as "Secret Cult" are spoilers, and alignment is GM knowledge.
        self.folders.clear();
        for e in &mut self.entities {
            e.revealed = true;
            e.introduced = false;
            e.audience = None;
            e.gm_notes.clear();
            e.folder = None;
            e.alignment = None;
        }
        for r in &mut self.relations {
            r.gm_notes.clear();
            r.by_player &= own.contains(&r.from);
        }
        self.drop_unused_categories();
        self
    }

    /// The name of a category that players have not met yet would be a spoiler.
    fn drop_unused_categories(&mut self) {
        let used: HashSet<i64> = self.entities.iter().filter_map(|e| e.category).collect();
        self.categories.retain(|c| used.contains(&c.id));
    }
}
