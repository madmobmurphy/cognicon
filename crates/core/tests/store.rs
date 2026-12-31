// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
use cognicon_core::foundry::*;
use cognicon_core::store::*;

fn new(name: &str, kind: Kind) -> EntityInput {
    EntityInput { name: name.into(), kind, ..Default::default() }
}

fn relation(from: i64, to: i64, attitude: i64, label: &str) -> RelationInput {
    RelationInput { from, to, attitude, label: label.into(), ..Default::default() }
}

fn world(voss: &str) -> WorldData {
    WorldData {
        folders: vec![
            ImportedFolder { id: "f1".into(), name: "Town".into(), parent: None, document_type: "Actor".into() },
            ImportedFolder { id: "f2".into(), name: "Secret Cult".into(), parent: Some("f1".into()), document_type: "Actor".into() },
        ],
        entities: vec![ImportedEntity {
            id: "a1".into(), name: voss.into(), kind: Kind::Npc, folder: Some("f2".into()),
            image: None, token: None, alignment: Some("Lawful Evil".into()),
        }],
    }
}

#[test]
fn each_side_can_see_the_other_differently() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("Emberfall").unwrap();
    let mira = s.create_entity(c, &new("Mira", Kind::Player)).unwrap();
    let voss = s.create_entity(c, &new("Voss", Kind::Npc)).unwrap();
    s.set_relation(c, &relation(mira, voss, 2, "trusts")).unwrap();
    s.set_relation(c, &relation(voss, mira, -3, "despises")).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    let get = |f, t| g.relations.iter().find(|r| r.from == f && r.to == t).unwrap().attitude;
    assert_eq!((get(mira, voss), get(voss, mira)), (2, -3));
}

#[test]
fn setting_a_relation_twice_replaces_it() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let a = s.create_entity(c, &new("A", Kind::Npc)).unwrap();
    let b = s.create_entity(c, &new("B", Kind::Npc)).unwrap();
    s.set_relation(c, &relation(a, b, 1, "likes")).unwrap();
    s.set_relation(c, &relation(a, b, -1, "distrusts")).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    assert_eq!(g.relations.len(), 1);
    assert_eq!(g.relations[0].label, "distrusts");
}

#[test]
fn players_receive_nothing_that_is_hidden() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let shown = |n: &str| EntityInput { revealed: true, gm_notes: "TOPSECRET".into(), ..new(n, Kind::Npc) };
    let a = s.create_entity(c, &shown("A")).unwrap();
    let b = s.create_entity(c, &shown("B")).unwrap();
    let hidden = s.create_entity(c, &new("HiddenLich", Kind::Enemy)).unwrap();
    s.set_relation(c, &RelationInput { revealed: true, gm_notes: "TOPSECRET".into(), ..relation(a, b, 1, "ally") }).unwrap();
    s.set_relation(c, &relation(b, a, -3, "plots against")).unwrap();
    s.set_relation(c, &RelationInput { revealed: true, ..relation(a, hidden, 3, "serves") }).unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let g = s.graph(c, Viewer::Player).unwrap();
    assert_eq!((g.entities.len(), g.relations.len()), (2, 1));
    let json = serde_json::to_string(&g).unwrap();
    for secret in ["TOPSECRET", "HiddenLich", "plots against", "serves", "Secret Cult", "Voss"] {
        assert!(!json.contains(secret), "leaked {secret}");
    }
}

#[test]
fn import_keeps_the_folder_tree() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    let cult = g.folders.iter().find(|f| f.name == "Secret Cult").unwrap();
    let town = g.folders.iter().find(|f| f.name == "Town").unwrap();
    assert_eq!(cult.parent, Some(town.id));
    assert_eq!(g.entities[0].folder, Some(cult.id));
}

#[test]
fn reimport_updates_foundry_fields_but_keeps_gm_edits() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let e = s.graph(c, Viewer::Gm).unwrap().entities.remove(0);
    s.update_entity(c, e.id, &EntityInput {
        name: e.name.clone(), kind: Kind::Enemy, category: None, folder: e.folder, alignment: e.alignment.clone(),
        description: "A smiling merchant".into(), gm_notes: "is the villain".into(), revealed: true,
    }).unwrap();
    s.move_entity(c, e.id, 12.0, 34.0).unwrap();
    s.import_world(c, &world("Lord Voss")).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    assert_eq!(g.entities.len(), 1);
    let v = &g.entities[0];
    assert_eq!(v.name, "Lord Voss");
    assert_eq!(v.kind, Kind::Enemy);
    assert_eq!(v.gm_notes, "is the villain");
    assert_eq!((v.x, v.y, v.revealed), (Some(12.0), Some(34.0), true));
}

#[test]
fn campaigns_cannot_touch_each_other() {
    let s = Store::in_memory().unwrap();
    let c1 = s.create_campaign("One").unwrap();
    let c2 = s.create_campaign("Two").unwrap();
    let a = s.create_entity(c1, &new("A", Kind::Npc)).unwrap();
    let b = s.create_entity(c2, &new("B", Kind::Npc)).unwrap();
    assert!(s.set_relation(c1, &relation(a, b, 1, "x")).is_err());
    assert!(s.delete_entity(c2, a).is_err());
    assert!(s.move_entity(c2, a, 0.0, 0.0).is_err());
}

