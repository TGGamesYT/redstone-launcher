//! An offline account's skin, in game. It has no Mojang profile to upload a
//! skin to, and the default player textures live in the client jar, so the
//! skin goes in as a resource pack that replaces every default (both models)
//! with it, whichever default the game picks for that account.
//!
//! The pack is a folder, not a zip: the game holds a zipped pack open, so a
//! zip could not be rewritten while it runs. Written just before each launch,
//! from the skin the account has then, and enabled last so it wins.

use anyhow::Result;
use base64::Engine;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;

const PACK: &str = "redstone-skin";
const ENTRY: &str = "file/redstone-skin";
const NAMES: [&str; 9] = ["alex", "ari", "efe", "kai", "makena", "noor", "steve", "sunny", "zuri"];
const PLAYER_DIR: &str = "assets/minecraft/textures/entity/player";
const LEGACY_STEVE: &str = "assets/minecraft/textures/entity/steve.png";
const LEGACY_ALEX: &str = "assets/minecraft/textures/entity/alex.png";

/// pack_format for versions whose jar has no version.json (1.12.2 and older),
/// and the range up to 1.19.
pub fn legacy_pack_format(v: &str) -> Option<i64> {
    let table: [(&str, i64); 11] = [
        (r"^1\.(6|7|8)(\.|$)", 1), (r"^1\.(9|10)(\.|$)", 2), (r"^1\.(11|12)(\.|$)", 3), (r"^1\.(13|14)(\.|$)", 4),
        (r"^1\.15(\.|$)", 5), (r"^1\.16\.[01]$", 5), (r"^1\.16$", 5), (r"^1\.16(\.|$)", 6),
        (r"^1\.17(\.|$)", 7), (r"^1\.18(\.|$)", 8), (r"^1\.19(\.|$)", 9),
    ];
    table.iter().find(|(re, _)| regex::Regex::new(re).unwrap().is_match(v)).map(|x| x.1)
}

struct JarInfo { major: Option<i64>, minor: i64, names: Vec<String>, legacy: bool }

fn jar_info(jar: &Path) -> JarInfo {
    let mut out = JarInfo { major: None, minor: 0, names: vec![], legacy: false };
    let Ok(f) = std::fs::File::open(jar) else { return out };
    let Ok(mut z) = zip::ZipArchive::new(f) else { return out };
    if let Ok(mut e) = z.by_name("version.json") {
        let mut t = String::new();
        if e.read_to_string(&mut t).is_ok() {
            let pv = serde_json::from_str::<Value>(&t).ok().map(|j| j["pack_version"].clone()).unwrap_or(Value::Null);
            if let Some(n) = pv.as_i64() { out.major = Some(n); }
            else if pv.is_object() {
                out.major = pv["resource_major"].as_i64().or(pv["resource"].as_i64());
                out.minor = pv["resource_minor"].as_i64().unwrap_or(0);
            }
        }
    }
    let mut names = std::collections::BTreeSet::new();
    let mut saw_legacy = false;
    for n in z.file_names() {
        if !n.ends_with(".png") { continue; }
        if let Some(rest) = n.strip_prefix(&format!("{PLAYER_DIR}/")) {
            if let Some((model, file)) = rest.split_once('/') {
                if (model == "wide" || model == "slim") && !file.contains('/') { names.insert(file.trim_end_matches(".png").to_string()); }
            }
        } else if n == LEGACY_STEVE || n == LEGACY_ALEX { saw_legacy = true; }
    }
    if !names.is_empty() { out.names = names.into_iter().collect(); } else if saw_legacy { out.legacy = true; }
    out
}

fn pngs_in(dir: &Path, rel: &str, out: &mut Vec<String>) {
    for e in std::fs::read_dir(dir.join(rel)).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
        if e.file_type().map(|t| t.is_dir()).unwrap_or(false) { pngs_in(dir, &r, out); } else if n.ends_with(".png") { out.push(r); }
    }
}

/// Writes the pack for this instance and enables it. `root` is the instance
/// folder, `version` its Minecraft version (its jar is in versions/).
pub fn apply(root: &Path, version: &str, base64: &str) -> Result<Value> {
    let raw = crate::heads::strip_data_url(base64);
    anyhow::ensure!(!raw.is_empty(), "No skin data");
    let png = base64::engine::general_purpose::STANDARD.decode(raw.trim())?;
    let info = jar_info(&root.join("versions").join(version).join(format!("{version}.jar")));
    let major = info.major.or_else(|| legacy_pack_format(version)).unwrap_or(99);
    let dir = root.join("resourcepacks").join(PACK);
    let meta = json!({ "pack": { "description": "Redstone Launcher — offline account skin", "pack_format": major, "min_format": [major, info.minor], "max_format": major } });
    let mut files = vec![];
    if !info.legacy {
        let names: Vec<String> = if info.names.is_empty() { NAMES.iter().map(|s| s.to_string()).collect() } else { info.names.clone() };
        for model in ["wide", "slim"] { for n in &names { files.push(format!("{PLAYER_DIR}/{model}/{n}.png")); } }
    }
    if info.legacy || info.names.is_empty() { files.push(LEGACY_STEVE.into()); files.push(LEGACY_ALEX.into()); }
    // What an earlier version's layout left behind goes.
    let mut old = vec![];
    pngs_in(&dir, "", &mut old);
    for stale in old.iter().filter(|o| !files.contains(o)) { let _ = std::fs::remove_file(dir.join(stale)); }
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("pack.mcmeta"), serde_json::to_string_pretty(&meta)?)?;
    for rel in &files {
        let f = dir.join(rel);
        if let Some(p) = f.parent() { std::fs::create_dir_all(p)?; }
        std::fs::write(f, &png)?;
    }
    let _ = std::fs::remove_file(root.join("resourcepacks").join(format!("{PACK}.zip")));
    let mut packs: Vec<String> = crate::content::enabled_packs(root).into_iter().filter(|p| p != ENTRY && *p != format!("{ENTRY}.zip")).collect();
    packs.push(ENTRY.into());
    crate::content::set_enabled_packs(root, &packs)?;
    Ok(json!({ "success": true, "pack": PACK, "format": major, "textures": files.len() }))
}

/// Takes the pack out again (the account has no skin of its own).
pub fn remove(root: &Path) {
    let dir = root.join("resourcepacks").join(PACK);
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_file(root.join("resourcepacks").join(format!("{PACK}.zip")));
    let packs: Vec<String> = crate::content::enabled_packs(root);
    let kept: Vec<String> = packs.iter().filter(|p| *p != ENTRY && **p != format!("{ENTRY}.zip")).cloned().collect();
    if kept.len() != packs.len() { let _ = crate::content::set_enabled_packs(root, &kept); }
}

#[cfg(test)]
mod tests {
    #[test]
    fn formats() {
        assert_eq!(super::legacy_pack_format("1.8.9"), Some(1));
        assert_eq!(super::legacy_pack_format("1.16.1"), Some(5));
        assert_eq!(super::legacy_pack_format("1.16.5"), Some(6));
        assert_eq!(super::legacy_pack_format("1.12.2"), Some(3));
        assert_eq!(super::legacy_pack_format("1.20.1"), None);
    }
}
