//! Exporting an instance as a Modrinth .mrpack or a CurseForge .zip: mods
//! that either site knows by their hash are listed for download, and
//! everything else goes into the pack's overrides.

use crate::content::{fingerprint, WORKER_URL};
use crate::http::CLIENT;
use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use sha2::Sha512;
use std::io::Write;
use std::path::{Path, PathBuf};

pub const PARTS: [(&str, &str, &[&str], &[&str]); 7] = [
    ("mods", "Mods", &["mods"], &[]),
    ("resourcepacks", "Resource packs", &["resourcepacks"], &[]),
    ("shaderpacks", "Shader packs", &["shaderpacks"], &[]),
    ("config", "Config", &["config", "defaultconfigs"], &[]),
    ("saves", "Worlds", &["saves"], &[]),
    ("screenshots", "Screenshots", &["screenshots"], &[]),
    ("options", "Game options & server list", &[], &["options.txt", "optionsof.txt", "optionsshaders.txt", "servers.dat"]),
];
const NEVER: [&str; 6] = ["usercache.json", "command_history.txt", "debug-profile.json", "realms_persistence.json", "realms_presistence.json", "launcher_profiles.json"];

pub fn parts() -> Value { json!(PARTS.iter().map(|(k, l, _, _)| json!({ "key": k, "label": l })).collect::<Vec<_>>()) }

/// The files of the chosen parts, relative to the instance.
pub fn collect(root: &Path, include: &[String]) -> Vec<(PathBuf, String)> {
    let mut out: Vec<(PathBuf, String)> = vec![];
    fn walk(d: &Path, root: &Path, out: &mut Vec<(PathBuf, String)>) {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let ft = match e.file_type() { Ok(t) => t, Err(_) => continue };
            if ft.is_dir() { walk(&e.path(), root, out); continue; }
            if !ft.is_file() || NEVER.contains(&e.file_name().to_string_lossy().to_lowercase().as_str()) { continue; }
            out.push((e.path(), e.path().strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/")));
        }
    }
    for (k, _, dirs, files) in PARTS {
        if !include.is_empty() && !include.iter().any(|i| i == k) { continue; }
        for d in dirs { if root.join(d).is_dir() { walk(&root.join(d), root, &mut out); } }
        for f in files { if root.join(f).is_file() { out.push((root.join(f), f.to_string())); } }
    }
    let mut seen = std::collections::HashSet::new();
    out.retain(|(_, r)| seen.insert(r.clone()));
    out
}

/// A free "<name>.<ext>" in `dir`, with a name every system accepts.
pub fn free_path(dir: &Path, base: &str, ext: &str) -> PathBuf {
    let mut s: String = base.chars().map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { '_' } else { c }).collect();
    s = regex::Regex::new("_+").unwrap().replace_all(&s, "_").into_owned();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let trim = |s: &str| s.trim_end_matches(['.', ' ']).to_string();
    s = trim(&s);
    s = trim(&s.chars().take(80).collect::<String>());
    if s.is_empty() { s = "pack".into(); }
    if regex::Regex::new("(?i)^(con|prn|aux|nul|com[1-9]|lpt[1-9])$").unwrap().is_match(&s) { s.push('_'); }
    let mut dest = dir.join(format!("{s}{ext}"));
    let mut i = 1;
    while dest.exists() { dest = dir.join(format!("{s} ({i}){ext}")); i += 1; }
    dest
}

async fn modrinth_by_hash(sha512: &str, sha1: &str) -> Option<String> {
    for h in [sha512, sha1] {
        if let Ok(v) = crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/version_file/{h}")).await {
            if let Some(u) = v["files"].as_array().and_then(|f| f.iter().find(|x| x["hashes"]["sha1"] == sha1).or(f.first())).and_then(|f| f["url"].as_str()) { return Some(u.into()); }
        }
    }
    None
}

async fn curse_by_bytes(b: &[u8]) -> Option<(u64, u64)> {
    let r = CLIENT.post(format!("{WORKER_URL}/fingerprints")).json(&json!({ "fingerprints": [fingerprint(b)] })).send().await.ok()?;
    let d: Value = r.json().await.ok()?;
    let m = d.pointer("/data/exactMatches/0")?;
    Some((m["id"].as_u64()?, m["file"]["id"].as_u64()?))
}

