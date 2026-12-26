//! Installing modpacks: Modrinth's .mrpack and CurseForge's zip (told apart
//! by what is inside, not the file name). The instance is saved first, marked
//! as installing, so its page can open while the mods download; the files the
//! pack placed are recorded (.modpackmeta.json) so a later update can tell the
//! user's changes from the pack's. Ported from backend/main.js (mrpack,
//! curseforgeImport, runModpackInstall, installExtras, the update planner).

use crate::curse_manual::Manual;
use crate::http::{Fetch, CLIENT};
use crate::{profiles, Paths};
use anyhow::{anyhow, bail, Context, Result};
use base64::Engine;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub const META: &str = ".modpackmeta.json";

pub fn loader_from_mrpack_deps(deps: &Value) -> (String, String) {
    for (key, name) in [("fabric-loader", "fabric"), ("quilt-loader", "quilt"), ("forge", "forge"), ("neoforge", "neoforge")] {
        if let Some(v) = deps.get(key).filter(|v| !v.is_null() && *v != "") { return (name.into(), crate::ipc::s(v)); }
    }
    ("vanilla".into(), String::new())
}

/// "neoforge-21.1.180", "fabric-0.16.9", "forge-1.20.1-47.2.0".
pub fn loader_from_curse_id(id: &str, mc: &str) -> (String, String) {
    let raw = id.trim();
    match raw.find('-') {
        Some(d) if d > 0 => {
            let mut v = raw[d + 1..].to_string();
            if !mc.is_empty() { if let Some(rest) = v.strip_prefix(&format!("{mc}-")) { v = rest.to_string(); } }
            (raw[..d].to_string(), v)
        }
        _ => (if raw.is_empty() { "vanilla".into() } else { raw.into() }, String::new()),
    }
}

/// Where an .mrpack entry goes in the instance: overrides/ and
/// client-overrides/ stripped; the index, its icon and server-only files skipped.
pub fn mrpack_rel_path(name: &str) -> Option<String> {
    if name == "modrinth.index.json" || name == "icon.png" || name.starts_with("server-overrides/") { return None; }
    let r = name.strip_prefix("overrides/").or_else(|| name.strip_prefix("client-overrides/")).unwrap_or(name);
    (!r.is_empty()).then(|| r.to_string())
}

fn sha1_hex(b: &[u8]) -> String { hex::encode(Sha1::digest(b)) }

pub fn read_meta(root: &Path) -> Option<Value> { std::fs::read_to_string(root.join(META)).ok().and_then(|t| serde_json::from_str(&t).ok()) }
pub fn write_meta(root: &Path, name: &str, files: &Map<String, Value>) {
    let _ = std::fs::write(root.join(META), json!({ "name": name, "files": files, "updatedAt": profiles::now_ms() }).to_string());
}

pub fn zip_entry(z: &mut zip::ZipArchive<std::fs::File>, name: &str) -> Option<Vec<u8>> {
    let mut e = z.by_name(name).ok()?;
    let mut b = vec![];
    e.read_to_end(&mut b).ok()?;
    Some(b)
}

/// Which kind of pack a zip is.
pub fn pack_kind(zip: &Path) -> Result<&'static str> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?).context("Not a readable modpack")?;
    let names: std::collections::HashSet<String> = z.file_names().map(String::from).collect();
    let _ = &mut z;
    Ok(if names.contains("manifest.json") && !names.contains("modrinth.index.json") { "curseforge" } else { "modrinth" })
}

