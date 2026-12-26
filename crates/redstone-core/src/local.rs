//! Files from this computer: what kind of thing each one is, what game
//! versions it declares, whether Modrinth or CurseForge know it, and putting
//! it into an instance or a server.

use crate::{content, curseforge};
use base64::Engine;
use serde_json::{json, Value};
use std::io::Read;
use std::path::Path;

fn zip_names(p: &Path) -> Option<Vec<String>> {
    let z = zip::ZipArchive::new(std::fs::File::open(p).ok()?).ok()?;
    Some(z.file_names().map(|n| n.replace('\\', "/")).collect())
}
fn zip_bytes(z: &mut zip::ZipArchive<std::fs::File>, n: &str) -> Option<Vec<u8>> {
    let mut e = z.by_name(n.trim_start_matches(['.', '/'])).ok()?;
    let mut b = vec![]; e.read_to_end(&mut b).ok()?; Some(b)
}

/// A jar's mod id and the loaders it is for (readJarModInfo).
pub fn mod_info(p: &Path) -> Option<Value> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(p).ok()?).ok()?;
    let mut text = |n: &str| zip_bytes(&mut z, n).map(|b| String::from_utf8_lossy(&b).into_owned());
    if let Some(t) = text("fabric.mod.json") { if let Some(id) = serde_json::from_str::<Value>(&t).ok().and_then(|j| j["id"].as_str().map(String::from)) { return Some(json!({ "id": id, "loaders": ["fabric", "quilt"] })); } }
    if let Some(t) = text("quilt.mod.json") { if let Some(id) = serde_json::from_str::<Value>(&t).ok().and_then(|j| j["quilt_loader"]["id"].as_str().or(j["id"].as_str()).map(String::from)) { return Some(json!({ "id": id, "loaders": ["quilt", "fabric"] })); } }
    let neo = text("META-INF/neoforge.mods.toml");
    let forge = text("META-INF/mods.toml");
    if let Some(t) = neo.clone().or(forge) {
        if let Some(c) = regex::Regex::new(r#"modId\s*=\s*["']([^"']+)["']"#).unwrap().captures(&t) {
            return Some(json!({ "id": &c[1], "loaders": if neo.is_some() { json!(["neoforge"]) } else { json!(["forge", "neoforge"]) } }));
        }
    }
    if let Some(t) = text("mcmod.info") {
        if let Ok(a) = serde_json::from_str::<Value>(&t) {
            let m = if a.is_array() { a[0].clone() } else { a["modList"][0].clone() };
            if let Some(id) = m["modid"].as_str() { return Some(json!({ "id": id, "loaders": ["forge"] })); }
        }
    }
    if let Some(y) = text("plugin.yml").or_else(|| text("paper-plugin.yml")) {
        if let Some(c) = regex::Regex::new(r#"(?m)^name:\s*["']?([^"'\r\n]+)["']?\s*$"#).unwrap().captures(&y) {
            return Some(json!({ "id": c[1].trim(), "loaders": ["paper", "purpur", "folia", "spigot", "bukkit"] }));
        }
    }
    None
}

/// What kind of content a file is: mod, plugin, world, shader, data pack,
/// resource pack or schematic (None for anything else).
pub fn kind_of(p: &Path) -> Option<Value> {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    if ext == "jar" {
        let names = zip_names(p).unwrap_or_default();
        let has = |n: &str| names.iter().any(|x| x == n);
        if (has("plugin.yml") || has("paper-plugin.yml")) && !(has("fabric.mod.json") || has("quilt.mod.json") || has("META-INF/mods.toml") || has("META-INF/neoforge.mods.toml")) {
            return Some(json!({ "type": "plugin" }));
        }
        let info = mod_info(p);
        return Some(json!({ "type": "mod", "loaders": info.as_ref().map(|i| i["loaders"].clone()), "modId": info.map(|i| i["id"].clone()) }));
    }
    if ["litematic", "schem", "schematic", "nbt"].contains(&ext.as_str()) { return Some(json!({ "type": "schematic" })); }
    if ext != "zip" { return None; }
    let names = zip_names(p)?;
    let top = |n: &str| names.iter().any(|e| e == n || e.starts_with(&format!("{n}/")) || e.contains(&format!("/{n}/")) || e.ends_with(&format!("/{n}")));
    if top("level.dat") { return Some(json!({ "type": "world" })); }
    if names.iter().any(|e| e.starts_with("shaders/")) { return Some(json!({ "type": "shader" })); }
    let mcmeta = names.iter().any(|e| e == "pack.mcmeta");
    if mcmeta && names.iter().any(|e| e.starts_with("data/")) { return Some(json!({ "type": "datapack" })); }
    if mcmeta { return Some(json!({ "type": "resourcepack" })); }
    None
}

