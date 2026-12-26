//! The instance page's channels.

use super::{arg, s, Backend};
use crate::{content, profiles, servers_dat};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::sync::Arc;

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let p = &b.paths;
    let o = arg(a, 0);
    let prof = || profiles::get(p, &s(&o["profileId"])).ok_or_else(|| anyhow!("No such instance"));
    let tab_dir = || -> Result<std::path::PathBuf> {
        let tab = s(&o["tab"]);
        if !["mods", "resourcepacks", "shaderpacks", "datapacks"].contains(&tab.as_str()) { anyhow::bail!("No such tab"); }
        Ok(profiles::root_of(p, &prof()?).join(tab))
    };
    Ok(Some(match ch {
        "get-instance-mods" => {
            let Ok(pr) = prof() else { return Ok(Some(json!([]))) };
            let tab = s(&o["tab"]);
            let emit = b.emit.clone();
            let pid = o["profileId"].clone();
            content::list(p, &pr, &tab, |early| emit.emit("instance-content-partial", json!({ "profileId": pid, "tab": tab, "results": early }))).await
        }
        "set-mod-enabled" => match tab_dir() { Ok(d) => content::set_enabled(&d, &s(&o["filename"]), o["enabled"].as_bool().unwrap_or(false)), Err(e) => json!({ "success": false, "error": e.to_string() }) },
        "get-enabled-resourcepacks" => json!(content::enabled_packs(&profiles::root_of(p, &prof()?))),
        "set-resourcepack-enabled" => {
            let root = profiles::root_of(p, &prof()?);
            let entry = format!("file/{}", s(&o["filename"]));
            let mut packs: Vec<String> = content::enabled_packs(&root).into_iter().filter(|x| *x != entry).collect();
            if o["enabled"].as_bool().unwrap_or(false) { packs.push(entry); }
            match content::set_enabled_packs(&root, &packs) { Ok(()) => json!({ "success": true }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "modrinth:changelog" => {
            let id = s(&o["versionId"]);
            if id.is_empty() { return Ok(Some(json!({ "error": "No version" }))); }
            match crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/version/{id}")).await {
                Ok(v) => json!({ "changelog": v["changelog"].as_str().unwrap_or(""), "name": v["name"].as_str().or(v["version_number"].as_str()).unwrap_or(""),
                    "versionNumber": v["version_number"].as_str().unwrap_or(""), "datePublished": v["date_published"] }),
                Err(e) => json!({ "error": e.to_string() }),
            }
        }
        "update-instance-mod" => {
            let r = async {
                let dir = tab_dir()?;
                let dest = crate::modrinth::download_into(&dir.parent().unwrap().to_path_buf(), &tab_kind(&s(&o["tab"])), false, &s(&o["fileUrl"]), None).await?;
                let new = dest.file_name().unwrap().to_string_lossy().into_owned();
                let old = s(&o["oldFilename"]);
                if old != new && !old.contains(['/', '\\']) { let _ = std::fs::remove_file(dir.join(&old)); }
                if s(&o["tab"]) == "resourcepacks" {
                    let root = dir.parent().unwrap();
                    let packs = content::enabled_packs(root);
                    if packs.contains(&format!("file/{old}")) {
                        content::set_enabled_packs(root, &packs.into_iter().map(|x| if x == format!("file/{old}") { format!("file/{new}") } else { x }).collect::<Vec<_>>())?;
                    }
                }
                Ok::<_, anyhow::Error>(new)
            }.await;
            match r { Ok(f) => json!({ "success": true, "filename": f }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "delete-instance-mod" => {
            let r = (|| {
                let dir = tab_dir()?;
                let f = s(&o["filename"]);
                if f.contains(['/', '\\']) || f == ".." { anyhow::bail!("Invalid filename"); }
                let full = dir.join(&f);
                if full.is_dir() { std::fs::remove_dir_all(&full)?; } else if full.exists() { std::fs::remove_file(&full)?; }
                if s(&o["tab"]) == "resourcepacks" {
                    let root = dir.parent().unwrap();
                    let packs: Vec<String> = content::enabled_packs(root).into_iter().filter(|x| *x != format!("file/{f}")).collect();
                    content::set_enabled_packs(root, &packs)?;
                }
                Ok::<_, anyhow::Error>(())
            })();
            match r { Ok(()) => json!({ "success": true }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "instance:providedMods" => {
            let pr = prof().ok();
            if pr.as_ref().map(|x| x["project"].is_object() && x["loader"].as_str().unwrap_or("").eq_ignore_ascii_case("fabric")).unwrap_or(false) {
                json!({ "modrinth": ["P7dR8mSH"], "curseforge": [306612] })
            } else { json!({ "modrinth": [], "curseforge": [] }) }
        }
        // ── its multiplayer list ──
        "get-instance-servers" => {
            let pr = prof()?;
            let root = profiles::root_of(p, &pr);
            json!(servers_dat::read(&root.join("servers.dat")).iter().enumerate().map(|(i, s)| json!({ "index": i,
                "name": s["name"].as_str().filter(|x| !x.is_empty()).unwrap_or("Unknown"), "ip": s["ip"].as_str().unwrap_or(""),
                "icon": s["icon"], "acceptTextures": s["acceptTextures"].as_i64().unwrap_or(0), "folder": root })).collect::<Vec<_>>())
        }
        "add-instance-server" | "edit-instance-server" | "delete-instance-server" | "reorder-instance-server" | "remember-server-icon" => {
            let _g = b.servers_lock.lock().await;
            let file = profiles::root_of(p, &prof()?).join("servers.dat");
            let mut list = servers_dat::read(&file);
            let idx = |k: &str| o[k].as_i64().unwrap_or(-1);
            let in_range = |i: i64, l: &Vec<Value>| i >= 0 && (i as usize) < l.len();
            match ch {
                "add-instance-server" => {
                    let mut n = json!({ "name": o["name"].as_str().unwrap_or(""), "ip": o["ip"].as_str().unwrap_or(""), "acceptTextures": 1 });
                    if let Some(ic) = servers_dat::normalize_icon(&o["icon"]) { n["icon"] = json!(ic); }
                    list.push(n);
                }
                "edit-instance-server" => {
                    let i = idx("index");
                    if !in_range(i, &list) { return Ok(Some(json!({ "success": false, "error": "Server not found" }))); }
                    let e = &mut list[i as usize];
                    if !o["name"].is_null() { e["name"] = o["name"].clone(); }
                    if !o["ip"].is_null() { e["ip"] = o["ip"].clone(); }
                    if o.get("icon").is_some() {
                        match servers_dat::normalize_icon(&o["icon"]) { Some(ic) => e["icon"] = json!(ic), None => { if let Some(m) = e.as_object_mut() { m.remove("icon"); } } }
                    }
                }
                "delete-instance-server" => {
                    let i = idx("index");
                    if !in_range(i, &list) { return Ok(Some(json!({ "success": false, "error": "Server not found" }))); }
                    list.remove(i as usize);
                }
                "reorder-instance-server" => {
                    let (f, t) = (idx("from"), idx("to"));
                    if !in_range(f, &list) || !in_range(t, &list) { return Ok(Some(json!({ "success": false, "error": "Out of range" }))); }
                    let it = list.remove(f as usize); list.insert(t as usize, it);
                }
                _ => {
                    let Some(ic) = servers_dat::normalize_icon(&o["icon"]) else { return Ok(Some(json!({ "success": false }))) };
                    let ip = s(&o["ip"]);
                    let Some(hit) = list.iter_mut().find(|x| x["ip"].as_str().unwrap_or("").trim() == ip.trim()) else { return Ok(Some(json!({ "success": false, "error": "no such server" }))) };
                    if hit["icon"].as_str().map(|x| !x.is_empty()).unwrap_or(false) { return Ok(Some(json!({ "success": false, "error": "already has an icon" }))); }
                    hit["icon"] = json!(ic);
                }
            }
            match servers_dat::write(&file, &list) { Ok(()) => json!({ "success": true, "name": o["name"], "ip": o["ip"] }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
        }
        "get-server-status" => servers_dat::status(&s(&o["ip"])).await,

        // ── shared options and servers ──
        "sync:apply" => servers_dat::apply(p, &b.store),
        "sync:status" => {
            let on = |k: &str| b.store.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
            let mut out = json!({ "options": on("syncOptions"), "servers": on("syncServers") });
            if !o["profileId"].is_null() {
                out["instance"] = match profiles::get(p, &s(&o["profileId"])) {
                    Some(x) => json!({ "options": !x["noSyncOptions"].as_bool().unwrap_or(false), "servers": !x["noSyncServers"].as_bool().unwrap_or(false),
                        "merged": !x["modpack"].is_null() || !x["serverProjectId"].is_null() || !x["serverAddress"].is_null() }),
                    None => Value::Null,
                };
            }
            out
        }
        "sync:enable" | "sync:disable" | "sync:setInstance" | "sync:enableMerged" => {
            let r = (|| -> Result<Value> {
                let kind = s(&o["kind"]);
                let file = if kind == "servers" || ch == "sync:enableMerged" { "servers.dat" } else { "options.txt" };
                let flag_key = if file == "servers.dat" { "syncServers" } else { "syncOptions" };
                let shared = servers_dat::shared_dir(p).join(file);
                std::fs::create_dir_all(servers_dat::shared_dir(p))?;
                let unlink = |target: &std::path::Path| -> Result<()> {
                    if servers_dat::is_same_file(target, &shared) { std::fs::remove_file(target)?; std::fs::copy(&shared, target)?; }
                    Ok(())
                };
                match ch {
                    "sync:enable" => {
                        let src = profiles::get(p, &s(&o["sourceId"])).map(|x| profiles::root_of(p, &x).join(file));
                        match src.filter(|f| f.exists()) {
                            Some(f) => { std::fs::copy(f, &shared)?; }
                            None => if file == "servers.dat" { servers_dat::write(&shared, &[])?; } else { std::fs::write(&shared, "")?; },
                        }
                        b.store.set(flag_key, json!(true))?;
                        servers_dat::apply(p, &b.store);
                    }
                    "sync:disable" => {
                        for x in profiles::load(p) { unlink(&profiles::root_of(p, &x).join(file))?; }
                        b.store.set(flag_key, json!(false))?;
                    }
                    "sync:enableMerged" => {
                        let list: Vec<Value> = o["servers"].as_array().into_iter().flatten().map(|x| json!({ "name": x["name"], "ip": x["ip"], "icon": x["icon"], "acceptTextures": x["acceptTextures"].as_i64().unwrap_or(1) })).collect();
                        servers_dat::write(&shared, &list)?;
                        b.store.set("syncServers", json!(true))?;
                        servers_dat::apply(p, &b.store);
                        return Ok(json!({ "success": true, "count": list.len() }));
                    }
                    _ => {
                        let flag = if file == "servers.dat" { "noSyncServers" } else { "noSyncOptions" };
                        let mut list = profiles::load(p);
                        let Some(x) = list.iter_mut().find(|x| profiles::id_of(x) == s(&o["profileId"])) else { return Ok(json!({ "success": false, "error": "no such instance" })) };
                        let on = o["enabled"].as_bool().unwrap_or(false);
                        if on { if let Some(m) = x.as_object_mut() { m.remove(flag); } } else { x[flag] = json!(true); }
                        let root = profiles::root_of(p, x);
                        profiles::save(p, &list)?;
                        if on { servers_dat::apply(p, &b.store); } else { unlink(&root.join(file))?; }
                        b.emit.emit("profiles-updated", Value::Array(profiles::load(p)));
                    }
                }
                Ok(json!({ "success": true }))
            })();
            r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
        }
        "sync:allServers" => {
            let mut seen: Vec<(String, Value)> = vec![];
            for x in profiles::load(p) {
                let who = x["name"].as_str().map(String::from).unwrap_or(profiles::id_of(&x));
                for sv in servers_dat::read(&servers_dat::file_of(p, &x)) {
                    let k = servers_dat::key(&sv);
                    match seen.iter_mut().find(|(kk, _)| *kk == k) {
                        Some((_, e)) => { e["count"] = json!(e["count"].as_i64().unwrap_or(0) + 1); e["from"].as_array_mut().unwrap().push(json!(who)); }
                        None => seen.push((k.clone(), json!({ "key": k, "name": sv["name"].as_str().unwrap_or(""), "ip": sv["ip"].as_str().unwrap_or(""), "icon": sv["icon"],
                            "acceptTextures": sv["acceptTextures"].as_i64().unwrap_or(1), "count": 1, "from": [who] }))),
                    }
                }
            }
            let mut by_ip: Vec<(String, Value)> = vec![];
            for (_, e) in seen {
                let ip = e["ip"].as_str().unwrap_or("").trim().to_lowercase();
                match by_ip.iter_mut().find(|(k, _)| *k == ip) {
                    Some((_, g)) => {
                        g["names"].as_array_mut().unwrap().push(json!({ "name": e["name"], "count": e["count"], "from": e["from"] }));
                        for f in e["from"].as_array().unwrap() { if !g["from"].as_array().unwrap().contains(f) { g["from"].as_array_mut().unwrap().push(f.clone()); } }
                        if g["icon"].is_null() && !e["icon"].is_null() { g["icon"] = e["icon"].clone(); }
                    }
                    None => by_ip.push((ip.clone(), json!({ "key": ip, "ip": e["ip"], "icon": e["icon"], "acceptTextures": e["acceptTextures"],
                        "names": [{ "name": e["name"], "count": e["count"], "from": e["from"] }], "from": e["from"] }))),
                }
            }
            let mut out: Vec<Value> = by_ip.into_iter().map(|(_, mut g)| {
                let names = g["names"].as_array_mut().unwrap();
                names.sort_by(|a, b| b["count"].as_i64().cmp(&a["count"].as_i64()).then_with(|| a["name"].as_str().cmp(&b["name"].as_str())));
                g["name"] = names.first().map(|n| n["name"].clone()).unwrap_or(g["ip"].clone());
                g["count"] = json!(g["from"].as_array().unwrap().len());
                g
            }).collect();
            out.sort_by(|a, b| b["count"].as_i64().cmp(&a["count"].as_i64()).then_with(|| a["name"].as_str().cmp(&b["name"].as_str())));
            json!(out)
        }

        // ── its worlds ──
        "get-instance-worlds" => {
            let saves = profiles::root_of(p, &prof()?).join("saves");
            let mut out = vec![];
            for e in std::fs::read_dir(&saves).into_iter().flatten().flatten() {
                if !e.path().is_dir() { continue; }
                let folder = e.file_name().to_string_lossy().into_owned();
                let (mut name, mut version, mut last) = (folder.clone(), Value::Null, json!(0));
                if let Ok((v, _, _)) = std::fs::read(e.path().join("level.dat")).map_err(anyhow::Error::from).and_then(|b| crate::nbt::parse(&b)) {
                    let d = crate::nbt::simplify(&v)["Data"].clone();
                    if let Some(n) = d["LevelName"].as_str() { name = n.into(); }
                    version = d["Version"]["Name"].clone();
                    last = d["LastPlayed"].clone();
                }
                let icon = std::fs::read(e.path().join("icon.png")).ok().map(|b| format!("data:image/png;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, b)));
                out.push(json!({ "folder": folder, "name": name, "version": version, "lastPlayed": last, "icon": icon, "path": e.path() }));
            }
            out.sort_by(|a, b| b["lastPlayed"].as_i64().cmp(&a["lastPlayed"].as_i64()));
            json!(out)
        }
        "import-world" => {
            let folder = s(&o["mode"]) == "folder";
            let picked = b.ui.pick(if folder { "Import a world folder" } else { "Import a world (.zip)" },
                &if folder { vec![] } else { crate::ui::filters(&[("World zip", &["zip"])]) }, false, folder);
            match picked.first() { Some(src) => import_world(&profiles::root_of(p, &prof()?), src), None => json!({ "success": false, "cancelled": true }) }
        }
        "world:installFromUrl" => {
            let u = s(&o["url"]);
            let ok = url::Url::parse(&u).ok().filter(|x| x.scheme() == "https" && x.host_str().map(|h| regex::Regex::new(r"(?i)(^|\.)(forgecdn\.net|curseforge\.com)$").unwrap().is_match(h)).unwrap_or(false));
            if ok.is_none() { return Ok(Some(json!({ "success": false, "error": "Worlds are only downloaded from CurseForge" }))); }
            let tmp = std::env::temp_dir().join(format!("world-dl-{}.zip", profiles::now_ms()));
            let r = crate::http::download(&crate::http::Fetch { url: u, dest: tmp.clone(), sha1: None, size: None }).await;
            let out = match r { Ok(()) => import_world(&profiles::root_of(p, &prof()?), &tmp), Err(e) => json!({ "success": false, "error": e.to_string() }) };
            let _ = std::fs::remove_file(tmp);
            out
        }

        // ── screenshots, runs, logs, play time ──
        "get-instance-screenshots" => {
            let dir = profiles::root_of(p, &prof()?).join("screenshots");
            let re = regex::Regex::new(r"(?i)\.(png|jpg|jpeg)$").unwrap();
            let mut v: Vec<(f64, Value)> = std::fs::read_dir(&dir).into_iter().flatten().flatten().filter(|e| re.is_match(&e.file_name().to_string_lossy()))
                .map(|e| (e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0),
                    json!({ "name": e.file_name().to_string_lossy(), "path": e.path() }))).collect();
            v.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
            json!(v.into_iter().map(|x| x.1).collect::<Vec<_>>())
        }
        "get-instance-runs" => {
            let id = s(&arg(a, 0));
            let live: Vec<u32> = b.running.list.lock().iter().filter(|(i, _)| *i == id).map(|(_, p)| *p).collect();
            b.runs.list(&id, &live)
        }
        "get-instance-logs" => {
            let id = s(&arg(a, 0));
            let run = arg(a, 1);
            let root = profiles::get(p, &id).map(|x| profiles::root_of(p, &x)).unwrap_or_else(|| p.clients().join(&id));
            b.runs.logs(&id, run.as_str().filter(|r| !r.is_empty()), &root)
        }
        "playtime:get" => crate::runs::playtime(p, o["profileId"].as_str().map(String::from).or_else(|| o["profileId"].as_i64().map(|n| n.to_string())).as_deref()),
        "is-instance-running" => { let id = s(&arg(a, 0)); json!(b.running.list.lock().iter().any(|(i, _)| *i == id)) }
        "check-file-exists" => {
            let (id, client, url) = (s(&arg(a, 0)), arg(a, 1).as_bool().unwrap_or(true), s(&arg(a, 2)));
            let base = if client { profiles::get(p, &id).map(|x| profiles::root_of(p, &x)).unwrap_or_else(|| p.clients().join(&id)) } else { p.data.join("server").join(&id) };
            let raw = url.rsplit('/').next().unwrap_or("");
            let name = url::form_urlencoded::parse(format!("x={raw}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or(raw.into());
            fn find(dir: &std::path::Path, n: &str) -> bool {
                std::fs::read_dir(dir).into_iter().flatten().flatten().any(|e| if e.path().is_dir() { find(&e.path(), n) } else { e.file_name().to_string_lossy() == n })
            }
            json!(["mods", "resourcepacks", "saves", "shaderpacks", "plugins", "datapacks", "world/datapacks"].iter().any(|sub| find(&base.join(sub), &name)))
        }
        _ => return Ok(None),
    }))
}

/// A world (a folder with level.dat, or a .zip of one) into the instance's saves.
pub fn import_world(root: &std::path::Path, src: &std::path::Path) -> Value {
    fn level_dir(d: &std::path::Path, depth: u32) -> Option<std::path::PathBuf> {
        if d.join("level.dat").exists() { return Some(d.to_path_buf()); }
        if depth > 2 { return None; }
        std::fs::read_dir(d).ok()?.flatten().filter(|e| e.path().is_dir()).find_map(|e| level_dir(&e.path(), depth + 1))
    }
    let saves = root.join("saves");
    let _ = std::fs::create_dir_all(&saves);
    let mut tmp = None;
    let r = (|| -> Result<Value> {
        let dir = if src.is_dir() { level_dir(src, 0) } else if src.to_string_lossy().to_lowercase().ends_with(".zip") {
            let t = std::env::temp_dir().join(format!("world-import-{}", profiles::now_ms()));
            zip::ZipArchive::new(std::fs::File::open(src)?)?.extract(&t)?;
            tmp = Some(t.clone());
            level_dir(&t, 0)
        } else { return Ok(json!({ "success": false, "error": "Please select a world folder or a .zip" })) };
        let Some(dir) = dir else { return Ok(json!({ "success": false, "error": "No valid world (level.dat) found in the selection" })) };
        let base = dir.file_name().map(|f| f.to_string_lossy().into_owned()).filter(|b| !b.is_empty() && b != ".").unwrap_or("world".into());
        let mut dest = saves.join(&base);
        let mut n = 1;
        while dest.exists() { dest = saves.join(format!("{base}-{n}")); n += 1; }
        super::fsbrowse::copy_tree(&dir, &dest)?;
        Ok(json!({ "success": true, "name": dest.file_name().unwrap().to_string_lossy() }))
    })();
    if let Some(t) = tmp { let _ = std::fs::remove_dir_all(t); }
    r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
}

/// The tab a kind of content is listed in, and back.
pub fn tab_kind(tab: &str) -> String {
    match tab { "mods" => "mod", "resourcepacks" => "resourcepack", "shaderpacks" => "shader", "datapacks" => "datapack", t => t }.to_string()
}