#[test]
fn rejects_bad_input() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    assert!(s.create_entity(c, &new("  ", Kind::Npc)).is_err());
    let a = s.create_entity(c, &new("A", Kind::Npc)).unwrap();
    let b = s.create_entity(c, &new("B", Kind::Npc)).unwrap();
    assert!(s.set_relation(c, &relation(a, b, 9, "x")).is_err());
    assert!(s.set_relation(c, &relation(a, a, 1, "x")).is_err());
}

#[test]
fn deleting_an_entity_removes_its_relations() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let a = s.create_entity(c, &new("A", Kind::Npc)).unwrap();
    let b = s.create_entity(c, &new("B", Kind::Npc)).unwrap();
    s.set_relation(c, &relation(a, b, 1, "x")).unwrap();
    s.delete_entity(c, b).unwrap();
    assert!(s.graph(c, Viewer::Gm).unwrap().relations.is_empty());
}

#[test]
fn character_view_shows_only_revealed_ties_of_that_character() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let shown = |n: &str, k| EntityInput { revealed: true, gm_notes: "TOPSECRET".into(), alignment: Some("Lawful Evil".into()), ..new(n, k) };
    // The character itself is still hidden, but its own player may see it.
    let mira = s.create_entity(c, &new("Mira", Kind::Player)).unwrap();
    let voss = s.create_entity(c, &shown("Voss", Kind::Npc)).unwrap();
    let pia = s.create_entity(c, &shown("Pia", Kind::Player)).unwrap();
    let lich = s.create_entity(c, &new("HiddenLich", Kind::Enemy)).unwrap();
    let open = |a, b, l: &str| RelationInput { revealed: true, gm_notes: "TOPSECRET".into(), ..relation(a, b, 1, l) };
    s.set_relation(c, &open(mira, voss, "trusts")).unwrap();
    s.set_relation(c, &relation(voss, mira, -3, "wants her dead")).unwrap();
    s.set_relation(c, &open(mira, lich, "fears")).unwrap();
    s.set_relation(c, &open(pia, voss, "not her business")).unwrap();
    let g = s.character_graph(c, mira).unwrap();
    let names: Vec<_> = g.entities.iter().map(|e| e.name.as_str()).collect();
    assert_eq!((names, g.relations.len()), (vec!["Mira", "Voss"], 1));
    let json = serde_json::to_string(&g).unwrap();
    for secret in ["TOPSECRET", "HiddenLich", "wants her dead", "fears", "not her business", "Lawful Evil"] {
        assert!(!json.contains(secret), "leaked {secret}");
    }
    assert!(s.character_graph(c, voss).is_err(), "only player characters have a view");
}

#[test]
fn folder_switch_survives_a_foundry_import() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let cult = |s: &Store| s.graph(c, Viewer::Gm).unwrap().folders.into_iter().find(|f| f.name == "Secret Cult").unwrap();
    assert!(cult(&s).active);
    s.set_folder_active(c, cult(&s).id, false).unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    assert!(!cult(&s).active);
    let other = s.create_campaign("Other").unwrap();
    assert!(s.set_folder_active(other, cult(&s).id, true).is_err());
}

#[test]
fn exported_campaign_comes_back_complete_as_a_new_one() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("Emberfall").unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    s.set_folder_active(c, g.folders[0].id, false).unwrap();
    let voss = g.entities[0].id;
    s.move_entity(c, voss, 5.0, 6.0).unwrap();
    let mira = s.create_entity(c, &EntityInput { gm_notes: "note".into(), revealed: true, ..new("Mira", Kind::Player) }).unwrap();
    s.set_relation(c, &relation(voss, mira, -3, "despises")).unwrap();

    let file: CampaignFile = serde_json::from_str(&serde_json::to_string(&s.export(c).unwrap()).unwrap()).unwrap();
    let copy = s.import_campaign(&file).unwrap();
    assert_ne!(copy, c);
    let strip = |id| {
        let g = s.graph(id, Viewer::Gm).unwrap();
        let name = |i: i64| g.entities.iter().find(|e| e.id == i).unwrap().name.clone();
        let folder = |i: Option<i64>| i.map(|i| g.folders.iter().find(|f| f.id == i).unwrap().name.clone());
        let f: Vec<_> = g.folders.iter().map(|f| (f.name.clone(), folder(f.parent), f.active)).collect();
        let e: Vec<_> = g.entities.iter().map(|e| (e.name.clone(), e.kind, folder(e.folder), e.gm_notes.clone(), e.revealed, e.x)).collect();
        let r: Vec<_> = g.relations.iter().map(|r| (name(r.from), name(r.to), r.attitude, r.label.clone())).collect();
        format!("{f:?}{e:?}{r:?}")
    };
    assert_eq!(strip(copy), strip(c));
    // The copy still recognises its Foundry entries.
    s.import_world(copy, &world("Lord Voss")).unwrap();
    assert_eq!(s.graph(copy, Viewer::Gm).unwrap().entities.len(), 2);
}

