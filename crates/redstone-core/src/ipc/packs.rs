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
pub struct State {
    vt_categories: Mutex<HashMap<String, Value>>,
    vt_has: Mutex<HashMap<String, bool>>,
    /// Zips already looked at (by modified time) and found not to be Vanilla Tweaks.
    vt_seen: Mutex<HashMap<PathBuf, std::time::SystemTime>>,
}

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

fn version_of(b: &Backend, pid: &str) -> Option<String> {
    crate::profiles::get(&b.paths, pid).and_then(|p| p["version"].as_str().filter(|v| !v.is_empty()).map(String::from))
}

/// Before a launch: the packs that follow the theme, the account or the
/// instance's version, made again. A tool switched off is left alone.
pub async fn refresh(b: &Arc<Backend>, pid: &str) {
    let entry = load(b).get(pid).cloned().unwrap_or(Value::Null);
    let version = version_of(b, pid);
    let on = |k: &str| entry[k].is_object() && entry[k]["off"] != true;
    // The GUI colour pack is made from this version's own textures, so it is
    // made again when the version changed -- and, following the theme, when
    // the theme did.
    let g = &entry["gui"];
    let version_moved = g["version"].as_str().zip(version.as_deref()).map(|(a, v)| a != v).unwrap_or(false);
    if on("gui") && eula(b) && ((g["follows"] == true && s(&g["sig"]) != theme_for_gui(b).sig) || version_moved) {
        let color = if g["follows"] == true { None } else { g["color"].as_str().map(String::from) };
        let r = build_gui(b, pid, color.as_deref()).await;
        if r["success"] == true {
            let mut m = load(b);
            if let Some(g) = m.get_mut(pid).and_then(|e| e.get_mut("gui")) { g["sig"] = r["sig"].clone(); g["version"] = json!(version); save(b, &m); }
            eprintln!("[packs] rebuilt the GUI colour pack for {pid}");
        }
    }
    // Vanilla Tweaks is built per Minecraft line: a new line, a new build of
    // the same picks.
    if on("vt") {
        if let Some(v) = &version {
            let line = vt_line_for(b, v).await;
            if let Some(l) = line["line"].as_str() {
                if l != s(&entry["vt"]["version"]) {
                    let r = build_vt(b, pid, v, &entry["vt"]["picks"], false).await;
                    eprintln!("[packs] Vanilla Tweaks for {pid}: {}", if r["success"] == true { format!("rebuilt for {l}") } else { s(&r["error"]) });
                }
            }
        }
    }
    if !on("totem") || entry["totem"]["kind"] != "account" || packs_dir(b, pid).is_none() { return; }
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

async fn vt_categories(b: &Backend, version: &str) -> Value {
    let picked = vt_line_for(b, version).await;
    if picked["error"].is_string() { return json!({ "success": false, "error": picked["error"] }); }
    let short = s(&picked["line"]);
    let extra = |mut v: Value| { v["exact"] = picked["exact"].clone(); v["because"] = if picked["because"].is_null() { Value::Null } else { picked["because"].clone() }; v };
    if let Some(c) = b.packs.vt_categories.lock().get(&short).cloned() { return extra(c); }
    match crate::http::CLIENT.get(format!("{VT_BASE}/assets/resources/json/{short}/rpcategories.json")).send().await {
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

/// What a Vanilla Tweaks zip says it holds. Every zip their site builds has a
/// "Selected Packs.txt": "Vanilla Tweaks Resource Pack", "Version: 1.21",
/// "Packs:", then one pack name per indented line.
pub fn vt_selected_in(file: &std::path::Path) -> Option<(Option<String>, Vec<String>)> {
    use std::io::Read;
    let mut z = zip::ZipArchive::new(std::fs::File::open(file).ok()?).ok()?;
    let mut e = z.by_name("Selected Packs.txt").ok()?;
    let mut text = String::new();
    e.read_to_string(&mut text).ok()?;
    if !text.trim_start().to_lowercase().starts_with("vanilla tweaks resource pack") { return None; }
    let version = text.lines().find_map(|l| l.trim().strip_prefix("Version:").map(|v| v.trim().to_string())).filter(|v| !v.is_empty());
    let mut lines = text.lines().skip_while(|l| !l.trim().eq_ignore_ascii_case("packs:"));
    lines.next()?;
    let names: Vec<String> = lines.map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    (!names.is_empty()).then_some((version, names))
}

/// Their packs under the key the build takes: the top category's name,
/// lowercased, whether a pack sits in it or in one of its sub-categories.
pub fn vt_picks_for(categories: &Value, names: &[String]) -> Map<String, Value> {
    fn walk(cat: &Value, key: &str, into: &mut HashMap<String, String>) {
        for p in cat["packs"].as_array().into_iter().flatten() { if let Some(n) = p["name"].as_str() { into.insert(n.to_string(), key.to_string()); } }
        for sub in cat["categories"].as_array().into_iter().flatten() { walk(sub, key, into); }
    }
    let mut key_of = HashMap::new();
    for top in categories.as_array().into_iter().flatten() { walk(top, &s(&top["category"]).to_lowercase(), &mut key_of); }
    let mut picks = Map::new();
    for n in names {
        if let Some(k) = key_of.get(n) {
            let e = picks.entry(k.clone()).or_insert_with(|| json!([]));
            if let Some(a) = e.as_array_mut() { a.push(json!(n)); }
        }
    }
    picks
}

/// An instance with no Vanilla Tweaks pack of the launcher's own, but a zip
/// from their site in its folder: that zip is taken as its Vanilla Tweaks
/// pack -- its picks read from the zip, rebuilt in place under its own name.
async fn adopt_vt(b: &Arc<Backend>, pid: &str) {
    let Some(dir) = packs_dir(b, pid) else { return };
    let rec = load(b).get(pid).map(|e| e["vt"].clone()).unwrap_or(Value::Null);
    if rec.is_object() && dir.join(rec["file"].as_str().unwrap_or(VT_PACK_FILE)).exists() { return; }
    let Ok(rd) = std::fs::read_dir(&dir) else { return };
    let mut zips: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().map(|x| x.eq_ignore_ascii_case("zip")).unwrap_or(false)).collect();
    zips.sort();
    for full in zips {
        let Ok(mtime) = std::fs::metadata(&full).and_then(|m| m.modified()) else { continue };
        if b.packs.vt_seen.lock().get(&full) == Some(&mtime) { continue; }
        let f2 = full.clone();
        let sel = tokio::task::spawn_blocking(move || vt_selected_in(&f2)).await.ok().flatten();
        let Some((version, names)) = sel else { b.packs.vt_seen.lock().insert(full, mtime); continue };
        let v = version.clone().or_else(|| version_of(b, pid)).unwrap_or_default();
        let cats = vt_categories(b, &v).await;
        if cats["success"] != true { return; }   // offline: tried again next time
        let picks = vt_picks_for(&cats["categories"], &names);
        if picks.is_empty() { b.packs.vt_seen.lock().insert(full, mtime); continue; }
        let at = mtime.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0);
        let file = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        note(b, pid, "vt", json!({ "version": version.unwrap_or_else(|| s(&cats["version"])), "picks": picks, "at": at, "file": file, "imported": true }));
        return;
    }
}

async fn build_vt(b: &Arc<Backend>, pid: &str, version: &str, picks: &Value, enable: bool) -> Value {
    let picked = vt_line_for(b, version).await;
    if picked["error"].is_string() { return json!({ "success": false, "error": picked["error"] }); }
    let short = s(&picked["line"]);
    let mut chosen = Map::new();
    for (cat, list) in picks.as_object().into_iter().flatten() {
        let keep: Vec<Value> = list.as_array().into_iter().flatten().filter(|v| crate::model_assets::truthy(v)).cloned().collect();
        if !keep.is_empty() { chosen.insert(cat.clone(), json!(keep)); }
    }
    if chosen.is_empty() { return json!({ "success": false, "error": "Nothing was picked" }); }
    let Ok(packs) = serde_json::to_string(&chosen) else { return json!({ "success": false, "error": "Nothing was picked" }) };
    let r: Result<Value> = async {
        let res = crate::http::CLIENT.post(format!("{VT_BASE}/assets/server/zipresourcepacks.php")).form(&[("version", short.as_str()), ("packs", packs.as_str())]).send().await?;
        if !res.status().is_success() { return Ok(json!({ "success": false, "error": format!("Vanilla Tweaks said HTTP {}", res.status().as_u16()) })); }
        let made: Value = res.json().await?;
        if made["status"] != "success" || !made["link"].is_string() { return Ok(json!({ "success": false, "error": made["message"].as_str().filter(|m| !m.is_empty()).unwrap_or("Vanilla Tweaks would not build that") })); }
        let z = crate::http::CLIENT.get(format!("{VT_BASE}{}", s(&made["link"]))).send().await?;
        if !z.status().is_success() { return Ok(json!({ "success": false, "error": format!("The pack could not be downloaded (HTTP {})", z.status().as_u16()) })); }
        let buf = z.bytes().await?;
        let Some(dir) = packs_dir(b, pid) else { return Ok(json!({ "success": false, "error": "That instance has nowhere to put it" })) };
        // Into the pack it replaces: an imported one keeps its own name, and
        // with it its place in the game's pack order.
        let prev = load(b).get(pid).map(|e| e["vt"].clone()).unwrap_or(Value::Null);
        let file = prev["file"].as_str().filter(|f| !f.is_empty() && !f.contains(['/', '\\'])).unwrap_or(VT_PACK_FILE).to_string();
        std::fs::create_dir_all(&dir)?;
        let part = dir.join(format!("{file}.part"));
        std::fs::write(&part, &buf)?;
        std::fs::rename(&part, dir.join(&file))?;
        b.packs.vt_seen.lock().remove(&dir.join(&file));
        let count: usize = chosen.values().map(|l| l.as_array().map(|a| a.len()).unwrap_or(0)).sum();
        note(b, pid, "vt", json!({ "version": short, "picks": chosen, "at": crate::profiles::now_ms(), "file": file, "imported": prev["imported"] == true }));
        if enable { switch_on(b, pid, &file); }
        Ok(json!({ "success": true, "file": file, "count": count, "version": short }))
    }.await;
    r.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string() }))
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
            note(b, &pid, "gui", json!({ "follows": color.is_none(), "color": color, "sig": r["sig"], "version": version_of(b, &pid), "at": crate::profiles::now_ms(), "file": GUI_PACK_FILE }));
            if enable { switch_on(b, &pid, GUI_PACK_FILE); }
            r
        }
        "pack:generated" => {
            // A Vanilla Tweaks zip added as an ordinary pack becomes the
            // instance's Vanilla Tweaks pack, as if it had been made here.
            adopt_vt(b, &pid).await;
            let e = load(b).get(&pid).cloned().unwrap_or(json!({}));
            let mut out = Map::new();
            let file = |r: &Value, d: &str| r["file"].as_str().filter(|f| !f.is_empty()).unwrap_or(d).to_string();
            let on = |r: &Value| r["off"] != true;
            if e["gui"].is_object() { out.insert(file(&e["gui"], GUI_PACK_FILE), json!({ "kind": "guicolour", "on": on(&e["gui"]), "follows": e["gui"]["follows"] == true, "color": e["gui"]["color"], "at": e["gui"]["at"] })); }
            if e["totem"].is_object() { out.insert(file(&e["totem"], TOTEM_PACK_FILE), json!({ "kind": "totem", "on": on(&e["totem"]), "follows": e["totem"]["kind"] == "account", "base64": if e["totem"]["kind"] == "fixed" { e["totem"]["base64"].clone() } else { Value::Null }, "at": e["totem"]["at"] })); }
            if e["vt"].is_object() { out.insert(file(&e["vt"], VT_PACK_FILE), json!({ "kind": "vanillatweaks", "on": on(&e["vt"]), "imported": e["vt"]["imported"] == true, "version": e["vt"]["version"], "picks": if e["vt"]["picks"].is_object() { e["vt"]["picks"].clone() } else { json!({}) }, "at": e["vt"]["at"] })); }
            json!({ "success": true, "packs": out })
        }
        // A tool switched off: its pack is switched off in the game and no
        // longer rebuilt. The file and the settings stay, so switching it on
        // again is the same pack, rebuilt.
        "pack:off" => {
            let kind = s(&o["kind"]);
            let mut m = load(b);
            let Some(rec) = m.get_mut(&pid).and_then(|e| e.get_mut(kind.as_str())).filter(|r| r.is_object()) else { return Ok(Some(json!({ "success": true }))) };
            rec["off"] = json!(true);
            let default = match kind.as_str() { "totem" => TOTEM_PACK_FILE, "gui" => GUI_PACK_FILE, _ => VT_PACK_FILE };
            let entry = format!("file/{}", rec["file"].as_str().filter(|f| !f.is_empty()).unwrap_or(default));
            save(b, &m);
            let root = instance_root(b, &pid);
            let packs = crate::content::enabled_packs(&root);
            if packs.contains(&entry) { let _ = crate::content::set_enabled_packs(&root, &packs.into_iter().filter(|p| *p != entry).collect::<Vec<_>>()); }
            json!({ "success": true })
        }
        "pack:forget" => {
            let mut m = load(b);
            if let Some(e) = m.get_mut(&pid).and_then(|e| e.as_object_mut()) { e.remove(&s(&o["kind"])); save(b, &m); }
            json!({ "success": true })
        }
        "pack:vtCategories" => vt_categories(b, &s(&o["version"])).await,
        "pack:vtBuild" => build_vt(b, &pid, &s(&o["version"]), &o["picks"], enable).await,
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_an_imported_vanilla_tweaks_zip() {
        let dir = std::env::temp_dir().join(format!("rl-vt-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("VanillaTweaks_r1_MC1.21.x.zip");
        let txt = "Vanilla Tweaks Resource Pack\r\nVersion: 1.21\r\nPacks:\r\n\tBlackNetherBricks\r\n\tMoreZombies\r\n";
        std::fs::write(&f, pt::zip(&[("Selected Packs.txt".into(), txt.as_bytes().to_vec()), ("pack.mcmeta".into(), b"{}".to_vec())]).unwrap()).unwrap();
        let (v, names) = vt_selected_in(&f).unwrap();
        assert_eq!(v.as_deref(), Some("1.21"));
        assert_eq!(names, vec!["BlackNetherBricks", "MoreZombies"]);
        // A pack in a sub-category goes under its top category's key.
        let cats = json!([{ "category": "Aesthetic", "packs": [{ "name": "BlackNetherBricks" }], "categories": [{ "category": "More Zombies", "packs": [{ "name": "MoreZombies" }] }] }]);
        assert_eq!(Value::Object(vt_picks_for(&cats, &names)), json!({ "aesthetic": ["BlackNetherBricks", "MoreZombies"] }));
        // An ordinary pack is not one.
        let g = dir.join("other.zip");
        std::fs::write(&g, pt::zip(&[("pack.mcmeta".into(), b"{}".to_vec())]).unwrap()).unwrap();
        assert!(vt_selected_in(&g).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
