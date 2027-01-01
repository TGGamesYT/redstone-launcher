//! Things of the desktop: shortcuts that open an instance or a server, and
//! shulkr.com's schematics in a window of their own, whose downloads go into
//! an instance's schematics folder rather than to a save dialog.
//!
//! The Electron launcher laid shulkr over the mod browser where the results
//! would be. A Tauri window holds one page unless an unstable feature is
//! turned on, so here it is a window beside the launcher; the page's
//! shulkr:bounds is not needed for one.

use super::{arg, s, Backend};
use crate::{content, profiles, shortcuts};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

const SHULKR_HOME: &str = "https://www.shulkr.com/en/schematics";

fn java_schematic(n: &str) -> bool { regex::Regex::new(r"(?i)\.(litematic|schem|schematic|nbt)$").unwrap().is_match(n) }
fn drafts(b: &Backend) -> PathBuf { b.paths.data.join("schematic-drafts") }
fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = Path::new(name);
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let stem = name[..name.len() - ext.len()].to_string();
    let mut dest = dir.join(name);
    let mut n = 1;
    while dest.exists() { dest = dir.join(format!("{stem}-{n}{ext}")); n += 1; }
    dest
}

/// A path a page sent, inside the instance's schematics folder or nothing.
fn schematic_path(root: &Path, rel: &str) -> Option<PathBuf> {
    let base = root.join("schematics");
    let mut out = base.clone();
    for c in Path::new(rel).components() {
        match c { std::path::Component::Normal(x) => out.push(x), std::path::Component::CurDir => {}, _ => return None }
    }
    (out != base).then_some(out)
}

fn list_schematics(root: &Path) -> Vec<Value> {
    fn walk(dir: &Path, rel: &str, depth: u32, out: &mut Vec<Value>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            if e.path().is_dir() { if depth < 6 { walk(&e.path(), &r, depth + 1, out); } continue; }
            if !java_schematic(&n) { continue; }
            let Ok(m) = e.metadata() else { continue };
            let mtime = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0);
            out.push(json!({ "name": n, "rel": r, "folder": rel, "size": m.len(), "mtime": mtime, "format": n.rsplit('.').next().unwrap_or("").to_lowercase() }));
        }
    }
    let mut out = vec![];
    walk(&root.join("schematics"), "", 0, &mut out);
    out.sort_by_key(|x| s(&x["rel"]));
    out
}

async fn icon_png(b: &Backend, icon: &str) -> Option<Vec<u8>> {
    use base64::Engine;
    if icon.is_empty() { return None; }
    if icon.starts_with("data:") { return base64::engine::general_purpose::STANDARD.decode(icon.split(',').nth(1)?.trim()).ok(); }
    if icon.starts_with("http://") || icon.starts_with("https://") {
        let r = crate::http::CLIENT.get(icon).send().await.ok()?;
        return if r.status().is_success() { r.bytes().await.ok().map(|b| b.to_vec()) } else { None };
    }
    // A file of ours (asset:// or a plain path), or one of the launcher's own
    // pictures (the default icon) by its path in the pages.
    let p = crate::paths::path_from_file_url(icon).unwrap_or_else(|| PathBuf::from(icon));
    if p.is_absolute() { return std::fs::read(p).ok(); }
    let _ = b;
    None
}

fn registry(b: &Backend) -> PathBuf { b.paths.data.join("shortcut-registry.json") }