#[test]
fn damaged_campaign_files_change_nothing() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &world("Voss")).unwrap();
    let good = s.export(c).unwrap();
    let mut circle = good.clone();
    let ids: Vec<_> = circle.folders.iter().map(|f| f.id).collect();
    circle.folders[0].parent = Some(ids[1]);
    circle.folders[1].parent = Some(ids[0]);
    let mut newer = good.clone();
    newer.version = 99;
    let mut dangling = good.clone();
    dangling.relations.push(ExportedRelation { from: 1, to: 999, attitude: 1, label: "x".into(), gm_notes: String::new(), revealed: false, by_player: false });
    for bad in [circle, newer, dangling] {
        assert!(s.import_campaign(&bad).is_err());
    }
    assert_eq!(s.campaigns().unwrap().len(), 1);
}

#[test]
fn opens_campaigns_from_version_0_1_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.1.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO folders(campaign,name) VALUES(1,'Town');").unwrap();
    drop(old);
    for _ in 0..2 {
        let s = Store::open(&path).unwrap();
        let g = s.graph(1, Viewer::Gm).unwrap();
        assert!(g.folders[0].name == "Town" && g.folders[0].active);
    }
    let backup = rusqlite::Connection::open(dir.path().join("campaigns-before-0.2.sqlite")).unwrap();
    let name: String = backup.query_row("SELECT name FROM campaigns", [], |r| r.get(0)).unwrap();
    assert_eq!(name, "Old");
}

#[test]
fn revealing_a_relation_can_reveal_both_entries() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let larin = s.create_entity(c, &new("Larin", Kind::Player)).unwrap();
    let brokc = s.create_entity(c, &new("Brokc", Kind::Player)).unwrap();
    s.create_entity(c, &new("Bystander", Kind::Npc)).unwrap();
    let friends = |revealed, reveal_entries| RelationInput { revealed, reveal_entries, ..relation(larin, brokc, 2, "friends") };
    let seen = || { let g = s.character_graph(c, larin).unwrap(); (g.entities.len(), g.relations.len()) };
    s.set_relation(c, &friends(false, true)).unwrap();
    assert_eq!(seen(), (1, 0), "a hidden relation must not reveal anyone");
    s.set_relation(c, &friends(true, true)).unwrap();
    assert_eq!(seen(), (2, 1));
    assert_eq!(s.graph(c, Viewer::Player).unwrap().entities.len(), 2);
}

fn guild() -> WorldData {
    let entity = |id: &str, folder: Option<&str>| ImportedEntity {
        id: id.into(), name: id.into(), kind: Kind::Npc, folder: folder.map(Into::into), image: None, token: None, alignment: None,
    };
    let mut w = world("Voss");
    w.folders.push(ImportedFolder { id: "f3".into(), name: "Harbour".into(), parent: None, document_type: "Actor".into() });
    w.entities.extend([entity("mayor", Some("f1")), entity("sailor", Some("f3")), entity("loner", None)]);
    w
}

fn names(s: &Store, c: i64) -> (Vec<String>, Vec<String>) {
    let g = s.graph(c, Viewer::Gm).unwrap();
    (g.folders.into_iter().map(|f| f.name).collect(), g.entities.into_iter().map(|e| e.name).collect())
}

#[test]
fn deleting_a_folder_takes_its_subfolders_and_entries_only() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &guild()).unwrap();
    let town = s.graph(c, Viewer::Gm).unwrap().folders.into_iter().find(|f| f.name == "Town").unwrap().id;
    let other = s.create_campaign("Other").unwrap();
    assert!(s.delete_folder(other, town).is_err());
    s.delete_folder(c, town).unwrap();
    assert_eq!(names(&s, c), (vec!["Harbour".into()], vec!["loner".into(), "sailor".into()]));
}

#[test]
fn selection_imports_only_what_was_picked_with_its_folders() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let mut w = guild();
    let left_out = w.select(&["a1".to_owned()].into());
    assert_eq!(left_out.len(), 3);
    s.import_world(c, &w).unwrap();
    // The parent folder comes along, the unrelated one does not.
    assert_eq!(names(&s, c), (vec!["Secret Cult".into(), "Town".into()], vec!["Voss".into()]));
}

#[test]
fn deleted_and_left_out_entries_are_remembered_until_picked_again() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &guild()).unwrap();
    let g = s.graph(c, Viewer::Gm).unwrap();
    s.delete_entity(c, g.entities.iter().find(|e| e.name == "loner").unwrap().id).unwrap();
    s.delete_folder(c, g.folders.iter().find(|f| f.name == "Harbour").unwrap().id).unwrap();
    // An entry that is in the campaign is never marked as left out.
    s.remember_skipped(c, &["never-wanted".into(), "a1".into()]).unwrap();
    let skipped = |c| { let mut v: Vec<_> = s.import_state(c).unwrap().skipped.into_iter().collect(); v.sort(); v };
    assert_eq!(skipped(c), ["loner", "never-wanted", "sailor"]);
    assert!(s.import_state(c).unwrap().present.contains_key("a1"));
    let copy = s.import_campaign(&s.export(c).unwrap()).unwrap();
    assert_eq!(skipped(copy), skipped(c));
    let mut again = guild();
    again.select(&["loner".to_owned()].into());
    s.import_world(c, &again).unwrap();
    assert_eq!(skipped(c), ["never-wanted", "sailor"]);
}

