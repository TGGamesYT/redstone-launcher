//! What is in an instance's content folders (mods, resource packs, shader
//! packs, data packs): each file's name, version, author and icon from the
//! file itself, then which Modrinth or CurseForge project it is and whether
//! that has a newer build. Kept in an index per folder (keyed by file name,
//! checked by size and time) under `meta/client/<id>/`, as before.

use crate::http::CLIENT;
use crate::paths::{file_url, Paths};
use anyhow::Result;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Path, PathBuf};

pub const WORKER_URL: &str = "https://curseforge.tgdoescode.workers.dev";
const INDEX_VERSION: u64 = 4;

pub fn meta_dir(paths: &Paths, kind: &str, id: &str) -> PathBuf { paths.data.join("meta").join(kind).join(id) }
pub fn tab_meta_file(paths: &Paths, kind: &str, id: &str, tab: &str, base: &str) -> PathBuf {
    meta_dir(paths, kind, id).join(format!("{tab}.{base}"))
}

pub fn sha1_of(p: &Path) -> Option<String> {
    let mut f = std::fs::File::open(p).ok()?;
    let mut h = Sha1::new();
    let mut buf = vec![0u8; 1 << 16];
    loop { let n = f.read(&mut buf).ok()?; if n == 0 { break; } h.update(&buf[..n]); }
    Some(hex::encode(h.finalize()))
}

/// CurseForge's file fingerprint: MurmurHash2 over the bytes with
/// whitespace left out.
pub fn fingerprint(data: &[u8]) -> u32 {
    const M: u32 = 0x5bd1e995;
    let ws = |b: u8| matches!(b, 9 | 10 | 13 | 32);
    let len = data.iter().filter(|b| !ws(**b)).count() as u32;
    let mut h: u32 = 1 ^ len;
    let (mut acc, mut shift): (u32, u32) = (0, 0);
    for &b in data {
        if ws(b) { continue; }
        acc |= (b as u32) << shift;
        shift += 8;
        if shift == 32 {
            let a = acc.wrapping_mul(M);
            let c = (a ^ (a >> 24)).wrapping_mul(M);
            h = h.wrapping_mul(M) ^ c;
            acc = 0; shift = 0;
        }
    }
    if shift > 0 { h = (h ^ acc).wrapping_mul(M); }
    let last = (h ^ (h >> 13)).wrapping_mul(M);
    last ^ (last >> 15)
}

fn clean_json(t: &str) -> String { t.chars().filter(|c| { let u = *c as u32; !(u <= 8 || u == 0xb || u == 0xc || (0xe..=0x1f).contains(&u)) }).collect() }

