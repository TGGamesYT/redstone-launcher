//! The home page: its layout (a free grid of segments), and what the
//! segments show -- projects to try, Mojang's news and patch notes, the
//! launcher's own releases -- and pictures picked for it and the background.

use super::{arg, s, Backend};
use crate::profiles;
use anyhow::Result;
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

const COLUMNS: i64 = 100;
const W_DEFAULT: i64 = 100;
const W_MIN: i64 = 12;
const UNIT: i64 = 22;
const H_MIN: i64 = 3;
const H_MAX: i64 = 80;
const H_DEFAULT: i64 = 14;
const Y_MAX: i64 = 400;

fn types() -> Vec<Value> { serde_json::from_str(include_str!("../home-types.json")).unwrap_or_default() }
pub fn default_layout() -> Vec<Value> { serde_json::from_str(include_str!("../home-default.json")).unwrap_or_default() }

fn rows_for(t: &str) -> i64 {
    match t { "greeting" => 3, "clock" | "countdown" | "playtime" => 5, "friends" => 10, "news" | "mcnews" | "snapshots" | "media" => 12, "recent" | "player" => 15, "projects" => 14, _ => H_DEFAULT }
}
fn num(v: &Value) -> Option<f64> { v.as_f64().or_else(|| v.as_str().and_then(|s| s.trim().parse().ok())).filter(|n| n.is_finite() && *n != 0.0) }
fn clamp_w(v: &Value) -> i64 { (num(v).map(|n| n.round() as i64).unwrap_or(W_DEFAULT)).clamp(W_MIN, COLUMNS) }
fn clamp_h(v: &Value, t: &str) -> i64 { (num(v).map(|n| n.round() as i64).unwrap_or(rows_for(t))).clamp(H_MIN, H_MAX) }
fn clamp_y(v: &Value) -> i64 { (num(v).map(|n| n.round() as i64).unwrap_or(0)).clamp(0, Y_MAX) }
fn clamp_x(v: &Value) -> i64 { (num(v).map(|n| n.round() as i64).unwrap_or(0)).clamp(0, COLUMNS - W_MIN) }
fn clamp_scale(v: &Value) -> i64 { (num(v).map(|n| n.round() as i64).unwrap_or(100)).clamp(50, 220) }
fn clamp_valign(v: &Value) -> &'static str { match v.as_str() { Some("top") => "top", Some("middle") => "middle", Some("bottom") => "bottom", _ => "stretch" } }
fn finite(v: &Value) -> bool { v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).map(|n| n.is_finite()).unwrap_or(false) }

fn defaults(t: &str) -> Map<String, Value> {
    let mut out = Map::new();
    out.insert("w".into(), json!(W_DEFAULT)); out.insert("h".into(), json!(rows_for(t))); out.insert("scale".into(), json!(100));
    if let Some(spec) = types().into_iter().find(|x| x["type"] == t) {
        for o in spec["options"].as_array().into_iter().flatten() { if let Some(id) = o["id"].as_str() { out.insert(id.into(), o["default"].clone()); } }
    }
    out
}