// ── Which game versions a mod says it takes ──

fn parts(v: &str) -> Option<[u32; 3]> {
    let c = regex::Regex::new(r"^(\d+)\.(\d+)(?:\.(\d+))?$").unwrap().captures(v.trim())?;
    Some([c[1].parse().ok()?, c[2].parse().ok()?, c.get(3).map(|m| m.as_str().parse().unwrap_or(0)).unwrap_or(0)])
}

fn fabric_one(pred: &str, v: &str, vp: Option<[u32; 3]>) -> bool {
    let p = pred.trim();
    if p.is_empty() || p == "*" { return true; }
    let c = regex::Regex::new(r"^(>=|<=|>|<|=|~|\^)?\s*(.*)$").unwrap().captures(p).unwrap();
    let kind = c.get(1).map(|m| m.as_str()).unwrap_or("");
    let mut target = c[2].trim().to_string();
    if kind.is_empty() {
        if let Some(w) = regex::Regex::new(r"^(\d+)\.(\d+)\.[xX*]$").unwrap().captures(&target) { return vp.map(|v| v[0].to_string() == w[1] && v[1].to_string() == w[2]).unwrap_or(false); }
        if let Some(w) = regex::Regex::new(r"^(\d+)\.[xX*]$").unwrap().captures(&target) { return vp.map(|v| v[0].to_string() == w[1]).unwrap_or(false); }
    }
    if let Some(i) = target.find('-') { target.truncate(i); }
    let Some(tp) = parts(&target) else { return kind.is_empty() && target == v };
    let Some(vp) = vp else { return false };
    let o = vp.cmp(&tp);
    match kind {
        ">=" => o.is_ge(), "<=" => o.is_le(), ">" => o.is_gt(), "<" => o.is_lt(),
        "~" => o.is_ge() && vp[0] == tp[0] && vp[1] == tp[1],
        "^" => o.is_ge() && vp[0] == tp[0],
        _ => o.is_eq(),
    }
}

fn fabric_accepts(spec: &Value, v: &str) -> bool {
    let vp = parts(v);
    let one = |s: &str| s.split_whitespace().all(|p| fabric_one(p, v, vp));
    match spec {
        Value::Array(a) => a.is_empty() || a.iter().any(|s| one(s.as_str().unwrap_or(""))),
        Value::Null => true,
        Value::String(s) if s.is_empty() => true,
        Value::String(s) => one(s),
        _ => true,
    }
}

