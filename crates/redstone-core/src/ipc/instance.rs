//! The instance page's channels.

use super::{arg, s, Backend};
use crate::{content, profiles, servers_dat};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::sync::Arc;

/// `ipcRenderer.send` channels of the instance page.
pub fn send(b: &Arc<Backend>, ch: &str, a: &[Value]) -> bool {
    let p = &b.paths;
    let o = arg(a, 0);
    let root_of = |id: &str| profiles::get(p, id).map(|x| profiles::root_of(p, &x)).unwrap_or_else(|| p.clients().join(id));
    let open = |dir: std::path::PathBuf| { let _ = std::fs::create_dir_all(&dir); b.ui.open_path(&dir); };
    // A phone cannot show the app's own folders in another app: the page's
    // Files tab is the folder there.
    let files_tab = |client: bool, id: &str| b.show_in_shell(&if client { format!("instances.html?i={}&tab=files", urlencoding::encode(id)) } else { format!("server.html?srv={}&tab=files", urlencoding::encode(id)) });
    match ch {
        "open-folder" if b.mobile => files_tab(o["isClient"].as_bool().unwrap_or(false), &s(&o["id"])),
        "open-instance-folder" if b.mobile => files_tab(true, &s(&o["profileId"])),
        "open-folder" => {
            let sub = s(&o["sub"]);
            let base = if o["isClient"].as_bool().unwrap_or(false) { root_of(&s(&o["id"])) } else { b.server_root(&s(&o["id"])) };
            if let Some(d) = super::fsbrowse::safe_path(&base, &sub) { open(d); }
        }
        "open-instance-folder" => { if let Some(d) = super::fsbrowse::safe_path(&root_of(&s(&o["profileId"])), &s(&o["sub"])) { open(d); } }
        "open-folder-path" => {
            let p = std::path::PathBuf::from(s(&o["pather"]));
            let is_png = p.extension().map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false);
            let target = if (p.is_file() && !is_png) || (!p.exists() && p.extension().is_some() && !is_png) { p.parent().map(|x| x.to_path_buf()).unwrap_or(p) } else { p };
            if !target.exists() { let _ = std::fs::create_dir_all(&target); }
            b.ui.open_path(&target);
        }
        _ => return false,
    }
    true
}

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
        // ── the list's order ──
        "sort-instances" => {
            if let Some(m) = o["mode"].as_str() { profiles::set_sort(p, m, o.get("order")); }
            json!(profiles::sorted(p).await)
        }
        "get-sort-mode" => json!(profiles::sort_settings(p).0),

        // ── folders and what is in them ──
        "check-instance-tab" => {
            let tab = s(&o["tab"]);
            let dir = profiles::root_of(p, &prof()?).join(&tab);
            json!(dir.is_dir() && (tab == "servers" || std::fs::read_dir(&dir).map(|mut r| r.next().is_some()).unwrap_or(false)))
        }
        "get-instance-tab-files" => {
            let dir = profiles::root_of(p, &prof()?).join(s(&o["tab"]));
            json!(std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).filter(|n| n.to_lowercase() != "mods.json").collect::<Vec<_>>())
        }
        "instance:features" => match prof() { Ok(x) => content::features(&profiles::root_of(p, &x)), Err(_) => json!({ "shaderMod": null, "schematicMod": null, "shaderpacks": false, "schematics": false }) },
        "instance:installHelperMod" => match prof() {
            Ok(x) => content::install_helper(&profiles::root_of(p, &x), &s(&o["kind"]), x["loader"].as_str().unwrap_or("vanilla"), x["version"].as_str().unwrap_or("")).await,
            Err(_) => json!({ "success": false, "error": "No such instance" }),
        },

        // ── what it is, at a glance ──
        "instance:summary" => match prof() { Ok(x) => summary(b, &x), Err(_) => json!({ "success": false, "error": "No such instance" }) },
        "instance:fingerprint" => {
            use sha1::Digest;
            let root = profiles::get(p, &s(&o["profileId"])).map(|x| profiles::root_of(p, &x)).unwrap_or_default();
            let mut parts = vec![];
            for sub in ["mods", "resourcepacks", "shaderpacks", "saves", "datapacks", "screenshots"] {
                let Ok(rd) = std::fs::read_dir(root.join(sub)) else { parts.push(format!("{sub}:-")); continue };
                let mut names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                names.sort();
                for n in names {
                    match std::fs::metadata(root.join(sub).join(&n)) {
                        Ok(m) => parts.push(format!("{sub}/{n}:{}:{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0))),
                        Err(_) => parts.push(format!("{sub}/{n}:?")),
                    }
                }
            }
            for f in ["servers.dat", "options.txt"] {
                match std::fs::metadata(root.join(f)) {
                    Ok(m) => parts.push(format!("{f}:{}:{}", m.len(), m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0))),
                    Err(_) => parts.push(format!("{f}:-")),
                }
            }
            json!(hex::encode(sha1::Sha1::digest(parts.join("\n").as_bytes())))
        }
        "profile:renamedFor" => {
            let mut after = o["after"].clone();
            if !after.is_object() { after = json!({}); }
            after["name"] = o["name"].clone();
            json!(crate::migrate::renamed_for_change(&o["before"], &after))
        }

        // ── moving it to another version ──
        "change-instance-version" => change_version(b, &s(&o["profileId"]), &s(&o["newVersion"]), true).await,
        "scan-instance-toupdate" => match prof() {
            Ok(x) => json!({ "success": true, "report": crate::migrate::scan_toupdate(&profiles::root_of(p, &x), x["version"].as_str().unwrap_or(""), x["loader"].as_str().unwrap_or("vanilla")).await }),
            Err(_) => json!({ "success": false, "error": "Instance not found" }),
        },
        "mods:fixIssue" => {
            let id = s(&o["profileId"]);
            let r = if s(&o["action"]) == "auto" { crate::migrate::auto_fix(p, &id, &o["issue"]).await }
                else { crate::migrate::fix(p, &id, &o["issue"], &s(&o["action"]), o["target"].as_str().unwrap_or("mod")).await };
            b.emit.emit("mods-changed", json!({ "type": "instance", "id": o["profileId"] }));
            r
        }
        "instance:copyFrom" => copy_from(b, &s(&o["fromId"]), &s(&o["toId"]), &o["keep"]),

        // ── exporting ──
        "export:parts" => crate::export::parts(),
        "export:defaultDir" => json!(dirs::download_dir().or_else(dirs::home_dir)),
        "export:pickDir" => json!(b.ui.pick("Where should the export be saved?", &[], false, true).into_iter().next()),
        "export-instance" => {
            let r = async {
                let pr = prof()?;
                let include: Vec<String> = o["include"].as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
                let out = o["destDir"].as_str().filter(|d| !d.trim().is_empty()).map(std::path::PathBuf::from)
                    .or_else(dirs::download_dir).or_else(dirs::home_dir).unwrap_or_default();
                let emit = b.emit.clone();
                crate::export::export(&pr, &profiles::root_of(p, &pr), o["format"].as_str().unwrap_or("modrinth"), &include, &out,
                    |label, done, total| emit.emit("export-progress", json!({ "label": label, "done": done, "total": total }))).await
            }.await;
            r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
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

/// How big a folder is, giving up past a number of files.
pub fn folder_bytes(dir: &std::path::Path, limit: usize) -> (u64, bool) {
    let (mut total, mut seen) = (0u64, 0usize);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            match e.file_type() { Ok(t) if t.is_dir() => stack.push(e.path()), Ok(t) if t.is_file() => total += e.metadata().map(|m| m.len()).unwrap_or(0), _ => {} }
            seen += 1;
            if seen > limit { return (total, true); }
        }
    }
    (total, false)
}

