//! The launcher's own icon, themed: what it is made of (settings.appIcon),
//! building it from its layers, putting it on the windows, and on the
//! desktop's shortcuts once a colour has stopped moving. The icon:* channels
//! of main.js's "app's own icon" section.

use super::{arg, s, Backend};
use crate::app_icon::{self as ai, Fill, Fills};
use anyhow::Result;
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::path::PathBuf;
use std::sync::Arc;

const DEFAULT_BASE: &str = "#b30c0c";
const DEFAULT_SECOND: &str = "#ff4d4d";
const DESKTOP_SETTLE_MS: u64 = 1500;

#[derive(Default)]
pub struct State {
    /// Bumped on every change; a desktop rewrite only goes ahead for the newest.
    generation: Mutex<u64>,
    busy: tokio::sync::Mutex<()>,
    /// The icon a shortcut rewrite is still owed for (waiting out the settle).
    owed: Mutex<Option<Vec<u8>>>,
    /// Bumped by each settings change that re-tints the icon; only the last draws.
    retint: Mutex<u64>,
    /// Bumped by each theme put in place; only the last one's icon is drawn.
    theme: Mutex<u64>,
}

fn icon_out(b: &Backend) -> PathBuf { b.paths.data.join("app-icon.png") }
fn data_url(png: &[u8]) -> String { format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)) }
fn from_data_url(u: &str) -> Option<Vec<u8>> {
    let i = u.find(";base64,")?;
    u.starts_with("data:image/").then(|| base64::engine::general_purpose::STANDARD.decode(u[i + 8..].trim()).ok()).flatten()
}
fn truthy(v: &Value) -> bool { crate::model_assets::truthy(v) }
fn obj(v: &Value) -> Value { if v.is_object() { v.clone() } else { json!({}) } }

fn background_images(bg: &Value) -> Vec<Value> {
    let has = |im: &Value| im.is_object() && (truthy(&im["file"]) || truthy(&im["url"]));
    let list: Vec<Value> = match bg["images"].as_array() { Some(a) if a.iter().any(has) => a.clone(), _ => vec![bg["image"].clone()] };
    list.into_iter().filter(has).collect()
}
fn background_stack_key(bg: &Value) -> String {
    background_images(bg).iter().map(|im| format!("{}@{}", if truthy(&im["file"]) { s(&im["file"]) } else { s(&im["url"]) }, if truthy(&im["fit"]) { s(&im["fit"]) } else { "cover".into() })).collect::<Vec<_>>().join("|")
}
fn stack_png(bg: &Value, size: u32) -> Option<Vec<u8>> {
    let imgs: Vec<(Vec<u8>, String)> = background_images(bg).iter().filter_map(|im| {
        let raw = if truthy(&im["file"]) { std::fs::read(s(&im["file"])).ok() } else { from_data_url(&s(&im["url"])) };
        raw.map(|r| (r, s(&im["fit"])))
    }).collect();
    ai::background_stack_png(&imgs, size)
}

/// What the launcher's background is, as a fill for the icon's backing.
fn background_as_fill(st: &Value) -> Option<Fill> {
    let bg = obj(&st["background"]);
    let mode = if truthy(&bg["mode"]) { s(&bg["mode"]) } else { "theme".into() };
    if mode == "image" && !background_images(&bg).is_empty() {
        let icon = obj(&st["appIcon"]);
        let crop = s(&icon["backCrop"]);
        if crop.starts_with("data:image/") {
            let of = &icon["backCropOf"];
            if !truthy(of) || s(of) == background_stack_key(&bg) || (truthy(&bg["image"]["file"]) && s(of) == s(&bg["image"]["file"])) {
                if let Some(png) = from_data_url(&crop) { return Some(Fill::Texture { png, pixelated: false }); }
            }
        }
        return stack_png(&bg, 256).map(|png| Fill::Texture { png, pixelated: false });
    }
    if mode == "block" && truthy(&bg["block"]["url"]) {
        let block = &bg["block"];
        let raw = from_data_url(&s(&block["url"]))?;
        let render = truthy(&block["render"]);
        if let Some(png) = ai::block_backing_png(&raw, block["size"].as_f64().unwrap_or(f64::NAN), block["cells"].as_f64().unwrap_or(f64::NAN), render, 256) {
            return Some(Fill::Texture { png, pixelated: !render });
        }
        return Some(Fill::Texture { png: raw, pixelated: true });
    }
    if mode == "gradient" && truthy(&bg["gradient"]) {
        return Fill::gradient(bg["gradient"]["colors"].as_array().map(|v| v.as_slice()).unwrap_or(&[]), &bg["gradient"]["angle"], false);
    }
    if mode == "color" && truthy(&bg["color"]) { return Some(Fill::color(&s(&bg["color"]))); }
    None
}