fn maven_accepts(range: &str, v: &str) -> bool {
    let r = range.trim();
    if r.is_empty() || r == "*" { return true; }
    let vp = parts(v);
    if !r.starts_with(['[', '(']) { return match (parts(r), vp) { (Some(t), Some(x)) => x >= t, _ => r == v }; }
    let Some(vp) = vp else { return false };
    let re = regex::Regex::new(r"([\[(])\s*([^,\])]*?)\s*(?:,\s*([^\])]*?)\s*)?([\])])").unwrap();
    let mut any = false;
    for c in re.captures_iter(r) {
        any = true;
        let (open, lo, close) = (&c[1], c.get(2).map(|m| m.as_str()).unwrap_or(""), &c[4]);
        let hi = c.get(3).map(|m| m.as_str());
        let strip = |s: &str| s.split('-').next().unwrap_or("").to_string();
        let lp = if lo.is_empty() { None } else { parts(&strip(lo)) };
        if !c[0].contains(',') { if lp.map(|l| vp == l).unwrap_or(false) { return true; } continue; }
        let hp = hi.filter(|h| !h.is_empty()).and_then(|h| parts(&strip(h)));
        if !lo.is_empty() && lp.is_none() { continue; }
        if hi.map(|h| !h.is_empty()).unwrap_or(false) && hp.is_none() { continue; }
        let ok_lo = lp.map(|l| if open == "[" { vp >= l } else { vp > l }).unwrap_or(true);
        let ok_hi = hp.map(|h| if close == "]" { vp <= h } else { vp < h }).unwrap_or(true);
        if ok_lo && ok_hi { return true; }
    }
    !any
}

pub fn mc_accepts(mc: &Value, v: &str) -> bool {
    match mc["format"].as_str() {
        Some("fabric") => fabric_accepts(&mc["spec"], v),
        Some("maven") => maven_accepts(mc["spec"].as_str().unwrap_or(""), v),
        Some("exact") => mc["spec"].as_array().map(|a| a.iter().any(|x| x.as_str() == Some(v))).unwrap_or(true),
        _ => true,
    }
}

/// A file's declared name, game versions and icon (readModMeta).
pub fn read_mod_meta(p: &Path) -> Value {
    let Some(mut z) = std::fs::File::open(p).ok().and_then(|f| zip::ZipArchive::new(f).ok()) else { return json!({ "name": null, "mc": null, "icon": null }) };
    let mut text = |n: &str| zip_bytes(&mut z, n).map(|b| String::from_utf8_lossy(&b).into_owned());
    let (mut name, mut mc, mut icon_path): (Value, Value, Option<String>) = (Value::Null, Value::Null, None);
    let biggest = |i: &Value| -> Option<String> {
        match i { Value::String(s) => Some(s.clone()), Value::Object(o) => o.keys().filter_map(|k| k.parse::<i64>().ok()).max().and_then(|k| o[&k.to_string()].as_str().map(String::from)), _ => None }
    };
    if let Some(j) = text("fabric.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        name = if j["name"].is_null() { j["id"].clone() } else { j["name"].clone() };
        if let Some(d) = j["depends"].get("minecraft") { mc = json!({ "format": "fabric", "spec": d }); }
        icon_path = biggest(&j["icon"]);
    }
    if name.is_null() {
        if let Some(j) = text("quilt.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            let ql = &j["quilt_loader"];
            name = if ql["metadata"]["name"].is_null() { ql["id"].clone() } else { ql["metadata"]["name"].clone() };
            if let Some(dep) = ql["depends"].as_array().and_then(|a| a.iter().find(|d| d["id"] == "minecraft")) {
                if let Some(v) = dep.get("versions") {
                    let spec = if v.is_object() { v.get("any").or(v.get("all")).cloned().unwrap_or(json!("*")) } else { v.clone() };
                    mc = json!({ "format": "fabric", "spec": spec });
                }
            }
            icon_path = biggest(&ql["metadata"]["icon"]);
        }
    }
    if name.is_null() {
        if let Some(t) = text("META-INF/neoforge.mods.toml").or_else(|| text("META-INF/mods.toml")) {
            let get = |k: &str| regex::Regex::new(&format!(r#"(?m)^\s*{k}\s*=\s*["']([^"']+)["']"#)).unwrap().captures(&t).map(|c| c[1].to_string());
            name = json!(get("displayName").or_else(|| get("modId")));
            for b in t.split("[[") {
                if b.trim_start().starts_with("dependencies.") && regex::Regex::new(r#"modId\s*=\s*["']minecraft["']"#).unwrap().is_match(b) {
                    if let Some(c) = regex::Regex::new(r#"versionRange\s*=\s*["']([^"']*)["']"#).unwrap().captures(b) { mc = json!({ "format": "maven", "spec": &c[1] }); break; }
                }
            }
            icon_path = get("logoFile");
        }
    }
    if name.is_null() {
        if let Some(a) = text("mcmod.info").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            let m = if a.is_array() { a[0].clone() } else { a["modList"][0].clone() };
            if m.is_object() {
                name = if m["name"].is_null() { m["modid"].clone() } else { m["name"].clone() };
                if let Some(v) = m["mcversion"].as_str() { mc = json!({ "format": "exact", "spec": [v] }); }
                icon_path = m["logoFile"].as_str().map(String::from);
            }
        }
    }
    let mut url = |p: &str| -> Option<String> {
        let b = zip_bytes(&mut z, p)?;
        if b.len() > 2 * 1024 * 1024 { return None; }
        let mime = if regex::Regex::new(r"(?i)\.jpe?g$").unwrap().is_match(p) { "image/jpeg" } else { "image/png" };
        Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(b)))
    };
    let icon = icon_path.and_then(|p| url(&p)).or_else(|| url("pack.png"));
    json!({ "name": name, "mc": mc, "icon": icon })
}

