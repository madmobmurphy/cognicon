// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Read-only import of Foundry VTT (v11+) worlds from a data folder.
use anyhow::{bail, Context, Result};
use percent_encoding::percent_decode_str;
use rusty_leveldb::{LdbIterator, Options, DB};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldInfo {
    pub id: String,
    pub title: String,
    pub system: String,
    pub core_version: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Player,
    #[default]
    Npc,
    Enemy,
    Item,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedFolder {
    pub id: String,
    pub name: String,
    pub parent: Option<String>,
    pub document_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImportedEntity {
    pub id: String,
    pub name: String,
    pub kind: Kind,
    pub folder: Option<String>,
    pub image: Option<String>,
    pub token: Option<String>,
    pub alignment: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorldData {
    pub folders: Vec<ImportedFolder>,
    pub entities: Vec<ImportedEntity>,
}

/// Accepts the Foundry user-data folder or the `Data` folder inside it.
fn data_dir(root: &Path) -> Result<PathBuf> {
    [root.join("Data"), root.to_path_buf()]
        .into_iter()
        .find(|p| p.join("worlds").is_dir())
        .with_context(|| format!("no Foundry worlds folder found in {}", root.display()))
}

pub fn list_worlds(root: &Path) -> Result<Vec<WorldInfo>> {
    let mut worlds = Vec::new();
    for entry in fs::read_dir(data_dir(root)?.join("worlds"))? {
        let dir = entry?.path();
        // A single damaged world must not hide the others.
        let Some(meta) = fs::read(dir.join("world.json"))
            .ok()
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        else {
            continue;
        };
        let id = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
        worlds.push(WorldInfo {
            title: text(&meta, "/title").unwrap_or_else(|| id.clone()),
            system: text(&meta, "/system").unwrap_or_default(),
            core_version: text(&meta, "/coreVersion").unwrap_or_default(),
            id,
        });
    }
    worlds.sort_by_key(|w| w.title.to_lowercase());
    Ok(worlds)
}

pub fn read_world(root: &Path, world_id: &str) -> Result<WorldData> {
    let valid = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if world_id.is_empty() || world_id.starts_with('.') || !world_id.chars().all(valid) {
        bail!("invalid world id");
    }
    let db = data_dir(root)?.join("worlds").join(world_id).join("data");
    if !db.is_dir() {
        bail!("world {world_id} has no data folder");
    }
    let folders = read_collection(&db, "folders")?;
    let actors = read_collection(&db, "actors")?;
    let items = read_collection(&db, "items")?;
    Ok(WorldData::from_documents(&folders, &actors, &items))
}

impl WorldData {
    /// Keeps the chosen entries and the folders they need. Returns the ids left out.
    pub fn select(&mut self, only: &HashSet<String>) -> Vec<String> {
        let left_out = self.entities.iter().filter(|e| !only.contains(&e.id)).map(|e| e.id.clone()).collect();
        self.entities.retain(|e| only.contains(&e.id));
        let parents: HashMap<String, Option<String>> = self.folders.iter().map(|f| (f.id.clone(), f.parent.clone())).collect();
        let mut needed = HashSet::new();
        for e in &self.entities {
            let mut above = e.folder.clone();
            while let Some(id) = above {
                above = parents.get(&id).cloned().flatten();
                if !needed.insert(id) {
                    break;
                }
            }
        }
        self.folders.retain(|f| needed.contains(&f.id));
        left_out
    }

    /// Shared by the folder import and the live login import.
    pub fn from_documents(folders: &[Value], actors: &[Value], items: &[Value]) -> Self {
        let folders = folders
            .iter()
            .filter_map(|f| {
                let document_type = text(f, "/type")?;
                matches!(document_type.as_str(), "Actor" | "Item").then_some(())?;
                Some(ImportedFolder {
                    id: text(f, "/_id")?,
                    name: text(f, "/name")?,
                    parent: text(f, "/folder"),
                    document_type,
                })
            })
            .collect();
        let entities = actors
            .iter()
            .filter_map(|a| entity(a, actor_kind(a)))
            .chain(items.iter().filter_map(|i| entity(i, Kind::Item)))
            .collect();
        WorldData { folders, entities }
    }
}

/// Resolves an image path from a document, refusing anything outside `Data`.
pub fn resolve_image(root: &Path, image: &str) -> Option<PathBuf> {
    let decoded = percent_decode_str(image).decode_utf8().ok()?;
    let base = data_dir(root).ok()?.canonicalize().ok()?;
    let path = base.join(decoded.as_ref()).canonicalize().ok()?;
    let is_image = matches!(
        path.extension()?.to_str()?.to_ascii_lowercase().as_str(),
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "svg"
    );
    (path.starts_with(&base) && path.is_file() && is_image).then_some(path)
}

fn text(v: &Value, pointer: &str) -> Option<String> {
    let s = v.pointer(pointer)?.as_str()?.trim();
    (!s.is_empty()).then(|| s.to_owned())
}

fn actor_kind(actor: &Value) -> Kind {
    let hostile = actor.pointer("/prototypeToken/disposition").and_then(Value::as_i64) == Some(-1);
    match actor.get("type").and_then(Value::as_str) {
        Some("character") => Kind::Player,
        _ if hostile => Kind::Enemy,
        _ => Kind::Npc,
    }
}

fn entity(doc: &Value, kind: Kind) -> Option<ImportedEntity> {
    Some(ImportedEntity {
        id: text(doc, "/_id")?,
        name: text(doc, "/name")?,
        kind,
        folder: text(doc, "/folder"),
        image: text(doc, "/img"),
        token: text(doc, "/prototypeToken/texture/src"),
        alignment: text(doc, "/system/details/alignment"),
    })
}

/// Opening LevelDB takes a lock and may rewrite files, so work on a private copy.
fn read_collection(db: &Path, name: &str) -> Result<Vec<Value>> {
    let source = db.join(name);
    if !source.is_dir() {
        return Ok(Vec::new());
    }
    let copy = tempfile::tempdir()?;
    for entry in fs::read_dir(&source)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.file_name() != "LOCK" {
            fs::copy(entry.path(), copy.path().join(entry.file_name()))
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    let options = Options { create_if_missing: false, ..Options::default() };
    let mut db = DB::open(copy.path(), options)
        .with_context(|| format!("opening the {name} database"))?;
    let prefix = format!("!{name}!");
    let mut docs = Vec::new();
    let mut iter = db.new_iter()?;
    while let Some((key, value)) = iter.next() {
        // Embedded documents use "!actors.items!" keys and are skipped here.
        if key.starts_with(prefix.as_bytes()) {
            docs.push(serde_json::from_slice(&value).with_context(|| format!("reading {name}"))?);
        }
    }
    Ok(docs)
}