fn icon_fills(st: &Value, color: Option<&str>, merge_block: bool, picture: Option<&str>) -> Fills {
    let base = color.map(String::from).unwrap_or_else(|| st["baseColor"].as_str().unwrap_or(DEFAULT_BASE).to_string());
    let second = st["secondaryColor"].as_str().unwrap_or(DEFAULT_SECOND).to_string();
    let bg = obj(&st["background"]);
    if let Some(png) = picture.and_then(from_data_url) {
        return Fills { background: Some(Fill::Texture { png, pixelated: false }), gem: Some(Fill::color(&second)) };
    }
    let mut background = Some(Fill::color(&base));
    if s(&bg["mode"]) == "gradient" && bg["gradient"]["colors"].as_array().map(|c| c.len() > 1).unwrap_or(false) {
        background = Fill::gradient(bg["gradient"]["colors"].as_array().unwrap(), &bg["gradient"]["angle"], true).or(background);
    }
    if merge_block {
        if let Some(f) = background_as_fill(st) {
            background = Some(match f {
                Fill::Texture { .. } => f,
                Fill::Color { hex, .. } => Fill::Color { hex, as_is: true },
                Fill::Gradient { colors, angle, .. } => Fill::Gradient { colors, angle, as_is: true },
            });
        }
    }
    Fills { background, gem: Some(Fill::color(&second)) }
}

fn wants_parts(icon: &Value) -> bool { if let Some(b) = icon["parts"].as_bool() { return b; } icon["kind"] != "image" }

fn corner_share(st: &Value, icon: &Value) -> f64 {
    if !icon.is_object() || icon["kind"] == "plain" { return 0.0; }
    if let Some(own) = icon["corner"].as_f64().filter(|n| n.is_finite()) { return own.clamp(0.0, 50.0) / 100.0; }
    if truthy(&icon["backCrop"]) && truthy(&icon["mergeBlock"]) { return 0.0; }
    let px = st["borderRadius"].as_f64().filter(|n| n.is_finite()).unwrap_or(25.0);
    px.clamp(0.0, 25.0) / 25.0 * 0.5
}

struct Opts { color: Option<String>, merge_block: Option<bool>, parts: Option<bool> }

/// The icon the settings describe, whichever kind they describe; the one
/// written and the one the settings page shows come from here alike.
fn icon_png_for(st: &Value, icon: &Value, o: &Opts) -> Vec<u8> {
    let parts = o.parts.unwrap_or_else(|| wants_parts(icon));
    let png = if icon["kind"] == "image" && truthy(&icon["dataUrl"]) && !parts {
        from_data_url(&s(&icon["dataUrl"])).and_then(|p| ai::whole_picture(&p, 256)).unwrap_or_else(|| ai::plain(256))
    } else if icon["kind"] == "plain" {
        ai::plain(256)
    } else {
        let merge = o.merge_block.unwrap_or_else(|| truthy(&icon["mergeBlock"]));
        let picture = (icon["kind"] == "image" && truthy(&icon["dataUrl"])).then(|| s(&icon["dataUrl"]));
        let fills = icon_fills(st, o.color.as_deref(), merge, picture.as_deref());
        ai::build_icon(parts, &fills, 256, (DEFAULT_BASE, DEFAULT_SECOND))
    };
    let r = (256.0 * corner_share(st, icon)).round() as u32;
    if r == 0 { png } else { ai::round_corners(&png, r) }
}

async fn render(b: &Backend, icon: Value, o: Opts) -> Vec<u8> {
    let st = b.settings();
    tokio::task::spawn_blocking(move || icon_png_for(&st, &icon, &o)).await.unwrap_or_default()
}

fn desktop_soon(b: &Arc<Backend>, png: Vec<u8>) {
    let gen = { let mut g = b.appicon.generation.lock(); *g += 1; *g };
    *b.appicon.owed.lock() = Some(png.clone());
    let b = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(DESKTOP_SETTLE_MS)).await;
        if *b.appicon.generation.lock() != gen { return; }
        let _one = b.appicon.busy.lock().await;
        if *b.appicon.generation.lock() != gen { return; }
        if b.appicon.owed.lock().take().is_none() { return; }
        rewrite_shortcuts(&b, &png, false).await;
    });
}