/// Everything known about a picked file: its own declarations, and which
/// project it is on Modrinth or CurseForge, with the versions and loaders
/// that project has builds for.
pub async fn info(p: &Path) -> Value {
    let mut out = json!({ "path": p, "name": null, "icon": null, "mc": null, "versions": null, "remote": null });
    let meta = read_mod_meta(p);
    for k in ["name", "icon", "mc"] { out[k] = meta[k].clone(); }
    if !out["mc"].is_null() {
        if let Ok(m) = crate::versions::manifest().await {
            out["versions"] = json!(m["versions"].as_array().into_iter().flatten().filter(|v| v["type"] == "release")
                .filter_map(|v| v["id"].as_str()).filter(|v| mc_accepts(&out["mc"], v)).collect::<Vec<_>>());
        }
    }
    let own: Option<Vec<String>> = kind_of(p).and_then(|k| k["loaders"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()));
    let fits_loader = |ls: &[String]| own.as_ref().map(|o| ls.is_empty() || ls.iter().any(|l| o.contains(l))).unwrap_or(true);
    let uniq = |mut v: Vec<String>| { let mut seen = std::collections::HashSet::new(); v.retain(|x| seen.insert(x.clone())); v };
    if let Some(sha) = content::sha1_of(p) {
        if let Ok(v) = crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/version_file/{sha}?algorithm=sha1")).await {
            let pid = v["project_id"].as_str().unwrap_or("").to_string();
            let (pu, vu) = (format!("https://api.modrinth.com/v2/project/{pid}"), format!("https://api.modrinth.com/v2/project/{pid}/version"));
            let (proj, all) = tokio::join!(crate::http::get_json::<Value>(&pu), crate::http::get_json::<Vec<Value>>(&vu));
            let proj = proj.unwrap_or(json!({}));
            let fits: Vec<Value> = all.unwrap_or_default().into_iter().filter(|x| fits_loader(&x["loaders"].as_array().into_iter().flatten().filter_map(|l| l.as_str().map(String::from)).collect::<Vec<_>>())).collect();
            out["remote"] = json!({ "source": "modrinth", "id": pid, "title": proj["title"], "icon": proj["icon_url"],
                "versions": uniq(fits.iter().flat_map(|x| x["game_versions"].as_array().cloned().unwrap_or_default()).filter_map(|x| x.as_str().map(String::from)).collect()),
                "loaders": uniq(fits.iter().flat_map(|x| x["loaders"].as_array().cloned().unwrap_or_default()).filter_map(|x| x.as_str().map(String::from)).collect()) });
        }
    }
    if out["remote"].is_null() {
        if let Ok(b) = std::fs::read(p) {
            if let Some(d) = curseforge::post("/fingerprints", json!({ "fingerprints": [content::fingerprint(&b)] })).await {
                let m = d.pointer("/data/exactMatches/0").cloned().unwrap_or(Value::Null);
                if let Some(mid) = m["id"].as_u64().or(m["file"]["modId"].as_u64()) {
                    let files = curseforge::get(&format!("/files?projectID={mid}")).await.and_then(|f| f["data"].as_array().cloned()).unwrap_or_default();
                    let gv = |f: &Value| f["gameVersions"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect::<Vec<_>>();
                    let named = |f: &Value| gv(f).into_iter().filter(|x| !x.starts_with(|c: char| c.is_ascii_digit())).map(|x| x.to_lowercase()).collect::<Vec<_>>();
                    let fits: Vec<&Value> = files.iter().filter(|f| fits_loader(&named(f))).collect();
                    let md = curseforge::get(&format!("/mods?modId={mid}")).await.map(|x| x["data"].clone()).unwrap_or(json!({}));
                    out["remote"] = json!({ "source": "curseforge", "id": mid.to_string(), "title": md["name"],
                        "icon": if md["logo"]["thumbnailUrl"].is_null() { md["logo"]["url"].clone() } else { md["logo"]["thumbnailUrl"].clone() },
                        "versions": uniq(fits.iter().flat_map(|f| gv(f)).filter(|x| x.starts_with(|c: char| c.is_ascii_digit())).collect()),
                        "loaders": uniq(fits.iter().flat_map(|f| named(f)).collect()) });
                }
            }
        }
    }
    out
}