/// A pack's icon on Modrinth, by an exact match of its name.
async fn icon_by_name(name: &str) -> Option<String> {
    let q = name.trim();
    if q.chars().count() < 3 { return None; }
    let url = format!("https://api.modrinth.com/v2/search?limit=5&facets={}&query={}", urlencoding::encode(r#"[["project_type:modpack"]]"#), urlencoding::encode(q));
    let j: Value = crate::http::get_json(&url).await.ok()?;
    let norm = |s: &str| s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>();
    j["hits"].as_array()?.iter().find(|h| norm(h["title"].as_str().unwrap_or("")) == norm(q)).and_then(|h| h["icon_url"].as_str()).map(String::from)
}

/// An icon URL as a data: URL (so it works offline), or the URL itself when
/// it is large or could not be fetched.
pub async fn inline_icon(url: &str) -> String {
    let Ok(r) = CLIENT.get(url).send().await else { return url.into() };
    if !r.status().is_success() { return url.into(); }
    let ct = r.headers().get("content-type").and_then(|v| v.to_str().ok()).map(String::from);
    let Ok(buf) = r.bytes().await else { return url.into() };
    if buf.len() > 256 * 1024 { return url.into(); }
    let ext = url.split('?').next().unwrap_or("").rsplit('.').next().unwrap_or("png").to_lowercase();
    let mime = ct.unwrap_or_else(|| match ext.as_str() { "jpg" | "jpeg" => "image/jpeg", "gif" => "image/gif", "webp" => "image/webp", _ => "image/png" }.into());
    if !mime.starts_with("image/") { return url.into(); }
    format!("data:{};base64,{}", mime.split(';').next().unwrap_or("image/png"), base64::engine::general_purpose::STANDARD.encode(buf))
}

/// The pack's icon: in the archive, else the project's, else looked up by name.
pub async fn pack_icon(zip: &Path, icon_url: Option<&str>, name: &str) -> Option<String> {
    if let Ok(f) = std::fs::File::open(zip) {
        if let Ok(mut z) = zip::ZipArchive::new(f) {
            for n in ["icon.png", "overrides/icon.png", "overrides/pack.png", "pack.png", "client-overrides/icon.png"] {
                if let Some(b) = zip_entry(&mut z, n) { return Some(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))); }
            }
        }
    }
    // Looked up by name only when a name is given (a server install gives none).
    let url = match icon_url { Some(u) if !u.is_empty() => u.to_string(), _ if !name.is_empty() => icon_by_name(name).await?, _ => return None };
    Some(inline_icon(&url).await)
}

/// What the caller wants on top of the pack, and how to hear about it.
#[derive(Default, Clone)]
pub struct Hooks {
    pub name: Option<String>,
    pub icon: Option<String>,
    pub icon_url: Option<String>,
    pub skip: Vec<String>,
    pub project_id: Option<String>,
    pub on_created: Option<Arc<dyn Fn(&Value) + Send + Sync>>,
    pub on_extract: Option<Arc<dyn Fn(usize, usize) + Send + Sync>>,
    pub on_progress: Option<Arc<dyn Fn(usize, usize, &str) + Send + Sync>>,
}

fn add_profile(paths: &Paths, p: &Value) -> Result<()> {
    let mut list = profiles::load(paths);
    list.push(p.clone());
    profiles::save(paths, &list)
}

fn finish_profile(paths: &Paths, id: &str, patch: Value) {
    let mut list = profiles::load(paths);
    if let Some(p) = list.iter_mut().find(|p| profiles::id_of(p) == id) {
        if let Some(o) = p.as_object_mut() {
            o.remove("installing");
            if let Some(m) = patch.as_object() { for (k, v) in m { o.insert(k.clone(), v.clone()); } }
        }
    }
    let _ = profiles::save(paths, &list);
}

/// Unpacks the entries `pick` maps to a path, in a blocking thread, and
/// returns path -> sha1 of what was written.
async fn extract(zip: PathBuf, root: PathBuf, pick: fn(&str) -> Option<String>, on: Option<Arc<dyn Fn(usize, usize) + Send + Sync>>) -> Result<Map<String, Value>> {
    tokio::task::spawn_blocking(move || -> Result<Map<String, Value>> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip)?)?;
        let total = z.len();
        let mut out = Map::new();
        for i in 0..total {
            let mut e = z.by_index(i)?;
            if !e.is_dir() {
                if let Some(rel) = pick(e.name()) {
                    // Never outside the instance: a pack is downloaded, and an
                    // entry named ../../x would otherwise be written there.
                    if let Some(dest) = crate::paths::inside(&root, &rel) {
                        let mut b = vec![];
                        e.read_to_end(&mut b)?;
                        if let Some(d) = dest.parent() { std::fs::create_dir_all(d)?; }
                        std::fs::write(&dest, &b)?;
                        out.insert(rel.replace('\\', "/"), json!(sha1_hex(&b)));
                    }
                }
            }
            if let Some(f) = &on { f(i + 1, total); }
        }
        Ok(out)
    }).await?
}

