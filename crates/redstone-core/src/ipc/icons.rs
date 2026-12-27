//! Pictures for the pages: a project's icon and gallery from Modrinth or
//! CurseForge, a cached file as a data: URL, square thumbnails of icons, the
//! renders the pages hand back to be kept (model thumbnails, version icons).

use super::{arg, s, Backend};
use anyhow::Result;
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Raised whenever what a render looks like changes, so old cached ones stop matching.
pub const RENDER_GENERATION: u32 = 2;

#[derive(Default)]
pub struct State {
    images: Mutex<HashMap<String, (i64, Vec<Value>)>>,
    thumbs: Mutex<HashMap<String, String>>,
    swept: Mutex<std::collections::HashSet<String>>,
}

fn b64() -> base64::engine::GeneralPurpose { base64::engine::general_purpose::STANDARD }
fn safe(key: &str, n: usize) -> String { regex::Regex::new(r"[^\w.\-]").unwrap().replace_all(key, "_").chars().take(n).collect() }
pub fn cache_file(b: &Backend, bucket: &str, key: &str, ext: &str) -> PathBuf { b.paths.data.join("cache").join(bucket).join(format!("{}{ext}", safe(key, 160))) }
pub fn thumb_file(b: &Backend, key: &str) -> PathBuf { b.paths.data.join("cache/model-thumbs").join(format!("{}.g{RENDER_GENERATION}.png", safe(key, 180))) }
pub fn version_icon_file(b: &Backend, version: &str) -> PathBuf { b.paths.data.join("cache/version-icons").join(format!("{}.g{RENDER_GENERATION}.png", safe(version, usize::MAX))) }

/// Drops renders of an older generation, once per run.
pub fn sweep(b: &Backend, dir: &str) {
    if !b.icons.swept.lock().insert(dir.to_string()) { return; }
    let keep = format!(".g{RENDER_GENERATION}.png");
    for e in std::fs::read_dir(b.paths.data.join("cache").join(dir)).into_iter().flatten().flatten() {
        if !e.file_name().to_string_lossy().ends_with(&keep) { let _ = std::fs::remove_file(e.path()); }
    }
}

fn png_data_url(buf: &[u8]) -> String { format!("data:image/png;base64,{}", b64().encode(buf)) }

/// Only files under the launcher's own folder.
fn ours(b: &Backend, p: &str) -> Option<PathBuf> {
    let p = std::path::absolute(crate::paths::path_from_file_url(p).unwrap_or_else(|| PathBuf::from(p))).ok()?;
    let data = std::path::absolute(&b.paths.data).ok()?;
    (p.starts_with(&data) && !p.components().any(|c| c == std::path::Component::ParentDir)).then_some(p)
}