/// A world .zip unpacked into `saves` under a free name.
pub fn unzip_world(src: &Path, saves: &Path) -> anyhow::Result<String> {
    let stem = src.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or("world".into());
    let mut world = stem.clone();
    let mut n = 1;
    while saves.join(&world).exists() { n += 1; world = format!("{stem} ({n})"); }
    let mut z = zip::ZipArchive::new(std::fs::File::open(src)?)?;
    let lvl = z.file_names().find(|e| e == &"level.dat" || e.ends_with("/level.dat")).unwrap_or("level.dat").to_string();
    let prefix = lvl[..lvl.len() - "level.dat".len()].to_string();
    let dest = saves.join(&world);
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        if e.is_dir() { continue; }
        let name = e.name().replace('\\', "/");
        let Some(rest) = name.strip_prefix(&prefix) else { continue };
        let Some(out) = crate::ipc::fsbrowse::safe_path(&dest, rest) else { continue };
        if let Some(d) = out.parent() { std::fs::create_dir_all(d)?; }
        let mut w = std::fs::File::create(out)?;
        std::io::copy(&mut e, &mut w)?;
    }
    Ok(world)
}

pub const TABS: [(&str, &str); 5] = [("mod", "mods"), ("resourcepack", "resourcepacks"), ("shader", "shaderpacks"), ("datapack", "datapacks"), ("schematic", "schematics")];

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn version_ranges() {
        let f = |s: Value, v: &str| mc_accepts(&json!({ "format": "fabric", "spec": s }), v);
        assert!(f(json!(">=1.20.5"), "1.21") && !f(json!(">=1.20.5"), "1.20.4"));
        assert!(f(json!("1.21.x"), "1.21.4") && !f(json!("1.21.x"), "1.20.1"));
        assert!(f(json!("~1.20.4"), "1.20.6") && !f(json!("~1.20.4"), "1.21"));
        assert!(f(json!([">=1.19 <1.20", "1.21"]), "1.21") && !f(json!([">=1.19 <1.20", "1.21"]), "1.20"));
        let m = |s: &str, v: &str| mc_accepts(&json!({ "format": "maven", "spec": s }), v);
        assert!(m("[1.20.1,1.21)", "1.20.4") && !m("[1.20.1,1.21)", "1.21") && m("[1.21]", "1.21"));
        assert!(m("[1.20,)", "1.21.4") && !m("(1.20,1.20.2]", "1.20"));
    }
}