#[test]
fn campaigns_can_be_renamed_and_deleted_without_touching_others() {
    let s = Store::in_memory().unwrap();
    let (a, b) = (s.create_campaign("A").unwrap(), s.create_campaign("B").unwrap());
    for c in [a, b] {
        s.import_world(c, &guild()).unwrap();
        s.remember_skipped(c, &["gone".into()]).unwrap();
        let g = s.graph(c, Viewer::Gm).unwrap();
        s.set_relation(c, &relation(g.entities[0].id, g.entities[1].id, 1, "x")).unwrap();
        s.set_image(c, g.entities[0].id, Some("shared.png")).unwrap();
        s.set_image(c, g.entities[1].id, Some(if c == a { "only-a.png" } else { "only-b.png" })).unwrap();
    }
    s.rename_campaign(b, " Better name ").unwrap();
    assert!(s.rename_campaign(b, "  ").is_err() && s.rename_campaign(99, "x").is_err());
    // Only pictures no other campaign uses may be removed from disk.
    assert_eq!(s.delete_campaign(a).unwrap(), ["only-a.png"]);
    assert!(s.delete_campaign(a).is_err());
    let left = s.campaigns().unwrap();
    assert_eq!((left.len(), left[0].name.as_str()), (1, "Better name"));
    let (ga, gb) = (s.graph(a, Viewer::Gm).unwrap(), s.graph(b, Viewer::Gm).unwrap());
    assert_eq!((ga.folders.len(), ga.entities.len(), ga.relations.len()), (0, 0, 0));
    assert_eq!((gb.folders.len(), gb.entities.len(), gb.relations.len()), (3, 4, 1));
    assert!(s.import_state(a).unwrap().skipped.is_empty());
}

#[test]
fn moved_entries_stay_put_when_foundry_is_imported_again() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &guild()).unwrap();
    let entity = |n: &str| s.graph(c, Viewer::Gm).unwrap().entities.into_iter().find(|e| e.name == n).unwrap();
    let harbour = entity("sailor").folder;
    let mine = s.create_entity(c, &new("Mine", Kind::Item)).unwrap();
    let heroes = s.create_folder(c, " Heroes ", None).unwrap();
    let inner = s.create_folder(c, "Inner", Some(heroes)).unwrap();
    s.move_to_folder(c, &[entity("mayor").id, mine], Some(inner)).unwrap();
    s.move_to_folder(c, &[entity("sailor").id], None).unwrap();
    // Changing the folder in the edit form counts as a move, other edits do not.
    s.update_entity(c, entity("loner").id, &EntityInput { folder: Some(heroes), ..new("loner", Kind::Npc) }).unwrap();
    s.update_entity(c, entity("Voss").id, &EntityInput { folder: entity("Voss").folder, ..new("Voss", Kind::Enemy) }).unwrap();
    let mut moved: Vec<_> = s.import_state(c).unwrap().moved.into_iter().collect();
    moved.sort();
    assert_eq!(moved, ["loner", "mayor", "sailor"]);
    s.import_world(c, &guild()).unwrap();
    assert_eq!((entity("mayor").folder, entity("Mine").folder), (Some(inner), Some(inner)));
    assert_eq!((entity("sailor").folder, entity("loner").folder), (None, Some(heroes)));
    let copy = s.import_campaign(&s.export(c).unwrap()).unwrap();
    assert_eq!(s.import_state(copy).unwrap().moved.len(), 3);

    let other = s.create_campaign("Other").unwrap();
    assert!(s.create_folder(c, "  ", None).is_err() && s.create_folder(other, "x", harbour).is_err());
    assert!(s.move_to_folder(other, &[mine], None).is_err());
    let elsewhere = s.create_entity(other, &new("Elsewhere", Kind::Npc)).unwrap();
    assert!(s.move_to_folder(c, &[mine, elsewhere], None).is_err());
    assert_eq!(entity("Mine").folder, Some(inner), "a refused move changes nothing");
}

#[test]
fn several_campaigns_are_imported_together_or_not_at_all() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("A").unwrap();
    let good = s.export(c).unwrap();
    let bad = CampaignFile { version: 99, ..good.clone() };
    assert!(s.import_campaigns(&[good.clone(), bad]).is_err());
    assert_eq!(s.campaigns().unwrap().len(), 1);
    assert_eq!(s.import_campaigns(&[good.clone(), good]).unwrap().len(), 2);
}

#[test]
fn opens_campaigns_from_version_0_4_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.4.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO entities(campaign,name,kind,foundry_id) VALUES(1,'Voss','npc','a1');").unwrap();
    drop(old);
    let s = Store::open(&path).unwrap();
    assert_eq!(s.graph(1, Viewer::Gm).unwrap().entities[0].name, "Voss");
    assert!(s.import_state(1).unwrap().moved.is_empty());
    assert!(dir.path().join("campaigns-before-0.5.sqlite").exists());
}

#[test]
fn opens_campaigns_from_version_0_5_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.5.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO folders(campaign,name) VALUES(1,'Town'); INSERT INTO entities(campaign,name,kind,folder) VALUES(1,'Voss','npc',1);").unwrap();
    drop(old);
    assert_eq!(tree(&Store::open(&path).unwrap(), 1), "Town[Voss]");
    assert!(dir.path().join("campaigns-before-0.6.sqlite").exists());
}

fn tree(s: &Store, c: i64) -> String {
    let g = s.graph(c, Viewer::Gm).unwrap();
    fn walk(g: &Graph, parent: Option<i64>) -> String {
        let folders = g.folders.iter().filter(|f| f.parent == parent).map(|f| format!("{}[{}]", f.name, walk(g, Some(f.id))));
        let entries = g.entities.iter().filter(|e| e.folder == parent).map(|e| e.name.clone());
        folders.chain(entries).collect::<Vec<_>>().join(" ")
    }
    walk(&g, None)
}

