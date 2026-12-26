//! Modpacks: installing one (from a URL with a ticket the page follows, from
//! a file, from a URL and then joining a server), previewing what one holds,
//! the presets, updating an instance to another build of its pack, and the
//! CurseForge files that have to be downloaded by hand.

use super::{arg, s, Backend};
use crate::modpacks::{self, Hooks};
use crate::profiles;
use anyhow::Result;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

const PRESETS: &str = include_str!("../../../../frontend/assets/presets/presets.json");

#[derive(Default)]
pub struct State {
    installs: Mutex<HashMap<String, Value>>,
    previews: Mutex<HashMap<String, Value>>,
    presets: Mutex<HashMap<String, (i64, Value)>>,
    /// Prepared updates: profile id -> (pack file, plan, its files, deps).
    updates: Mutex<HashMap<String, (PathBuf, Value, Map<String, Value>, Value)>>,
}

fn label(phase: &str) -> &'static str {
    match phase { "download" => "Downloading the modpack", "extract" => "Extracting", "mods" => "Downloading mods", "done" => "Installed", "error" => "Install failed", _ => "Installing" }
}

/// One install's state, sent to the pages ("modpack-install"), to the
/// progress bar of its instance once it exists, and to the title bar's pill.
fn tell(b: &Backend, st: &Value) {
    let ticket = s(&st["ticket"]);
    b.modpacks.installs.lock().insert(ticket.clone(), st.clone());
    b.emit.emit("modpack-install", st.clone());
    let phase = st["phase"].as_str().unwrap_or("");
    let finished = st["finished"] == true;
    if let Some(pid) = st["profileId"].as_str() {
        if finished { b.emit.emit("launch-progress", json!({ "profileId": pid, "done": true, "label": label(phase) })); }
        else { b.emit.emit("launch-progress", json!({ "profileId": pid, "label": label(phase), "current": st["done"], "total": st["total"], "bytes": st["bytes"] == true })); }
    }
    b.activities.report(&json!({
        "key": format!("mp:{ticket}"), "kind": "instance", "id": st["profileId"].as_str().unwrap_or(""),
        "link": if st["profileId"].is_string() { Value::Null } else { json!(format!("instances.html?installing={}", urlencoding::encode(&ticket))) },
        "title": format!("Installing {}", st["name"].as_str().unwrap_or("Modpack")), "label": label(phase),
        "current": st["done"], "total": st["total"], "bytes": st["bytes"] == true, "done": finished,
    }), &b.emit);
}

fn patch(st: &Arc<Mutex<Value>>, b: &Backend, p: Value) {
    let v = { let mut g = st.lock(); for (k, v) in p.as_object().cloned().unwrap_or_default() { g[k] = v; } g.clone() };
    tell(b, &v);
}

