//! Resource packs the launcher makes for an instance: the totem wearing a
//! skin, the game's GUI in the theme's colours, and a Vanilla Tweaks pack
//! built through their own API. A generated pack is remembered
//! (generated-packs.json) so the list can say so, and the ones that follow
//! the account or the theme are rebuilt before a launch.

use super::{arg, s, Backend};
use crate::pack_tools as pt;
use anyhow::Result;
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;

const TOTEM_PACK_FILE: &str = "redstone-totem.zip";
const VT_PACK_FILE: &str = "redstone-vanillatweaks.zip";
const GUI_PACK_FILE: &str = "redstone-gui-colour.zip";
const VT_BASE: &str = "https://vanillatweaks.net";

#[derive(Default)]
pub struct State { vt_categories: Mutex<HashMap<String, Value>>, vt_has: Mutex<HashMap<String, bool>> }

fn b64() -> base64::engine::GeneralPurpose { base64::engine::general_purpose::STANDARD }
fn data_url(png: &[u8]) -> String { format!("data:image/png;base64,{}", b64().encode(png)) }
fn store_file(b: &Backend) -> PathBuf { b.paths.data.join("generated-packs.json") }
fn load(b: &Backend) -> Map<String, Value> { std::fs::read_to_string(store_file(b)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn save(b: &Backend, m: &Map<String, Value>) { let _ = std::fs::write(store_file(b), pt::js_pretty(&Value::Object(m.clone()), 2)); }
fn note(b: &Backend, pid: &str, kind: &str, v: Value) {
    let mut m = load(b);
    let e = m.entry(pid.to_string()).or_insert_with(|| json!({}));
    if !e.is_object() { *e = json!({}); }
    e[kind] = v;
    save(b, &m);
}
fn eula(b: &Backend) -> bool { b.store.get("eulaAcceptedAt").and_then(|v| v.as_i64()).unwrap_or(0) > 0 }

fn packs_dir(b: &Backend, pid: &str) -> Option<PathBuf> {
    let p = crate::profiles::get(&b.paths, pid)?;
    Some(crate::profiles::root_of(&b.paths, &p).join("resourcepacks"))
}
fn instance_root(b: &Backend, pid: &str) -> PathBuf { crate::profiles::get(&b.paths, pid).map(|p| crate::profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.clients().join(pid)) }
fn switch_on(b: &Backend, pid: &str, file: &str) {
    let root = instance_root(b, pid);
    let mut packs = crate::content::enabled_packs(&root);
    let entry = format!("file/{file}");
    if !packs.contains(&entry) { packs.push(entry); let _ = crate::content::set_enabled_packs(&root, &packs); }
}

// ── The totem ───────────────────────────────────────────────────────────────
fn spec_of(o: &Value) -> Value {
    if o["skin"]["kind"] == "fixed" {
        let raw = s(&o["skin"]["base64"]);
        let stripped = regex::Regex::new(r"^data:image/[\w+.-]+;base64,").unwrap().replace(&raw, "").into_owned();
        json!({ "kind": "fixed", "base64": stripped })
    } else { json!({ "kind": "account" }) }
}
async fn skin_for_totem(b: &Arc<Backend>, spec: &Value) -> Option<Vec<u8>> {
    if spec["kind"] == "fixed" && spec["base64"].as_str().map(|x| !x.is_empty()).unwrap_or(false) { return b64().decode(s(&spec["base64"]).trim()).ok(); }
    let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let players = crate::accounts::load(&b.paths);
    let p = players.iter().find(|x| crate::accounts::same_id(&x["id"], &id)).or(players.first())?.clone();
    let ms = p["type"] == "microsoft";
    let uuid = p.pointer("/auth/uuid").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| s(&p["uuid"]));
    let name = p.pointer("/auth/name").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| s(&p["username"]));
    let o = json!({ "uuid": uuid, "name": name, "playerId": if ms { Value::Null } else { p["id"].clone() }, "offline": !ms });
    let skin = b.heads.skin(&o, &players).await;
    b64().decode(skin["base64"].as_str()?.trim()).ok()
}
async fn totem(b: &Arc<Backend>, spec: &Value) -> Option<Vec<u8>> {
    let skin = skin_for_totem(b, spec).await?;
    tokio::task::spawn_blocking(move || pt::totem_png(&skin)).await.ok().flatten()
}
async fn build_totem(b: &Arc<Backend>, pid: &str, spec: &Value) -> Value {
    let Some(png) = totem(b, spec).await else { return json!({ "success": false, "error": "No skin could be read for that account" }) };
    let Some(dir) = packs_dir(b, pid) else { return json!({ "success": false, "error": "That instance has nowhere to put it" }) };
    let files = vec![("pack.mcmeta".to_string(), pt::js_pretty(&pt::pack_mcmeta(pt::TOTEM_DESCRIPTION), 4).into_bytes()), ("pack.png".to_string(), png.clone()), (pt::TOTEM_TEXTURE_PATH.to_string(), png.clone())];
    let r = pt::zip(&files).and_then(|z| { std::fs::create_dir_all(&dir)?; std::fs::write(dir.join(TOTEM_PACK_FILE), z)?; Ok(()) });
    match r { Ok(()) => json!({ "success": true, "file": TOTEM_PACK_FILE, "png": data_url(&png) }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
}

// ── The GUI colour pack ─────────────────────────────────────────────────────
struct Theme { name: String, color: String, base: String, third: Option<String>, sig: String }
fn theme_for_gui(b: &Backend) -> Theme {
    let st = b.settings();
    let active = s(&st["activeTheme"]);
    let mut name: Option<String> = None;
    if let Some(id) = active.strip_prefix("saved:") {
        name = crate::themes::load(&b.paths.data).iter().find(|t| s(&t["id"]) == id).and_then(|t| t["name"].as_str().map(String::from));
    } else if let Some(k) = active.strip_prefix("builtin:") {
        let mut c = k.chars();
        name = Some(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default());
    }
    let by = st["themeBrightness"].as_f64().filter(|n| n.is_finite()).map(|n| 0.5 + n.clamp(0.0, 100.0) / 100.0).unwrap_or(1.0);
    let dim = |h: &str| -> String {
        let t = h.strip_prefix('#').unwrap_or(h);
        if t.len() != 6 || !t.chars().all(|c| c.is_ascii_hexdigit()) || by == 1.0 { return h.to_string(); }
        format!("#{}", [0, 2, 4].iter().map(|i| format!("{:02x}", ((u8::from_str_radix(&t[*i..*i + 2], 16).unwrap_or(0) as f64 * by + 0.5).floor()).clamp(0.0, 255.0) as u8)).collect::<String>())
    };
    let or = |k: &str, d: &str| st[k].as_str().filter(|x| !x.is_empty()).unwrap_or(d).to_string();
    let base = dim(&or("baseColor", "#b30c0c"));
    let color = dim(&or("secondaryColor", "#ff4d4d"));
    let third = (st["autoThird"] == false && st["thirdColor"].as_str().map(|x| !x.is_empty()).unwrap_or(false)).then(|| dim(&s(&st["thirdColor"])));
    let icon = if st["appIcon"].is_object() { st["appIcon"].clone() } else { json!({ "kind": "theme" }) };
    let sig = serde_json::to_string(&json!([name, base, color, third, icon])).unwrap_or_default();
    Theme { name: name.unwrap_or_else(|| "Redstone Launcher".into()), color, base, third, sig }
}
fn palette_for(th: &Theme, color: Option<&str>) -> pt::Palette {
    match color.filter(|c| !c.is_empty()) { Some(c) => pt::launcher_palette(None, Some(c), None), None => pt::launcher_palette(Some(&th.base), Some(&th.color), th.third.as_deref()) }
}
async fn gui_jar(b: &Arc<Backend>, version: Option<String>) -> Option<Arc<crate::model_assets::Source>> {
    let v = match version.filter(|v| !v.is_empty()) { Some(v) => v, None => super::models::default_version(b).await? };
    super::models::jar_source(b, &v).await
}
async fn jar_for(b: &Arc<Backend>, pid: &str) -> Option<Arc<crate::model_assets::Source>> {
    let v = crate::profiles::get(&b.paths, pid).and_then(|p| p["version"].as_str().map(String::from));
    match gui_jar(b, v).await { Some(j) => Some(j), None => gui_jar(b, None).await }
}
async fn build_gui(b: &Arc<Backend>, pid: &str, color: Option<&str>) -> Value {
    let Some(profile) = crate::profiles::get(&b.paths, pid) else { return json!({ "success": false, "error": "No such instance" }) };
    let Some(jar) = jar_for(b, pid).await else { return json!({ "success": false, "error": format!("Minecraft {}'s files could not be read", s(&profile["version"])) }) };
    let th = theme_for_gui(b);
    let icon = super::appicon::current_png(b).await;
    let palette = palette_for(&th, color);
    let mut files: Vec<(String, Vec<u8>)> = vec![("pack.mcmeta".into(), pt::js_pretty(&pt::pack_mcmeta(&th.name), 2).into_bytes())];
    if !icon.is_empty() { files.push(("pack.png".into(), icon)); }
    let mut n = 0;
    for key in pt::gui_textures() {
        let p = format!("{}{key}", pt::GUI);
        let Some(buf) = jar.get(&p).await else { continue };
        let Some(png) = pt::tint_one(&buf, &key, &palette) else { continue };
        files.push((p.clone(), png));
        if let Some(meta) = jar.get(&format!("{p}.mcmeta")).await { files.push((format!("{p}.mcmeta"), meta)); }
        n += 1;
    }
    if n == 0 { return json!({ "success": false, "error": "None of the GUI textures were found in that version's files" }); }
    let Some(dir) = packs_dir(b, pid) else { return json!({ "success": false, "error": "That instance has nowhere to put it" }) };
    let r = pt::zip(&files).and_then(|z| { std::fs::create_dir_all(&dir)?; std::fs::write(dir.join(GUI_PACK_FILE), z)?; Ok(()) });
    match r { Ok(()) => json!({ "success": true, "file": GUI_PACK_FILE, "count": n, "sig": th.sig }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
}

/// Before a launch: the packs that follow the theme or the account, made again.
pub async fn refresh(b: &Arc<Backend>, pid: &str) {
    let entry = load(b).get(pid).cloned().unwrap_or(Value::Null);
    if entry["gui"]["follows"] == true && s(&entry["gui"]["sig"]) != theme_for_gui(b).sig && eula(b) {
        let r = build_gui(b, pid, None).await;
        if r["success"] == true {
            let mut m = load(b);
            if let Some(g) = m.get_mut(pid).and_then(|e| e.get_mut("gui")) { g["sig"] = r["sig"].clone(); save(b, &m); }
            eprintln!("[packs] rebuilt the GUI colour pack for {pid}");
        }
    }
    if entry["totem"]["kind"] != "account" || packs_dir(b, pid).is_none() { return; }
    if build_totem(b, pid, &json!({ "kind": "account" })).await["success"] == true { eprintln!("[packs] rebuilt the totem pack for {pid}"); }
}

// ── Vanilla Tweaks ──────────────────────────────────────────────────────────
async fn vt_line_exists(b: &Backend, line: &str) -> bool {
    if let Some(v) = b.packs.vt_has.lock().get(line) { return *v; }
    let ok = crate::http::CLIENT.head(format!("{VT_BASE}/assets/resources/json/{line}/rpcategories.json")).send().await.map(|r| r.status().is_success()).unwrap_or(false);
    b.packs.vt_has.lock().insert(line.into(), ok);
    ok
}
fn vt_line_of(v: &str) -> Option<String> {
    let parts: Vec<&str> = v.trim().split('.').collect();
    if parts.len() < 2 || !parts[0].chars().all(|c| c.is_ascii_digit()) || parts[0].is_empty() || !parts[1].chars().all(|c| c.is_ascii_digit()) || parts[1].is_empty() { return None; }
    Some(format!("{}.{}", parts[0], parts[1]))
}
async fn vt_line_for(b: &Backend, version: &str) -> Value {
    let raw = version.trim().to_string();
    if raw.is_empty() { return json!({ "error": "No version" }); }
    let stripped = regex::Regex::new(r"(?i)-(pre|rc)\d+$").unwrap().replace(&raw, "").into_owned();
    if let Some(d) = vt_line_of(&stripped) { if vt_line_exists(b, &d).await { return json!({ "line": d, "exact": true }); } }
    let manifest = crate::version_icons::manifest_index().await;
    let at = manifest.by.iter().position(|m| m.id == raw);
    let releases: Vec<&crate::version_icons::Meta> = manifest.by.iter().filter(|m| m.kind == "release").collect();
    let after: Vec<&crate::version_icons::Meta> = match at { None => releases.clone(), Some(i) => manifest.by[..i].iter().filter(|m| m.kind == "release").collect() };
    let mut tried: Vec<String> = vec![];
    // The release a snapshot leads to is the FIRST one out after it, so the
    // releases after it are tried oldest first. (The Electron launcher tried
    // them newest first and matched every old snapshot to the newest line.)
    let order: Vec<&crate::version_icons::Meta> = if after.is_empty() { releases.clone() } else { after.iter().rev().copied().collect() };
    for rel in &order {
        let Some(line) = vt_line_of(&rel.id) else { continue };
        if tried.contains(&line) { continue; }
        tried.push(line.clone());
        if vt_line_exists(b, &line).await { return json!({ "line": line, "exact": false, "because": if after.is_empty() { Value::Null } else { json!(rel.id) } }); }
        if tried.len() >= 8 { break; }
    }
    json!({ "error": format!("Vanilla Tweaks has nothing for {raw}") })
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let pid = match &o["profileId"] { Value::Null => String::new(), Value::String(x) => x.clone(), v => v.to_string() };
    let enable = o["enable"].as_bool().unwrap_or(true);
    Ok(Some(match ch {
        "pack:totemPreview" => match totem(b, &spec_of(&o)).await {
            Some(png) => json!({ "success": true, "png": data_url(&png) }),
            None => json!({ "success": false, "error": "No skin could be read for that account" }),
        },
        "pack:totem" => {
            let spec = spec_of(&o);
            let r = build_totem(b, &pid, &spec).await;
            if r["success"] != true { return Ok(Some(r)); }
            let mut rec = spec.clone();
            rec["at"] = json!(crate::profiles::now_ms());
            rec["file"] = json!(TOTEM_PACK_FILE);
            note(b, &pid, "totem", rec);
            if enable { switch_on(b, &pid, TOTEM_PACK_FILE); }
            r
        }
        "pack:skinChoices" => {
            let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
            let players = crate::accounts::load(&b.paths);
            let Some(p) = players.iter().find(|x| crate::accounts::same_id(&x["id"], &id)).or(players.first()) else { return Ok(Some(json!({ "success": true, "account": null, "skins": [] }))) };
            let uuid = p.pointer("/auth/uuid").and_then(|v| v.as_str()).map(String::from).unwrap_or_else(|| s(&p["uuid"])).replace('-', "");
            let name = p.pointer("/auth/name").and_then(|v| v.as_str()).filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| s(&p["username"]));
            let pooling = b.settings()["poolSkinsAcrossAccounts"] == true;
            let skins = crate::skinlib::view(&crate::skinlib::load(&b.paths.data), &uuid, pooling);
            json!({ "success": true, "account": { "id": p["id"], "uuid": uuid, "name": name, "offline": p["type"] != "microsoft" },
                "skins": skins.as_array().into_iter().flatten().map(|x| json!({ "id": x["id"], "name": if x["name"].as_str().map(|n| !n.is_empty()).unwrap_or(false) { x["name"].clone() } else { Value::Null },
                    "base64": if x["base64"].as_str().map(|n| !n.is_empty()).unwrap_or(false) { x["base64"].clone() } else { Value::Null }, "variant": x["variant"].as_str().filter(|v| !v.is_empty()).unwrap_or("classic") })).collect::<Vec<_>>() })
        }
        "pack:guiTheme" => { let t = theme_for_gui(b); json!({ "success": true, "name": t.name, "color": t.color }) }
        "pack:guiPreview" => {
            if !eula(b) { return Ok(Some(json!({ "success": false, "needsEula": true }))); }
            let Some(jar) = jar_for(b, &pid).await else { return Ok(Some(json!({ "success": false, "error": "The game's files could not be read" }))) };
            let th = theme_for_gui(b);
            let color = o["color"].as_str().filter(|c| !c.is_empty() && !c.eq_ignore_ascii_case(&th.color)).map(String::from);
            let pal = palette_for(&th, color.as_deref());
            match jar.get(&format!("{}container/inventory.png", pt::GUI)).await {
                Some(inv) => match tokio::task::spawn_blocking(move || pt::preview_png(&inv, &pal)).await.ok().flatten() {
                    Some(png) => json!({ "success": true, "png": data_url(&png) }),
                    None => json!({ "success": false, "error": "No inventory texture in that version" }),
                },
                None => json!({ "success": false, "error": "No inventory texture in that version" }),
            }
        }
        "pack:gui" => {
            if !eula(b) { return Ok(Some(json!({ "success": false, "needsEula": true, "error": "Accept the Minecraft EULA first: the pack is made out of the game's own files" }))); }
            let color = o["color"].as_str().filter(|c| !c.is_empty()).map(String::from);
            let r = build_gui(b, &pid, color.as_deref()).await;
            if r["success"] != true { return Ok(Some(r)); }
            note(b, &pid, "gui", json!({ "follows": color.is_none(), "color": color, "sig": r["sig"], "at": crate::profiles::now_ms(), "file": GUI_PACK_FILE }));
            if enable { switch_on(b, &pid, GUI_PACK_FILE); }
            r
        }
        "pack:generated" => {
            let e = load(b).get(&pid).cloned().unwrap_or(json!({}));
            let mut out = Map::new();
            if e["gui"].is_object() { out.insert(GUI_PACK_FILE.into(), json!({ "kind": "guicolour", "follows": e["gui"]["follows"] == true, "color": e["gui"]["color"], "at": e["gui"]["at"] })); }
            if e["totem"].is_object() { out.insert(TOTEM_PACK_FILE.into(), json!({ "kind": "totem", "follows": e["totem"]["kind"] == "account", "at": e["totem"]["at"] })); }
            if e["vt"].is_object() { out.insert(VT_PACK_FILE.into(), json!({ "kind": "vanillatweaks", "version": e["vt"]["version"], "picks": if e["vt"]["picks"].is_object() { e["vt"]["picks"].clone() } else { json!({}) }, "at": e["vt"]["at"] })); }
            json!({ "success": true, "packs": out })
        }
        "pack:forget" => {
            let mut m = load(b);
            if let Some(e) = m.get_mut(&pid).and_then(|e| e.as_object_mut()) { e.remove(&s(&o["kind"])); save(b, &m); }
            json!({ "success": true })
        }
        "pack:vtCategories" => {
            let picked = vt_line_for(b, &s(&o["version"])).await;
            if picked["error"].is_string() { return Ok(Some(json!({ "success": false, "error": picked["error"] }))); }
            let short = s(&picked["line"]);
            let extra = |mut v: Value| { v["exact"] = picked["exact"].clone(); v["because"] = if picked["because"].is_null() { Value::Null } else { picked["because"].clone() }; v };
            if let Some(c) = b.packs.vt_categories.lock().get(&short).cloned() { return Ok(Some(extra(c))); }
            let r = crate::http::CLIENT.get(format!("{VT_BASE}/assets/resources/json/{short}/rpcategories.json")).send().await;
            match r {
                Ok(r) if r.status().is_success() => {
                    let j: Value = r.json().await.unwrap_or(Value::Null);
                    let out = json!({ "success": true, "version": short, "categories": if j["categories"].is_array() { j["categories"].clone() } else { json!([]) } });
                    b.packs.vt_categories.lock().insert(short.clone(), out.clone());
                    extra(out)
                }
                Ok(r) => json!({ "success": false, "error": format!("Vanilla Tweaks has nothing for {short} (HTTP {})", r.status().as_u16()) }),
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "pack:vtBuild" => {
            let picked = vt_line_for(b, &s(&o["version"])).await;
            if picked["error"].is_string() { return Ok(Some(json!({ "success": false, "error": picked["error"] }))); }
            let short = s(&picked["line"]);
            let mut chosen = Map::new();
            for (cat, list) in o["picks"].as_object().into_iter().flatten() {
                let keep: Vec<Value> = list.as_array().into_iter().flatten().filter(|v| crate::model_assets::truthy(v)).cloned().collect();
                if !keep.is_empty() { chosen.insert(cat.clone(), json!(keep)); }
            }
            if chosen.is_empty() { return Ok(Some(json!({ "success": false, "error": "Nothing was picked" }))); }
            let packs = serde_json::to_string(&chosen)?;
            let r: Result<Value> = async {
                let res = crate::http::CLIENT.post(format!("{VT_BASE}/assets/server/zipresourcepacks.php")).form(&[("version", short.as_str()), ("packs", packs.as_str())]).send().await?;
                if !res.status().is_success() { return Ok(json!({ "success": false, "error": format!("Vanilla Tweaks said HTTP {}", res.status().as_u16()) })); }
                let made: Value = res.json().await?;
                if made["status"] != "success" || !made["link"].is_string() { return Ok(json!({ "success": false, "error": made["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("Vanilla Tweaks would not build that") })); }
                let z = crate::http::CLIENT.get(format!("{VT_BASE}{}", s(&made["link"]))).send().await?;
                if !z.status().is_success() { return Ok(json!({ "success": false, "error": format!("The pack could not be downloaded (HTTP {})", z.status().as_u16()) })); }
                let buf = z.bytes().await?;
                let Some(dir) = packs_dir(b, &pid) else { return Ok(json!({ "success": false, "error": "That instance has nowhere to put it" })) };
                std::fs::create_dir_all(&dir)?;
                std::fs::write(dir.join(VT_PACK_FILE), &buf)?;
                let count: usize = chosen.values().map(|l| l.as_array().map(|a| a.len()).unwrap_or(0)).sum();
                note(b, &pid, "vt", json!({ "version": short, "picks": chosen, "at": crate::profiles::now_ms(), "file": VT_PACK_FILE }));
                if enable { switch_on(b, &pid, VT_PACK_FILE); }
                Ok(json!({ "success": true, "file": VT_PACK_FILE, "count": count, "version": short }))
            }.await;
            r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
        }
        _ => return Ok(None),
    }))
}