/// A layout from any of its three stored generations, as x, y, w and h.
fn place_grid(layout: Vec<Value>) -> Vec<Value> {
    let (mut wrap_row, mut wrap_x) = (0i64, 0i64);
    let mut rowed: Vec<(Value, Option<i64>)> = layout.into_iter().map(|mut seg| {
        let w = clamp_w(&seg["w"]);
        seg["w"] = json!(w);
        if finite(&seg["row"]) { let r = num(&seg["row"]).unwrap_or(0.0).round().max(0.0) as i64; return (seg, Some(r)); }
        if finite(&seg["y"]) && finite(&seg["h"]) { return (seg, None); }
        if wrap_x + w > COLUMNS { wrap_row += 1; wrap_x = 0; }
        seg["x"] = json!(wrap_x);
        wrap_x += w;
        (seg, Some(wrap_row))
    }).collect();
    let units = |s: &Value| { let px = num(&s["h"]).unwrap_or(0.0).round() as i64; if px > 0 { H_MIN.max((px + UNIT - 1) / UNIT) } else { rows_for(s["type"].as_str().unwrap_or("")) } };
    const SUB: i64 = 12;
    let stacked = |s: &Value| num(&s["vh"]).map(|v| v > 0.0 && (v as i64) < SUB).unwrap_or(false);
    let mut rows: Vec<i64> = rowed.iter().filter_map(|x| x.1).collect();
    rows.sort(); rows.dedup();
    let mut at = 0;
    for r in rows {
        let tall = rowed.iter().filter(|x| x.1 == Some(r)).fold(H_MIN, |m, (s, _)| m.max(if stacked(s) { H_MIN } else { units(s) }));
        for (s, row) in rowed.iter_mut() {
            if *row != Some(r) { continue; }
            let sy = num(&s["y"]).unwrap_or(0.0).round().clamp(0.0, (SUB - 1) as f64) as i64;
            let svh = num(&s["vh"]).filter(|v| *v > 0.0).map(|v| (SUB - sy).min(v.round() as i64)).unwrap_or(SUB - sy);
            if sy == 0 && svh == SUB { s["y"] = json!(at); s["h"] = json!(tall); }
            else { s["y"] = json!(at + ((sy as f64 / SUB as f64) * tall as f64).round() as i64); s["h"] = json!(H_MIN.max(((svh as f64 / SUB as f64) * tall as f64).round() as i64)); }
        }
        at += tall;
    }
    rowed.into_iter().map(|(mut s, _)| {
        if let Some(o) = s.as_object_mut() { o.remove("vh"); o.remove("row"); }
        let t = s["type"].as_str().unwrap_or("").to_string();
        s["x"] = json!(clamp_x(&s["x"])); s["y"] = json!(clamp_y(&s["y"])); s["h"] = json!(clamp_h(&s["h"], &t));
        s
    }).collect()
}

/// Nothing on top of anything else: a segment that overlaps an earlier one moves down.
fn tidy(layout: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = vec![];
    for mut put in layout {
        let t = put["type"].as_str().unwrap_or("").to_string();
        let (mut x, w, mut y, h) = (clamp_x(&put["x"]), clamp_w(&put["w"]), clamp_y(&put["y"]), clamp_h(&put["h"], &t));
        if x + w > COLUMNS { x = COLUMNS - w; }
        for _ in 0..200 {
            let hit = out.iter().find(|o| {
                let (ox, ow, oy, oh) = (o["x"].as_i64().unwrap(), o["w"].as_i64().unwrap(), o["y"].as_i64().unwrap(), o["h"].as_i64().unwrap());
                ox < x + w && x < ox + ow && oy < y + h && y < oy + oh
            });
            match hit { Some(o) => y = Y_MAX.min(o["y"].as_i64().unwrap() + o["h"].as_i64().unwrap()), None => break }
        }
        put["x"] = json!(x); put["w"] = json!(w); put["y"] = json!(y); put["h"] = json!(h);
        out.push(put);
    }
    out
}

fn mojang_image(b: &Backend, img: &Value) -> Value {
    let u = img["url"].as_str().or(img["imageURL"].as_str());
    let u = match u { None => return Value::Null, Some(u) if u.starts_with("http") => u.to_string(), Some(u) => format!("https://launchercontent.mojang.com{}{u}", if u.starts_with('/') { "" } else { "/" }) };
    json!(kept_image(b, &u))
}

fn hash_of(s: &str) -> String { use std::hash::{Hash, Hasher}; let mut h = std::collections::hash_map::DefaultHasher::new(); s.hash(&mut h); format!("{:016x}", h.finish()) }

static FETCHING: once_cell::sync::Lazy<Mutex<std::collections::HashSet<String>>> = once_cell::sync::Lazy::new(Default::default);

/// A news picture from the launcher's own copy once it has one. Every start
/// used to fetch them from Mojang again, so the home page's news filled in
/// its pictures a second or two after everything else. The first time, the
/// address is handed back as it is and a copy is taken for next time.
fn kept_image(b: &Backend, url: &str) -> String {
    let ext = url.rsplit('.').next().filter(|e| e.len() <= 4 && e.chars().all(|c| c.is_ascii_alphanumeric())).unwrap_or("img");
    let f = b.paths.cache().join("news-img").join(format!("{}.{ext}", hash_of(url)));
    if f.is_file() { return crate::paths::file_url(&f); }
    if FETCHING.lock().insert(url.to_string()) {
        let url = url.to_string();
        tokio::spawn(async move {
            let _ = tokio::fs::create_dir_all(f.parent().unwrap()).await;
            let _ = crate::http::download(&crate::http::Fetch { url: url.clone(), dest: f, sha1: None, size: None }).await;
            FETCHING.lock().remove(&url);
        });
    }
    url.to_string()
}