/// Shortcuts whose icon follows a server in an instance's multiplayer list
/// get that icon again (at startup, as the Electron launcher did).
pub fn refresh_shortcut_icons(b: &Backend) {
    use base64::Engine;
    let Some(reg) = std::fs::read_to_string(registry(b)).ok().and_then(|t| serde_json::from_str::<Vec<Value>>(&t).ok()) else { return };
    let mut kept = vec![];
    for e in reg {
        let path = PathBuf::from(s(&e["path"]));
        if !path.exists() { continue; }
        let src = &e["iconSource"];
        if src["type"] == "instance-server" {
            if let Some(p) = profiles::get(&b.paths, &s(&src["profileId"])) {
                let list = crate::servers_dat::read(&crate::servers_dat::file_of(&b.paths, &p));
                if let Some(icon) = list.iter().find(|x| s(&x["ip"]).trim() == s(&src["ip"]).trim()).and_then(|x| x["icon"].as_str()) {
                    let raw = regex::Regex::new(r"^data:image/\w+;base64,").unwrap().replace(icon, "").into_owned();
                    if let Ok(png) = base64::engine::general_purpose::STANDARD.decode(raw.trim()) { shortcuts::rewrite_icon(Path::new(&s(&e["iconPath"])), &png); }
                }
            }
        }
        kept.push(e);
    }
    let _ = std::fs::write(registry(b), serde_json::to_string_pretty(&kept).unwrap_or_default());
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        // On a phone: pinned to the home screen, opening the same link.
        "create-shortcut" if b.mobile => {
            let png = icon_png(b, o["icon"].as_str().unwrap_or("")).await;
            let (kind, id, name) = (s(&o["kind"]), s(&o["id"]), s(&o["name"]));
            let link = shortcuts::deep_link(&kind, &id, &name, &o["action"]);
            match b.ui.pin_shortcut(&format!("{kind}:{id}"), if name.is_empty() { &id } else { &name }, &link, png.as_deref()) {
                Ok(()) => json!({ "success": true }),
                Err(e) => json!({ "success": false, "error": e }),
            }
        }
        "create-shortcut" => {
            let png = icon_png(b, o["icon"].as_str().unwrap_or("")).await;
            match shortcuts::create(&b.paths.data.join("shortcut-icons"), &s(&o["kind"]), &s(&o["id"]), &s(&o["name"]), &o["action"], png.as_deref()) {
                Ok((path, icon)) => {
                    if let (Some(icon), false) = (&icon, o["iconSource"].is_null()) {
                        let mut reg: Vec<Value> = std::fs::read_to_string(registry(b)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
                        reg.push(json!({ "path": path, "iconPath": icon, "kind": o["kind"], "iconSource": o["iconSource"] }));
                        let _ = std::fs::write(registry(b), serde_json::to_string_pretty(&reg)?);
                    }
                    json!({ "success": true, "path": path })
                }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "shulkr:show" => {
            let id = s(&o["profileId"]);
            let p = profiles::get(&b.paths, &id);
            // (instance id, folder, the schematic mod it has)
            let target: (String, PathBuf, Value) = match (&p, o["draft"].is_null()) {
                (Some(p), _) => { let root = profiles::root_of(&b.paths, p); (id.clone(), root.join("schematics"), content::features(&root)["schematicMod"].clone()) }
                (None, false) => ("draft".into(), drafts(b), Value::Null),
                (None, true) => return Ok(Some(json!({ "success": false, "error": "Pick an instance to install into first" }))),
            };
            let staged = target.0 == "draft";
            // A phone has one window: the site gets a screen of its own, and
            // what it downloaded is said when it is closed.
            if b.mobile {
                let (me, tid, dir, m) = (b.clone(), target.0.clone(), target.1.clone(), target.2.clone());
                tokio::task::spawn_blocking(move || {
                    let hosts = vec!["shulkr.com".to_string(), "cloudflare.com".to_string()];
                    let Some((saved, refused)) = me.ui.open_site(SHULKR_HOME, "Schematics from shulkr", &hosts, Some(&dir), Some(r"\.(litematic|schem|schematic|nbt)$")) else { return };
                    for f in refused {
                        me.emit.emit("schematics:downloaded", json!({ "profileId": tid, "ok": false, "error": format!("{f} is not a format Java Edition can load. Choose .litematic or .schem under \"Choose format\" on the Download button.") }));
                    }
                    for dest in saved {
                        let format = dest.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                        let reads = if m.is_null() { Value::Null } else { json!(if m["id"] == "schematica" { format == "schematic" } else { true }) };
                        me.emit.emit("schematics:downloaded", json!({ "profileId": tid, "ok": true, "file": dest.file_name().map(|f| f.to_string_lossy().into_owned()), "format": format,
                            "staged": if staged { json!(dest) } else { Value::Null }, "compatible": reads, "mod": m["name"], "error": Value::Null }));
                    }
                });
                return Ok(Some(json!({ "success": true, "canGoBack": false, "window": true })));
            }
            let (em, em2) = (b.emit.clone(), b.emit.clone());
            let (tid, tid2, dir, m2) = (target.0.clone(), target.0.clone(), target.1.clone(), target.2.clone());
            let downloads = crate::ui::Downloads {
                save: Arc::new(move |name: &str| {
                    if regex::Regex::new(r"(?i)\.mcstructure$").unwrap().is_match(name) {
                        em.emit("schematics:downloaded", json!({ "profileId": tid, "ok": false, "error": format!("{name} is the Bedrock format -- Java Edition cannot load it. Choose .litematic or .schem under \"Choose format\" on the Download button.") }));
                        return None;
                    }
                    if !java_schematic(name) { return None; }
                    let _ = std::fs::create_dir_all(&dir);
                    Some(free_name(&dir, Path::new(name).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or("schematic".into()).as_str()))
                }),
                done: Arc::new(move |dest: &Path, ok: bool| {
                    let format = dest.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let reads = if m2.is_null() { Value::Null } else { json!(if m2["id"] == "schematica" { format == "schematic" } else { true }) };
                    em2.emit("schematics:downloaded", json!({ "profileId": tid2, "ok": ok, "file": dest.file_name().map(|f| f.to_string_lossy().into_owned()), "format": format,
                        "staged": if staged { json!(dest) } else { Value::Null }, "compatible": reads, "mod": m2["name"], "error": if ok { Value::Null } else { json!("The download failed") } }));
                }),
            };
            let opened = b.ui.open_window(&crate::ui::Window {
                label: "shulkr".into(), url: SHULKR_HOME.into(), title: "Schematics from shulkr".into(), size: (1100.0, 800.0), min_size: (600.0, 400.0),
                ours: false, sticky: vec![], hosts: vec!["shulkr.com".into(), "cloudflare.com".into()], downloads: Some(downloads),
            });
            if opened { json!({ "success": true, "canGoBack": false, "window": true }) } else { json!({ "success": false, "error": "The schematics window could not be opened here" }) }
        }
        "schematics:adoptStaged" => {
            let src = PathBuf::from(s(&o["file"]));
            if src.parent().map(|p| p != drafts(b)).unwrap_or(true) || !java_schematic(&s(&o["file"])) { return Ok(Some(json!({ "success": false, "error": "Not a staged schematic" }))); }
            if !src.exists() { return Ok(Some(json!({ "success": false, "error": "It is no longer there" }))); }
            let Some(p) = profiles::get(&b.paths, &s(&o["profileId"])) else { return Ok(Some(json!({ "success": false, "error": "No such instance" }))) };
            let dir = profiles::root_of(&b.paths, &p).join("schematics");
            std::fs::create_dir_all(&dir)?;
            let dest = free_name(&dir, &src.file_name().unwrap().to_string_lossy());
            if std::fs::rename(&src, &dest).is_err() { std::fs::copy(&src, &dest)?; let _ = std::fs::remove_file(&src); }
            json!({ "success": true, "file": dest.file_name().map(|f| f.to_string_lossy().into_owned()) })
        }
        "schematics:list" => match profiles::get(&b.paths, &s(&o["profileId"])) {
            Some(p) => json!({ "success": true, "items": list_schematics(&profiles::root_of(&b.paths, &p)) }),
            None => json!({ "success": true, "items": [] }),
        },
        "schematics:delete" => {
            let p = profiles::get(&b.paths, &s(&o["profileId"])).and_then(|p| schematic_path(&profiles::root_of(&b.paths, &p), &s(&o["rel"])));
            match p.filter(|p| java_schematic(&p.to_string_lossy())) {
                None => json!({ "success": false, "error": "Not a schematic of this instance" }),
                Some(p) => match std::fs::remove_file(&p) {
                    Ok(()) => json!({ "success": true }),
                    Err(e) => json!({ "success": false, "error": e.to_string() }),
                },
            }
        }
        "schematics:reveal" => {
            if let Some(p) = profiles::get(&b.paths, &s(&o["profileId"])).and_then(|p| schematic_path(&profiles::root_of(&b.paths, &p), &s(&o["rel"]))).filter(|p| p.exists()) {
                b.ui.reveal_path(&p);
            }
            Value::Null
        }
        // A file or folder of an instance or a server -- a mod, a pack, a world,
        // a screenshot -- shown selected in the system's file manager. Only
        // something inside that instance's (or server's) own folder.
        // F12 / Ctrl+Shift+I, from any page: only with Launcher developer mode
        // and its DevTools option on.
        "devtools:toggle" => json!({ "ok": b.dev_on("launcherDev", "launcherDevtools") && b.ui.toggle_devtools() }),
        "content:reveal" => {
            let rel = s(&o["rel"]);
            let root = if o["owner"].as_str() == Some("server") {
                Some(b.server_root(&s(&o["id"])))
            } else {
                profiles::get(&b.paths, &s(&o["id"])).map(|p| profiles::root_of(&b.paths, &p))
            };
            match root.and_then(|r| crate::paths::inside(&r, &rel)).filter(|p| p.exists()) {
                Some(p) => json!({ "success": b.ui.reveal_path(&p) }),
                None => json!({ "success": false, "error": "That file is not there any more" }),
            }
        }
        _ => return Ok(None),
    }))
}

pub fn send(b: &Arc<Backend>, ch: &str, a: &[Value]) -> bool {
    match ch {
        "shulkr:bounds" => true,
        "shulkr:hide" => { b.ui.close_window("shulkr"); true }
        "shulkr:nav" => { b.ui.window_nav("shulkr", &s(&arg(a, 0)["action"]), SHULKR_HOME); true }
        _ => false,
    }
}