async fn rewrite_shortcuts(b: &Backend, png: &[u8], only_broken: bool) {
    let exe = std::env::current_exe().unwrap_or_default();
    let r = crate::shortcuts::set_app_shortcut_icon(&b.paths.data.join("shortcut-icons"), png, "Redstone Launcher", &exe, false, only_broken).await;
    // Said only when something was changed or went wrong.
    let worth = r["updated"].as_array().is_some_and(|u| !u.is_empty())
        || r["skipped"].as_array().is_some_and(|s| s.iter().any(|x| x.as_str().is_some_and(|x| !x.contains("another copy") && !x.contains("no shortcut") && !x.contains("this copy"))));
    if worth { eprintln!("[icon] shortcuts{} (this program is {}): {r}", if only_broken { " at start" } else { "" }, exe.display()); }
}

/// Quitting within the settle after an icon change would drop that change:
/// it is finished first, for at most twenty seconds.
pub async fn finish_owed(b: &Backend) {
    let _one = b.appicon.busy.lock().await;
    let Some(png) = b.appicon.owed.lock().take() else { return };
    let _ = tokio::time::timeout(std::time::Duration::from_secs(20), rewrite_shortcuts(b, &png, false)).await;
}

/// At start: the icon drawn from the theme if it never has been (a new
/// install, or one from before the icon followed the theme), so the window
/// has it rather than the built-in one.
pub fn draw_if_missing(b: &Arc<Backend>) {
    if icon_out(b).exists() { return; }
    let icon = { let v = b.settings()["appIcon"].clone(); if v.is_object() { v } else { json!({ "kind": "theme" }) } };
    let b = b.clone();
    tokio::spawn(async move { apply(&b, icon, false).await; });
}

/// At start (Windows): a shortcut of ours whose icon file is gone -- the
/// blank page on the taskbar -- pointed at the current icon again. Only
/// broken ones are touched.
pub async fn repair_broken_shortcuts(b: &Backend) {
    if !cfg!(windows) { return; }
    let Ok(png) = std::fs::read(icon_out(b)) else { return };
    let _one = b.appicon.busy.lock().await;
    rewrite_shortcuts(b, &png, true).await;
}

/// Settings were saved: an icon that follows the theme follows it, as the
/// colours (base, second), the background it borrows from, or the corners
/// change -- once the changes settle (a colour picker saves at every step).
pub fn settings_changed(b: &Arc<Backend>, before: &Value, after: &Value) {
    let icon = if after["appIcon"].is_object() { after["appIcon"].clone() } else { json!({ "kind": "theme" }) };
    let kind = s(&icon["kind"]);
    let differs = |k: &str| before[k] != after[k];
    let bg = |v: &Value| v["background"].to_string();
    let bg_changed = differs("background") && (truthy(&icon["mergeBlock"]) || (bg(before) + &bg(after)).contains("\"mode\":\"gradient\""));
    let colours = (differs("baseColor") || differs("secondaryColor") || bg_changed) && kind != "image";
    let corners = differs("borderRadius") && kind != "plain";
    if !colours && !corners { return; }
    let gen = { let mut g = b.appicon.retint.lock(); *g += 1; *g };
    let b = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        if *b.appicon.retint.lock() != gen { return; }
        let now = b.settings()["appIcon"].clone();
        apply(&b, if now.is_object() { now } else { json!({ "kind": "theme" }) }, true).await;
    });
}

pub async fn apply(b: &Arc<Backend>, icon: Value, desktop: bool) -> Value {
    let was = obj(&b.settings()["appIcon"]);
    let mut next = Map::new();
    next.insert("mergeBlock".into(), json!(truthy(&was["mergeBlock"])));
    let given = if icon.is_object() { icon } else { json!({ "kind": "theme" }) };
    for (k, v) in given.as_object().unwrap() { next.insert(k.clone(), v.clone()); }
    let next = Value::Object(next);
    if let Err(e) = b.store.set("appIcon", next.clone()) { return json!({ "success": false, "error": e.to_string() }); }
    let png = render(b, next, Opts { color: None, merge_block: None, parts: None }).await;
    if png.is_empty() { return json!({ "success": false, "error": "the icon could not be drawn" }); }
    if let Err(e) = std::fs::write(icon_out(b), &png) { return json!({ "success": false, "error": e.to_string() }); }
    b.ui.set_window_icon(&png);
    if desktop { desktop_soon(b, png.clone()); }
    json!({ "success": true, "dataUrl": data_url(&png) })
}