fn new_profile(id: &str, name: &str, version: &str, loader: &str, loader_version: &str, icon: &Option<String>, own_icon: &Option<String>, pack_name: &Value, project: &Option<String>, provider: &str) -> Value {
    json!({
        "id": id, "name": name, "version": version, "loader": loader, "loaderVersion": loader_version,
        "icon": icon, "modpackIcon": own_icon.clone().or(icon.clone()), "modpackName": pack_name,
        "projectId": project, "projectProvider": if project.is_some() { json!(provider) } else { Value::Null },
        "modpack": true, "installing": true, "created": profiles::now_ms(), "lastUsed": profiles::now_ms(),
    })
}

/// Installs a .mrpack as a new instance.
pub async fn install_mrpack(paths: &Paths, zip: &Path, hooks: &Hooks) -> Result<Value> {
    let index: Value = {
        let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?).map_err(|e| anyhow!("Not a readable .mrpack: {e}"))?;
        let b = zip_entry(&mut z, "modrinth.index.json").ok_or_else(|| anyhow!("modrinth.index.json not found in .mrpack"))?;
        serde_json::from_slice(&b)?
    };
    let deps = &index["dependencies"];
    let (loader, loader_version) = loader_from_mrpack_deps(deps);
    let mc = deps["minecraft"].as_str().unwrap_or("1.20.1").to_string();
    let pack_name = index["name"].as_str().unwrap_or("Imported Profile").to_string();
    let name = hooks.name.clone().filter(|n| !n.trim().is_empty()).map(|n| n.trim().to_string()).unwrap_or(pack_name.clone());
    let id = profiles::unique_id(paths, &name);
    let root = paths.clients().join(&id);
    std::fs::create_dir_all(&root)?;
    let own = pack_icon(zip, hooks.icon_url.as_deref(), &pack_name).await;
    let icon = hooks.icon.clone().or(own.clone());
    let p = new_profile(&id, &name, &mc, &loader, &loader_version, &icon, &own, &index["name"], &hooks.project_id, "modrinth");
    add_profile(paths, &p)?;
    if let Some(f) = &hooks.on_created { f(&p); }
    let run = async {
        let mut files = extract(zip.to_path_buf(), root.clone(), mrpack_rel_path, hooks.on_extract.clone()).await?;
        let skip: std::collections::HashSet<String> = hooks.skip.iter().map(|x| x.replace('\\', "/")).collect();
        let mut list = vec![];
        for f in index["files"].as_array().into_iter().flatten() {
            let rel = f["path"].as_str().unwrap_or("").replace('\\', "/");
            if skip.contains(&rel) || f.pointer("/env/client") == Some(&json!("unsupported")) { continue; }
            let Some(dest) = crate::paths::inside(&root, &rel) else { continue };
            let Some(url) = f["downloads"].as_array().and_then(|d| d.first()).and_then(|u| u.as_str()) else { continue };
            let sha1 = f.pointer("/hashes/sha1").and_then(|v| v.as_str()).map(String::from);
            files.insert(rel.clone(), sha1.clone().map(Value::from).unwrap_or(Value::Null));
            list.push(Fetch { url: url.into(), dest, sha1, size: f["fileSize"].as_u64() });
        }
        let total = list.len();
        if let Some(on) = &hooks.on_progress { on(0, total, ""); }
        let on = hooks.on_progress.clone();
        crate::http::download_all(list, true, 8, on.map(|f| -> crate::http::OnProgress { Arc::new(move |d, t, l| f(d, t, l)) })).await?;
        write_meta(&root, &name, &files);
        Ok::<_, anyhow::Error>(())
    };
    match run.await {
        Ok(()) => { finish_profile(paths, &id, json!({})); let mut p = p; p.as_object_mut().unwrap().remove("installing"); Ok(p) }
        Err(e) => { finish_profile(paths, &id, json!({ "installFailed": e.to_string() })); Err(e) }
    }
}

