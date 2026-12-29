// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Runs against tools/mock-foundry, or a real server through the same variables.
use cognicon_core::foundry::Kind;
use cognicon_server::live::Live;

fn target() -> (String, String, String) {
    let var = |k: &str, d: &str| std::env::var(k).unwrap_or_else(|_| d.into());
    (var("FOUNDRY_TEST_URL", "http://127.0.0.1:30123"), var("FOUNDRY_TEST_USER", "gamemaster"), var("FOUNDRY_TEST_PASSWORD", "swordfish"))
}

#[tokio::test]
#[ignore = "needs a Foundry server or the mock"]
async fn reads_the_running_world() {
    let (url, user, password) = target();
    let live = Live::login(&url, &user, &password).await.unwrap();
    let world = live.world().await.unwrap();
    println!("{} folders, {} entries", world.folders.len(), world.entities.len());
    assert!(!world.entities.is_empty());
    if std::env::var("FOUNDRY_TEST_URL").is_err() {
        let voss = world.entities.iter().find(|e| e.name == "Voss").unwrap();
        assert_eq!(voss.kind, Kind::Npc);
        let path = voss.image.clone().unwrap();
        let away = "http://localhost:30123/art/voss.png".to_owned();
        let got = live.images([path.clone(), away].into(), 1 << 20).await;
        assert_eq!(got.keys().collect::<Vec<_>>(), [&path]);
    }
}

#[tokio::test]
#[ignore = "needs a Foundry server or the mock"]
async fn reports_wrong_credentials_clearly() {
    let (url, user, _) = target();
    let error = |r: anyhow::Result<Live>| r.err().unwrap().to_string();
    assert!(error(Live::login(&url, &user, "wrong").await).contains("password"));
    assert!(error(Live::login(&url, "nobody-here", "x").await).contains("no user"));
}