static FEEDS: once_cell::sync::Lazy<Mutex<HashMap<String, (i64, Value)>>> = once_cell::sync::Lazy::new(Default::default);

/// A feed, kept for `ttl` milliseconds -- and on disk, so a start shows the
/// last copy straight away instead of waiting on the network. A copy older
/// than `ttl` is still shown at once, and a fresh one fetched behind it.
async fn cached(b: &Backend, url: &str, ttl: i64) -> Result<Value> {
    let now = profiles::now_ms();
    let file = b.paths.cache().join("feeds").join(format!("{}.json", hash_of(url)));
    // Read out of the map first and the lock let go: the copy from disk is
    // put into the same map, and a guard still held over the whole expression
    // deadlocked on it.
    let in_memory = FEEDS.lock().get(url).cloned();
    let held = in_memory.or_else(|| {
        let text = std::fs::read_to_string(&file).ok()?;
        let v: Value = serde_json::from_str(&text).ok()?;
        let at = std::fs::metadata(&file).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
        FEEDS.lock().insert(url.to_string(), (at, v.clone()));
        Some((at, v))
    });
    let fetch = |url: String, file: std::path::PathBuf| async move {
        let v: Value = crate::http::get_json(&url).await?;
        FEEDS.lock().insert(url.clone(), (profiles::now_ms(), v.clone()));
        let _ = tokio::fs::create_dir_all(file.parent().unwrap()).await;
        let _ = tokio::fs::write(&file, serde_json::to_vec(&v).unwrap_or_default()).await;
        anyhow::Ok(v)
    };
    match held {
        Some((at, v)) if now - at < ttl => Ok(v),
        Some((_, v)) => {
            if FETCHING.lock().insert(url.to_string()) {
                let (u, f) = (url.to_string(), file.clone());
                tokio::spawn(async move { let _ = fetch(u.clone(), f).await; FETCHING.lock().remove(&u); });
            }
            Ok(v)
        }
        None => fetch(url.to_string(), file).await,
    }
}

/// A seeded shuffle (xorshift), so "featured" is the same all day.
fn seeded(list: Vec<Value>, seed: u32) -> Vec<Value> {
    let mut x = if seed == 0 { 1 } else { seed };
    let mut next = || { x ^= x << 13; x ^= x >> 17; x ^= x << 5; x as f64 / 4294967296.0 };
    let mut out = list;
    for i in (1..out.len()).rev() { let j = (next() * (i + 1) as f64) as usize; out.swap(i, j); }
    out
}

fn featured_seed(salt: &str) -> u32 {
    use chrono::Datelike;
    let d = chrono::Local::now();
    let mut h: u32 = (d.year() as u32).wrapping_mul(1000).wrapping_add(d.ordinal());
    for c in salt.chars() { h = h.wrapping_mul(31).wrapping_add(c as u32); }
    h
}

fn rand_below(n: u64) -> u64 { if n == 0 { 0 } else { (uuid::Uuid::new_v4().as_u128() % n as u128) as u64 } }