/// A name for a server that no other server has.
fn unique_server_name(b: &Backend, base: &str) -> String {
    let clean = regex::Regex::new(r#"[\\/:*?"<>|]"#).unwrap().replace_all(base, "_").trim().to_string();
    let clean = if clean.is_empty() { "Modpack".to_string() } else { clean };
    let taken = |n: &str| b.servers.root(n).exists();
    if !taken(&clean) { return clean; }
    (2..).map(|i| format!("{clean} ({i})")).find(|n| !taken(n)).unwrap()
}

/// `modpack:install` as a server: a .mrpack's loader and version made into a
/// server, its overrides (server-overrides over overrides, never
/// client-overrides), and only the files it marks as wanted on a server.
async fn run_server_install(b: Arc<Backend>, o: Value) {
    let ticket = s(&o["ticket"]);
    let st = Arc::new(Mutex::new(json!({ "ticket": ticket, "name": o["name"].as_str().unwrap_or("Modpack"), "phase": "download", "kind": "server",
        "done": 0, "total": 0, "detail": "", "serverName": null, "profileId": null, "error": null, "finished": false })));
    patch(&st, &b, json!({}));
    let r: Result<String> = async {
        let (b2, st2) = (b.clone(), st.clone());
        let tmp = modpacks::download_to_temp(&s(&o["url"]), "mrpack", move |got, total| patch(&st2, &b2, json!({ "phase": "download", "done": got, "total": total, "bytes": true }))).await?;
        patch(&st, &b, json!({ "phase": "extract", "bytes": false }));
        let index: Value = {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&tmp)?)?;
            serde_json::from_slice(&modpacks::zip_entry(&mut z, "modrinth.index.json").ok_or_else(|| anyhow::anyhow!("modrinth.index.json not found in .mrpack"))?)?
        };
        let (loader, loader_version) = modpacks::loader_from_mrpack_deps(&index["dependencies"]);
        let mc = index["dependencies"]["minecraft"].as_str().unwrap_or("1.20.1").to_string();
        let kind = if ["forge", "neoforge", "fabric", "quilt"].contains(&loader.as_str()) { loader.clone() } else { "vanilla".into() };
        let pack_name = index["name"].as_str().map(String::from).or(o["name"].as_str().map(String::from)).unwrap_or("Modpack".into());
        let name = unique_server_name(&b, &pack_name);
        let java = super::servers::java_for(&b, &mc).await;
        let icon = modpacks::pack_icon(&tmp, o["iconUrl"].as_str(), "").await;
        let (b6, st6) = (b.clone(), st.clone());
        b.servers.make(&json!({ "name": name, "version": mc, "type": kind, "loaderVersion": loader_version, "icon": icon.unwrap_or_default() }), &java,
            &move |label| patch(&st6, &b6, json!({ "phase": "extract", "detail": label }))).await?;
        b.emit.emit("servers-changed", Value::Null);
        patch(&st, &b, json!({ "serverName": name, "name": pack_name }));
        let dir = b.servers.root(&name);
        let (tmp2, dir2, b7, st7) = (tmp.clone(), dir.clone(), b.clone(), st.clone());
        tokio::task::spawn_blocking(move || -> Result<()> {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&tmp2)?)?;
            let n = z.len();
            for i in 0..n {
                let mut e = z.by_index(i)?;
                if e.is_dir() { continue; }
                let en = e.name().to_string();
                let rel = if en == "modrinth.index.json" || en == "icon.png" || en.starts_with("client-overrides/") { None }
                    else if let Some(r) = en.strip_prefix("server-overrides/") { Some(r.to_string()) }
                    else if let Some(r) = en.strip_prefix("overrides/") { Some(r.to_string()) }
                    else { Some(en.clone()) };
                if let Some(out) = rel.filter(|r| !r.is_empty()).and_then(|r| super::fsbrowse::safe_path(&dir2, &r)) {
                    if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
                    let mut buf = vec![];
                    std::io::Read::read_to_end(&mut e, &mut buf)?;
                    std::fs::write(out, buf)?;
                }
                patch(&st7, &b7, json!({ "phase": "extract", "done": i + 1, "total": n }));
            }
            Ok(())
        }).await??;
        let files: Vec<Value> = index["files"].as_array().cloned().unwrap_or_default().into_iter().filter(|f| f["env"]["server"] != "unsupported").collect();
        patch(&st, &b, json!({ "phase": "mods", "done": 0, "total": files.len(), "detail": "" }));
        for (i, f) in files.iter().enumerate() {
            let rel = s(&f["path"]).replace('\\', "/");
            if let (Some(out), Some(url)) = (super::fsbrowse::safe_path(&dir, &rel), f["downloads"][0].as_str()) {
                let _ = crate::http::download(&crate::http::Fetch { url: url.into(), dest: out, sha1: f["hashes"]["sha1"].as_str().map(String::from), size: f["fileSize"].as_u64() }).await;
            }
            patch(&st, &b, json!({ "phase": "mods", "done": i + 1, "total": files.len(), "detail": rel }));
        }
        let _ = std::fs::remove_file(&tmp);
        Ok(name)
    }.await;
    match r {
        Ok(name) => patch(&st, &b, json!({ "phase": "done", "finished": true, "detail": "", "serverName": name })),
        Err(e) => patch(&st, &b, json!({ "phase": "error", "finished": true, "error": e.to_string() })),
    }
    b.emit.emit("servers-changed", Value::Null);
}