fn arranged() -> (Store, i64, impl Fn(&Store, &str) -> i64) {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    s.import_world(c, &guild()).unwrap();
    let id = move |s: &Store, n: &str| {
        let g = s.graph(c, Viewer::Gm).unwrap();
        g.entities.iter().find(|e| e.name == n).map(|e| e.id).or(g.folders.iter().find(|f| f.name == n).map(|f| f.id)).unwrap()
    };
    (s, c, id)
}

#[test]
fn entries_and_folders_can_be_arranged_and_sorted_again() {
    let (s, c, id) = arranged();
    assert_eq!(tree(&s, c), "Harbour[sailor] Town[Secret Cult[Voss] mayor] loner");
    let before = |n: &str| Some(Anchor { id: id(&s, n), after: false });
    let after = |n: &str| Some(Anchor { id: id(&s, n), after: true });
    s.place(c, Branch::Folder, &[id(&s, "Town")], None, before("Harbour")).unwrap();
    s.place(c, Branch::Entry, &[id(&s, "sailor"), id(&s, "loner")], Some(id(&s, "Town")), before("mayor")).unwrap();
    s.place(c, Branch::Entry, &[id(&s, "sailor")], Some(id(&s, "Town")), after("mayor")).unwrap();
    assert_eq!(tree(&s, c), "Town[Secret Cult[Voss] loner mayor sailor] Harbour[]");
    s.place(c, Branch::Entry, &[id(&s, "sailor")], Some(id(&s, "Town")), before("loner")).unwrap();
    s.place(c, Branch::Folder, &[id(&s, "Secret Cult")], Some(id(&s, "Harbour")), None).unwrap();
    let wanted = "Town[sailor loner mayor] Harbour[Secret Cult[Voss]]";
    assert_eq!(tree(&s, c), wanted);
    // Foundry imports and campaign files keep the arrangement.
    s.import_world(c, &guild()).unwrap();
    assert_eq!(tree(&s, c), wanted);
    let copy = s.import_campaign(&s.export(c).unwrap()).unwrap();
    s.import_world(copy, &guild()).unwrap();
    assert_eq!(tree(&s, copy), wanted);
    s.sort_folder(c, Some(id(&s, "Town"))).unwrap();
    s.sort_folder(c, None).unwrap();
    assert_eq!(tree(&s, c), "Harbour[Secret Cult[Voss]] Town[loner mayor sailor]");
}

#[test]
fn changing_the_order_alone_does_not_detach_from_foundry() {
    let (s, c, id) = arranged();
    s.place(c, Branch::Entry, &[id(&s, "mayor")], Some(id(&s, "Town")), None).unwrap();
    s.place(c, Branch::Folder, &[id(&s, "Town")], None, Some(Anchor { id: id(&s, "Harbour"), after: false })).unwrap();
    let state = s.import_state(c).unwrap();
    assert!(state.moved.is_empty() && state.moved_folders.is_empty());
}

#[test]
fn folders_never_end_up_inside_themselves() {
    let (s, c, id) = arranged();
    let (town, cult, harbour) = (id(&s, "Town"), id(&s, "Secret Cult"), id(&s, "Harbour"));
    for into in [town, cult] {
        assert!(s.place(c, Branch::Folder, &[town], Some(into), None).is_err());
    }
    // Foundry now nests Harbour in Town while the GM put Town into Harbour.
    s.place(c, Branch::Folder, &[town], Some(harbour), None).unwrap();
    let mut w = guild();
    w.folders.iter_mut().find(|f| f.name == "Harbour").unwrap().parent = Some("f1".into());
    s.import_world(c, &w).unwrap();
    assert_eq!(tree(&s, c), "Harbour[Town[Secret Cult[Voss] mayor] sailor] loner");
    // Foundry swapping parent and child is followed when the GM moved neither.
    let (s, c, _) = arranged();
    let mut w = guild();
    w.folders[0].parent = Some("f2".into());
    w.folders[1].parent = None;
    s.import_world(c, &w).unwrap();
    assert_eq!(tree(&s, c), "Harbour[sailor] Secret Cult[Town[mayor] Voss] loner");
}

#[test]
fn refused_arrangements_change_nothing() {
    let (s, c, id) = arranged();
    let was = tree(&s, c);
    let other = s.create_campaign("Other").unwrap();
    let foreign = s.create_folder(other, "Foreign", None).unwrap();
    assert!(s.place(c, Branch::Entry, &[id(&s, "mayor")], Some(foreign), None).is_err());
    assert!(s.place(other, Branch::Entry, &[id(&s, "mayor")], None, None).is_err());
    let wrong = Some(Anchor { id: id(&s, "sailor"), after: true });
    assert!(s.place(c, Branch::Entry, &[id(&s, "mayor")], None, wrong).is_err(), "the anchor is in another folder");
    assert_eq!(tree(&s, c), was);
}

