//! Themes: every setting that decides how the launcher looks, saved under a
//! name (themes.json), exported as a file and imported again. A theme can
//! carry its background pictures as bytes, which are written out under new
//! names where it is applied. A shared theme names its author, signed by the
//! relay over the author and the theme's hash together; the relay's public
//! key is remembered so a theme can be checked offline.
//! Ported from backend/main.js ("Themes: saving, sharing and the app's icon").

use base64::Engine;
use serde_json::{json, Map, Value};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

pub const FIELDS: [&str; 13] = ["baseColor", "secondaryColor", "thirdColor", "autoThird", "textColor", "font", "systemFont", "customFontFile",
    "customFontName", "gameFontFile", "gameFontVersion", "borderRadius", "themeBrightness"];
/// What a theme may also carry, each ticked when saved: (flag, setting).
pub const OPTIONAL: [(&str, &str); 3] = [("background", "background"), ("layout", "homeLayout"), ("blur", "interfaceBlur")];
const WALLPAPER_MAX: u64 = 12 * 1024 * 1024;

pub fn all_fields() -> Vec<&'static str> { FIELDS.iter().copied().chain(OPTIONAL.iter().map(|x| x.1)).collect() }

pub fn include_with_defaults(inc: &Value) -> Value {
    let mut d = json!({ "background": true, "layout": false, "wallpaper": false, "blur": true });
    for (k, v) in inc.as_object().into_iter().flatten() { d[k] = v.clone(); }
    d
}

