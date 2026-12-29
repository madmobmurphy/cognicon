// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
use cognicon_core::foundry::*;
use std::path::PathBuf;

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/foundry")
}

#[test]
fn lists_worlds_from_user_data_or_data_folder() {
    for r in [root(), root().join("Data")] {
        let worlds = list_worlds(&r).unwrap();
        assert_eq!(worlds.len(), 1);
        assert_eq!(worlds[0].id, "emberfall");
        assert_eq!(worlds[0].title, "Shadows over Emberfall");
        assert_eq!(worlds[0].system, "dnd5e");
    }
}

#[test]
fn reads_nested_folders() {
    let data = read_world(&root(), "emberfall").unwrap();
    let guild = data.folders.iter().find(|f| f.name == "Thieves Guild").unwrap();
    let parent = data.folders.iter().find(|f| Some(&f.id) == guild.parent.as_ref()).unwrap();
    assert_eq!(parent.name, "Townsfolk");
}

#[test]
fn classifies_actors_and_world_items() {
    let data = read_world(&root(), "emberfall").unwrap();
    let kind = |n: &str| data.entities.iter().find(|e| e.name == n).map(|e| e.kind);
    assert_eq!(kind("Mira"), Some(Kind::Player));
    assert_eq!(kind("Voss"), Some(Kind::Npc));
    assert_eq!(kind("Goblin Boss"), Some(Kind::Enemy));
    assert_eq!(kind("Crown of Ash"), Some(Kind::Item));
}

#[test]
fn skips_items_embedded_in_actors() {
    let data = read_world(&root(), "emberfall").unwrap();
    assert!(data.entities.iter().all(|e| e.name != "Mira's Dagger"));
}

#[test]
fn reads_every_record_across_compressed_tables() {
    let data = read_world(&root(), "emberfall").unwrap();
    let n = data.entities.iter().filter(|e| e.name.starts_with("Villager")).count();
    assert_eq!(n, 500);
}

#[test]
fn keeps_image_token_and_alignment() {
    let data = read_world(&root(), "emberfall").unwrap();
    let voss = data.entities.iter().find(|e| e.name == "Voss").unwrap();
    assert_eq!(voss.image.as_deref(), Some("worlds/emberfall/art/voss%20portrait.png"));
    assert_eq!(voss.token.as_deref(), Some("worlds/emberfall/art/voss-token.png"));
    assert_eq!(voss.alignment.as_deref(), Some("Lawful Evil"));
}

#[test]
fn reading_leaves_the_world_untouched() {
    let dir = root().join("Data/worlds/emberfall/data/actors");
    let snap = || {
        let mut v: Vec<_> = std::fs::read_dir(&dir).unwrap().map(|e| {
            let p = e.unwrap().path();
            (p.clone(), std::fs::read(p).unwrap())
        }).collect();
        v.sort();
        v
    };
    let before = snap();
    read_world(&root(), "emberfall").unwrap();
    assert_eq!(before, snap());
}

#[test]
fn resolves_encoded_images_and_blocks_traversal() {
    let ok = resolve_image(&root(), "worlds/emberfall/art/voss%20portrait.png").unwrap();
    assert!(ok.ends_with("voss portrait.png"));
    assert!(resolve_image(&root(), "../secret.txt").is_none());
    assert!(resolve_image(&root(), "%2e%2e/secret.txt").is_none());
    assert!(resolve_image(&root(), "/etc/passwd").is_none());
}

#[test]
fn rejects_world_ids_that_are_paths() {
    assert!(read_world(&root(), "../worlds/emberfall").is_err());
}