/// `modpack:install` as an instance: download, install, then what was added
/// on the last page; the page follows the ticket.
async fn run_install(b: Arc<Backend>, o: Value) {
    let ticket = s(&o["ticket"]);
    let st = Arc::new(Mutex::new(json!({ "ticket": ticket, "name": o["name"].as_str().unwrap_or("Modpack"), "phase": "download",
        "done": 0, "total": 0, "detail": "", "profileId": null, "error": null, "finished": false })));
    patch(&st, &b, json!({}));
    let r: Result<Value> = async {
        let (b2, st2) = (b.clone(), st.clone());
        let tmp = modpacks::download_to_temp(&s(&o["url"]), "mrpack", move |got, total| patch(&st2, &b2, json!({ "phase": "download", "done": got, "total": total, "bytes": true }))).await?;
        patch(&st, &b, json!({ "phase": "extract", "done": 0, "total": 0, "detail": "", "bytes": false }));
        let icon = o["icon"].as_str().filter(|i| i.len() < 8 * 1024 * 1024 && !i.trim_start().to_lowercase().starts_with("javascript:")).map(String::from);
        let (b3, st3, b4, st4, b5, st5) = (b.clone(), st.clone(), b.clone(), st.clone(), b.clone(), st.clone());
        let hooks = Hooks {
            name: o["rename"].as_str().map(String::from), icon, icon_url: o["iconUrl"].as_str().map(String::from),
            skip: o["skip"].as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default(),
            project_id: None,
            on_created: Some(Arc::new(move |p: &Value| { patch(&st3, &b3, json!({ "profileId": p["id"], "name": p["name"] })); b3.profiles_updated(); })),
            on_extract: Some(Arc::new(move |d, t| patch(&st4, &b4, json!({ "phase": "extract", "done": d, "total": t })))),
            on_progress: Some(Arc::new(move |d, t, l: &str| patch(&st5, &b5, json!({ "phase": "mods", "done": d, "total": t, "detail": l })))),
        };
        let res = modpacks::install(&b.paths, &b.manual, &tmp, &hooks).await;
        let _ = std::fs::remove_file(&tmp);
        let profile = res?;
        let id = profiles::id_of(&profile);
        // Which pack and build, so it can be kept on its newest.
        let project = &o["project"];
        if !project["id"].is_null() {
            let mut list = profiles::load(&b.paths);
            if let Some(p) = list.iter_mut().find(|p| profiles::id_of(p) == id) {
                p["projectId"] = json!(s(&project["id"]));
                p["projectProvider"] = json!(if project["source"] == "curseforge" { "curseforge" } else { "modrinth" });
                if !project["versionId"].is_null() { p["packVersionId"] = json!(s(&project["versionId"])); }
                p["keepProjectUpdated"] = json!(o["keepUpdated"] == true);
            }
            profiles::save(&b.paths, &list)?;
        }
        if let Some(extras) = o["extras"].as_array().filter(|e| !e.is_empty()) {
            let (b6, st6) = (b.clone(), st.clone());
            let missed = modpacks::install_extras(&b.paths, &b.manual, &profile, extras, move |d, t, l| patch(&st6, &b6, json!({ "phase": "mods", "done": d, "total": t, "detail": l }))).await;
            if !missed.is_empty() { eprintln!("[modpack] not added (no build for {}): {}", profile["version"].as_str().unwrap_or(""), missed.join(", ")); }
        }
        Ok(profile)
    }.await;
    match r {
        Ok(p) => patch(&st, &b, json!({ "phase": "done", "finished": true, "profileId": p["id"], "name": p["name"], "detail": "" })),
        Err(e) => patch(&st, &b, json!({ "phase": "error", "finished": true, "error": e.to_string() })),
    }
    b.profiles_updated();
    // Kept a while so a page that opens late still sees how it ended.
    tokio::time::sleep(std::time::Duration::from_secs(300)).await;
    b.modpacks.installs.lock().remove(&ticket);
}