const CLASS_FOLDERS: [(u64, &str); 5] = [(6, "mods"), (12, "resourcepacks"), (5193, "datapacks"), (6552, "shaderpacks"), (17, "saves")];

/// Installs a CurseForge pack as a new instance. Files whose authors switched
/// off downloads by other apps go to the hand-download list.
pub async fn install_curseforge(paths: &Paths, manual: &Arc<Manual>, zip: &Path, hooks: &Hooks) -> Result<Value> {
    let manifest: Value = {
        let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?).map_err(|e| anyhow!("Not a readable modpack: {e}"))?;
        serde_json::from_slice(&zip_entry(&mut z, "manifest.json").ok_or_else(|| anyhow!("manifest.json not found in zip"))?)?
    };
    let mc = manifest.pointer("/minecraft/version").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let loaders = manifest.pointer("/minecraft/modLoaders").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let primary = loaders.iter().find(|l| l["primary"] == true).or(loaders.first());
    let (loader, loader_version) = loader_from_curse_id(primary.and_then(|l| l["id"].as_str()).unwrap_or(""), &mc);
    let pack_name = manifest["name"].as_str().unwrap_or("Imported CurseForge Pack").to_string();
    let name = hooks.name.clone().filter(|n| !n.trim().is_empty()).map(|n| n.trim().to_string()).unwrap_or(pack_name.clone());
    let id = profiles::unique_id(paths, &name);
    let root = paths.clients().join(&id);
    std::fs::create_dir_all(&root)?;
    let own = pack_icon(zip, hooks.icon_url.as_deref(), &pack_name).await;
    let icon = hooks.icon.clone().or(own.clone());
    let mut p = new_profile(&id, &name, &mc, &loader, &loader_version, &icon, &own, &manifest["name"], &hooks.project_id, "curseforge");
    p["modpackIcon"] = json!(own);
    p["packSource"] = json!("curseforge");
    add_profile(paths, &p)?;
    if let Some(f) = &hooks.on_created { f(&p); }
    let run = async {
        fn overrides(n: &str) -> Option<String> { n.strip_prefix("overrides/").filter(|r| !r.is_empty()).map(String::from) }
        extract(zip.to_path_buf(), root.clone(), overrides, hooks.on_extract.clone()).await?;
        let list = manifest["files"].as_array().cloned().unwrap_or_default();
        let total = list.len();
        for (i, f) in list.iter().enumerate() {
            let (Some(pid), Some(fid)) = (f["projectID"].as_u64(), f["fileID"].as_u64()) else { continue };
            let r: Result<()> = async {
                let info = crate::curseforge::get(&format!("/mods?modId={pid}")).await.ok_or_else(|| anyhow!("no mod info for {pid}"))?["data"].clone();
                let class = info["categories"].as_array().into_iter().flatten().find_map(|c| c["classId"].as_u64()).or(info["classId"].as_u64()).unwrap_or(6);
                let folder = CLASS_FOLDERS.iter().find(|x| x.0 == class).map(|x| x.1).unwrap_or("this_folder_is_for_projects_that_I_have_no_idea_of_what_the_type_is");
                let dir = root.join(folder);
                std::fs::create_dir_all(&dir)?;
                let known = info["latestFiles"].as_array().into_iter().flatten().find(|x| x["id"].as_u64() == Some(fid)).and_then(|x| x["fileName"].as_str()).map(String::from);
                match crate::curseforge::download_url(pid, fid, known.as_deref().unwrap_or("")).await {
                    None => {
                        manual.queue(pid, fid, known, info["name"].as_str().map(String::from), json!({ "dir": dir }), Some(name.clone())).await;
                    }
                    Some(url) => {
                        let file = urlencoding::decode(url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("file")).map(|s| s.into_owned()).unwrap_or_default();
                        crate::http::download(&Fetch { url, dest: dir.join(file), sha1: None, size: None }).await?;
                    }
                }
                Ok(())
            }.await;
            if let Err(e) = r { eprintln!("[fail] Failed to fetch mod {pid}/{fid}: {e}"); }
            if let Some(on) = &hooks.on_progress { on(i + 1, total, &format!("mod {}/{}", i + 1, total)); }
        }
        Ok::<_, anyhow::Error>(())
    };
    match run.await {
        Ok(()) => { finish_profile(paths, &id, json!({})); p.as_object_mut().unwrap().remove("installing"); Ok(p) }
        Err(e) => { finish_profile(paths, &id, json!({ "installFailed": e.to_string() })); Err(e) }
    }
}

