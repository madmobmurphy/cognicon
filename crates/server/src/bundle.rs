// SPDX-License-Identifier: AGPL-3.0-or-later
// Copyright (C) 2027 Ultima Nobis
//! Campaign files: a zip with one or more campaigns and the pictures they use.
//! One campaign is `campaign.json`, several are `campaigns/1.json` and so on.
use crate::{store_image, App, MAX_IMAGE};
use anyhow::{bail, ensure, Context, Result};
use cognicon_core::store::CampaignFile;
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufReader, BufWriter, Read, Seek, Write};
use zip::{write::SimpleFileOptions, CompressionMethod, ZipArchive, ZipWriter};

/// Upload limit, and twice that for what a file may unpack to.
pub const MAX_FILE: u64 = 4 << 30;
const MAX_JSON: u64 = 256 << 20;

/// Returns a name for the file and the file itself.
pub fn write(app: &App, campaigns: &[i64]) -> Result<(String, File)> {
    ensure!(!campaigns.is_empty(), "choose at least one campaign");
    let data = campaigns.iter().map(|c| app.store.export(*c)).collect::<Result<Vec<_>>>()?;
    let mut out = tempfile::tempfile()?;
    let mut zip = ZipWriter::new(BufWriter::new(&mut out));
    let options = SimpleFileOptions::default().large_file(true);
    for (i, campaign) in data.iter().enumerate() {
        let name = if data.len() == 1 { "campaign.json".into() } else { format!("campaigns/{}.json", i + 1) };
        zip.start_file(name, options.compression_method(CompressionMethod::Deflated))?;
        zip.write_all(&serde_json::to_vec(campaign)?)?;
    }
    let images: HashSet<&String> = data.iter().flat_map(|d| &d.entities).filter_map(|e| e.image.as_ref()).collect();
    for name in images {
        // A picture that went missing should not block the backup of everything else.
        let Ok(bytes) = std::fs::read(app.images.join(name)) else { continue };
        zip.start_file(format!("images/{name}"), options.compression_method(CompressionMethod::Stored))?;
        zip.write_all(&bytes)?;
    }
    zip.finish()?.flush()?;
    out.rewind()?;
    let name = if data.len() == 1 { data[0].name.clone() } else { format!("Cognicon {} campaigns", data.len()) };
    Ok((name, out))
}

pub fn read(app: &App, file: File) -> Result<Vec<i64>> {
    let mut zip = ZipArchive::new(BufReader::new(file)).ok().context("this is not a Cognicon campaign file")?;
    let mut names = vec!["campaign.json".to_owned()];
    if zip.index_for_name("campaign.json").is_none() {
        names = (1..).map(|i| format!("campaigns/{i}.json")).take_while(|n| zip.index_for_name(n).is_some()).collect();
    }
    ensure!(!names.is_empty(), "this is not a Cognicon campaign file");
    let (mut data, mut left) = (Vec::<CampaignFile>::new(), MAX_JSON);
    for name in names {
        let mut json = Vec::new();
        zip.by_name(&name)?.take(left).read_to_end(&mut json)?;
        left -= json.len() as u64;
        data.push(serde_json::from_slice(&json).ok().context("this campaign file is damaged")?);
    }
    let (mut saved, mut total) = (HashMap::<String, Option<String>>::new(), 0);
    for e in data.iter_mut().flat_map(|d| &mut d.entities) {
        let Some(old) = e.image.take() else { continue };
        if !saved.contains_key(&old) {
            let mut bytes = Vec::new();
            if let Ok(entry) = zip.by_name(&format!("images/{old}")) {
                entry.take(MAX_IMAGE as u64 + 1).read_to_end(&mut bytes)?;
            }
            total += bytes.len() as u64;
            if total > 2 * MAX_FILE {
                bail!("this campaign file is too large");
            }
            // Named by content again, so names inside the file are never used as paths.
            saved.insert(old.clone(), store_image(app, &bytes)?);
        }
        e.image = saved[&old].clone();
    }
    app.store.import_campaigns(&data)
}