/// The icon for a theme just put in place: saved as the icon now, drawn a
/// moment later, and only for the newest of several themes clicked through
/// in a row. Drawing it takes a while (seconds in a debug build), and a theme
/// waited for it, so clicking through themes queued one drawing per click.
pub fn apply_soon(b: &Arc<Backend>, icon: Value) {
    let was = obj(&b.settings()["appIcon"]);
    let mut next = Map::new();
    next.insert("mergeBlock".into(), json!(truthy(&was["mergeBlock"])));
    let given = if icon.is_object() { icon } else { json!({ "kind": "theme" }) };
    for (k, v) in given.as_object().unwrap() { next.insert(k.clone(), v.clone()); }
    let next = Value::Object(next);
    let _ = b.store.set("appIcon", next.clone());
    let gen = { let mut g = b.appicon.theme.lock(); *g += 1; *g };
    let b = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        if *b.appicon.theme.lock() != gen { return; }
        let png = render(&b, next, Opts { color: None, merge_block: None, parts: None }).await;
        // Another theme came while this one was being drawn: its icon wins.
        if png.is_empty() || *b.appicon.theme.lock() != gen { return; }
        if std::fs::write(icon_out(&b), &png).is_err() { return; }
        b.ui.set_window_icon(&png);
        desktop_soon(&b, png.clone());
        b.emit.emit("app-icon-changed", json!({ "dataUrl": data_url(&png) }));
    });
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let current = || { let v = b.settings()["appIcon"].clone(); if v.is_object() { v } else { json!({ "kind": "theme" }) } };
    Ok(Some(match ch {
        "icon:app" => {
            let f = icon_out(b);
            json!({ "success": true, "icon": current(), "file": if f.exists() { json!(f) } else { Value::Null } })
        }
        "icon:setApp" => apply(b, o["icon"].clone(), true).await,
        "icon:setBackCrop" => {
            let mut next = current();
            let crop = s(&o["crop"]);
            if crop.starts_with("data:image/") {
                next["backCrop"] = json!(crop);
                let key = background_stack_key(&obj(&b.settings()["background"]));
                next["backCropOf"] = if key.is_empty() { Value::Null } else { json!(key) };
            } else if let Some(m) = next.as_object_mut() { m.remove("backCrop"); m.remove("backCropOf"); }
            b.store.set("appIcon", next.clone())?;
            if next["kind"] == "image" { json!({ "success": true, "dataUrl": if truthy(&next["dataUrl"]) { next["dataUrl"].clone() } else { Value::Null } }) } else { apply(b, next, true).await }
        }
        "icon:backgroundPng" => {
            let bg = obj(&b.settings()["background"]);
            if s(&bg["mode"]) != "image" { return Ok(Some(json!({ "success": false, "error": "The background is not a picture" }))); }
            match tokio::task::spawn_blocking(move || stack_png(&bg, 512)).await.ok().flatten() {
                Some(png) => json!({ "success": true, "dataUrl": data_url(&png) }),
                None => json!({ "success": false, "error": "That picture could not be read" }),
            }
        }
        "icon:setCorner" => {
            let mut next = current();
            match o["corner"].as_f64().filter(|n| n.is_finite()) {
                Some(n) => next["corner"] = json!(n.round().clamp(0.0, 50.0) as i64),
                None => { if let Some(m) = next.as_object_mut() { m.remove("corner"); } }
            }
            apply(b, next, true).await
        }
        "icon:setParts" => { let mut next = current(); next["parts"] = json!(truthy(&o["on"])); apply(b, next, true).await }
        "icon:setMergeBlock" => {
            let icon = current();
            let mut next = icon.clone();
            next["mergeBlock"] = json!(truthy(&o["on"]));
            b.store.set("appIcon", next.clone())?;
            if icon["kind"] == "image" { json!({ "success": true, "dataUrl": if truthy(&icon["dataUrl"]) { icon["dataUrl"].clone() } else { Value::Null } }) } else { apply(b, next, true).await }
        }
        "icon:previewApp" => {
            let icon = b.settings()["appIcon"].clone();
            let png = render(b, if icon.is_object() { icon } else { json!({}) }, Opts { color: o["color"].as_str().filter(|c| !c.is_empty()).map(String::from), merge_block: if o["mergeBlock"].is_null() { None } else { Some(truthy(&o["mergeBlock"])) }, parts: None }).await;
            if png.is_empty() { json!({ "success": false, "error": "the icon could not be drawn" }) } else { json!({ "success": true, "dataUrl": data_url(&png) }) }
        }
        _ => return Ok(None),
    }))
}

/// The icon the settings describe now, as a PNG (a generated pack's picture).
pub async fn current_png(b: &Backend) -> Vec<u8> {
    let icon = b.settings()["appIcon"].clone();
    render(b, if icon.is_object() { icon } else { json!({ "kind": "theme" }) }, Opts { color: None, merge_block: None, parts: None }).await
}