/// Either kind, by what is inside.
pub async fn install(paths: &Paths, manual: &Arc<Manual>, zip: &Path, hooks: &Hooks) -> Result<Value> {
    match pack_kind(zip)? {
        "curseforge" => install_curseforge(paths, manual, zip, hooks).await,
        _ => install_mrpack(paths, zip, hooks).await,
    }
}

/// Downloads a URL to a temporary file, saying how many bytes have come.
pub async fn download_to_temp(url: &str, ext: &str, on: impl Fn(u64, u64)) -> Result<PathBuf> {
    use futures::StreamExt;
    let tmp = std::env::temp_dir().join(format!("mp-{}-{}.{ext}", std::process::id(), profiles::now_ms()));
    let r = CLIENT.get(url).send().await?;
    if !r.status().is_success() { bail!("Download failed: HTTP {}", r.status().as_u16()); }
    let total = r.content_length().unwrap_or(0);
    let mut f = tokio::fs::File::create(&tmp).await?;
    let mut got = 0u64;
    let mut last = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let mut s = r.bytes_stream();
    while let Some(c) = s.next().await {
        let c = c?;
        got += c.len() as u64;
        tokio::io::AsyncWriteExt::write_all(&mut f, &c).await?;
        if last.elapsed().as_millis() >= 200 || got == total { last = std::time::Instant::now(); on(got, total); }
    }
    tokio::io::AsyncWriteExt::flush(&mut f).await?;
    Ok(tmp)
}

