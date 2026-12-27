//! Themes: the saved list, which one is in use, saving, applying, exporting
//! and importing. An exported theme is signed by the relay with the author
//! it verified (ipc/relay.rs), and an import is checked against the relay's
//! key, asked once and then pinned.

use super::{arg, s, Backend};
use crate::themes;
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

pub fn background_stack_key(bg: &Value) -> String {
    let has = |im: &Value| im["file"].is_string() || im["url"].is_string();
    let list: Vec<Value> = if bg["images"].as_array().map(|a| a.iter().any(has)).unwrap_or(false) { bg["images"].as_array().unwrap().clone() } else { vec![bg["image"].clone()] };
    list.iter().filter(|i| has(i)).map(|im| format!("{}@{}", im["file"].as_str().or(im["url"].as_str()).unwrap_or(""), im["fit"].as_str().unwrap_or("cover"))).collect::<Vec<_>>().join("|")
}

/// The app's icon record. Drawing it (and setting the window's icon) comes
/// with the icon editor; the record is what a theme carries.
pub fn set_app_icon(b: &Backend, icon: &Value) {
    let was = b.store.get("appIcon").unwrap_or(json!({}));
    let mut next = json!({ "mergeBlock": was["mergeBlock"] == true });
    let src = if icon.is_object() { icon.clone() } else { json!({ "kind": "theme" }) };
    for (k, v) in src.as_object().into_iter().flatten() { next[k] = v.clone(); }
    let _ = b.store.set("appIcon", next);
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let data = &b.paths.data;
    Ok(Some(match ch {
        "theme:list" => json!({ "success": true, "themes": themes::load(data) }),
        "theme:active" => json!({ "active": b.store.get("activeTheme").unwrap_or(Value::Null) }),
        "theme:setActive" => {
            match o["active"].as_str().filter(|x| !x.is_empty()) { Some(x) => b.store.set("activeTheme", json!(x))?, None => b.store.delete("activeTheme")? }
            json!({ "success": true })
        }
        "theme:save" => {
            let mut list = themes::load(data);
            let over = o["id"].as_str().and_then(|id| list.iter().position(|t| t["id"] == id));
            let name: String = s(&o["name"]).trim().chars().take(60).collect::<String>();
            let name = if name.is_empty() { over.map(|i| s(&list[i]["name"])).unwrap_or_default().trim().chars().take(60).collect() } else { name };
            if name.is_empty() { return Ok(Some(json!({ "success": false, "error": "Give the theme a name" }))); }
            let inc = themes::include_with_defaults(&o["include"]);
            let settings = b.settings();
            let theme = themes::current(&settings, &inc);
            let (mut wallpapers, mut note) = (Value::Null, Value::Null);
            if inc["wallpaper"] == true {
                match themes::current_wallpapers(&settings) {
                    Err(mb) => note = json!(format!("The background pictures come to {mb} MB, which is too much to keep in a theme.")),
                    Ok(Some(w)) => wallpapers = json!(w),
                    Ok(None) => note = json!("There is no background picture to include."),
                }
            }
            let icon = if o["icon"].is_null() { b.store.get("appIcon").unwrap_or(Value::Null) } else { o["icon"].clone() };
            let mut entry = json!({ "id": uuid::Uuid::new_v4().to_string(), "name": name, "at": crate::profiles::now_ms(), "theme": theme, "icon": icon,
                "include": inc, "wallpapers": wallpapers, "wallpaper": wallpapers.get(0).cloned().unwrap_or(Value::Null) });
            let at = over.or_else(|| list.iter().position(|t| s(&t["name"]).to_lowercase() == name.to_lowercase()));
            match at { Some(i) => { entry["id"] = list[i]["id"].clone(); list[i] = entry.clone(); } None => list.push(entry.clone()) }
            if !themes::save(data, &list) { return Ok(Some(json!({ "success": false, "error": "The theme could not be saved" }))); }
            b.store.set("activeTheme", json!(format!("saved:{}", s(&entry["id"]))))?;
            json!({ "success": true, "themes": list, "theme": entry, "note": note })
        }
        "theme:delete" => {
            let list: Vec<Value> = themes::load(data).into_iter().filter(|t| t["id"] != o["id"]).collect();
            themes::save(data, &list);
            json!({ "success": true, "themes": list })
        }
        "theme:apply" => {
            let Some(t) = themes::load(data).into_iter().find(|x| x["id"] == o["id"]) else { return Ok(Some(json!({ "success": false, "error": "That theme is gone" }))) };
            b.store.set("activeTheme", json!(format!("saved:{}", s(&t["id"]))))?;
            let mut applied = serde_json::Map::new();
            for k in themes::all_fields() { if let Some(v) = t["theme"].get(k) { applied.insert(k.into(), v.clone()); } }
            if let Some(bg) = applied.get("background").cloned() { applied.insert("background".into(), themes::with_carried(data, &bg, &t)); }
            // One write for the lot: each key on its own read and rewrote the
            // whole settings file.
            b.store.set_many(applied.iter().map(|(k, v)| (k.clone(), v.clone())))?;
            if applied.contains_key("background") { super::home::prune_backgrounds(b, &[]); }
            let mut want = json!({ "mergeBlock": false });
            let ti = if t["icon"].is_object() { t["icon"].clone() } else { json!({ "kind": "theme" }) };
            for (k, v) in ti.as_object().into_iter().flatten() { want[k] = v.clone(); }
            if want["backCrop"].is_object() || want["backCrop"] == true {
                let key = background_stack_key(&b.store.get("background").unwrap_or(json!({})));
                want["backCropOf"] = if key.is_empty() { Value::Null } else { json!(key) };
            }
            // The theme shows everywhere at once; its icon (window and
            // shortcuts too) is drawn just after, and only for the last of
            // several themes clicked through.
            b.emit.emit("settings-updated", b.settings());
            super::appicon::apply_soon(b, want);
            if let Some(l) = applied.get("homeLayout") {
                b.emit.emit("home-layout-changed", if l.is_null() { json!(super::home::default_layout()) } else { l.clone() });
            }
            json!({ "success": true, "theme": applied, "icon": t["icon"] })
        }
        "theme:export" => {
            let saved = o["id"].as_str().and_then(|id| themes::load(data).into_iter().find(|t| t["id"] == id));
            let inc = themes::include_with_defaults(&o["include"]);
            let settings = b.settings();
            let theme = saved.as_ref().map(|x| x["theme"].clone()).unwrap_or_else(|| themes::current(&settings, &inc));
            let icon = saved.as_ref().map(|x| x["icon"].clone()).unwrap_or(b.store.get("appIcon").unwrap_or(Value::Null));
            let wallpapers: Vec<Value> = match &saved {
                Some(x) => themes::read_wallpapers(x),
                None if inc["wallpaper"] == true => themes::current_wallpapers(&settings).ok().flatten().unwrap_or_default(),
                None => vec![],
            };
            let title: String = saved.as_ref().map(|x| s(&x["name"])).filter(|n| !n.is_empty()).unwrap_or_else(|| s(&o["name"])).trim().chars().take(60).collect();
            let title = if title.is_empty() { "My theme".to_string() } else { title };
            let mut file = json!({ "format": "redstone-theme", "version": 1, "name": title, "theme": theme, "icon": icon, "author": null,
                "wallpapers": wallpapers, "wallpaper": wallpapers.first() });
            // Signed by the relay, which takes the author from the account it
            // has verified with Mojang, never from the request.
            let signed = super::relay::theme_call(b, json!({ "op": "sign", "hash": themes::hash(&file["theme"]) })).await;
            let note = if signed["ok"] == true && signed["signature"].is_string() {
                file["author"] = json!({ "uuid": signed["author"]["uuid"], "name": signed["author"]["name"], "hash": signed["hash"],
                    "signature": signed["signature"], "algorithm": signed["algorithm"], "version": signed["version"] });
                if signed["publicKey"].is_string() && b.store.get("themeSigningKey").map(|v| v.is_null()).unwrap_or(true) { b.store.set("themeSigningKey", signed["publicKey"].clone())?; }
                Value::Null
            } else { json!(signed["error"].as_str().unwrap_or("It could not be signed, so it will not say who made it.")) };
            let safe: String = regex::Regex::new(r"[^\w .-]+").unwrap().replace_all(&title, "_").into_owned();
            let Some(dest) = b.ui.save_as("Export theme", &format!("{}.rstheme", if safe.is_empty() { "theme" } else { &safe }), &crate::ui::filters(&[("Redstone theme", &["rstheme", "json"])])) else { return Ok(Some(json!({ "canceled": true }))) };
            match std::fs::write(&dest, serde_json::to_string_pretty(&file)?).map_err(|e| e.to_string()).and_then(|_| b.ui.finish_save(&dest)) {
                Ok(()) => json!({ "success": true, "file": dest, "signed": !file["author"].is_null(), "note": note }),
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "theme:import" => {
            let Some(f) = b.ui.pick("Import a theme", &crate::ui::filters(&[("Redstone theme", &["rstheme", "json"])]), false, false).into_iter().next() else { return Ok(Some(json!({ "canceled": true }))) };
            let file: Value = match std::fs::read_to_string(&f).map_err(anyhow::Error::from).and_then(|t| Ok(serde_json::from_str(&t)?)) {
                Ok(v) => v, Err(e) => return Ok(Some(json!({ "success": false, "error": format!("That file could not be read: {e}") }))),
            };
            if file["format"] != "redstone-theme" || !file["theme"].is_object() { return Ok(Some(json!({ "success": false, "error": "That is not a Redstone theme file" }))); }
            let mut theme = serde_json::Map::new();
            for k in themes::all_fields() { if let Some(v) = file["theme"].get(k) { theme.insert(k.into(), v.clone()); } }
            // The relay's key, asked once and then pinned.
            let mut key = b.store.get("themeSigningKey").and_then(|v| v.as_str().map(String::from));
            if key.is_none() && !file["author"].is_null() {
                let r = super::relay::theme_call(b, json!({ "op": "key" })).await;
                if let Some(k) = r["publicKey"].as_str().filter(|_| r["ok"] == true) { b.store.set("themeSigningKey", json!(k))?; key = Some(k.to_string()); }
            }
            let (verified, reason) = themes::verify(&file, key.as_deref());
            let walls = themes::read_wallpapers(&file);
            let mut list = themes::load(data);
            let name: String = file["name"].as_str().unwrap_or("Imported theme").trim().chars().take(60).collect();
            let mut entry = json!({ "id": uuid::Uuid::new_v4().to_string(), "name": name, "at": crate::profiles::now_ms(), "theme": theme, "icon": file["icon"],
                "author": if verified { json!({ "uuid": file["author"]["uuid"], "name": file["author"]["name"] }) } else { Value::Null }, "imported": true,
                "wallpapers": walls, "wallpaper": walls.first(),
                "include": { "background": theme.contains_key("background"), "layout": theme.contains_key("homeLayout"), "wallpaper": !walls.is_empty() } });
            match list.iter().position(|t| s(&t["name"]).to_lowercase() == name.to_lowercase()) { Some(i) => { entry["id"] = list[i]["id"].clone(); list[i] = entry.clone(); } None => list.push(entry.clone()) }
            themes::save(data, &list);
            json!({ "success": true, "themes": list, "theme": entry, "author": entry["author"], "verified": verified, "reason": reason })
        }
        // The families installed on the computer (queryLocalFonts in Electron).
        "font:systemFamilies" => json!(tokio::task::spawn_blocking(|| crate::system_fonts::families().to_vec()).await.unwrap_or_default()),
        "font:pick" => {
            let Some(from) = b.ui.pick("A font for the launcher", &crate::ui::filters(&[("Fonts", &["ttf", "otf", "woff", "woff2"])]), false, false).into_iter().next() else { return Ok(Some(json!({ "success": false, "canceled": true }))) };
            let r: Result<Value> = (|| {
                let mut head = [0u8; 4];
                std::io::Read::read_exact(&mut std::fs::File::open(&from)?, &mut head)?;
                if !(matches!(&head, b"OTTO" | b"true" | b"wOFF" | b"wOF2") || head == [0, 1, 0, 0]) {
                    return Ok(json!({ "success": false, "error": "That is not a font file (TrueType, OpenType or WOFF)." }));
                }
                let dir = data.join("fonts");
                std::fs::create_dir_all(&dir)?;
                let name = from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let safe: String = name.chars().map(|c| if c.is_ascii_alphanumeric() || "._ -".contains(c) { c } else { '_' }).collect();
                let dest = dir.join(format!("{}-{safe}", radix36(crate::profiles::now_ms() as u64)));
                std::fs::copy(&from, &dest)?;
                // Only the newest one is kept.
                for e in std::fs::read_dir(&dir)?.flatten() { if e.path() != dest { let _ = std::fs::remove_file(e.path()); } }
                Ok(json!({ "success": true, "file": dest, "name": regex::Regex::new(r"(?i)\.(ttf|otf|woff2?)$").unwrap().replace(&name, "").into_owned() }))
            })();
            r.unwrap_or_else(|e| json!({ "success": false, "error": format!("Could not use that font: {e}") }))
        }
        // Minecraft's own font, as a font file out of a version's jar. Waits
        // on the Minecraft EULA.
        "font:fromGame" => {
            if b.store.get("eulaAcceptedAt").and_then(|v| v.as_i64()).unwrap_or(0) <= 0 { return Ok(Some(json!({ "success": false, "needsEula": true }))); }
            let r: Result<Value> = async {
                let v = match o["version"].as_str().filter(|x| !x.is_empty()) {
                    Some(v) => v.to_string(),
                    None => match b.heads.cached_defaults().map(|x| x.0).filter(|x| !x.is_empty()) {
                        Some(v) => v,
                        None => crate::http::get_json::<Value>("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await
                            .map_err(|_| anyhow::anyhow!("No Minecraft version is known yet -- connect to the internet once"))?["latest"]["release"].as_str().unwrap_or("").to_string(),
                    },
                };
                let jar = client_jar(b, &v).await.ok_or_else(|| anyhow::anyhow!("Minecraft {v}'s files could not be read"))?;
                let family = format!("Minecraft {v}");
                let (ttf, glyphs) = tokio::task::spawn_blocking(move || crate::game_font::build(&jar, &family)).await??;
                let dir = data.join("fonts");
                std::fs::create_dir_all(&dir)?;
                let safe: String = v.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' { c } else { '_' }).collect();
                let file = dir.join(format!("minecraft-{safe}.ttf"));
                std::fs::write(&file, ttf)?;
                Ok(json!({ "success": true, "file": file, "version": v, "glyphs": glyphs }))
            }.await;
            r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
        }
        _ => return Ok(None),
    }))
}

fn radix36(mut n: u64) -> String {
    let mut s = vec![];
    loop { s.push(std::char::from_digit((n % 36) as u32, 36).unwrap()); n /= 36; if n == 0 { break; } }
    s.iter().rev().collect()
}

/// A version's client jar: the one kept in cache/jars, an instance's copy, or
/// downloaded into the cache.
pub async fn client_jar(b: &Backend, v: &str) -> Option<std::path::PathBuf> {
    let cached = crate::heads::cached_jar_path(&b.paths.data, v);
    if cached.is_file() { return Some(cached); }
    for p in crate::profiles::load(&b.paths) {
        let j = crate::profiles::root_of(&b.paths, &p).join("versions").join(v).join(format!("{v}.jar"));
        if j.is_file() { return Some(j); }
    }
    let m: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await.ok()?;
    let url = m["versions"].as_array()?.iter().find(|x| x["id"] == v)?["url"].as_str()?.to_string();
    let vj: Value = crate::http::get_json(&url).await.ok()?;
    let jar = vj.pointer("/downloads/client")?;
    crate::http::download(&crate::http::Fetch { url: jar["url"].as_str()?.into(), dest: cached.clone(), sha1: jar["sha1"].as_str().map(String::from), size: jar["size"].as_u64() }).await.ok()?;
    Some(cached)
}