async fn projects(o: &Value) -> Result<Value> {
    let kind = o["kind"].as_str().unwrap_or("modpack").to_string();
    let count = num(&o["count"]).map(|n| n as usize).unwrap_or(6).clamp(1, 24);
    let sort = o["sort"].as_str().unwrap_or("follows");
    let (random, featured) = (sort == "random", sort == "featured");
    let ask = if featured { 60 } else { count };
    let provider = o["provider"].as_str().unwrap_or("modrinth");
    let pick = |mut hits: Vec<Value>| -> Vec<Value> {
        if random { hits = seeded(hits, rand_below(u32::MAX as u64) as u32); hits.truncate(count); return hits; }
        if !featured { return hits; }
        let pool = if hits.len() > count * 2 { let skip = 4.min(hits.len() - count); hits[skip..].to_vec() } else { hits };
        let mut out = seeded(pool, featured_seed(&format!("{provider}|{kind}")));
        out.truncate(count);
        out
    };
    if provider == "curseforge" {
        let class = match kind.as_str() { "modpack" => 4471, "resourcepack" => 12, "shader" => 6552, "datapack" => 6945, "plugin" => 5, _ => 6 };
        let field = match sort { "downloads" | "random" => 6, "newest" => 11, "updated" => 3, "relevance" => 1, _ => 2 };
        let mut body = json!({ "gameId": 432, "classId": class, "sortField": field, "sortOrder": "desc", "pageSize": ask, "index": 0 });
        if let Some(q) = o["query"].as_str().filter(|q| !q.is_empty()) { body["searchFilter"] = json!(q); }
        if let Some(g) = o["gameVersion"].as_str().filter(|q| !q.is_empty()) { body["gameVersion"] = json!(g); }
        if random {
            let mut probe = body.clone(); probe["pageSize"] = json!(1);
            let total = crate::curseforge::post("/search", probe).await.and_then(|d| d["pagination"]["totalCount"].as_u64()).unwrap_or(0);
            let span = total.min(10000).saturating_sub(count as u64);
            body["index"] = json!(rand_below(span));
        }
        let d = crate::curseforge::post("/search", body).await.ok_or_else(|| anyhow::anyhow!("CurseForge did not answer"))?;
        let hits: Vec<Value> = d["data"].as_array().into_iter().flatten().map(|p| json!({ "id": p["id"].to_string(), "slug": p["slug"], "title": p["name"],
            "description": p["summary"].as_str().unwrap_or(""), "icon": p["logo"]["thumbnailUrl"], "author": p["authors"][0]["name"],
            "downloads": p["downloadCount"].as_u64().unwrap_or(0), "provider": "curseforge", "kind": kind })).collect();
        return Ok(json!({ "success": true, "hits": pick(hits) }));
    }
    let mut facets = vec![vec![format!("project_type:{kind}")]];
    if let Some(g) = o["gameVersion"].as_str().filter(|q| !q.is_empty()) { facets.push(vec![format!("versions:{g}")]); }
    if let Some(l) = o["loader"].as_str().filter(|q| !q.is_empty()) { facets.push(vec![format!("categories:{}", l.to_lowercase())]); }
    for c in o["categories"].as_str().unwrap_or("").split(',').map(str::trim).filter(|c| !c.is_empty()) { facets.push(vec![format!("categories:{c}")]); }
    let index = match sort { "downloads" | "random" => "downloads", "newest" => "newest", "updated" => "updated", "relevance" => "relevance", _ => "follows" };
    let mut params = vec![("facets", serde_json::to_string(&facets)?), ("index", index.into()), ("limit", ask.to_string())];
    if let Some(q) = o["query"].as_str().filter(|q| !q.is_empty()) { params.push(("query", q.into())); }
    if random {
        let mut p1 = params.clone(); p1.retain(|x| x.0 != "limit"); p1.push(("limit", "1".into()));
        let total = crate::http::get_json::<Value>(url::Url::parse_with_params("https://api.modrinth.com/v2/search", &p1)?.as_str()).await.ok().and_then(|d| d["total_hits"].as_u64()).unwrap_or(0);
        let span = total.min(10000).saturating_sub(count as u64);
        if span > 0 { params.push(("offset", rand_below(span).to_string())); }
    }
    let d: Value = crate::http::get_json(url::Url::parse_with_params("https://api.modrinth.com/v2/search", &params)?.as_str()).await?;
    let hits: Vec<Value> = d["hits"].as_array().into_iter().flatten().map(|p| json!({ "id": p["project_id"], "slug": p["slug"], "title": p["title"],
        "description": p["description"].as_str().unwrap_or(""), "icon": p["icon_url"], "author": p["author"], "downloads": p["downloads"].as_u64().unwrap_or(0),
        "provider": "modrinth", "kind": kind })).collect();
    Ok(json!({ "success": true, "hits": pick(hits) }))
}

fn backgrounds_in_use(b: &Backend) -> Vec<std::path::PathBuf> {
    let bg = b.store.get("background").unwrap_or(Value::Null);
    let mut out = vec![];
    if let Some(f) = bg["image"]["file"].as_str() { out.push(f.into()); }
    for im in bg["images"].as_array().into_iter().flatten() { if let Some(f) = im["file"].as_str() { out.push(f.into()); } }
    out
}