fn file(data: &Path) -> PathBuf { data.join("themes.json") }
pub fn load(data: &Path) -> Vec<Value> { std::fs::read_to_string(file(data)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
pub fn save(data: &Path, list: &[Value]) -> bool { serde_json::to_string_pretty(list).ok().map(|t| std::fs::write(file(data), t).is_ok()).unwrap_or(false) }

/// The theme as it is now, and nothing else.
pub fn current(settings: &Value, inc: &Value) -> Value {
    let mut out = Map::new();
    for k in FIELDS { out.insert(k.into(), settings.get(k).cloned().unwrap_or(Value::Null)); }
    for (flag, key) in OPTIONAL { if inc[flag] == true { out.insert(key.into(), settings.get(key).cloned().unwrap_or(Value::Null)); } }
    Value::Object(out)
}

/// The background pictures, top first, as bytes; Err(MB) when they are too big.
pub fn current_wallpapers(settings: &Value) -> Result<Option<Vec<Value>>, u64> {
    let bg = &settings["background"];
    let has = |im: &&Value| im["file"].is_string();
    let list: Vec<Value> = if bg["images"].as_array().map(|a| a.iter().any(|i| has(&i))).unwrap_or(false) { bg["images"].as_array().unwrap().clone() } else { vec![bg["image"].clone()] };
    let (mut out, mut total) = (vec![], 0u64);
    for im in list.iter().filter(has) {
        let f = PathBuf::from(im["file"].as_str().unwrap());
        let Ok(m) = std::fs::metadata(&f) else { continue };
        total += m.len();
        if total > WALLPAPER_MAX { return Err((total as f64 / 1048576.0).round() as u64); }
        let Ok(b) = std::fs::read(&f) else { continue };
        out.push(json!({ "ext": f.extension().map(|e| format!(".{}", e.to_string_lossy().to_lowercase())).unwrap_or(".png".into()),
            "name": f.file_name().map(|n| n.to_string_lossy().into_owned()), "fit": im["fit"].as_str().unwrap_or("cover"),
            "data": base64::engine::general_purpose::STANDARD.encode(b) }));
    }
    Ok((!out.is_empty()).then_some(out))
}

/// The pictures out of a theme file somebody else wrote, field by field.
pub fn read_wallpapers(f: &Value) -> Vec<Value> {
    let raw = if f["wallpapers"].as_array().map(|a| !a.is_empty()).unwrap_or(false) { f["wallpapers"].as_array().unwrap().clone() } else if f["wallpaper"].is_object() { vec![f["wallpaper"].clone()] } else { vec![] };
    let mut total = 0usize;
    let mut out = vec![];
    for w in raw {
        let Some(d) = w["data"].as_str() else { continue };
        total += d.len();
        if total as u64 >= WALLPAPER_MAX * 2 { break; }
        out.push(json!({ "ext": w["ext"].as_str().unwrap_or(".png"), "name": w["name"].as_str().unwrap_or("wallpaper"), "fit": w["fit"].as_str().unwrap_or("cover"), "data": d }));
    }
    out
}

static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// A wallpaper file name nothing else has.
pub fn fresh_wallpaper(dir: &Path, ext: &str) -> PathBuf {
    loop {
        let n = SEQ.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let p = dir.join(format!("wallpaper-{}-{}{ext}", radix36(crate::profiles::now_ms() as u64), radix36(n)));
        if !p.exists() { return p; }
    }
}
fn radix36(mut n: u64) -> String {
    if n == 0 { return "0".into(); }
    let mut s = vec![];
    while n > 0 { s.push(std::char::from_digit((n % 36) as u32, 36).unwrap()); n /= 36; }
    s.iter().rev().collect()
}

fn place(data: &Path, w: &Value) -> Option<PathBuf> {
    let ext = w["ext"].as_str().filter(|e| regex::Regex::new(r"^\.[a-z0-9]{2,5}$").unwrap().is_match(e)).unwrap_or(".png");
    let dir = data.join("background");
    std::fs::create_dir_all(&dir).ok()?;
    let dest = fresh_wallpaper(&dir, ext);
    std::fs::write(&dest, base64::engine::general_purpose::STANDARD.decode(w["data"].as_str()?).ok()?).ok()?;
    Some(dest)
}

/// The theme's background, pointed at its own pictures written out here.
pub fn with_carried(data: &Path, background: &Value, theme: &Value) -> Value {
    if background.is_null() { return background.clone(); }
    let carried = read_wallpapers(theme);
    let placed: Vec<(PathBuf, String)> = carried.iter().filter_map(|w| place(data, w).map(|p| (p, w["fit"].as_str().unwrap_or("cover").to_string()))).collect();
    if placed.is_empty() { return background.clone(); }
    let first = background["images"].get(0).cloned().filter(|v| v.is_object()).or(Some(background["image"].clone()).filter(|v| v.is_object())).unwrap_or(json!({}));
    let images: Vec<Value> = placed.iter().map(|(p, fit)| { let mut im = first.clone(); im["file"] = json!(p); im["url"] = Value::Null; im["fit"] = json!(fit); im }).collect();
    let mut bg = background.clone();
    bg["image"] = images[0].clone();
    bg["images"] = json!(images);
    bg
}

/// JSON with every object's keys in order, as the signature is over.
pub fn canonical(v: &Value) -> String {
    match v {
        Value::Array(a) => format!("[{}]", a.iter().map(canonical).collect::<Vec<_>>().join(",")),
        Value::Object(m) => {
            let mut keys: Vec<&String> = m.keys().collect();
            keys.sort();
            format!("{{{}}}", keys.iter().map(|k| format!("{}:{}", serde_json::to_string(k).unwrap(), canonical(&m[*k]))).collect::<Vec<_>>().join(","))
        }
        x => serde_json::to_string(x).unwrap(),
    }
}
pub fn hash(theme: &Value) -> String { hex::encode(Sha256::digest(canonical(theme).as_bytes())) }

/// Does a theme file's author hold up against the relay's key?
pub fn verify(file: &Value, public_key_pem: Option<&str>) -> (bool, Option<String>) {
    use ed25519_dalek::pkcs8::DecodePublicKey;
    let a = &file["author"];
    if !a["signature"].is_string() { return (false, Some("It does not say who made it.".into())); }
    let Some(pem) = public_key_pem else { return (false, Some("The signing key could not be fetched — try again online.".into())) };
    let h = hash(&file["theme"]);
    if Some(h.as_str()) != a["hash"].as_str() { return (false, Some("The theme has been changed since it was signed.".into())); }
    let msg = format!("redstone-theme:v1\n{}\n{}\n{h}", crate::ipc::s(&a["uuid"]), crate::ipc::s(&a["name"]));
    let r = (|| -> Result<bool, String> {
        let key = ed25519_dalek::VerifyingKey::from_public_key_pem(pem).map_err(|e| e.to_string())?;
        let sig = base64::engine::general_purpose::STANDARD.decode(a["signature"].as_str().unwrap()).map_err(|e| e.to_string())?;
        let sig = ed25519_dalek::Signature::from_slice(&sig).map_err(|e| e.to_string())?;
        Ok(key.verify_strict(msg.as_bytes(), &sig).is_ok())
    })();
    match r {
        Ok(true) => (true, None),
        Ok(false) => (false, Some("The name on it is not the one it was signed with.".into())),
        Err(e) => (false, Some(e)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn canonical_and_signature() {
        assert_eq!(canonical(&json!({ "b": 1, "a": [true, null, "x"] })), r#"{"a":[true,null,"x"],"b":1}"#);
        // A key made here; signing as the relay does, over the same message.
        use ed25519_dalek::{Signer, SigningKey, pkcs8::EncodePublicKey};
        let sk = SigningKey::from_bytes(&[7u8; 32]);
        let pem = sk.verifying_key().to_public_key_pem(Default::default()).unwrap();
        let theme = json!({ "baseColor": "#ff0000" });
        let msg = format!("redstone-theme:v1\nu\nN\n{}", hash(&theme));
        let sig = base64::engine::general_purpose::STANDARD.encode(sk.sign(msg.as_bytes()).to_bytes());
        let f = json!({ "theme": theme, "author": { "uuid": "u", "name": "N", "hash": hash(&json!({ "baseColor": "#ff0000" })), "signature": sig } });
        assert_eq!(verify(&f, Some(&pem)), (true, None));
        let mut bad = f.clone(); bad["author"]["name"] = json!("M");
        assert!(!verify(&bad, Some(&pem)).0);
    }
}