fn summary(b: &Backend, x: &Value) -> Value {
    let p = &b.paths;
    let root = profiles::root_of(p, x);
    let ls = |d: &str| -> Vec<std::fs::DirEntry> { std::fs::read_dir(root.join(d)).map(|r| r.flatten().collect()).unwrap_or_default() };
    let name = |e: &std::fs::DirEntry| e.file_name().to_string_lossy().to_lowercase();
    let cnt = |d: &str, f: &dyn Fn(&std::fs::DirEntry) -> bool| ls(d).iter().filter(|e| f(e)).count();
    let isdir = |e: &std::fs::DirEntry| e.path().is_dir();
    let content = json!({
        "mods": cnt("mods", &|e| name(e).ends_with(".jar") && !isdir(e)),
        "modsOff": cnt("mods", &|e| name(e).ends_with(".jar.disabled")),
        "waiting": cnt("mods", &|e| name(e).ends_with(".toupdate")) + cnt("resourcepacks", &|e| name(e).ends_with(".toupdate")),
        "resourcepacks": cnt("resourcepacks", &|e| isdir(e) || name(e).ends_with(".zip")),
        "shaderpacks": cnt("shaderpacks", &|e| isdir(e) || name(e).ends_with(".zip")),
        "worlds": cnt("saves", &|e| isdir(e)),
        "screenshots": cnt("screenshots", &|e| { let n = name(e); n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg") }),
        "schematics": cnt("schematics", &|e| !isdir(e)),
    });
    let mut parts = serde_json::Map::new();
    for d in ["mods", "saves", "resourcepacks", "shaderpacks", "screenshots", "config", "logs"] { parts.insert(d.into(), json!(folder_bytes(&root.join(d), 200_000).0)); }
    let (size, partial) = folder_bytes(&root, 200_000);
    let mut worlds: Vec<Value> = ls("saves").into_iter().filter(|e| isdir(e)).map(|e| {
        let folder = e.file_name().to_string_lossy().into_owned();
        let (mut wname, last, mut mode);
        wname = folder.clone(); mode = Value::Null;
        match std::fs::read(e.path().join("level.dat")).map_err(anyhow::Error::from).and_then(|bb| crate::nbt::parse(&bb)) {
            Ok((v, _, _)) => { let d = crate::nbt::simplify(&v)["Data"].clone(); if let Some(n) = d["LevelName"].as_str() { wname = n.into(); } last = d["LastPlayed"].clone(); mode = d["GameType"].clone(); }
            Err(_) => { last = json!(e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)); }
        }
        let ic = e.path().join("icon.png");
        json!({ "folder": folder, "name": wname, "last": last, "mode": mode, "icon": if ic.exists() { json!(crate::paths::file_url(&ic)) } else { Value::Null } })
    }).collect();
    worlds.sort_by(|a, b| b["last"].as_i64().cmp(&a["last"].as_i64()));
    worlds.truncate(3);
    let mtime = |e: &std::fs::DirEntry| e.metadata().ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
    let shot = ls("screenshots").into_iter().filter(|e| { let n = name(e); n.ends_with(".png") || n.ends_with(".jpg") || n.ends_with(".jpeg") }).max_by_key(|e| mtime(e))
        .map(|e| json!({ "url": crate::paths::file_url(&e.path()), "at": mtime(&e) }));
    let play = crate::runs::playtime(p, Some(&profiles::id_of(x)));
    json!({ "success": true, "content": content, "size": size, "sizePartial": partial, "parts": parts, "worlds": worlds, "latestShot": shot,
        "play": { "total": play["total"], "sessions": play["sessions"], "last": if play["last"].is_null() { x["lastUsed"].clone() } else { play["last"].clone() } },
        "setup": { "loader": x["loader"].as_str().unwrap_or("vanilla"), "loaderVersion": x["loaderVersion"].as_str().filter(|v| !v.is_empty()), "version": x["version"],
            "ramMin": x["ramMin"], "ramMax": x["ramMax"], "launchArgs": x["launchArgs"].as_str().unwrap_or(""), "javaPath": x["javaPath"],
            "modpack": if x["modpackName"].is_null() { x["project"]["name"].clone() } else { x["modpackName"].clone() },
            "keepUpdated": !x["packProject"].is_null() || x["keepProjectUpdated"].as_bool().unwrap_or(false),
            "agents": x["agents"].as_array().map(|a| a.len()).unwrap_or(0), "unsup": x["unsup"].as_bool().unwrap_or(false), "copiedFrom": x["copiedFrom"] } })
}

/// A version change: saved (with the rename rule), then the mods moved, in
/// the background when asked, as the pill and the page watch.
pub async fn change_version(b: &Arc<Backend>, id: &str, version: &str, background: bool) -> Value {
    let p = &b.paths;
    if version.is_empty() { return json!({ "success": false, "error": "No version given" }); }
    let mut list = profiles::load(p);
    let Some(x) = list.iter_mut().find(|x| profiles::id_of(x) == id) else { return json!({ "success": false, "error": "Instance not found" }) };
    if x["version"] == version { return json!({ "success": true, "report": null, "unchanged": true }); }
    let mut stopped = false;
    if x["autoUpdateVersion"].as_bool().or(x["alwaysUpdate"].as_bool()).unwrap_or(false) {
        let m = crate::versions::manifest().await.ok();
        let cur_type = m.as_ref().and_then(|m| m["versions"].as_array().and_then(|a| a.iter().find(|v| v["id"] == x["version"])).map(|v| v["type"].clone()));
        let tracked = m.as_ref().map(|m| if cur_type.as_ref().map(|t| t == "release").unwrap_or(false) { m["latest"]["release"].clone() } else { m["latest"]["snapshot"].clone() });
        if tracked.as_ref().and_then(|t| t.as_str()) != Some(version) {
            x["autoUpdateVersion"] = json!(false);
            if x.get("alwaysUpdate").is_some() { x["alwaysUpdate"] = json!(false); }
            stopped = true;
        }
    }
    let before = x.clone();
    x["version"] = json!(version);
    x["name"] = json!(crate::migrate::renamed_for_change(&before, x));
    let (loader, root) = (x["loader"].as_str().unwrap_or("vanilla").to_string(), profiles::root_of(p, x));
    if let Err(e) = profiles::save(p, &list) { return json!({ "success": false, "error": e.to_string() }); }
    b.profiles_updated();
    let job = migrate_job(b.clone(), id.to_string(), version.to_string(), loader, root);
    if background { tokio::spawn(job); return json!({ "success": true, "migrating": true, "stoppedTracking": stopped }); }
    let report = job.await;
    b.profiles_updated();
    json!({ "success": true, "report": report, "stoppedTracking": stopped })
}

fn migrate_job(b: Arc<Backend>, id: String, version: String, loader: String, root: std::path::PathBuf) -> impl std::future::Future<Output = Value> + Send {
    async move {
        let tell = |m: Value| {
            let mut x = json!({ "profileId": id, "version": version });
            for (k, v) in m.as_object().into_iter().flatten() { x[k] = v.clone(); }
            b.emit.emit("instance-migrate", x.clone());
            b.activities.note_migrate(&x, &b.emit);
        };
        tell(json!({ "start": true }));
        let report = crate::migrate::migrate(&root, &version, &loader, &tell).await;
        tell(json!({ "done": true, "report": report }));
        b.emit.emit("mods-changed", json!({ "type": "instance", "id": id }));
        report
    }
}

/// A new instance filled from another: its files (less the content left
/// out on the copy page), its settings, and its mods moved if the version
/// or loader differs.
fn copy_from(b: &Arc<Backend>, from_id: &str, to_id: &str, keep: &Value) -> Value {
    let p = &b.paths;
    let (Some(src), Some(dst)) = (profiles::get(p, from_id), profiles::get(p, to_id)) else { return json!({ "success": false, "error": "No such instance" }) };
    let (from, to) = (profiles::root_of(p, &src), profiles::root_of(p, &dst));
    if !from.exists() { return json!({ "success": false, "error": "The original instance's folder is gone" }); }
    let kept: std::collections::HashSet<String> = keep.as_array().into_iter().flatten().filter_map(|k| k.as_str().map(|s| s.replace('\\', "/"))).collect();
    const LISTED: [&str; 3] = ["mods", "resourcepacks", "shaderpacks"];
    const SKIP: [&str; 8] = ["logs", "crash-reports", "versions", "libraries", "natives", ".fabric", "webcache", "webcache2"];
    fn copy_dir(a: &std::path::Path, b: &std::path::Path, rel: &str, kept: &std::collections::HashSet<String>) {
        let _ = std::fs::create_dir_all(b);
        for e in std::fs::read_dir(a).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            let top = r.split('/').next().unwrap_or("").to_lowercase();
            if rel.is_empty() && SKIP.contains(&top.as_str()) { continue; }
            let (sa, sb) = (e.path(), b.join(&n));
            if sa.is_dir() { copy_dir(&sa, &sb, &r, kept); }
            else if sa.is_file() {
                if LISTED.contains(&top.as_str()) && r.split('/').count() == 2 && !kept.contains(&r) { continue; }
                let _ = std::fs::copy(&sa, &sb);
            }
        }
    }
    copy_dir(&from, &to, "", &kept);
    let mut list = profiles::load(p);
    if let Some(d) = list.iter_mut().find(|x| profiles::id_of(x) == to_id) {
        for k in ["ramMin", "ramMax", "launchArgs", "agents", "unsup", "modpackIcon", "modpackName"] { if !src[k].is_null() && d[k].is_null() { d[k] = src[k].clone(); } }
        if src["loader"] == d["loader"] && src["version"] == d["version"] && src["loaderVersion"].as_str().map(|v| !v.is_empty()).unwrap_or(false) && d["loaderVersion"].as_str().map(|v| v.is_empty()).unwrap_or(true) {
            d["loaderVersion"] = src["loaderVersion"].clone();
        }
        d["copiedFrom"] = src["id"].clone();
    }
    let _ = profiles::save(p, &list);
    b.profiles_updated();
    let moved = src["version"] != dst["version"] || src["loader"].as_str().unwrap_or("vanilla") != dst["loader"].as_str().unwrap_or("vanilla");
    if moved {
        tokio::spawn(migrate_job(b.clone(), to_id.into(), dst["version"].as_str().unwrap_or("").into(), dst["loader"].as_str().unwrap_or("vanilla").into(), to));
    } else { b.emit.emit("mods-changed", json!({ "type": "instance", "id": to_id })); }
    json!({ "success": true, "migrating": moved })
}