pub async fn export(profile: &Value, root: &Path, format: &str, include: &[String], out_dir: &Path, report: impl Fn(&str, usize, usize)) -> Result<Value> {
    if format != "modrinth" && format != "curseforge" { bail!("Unknown export format: {format}"); }
    if !root.is_dir() { bail!("Instance folder not found"); }
    std::fs::create_dir_all(out_dir).with_context(|| "Can't use that folder")?;
    report("Collecting files", 0, 1);
    let files = collect(root, include);
    if files.is_empty() { bail!("Nothing selected to export."); }
    let mut linked: Vec<(String, Value)> = vec![];
    let mut overrides: Vec<(String, Vec<u8>)> = vec![];
    for (i, (full, rel)) in files.iter().enumerate() {
        report(&format!("Checking {}", rel.rsplit('/').next().unwrap_or(rel)), i, files.len());
        let b = std::fs::read(full)?;
        let mut resolved = None;
        if rel.to_lowercase().starts_with("mods/") && rel.to_lowercase().ends_with(".jar") {
            if format == "modrinth" {
                let (s1, s5) = (hex::encode(Sha1::digest(&b)), hex::encode(Sha512::digest(&b)));
                if let Some(u) = modrinth_by_hash(&s5, &s1).await {
                    resolved = Some(json!({ "path": rel, "hashes": { "sha1": s1, "sha512": s5 }, "env": { "client": "required", "server": "unsupported" }, "downloads": [u], "fileSize": b.len() }));
                }
            } else if let Some((pid, fid)) = curse_by_bytes(&b).await {
                resolved = Some(json!({ "projectID": pid, "fileID": fid, "required": true }));
            }
        }
        match resolved { Some(r) => linked.push((rel.clone(), r)), None => overrides.push((rel.clone(), b)) }
    }
    report("Writing the pack", files.len(), files.len());
    let name = profile["name"].as_str().map(String::from).unwrap_or_else(|| format!("Instance {}", crate::profiles::id_of(profile)));
    let version = profile["version"].as_str().unwrap_or("1.20.1");
    let loader = profile["loader"].as_str().unwrap_or("vanilla");
    let lv = profile["loaderVersion"].as_str().unwrap_or("");
    let dest = free_path(out_dir, &name, if format == "modrinth" { ".mrpack" } else { ".zip" });
    let f = std::fs::File::create(&dest).map_err(|e| match e.kind() {
        std::io::ErrorKind::PermissionDenied => anyhow::anyhow!("That folder can't be written to. Pick another one."),
        _ => e.into(),
    })?;
    let mut z = zip::ZipWriter::new(f);
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    if format == "modrinth" {
        let mut deps = json!({ "minecraft": version });
        if let Some(k) = match loader { "fabric" => Some("fabric-loader"), "quilt" => Some("quilt-loader"), "forge" => Some("forge"), "neoforge" => Some("neoforge"), _ => None } {
            deps[k] = json!(if lv.is_empty() { "*" } else { lv });
        }
        let idx = json!({ "formatVersion": 1, "game": "minecraft", "versionId": version, "name": name, "files": linked.iter().map(|x| x.1.clone()).collect::<Vec<_>>(), "dependencies": deps });
        z.start_file("modrinth.index.json", opt)?; z.write_all(serde_json::to_string_pretty(&idx)?.as_bytes())?;
    } else {
        let lid = match loader { "fabric" | "quilt" | "forge" | "neoforge" => Some(format!("{loader}-{}", if lv.is_empty() { "0.0.0" } else { lv })), _ => None };
        let man = json!({ "minecraft": { "version": version, "modLoaders": lid.map(|l| vec![json!({ "id": l, "primary": true })]).unwrap_or_default() },
            "manifestType": "minecraftModpack", "manifestVersion": 1, "name": name, "version": "1.0.0", "author": "",
            "files": linked.iter().map(|x| x.1.clone()).collect::<Vec<_>>(), "overrides": "overrides" });
        z.start_file("manifest.json", opt)?; z.write_all(serde_json::to_string_pretty(&man)?.as_bytes())?;
        let list: String = linked.iter().map(|(r, _)| format!("<li>{}</li>", r.rsplit('/').next().unwrap_or(r))).collect();
        z.start_file("modlist.html", opt)?; z.write_all(format!("<ul>{list}</ul>").as_bytes())?;
    }
    for (rel, b) in &overrides { z.start_file(format!("overrides/{rel}"), opt)?; z.write_all(b)?; }
    z.finish()?;
    Ok(json!({ "success": true, "path": dest, "linked": linked.len(), "bundled": overrides.len() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn names_and_parts() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(free_path(d.path(), "My: Pack.", ".zip").file_name().unwrap(), "My_ Pack.zip");
        assert_eq!(free_path(d.path(), "con", ".zip").file_name().unwrap(), "con_.zip");
        std::fs::create_dir_all(d.path().join("config/x")).unwrap();
        std::fs::write(d.path().join("config/x/a.toml"), "a").unwrap();
        std::fs::write(d.path().join("options.txt"), "o").unwrap();
        std::fs::write(d.path().join("usercache.json"), "u").unwrap();
        let mut got: Vec<String> = collect(d.path(), &[]).into_iter().map(|x| x.1).collect();
        got.sort();
        assert_eq!(got, vec!["config/x/a.toml", "options.txt"]);
    }
}