async fn modrinth_images(id: &str) -> Vec<Value> {
    let Ok(p) = crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/project/{}", urlencoding::encode(id))).await else { return vec![] };
    let mut out = vec![];
    if let Some(u) = p["icon_url"].as_str() { out.push(json!({ "url": u, "kind": "icon", "title": "Modrinth icon", "source": "modrinth" })); }
    for g in p["gallery"].as_array().into_iter().flatten() {
        let Some(u) = g["url"].as_str() else { continue };
        let featured = g["featured"] == true;
        out.push(json!({ "url": u, "kind": if featured { "banner" } else { "gallery" }, "title": g["title"].as_str().filter(|t| !t.is_empty()).unwrap_or(if featured { "Featured image" } else { "Gallery" }), "source": "modrinth" }));
    }
    out
}
async fn curse_images(id: &str) -> Vec<Value> {
    let Ok(r) = crate::http::CLIENT.get(format!("{}/mods?modId={}", crate::content::WORKER_URL, urlencoding::encode(id))).header("Accept", "application/json").send().await else { return vec![] };
    let Ok(j) = r.json::<Value>().await else { return vec![] };
    let p = &j["data"];
    let mut out = vec![];
    if let Some(u) = p["logo"]["url"].as_str() { out.push(json!({ "url": u, "kind": "icon", "title": "CurseForge logo", "source": "curseforge" })); }
    for x in p["screenshots"].as_array().into_iter().flatten() {
        if let Some(u) = x["url"].as_str() { out.push(json!({ "url": u, "kind": "gallery", "title": x["title"].as_str().filter(|t| !t.is_empty()).unwrap_or("Screenshot"), "source": "curseforge" })); }
    }
    out
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "project:images" => {
            let mut images = vec![];
            for (k, id) in [("m", s(&o["modrinthId"])), ("c", s(&o["curseId"]))] {
                if id.is_empty() { continue; }
                let key = format!("{k}:{id}");
                let held = b.icons.images.lock().get(&key).cloned();
                if let Some((at, imgs)) = held.filter(|h| crate::profiles::now_ms() - h.0 < 6 * 3600 * 1000) { let _ = at; images.extend(imgs); continue; }
                let got = if k == "m" { modrinth_images(&id).await } else { curse_images(&id).await };
                b.icons.images.lock().insert(key, (crate::profiles::now_ms(), got.clone()));
                images.extend(got);
            }
            let mut seen = std::collections::HashSet::new();
            json!({ "images": images.into_iter().filter(|i| seen.insert(s(&i["url"]))).collect::<Vec<_>>() })
        }
        "icon:dataUrl" => {
            let src = s(&o["filePath"]);
            // A picture from the internet (the wiki's banners and panoramas, a
            // mod's icon or gallery): the page can show it but not read it back,
            // so framing it gave a canvas that would not export. Fetched here
            // and handed over as data.
            // Checked after the launcher's own files: on Windows their
            // addresses (http://asset.localhost/...) start with http too.
            if ours(b, &src).is_none() && (src.starts_with("https://") || src.starts_with("http://")) {
                let Ok(r) = crate::http::CLIENT.get(&src).send().await else { return Ok(Some(Value::Null)) };
                if !r.status().is_success() { return Ok(Some(Value::Null)) }
                let mime = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("").split(';').next().unwrap_or("").trim().to_string();
                let Ok(buf) = r.bytes().await else { return Ok(Some(Value::Null)) };
                if buf.len() > 16 * 1024 * 1024 { return Ok(Some(Value::Null)) }
                let mime = if mime.starts_with("image/") { mime } else {
                    match image::guess_format(&buf) { Ok(image::ImageFormat::Jpeg) => "image/jpeg".into(), Ok(image::ImageFormat::WebP) => "image/webp".into(), Ok(image::ImageFormat::Gif) => "image/gif".into(), Ok(image::ImageFormat::Png) => "image/png".into(), _ => return Ok(Some(Value::Null)) }
                };
                return Ok(Some(json!(format!("data:{mime};base64,{}", b64().encode(&buf)))));
            }
            let Some(p) = ours(b, &src) else { return Ok(Some(Value::Null)) };
            match std::fs::read(&p) {
                Ok(buf) if buf.len() <= 4 * 1024 * 1024 => {
                    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let mime = match ext.as_str() { "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", _ => "image/png" };
                    json!(format!("data:{mime};base64,{}", b64().encode(buf)))
                }
                _ => Value::Null,
            }
        }
        "icon:thumb" => {
            let Some(p) = ours(b, &s(&o["filePath"])) else { return Ok(Some(Value::Null)) };
            let px = o["size"].as_f64().unwrap_or(96.0).clamp(32.0, 512.0) as u32;
            let Ok(m) = std::fs::metadata(&p) else { return Ok(Some(Value::Null)) };
            let mt = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
            let key = format!("{}:{px}:{mt}:{}", p.display(), m.len());
            if let Some(u) = b.icons.thumbs.lock().get(&key).cloned() { return Ok(Some(json!(u))); }
            let f = cache_file(b, "icon-thumbs", &key, ".png");
            let url = if let Ok(buf) = std::fs::read(&f) { png_data_url(&buf) } else {
                let p2 = p.clone();
                let Ok(Ok(buf)) = tokio::task::spawn_blocking(move || -> Result<Vec<u8>> {
                    let img = image::open(&p2)?.resize_to_fill(px, px, image::imageops::FilterType::Lanczos3);
                    let mut c = std::io::Cursor::new(Vec::new());
                    img.write_to(&mut c, image::ImageFormat::Png)?;
                    Ok(c.into_inner())
                }).await else { return Ok(Some(Value::Null)) };
                let _ = std::fs::create_dir_all(f.parent().unwrap());
                let _ = std::fs::write(&f, &buf);
                png_data_url(&buf)
            };
            let mut t = b.icons.thumbs.lock();
            if t.len() > 400 { t.clear(); }
            t.insert(key, url.clone());
            json!(url)
        }
        "model:thumbs" => {
            sweep(b, "model-thumbs");
            let mut out = serde_json::Map::new();
            for k in o["keys"].as_array().into_iter().flatten().take(400) {
                let k = s(k);
                out.insert(k.clone(), std::fs::read(thumb_file(b, &k)).ok().map(|x| json!(png_data_url(&x))).unwrap_or(Value::Null));
            }
            Value::Object(out)
        }
        "model:thumbPut" => {
            let key = s(&o["key"]);
            match data_png(&s(&o["dataUrl"])) {
                Some(buf) if !key.is_empty() => json!({ "success": write(&thumb_file(b, &key), &buf) }),
                _ => json!({ "success": false }),
            }
        }
        "icon:storeVersionIcon" => match data_png(&s(&o["dataUrl"])) {
            Some(buf) => json!({ "success": write(&version_icon_file(b, &s(&o["version"])), &buf) }),
            None => json!({ "success": false }),
        },
        _ => return Ok(None),
    }))
}

fn data_png(u: &str) -> Option<Vec<u8>> { b64().decode(u.strip_prefix("data:image/png;base64,")?).ok() }
fn write(f: &Path, b: &[u8]) -> bool { f.parent().map(|p| std::fs::create_dir_all(p).is_ok()).unwrap_or(false) && std::fs::write(f, b).is_ok() }
