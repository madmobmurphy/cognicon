// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Every text in the app must exist in every language, with the same placeholders.
use cognicon_server::LANGUAGES;
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};

const APP: &str = include_str!("../web/app.js");
const PAGE: &str = include_str!("../web/index.html");

/// The string literal that starts at `text`, which begins with a quote.
fn literal(text: &str) -> &str {
    &text[1..1 + text[1..].find('"').expect("closing quote")]
}

/// English text -> whether it is a text with a number, which needs plural forms.
fn texts() -> BTreeMap<&'static str, bool> {
    let mut all = BTreeMap::new();
    for start in ["tr(\"", "msg(\"", "trNodes(\""] {
        for (i, _) in APP.match_indices(start) {
            all.insert(literal(&APP[i + start.len() - 1..]), false);
        }
    }
    for (i, _) in APP.match_indices("trn(").filter(|(i, _)| !APP[..*i].ends_with("function ")) {
        let one = APP[i..].find('"').unwrap() + i;
        let many = one + literal(&APP[one..]).len() + 2;
        let many = many + APP[many..].find('"').unwrap();
        all.insert(literal(&APP[many..]), true);
    }
    for (i, _) in PAGE.match_indices(" data-t=").chain(PAGE.match_indices(" data-t-")) {
        let quote = i + PAGE[i..].find('"').unwrap();
        all.insert(literal(&PAGE[quote..]), false);
    }
    all
}

fn placeholders(text: &str) -> BTreeSet<&str> {
    text.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|(name, _)| name).collect()
}

/// Plural forms that `Intl.PluralRules` asks for with whole numbers.
fn forms(code: &str) -> &'static [&'static str] {
    match code {
        "ru" | "uk" => &["one", "few", "many", "other"],
        "zh" | "ja" => &["other"],
        "fr" | "es" | "it" => &["one", "many", "other"],
        _ => &["one", "other"],
    }
}

#[test]
fn every_language_has_every_text() {
    let texts = texts();
    assert!(texts.len() > 250, "only found {} texts", texts.len());
    let mut problems = Vec::new();
    for (code, json) in LANGUAGES {
        let words: Map<String, Value> = serde_json::from_str(json).unwrap_or_else(|e| panic!("{code}: {e}"));
        for (text, counted) in &texts {
            let Some(found) = words.get(*text) else { problems.push(format!("{code} lacks: {text}")); continue };
            let versions: Vec<&str> = if *counted {
                forms(code).iter().map(|f| found[*f].as_str().unwrap_or("")).collect()
            } else {
                vec![found.as_str().unwrap_or("")]
            };
            for version in versions {
                if version.trim().is_empty() || placeholders(version) != placeholders(text) {
                    problems.push(format!("{code} is wrong: {text} -> {version}"));
                }
            }
        }
        problems.extend(words.keys().filter(|k| !texts.contains_key(k.as_str())).map(|k| format!("{code} has an unused text: {k}")));
    }
    assert!(problems.is_empty(), "{} problems\n{}", problems.len(), problems.join("\n"));
}

/// Messages are translated in the page, so the page must know them all.
#[test]
fn the_page_knows_every_server_message() {
    let texts = texts();
    let sources = [
        include_str!("../src/lib.rs"), include_str!("../src/auth.rs"), include_str!("../src/live.rs"),
        include_str!("../src/bundle.rs"), include_str!("../../core/src/store.rs"), include_str!("../../core/src/foundry.rs"),
    ];
    let mut missing = Vec::new();
    for line in sources.iter().flat_map(|s| s.lines()) {
        if !["ensure!(", "bail!(", ".context(\"", "anyhow!(\"", "fail(StatusCode", "\"error\": \""].iter().any(|m| line.contains(m)) {
            continue;
        }
        let Some(message) = line.split('"').skip(1).step_by(2).last() else { continue };
        if message.contains(' ') && !message.contains('{') && !message.contains("=?") && !texts.contains_key(message) {
            missing.push(message);
        }
    }
    assert!(missing.is_empty(), "{missing:#?}");
}

/// For adding a language: `cargo test -p cognicon-server --test languages -- --ignored --nocapture`
#[test]
#[ignore]
fn print_texts() {
    println!("{}", serde_json::to_string_pretty(&texts()).unwrap());
}
