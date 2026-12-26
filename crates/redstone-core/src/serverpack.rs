//! Merging a server's resource packs into the one zip it hands to players,
//! as backend/serverpack.js does: each zip read as a pack (a wrapper folder
//! taken off, anything that is not part of a pack left out), the first in
//! the list winning, and the result deterministic — sorted entries, one fixed
//! time — so the same packs always give the same bytes and the same SHA-1.

use sha1::{Digest, Sha1};
use std::collections::{BTreeMap, BTreeSet};
use std::io::{Cursor, Read, Write};

fn is_pack_path(n: &str) -> bool {
    n.starts_with("assets/") || n.starts_with("overlays/") || n == "pack.mcmeta" || n == "pack.png"
}

/// The folder a pack zipped from its folder has everything in, or "".
pub fn wrapper_prefix(names: &[String]) -> String {
    if names.iter().any(|n| n == "pack.mcmeta") { return String::new(); }
    let c: BTreeSet<String> = names.iter().filter_map(|n| {
        let (dir, rest) = n.split_once('/')?;
        (rest == "pack.mcmeta" && !dir.is_empty()).then(|| format!("{dir}/"))
    }).collect();
    if c.len() == 1 { c.into_iter().next().unwrap() } else { String::new() }
}

pub struct Pack { pub files: BTreeMap<String, Vec<u8>>, pub prefix: String, pub skipped: usize }

pub fn read_pack(buf: &[u8]) -> Option<Pack> {
    let mut z = zip::ZipArchive::new(Cursor::new(buf)).ok()?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().filter(|e| !e.is_dir()).map(|e| e.name().to_string())).collect();
    let prefix = wrapper_prefix(&names);
    let mut files = BTreeMap::new();
    let mut skipped = 0;
    for i in 0..z.len() {
        let Ok(mut e) = z.by_index(i) else { skipped += 1; continue };
        if e.is_dir() { continue; }
        let mut name = e.name().to_string();
        if !prefix.is_empty() {
            let Some(rest) = name.strip_prefix(&prefix) else { skipped += 1; continue };
            name = rest.to_string();
        }
        if !is_pack_path(&name) { skipped += 1; continue; }
        let mut data = Vec::new();
        if e.read_to_end(&mut data).is_err() { skipped += 1; continue; }
        files.insert(name, data);
    }
    files.contains_key("pack.mcmeta").then_some(Pack { files, prefix, skipped })
}

pub fn pack_format(mcmeta: &[u8]) -> Option<f64> {
    let j: serde_json::Value = serde_json::from_slice(mcmeta).ok()?;
    let p = &j["pack"]["pack_format"];
    p.as_f64().or_else(|| p.as_str().and_then(|s| s.trim().parse().ok()))
}

pub struct Merged { pub buf: Vec<u8>, pub sha1: String, pub notes: Vec<String>, pub used: Vec<String> }

/// `packs` highest priority first.
pub fn merge(packs: &[(String, Vec<u8>)]) -> Option<Merged> {
    let mut files: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut notes = vec![];
    let mut used = vec![];
    let mut formats: Vec<(String, f64)> = vec![];
    for (name, buf) in packs.iter().rev() {
        let Some(pack) = read_pack(buf) else {
            notes.push(format!("{name} is not a resource pack (no pack.mcmeta in it), so it was left out."));
            continue;
        };
        if !pack.prefix.is_empty() {
            notes.push(format!("{name} has its files inside a \"{}\" folder; they were taken out of it.", &pack.prefix[..pack.prefix.len() - 1]));
        }
        let fmt = pack.files.get("pack.mcmeta").and_then(|m| pack_format(m));
        files.extend(pack.files);
        used.insert(0, name.clone());
        if let Some(f) = fmt { formats.retain(|(n, _)| n != name); formats.push((name.clone(), f)); }
    }
    if files.is_empty() { return None; }
    let distinct: BTreeSet<u64> = formats.iter().map(|(_, f)| f.to_bits()).collect();
    if distinct.len() > 1 {
        let list: Vec<String> = formats.iter().map(|(n, f)| format!("{n}: pack_format {f}")).collect();
        notes.push(format!("These packs are built for different versions of the game ({}). The game will complain about whichever does not match it.", list.join(", ")));
    }
    let mut out = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let fixed = zip::DateTime::from_date_and_time(2020, 1, 1, 0, 0, 0).ok()?;
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .last_modified_time(fixed)
        .unix_permissions(0o644);
    for (name, data) in &files {
        out.start_file(name.as_str(), opts).ok()?;
        out.write_all(data).ok()?;
    }
    let buf = out.finish().ok()?.into_inner();
    let sha1 = hex::encode(Sha1::digest(&buf));
    Some(Merged { buf, sha1, notes, used })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn zip_of(entries: &[(&str, &str)]) -> Vec<u8> {
        let mut w = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (n, d) in entries { w.start_file(*n, zip::write::SimpleFileOptions::default()).unwrap(); w.write_all(d.as_bytes()).unwrap(); }
        w.finish().unwrap().into_inner()
    }
    #[test]
    fn merges_like_the_js() {
        let a = zip_of(&[("MyPack/pack.mcmeta", r#"{"pack":{"pack_format":34}}"#), ("MyPack/assets/x.json", "A"), ("readme.txt", "hi")]);
        let b = zip_of(&[("pack.mcmeta", r#"{"pack":{"pack_format":46}}"#), ("assets/x.json", "B"), ("assets/y.json", "B"), ("__MACOSX/z", "")]);
        let c = zip_of(&[("readme.txt", "no")]);
        let m = merge(&[("a.zip".into(), a.clone()), ("b.zip".into(), b.clone()), ("c.zip".into(), c)]).unwrap();
        assert_eq!(m.used, vec!["a.zip", "b.zip"]);
        assert_eq!(m.notes.len(), 3, "{:?}", m.notes);
        let p = read_pack(&m.buf).unwrap();
        assert_eq!(p.files["assets/x.json"], b"A");
        assert_eq!(p.files["assets/y.json"], b"B");
        assert_eq!(p.files.len(), 3);
        let again = merge(&[("a.zip".into(), a), ("b.zip".into(), b)]).unwrap();
        assert_eq!(again.sha1, m.sha1);
    }
}