/// What was added on a pack's last page, on top of the pack: the newest build
/// of each for the instance. Returns what had no build.
pub async fn install_extras(paths: &Paths, manual: &Arc<Manual>, profile: &Value, extras: &[Value], on: impl Fn(usize, usize, &str)) -> Vec<String> {
    let mut missed = vec![];
    let version = profile["version"].as_str().unwrap_or("").to_string();
    let loader = profile["loader"].as_str().unwrap_or("").to_string();
    let root = profiles::root_of(paths, profile);
    for (i, x) in extras.iter().enumerate() {
        let kind = x["type"].as_str().unwrap_or("mod").to_string();
        let title = x["title"].as_str().map(String::from).unwrap_or_else(|| crate::ipc::s(&x["id"]));
        let r: Result<bool> = async {
            let mut url: Option<String> = None;
            if x["source"] == "curseforge" {
                let pid = x["id"].as_u64().or_else(|| crate::ipc::s(&x["id"]).parse().ok()).ok_or_else(|| anyhow!("bad id"))?;
                let mut files = crate::curseforge::get(&format!("/files?projectID={pid}")).await.map(|v| v["data"].as_array().cloned().unwrap_or_default()).unwrap_or_default();
                files.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
                let fits = files.iter().find(|f| {
                    let gv: Vec<String> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(|v| v.to_lowercase()).collect();
                    if !gv.contains(&version.to_lowercase()) { return false; }
                    let named: Vec<&String> = gv.iter().filter(|v| !v.starts_with(|c: char| c.is_ascii_digit())).collect();
                    kind != "mod" || named.is_empty() || named.contains(&&loader.to_lowercase())
                }).or(if kind != "mod" { files.first() } else { None }).cloned();
                if let Some(pick) = fits {
                    let fname = pick["fileName"].as_str().unwrap_or("").to_string();
                    url = crate::curseforge::download_url(pid, pick["id"].as_u64().unwrap_or(0), &fname).await;
                    if url.is_none() && kind != "world" {
                        manual.queue(pid, pick["id"].as_u64().unwrap_or(0), Some(fname), Some(title.clone()),
                            json!({ "server": false, "id": profile["id"], "projectType": kind }), profile["name"].as_str().map(String::from)).await;
                        return Ok(true);
                    }
                }
            } else {
                let id = urlencoding::encode(&crate::ipc::s(&x["id"])).into_owned();
                let mut q = format!("?game_versions={}", urlencoding::encode(&json!([version]).to_string()));
                if kind == "mod" { q += &format!("&loaders={}", urlencoding::encode(&json!([loader]).to_string())); }
                else if kind == "datapack" { q += &format!("&loaders={}", urlencoding::encode(r#"["datapack"]"#)); }
                let mut vs: Vec<Value> = crate::http::get_json(&format!("https://api.modrinth.com/v2/project/{id}/version{q}")).await.unwrap_or_default();
                if vs.is_empty() && kind != "mod" { vs = crate::http::get_json(&format!("https://api.modrinth.com/v2/project/{id}/version")).await.unwrap_or_default(); }
                url = vs.first().and_then(|v| { let fs = v["files"].as_array()?; fs.iter().find(|f| f["primary"] == true).or(fs.first()).and_then(|f| f["url"].as_str()).map(String::from) });
            }
            let Some(url) = url else { return Ok(false) };
            if kind == "world" {
                let tmp = download_to_temp(&url, "zip", |_, _| {}).await?;
                let r = crate::local::unzip_world(&tmp, &root.join("saves"));
                let _ = std::fs::remove_file(&tmp);
                r?;
                return Ok(true);
            }
            let folder = crate::modrinth::folder_for(&kind, false).unwrap_or("mods");
            let dir = root.join(folder);
            let fname = urlencoding::decode(url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("file")).map(|s| s.into_owned()).unwrap_or_default();
            crate::http::download(&Fetch { url: url.clone(), dest: dir.join(&fname), sha1: None, size: None }).await?;
            if kind == "mod" { crate::content::replace_same_mod_id(&dir, &fname); }
            Ok(true)
        }.await;
        if !matches!(r, Ok(true)) { missed.push(title.clone()); }
        on(i + 1, extras.len(), &title);
    }
    missed
}

// ── Updating an instance to another build of its pack ──

/// path -> (sha1, where to get it: { type: "url", url } or { type: "override", entryName }).
pub fn read_plan(zip: &Path) -> Result<(String, Value, Map<String, Value>)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?)?;
    let index: Value = serde_json::from_slice(&zip_entry(&mut z, "modrinth.index.json").ok_or_else(|| anyhow!("modrinth.index.json not found in .mrpack"))?)?;
    let mut files = Map::new();
    for f in index["files"].as_array().into_iter().flatten() {
        let rel = f["path"].as_str().unwrap_or("").replace('\\', "/");
        files.insert(rel, json!({ "sha1": f.pointer("/hashes/sha1"), "source": { "type": "url", "url": f["downloads"].get(0) } }));
    }
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        if e.is_dir() { continue; }
        let n = e.name().to_string();
        let Some(rel) = mrpack_rel_path(&n) else { continue };
        let mut b = vec![];
        e.read_to_end(&mut b)?;
        files.insert(rel.replace('\\', "/"), json!({ "sha1": sha1_hex(&b), "source": { "type": "override", "entryName": n } }));
    }
    Ok((index["name"].as_str().unwrap_or("Modpack").to_string(), index["dependencies"].clone(), files))
}

/// What moving the instance to this pack would do, file by file.
pub fn plan_update(root: &Path, zip: &Path) -> Result<(Value, String, Value, Map<String, Value>, bool)> {
    let old = read_meta(root);
    let old_files = old.as_ref().and_then(|m| m["files"].as_object().cloned()).unwrap_or_default();
    let (name, deps, new_files) = read_plan(zip)?;
    let cur = |rel: &str| crate::paths::inside(root, rel).and_then(|p| crate::http::sha1_file(&p));
    let (mut add, mut update_safe, mut update_conflict, mut delete_safe, mut delete_modified) = (vec![], vec![], vec![], vec![], vec![]);
    for (rel, n) in &new_files {
        let old_sha = old_files.get(rel).and_then(|v| v.as_str());
        let new_sha = n["sha1"].as_str();
        let c = cur(rel);
        match old_sha {
            None => { if c.is_none() { add.push(rel.clone()) } else if c.as_deref() != new_sha { update_conflict.push(rel.clone()) } }
            Some(o) if Some(o) == new_sha => { if c.is_none() { add.push(rel.clone()) } }
            Some(o) => {
                if c.is_none() { add.push(rel.clone()) } else if c.as_deref() == Some(o) { update_safe.push(rel.clone()) } else { update_conflict.push(rel.clone()) }
            }
        }
    }
    for (rel, o) in &old_files {
        if new_files.contains_key(rel) { continue; }
        let Some(c) = cur(rel) else { continue };
        if Some(c.as_str()) == o.as_str() { delete_safe.push(rel.clone()) } else { delete_modified.push(rel.clone()) }
    }
    let plan = json!({ "add": add, "updateSafe": update_safe, "updateConflict": update_conflict, "deleteSafe": delete_safe, "deleteModified": delete_modified });
    Ok((plan, name, deps, new_files, old.is_some()))
}