fn zip_text(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<String> {
    let mut e = z.by_name(name).ok()?;
    let mut s = String::new();
    let mut b = vec![]; e.read_to_end(&mut b).ok()?;
    s.push_str(&String::from_utf8_lossy(&b));
    Some(s)
}

fn authors(a: &Value) -> Value {
    match a {
        Value::Array(v) => {
            let s: Vec<String> = v.iter().map(|x| x.as_str().map(String::from).or_else(|| x["name"].as_str().map(String::from)).unwrap_or_default()).filter(|x| !x.is_empty()).collect();
            if s.is_empty() { Value::Null } else { json!(s.join(", ")) }
        }
        Value::String(s) => json!(s),
        Value::Object(o) => o.get("name").cloned().unwrap_or(Value::Null),
        _ => Value::Null,
    }
}

fn icon_path(i: &Value) -> Value {
    match i {
        Value::String(s) => json!(s),
        Value::Object(o) => {
            let best = o.keys().filter_map(|k| k.parse::<i64>().ok()).max();
            match best { Some(b) => o.get(&b.to_string()).cloned().unwrap_or(Value::Null), None => o.values().find(|v| v.is_string()).cloned().unwrap_or(Value::Null) }
        }
        _ => Value::Null,
    }
}

fn toml_str(t: &str, key: &str) -> Option<String> {
    let re = regex::Regex::new(&format!(r#"(?m)\b{key}\s*=\s*["'](.*?)["']"#)).ok()?;
    re.captures(t).map(|c| c[1].to_string())
}

/// A jar's id, name, version, authors, icon and side, from whichever
/// manifest its loader reads (fabric.mod.json, quilt.mod.json, mods.toml,
/// neoforge.mods.toml, plugin.yml). Empty for anything else.
pub fn jar_meta(p: &Path) -> Value {
    let Ok(f) = std::fs::File::open(p) else { return json!({}) };
    let Ok(mut z) = zip::ZipArchive::new(f) else { return json!({}) };
    if let Some(t) = zip_text(&mut z, "fabric.mod.json").or_else(|| zip_text(&mut z, "quilt.mod.json")) {
        let Ok(j) = serde_json::from_str::<Value>(&clean_json(&t)) else { return json!({}) };
        if let Some(q) = j.get("quilt_loader") {
            return json!({ "id": q["id"], "name": q.pointer("/metadata/name").cloned().filter(|v| !v.is_null()).unwrap_or(q["id"].clone()),
                "version": q["version"], "authors": authors(q.pointer("/metadata/contributors").unwrap_or(&Value::Null)),
                "icon": icon_path(q.pointer("/metadata/icon").unwrap_or(&Value::Null)),
                "environment": q.pointer("/minecraft/environment").or(j.pointer("/minecraft/environment")).cloned().unwrap_or(Value::Null) });
        }
        return json!({ "id": j["id"], "name": if j["name"].is_null() { j["id"].clone() } else { j["name"].clone() }, "version": j["version"],
            "authors": authors(&j["authors"]), "icon": icon_path(&j["icon"]), "environment": j["environment"] });
    }
    if let Some(t) = zip_text(&mut z, "META-INF/mods.toml").or_else(|| zip_text(&mut z, "META-INF/neoforge.mods.toml")) {
        let mut version = toml_str(&t, "version");
        if version.as_deref().map(|v| v.contains("${")).unwrap_or(false) {
            if let Some(mf) = zip_text(&mut z, "META-INF/MANIFEST.MF") {
                if let Some(c) = regex::Regex::new(r"Implementation-Version:\s*(.*)").unwrap().captures(&mf) { version = Some(c[1].trim().to_string()); }
            }
        }
        let client = regex::Regex::new(r"(?m)^\s*clientSideOnly\s*=\s*true").unwrap().is_match(&t);
        return json!({ "id": toml_str(&t, "modId"), "name": toml_str(&t, "displayName"), "version": version,
            "authors": toml_str(&t, "authors"), "icon": toml_str(&t, "logoFile"), "environment": if client { json!("client") } else { Value::Null } });
    }
    if let Some(y) = zip_text(&mut z, "plugin.yml").or_else(|| zip_text(&mut z, "paper-plugin.yml")) {
        let get = |re: &str| regex::Regex::new(re).unwrap().captures(&y).map(|c| c[1].trim().to_string());
        let name = get(r"(?m)^name:\s*(.*)$");
        return json!({ "id": name, "name": name, "version": get(r#"(?m)^version:\s*["']?(.*?)["']?\s*$"#), "authors": get(r"(?m)^author:\s*(.*)$") });
    }
    json!({})
}

/// A resource pack's pack.mcmeta description (text or JSON text component).
pub fn pack_description(p: &Path, is_dir: bool) -> Value {
    let text = if is_dir { std::fs::read_to_string(p.join("pack.mcmeta")).ok() } else if regex::Regex::new(r"(?i)\.zip(\.disabled)?$").unwrap().is_match(&p.to_string_lossy()) {
        std::fs::File::open(p).ok().and_then(|f| zip::ZipArchive::new(f).ok()).and_then(|mut z| zip_text(&mut z, "pack.mcmeta"))
    } else { None };
    text.and_then(|t| serde_json::from_str::<Value>(&clean_json(&t)).ok()).and_then(|j| j.pointer("/pack/description").cloned()).unwrap_or(Value::Null)
}

const ICON_FALLBACKS: [&str; 5] = ["icon.png", "pack.png", "logo.png", "mod_logo.png", "assets/icon.png"];

/// The icon inside a jar or pack, cached as `<key>.png` in `out`.
pub fn extract_icon(jar: &Path, declared: Option<&str>, out: &Path, key: &str) -> Option<String> {
    let name = format!("{key}.png");
    if out.join(&name).exists() { return Some(name); }
    let mut z = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut cands: Vec<String> = declared.map(|d| vec![d.trim_start_matches(['.', '/']).to_string()]).unwrap_or_default();
    cands.extend(ICON_FALLBACKS.iter().map(|s| s.to_string()));
    let re = regex::Regex::new(r"(?i)^assets/[^/]+/(icon|logo)\.png$").unwrap();
    if let Some(n) = z.file_names().find(|n| re.is_match(n)).map(String::from) { cands.push(n); }
    for c in cands {
        let Ok(mut e) = z.by_name(&c) else { continue };
        if e.is_dir() || e.size() == 0 || e.size() > 2 * 1024 * 1024 { continue; }
        let mut b = vec![]; e.read_to_end(&mut b).ok()?;
        std::fs::create_dir_all(out).ok()?;
        std::fs::write(out.join(&name), b).ok()?;
        return Some(name);
    }
    None
}

/// The resource packs options.txt has switched on ("file/<name>").
pub fn enabled_packs(root: &Path) -> Vec<String> {
    let Ok(t) = std::fs::read_to_string(root.join("options.txt")) else { return vec![] };
    t.lines().find_map(|l| l.strip_prefix("resourcePacks:")).and_then(|j| serde_json::from_str::<Vec<String>>(j).ok()).unwrap_or_default()
}

pub fn set_enabled_packs(root: &Path, packs: &[String]) -> Result<()> {
    let f = root.join("options.txt");
    let mut lines: Vec<String> = std::fs::read_to_string(&f).map(|t| t.lines().map(String::from).collect()).unwrap_or_default();
    let line = format!("resourcePacks:{}", serde_json::to_string(packs)?);
    match lines.iter().position(|l| l.starts_with("resourcePacks:")) { Some(i) => lines[i] = line, None => lines.push(line) }
    std::fs::create_dir_all(root)?;
    std::fs::write(f, lines.join("\n"))?;
    Ok(())
}

fn mtime_ms(m: &std::fs::Metadata) -> f64 {
    m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64() * 1000.0).unwrap_or(0.0)
}

/// The list the instance page's content tabs show. `partial` gets the list
/// as soon as it is read off the disk, before any network lookups.
pub async fn list(paths: &Paths, profile: &Value, tab: &str, partial: impl Fn(Value)) -> Value {
    let id = crate::profiles::id_of(profile);
    let root = crate::profiles::root_of(paths, profile);
    let base = root.join(tab);
    if !base.is_dir() { return json!([]); }
    let loader = profile["loader"].as_str().unwrap_or("").to_string();
    let game = profile["version"].as_str().unwrap_or("").to_string();
    let enabled = if tab == "resourcepacks" { Some(enabled_packs(&root)) } else { None };
    let index_file = tab_meta_file(paths, "client", &id, tab, "modindex.json");
    let icons = index_file.parent().unwrap().join(format!("{tab}.icons"));
    let old = base.join(".modindex.json");
    if old.exists() { if !index_file.exists() { let _ = std::fs::create_dir_all(index_file.parent().unwrap()); let _ = std::fs::rename(&old, &index_file); } else { let _ = std::fs::remove_file(&old); } }
    let mut index: Map<String, Value> = std::fs::read_to_string(&index_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .filter(|v| v["version"].as_u64() == Some(INDEX_VERSION)).and_then(|v| v["entries"].as_object().cloned()).unwrap_or_default();

    let mut names: Vec<(String, bool)> = std::fs::read_dir(&base).map(|r| r.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path().is_dir())).collect()).unwrap_or_default();
    names.retain(|(n, _)| { let l = n.to_lowercase(); l != "mods.json" && l != ".modindex.json" && !n.ends_with(".toupdate") });
    names.sort();
    let mut results: Vec<Value> = vec![];
    let mut files: Vec<String> = vec![];
    for (name, is_dir) in &names {
        let full = base.join(name);
        if *is_dir {
            if tab != "resourcepacks" && tab != "shaderpacks" { continue; }
            let on = enabled.as_ref().map(|e| e.contains(&format!("file/{name}"))).unwrap_or(true);
            let png = full.join("pack.png");
            let icon = png.exists().then(|| file_url(&png));
            results.push(json!({ "name": name, "filename": name, "icon": icon, "iconPath": if png.exists() { json!(png) } else { Value::Null }, "path": full,
                "details": "(folder)", "description": if tab == "resourcepacks" { pack_description(&full, true) } else { Value::Null },
                "version": null, "author": null, "disabled": !on, "enabled": on, "isFolder": true }));
            continue;
        }
        let Ok(md) = std::fs::metadata(&full) else { continue };
        let (mt, size) = (mtime_ms(&md), md.len());
        let fresh = index.get(name).map(|e| e["mtimeMs"].as_f64() == Some(mt) && e["size"].as_u64() == Some(size)).unwrap_or(false);
        if !fresh {
            let sha = sha1_of(&full).unwrap_or_default();
            let jar = if regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap().is_match(name) { jar_meta(&full) } else { json!({}) };
            let icon = if regex::Regex::new(r"(?i)\.(jar|zip)(\.disabled)?$").unwrap().is_match(name) { extract_icon(&full, jar["icon"].as_str(), &icons, &sha) } else { None };
            index.insert(name.clone(), json!({ "mtimeMs": mt, "size": size, "sha1": sha, "jar": jar,
                "packDescription": if tab == "resourcepacks" { pack_description(&full, false) } else { Value::Null }, "modrinth": null, "iconFile": icon }));
        }
        let on = match &enabled { Some(e) => e.contains(&format!("file/{name}")), None => !name.to_lowercase().ends_with(".disabled") };
        results.push(json!({ "_filename": name, "path": full, "enabled": on, "disabled": !on, "isFolder": false, "addedAt": mt }));
        files.push(name.clone());
    }

    let fill = |r: &mut Value, index: &Map<String, Value>, installed: &Map<String, Value>, full: bool| {
        let Some(name) = r["_filename"].as_str().map(String::from) else { return };
        let e = index.get(&name).cloned().unwrap_or(json!({}));
        let (m, cf, jar) = (&e["modrinth"], &e["curse"], &e["jar"]);
        let clean = regex::Regex::new(r"(?i)\.disabled$").unwrap().replace(&name, "").into_owned();
        let own = e["iconFile"].as_str().map(|f| icons.join(f));
        let pick = |a: &Value, b: &Value, c: Value| if !a.is_null() { a.clone() } else if !b.is_null() { b.clone() } else { c };
        r["filename"] = json!(name);
        r["name"] = pick(&m["title"], &cf["title"], if jar["name"].is_null() { json!(clean) } else { jar["name"].clone() });
        r["icon"] = pick(&m["icon"], &cf["icon"], own.as_ref().map(|p| json!(file_url(p))).unwrap_or(Value::Null));
        r["iconPath"] = own.map(|p| json!(p)).unwrap_or(Value::Null);
        r["version"] = if m["versionNumber"].is_null() { jar["version"].clone() } else { m["versionNumber"].clone() };
        r["author"] = if full && !m["author"].is_null() { m["author"].clone() } else { jar["authors"].clone() };
        r["modId"] = jar["id"].clone();
        r["projectId"] = m["projectId"].clone();
        let parts: Vec<String> = [&r["version"], &r["author"]].iter().filter_map(|v| v.as_str().map(String::from)).collect();
        r["details"] = json!(if parts.is_empty() { clean } else { parts.join("  •  ") });
        if !full {
            r["source"] = json!(if !m.is_null() { "modrinth" } else if !cf.is_null() { "curseforge" } else { "" });
            if m.is_null() && cf.is_null() { r["source"] = Value::Null; }
            if m.is_null() { r["projectId"] = cf["projectId"].clone(); }
            r["pending"] = json!(m.is_null() && cf.is_null());
        } else {
            r["curseId"] = cf["projectId"].clone();
            r["projectType"] = if !m.is_null() { json!("modrinth") } else if !cf.is_null() { json!("curseforge") } else { Value::Null };
            r["updateAvailable"] = json!(e["update"]["available"].as_bool().unwrap_or(false));
            r["updateUrl"] = e["update"]["url"].clone();
            r["latestVersion"] = e["update"]["latestNumber"].clone();
            r["updateVersionId"] = e["update"]["versionId"].clone();
            let pid = m["projectId"].as_str().unwrap_or("");
            r["incompatibleWith"] = Value::Array(m["incompatibleWith"].as_array().into_iter().flatten()
                .filter_map(|p| p.as_str()).filter(|p| *p != pid).filter_map(|p| installed.get(p).cloned()).collect());
            if tab == "resourcepacks" { r["description"] = e["packDescription"].clone(); }
        }
        if let Some(o) = r.as_object_mut() { o.remove("_filename"); }
    };
    let none = Map::new();
    let mut early = results.clone();
    for r in early.iter_mut() { fill(r, &index, &none, false); }
    partial(Value::Array(early));

    index.retain(|k, _| files.contains(k));
    let keep: Vec<String> = index.values().filter_map(|e| e["iconFile"].as_str().map(String::from)).collect();
    if let Ok(rd) = std::fs::read_dir(&icons) { for e in rd.flatten() { if !keep.contains(&e.file_name().to_string_lossy().into_owned()) { let _ = std::fs::remove_file(e.path()); } } }

    // Modrinth, by hash, all at once.
    let need: Vec<(String, String)> = index.iter().filter(|(_, e)| e["modrinth"].is_null()).map(|(k, e)| (k.clone(), e["sha1"].as_str().unwrap_or("").to_string())).collect();
    if !need.is_empty() {
        let hashes: Vec<&String> = need.iter().map(|(_, h)| h).collect();
        if let Ok(r) = CLIENT.post("https://api.modrinth.com/v2/version_files").json(&json!({ "hashes": hashes, "algorithm": "sha1" })).send().await {
            if let Ok(vmap) = r.json::<Map<String, Value>>().await {
                let mut ids: Vec<String> = vmap.values().filter_map(|v| v["project_id"].as_str().map(String::from)).collect();
                ids.sort(); ids.dedup();
                let mut projects: Map<String, Value> = Map::new();
                if !ids.is_empty() {
                    let url = format!("https://api.modrinth.com/v2/projects?ids={}", url::form_urlencoded::byte_serialize(serde_json::to_string(&ids).unwrap().as_bytes()).collect::<String>());
                    if let Ok(pr) = crate::http::get_json::<Vec<Value>>(&url).await { for p in pr { if let Some(i) = p["id"].as_str() { projects.insert(i.into(), p); } } }
                }
                for (f, h) in &need {
                    let Some(v) = vmap.get(h) else { continue };
                    let Some(pid) = v["project_id"].as_str() else { continue };
                    let p = projects.get(pid).cloned().unwrap_or(json!({}));
                    if let Some(e) = index.get_mut(f) {
                        e["modrinth"] = json!({ "projectId": pid, "title": p["title"], "icon": p["icon_url"], "author": p["author"],
                            "versionNumber": v["version_number"], "datePublished": v["date_published"],
                            "incompatibleWith": v["dependencies"].as_array().into_iter().flatten()
                                .filter(|d| d["dependency_type"] == "incompatible" && d["project_id"].is_string()).map(|d| d["project_id"].clone()).collect::<Vec<_>>() });
                    }
                }
            }
        }
    }
    // CurseForge, by fingerprint, for what Modrinth did not know.
    let cands: Vec<String> = index.iter().filter(|(k, e)| e["modrinth"].is_null() && e.get("curse").is_none()
        && regex::Regex::new(r"(?i)\.(jar|zip)(\.disabled)?$").unwrap().is_match(k)).map(|(k, _)| k.clone()).collect();
    if !cands.is_empty() {
        for k in &cands {
            if index[k].get("fingerprint").is_none() {
                let fp = std::fs::read(base.join(k)).map(|b| fingerprint(&b)).ok();
                index.get_mut(k).unwrap()["fingerprint"] = json!(fp);
            }
        }
        let fps: Vec<u64> = cands.iter().filter_map(|k| index[k]["fingerprint"].as_u64()).collect();
        if let Ok(r) = CLIENT.post(format!("{WORKER_URL}/fingerprints")).json(&json!({ "fingerprints": fps })).send().await {
            if let Ok(d) = r.json::<Value>().await {
                let mut by: std::collections::HashMap<u64, Value> = Default::default();
                for m in d.pointer("/data/exactMatches").and_then(|x| x.as_array()).into_iter().flatten() {
                    if let Some(fp) = m.pointer("/file/fileFingerprint").and_then(|x| x.as_u64()) { by.insert(fp, m.clone()); }
                }
                for k in &cands {
                    let fp = index[k]["fingerprint"].as_u64().unwrap_or(0);
                    let cur = match by.get(&fp).and_then(|m| m["id"].as_u64()) {
                        Some(mid) => {
                            let md = match CLIENT.post(format!("{WORKER_URL}/mods")).json(&json!({ "modId": mid })).send().await { Ok(r) => r.json::<Value>().await.unwrap_or(Value::Null), Err(_) => Value::Null };
                            json!({ "projectId": mid, "title": md.pointer("/data/name"), "icon": md.pointer("/data/logo/url") })
                        }
                        None => Value::Null,
                    };
                    index.get_mut(k).unwrap()["curse"] = cur;
                }
            }
        }
    }
    // Newer builds, for what is on Modrinth: checked at most hourly.
    if !loader.is_empty() && !game.is_empty() {
        let now = crate::profiles::now_ms();
        let keys: Vec<String> = index.iter().filter(|(_, e)| e["modrinth"]["projectId"].is_string()
            && !(e["update"].is_object() && now - e["update"]["checkedAt"].as_i64().unwrap_or(0) < 3_600_000)).map(|(k, _)| k.clone()).collect();
        let checks = futures::future::join_all(keys.iter().map(|k| {
            let e = index[k].clone(); let loader = loader.clone(); let game = game.clone();
            async move {
                let pid = e["modrinth"]["projectId"].as_str().unwrap_or("").to_string();
                let mut params = vec![("game_versions", serde_json::to_string(&[&game]).unwrap())];
                if tab == "mods" { params.push(("loaders", serde_json::to_string(&[if loader == "vanilla" { "minecraft" } else { loader.as_str() }]).unwrap())); }
                let url = url::Url::parse_with_params(&format!("https://api.modrinth.com/v2/project/{pid}/version"), &params).ok()?;
                let mut vs: Vec<Value> = crate::http::get_json(url.as_str()).await.ok()?;
                vs.sort_by(|a, b| b["date_published"].as_str().cmp(&a["date_published"].as_str()));
                let newest = vs.first()?;
                let newer = matches!((newest["date_published"].as_str(), e["modrinth"]["datePublished"].as_str()), (Some(a), Some(b)) if a > b);
                Some(if newer {
                    let files = newest["files"].as_array().cloned().unwrap_or_default();
                    let f = files.iter().find(|f| f["primary"] == true).or(files.first()).cloned().unwrap_or(json!({}));
                    json!({ "checkedAt": now, "available": true, "url": f["url"], "latestNumber": newest["version_number"], "versionId": newest["id"] })
                } else { json!({ "checkedAt": now, "available": false }) })
            }
        })).await;
        for (k, u) in keys.iter().zip(checks) { if let Some(u) = u { index.get_mut(k).unwrap()["update"] = u; } }
    }
    let mut installed = Map::new();
    for (f, e) in &index { if let Some(p) = e["modrinth"]["projectId"].as_str() { installed.insert(p.into(), if e["modrinth"]["title"].is_null() { json!(f) } else { e["modrinth"]["title"].clone() }); } }
    for r in results.iter_mut() { fill(r, &index, &installed, true); }
    let _ = std::fs::create_dir_all(index_file.parent().unwrap());
    let _ = std::fs::write(&index_file, serde_json::to_string(&json!({ "version": INDEX_VERSION, "entries": index })).unwrap_or_default());
    Value::Array(results)
}

/// `set-mod-enabled`: a `.disabled` suffix on or off.
pub fn set_enabled(dir: &Path, filename: &str, enabled: bool) -> Value {
    let full = dir.join(filename);
    if !full.exists() || filename.contains(['/', '\\']) { return json!({ "success": false, "error": "File not found" }); }
    let target = if enabled {
        match filename.strip_suffix(".disabled") { Some(t) => dir.join(t), None => return json!({ "success": true, "filename": filename }) }
    } else {
        if filename.ends_with(".disabled") { return json!({ "success": true, "filename": filename }); }
        dir.join(format!("{filename}.disabled"))
    };
    match std::fs::rename(&full, &target) {
        Ok(()) => json!({ "success": true, "filename": target.file_name().unwrap().to_string_lossy() }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn curseforge_fingerprint() {
        // Same as the JS implementation (backend/cf-fingerprint.js) gives.
        assert_eq!(fingerprint(b"hello world"), 2824650221);
        assert_eq!(fingerprint(b""), 1540447798);
    }
    #[test]
    fn packs_in_options() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("options.txt"), "fov:0.5\nresourcePacks:[\"vanilla\"]\n").unwrap();
        set_enabled_packs(d.path(), &["vanilla".into(), "file/x.zip".into()]).unwrap();
        assert_eq!(enabled_packs(d.path()), vec!["vanilla", "file/x.zip"]);
        assert!(std::fs::read_to_string(d.path().join("options.txt")).unwrap().starts_with("fov:0.5\n"));
    }
}

/// Another jar with the same mod id as `keep` (the same mod from the other
/// site, or an older build) is removed: two of one mod is a crash at start.
/// A dev mod's swapped-in jar (`-dev.jar`) is left alone.
pub fn replace_same_mod_id(dir: &Path, keep: &str) -> Vec<String> {
    let Some(mine) = jar_meta(&dir.join(keep))["id"].as_str().map(String::from) else { return vec![] };
    let re = regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap();
    let dev = regex::Regex::new(r"(?i)-dev\.jar(\.disabled)?$").unwrap();
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if n == keep || !re.is_match(&n) || dev.is_match(&n) { continue; }
        if jar_meta(&e.path())["id"].as_str() == Some(mine.as_str()) && std::fs::remove_file(e.path()).is_ok() { out.push(n); }
    }
    out
}

// ── The mods that make Shaders and Schematics work ──

const SHADER_MODS: [(&str, &str, &str); 3] = [("iris", "Iris", r"(?i)^iris[-_ +]"), ("oculus", "Oculus", r"(?i)^oculus[-_ +]"), ("optifine", "OptiFine", r"(?i)^(preview_)?optifine[-_ +]")];
const SCHEMATIC_MODS: [(&str, &str, &str); 3] = [("litematica", "Litematica", r"(?i)^litematica[-_ +]"), ("forgematica", "Forgematica", r"(?i)^forgematica[-_ +]"), ("schematica", "Schematica", r"(?i)^schematica[-_ +]")];

fn installed_from(mods: &Path, list: &[(&str, &str, &str)]) -> Value {
    let Ok(rd) = std::fs::read_dir(mods) else { return Value::Null };
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.to_lowercase().ends_with(".jar") { continue; }
        if let Some((id, name, _)) = list.iter().find(|(_, _, re)| regex::Regex::new(re).unwrap().is_match(&n)) { return json!({ "id": id, "name": name, "file": n }); }
    }
    Value::Null
}

pub fn features(root: &Path) -> Value {
    json!({ "shaderMod": installed_from(&root.join("mods"), &SHADER_MODS), "schematicMod": installed_from(&root.join("mods"), &SCHEMATIC_MODS),
        "shaderpacks": root.join("shaderpacks").is_dir(), "schematics": root.join("schematics").is_dir() })
}

pub fn helper_candidates(kind: &str, loader: &str) -> Vec<&'static str> {
    match (kind, loader.to_lowercase().as_str()) {
        ("shader", "fabric" | "quilt") => vec!["iris"],
        ("shader", "neoforge") => vec!["iris", "oculus"],
        ("shader", "forge") => vec!["oculus"],
        ("schematic", "fabric" | "quilt") => vec!["litematica"],
        ("schematic", "neoforge") => vec!["forgematica"],
        ("schematic", "forge") => vec!["litematica", "forgematica", "schematica"],
        _ => vec![],
    }
}

pub fn loaders_for(loader: &str) -> Vec<String> {
    let l = loader.to_lowercase();
    if l == "quilt" { vec!["quilt".into(), "fabric".into()] } else { vec![l] }
}

/// The helper mod for shaders or schematics that fits, and what it needs.
pub async fn install_helper(root: &Path, kind: &str, loader: &str, game: &str) -> Value {
    let loaders = loaders_for(loader);
    let find = |project: String| { let loaders = loaders.clone(); let game = game.to_string(); async move {
        let url = url::Url::parse_with_params(&format!("https://api.modrinth.com/v2/project/{project}/version"),
            &[("game_versions", serde_json::to_string(&[game]).unwrap()), ("loaders", serde_json::to_string(&loaders).unwrap())]).ok()?;
        crate::http::get_json::<Vec<Value>>(url.as_str()).await.ok()?.into_iter().next()
    } };
    let mut chosen = None;
    for c in helper_candidates(kind, loader) { if let Some(b) = find(c.to_string()).await { chosen = Some((c, b)); break; } }
    let Some((name, build)) = chosen else { return json!({ "success": false, "none": true, "loader": loader, "version": game }) };
    let dir = root.join("mods");
    let _ = std::fs::create_dir_all(&dir);
    let mut installed: Vec<String> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut queue = vec![(Some(build), Some(name.to_string()))];
    while let Some((v, title)) = queue.pop() {
        let Some(v) = v else { continue };
        let pid = v["project_id"].as_str().unwrap_or("").to_string();
        if !seen.insert(pid) { continue; }
        let files = v["files"].as_array().cloned().unwrap_or_default();
        let Some(f) = files.iter().find(|f| f["primary"] == true).or(files.first()) else { continue };
        let fname = f["filename"].as_str().map(String::from).unwrap_or_else(|| f["url"].as_str().unwrap_or("").rsplit('/').next().unwrap_or("mod.jar").to_string());
        if let Err(e) = crate::http::download(&crate::http::Fetch { url: f["url"].as_str().unwrap_or("").into(), dest: dir.join(&fname), sha1: f["hashes"]["sha1"].as_str().map(String::from), size: None }).await {
            return json!({ "success": false, "error": e.to_string() });
        }
        replace_same_mod_id(&dir, &fname);
        installed.push(title.unwrap_or(fname));
        for d in v["dependencies"].as_array().into_iter().flatten() {
            if d["dependency_type"] != "required" { continue; }
            let Some(dp) = d["project_id"].as_str() else { continue };
            if seen.contains(dp) { continue; }
            let next = match d["version_id"].as_str() {
                Some(vid) => crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/version/{vid}")).await.ok(),
                None => find(dp.to_string()).await,
            };
            queue.push((next, None));
        }
    }
    json!({ "success": true, "project": name, "installed": installed })
}
