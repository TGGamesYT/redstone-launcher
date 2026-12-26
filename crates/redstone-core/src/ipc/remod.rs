//! Remod: an installed mod, plugin or pack opened into a workspace, its
//! manifest edited, its files browsed (remod-fs:*, the Files tab's backend
//! rooted at the workspace), and packed back on Save.

use super::{arg, s, Backend};
use crate::remod;
use anyhow::Result;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

pub struct Session { dir: PathBuf, archive: PathBuf, kind: String, id: String, tab: String, filename: String, dirs: Vec<String> }

#[derive(Default)]
pub struct State { sessions: Mutex<HashMap<String, Arc<Session>>> }

fn files(sess: &Session) -> PathBuf { sess.dir.join("files") }
fn format_of(sess: &Session) -> Option<&'static remod::Format> { remod::detect(&files(sess)) }

/// Where an installed file is, refusing a name that reaches out of its folder.
fn content_path(b: &Backend, kind: &str, id: &str, tab: &str, filename: &str) -> Option<PathBuf> {
    if filename.is_empty() || filename.contains(['/', '\\']) || filename == "." || filename == ".." { return None; }
    let tab = if tab.is_empty() { "mods" } else { tab };
    Some(super::local_files::content_dir(b, if kind == "server" { "server" } else { "instance" }, id, tab).join(filename))
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    // The Files tab's channels, rooted at the workspace.
    if matches!(ch, "remod-fs:list" | "remod-fs:read" | "remod-fs:write" | "remod-fs:delete" | "remod-fs:mkdir" | "remod-fs:newfile" | "remod-fs:copy" | "remod-fs:read-nbt" | "remod-fs:write-nbt") {
        let op = &ch["remod-fs:".len()..];
        let root = b.remod.sessions.lock().get(&s(&o["id"])).map(|x| files(x)).unwrap_or_else(|| b.paths.data.join("remod/__none__"));
        return Ok(super::fsbrowse::dispatch(&root, op, &o));
    }
    let get = || b.remod.sessions.lock().get(&s(&o["ticket"])).cloned();
    Ok(Some(match ch {
        "remod:open" => {
            let (kind, id, tab, filename) = (s(&o["type"]), s(&o["id"]), s(&o["tab"]), s(&o["filename"]));
            let Some(archive) = content_path(b, &kind, &id, &tab, &filename).filter(|p| p.exists()) else { return Ok(Some(json!({ "error": "That file is no longer there" }))) };
            let ticket = uuid::Uuid::new_v4().to_string();
            let dir = b.paths.data.join("remod").join(&ticket);
            let (a2, f2) = (archive.clone(), dir.join("files"));
            let dirs = match tokio::task::spawn_blocking(move || remod::unpack(&a2, &f2)).await? { Ok(d) => d, Err(e) => return Ok(Some(json!({ "error": e.to_string() }))) };
            let sess = Arc::new(Session { dir, archive, kind, id, tab, filename: filename.clone(), dirs });
            let f = format_of(&sess);
            let info = remod::read_fields(&files(&sess), f);
            let icon = remod::read_icon(&files(&sess), f);
            let out = json!({ "ticket": ticket, "filename": filename, "kind": f.map(|x| x.kind).unwrap_or("file"), "format": f.map(|x| x.id), "manifest": f.map(|x| x.file),
                "fields": info["fields"], "supports": info["supports"], "requires": remod::read_requirements(&files(&sess), f),
                "icon": icon.as_ref().map(|i| i.1.clone()), "iconPath": icon.map(|i| i.0) });
            b.remod.sessions.lock().insert(ticket, sess);
            out
        }
        "remod:set-icon" => {
            use base64::Engine;
            let Some(sess) = get() else { return Ok(Some(json!({ "error": "That edit is no longer open" }))) };
            let raw = regex::Regex::new(r"^data:image/[\w+.-]+;base64,").unwrap().replace(o["dataUrl"].as_str().unwrap_or(""), "").into_owned();
            if raw.is_empty() { return Ok(Some(json!({ "error": "No picture" }))); }
            let bytes = match base64::engine::general_purpose::STANDARD.decode(raw.trim()) { Ok(x) => x, Err(e) => return Ok(Some(json!({ "error": e.to_string() }))) };
            // Whatever the picker hands over lands as the PNG every manifest expects.
            let png = match image::load_from_memory(&bytes) {
                Ok(img) => { let mut c = std::io::Cursor::new(Vec::new()); img.write_to(&mut c, image::ImageFormat::Png)?; c.into_inner() }
                Err(e) => return Ok(Some(json!({ "error": format!("That picture could not be read: {e}") }))),
            };
            let r = remod::write_icon(&files(&sess), format_of(&sess), &png);
            if !r["error"].is_null() { return Ok(Some(r)); }
            json!({ "success": true, "path": r["path"], "icon": remod::read_icon(&files(&sess), format_of(&sess)).map(|i| i.1) })
        }
        "remod:save" => {
            let Some(sess) = get() else { return Ok(Some(json!({ "error": "That edit is no longer open" }))) };
            let fdir = files(&sess);
            let mut notes = json!([]);
            if let Some(f) = o["fields"].as_object().filter(|m| !m.is_empty()) {
                let r = remod::write_fields(&fdir, format_of(&sess), f);
                if !r["error"].is_null() { return Ok(Some(r)); }
            }
            if o["requires"].is_object() {
                let r = remod::write_requirements(&fdir, format_of(&sess), &o["requires"]);
                if !r["error"].is_null() { return Ok(Some(r)); }
                notes = r["notes"].clone();
            }
            let was_off = sess.filename.to_lowercase().ends_with(".disabled");
            let want = o["filename"].as_str().filter(|x| !x.is_empty()).unwrap_or(&sess.filename);
            let want = regex::Regex::new(r"(?i)\.disabled$").unwrap().replace(want, "").trim().to_string();
            let Some(dest) = content_path(b, &sess.kind, &sess.id, &sess.tab, &format!("{want}{}", if was_off { ".disabled" } else { "" })).filter(|_| !want.is_empty()) else { return Ok(Some(json!({ "error": "That is not a file name" }))) };
            if dest != sess.archive && dest.exists() { return Ok(Some(json!({ "error": "There is already a file called that" }))); }
            let (d2, a2, dirs) = (fdir.clone(), sess.archive.clone(), sess.dirs.clone());
            if let Err(e) = tokio::task::spawn_blocking(move || remod::repack(&d2, &a2, &dirs)).await? { return Ok(Some(json!({ "error": e.to_string() }))); }
            let mut final_name = sess.filename.clone();
            if dest != sess.archive {
                std::fs::rename(&sess.archive, &dest)?;
                final_name = dest.file_name().unwrap().to_string_lossy().into_owned();
                // options.txt names an enabled pack by file: the rename follows into it.
                if sess.kind != "server" && sess.tab == "resourcepacks" {
                    if let Some(p) = crate::profiles::get(&b.paths, &sess.id) {
                        let root = crate::profiles::root_of(&b.paths, &p);
                        let (was, now) = (format!("file/{}", sess.filename), format!("file/{final_name}"));
                        let packs = crate::content::enabled_packs(&root);
                        if packs.contains(&was) { let _ = crate::content::set_enabled_packs(&root, &packs.into_iter().map(|x| if x == was { now.clone() } else { x }).collect::<Vec<_>>()); }
                    }
                }
            }
            let _ = std::fs::remove_dir_all(&sess.dir);
            b.remod.sessions.lock().remove(&s(&o["ticket"]));
            json!({ "success": true, "filename": final_name, "notes": notes })
        }
        "remod:cancel" => {
            if let Some(sess) = b.remod.sessions.lock().remove(&s(&o["ticket"])) { let _ = std::fs::remove_dir_all(&sess.dir); }
            json!({ "success": true })
        }
        "remod:open-folder" => {
            let Some(sess) = get() else { return Ok(Some(json!({ "error": "That edit is no longer open" }))) };
            if let Some(p) = super::fsbrowse::safe_path(&files(&sess), &s(&o["sub"])) { b.ui.open_path(&p); }
            json!({ "success": true })
        }
        _ => return Ok(None),
    }))
}

/// Workspaces left by a launcher that closed mid-edit.
pub fn startup(b: &Backend) { let _ = std::fs::remove_dir_all(b.paths.data.join("remod")); }