#[test]
fn categories_can_be_made_changed_and_removed() {
    let (s, c, id) = arranged();
    let gods = s.create_category(c, " Gods ", "#2fa39a").unwrap();
    let voss = |s: &Store| s.graph(c, Viewer::Gm).unwrap().entities.into_iter().find(|e| e.name == "Voss").unwrap();
    let kind = voss(&s).kind;
    let input = |s: &Store, category| EntityInput { category, folder: voss(s).folder, ..new("Voss", kind) };
    s.update_entity(c, id(&s, "Voss"), &input(&s, Some(gods))).unwrap();
    s.update_category(c, gods, "Deities", "#d0639b").unwrap();
    s.update_category(c, gods, "deities", "#d0639b").unwrap();
    s.import_world(c, &guild()).unwrap();
    assert_eq!(voss(&s).category, Some(gods), "Foundry imports keep it");
    let copy = s.import_campaign(&s.export(c).unwrap()).unwrap();
    let g = s.graph(copy, Viewer::Gm).unwrap();
    assert_eq!((g.categories[0].name.as_str(), g.categories[0].color.as_str()), ("deities", "#d0639b"));
    assert_eq!(g.entities.iter().find(|e| e.name == "Voss").unwrap().category, Some(g.categories[0].id));
    assert_ne!(g.categories[0].id, gods);
    s.delete_category(c, gods).unwrap();
    assert_eq!((voss(&s).category, voss(&s).kind), (None, kind));
    // Refused: taken or missing names, broken colours, other campaigns.
    s.create_category(c, "Gods", "#2fa39a").unwrap();
    for (name, color) in [("gods", "#2fa39a"), ("NPCs", "#2fa39a"), (" ", "#2fa39a"), ("Ships", "red"), ("Ships", "#12345\u{e9}")] {
        assert!(s.create_category(c, name, color).is_err(), "{name} {color}");
    }
    let foreign = g.categories[0].id;
    assert!(s.update_entity(c, id(&s, "Voss"), &input(&s, Some(foreign))).is_err());
    assert!(s.delete_category(c, foreign).is_err());
}

#[test]
fn players_only_learn_of_categories_they_can_see() {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let (gods, cult) = (s.create_category(c, "Gods", "#2fa39a").unwrap(), s.create_category(c, "SecretCult", "#2fa39a").unwrap());
    let ships = s.create_category(c, "Ships", "#2fa39a").unwrap();
    let mira = s.create_entity(c, &new("Mira", Kind::Player)).unwrap();
    let sun = s.create_entity(c, &EntityInput { category: Some(gods), revealed: true, ..new("Sun", Kind::Npc) }).unwrap();
    s.create_entity(c, &EntityInput { category: Some(ships), revealed: true, ..new("Gull", Kind::Npc) }).unwrap();
    s.create_entity(c, &EntityInput { category: Some(cult), ..new("Voss", Kind::Npc) }).unwrap();
    s.set_relation(c, &RelationInput { revealed: true, ..relation(mira, sun, 2, "prays to") }).unwrap();
    let names = |g: Graph| g.categories.into_iter().map(|c| c.name).collect::<Vec<_>>();
    assert_eq!(names(s.graph(c, Viewer::Gm).unwrap()), ["Gods", "SecretCult", "Ships"]);
    assert_eq!(names(s.graph(c, Viewer::Player).unwrap()), ["Gods", "Ships"]);
    assert_eq!(names(s.character_graph(c, mira).unwrap()), ["Gods"]);
}

#[test]
fn opens_campaigns_from_version_0_6_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.6.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO entities(campaign,name,kind) VALUES(1,'Voss','enemy');").unwrap();
    drop(old);
    let s = Store::open(&path).unwrap();
    let gods = s.create_category(1, "Gods", "#2fa39a").unwrap();
    s.update_entity(1, 1, &EntityInput { category: Some(gods), ..new("Voss", Kind::Enemy) }).unwrap();
    s.delete_category(1, gods).unwrap();
    let voss = &s.graph(1, Viewer::Gm).unwrap().entities[0];
    assert_eq!((voss.kind, voss.category), (Kind::Enemy, None));
    assert!(dir.path().join("campaigns-before-0.7.sqlite").exists());
}

#[test]
fn a_renamed_folder_keeps_its_name_when_foundry_is_imported_again() {
    let (s, c, id) = arranged();
    s.rename_folder(c, id(&s, "Town"), " Emberfall ").unwrap();
    // Saving the same name again is not a change of name.
    s.rename_folder(c, id(&s, "Harbour"), "Harbour").unwrap();
    let mut w = guild();
    for f in &mut w.folders {
        f.name = format!("{} (Foundry)", f.name);
    }
    s.import_world(c, &w).unwrap();
    let names = |c| {
        let mut n: Vec<_> = s.graph(c, Viewer::Gm).unwrap().folders.into_iter().map(|f| f.name).collect();
        n.sort();
        n
    };
    let wanted = ["Emberfall", "Harbour (Foundry)", "Secret Cult (Foundry)"];
    assert_eq!(names(c), wanted);
    let copy = s.import_campaign(&s.export(c).unwrap()).unwrap();
    s.import_world(copy, &w).unwrap();
    assert_eq!(names(copy), wanted);
    assert!(s.rename_folder(c, id(&s, "Emberfall"), "  ").is_err());
    assert!(s.rename_folder(copy, id(&s, "Emberfall"), "X").is_err(), "belongs to another campaign");
}