/// Carries a plan out: `overwrite` and `delete` are the conflicting paths the
/// user said yes to. Returns the new meta's file list.
pub async fn apply_update(root: &Path, zip: &Path, plan: &Value, new_files: &Map<String, Value>, overwrite: &[String], delete: &[String], on: impl Fn(usize, usize, &str)) -> Result<Map<String, Value>> {
    let list = |k: &str| plan[k].as_array().cloned().unwrap_or_default().into_iter().filter_map(|v| v.as_str().map(String::from)).collect::<Vec<_>>();
    let mut write: Vec<String> = list("add");
    write.extend(list("updateSafe"));
    write.extend(list("updateConflict").into_iter().filter(|r| overwrite.contains(r)));
    let mut remove: Vec<String> = list("deleteSafe");
    remove.extend(list("deleteModified").into_iter().filter(|r| delete.contains(r)));
    for rel in &remove { if let Some(p) = crate::paths::inside(root, rel) { let _ = std::fs::remove_file(p); } }
    let total = write.len();
    let mut z = zip::ZipArchive::new(std::fs::File::open(zip)?)?;
    for (i, rel) in write.iter().enumerate() {
        let Some(dest) = crate::paths::inside(root, rel) else { continue };
        let Some(f) = new_files.get(rel) else { continue };
        if let Some(d) = dest.parent() { std::fs::create_dir_all(d)?; }
        match f.pointer("/source/type").and_then(|v| v.as_str()) {
            Some("override") => {
                let b = zip_entry(&mut z, f.pointer("/source/entryName").and_then(|v| v.as_str()).unwrap_or("")).ok_or_else(|| anyhow!("{rel} is missing from the pack"))?;
                std::fs::write(&dest, b)?;
            }
            _ => {
                let url = f.pointer("/source/url").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("no download for {rel}"))?;
                crate::http::download(&Fetch { url: url.into(), dest, sha1: f["sha1"].as_str().map(String::from), size: None }).await?;
            }
        }
        on(i + 1, total, rel);
    }
    // What the pack owns now: those of its files that are on disk.
    let mut files = Map::new();
    for (rel, f) in new_files {
        let Some(p) = crate::paths::inside(root, rel).filter(|p| p.is_file()) else { continue };
        let sha = f["sha1"].as_str().map(String::from).or_else(|| crate::http::sha1_file(&p));
        files.insert(rel.clone(), json!(sha));
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn loaders_and_paths() {
        assert_eq!(loader_from_mrpack_deps(&json!({ "minecraft": "1.20.1", "fabric-loader": "0.15.0" })), ("fabric".into(), "0.15.0".into()));
        assert_eq!(loader_from_mrpack_deps(&json!({ "minecraft": "1.20.1" })), ("vanilla".into(), "".into()));
        assert_eq!(loader_from_curse_id("forge-1.20.1-47.2.0", "1.20.1"), ("forge".into(), "47.2.0".into()));
        assert_eq!(loader_from_curse_id("neoforge-21.1.180", "1.21.1"), ("neoforge".into(), "21.1.180".into()));
        assert_eq!(mrpack_rel_path("overrides/config/a.toml").as_deref(), Some("config/a.toml"));
        assert_eq!(mrpack_rel_path("server-overrides/x"), None);
        assert_eq!(mrpack_rel_path("modrinth.index.json"), None);
    }
}