/// Mods of a Modrinth pack with names and icons, one bulk request.
async fn name_mods(mods: &mut [Value]) {
    let ids: Vec<String> = mods.iter().filter_map(|m| m["projectId"].as_str().map(String::from)).collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    if ids.is_empty() { return; }
    let Ok(projects) = crate::http::get_json::<Vec<Value>>(&format!("https://api.modrinth.com/v2/projects?ids={}", urlencoding::encode(&json!(ids).to_string()))).await else { return };
    for m in mods.iter_mut() {
        let Some(p) = m["projectId"].as_str().and_then(|id| projects.iter().find(|p| p["id"] == id)).cloned() else { continue };
        if p["title"].is_string() { m["name"] = p["title"].clone(); }
        if p["icon_url"].is_string() { m["icon"] = p["icon_url"].clone(); }
        if let Some(t) = p["project_type"].as_str() {
            m["kind"] = json!(match t { "mod" => "mod", "resourcepack" => "resource pack", "shader" => "shader pack", o => o });
        }
    }
}

async fn preview(url: &str) -> Value {
    let r: Result<Value> = async {
        let z = crate::remote_zip::RemoteZip::open(url).await.map_err(|_| anyhow::anyhow!("that pack could not be opened"))?;
        if let Some(b) = z.get("modrinth.index.json").await? {
            let index: Value = serde_json::from_slice(&b)?;
            let cdn = regex::Regex::new(r"/data/([A-Za-z0-9]+)/versions/").unwrap();
            let mut mods: Vec<Value> = index["files"].as_array().into_iter().flatten().map(|f| {
                let p = s(&f["path"]);
                let pid = f["downloads"].as_array().into_iter().flatten().filter_map(|u| u.as_str()).find_map(|u| cdn.captures(u).map(|c| c[1].to_string()));
                let file = p.rsplit('/').next().unwrap_or("").to_string();
                let tidy = regex::Regex::new(r"(?i)\.(jar|zip)$").unwrap().replace(&file, "").replace(['_', '-'], " ").trim().to_string();
                let kind = if p.starts_with("mods/") { "mod" } else if p.starts_with("resourcepacks/") { "resource pack" } else if p.starts_with("shaderpacks/") { "shader pack" } else { "file" };
                json!({ "path": p, "projectId": pid, "name": tidy, "kind": kind, "size": f["fileSize"].as_u64().unwrap_or(0) })
            }).collect();
            name_mods(&mut mods).await;
            return Ok(json!({ "name": index["name"], "packVersion": index["versionId"], "mods": mods }));
        }
        if let Some(b) = z.get("manifest.json").await? {
            let m: Value = serde_json::from_slice(&b)?;
            return Ok(json!({ "name": m["name"], "packVersion": m["version"], "mods": [], "unnamed": m["files"].as_array().map(|a| a.len()).unwrap_or(0) }));
        }
        Ok(json!({ "error": "that pack has no index in it" }))
    }.await;
    r.unwrap_or_else(|e| json!({ "error": e.to_string() }))
}

async fn resolve_preset(b: &Backend, id: &Value) -> Value {
    let list: Value = serde_json::from_str(PRESETS).unwrap_or(json!({}));
    let Some(p) = list["presets"].as_array().into_iter().flatten().find(|p| p["id"] == *id).cloned() else { return json!({ "success": false, "error": "No such preset" }) };
    if p["mrpack"].is_string() {
        return json!({ "success": true, "url": p["mrpack"], "version": p["version"], "loader": p["loader"], "icon": null, "title": p["name"] });
    }
    let Some(slug) = p["modrinth"].as_str() else { return json!({ "success": false, "error": "That preset names no pack" }) };
    let gv = p["gameVersion"].as_str().unwrap_or("").to_string();
    let key = format!("{slug}|{gv}");
    if let Some((at, a)) = b.modpacks.presets.lock().get(&key).cloned() { if profiles::now_ms() - at < 30 * 60 * 1000 { return a; } }
    let e = urlencoding::encode(slug);
    let (u1, u2) = (format!("https://api.modrinth.com/v2/project/{e}"), format!("https://api.modrinth.com/v2/project/{e}/version"));
    let (proj, versions) = tokio::join!(crate::http::get_json::<Value>(&u1), crate::http::get_json::<Vec<Value>>(&u2));
    let versions = match versions { Ok(v) => v, Err(err) => return json!({ "success": false, "error": format!("Modrinth could not be reached: {err}") }) };
    let proj = proj.ok();
    let fits: Vec<&Value> = versions.iter().filter(|v| gv.is_empty() || v["game_versions"].as_array().map(|a| a.iter().any(|x| x == gv.as_str())).unwrap_or(false)).collect();
    let pick = fits.iter().find(|v| v["version_type"] == "release").or(fits.first()).copied();
    let is_pack = |f: &&Value| f["filename"].as_str().map(|n| n.to_lowercase().ends_with(".mrpack")).unwrap_or(false);
    let file = pick.and_then(|v| { let fs = v["files"].as_array()?; fs.iter().filter(is_pack).find(|f| f["primary"] == true).or_else(|| fs.iter().find(is_pack)) });
    let (Some(pick), Some(file)) = (pick, file) else { return json!({ "success": false, "error": "That pack has no version to install" }) };
    let gvs = pick["game_versions"].as_array().cloned().unwrap_or_default();
    let answer = json!({
        "success": true, "url": file["url"],
        "version": if gv.is_empty() { gvs.last().cloned().unwrap_or(Value::Null) } else { json!(gv) },
        "loader": pick["loaders"].get(0), "packVersion": pick["version_number"],
        "icon": proj.as_ref().map(|p| p["icon_url"].clone()), "title": proj.as_ref().and_then(|p| p["title"].as_str().map(String::from)).map(Value::from).unwrap_or(p["name"].clone()),
        "projectId": proj.as_ref().map(|p| p["id"].clone()),
    });
    b.modpacks.presets.lock().insert(key, (profiles::now_ms(), answer.clone()));
    answer
}