#[test]
fn opens_campaigns_from_version_0_7_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.7.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO folders(campaign,name) VALUES(1,'Town');").unwrap();
    drop(old);
    let s = Store::open(&path).unwrap();
    s.rename_folder(1, 1, "City").unwrap();
    assert_eq!(tree(&s, 1), "City[]");
    assert!(dir.path().join("campaigns-before-0.8.sqlite").exists());
}

#[test]
fn opens_campaigns_from_version_0_10_and_keeps_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("campaigns.sqlite");
    let old = rusqlite::Connection::open(&path).unwrap();
    old.execute_batch(include_str!("fixtures/schema-0.10.sql")).unwrap();
    old.execute_batch("INSERT INTO campaigns VALUES(1,'Old'); INSERT INTO entities(campaign,name,kind,revealed) VALUES(1,'Mira','player',1),(1,'Voss','npc',1);
        INSERT INTO relations(campaign,source,target,attitude,label,revealed) VALUES(1,2,1,-1,'wary',1);").unwrap();
    drop(old);
    let s = Store::open(&path).unwrap();
    let g = s.character_graph(1, 1).unwrap();
    assert_eq!((g.entities.len(), g.relations.len()), (2, 1), "nothing changes for old campaigns");
    assert!(dir.path().join("campaigns-before-0.11.sqlite").exists());
}

struct Table { s: Store, c: i64, mira: i64, borin: i64, voss: i64 }

/// Two player characters and an NPC, all revealed, without relations.
fn table() -> Table {
    let s = Store::in_memory().unwrap();
    let c = s.create_campaign("E").unwrap();
    let add = |n: &str, k| s.create_entity(c, &EntityInput { revealed: true, ..new(n, k) }).unwrap();
    let (mira, borin, voss) = (add("Mira", Kind::Player), add("Borin", Kind::Player), add("Voss", Kind::Npc));
    Table { s, c, mira, borin, voss }
}

impl Table {
    /// Names and "from>to:attitude" lines in the view of a character, or of the whole party.
    fn view(&self, character: Option<i64>) -> String {
        let g = match character { Some(id) => self.s.character_graph(self.c, id), None => self.s.graph(self.c, Viewer::Player) }.unwrap();
        let name = |id: i64| g.entities.iter().find(|e| e.id == id).unwrap().name.clone();
        let mut lines: Vec<_> = g.relations.iter().map(|r| format!("{}>{}:{}", name(r.from), name(r.to), r.attitude)).collect();
        lines.sort();
        let mut names: Vec<_> = g.entities.iter().map(|e| e.name.clone()).collect();
        names.sort();
        format!("{} | {}", names.join(","), lines.join(","))
    }
    fn show(&self, id: i64, introduced: bool, audience: Option<Vec<i64>>) {
        self.s.set_visibility(self.c, &VisibilityInput { ids: vec![id], revealed: true, introduced, audience }).unwrap();
    }
    fn stance(&self, from: i64, to: i64, attitude: i64, revealed: bool) {
        self.s.set_stance(self.c, &[from], &StanceInput { from, to, attitude, revealed, ..Default::default() }).unwrap();
    }
}

#[test]
fn an_introduced_entry_shows_its_feelings_only_after_the_player_decides() {
    let t = table();
    let voss_sees = |to, revealed| t.s.set_relation(t.c, &RelationInput { revealed, ..relation(t.voss, to, -2, "") }).unwrap();
    voss_sees(t.borin, false);
    assert_eq!(t.view(Some(t.mira)), "Mira | ");
    t.show(t.voss, true, None);
    assert_eq!(t.view(Some(t.mira)), "Mira,Voss | ");
    voss_sees(t.mira, true);
    assert_eq!(t.view(Some(t.mira)), "Mira,Voss | ", "waits for the player");
    assert_eq!(t.view(None), "Borin,Mira,Voss | ", "also in the view everyone shares");
    t.stance(t.mira, t.voss, 1, false);
    assert_eq!(t.view(Some(t.mira)), "Mira,Voss | Mira>Voss:1,Voss>Mira:-2");
    // Not switched on by the GM: it stays hidden even after deciding.
    t.stance(t.borin, t.voss, 0, false);
    assert_eq!(t.view(Some(t.borin)), "Borin,Voss | Borin>Voss:0");
}

#[test]
fn players_choose_whether_others_see_their_feelings() {
    let t = table();
    t.show(t.mira, true, None);
    t.show(t.borin, true, None);
    t.stance(t.mira, t.borin, -1, false);
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira | Mira>Borin:-1");
    t.stance(t.borin, t.mira, 2, true);
    assert_eq!(t.view(Some(t.borin)), "Borin,Mira | Borin>Mira:2", "Mira keeps hers private");
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira | Borin>Mira:2,Mira>Borin:-1");
    t.stance(t.mira, t.borin, -1, true);
    assert_eq!(t.view(Some(t.borin)), "Borin,Mira | Borin>Mira:2,Mira>Borin:-1");
    let gm = t.s.graph(t.c, Viewer::Gm).unwrap();
    assert!(gm.relations.len() == 2 && gm.relations.iter().all(|r| r.by_player), "the GM sees both");
}