pub fn prune_backgrounds(b: &Backend, keep: &[std::path::PathBuf]) {
    let dir = b.paths.data.join("background");
    let mut wanted = backgrounds_in_use(b);
    wanted.extend(keep.iter().cloned());
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if !(n.starts_with("wallpaper-") || n.starts_with("wallpaper.")) { continue; }
        if wanted.iter().any(|w| w == &e.path()) { continue; }
        let _ = std::fs::remove_file(e.path());
    }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let err = |e: anyhow::Error| json!({ "success": false, "error": e.to_string(), "items": [] });
    Ok(Some(match ch {
        "home:layout" => {
            let saved = b.store.get("homeLayout").and_then(|v| v.as_array().cloned()).filter(|a| !a.is_empty());
            let custom = saved.is_some();
            let layout: Vec<Value> = saved.unwrap_or_else(default_layout).into_iter().map(|seg| {
                let mut full = defaults(seg["type"].as_str().unwrap_or(""));
                for (k, v) in seg.as_object().into_iter().flatten() { full.insert(k.clone(), v.clone()); }
                let mut full = Value::Object(full);
                if num(&full["w"]).map(|w| w <= 12.0).unwrap_or(false) { full["w"] = json!((num(&full["w"]).unwrap() / 12.0 * 100.0).round() as i64); }
                full["w"] = json!(clamp_w(&full["w"]));
                full["scale"] = json!(clamp_scale(&full["scale"]));
                full
            }).collect();
            json!({ "success": true, "types": types().into_iter().map(|mut t| { t["rows"] = json!(rows_for(t["type"].as_str().unwrap_or(""))); t }).collect::<Vec<_>>(),
                "columns": COLUMNS, "unit": UNIT, "custom": custom, "layout": place_grid(layout) })
        }
        "home:setLayout" => {
            let Some(layout) = o["layout"].as_array() else { return Ok(Some(json!({ "success": false, "error": "That is not a layout" }))) };
            let ts = types();
            let clean: Vec<Value> = layout.iter().filter(|seg| ts.iter().any(|t| t["type"] == seg["type"])).take(40).enumerate().map(|(i, seg)| {
                let t = seg["type"].as_str().unwrap_or("");
                let spec = ts.iter().find(|x| x["type"] == t).unwrap();
                let mut allowed: Vec<String> = ["id", "type", "w", "h", "scale", "x", "y", "valign"].iter().map(|x| x.to_string()).collect();
                allowed.extend(spec["options"].as_array().into_iter().flatten().filter_map(|o| o["id"].as_str().map(String::from)));
                let mut out = Map::new();
                for (k, v) in seg.as_object().into_iter().flatten() { if allowed.contains(k) { out.insert(k.clone(), v.clone()); } }
                out.insert("type".into(), json!(t));
                let id = match &seg["id"] { Value::String(s) if !s.is_empty() => s.clone(), Value::Null => format!("{t}-{i}"), v => v.to_string() };
                out.insert("id".into(), json!(id.chars().take(64).collect::<String>()));
                out.insert("w".into(), json!(clamp_w(&seg["w"]))); out.insert("h".into(), json!(clamp_h(&seg["h"], t)));
                out.insert("scale".into(), json!(clamp_scale(&seg["scale"]))); out.insert("x".into(), json!(clamp_x(&seg["x"])));
                out.insert("y".into(), json!(clamp_y(&seg["y"]))); out.insert("valign".into(), json!(clamp_valign(&seg["valign"])));
                Value::Object(out)
            }).collect();
            let tidied = tidy(clean);
            b.store.set("homeLayout", json!(tidied))?;
            b.emit.emit("home-layout-changed", json!(tidied));
            json!({ "success": true, "layout": tidied })
        }
        "home:resetLayout" => {
            b.store.set("homeLayout", Value::Null)?;
            b.emit.emit("home-layout-changed", json!(default_layout()));
            json!({ "success": true, "layout": default_layout() })
        }
        "home:projects" => projects(&o).await.unwrap_or_else(|e| json!({ "success": false, "error": e.to_string(), "hits": [] })),
        "home:patchnotes" => match cached(b, "https://launchercontent.mojang.com/v2/javaPatchNotes.json", 3_600_000).await {
            Ok(d) => {
                let want = num(&o["count"]).map(|n| n as usize).unwrap_or(4).clamp(1, 20);
                let too = o["releasesToo"].as_bool().unwrap_or(true);
                json!({ "success": true, "items": d["entries"].as_array().into_iter().flatten().filter(|e| too || !e["type"].as_str().unwrap_or("").eq_ignore_ascii_case("release")).take(want).map(|e| {
                    let v = e["version"].as_str().unwrap_or("").trim().to_string();
                    let url = if v.is_empty() { Value::Null } else { json!(format!("https://www.minecraft.net/en-us/article/{}{}", if e["type"].as_str().unwrap_or("").eq_ignore_ascii_case("release") { "minecraft-java-edition-" } else { "minecraft-" }, v.replace('.', "-").to_lowercase())) };
                    json!({ "id": if e["version"].is_null() { e["id"].clone() } else { e["version"].clone() }, "title": if e["title"].is_null() { e["version"].clone() } else { e["title"].clone() },
                        "type": e["type"].as_str().unwrap_or(""), "at": e["date"], "image": mojang_image(b, &e["image"]), "body": e["shortText"].as_str().unwrap_or("").trim(), "url": url })
                }).collect::<Vec<_>>() })
            }
            Err(e) => err(e),
        },
        "home:mcnews" => match cached(b, "https://launchercontent.mojang.com/v2/news.json", 3_600_000).await {
            Ok(d) => {
                let want = num(&o["count"]).map(|n| n as usize).unwrap_or(4).clamp(1, 20);
                let cat = o["category"].as_str().unwrap_or("").trim().to_lowercase();
                let all = d["entries"].as_array().cloned().unwrap_or_default();
                let mut cats: Vec<String> = vec![];
                for e in &all { let c = e["category"].as_str().unwrap_or("").trim().to_string(); if !c.is_empty() && !cats.contains(&c) { cats.push(c); } }
                json!({ "success": true, "categories": cats, "items": all.iter().filter(|e| cat.is_empty() || e["category"].as_str().unwrap_or("").to_lowercase() == cat).take(want).map(|e| {
                    let more = e["readMoreLink"].as_str().map(|l| if l.starts_with("http") { l.to_string() } else { format!("https://www.minecraft.net{l}") });
                    json!({ "id": if e["id"].is_null() { e["title"].clone() } else { e["id"].clone() }, "title": e["title"].as_str().unwrap_or(""), "body": e["text"].as_str().unwrap_or("").trim(),
                        "tag": if e["tag"].is_null() { e["category"].clone() } else { e["tag"].clone() }, "at": e["date"],
                        "image": mojang_image(b, if e["newsPageImage"].is_null() { &e["image"] } else { &e["newsPageImage"] }), "url": more })
                }).collect::<Vec<_>>() })
            }
            Err(e) => err(e),
        },
        "home:snapshots" => match cached(b, crate::versions::MANIFEST_URL, 300_000).await {
            Ok(m) => {
                let want = num(&o["count"]).map(|n| n as usize).unwrap_or(4).clamp(1, 20);
                let too = o["releasesToo"].as_bool().unwrap_or(true);
                json!({ "success": true, "latest": m["latest"], "items": m["versions"].as_array().into_iter().flatten().filter(|v| too || v["type"] != "release").take(want).map(|v| json!({
                    "id": v["id"], "type": v["type"], "at": if v["releaseTime"].is_null() { v["time"].clone() } else { v["releaseTime"].clone() },
                    "latest": v["id"] == m["latest"]["snapshot"] || v["id"] == m["latest"]["release"] })).collect::<Vec<_>>() })
            }
            Err(_) => json!({ "success": false, "error": "The version list could not be read", "items": [] }),
        },
        "home:news" => match cached(b, "https://api.github.com/repos/tggamesyt/redstone-launcher/releases?per_page=20", 900_000).await {
            Ok(list) => {
                let want = num(&o["count"]).map(|n| n as usize).unwrap_or(3).clamp(1, 20);
                json!({ "success": true, "items": list.as_array().into_iter().flatten().take(want).map(|r| json!({
                    "version": if r["tag_name"].is_null() { r["name"].clone() } else { r["tag_name"].clone() }, "title": if r["name"].is_null() { r["tag_name"].clone() } else { r["name"].clone() },
                    "at": if r["published_at"].is_null() { r["created_at"].clone() } else { r["published_at"].clone() },
                    "body": r["body"].as_str().unwrap_or("").chars().take(4000).collect::<String>(), "url": r["html_url"], "prerelease": r["prerelease"].as_bool().unwrap_or(false) })).collect::<Vec<_>>() })
            }
            Err(e) => err(e),
        },
        "instance-for-project" => {
            let want_id = match &o["id"] { Value::Null => String::new(), v => s(v) };
            let slug = o["slug"].as_str().unwrap_or("").to_lowercase();
            let named = o["title"].as_str().unwrap_or("").trim().to_lowercase();
            let hit = profiles::sorted(&b.paths).await.into_iter().find(|p| {
                if !want_id.is_empty() && (s(&p["projectId"]) == want_id || s(&p["serverProjectId"]) == want_id) { return true; }
                if !slug.is_empty() && s(&p["projectId"]).to_lowercase() == slug { return true; }
                !named.is_empty() && (p["modpackName"].as_str().unwrap_or("").trim().to_lowercase() == named || p["name"].as_str().unwrap_or("").trim().to_lowercase() == named)
            });
            json!({ "success": true, "profileId": hit.map(|h| h["id"].clone()) })
        }
        "home:pickMedia" | "bg:pickImage" => {
            let media = ch == "home:pickMedia";
            let exts: &[&str] = if media { &["png", "jpg", "jpeg", "gif", "webp", "avif", "mp4", "webm", "ogv"] } else { &["png", "jpg", "jpeg", "webp", "gif", "bmp", "avif"] };
            let picked = b.ui.pick(if media { "Choose a picture or video" } else { "Choose a background picture" }, &crate::ui::filters(&[(if media { "Pictures and video" } else { "Images" }, exts)]), false, false);
            let Some(src) = picked.into_iter().next() else { return Ok(Some(json!({ "canceled": true }))) };
            let limit = if media { 256 } else { 64 } * 1024 * 1024;
            if std::fs::metadata(&src).map(|m| m.len()).unwrap_or(0) > limit { return Ok(Some(json!({ "error": format!("That file is too big (over {} MB).", limit / 1024 / 1024) }))); }
            let ext = src.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or(".png".into());
            let dir = b.paths.data.join(if media { "home-media" } else { "background" });
            std::fs::create_dir_all(&dir)?;
            let dest = if media { dir.join(format!("{}{ext}", uuid::Uuid::new_v4())) } else { dir.join(format!("wallpaper-{}-{}{ext}", profiles::now_ms(), rand_below(1 << 20))) };
            std::fs::copy(&src, &dest)?;
            if !media { prune_backgrounds(b, &[dest.clone()]); }
            json!({ "file": dest, "url": crate::paths::file_url(&dest), "name": src.file_name().map(|n| n.to_string_lossy().into_owned()) })
        }
        "pick-image" => {
            let picked = b.ui.pick(o["title"].as_str().unwrap_or("Choose an image"), &crate::ui::filters(&[("Images", &["png", "jpg", "jpeg", "webp", "gif", "bmp"])]), false, false);
            let Some(p) = picked.into_iter().next() else { return Ok(Some(json!({ "canceled": true }))) };
            let bytes = std::fs::read(&p)?;
            if bytes.len() > 32 * 1024 * 1024 { return Ok(Some(json!({ "error": "That image is too big." }))); }
            let mime = match p.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() { Some("jpg" | "jpeg") => "image/jpeg", Some("webp") => "image/webp", Some("gif") => "image/gif", Some("bmp") => "image/bmp", _ => "image/png" };
            json!({ "dataUrl": format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)), "name": p.file_name().map(|n| n.to_string_lossy().into_owned()) })
        }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn grid() {
        // An old wrapping layout becomes rows; overlaps move down.
        let placed = place_grid(vec![json!({ "type": "greeting", "w": 60 }), json!({ "type": "clock", "w": 60 })]);
        assert_eq!((placed[0]["x"].as_i64(), placed[0]["y"].as_i64(), placed[1]["x"].as_i64(), placed[1]["y"].as_i64()), (Some(0), Some(0), Some(0), Some(3)));
        let t = tidy(vec![json!({ "type": "clock", "x": 0, "y": 0, "w": 50, "h": 5 }), json!({ "type": "clock", "x": 10, "y": 2, "w": 50, "h": 5 })]);
        assert_eq!(t[1]["y"], 5);
        assert_eq!(types().len(), 12);
    }
}