fn progress_to(b: &Arc<Backend>, key: &'static str) -> Arc<dyn Fn(usize, usize, &str) + Send + Sync> {
    let b = b.clone();
    Arc::new(move |d, t, l: &str| {
        b.emit.emit("import-progress", json!({ "done": d, "total": t, "label": l }));
        b.emit.emit("launch-progress", json!({ "profileId": key, "label": if l.is_empty() { "Importing modpack" } else { l }, "current": d, "total": t }));
    })
}

/// An instance moved onto a newer .mrpack of its pack, file by file: the
/// conflicting paths in `overwrite` and `delete` are the ones agreed to, and
/// everything else you changed yourself stays.
pub(crate) async fn update_pack_from(b: &Arc<Backend>, id: &str, file: &std::path::Path, overwrite: &[String], delete: &[String]) -> Result<()> {
    let root = profiles::get(&b.paths, id).map(|p| profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.instance_root(id, None));
    let (plan, _name, deps, files, _) = modpacks::plan_update(&root, file)?;
    apply_pack_update(b, id, &root, file, &plan, &files, &deps, overwrite, delete).await
}

#[allow(clippy::too_many_arguments)]
async fn apply_pack_update(b: &Arc<Backend>, id: &str, root: &std::path::Path, file: &std::path::Path, plan: &Value, files: &serde_json::Map<String, Value>, deps: &Value, overwrite: &[String], delete: &[String]) -> Result<()> {
    let meta = modpacks::apply_update(root, file, plan, files, overwrite, delete, |_, _, _| {}).await?;
    let name = profiles::get(&b.paths, id).and_then(|p| p["name"].as_str().map(String::from)).unwrap_or_default();
    modpacks::write_meta(root, &crate::modpacks::read_plan(file).map(|x| x.0).unwrap_or(name), &meta);
    let (loader, lv) = modpacks::loader_from_mrpack_deps(deps);
    let mut list = profiles::load(&b.paths);
    if let Some(p) = list.iter_mut().find(|p| profiles::id_of(p) == id) {
        if let Some(v) = deps["minecraft"].as_str() { p["version"] = json!(v); }
        p["loader"] = json!(loader);
        if !lv.is_empty() { p["loaderVersion"] = json!(lv); }
        p["modpack"] = json!(true);
    }
    profiles::save(&b.paths, &list)?;
    b.profiles_updated();
    Ok(())
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "modpack:install" => {
            if o["url"].is_null() || o["ticket"].is_null() { return Ok(Some(json!({ "success": false, "error": "missing url or ticket" }))); }
            if b.modpacks.installs.lock().contains_key(&s(&o["ticket"])) { return Ok(Some(json!({ "success": true, "already": true }))); }
            if o["as"] == "server" { tokio::spawn(run_server_install(b.clone(), o)); return Ok(Some(json!({ "success": true, "as": "server" }))); }
            tokio::spawn(run_install(b.clone(), o));
            json!({ "success": true, "as": "instance" })
        }
        "modpack:installState" => b.modpacks.installs.lock().get(&s(&o["ticket"])).cloned().unwrap_or(Value::Null),
        "modpack:preview" => {
            let key = s(&o["url"]);
            if key.is_empty() { return Ok(Some(json!({ "error": "no pack" }))); }
            if let Some(v) = b.modpacks.previews.lock().get(&key).cloned() { return Ok(Some(v)); }
            let v = preview(&key).await;
            b.modpacks.previews.lock().insert(key, v.clone());
            v
        }
        "presets:list" => match serde_json::from_str::<Value>(PRESETS) {
            Ok(j) => json!({ "success": true, "presets": if j["presets"].is_array() { j["presets"].clone() } else { json!([]) } }),
            Err(e) => json!({ "success": false, "error": e.to_string(), "presets": [] }),
        },
        "presets:resolve" => resolve_preset(b, &o["id"]).await,
        // A pack file from the computer, or a Prism / MultiMC instance zip.
        "import-pack" => {
            let Some(file) = b.ui.pick("A modpack (.mrpack, CurseForge .zip) or a Prism / MultiMC instance (.zip)", &crate::ui::filters(&[("Modpack", &["mrpack", "zip"])]), false, false).into_iter().next()
                else { return Ok(Some(json!({ "success": false, "error": "No file selected" }))) };
            let on = progress_to(b, "import");
            on(0, 1, "Reading pack…");
            let hooks = Hooks { on_progress: Some(on), ..Default::default() };
            let is_mmc = crate::imports::is_mmc_zip(&file);
            let r = if is_mmc { crate::imports::import_mmc_zip(&b.paths, &file, &hooks).await } else { modpacks::install(&b.paths, &b.manual, &file, &hooks).await };
            b.emit.emit("import-progress", json!({ "done": 1, "total": 1, "finished": true }));
            b.emit.emit("launch-progress", json!({ "profileId": "import", "done": true, "label": "Imported" }));
            b.profiles_updated();
            match r { Ok(p) => json!({ "success": true, "profile": p }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "install-mrpack-url" => {
            let r: Result<Value> = async {
                let tmp = modpacks::download_to_temp(&s(&o), "mrpack", |_, _| {}).await?;
                let r = modpacks::install_mrpack(&b.paths, &tmp, &Hooks::default()).await;
                let _ = std::fs::remove_file(&tmp);
                r
            }.await;
            b.profiles_updated();
            match r { Ok(p) => json!({ "success": true, "profile": p }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        // Install a server's pack, then start it joining the server.
        "handle-mrpack-quickplay" => {
            if o["accountId"].is_null() { return Ok(Some(json!({ "success": false, "error": "No account selected" }))); }
            let url = s(&o["mrpackUrl"]);
            if url.is_empty() { return Ok(Some(json!({ "success": false, "error": "Invalid or missing mrpack Path" }))); }
            let r: Result<Value> = async {
                let tmp = modpacks::download_to_temp(&url, "mrpack", |_, _| {}).await?;
                let r = modpacks::install_mrpack(&b.paths, &tmp, &Hooks::default()).await;
                let _ = std::fs::remove_file(&tmp);
                r
            }.await;
            b.profiles_updated();
            match r {
                Err(e) => json!({ "success": false, "error": e.to_string() }),
                Ok(p) => {
                    let me = b.clone();
                    let go = json!({ "profileId": p["id"], "playerId": o["accountId"], "quickplaybool": true, "quickplayip": o["serverIp"] });
                    tokio::spawn(async move { me.launch(go).await });
                    Value::Null
                }
            }
        }
        "prepare-modpack-update" => {
            let id = s(&o["profileId"]);
            let Some(file) = b.ui.pick("Select the new .mrpack to update to", &crate::ui::filters(&[("Modrinth Pack", &["mrpack"])]), false, false).into_iter().next()
                else { return Ok(Some(json!({ "success": false, "error": "No file selected" }))) };
            let root = profiles::get(&b.paths, &id).map(|p| profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.instance_root(&id, None));
            match modpacks::plan_update(&root, &file) {
                Ok((plan, name, deps, files, has_meta)) => {
                    b.modpacks.updates.lock().insert(id, (file, plan.clone(), files, deps));
                    json!({ "success": true, "hasMeta": has_meta, "name": name, "plan": plan })
                }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "apply-modpack-update" => {
            let id = s(&o["profileId"]);
            let Some((file, plan, files, deps)) = b.modpacks.updates.lock().get(&id).cloned() else { return Ok(Some(json!({ "success": false, "error": "No prepared update — please start again." }))) };
            let d = &o["decisions"];
            let chosen = |k: &str, want: &str| d[k].as_object().map(|m| m.iter().filter(|(_, v)| *v == want).map(|(k, _)| k.clone()).collect::<Vec<_>>()).unwrap_or_default();
            let root = profiles::get(&b.paths, &id).map(|p| profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.instance_root(&id, None));
            match apply_pack_update(b, &id, &root, &file, &plan, &files, &deps, &chosen("conflicts", "update"), &chosen("deletes", "delete")).await {
                Err(e) => json!({ "success": false, "error": e.to_string() }),
                Ok(()) => { b.modpacks.updates.lock().remove(&id); json!({ "success": true }) }
            }
        }

        // ── CurseForge ──
        "curseforge:downloadUrl" => {
            let (pid, fid) = (o["projectID"].as_u64().or_else(|| s(&o["projectID"]).parse().ok()).unwrap_or(0), o["fileID"].as_u64().or_else(|| s(&o["fileID"]).parse().ok()).unwrap_or(0));
            let name = s(&o["fileName"]);
            match crate::curseforge::download_url(pid, fid, &name).await {
                Some(u) => json!({ "success": true, "url": u }),
                None if o["manual"]["dest"].is_object() => {
                    let m = &o["manual"];
                    let key = b.manual.queue(pid, fid, (!name.is_empty()).then_some(name), m["title"].as_str().map(String::from), m["dest"].clone(), m["where"].as_str().map(String::from)).await;
                    json!({ "success": false, "manual": true, "key": key, "error": "This project does not allow downloads from other apps. Download it from its page and the launcher will pick it up." })
                }
                None => json!({ "success": false, "error": "CurseForge won't hand out a download link for this file — the author has usually disabled third-party downloads. Get it from the CurseForge website instead." }),
            }
        }
        "curse-manual:list" => b.manual.list(),
        "curse-manual:open" => match b.manual.get(&s(&o["key"])) { Some(i) => { b.ui.open_url(&i.page); json!({ "success": true }) } None => json!({ "success": false }) },
        "curse-manual:pick" => {
            let Some(item) = b.manual.get(&s(&o["key"])) else { return Ok(Some(json!({ "success": false, "error": "Nothing waiting" }))) };
            let title = format!("Where is {}?", item.file_name.clone().or(item.title.clone()).unwrap_or_default());
            let Some(file) = b.ui.pick(&title, &[], false, false).into_iter().next() else { return Ok(Some(json!({ "success": false, "canceled": true }))) };
            b.picked.lock().insert(file.clone());
            if o["force"] != true && !crate::curse_manual::Manual::is_the_file(&item, &file) {
                return Ok(Some(json!({ "success": false, "mismatch": true, "file": file, "error": format!("That is not {}: it is not the file CurseForge has for this.", item.file_name.unwrap_or_default()) })));
            }
            match b.manual.install(&item.key, &file) { Ok(()) => json!({ "success": true }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        // Only a file this session's own dialog picked.
        "curse-manual:useAnyway" => {
            let file = PathBuf::from(s(&o["file"]));
            if !b.picked.lock().contains(&file) { return Ok(Some(json!({ "success": false }))); }
            match b.manual.install(&s(&o["key"]), &file) { Ok(()) => json!({ "success": true }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "curse-manual:skip" => { b.manual.skip(&s(&o["key"])); json!({ "success": true }) }
        "curse-manual:clear" => { b.manual.clear(); json!({ "success": true }) }
        _ => return Ok(None),
    }))
}