#[test]
fn an_audience_limits_who_sees_an_entry() {
    let t = table();
    t.show(t.voss, true, Some(vec![t.mira]));
    assert_eq!((t.view(Some(t.mira)), t.view(Some(t.borin)), t.view(None)), ("Mira,Voss | ".into(), "Borin | ".into(), "Borin,Mira | ".into()));
    // A relation does not get around it, and nothing tells who else is in the audience.
    t.s.set_relation(t.c, &RelationInput { revealed: true, ..relation(t.voss, t.borin, 1, "") }).unwrap();
    assert_eq!(t.view(Some(t.borin)), "Borin | ");
    let seen = serde_json::to_string(&t.s.character_graph(t.c, t.mira).unwrap()).unwrap();
    assert!(!seen.contains("\"introduced\":true") && seen.contains("\"audience\":null"));
    assert!(t.s.set_visibility(t.c, &VisibilityInput { ids: vec![t.mira], audience: Some(vec![t.voss]), ..Default::default() }).is_err());
    // Editing the entry keeps the audience, and so does a campaign file.
    t.s.update_entity(t.c, t.voss, &EntityInput { revealed: true, ..new("Lord Voss", Kind::Npc) }).unwrap();
    assert_eq!(t.view(Some(t.borin)), "Borin | ");
    t.stance(t.mira, t.voss, 3, false);
    let file = t.s.export(t.c).unwrap();
    assert_eq!(file.version, 2, "older versions must refuse it");
    let copy = copy_of(&t);
    let id = |n: &str| copy.s.graph(copy.c, Viewer::Gm).unwrap().entities.iter().find(|e| e.name == n).unwrap().id;
    assert_eq!((copy.view(Some(id("Mira"))), copy.view(Some(id("Borin")))), ("Lord Voss,Mira | Mira>Lord Voss:3".into(), "Borin | ".into()));
    // Without its audience the entry must not open up to everyone.
    copy.s.delete_entity(copy.c, id("Mira")).unwrap();
    assert_eq!(copy.view(None), "Borin | ");
}

fn copy_of(t: &Table) -> Table {
    let s = Store::in_memory().unwrap();
    let c = s.import_campaign(&t.s.export(t.c).unwrap()).unwrap();
    Table { s, c, mira: 0, borin: 0, voss: 0 }
}

#[test]
fn players_can_only_speak_for_their_own_characters() {
    let t = table();
    t.show(t.borin, true, None);
    let lich = t.s.create_entity(t.c, &new("Lich", Kind::Enemy)).unwrap();
    let say = |own: &[i64], from, to, attitude| t.s.set_stance(t.c, own, &StanceInput { from, to, attitude, ..Default::default() });
    assert!(say(&[t.mira], t.borin, t.mira, 1).is_err(), "someone else's character");
    assert!(say(&[], t.mira, t.borin, 1).is_err());
    assert!(say(&[t.mira], t.mira, t.mira, 1).is_err());
    assert!(say(&[t.mira], t.mira, t.borin, 9).is_err());
    let hidden = say(&[t.mira], t.mira, lich, 1).unwrap_err().to_string();
    assert_eq!(hidden, say(&[t.mira], t.mira, 9999, 1).unwrap_err().to_string(), "no hint that it exists");
    // What the GM had set in secret is not lost.
    t.s.set_relation(t.c, &RelationInput { gm_notes: "curse".into(), ..relation(t.mira, t.borin, 3, "charmed") }).unwrap();
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira | ");
    say(&[t.mira], t.mira, t.borin, -1).unwrap();
    say(&[t.mira], t.mira, t.borin, -2).unwrap();
    let r = t.s.graph(t.c, Viewer::Gm).unwrap().relations.remove(0);
    assert_eq!((r.attitude, r.gm_notes.as_str()), (-2, "curse\n\u{21a9} 3 charmed"));
}

#[test]
fn players_can_take_back_how_their_character_sees_someone() {
    let t = table();
    t.show(t.voss, true, None);
    t.show(t.borin, true, None);
    let gm_sets = |from, to, notes: &str, revealed| t.s.set_relation(t.c, &RelationInput { gm_notes: notes.into(), revealed, ..relation(from, to, -2, "") }).unwrap();
    gm_sets(t.voss, t.mira, "", true);
    t.stance(t.mira, t.voss, 0, true);
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira,Voss | Mira>Voss:0,Voss>Mira:-2");
    let forget = |own: &[i64], from, to| t.s.remove_stance(t.c, own, from, to);
    assert!(forget(&[t.mira], t.voss, t.mira).is_err(), "not how others see them");
    assert!(forget(&[t.borin], t.mira, t.voss).is_err(), "not for someone else");
    forget(&[t.mira], t.mira, t.voss).unwrap();
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira,Voss | ", "undecided again");
    assert!(forget(&[t.mira], t.mira, t.voss).is_err());

    // Set by the GM and visible: it can go, but notes stay with the GM.
    gm_sets(t.mira, t.borin, "charmed", true);
    forget(&[t.mira], t.mira, t.borin).unwrap();
    assert_eq!(t.view(Some(t.mira)), "Borin,Mira,Voss | ");
    let gm = t.s.graph(t.c, Viewer::Gm).unwrap();
    let kept = gm.relations.iter().find(|r| r.from == t.mira).unwrap();
    assert_eq!((kept.gm_notes.as_str(), kept.revealed, kept.by_player), ("charmed", false, false));
    // A hidden one answers as if it did not exist.
    assert_eq!(forget(&[t.mira], t.mira, t.borin).unwrap_err().to_string(), forget(&[t.mira], t.mira, 9999).unwrap_err().to_string());
}
