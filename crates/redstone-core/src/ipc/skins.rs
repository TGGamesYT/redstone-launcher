//! Heads, skins and capes: the head of any player, the skin sheet for the
//! renders, the default skins, an offline account's own skin, the account's
//! Mojang profile (skins, capes, uploads), the local skin library, the
//! in-game friends list, and the skin creator and gallery.
//!
//! The library's sync between computers is in ipc/relay.rs (skins:cloudSync).

use super::{arg, s, Backend};
use crate::{accounts, skinlib};
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::sync::Arc;

const SERVICES: &str = "https://api.minecraftservices.com";
const STARLIGHT: &str = "https://starlightskins.lunareclipse.studio";
const BROWSE_TERMS: [&str; 12] = ["popular", "aesthetic", "boy", "girl", "anime", "knight", "ninja", "cute", "cool", "dark", "hoodie", "gamer"];
const STARLIGHT_ORDER: [&str; 57] = [
    "base_texture", "base_color", "skin_type", "eyes_alignment", "eyes_texture", "eyes_color", "eyes_color_secondary",
    "hair_style_texture", "hair_style_color", "face_item_texture", "face_item_color", "top_texture", "top_color",
    "top_designs_texture", "top_designs_color", "bottom_texture", "bottom_color", "footwear_texture", "footwear_color",
    "outerwear_texture", "outerwear_color", "eyebrow_texture", "eyebrow_color", "headwear_texture", "headwear_color",
    "mouth_alignment", "mouth_texture", "mouth_color", "facial_hair_texture", "facial_hair_color", "socks_texture", "socks_color",
    "gloves_texture", "gloves_color", "top_color_secondary", "outerwear_color_secondary", "bottom_color_secondary",
    "socks_color_secondary", "gloves_color_secondary", "footwear_color_secondary", "ears_texture", "ears_color",
    "ears_color_secondary", "base_color_secondary", "makeup_texture", "makeup_color", "makeup_color_secondary",
    "headwear_color_secondary", "hair_style_color_secondary", "hair_extension_front_texture", "hair_extension_back_texture",
    "hair_texture", "hair_pattern_texture", "face_item_color_secondary", "middlewear_texture", "middlewear_color", "middlewear_color_secondary",
];
const BLOCK_WORDS: &[&str] = &[
    "nazi", "nazis", "hitler", "adolf", "swastika", "hakenkreuz", "ss officer", "schutzstaffel",
    "thirdreich", "third reich", "reich", "wehrmacht", "gestapo", "kkk", "klan", "confederate",
    "holocaust", "auschwitz", "genocide", "fascist", "fascism", "whitepower", "white power",
    "heilhitler", "heil hitler", "sieg heil", "1488", "aryan", "skinhead",
    "nigger", "nigga", "niger", "n1gger", "n1gga", "negro", "faggot", "fag", "f4ggot",
    "tranny", "retard", "retarded", "chink", "spic", "kike", "wetback", "coon", "gypsy",
    "paki", "raghead", "towelhead", "beaner", "gook",
    "nude", "naked", "nsfw", "porn", "porno", "hentai", "sex", "sexy", "boobs", "tits",
    "titties", "nipple", "nipples", "penis", "dick", "cock", "vagina", "pussy", "cum",
    "orgasm", "masturbat", "fetish", "bdsm", "stripper", "hooker", "prostitute", "onlyfans",
    "rule34", "r34", "loli", "shota", "furry porn", "yiff",
    "suicide", "kill yourself", "kys", "selfharm", "self harm", "gore", "beheading",
];
const BLOCK_SUBSTRINGS: [&str; 8] = ["swastik", "hakenkreuz", "nazi", "hitler", "n1gg", "nigg", "hentai", "rule34"];

/// Names and search terms that are not shown or searched for. It reads what
/// people NAME things; the pixels are screened separately.
pub fn text_blocked(text: &str) -> bool {
    let t = text.to_lowercase();
    if t.is_empty() { return false; }
    if BLOCK_SUBSTRINGS.iter().any(|s| t.contains(s)) { return true; }
    let words: std::collections::HashSet<&str> = t.split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit()).filter(|w| !w.is_empty()).collect();
    BLOCK_WORDS.iter().any(|w| if w.contains(' ') { t.contains(w) } else { words.contains(w) })
}

/// What this module keeps between calls.
#[derive(Default)]
pub struct State {
    /// The selected account's Mojang profile, for five minutes.
    profile: Mutex<HashMap<String, (i64, Value)>>,
    /// Friends answers (key: account|endpoint), and how long Mojang said to wait.
    friends: Mutex<HashMap<String, (i64, Value)>>,
    friends_wait: Mutex<HashMap<String, i64>>,
    /// MineSkin texture URL -> (verdict, variant).
    screened: Mutex<HashMap<String, (Option<&'static str>, Option<&'static str>)>>,
    starlight: Mutex<Option<Value>>,
}

/// JavaScript's !!v.
fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().map(|x| x != 0.0 && !x.is_nan()).unwrap_or(false), Value::String(s) => !s.is_empty(), _ => true }
}

fn now() -> i64 { crate::profiles::now_ms() }
fn b64() -> base64::engine::GeneralPurpose { base64::engine::general_purpose::STANDARD }
fn pooling(b: &Backend) -> bool { b.settings()["poolSkinsAcrossAccounts"] == true }
fn textures(b: &Backend) -> std::path::PathBuf { b.paths.data.join("textures") }

/// A signed-in account's token, refreshed when due. None: the selected one.
async fn token(b: &Backend, id: Option<&Value>) -> Result<String> {
    let id = match id { Some(v) if !v.is_null() => v.clone(), _ => b.store.get("selectedPlayerId").unwrap_or(Value::Null) };
    let p = accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id)).ok_or_else(|| anyhow!("No account selected"))?;
    let p = accounts::refresh(&b.paths, &p["id"], false).await.unwrap_or(p);
    if p["needsReauth"] == true { bail!("This account's sign-in has expired — sign in again to use it"); }
    match p.pointer("/auth/access_token").and_then(|v| v.as_str()) {
        Some(t) if !t.is_empty() && t != "0" => Ok(t.to_string()),
        _ => bail!("This account has no valid session — please sign in again"),
    }
}

async fn http_error(r: reqwest::Response) -> String {
    let st = r.status().as_u16();
    let body = r.text().await.unwrap_or_default();
    let body = serde_json::from_str::<Value>(&body).ok().and_then(|j| ["errorMessage", "error", "message"].iter().find_map(|k| j[k].as_str().map(String::from))).unwrap_or(body);
    if st == 429 { return "Minecraft is rate-limiting skin changes — wait a moment and try again".into(); }
    format!("Minecraft returned HTTP {st}{}", if body.is_empty() { String::new() } else { format!(": {body}") })
}

/// After a skin or cape change from here: the heads learn the new texture
/// (and cape) from the account itself, and every page redraws them -- the
/// home page's player render included, which reads the same memory.
async fn heads_follow(b: &Arc<Backend>, said: Option<(String, bool)>) {
    let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    if let Some(p) = accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id)) {
        let uuid = p.pointer("/auth/uuid").and_then(|v| v.as_str()).unwrap_or("").replace('-', "").to_lowercase();
        if uuid.len() == 32 {
            let (now_is, cape) = match said {
                Some(x) => (Some(x), None),
                None => match p.pointer("/auth/access_token").and_then(|v| v.as_str()) {
                    Some(t) => match crate::heads::profile_from_services(t).await {
                        Some(v) => (v["hash"].as_str().map(|h| (h.to_string(), v["slim"] == true)), Some(v["cape"].as_str().map(String::from))),
                        None => (None, None),
                    },
                    None => (None, None),
                },
            };
            b.heads.learned(&uuid, now_is, cape);
        }
    }
    b.emit.emit("heads-changed", json!({}));
}

/// Uploads a skin to Mojang (which also wears it) and says where it landed.
async fn post_skin(b: &Arc<Backend>, base64: &str, variant: &str) -> Result<Option<String>> {
    let png = b64().decode(skinlib::payload(base64).trim())?;
    post_png(b, png, variant, "skin.png").await
}

async fn post_png(b: &Arc<Backend>, png: Vec<u8>, variant: &str, name: &str) -> Result<Option<String>> {
    let t = token(b, None).await?;
    let variant = if variant.is_empty() { "classic".to_string() } else { variant.to_lowercase() };
    let form = reqwest::multipart::Form::new().text("variant", variant.clone())
        .part("file", reqwest::multipart::Part::bytes(png).file_name(name.to_string()).mime_str("image/png")?);
    let r = crate::http::CLIENT.post(format!("{SERVICES}/minecraft/profile/skins")).bearer_auth(t).multipart(form).send().await?;
    if !r.status().is_success() { bail!(http_error(r).await); }
    b.skins.profile.lock().clear();
    let j: Value = r.json().await.unwrap_or(Value::Null);
    let skins = j["skins"].as_array().cloned().unwrap_or_default();
    let active = skins.iter().find(|s| s["state"] == "ACTIVE").or(skins.first());
    let url = active.and_then(|a| a["url"].as_str()).map(String::from);
    let slim = active.and_then(|a| a["variant"].as_str()).map(|v| v.eq_ignore_ascii_case("SLIM")).unwrap_or(variant == "slim");
    heads_follow(b, url.as_ref().map(|u| (u.rsplit('/').next().unwrap_or("").to_string(), slim))).await;
    Ok(url)
}

fn read_list(f: &std::path::Path) -> Vec<Value> {
    std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default()
}
fn write_list(f: &std::path::Path, list: &[Value]) -> Result<()> { Ok(std::fs::write(f, serde_json::to_string_pretty(list)?)?) }

fn remember_mojang_url(b: &Backend, uuid: &str, id: &Value, url: &str) -> bool {
    let mut lib = skinlib::load(&b.paths.data);
    let Some(at) = skinlib::find(&lib, uuid, id, pooling(b)) else { return false };
    let s = skinlib::get_mut(&mut lib, &at);
    s["mojangUrl"] = json!(url);
    s["mojangAt"] = json!(now());
    skinlib::save(&b.paths.data, &mut lib).is_ok()
}

async fn fetch_png(url: &str) -> Result<Vec<u8>> {
    let r = crate::http::CLIENT.get(url).timeout(std::time::Duration::from_secs(15)).send().await?;
    if !r.status().is_success() { bail!("HTTP {}", r.status().as_u16()); }
    Ok(r.bytes().await?.to_vec())
}

/// `mc:getProfile`: the selected account's skins and capes on Mojang, each
/// with its picture, kept for five minutes; a stale answer beats an empty one.
async fn get_profile(b: &Arc<Backend>, force: bool) -> Value {
    let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let key = s(&id);
    if !force { if let Some((at, v)) = b.skins.profile.lock().get(&key).cloned() { if now() - at < 5 * 60 * 1000 { return v; } } }
    let Some(mut player) = accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id)) else { return json!({ "skins": [], "capes": [] }) };
    if player["type"] == "microsoft" {
        if let Ok(Ok(p)) = tokio::time::timeout(std::time::Duration::from_secs(20), accounts::refresh(&b.paths, &player["id"], false)).await { player = p; }
    }
    let dir = textures(b);
    let _ = std::fs::create_dir_all(&dir);
    let mut data = json!({ "skins": [], "capes": [] });
    let mut fetched = false;
    if let Some(t) = player.pointer("/auth/access_token").and_then(|v| v.as_str()) {
        if let Ok(r) = crate::http::CLIENT.get(format!("{SERVICES}/minecraft/profile")).bearer_auth(t).timeout(std::time::Duration::from_secs(15)).send().await {
            if r.status().is_success() {
                if let Ok(d) = r.json::<Value>().await {
                    data = d; fetched = true;
                    // The profile says what the account is called now, too.
                    if let Some(n) = data["name"].as_str().filter(|n| !n.is_empty() && Some(*n) != player["username"].as_str()) {
                        let mut all = accounts::load(&b.paths);
                        if let Some(p) = all.iter_mut().find(|p| accounts::same_id(&p["id"], &id)) {
                            p["username"] = json!(n);
                            if p["auth"].is_object() { p["auth"]["name"] = json!(n); }
                        }
                        let _ = accounts::save(&b.paths, &all);
                        b.emit.emit("players-updated", Value::Array(accounts::load(&b.paths)));
                    }
                }
            }
        }
    }
    if !fetched {
        if let Some((_, v)) = b.skins.profile.lock().get(&key).cloned() {
            if v["skins"].as_array().map(|a| !a.is_empty()).unwrap_or(false) || v["capes"].as_array().map(|a| !a.is_empty()).unwrap_or(false) {
                let mut v = v; v["stale"] = json!(true); return v;
            }
        }
    }
    for (list, prefix) in [("skins", ""), ("capes", "cape_")] {
        let Some(arr) = data[list].as_array_mut() else { data[list] = json!([]); continue };
        for item in arr.iter_mut() {
            let name = if list == "skins" { s(if item["textureKey"].is_null() { &item["id"] } else { &item["textureKey"] }) } else { s(&item["id"]) };
            let safe: String = name.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_').collect();
            let file = dir.join(format!("{prefix}{safe}.png"));
            if !file.is_file() { if let Some(u) = item["url"].as_str() { if let Ok(buf) = fetch_png(u).await { let _ = std::fs::write(&file, buf); } } }
            if let Ok(buf) = std::fs::read(&file) { item["base64"] = json!(b64().encode(buf)); }
            if list == "skins" { item["localFile"] = json!(file); }
        }
    }
    let result = json!({ "id": data["id"], "name": data["name"], "skins": data["skins"], "capes": data["capes"], "profileActions": if data["profileActions"].is_null() { json!({}) } else { data["profileActions"].clone() } });
    b.skins.profile.lock().insert(key, (now(), result.clone()));
    result
}

// ── The gender-mod easter egg ──

fn gender_mode(b: &Backend) -> String {
    let m = b.settings()["genderModRender"].as_str().unwrap_or("auto").to_string();
    if m == "always" || m == "never" { m } else { "auto".into() }
}

pub fn gender_tick(b: &Arc<Backend>) {
    let running: Vec<String> = b.running.list.lock().iter().map(|(id, _)| id.clone()).collect();
    let profiles = crate::profiles::load(&b.paths);
    let paths = b.paths.clone();
    let mode = gender_mode(b);
    let roots = |id: &str| profiles.iter().find(|p| crate::profiles::id_of(p) == id).map(|p| crate::profiles::root_of(&paths, p))
        .or_else(|| Some(paths.instance_root(id, None)));
    if b.gender.tick(&running, roots, &mode) { b.emit.emit("gender-changed", b.gender.status(&mode)); }
}

/// Every uuid an account can have played as.
fn gender_uuids(b: &Backend, o: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let players = accounts::load(&b.paths);
    let p = if o["selected"] == true { let sel = b.store.get("selectedPlayerId").unwrap_or(Value::Null); players.iter().find(|x| accounts::same_id(&x["id"], &sel)) }
        else if !o["playerId"].is_null() { players.iter().find(|x| accounts::same_id(&x["id"], &o["playerId"])) } else { None };
    if let Some(p) = p {
        for k in ["/auth/uuid", "/uuid"] { if let Some(u) = p.pointer(k).and_then(|v| v.as_str()) { out.push(u.into()); } }
        if let Some(n) = p.pointer("/auth/name").and_then(|v| v.as_str()).or(p["username"].as_str()).filter(|n| !n.is_empty()) { out.push(accounts::offline_uuid(n)); }
    }
    if let Some(u) = o["uuid"].as_str().filter(|u| !u.is_empty()) { out.push(u.into()); }
    if o["offline"] == true { if let Some(n) = o["name"].as_str().filter(|n| !n.is_empty()) { out.push(accounts::offline_uuid(n)); } }
    let mut seen = std::collections::HashSet::new();
    out.into_iter().map(|u| u.replace('-', "").to_lowercase()).filter(|u| !u.is_empty() && seen.insert(u.clone())).collect()
}

// ── Friends ──

async fn friends_request(b: &Backend, account: &Value, endpoint: &str, method: reqwest::Method, body: Option<Value>) -> Result<(u16, Value, Option<String>)> {
    let t = token(b, Some(account)).await?;
    let mut rq = crate::http::CLIENT.request(method, format!("{SERVICES}{endpoint}")).bearer_auth(t);
    if let Some(bd) = body { rq = rq.json(&bd); }
    let r = rq.send().await?;
    let st = r.status().as_u16();
    let retry = r.headers().get("retry-after").and_then(|v| v.to_str().ok()).map(String::from);
    let text = r.text().await.unwrap_or_default();
    Ok((st, serde_json::from_str(&text).unwrap_or(Value::String(text)), retry))
}

fn friends_error(st: u16, d: &Value) -> String {
    d.pointer("/details/errorMessage").and_then(|v| v.as_str()).or(d["errorMessage"].as_str()).or(d.as_str().filter(|x| !x.is_empty()))
        .map(String::from).unwrap_or_else(|| format!("HTTP {st}"))
}

/// Mojang rate-limits the friends endpoints hard: answers are kept a short
/// while, and a 429 waits as long as Mojang says.
async fn friends_cached(b: &Backend, account: &Value, endpoint: &str, force: bool, method: reqwest::Method, body: Option<Value>, shape: impl Fn(&Value) -> Value) -> Value {
    let key = format!("{}|{endpoint}", s(account));
    let fresh = if endpoint == "/friends" { 60_000 } else { 30_000 };
    let held = b.skins.friends.lock().get(&key).cloned();
    let cached = |v: &Value| { let mut v = v.clone(); v["cached"] = json!(true); v };
    if let Some((at, v)) = &held { if !force && now() - at < fresh { return cached(v); } }
    let slow = json!({ "success": false, "error": "Mojang is asking us to slow down. This will sort itself out in a minute.", "rateLimited": true });
    if now() < b.skins.friends_wait.lock().get(&key).copied().unwrap_or(0) { return held.map(|h| cached(&h.1)).unwrap_or(slow); }
    match friends_request(b, account, endpoint, method, body).await {
        Err(e) => json!({ "success": false, "error": e.to_string() }),
        Ok((429, _, retry)) => {
            let wait = retry.and_then(|r| r.parse::<i64>().ok()).map(|s| s * 1000).unwrap_or(60_000).clamp(5_000, 600_000);
            b.skins.friends_wait.lock().insert(key, now() + wait);
            held.map(|h| cached(&h.1)).unwrap_or(slow)
        }
        Ok((st, d, _)) => {
            b.skins.friends_wait.lock().remove(&key);
            if !(200..300).contains(&st) { return json!({ "success": false, "error": friends_error(st, &d) }); }
            let v = shape(&d);
            b.skins.friends.lock().insert(key, (now(), v.clone()));
            v
        }
    }
}

// ── Starlight skin creator ──

async fn starlight_info(b: &Backend) -> Value {
    if let Some(v) = b.skins.starlight.lock().clone() { return v; }
    let file = textures(b).join("starlight-info.json");
    match crate::http::get_json::<Value>(&format!("{STARLIGHT}/create-skin/info")).await {
        Ok(j) => {
            let _ = std::fs::create_dir_all(textures(b));
            let _ = std::fs::write(&file, serde_json::to_string(&j).unwrap_or_default());
            *b.skins.starlight.lock() = Some(j.clone());
            j
        }
        Err(e) => match std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
            Some(j) => { *b.skins.starlight.lock() = Some(j.clone()); j }
            None => json!({ "error": e.to_string() }),
        },
    }
}

fn query_string(q: &Map<String, Value>) -> String {
    q.iter().map(|(k, v)| format!("{}={}", urlencoding::encode(k), urlencoding::encode(&s(v)).replace("%20", "+"))).collect::<Vec<_>>().join("&")
}

async fn starlight_render(path_seg: &str, query: &Map<String, Value>) -> Result<Vec<u8>> {
    let qs = query_string(query);
    let url = format!("{STARLIGHT}/create-skin/{path_seg}/{}", if qs.is_empty() { String::new() } else { format!("?{qs}") });
    let r = crate::http::CLIENT.get(url).send().await?;
    if !r.status().is_success() { bail!("HTTP {}", r.status().as_u16()); }
    Ok(r.bytes().await?.to_vec())
}

async fn from_code(b: &Backend, code: &str) -> Value {
    use sha1::Digest;
    let dir = textures(b).join("skincodes");
    let file = dir.join(format!("{}.json", hex::encode(sha1::Sha1::digest(code.as_bytes()))));
    if let Some(hit) = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) { if hit["base64"].is_string() { return hit; } }
    let info = starlight_info(b).await;
    let Some(cos) = info.get("cosmetics").filter(|c| c.is_object()) else { return json!({ "error": "No cosmetics info" }) };
    let Some(arr) = b64().decode(code).ok().and_then(|x| serde_json::from_slice::<Value>(&x).ok()).and_then(|v| v.as_array().cloned()) else { return json!({ "error": "Bad code" }) };
    let mut state = Map::new();
    for (i, k) in STARLIGHT_ORDER.iter().enumerate() {
        let Some(v) = arr.get(i) else { continue };
        let named = |list: &Value| list.as_object().and_then(|m| m.iter().find(|(_, x)| x["id"] == *v).map(|(n, _)| n.clone()));
        if *k == "skin_type" { state.insert(k.to_string(), json!(named(&cos["skin_type"]).unwrap_or_else(|| if *v == json!(2) { "slim".into() } else { "wide".into() }))); }
        else if k.ends_with("_texture") { state.insert(k.to_string(), json!(named(&cos[format!("{k}s")]).unwrap_or_else(|| "none".into()))); }
        else { state.insert(k.to_string(), v.clone()); }
    }
    let get = |k: &str, d: &str| state.get(k).map(s).filter(|x| !x.is_empty()).unwrap_or_else(|| d.to_string());
    let (bt, bc, st) = (get("base_texture", "male"), get("base_color", "tan"), get("skin_type", "wide"));
    let seg = format!("{}/{}/{}", urlencoding::encode(&bt), urlencoding::encode(&bc), urlencoding::encode(&st));
    let query: Map<String, Value> = state.iter().filter(|(k, v)| !["base_texture", "base_color", "skin_type"].contains(&k.as_str()) && !v.is_null() && **v != json!("")).map(|(k, v)| (k.clone(), v.clone())).collect();
    match starlight_render(&seg, &query).await {
        Ok(buf) => {
            let out = json!({ "base64": b64().encode(buf), "variant": if st == "slim" { "slim" } else { "classic" } });
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(&file, out.to_string());
            out
        }
        Err(e) => json!({ "error": e.to_string() }),
    }
}

// ── MineSkin gallery ──

async fn screen_url(b: &Backend, url: &str) -> (Option<&'static str>, Option<&'static str>) {
    if let Some(v) = b.skins.screened.lock().get(url).copied() { return v; }
    let v = match crate::http::CLIENT.get(url).send().await {
        Ok(r) if r.status().is_success() => match r.bytes().await.ok().and_then(|x| crate::skin_pixels::decode(&x)) {
            Some((px, w, h)) => (crate::skin_pixels::screen(&px, w, h), Some(if crate::skin_pixels::slim_from_pixels(&px, w, h) { "slim" } else { "classic" })),
            None => (None, None),
        },
        Ok(_) => (Some("fetch"), None),
        Err(_) => (None, None),
    };
    let mut c = b.skins.screened.lock();
    if c.len() > 800 { c.clear(); }
    c.insert(url.to_string(), v);
    v
}

async fn mineskin_page(b: &Backend, filter: &str, after: Option<&str>) -> Result<(Vec<Value>, Option<String>)> {
    let mut url = format!("https://api.mineskin.org/v2/skins?size=36&filter={}", urlencoding::encode(filter));
    if let Some(a) = after { url += &format!("&after={}", urlencoding::encode(a)); }
    let j: Value = crate::http::get_json(&url).await?;
    let named: Vec<Value> = j["skins"].as_array().cloned().unwrap_or_default().into_iter().filter_map(|s| {
        let skin = s["texture"].as_str().map(|t| format!("https://textures.minecraft.net/texture/{t}")).or(s["url"].as_str().map(String::from))?;
        let title = s["name"].as_str().map(String::from);
        if text_blocked(title.as_deref().unwrap_or("")) { return None; }
        Some(json!({ "id": if s["uuid"].is_null() { s["shortId"].clone() } else { s["uuid"].clone() }, "title": title,
            "model": if s["variant"] == "slim" { "slim" } else { "classic" }, "skin": skin }))
    }).collect();
    let verdicts = futures::future::join_all(named.iter().map(|s| screen_url(b, s["skin"].as_str().unwrap_or("")))).await;
    let results = named.into_iter().zip(verdicts).filter(|(_, v)| v.0.is_none()).map(|(mut s, v)| { if let Some(m) = v.1 { s["model"] = json!(m); } s }).collect();
    Ok((results, j.pointer("/pagination/next/after").and_then(|v| v.as_str()).map(String::from)))
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let h = &b.heads;
    let data = &b.paths.data;
    let uuid = s(&o["uuid"]);
    // A library change hands back what the page shows.
    macro_rules! saved { ($lib:expr) => {{ let mut l = $lib; skinlib::save(data, &mut l)?; skinlib::view(&l, &uuid, pooling(b)) }} }
    Ok(Some(match ch {
        // ── Heads ──
        "head:get" => h.head(&o, &accounts::load(&b.paths)).await,
        "head:many" => {
            let players = accounts::load(&b.paths);
            let list: Vec<Value> = o["players"].as_array().cloned().unwrap_or_default().into_iter().take(200).collect();
            json!(futures::future::join_all(list.iter().map(|p| h.head(p, &players))).await)
        }
        "head:skin" => h.skin(&o, &accounts::load(&b.paths)).await,
        "mc:defaultSkinFor" => h.default_skin_value(o["uuid"].as_str().unwrap_or(""), o["name"].as_str().unwrap_or(""), o["offline"] == true).await,
        "mc:getDefaultSkins" => {
            if let Err(e) = h.build_defaults().await { eprintln!("Failed to get default skins: {e:#}"); }
            h.cached_defaults().map(|(_, l)| json!(*l)).unwrap_or(json!([]))
        }
        "mc:profileByName" => {
            let who = s(&o["name"]).trim().to_string();
            if who.is_empty() || who.len() > 16 || !who.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return Ok(Some(Value::Null)); }
            match h.uuid_for_name(&who).await { Some((uuid, name)) => json!({ "uuid": uuid, "name": name }), None => Value::Null }
        }

        // ── The gender-mod easter egg ──
        "gender:get" => {
            let c = b.gender.config_for(&gender_uuids(b, &o), &gender_mode(b));
            json!({ "config": c.filter(|c| c["shows"] == true) })
        }
        "gender:status" => { gender_tick(b); b.gender.status(&gender_mode(b)) }
        "gender:setMode" => {
            let m = o["mode"].as_str().filter(|m| *m == "always" || *m == "never").unwrap_or("auto");
            b.store.set("genderModRender", json!(m))?;
            b.gender.reset();
            gender_tick(b);
            Value::Null
        }

        // ── Offline accounts' skins ──
        "skins:getCracked" => h.cracked()[s(&o["playerId"])].clone(),
        "skins:setCracked" => {
            let id = s(&o["playerId"]);
            let mut store = h.cracked();
            if !store.is_object() { store = json!({}); }
            match o["base64"].as_str().filter(|x| !x.is_empty()) {
                Some(b64s) => { store[&id] = json!({ "base64": skinlib::payload(b64s), "variant": o["variant"].as_str().unwrap_or("classic"),
                    "name": o["name"].as_str().unwrap_or("Skin"), "pixelHash": o["pixelHash"] }); }
                None => { store.as_object_mut().unwrap().remove(&id); }
            }
            match h.set_cracked(&store) {
                // The face changed wherever a head of this account is drawn.
                Ok(()) => { b.emit.emit("heads-changed", json!({ "playerId": id })); json!({ "success": true }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }

        // ── The account on Mojang ──
        "mc:getProfile" => get_profile(b, o["force"] == true).await,
        "mc:uploadSkin" => json!({ "success": true, "url": post_skin(b, o["base64"].as_str().unwrap_or(""), o["variant"].as_str().unwrap_or("")).await? }),
        // Uploaded so it is on Mojang's servers (texture URLs are permanent),
        // then the previous skin put back, retrying through rate limits.
        "mc:stashSkin" => match post_skin(b, o["base64"].as_str().unwrap_or(""), o["variant"].as_str().unwrap_or("")).await {
            Err(e) => json!({ "success": false, "error": e.to_string() }),
            Ok(url) => {
                if let Some(u) = &url { if !uuid.is_empty() && !o["id"].is_null() { remember_mojang_url(b, &uuid, &o["id"], u); } }
                let r = &o["restore"];
                if !r["base64"].is_string() { return Ok(Some(json!({ "success": true, "url": url, "restored": false }))); }
                let mut last = None;
                for wait in [2500u64, 6000, 15000] {
                    tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
                    match post_skin(b, r["base64"].as_str().unwrap_or(""), r["variant"].as_str().unwrap_or("")).await {
                        Ok(back) => {
                            if let Some(u) = back { if r["uuid"].is_string() && !r["id"].is_null() { remember_mojang_url(b, &s(&r["uuid"]), &r["id"], &u); } }
                            return Ok(Some(json!({ "success": true, "url": url, "restored": true })));
                        }
                        Err(e) => { let m = e.to_string(); let rate = m.contains("rate-limit") || m.contains("429"); last = Some(m); if !rate { break; } }
                    }
                }
                json!({ "success": true, "url": url, "restored": false, "restoreError": last })
            }
        },
        "mc:applyCape" => {
            let t = token(b, None).await?;
            let r = crate::http::CLIENT.put(format!("{SERVICES}/minecraft/profile/capes/active")).bearer_auth(t).json(&json!({ "capeId": o })).send().await?;
            if !r.status().is_success() { bail!(r.text().await.unwrap_or_default()); }
            b.skins.profile.lock().clear();
            heads_follow(b, None).await;
            json!(true)
        }
        "mc:resetSkin" | "mc:disableCape" => {
            let t = token(b, None).await?;
            let what = if ch == "mc:resetSkin" { "skins" } else { "capes" };
            let r = crate::http::CLIENT.delete(format!("{SERVICES}/minecraft/profile/{what}/active")).bearer_auth(t).send().await?;
            if !r.status().is_success() { bail!(http_error(r).await); }
            b.skins.profile.lock().clear();
            heads_follow(b, None).await;
            json!(true)
        }
        "skins:setMojangUrl" => json!(remember_mojang_url(b, &uuid, &o["id"], &s(&o["url"]))),
        // Which library skins are on Mojang, matched by their pixels against
        // what the account's profile lists.
        "skins:reconcileMojang" => {
            let mut lib = skinlib::load(data);
            let list = skinlib::view(&lib, &uuid, pooling(b));
            if list.as_array().map(|a| a.is_empty()).unwrap_or(true) { return Ok(Some(json!({ "matched": 0 }))); }
            let t = match token(b, None).await { Ok(t) => t, Err(e) => return Ok(Some(json!({ "matched": 0, "error": e.to_string() }))) };
            let r = crate::http::CLIENT.get(format!("{SERVICES}/minecraft/profile")).bearer_auth(t).send().await?;
            if !r.status().is_success() { return Ok(Some(json!({ "matched": 0, "error": format!("HTTP {}", r.status().as_u16()) }))); }
            let profile: Value = r.json().await?;
            let mut by_hash: HashMap<String, String> = HashMap::new();
            for sk in profile["skins"].as_array().into_iter().flatten() {
                let Some(u) = sk["url"].as_str() else { continue };
                if let Ok(buf) = fetch_png(u).await { by_hash.entry(skinlib::pixel_hash(&b64().encode(buf))).or_insert(u.to_string()); }
            }
            let (mut matched, mut changed) = (0, false);
            for sk in list.as_array().unwrap() {
                let hsh = sk["pixelHash"].as_str().map(String::from).or_else(|| sk["base64"].as_str().map(skinlib::pixel_hash));
                let Some(url) = hsh.and_then(|x| by_hash.get(&x).cloned()) else { continue };
                matched += 1;
                if let Some(at) = skinlib::find(&lib, &uuid, &sk["id"], pooling(b)) {
                    let e = skinlib::get_mut(&mut lib, &at);
                    if e["mojangUrl"] != url.as_str() { e["mojangUrl"] = json!(url); if e["mojangAt"].is_null() { e["mojangAt"] = json!(now()); } changed = true; }
                }
            }
            if changed { skinlib::save(data, &mut lib)?; }
            json!({ "matched": matched })
        }
        "skins:mojangKnown" => {
            let lib = skinlib::load(data);
            let mut out: Vec<Value> = skinlib::view(&lib, &uuid, pooling(b)).as_array().cloned().unwrap_or_default().into_iter()
                .filter(|x| x["mojangUrl"].is_string())
                .map(|x| json!({ "id": x["id"], "name": x["name"], "variant": x["variant"], "url": x["mojangUrl"], "at": x["mojangAt"].as_i64().unwrap_or(0) })).collect();
            out.sort_by_key(|x| -x["at"].as_i64().unwrap_or(0));
            json!(out)
        }

        // ── Friends ──
        "friends:list" => friends_cached(b, &o["accountId"], "/friends", o["force"] == true, reqwest::Method::GET, None, |d| json!({
            "success": true, "friends": if d["friends"].is_null() { json!([]) } else { d["friends"].clone() },
            "incoming": if d["incomingRequests"].is_null() { json!([]) } else { d["incomingRequests"].clone() },
            "outgoing": if d["outgoingRequests"].is_null() { json!([]) } else { d["outgoingRequests"].clone() } })).await,
        // Reporting presence is also how the online friends are read back.
        "friends:presence" => {
            let status = o["status"].as_str().filter(|x| !x.is_empty()).unwrap_or("ONLINE").to_string();
            friends_cached(b, &o["accountId"], "/presence", o["force"] == true, reqwest::Method::POST, Some(json!({ "status": status })), |d| {
                let mut by = Map::new();
                for p in d["presence"].as_array().into_iter().flatten() {
                    if let Some(id) = p["profileId"].as_str() { by.insert(id.replace('-', ""), json!(p["status"].as_str().unwrap_or("ONLINE"))); }
                }
                json!({ "success": true, "presence": by })
            }).await
        }
        "friends:update" => {
            let who = s(&o["player"]).trim().to_string();
            if who.is_empty() { return Ok(Some(json!({ "success": false, "error": "No player given" }))); }
            let mut payload = json!({ "updateType": if o["type"] == "REMOVE" { "REMOVE" } else { "ADD" } });
            let is_uuid = regex::Regex::new(r"(?i)^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$").unwrap().is_match(&who);
            payload[if is_uuid { "profileId" } else { "name" }] = json!(who);
            match friends_request(b, &o["accountId"], "/friends", reqwest::Method::PUT, Some(payload)).await {
                Err(e) => json!({ "success": false, "error": e.to_string() }),
                Ok((st, d, _)) if !(200..300).contains(&st) => {
                    let code = d.pointer("/details/status").and_then(|v| v.as_str()).unwrap_or("");
                    json!({ "success": false, "error": if code.to_uppercase().contains("ALREADY_FRIENDS") {
                        "Mojang says you are already friends — check your incoming and outgoing requests, a pending one either way counts.".to_string()
                    } else { friends_error(st, &d) } })
                }
                Ok(_) => {
                    let pre = format!("{}|", s(&o["accountId"]));
                    b.skins.friends.lock().retain(|k, _| !k.starts_with(&pre));
                    json!({ "success": true })
                }
            }
        }

        // ── The library ──
        "skins:list" => skinlib::view(&skinlib::load(data), &uuid, pooling(b)),
        "skins:allLibrary" => json!(skinlib::load(data).iter().filter(|(k, _)| k.as_str() != skinlib::POOL_ORDER_KEY).filter_map(|(_, v)| v.as_array()).flatten()
            .map(|x| json!({ "id": x["id"], "name": x["name"], "base64": x["base64"], "variant": x["variant"] })).collect::<Vec<_>>()),
        "skins:poolEnabled" => json!(pooling(b)),
        "skins:poolSetEnabled" => {
            let on = truthy(&o["on"]);
            b.store.set("poolSkinsAcrossAccounts", json!(on))?;
            let mut lib = skinlib::load(data);
            if !on && lib.remove(skinlib::POOL_ORDER_KEY).is_some() { skinlib::save(data, &mut lib)?; }
            let accounts = lib.iter().filter(|(k, v)| k.as_str() != skinlib::POOL_ORDER_KEY && v.is_array()).count();
            json!({ "success": true, "enabled": on, "accounts": accounts, "total": if on { skinlib::pooled(&lib).len() } else { 0 } })
        }
        "skins:add" => {
            let raw = skinlib::payload(o["base64"].as_str().unwrap_or("")).to_string();
            let lib0 = skinlib::load(data);
            if raw.is_empty() || uuid.is_empty() || !skinlib::is_skin_png(&raw) { return Ok(Some(skinlib::view(&lib0, &uuid, pooling(b)))); }
            let name = o["name"].as_str().filter(|n| { let t = n.trim(); !t.is_empty() && !matches!(t.to_lowercase().as_str(), "undefined" | "null" | "nan") }).map(String::from);
            let ph = skinlib::pixel_hash(&raw);
            let mut lib = lib0;
            let mut hit: Option<(String, usize)> = lib.get(&uuid).and_then(|v| v.as_array()).and_then(|a| a.iter().position(|x| x["pixelHash"] == ph.as_str())).map(|i| (uuid.clone(), i));
            if hit.is_none() && pooling(b) {
                hit = lib.iter().filter(|(k, v)| k.as_str() != skinlib::POOL_ORDER_KEY && **k != uuid && v.is_array())
                    .find_map(|(k, v)| v.as_array().unwrap().iter().position(|x| x["pixelHash"] == ph.as_str()).map(|i| (k.clone(), i)));
            }
            if let Some(at) = hit {
                let e = skinlib::get_mut(&mut lib, &at);
                if let Some(n) = &name { e["name"] = json!(n); }
                if o["editorType"].as_str().map(|x| !x.is_empty()).unwrap_or(false) { e["editorType"] = o["editorType"].clone(); }
                if o.get("creatorState").is_some() { e["creatorState"] = o["creatorState"].clone(); }
                if o.get("layerState").is_some() { e["layerState"] = o["layerState"].clone(); }
                if !lib.contains_key(&uuid) { lib.insert(uuid.clone(), json!([])); }
                saved!(lib)
            } else {
                let id = now();
                let fresh = json!({ "id": id, "pixelHash": ph, "name": name.unwrap_or_else(|| "Skin".into()), "base64": raw,
                    "variant": o["variant"].as_str().filter(|x| !x.is_empty()).unwrap_or("classic"), "addedAt": now(),
                    "editorType": o["editorType"].as_str().filter(|x| !x.is_empty()).unwrap_or("advanced"),
                    "creatorState": if o["creatorState"].is_null() { Value::Null } else { o["creatorState"].clone() },
                    "layerState": if o["layerState"].is_null() { Value::Null } else { o["layerState"].clone() } });
                let arr = lib.entry(uuid.clone()).or_insert(json!([]));
                if !arr.is_array() { *arr = json!([]); }
                arr.as_array_mut().unwrap().insert(0, fresh);
                let mut marks = skinlib::tombstones(&lib, &uuid);
                if marks.remove(&ph).is_some() | marks.remove(&format!("id:{id}")).is_some() { skinlib::set_tombstones(&mut lib, &uuid, marks); }
                saved!(lib)
            }
        }
        "skins:remove" => {
            let mut lib = skinlib::load(data);
            if let Some(at) = skinlib::find(&lib, &uuid, &o["id"], pooling(b)) {
                let sk = lib.get_mut(&at.0).unwrap().as_array_mut().unwrap().remove(at.1);
                let mut marks = skinlib::tombstones(&lib, &at.0);
                if let Some(ph) = sk["pixelHash"].as_str() { marks.insert(ph.to_string(), json!(now())); }
                if !sk["id"].is_null() { marks.insert(format!("id:{}", s(&sk["id"])), json!(now())); }
                skinlib::set_tombstones(&mut lib, &at.0, marks);
            }
            saved!(lib)
        }
        "skins:reorder" => {
            let mut lib = skinlib::load(data);
            let Some(order) = o["order"].as_array().filter(|x| !x.is_empty()) else { return Ok(Some(skinlib::view(&lib, &uuid, pooling(b)))) };
            if pooling(b) {
                lib.insert(skinlib::POOL_ORDER_KEY.into(), json!(order.iter().map(s).collect::<Vec<_>>()));
                skinlib::save(data, &mut lib)?;
                return Ok(Some(json!(skinlib::pooled(&lib))));
            }
            let arr = lib.get(&uuid).and_then(|v| v.as_array()).cloned().unwrap_or_default();
            let mut left: Vec<Option<Value>> = arr.into_iter().map(Some).collect();
            let mut ordered = vec![];
            for id in order {
                if let Some(slot) = left.iter_mut().find(|x| x.as_ref().map(|v| s(&v["id"]) == s(id)).unwrap_or(false)) { ordered.push(slot.take().unwrap()); }
            }
            ordered.extend(left.into_iter().flatten());
            lib.insert(uuid.clone(), json!(ordered));
            skinlib::save(data, &mut lib)?;
            json!(ordered)
        }
        "skins:rename" => {
            let mut lib = skinlib::load(data);
            if let (Some(at), Some(n)) = (skinlib::find(&lib, &uuid, &o["id"], pooling(b)), o["name"].as_str().filter(|x| !x.is_empty())) {
                skinlib::get_mut(&mut lib, &at)["name"] = json!(n);
            }
            saved!(lib)
        }
        // Changing the arm model moves the arm pixels (skin_pixels::convert).
        "skins:setVariant" => {
            let mut lib = skinlib::load(data);
            let Some(at) = skinlib::find(&lib, &uuid, &o["id"], pooling(b)) else { return Ok(Some(skinlib::view(&lib, &uuid, pooling(b)))) };
            let want = if o["variant"] == "slim" { "slim" } else { "classic" };
            let e = skinlib::get_mut(&mut lib, &at).clone();
            let was = if e["variant"] == "slim" { "slim" } else { "classic" };
            if want != was {
                if let Some(conv) = e["base64"].as_str().and_then(|x| skinlib::convert_base64(x, want)) {
                    let was_hash = e["pixelHash"].as_str().map(String::from);
                    let m = skinlib::get_mut(&mut lib, &at);
                    m["pixelHash"] = json!(skinlib::pixel_hash(&conv));
                    m["base64"] = json!(conv);
                    m["updatedAt"] = json!(now());
                    skinlib::forget_mojang_upload(&mut lib, &at.0.clone(), &at, was_hash);
                }
            }
            skinlib::get_mut(&mut lib, &at)["variant"] = json!(want);
            saved!(lib)
        }
        "skins:convertModel" => match skinlib::convert_base64(o["base64"].as_str().unwrap_or(""), if o["to"] == "slim" { "slim" } else { "classic" }) {
            Some(x) => json!({ "base64": x }),
            None => json!({ "unchanged": true }),
        },
        "skins:update" => {
            let mut lib = skinlib::load(data);
            let Some(at) = skinlib::find(&lib, &uuid, &o["id"], pooling(b)) else { return Ok(Some(skinlib::view(&lib, &uuid, pooling(b)))) };
            let was = skinlib::get_mut(&mut lib, &at)["pixelHash"].as_str().map(String::from);
            let mut forget = false;
            {
                let e = skinlib::get_mut(&mut lib, &at);
                if let Some(raw) = o["base64"].as_str().filter(|x| !x.is_empty()) {
                    let raw = skinlib::payload(raw).to_string();
                    e["pixelHash"] = json!(skinlib::pixel_hash(&raw));
                    e["base64"] = json!(raw);
                    forget = was.is_some() && was.as_deref() != e["pixelHash"].as_str();
                }
                for k in ["variant", "name", "editorType"] { if o[k].as_str().map(|x| !x.is_empty()).unwrap_or(false) { e[k] = o[k].clone(); } }
                for k in ["creatorState", "layerState"] { if o.get(k).is_some() { e[k] = o[k].clone(); } }
                e["updatedAt"] = json!(now());
            }
            if forget { skinlib::forget_mojang_upload(&mut lib, &at.0.clone(), &at, was); }
            saved!(lib)
        }
        "skins:pixelHash" => match o["base64"].as_str().filter(|x| !x.is_empty()) { Some(x) => json!(skinlib::pixel_hash(x)), None => Value::Null },
        "skins:similarityOrder" => skinlib::similarity_order(skinlib::view(&skinlib::load(data), &uuid, pooling(b)).as_array().map(|v| v.as_slice()).unwrap_or(&[])),
        "skins:download" => {
            let raw = skinlib::payload(o["base64"].as_str().unwrap_or("")).to_string();
            if raw.is_empty() { return Ok(Some(json!({ "success": false, "error": "No image" }))); }
            let safe: String = regex::Regex::new(r"[^A-Za-z0-9_\-]+").unwrap().replace_all(o["name"].as_str().unwrap_or("skin"), "_").trim_matches('_').chars().take(60).collect();
            let safe = if safe.is_empty() { "skin".to_string() } else { safe };
            let dir = dirs::download_dir().unwrap_or_else(|| dirs::home_dir().unwrap_or_default());
            let mut dest = dir.join(format!("{safe}.png"));
            let mut i = 1;
            while dest.exists() { dest = dir.join(format!("{safe}-{i}.png")); i += 1; }
            match b64().decode(raw.trim()).map_err(anyhow::Error::from).and_then(|x| Ok(std::fs::write(&dest, x)?)) {
                Ok(()) => json!({ "success": true, "path": dest }),
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "capes:getOrder" => std::fs::read_to_string(textures(b).join("capeorder.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|v| v[&uuid].clone()).filter(|v| v.is_array()).unwrap_or(json!([])),
        "capes:setOrder" => {
            if uuid.is_empty() || !o["order"].is_array() { return Ok(Some(Value::Null)); }
            let f = textures(b).join("capeorder.json");
            let mut all = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| v.is_object()).unwrap_or(json!({}));
            all[&uuid] = json!(o["order"].as_array().unwrap().iter().map(s).collect::<Vec<_>>());
            std::fs::create_dir_all(textures(b))?;
            std::fs::write(f, all.to_string())?;
            Value::Null
        }

        // ── Finding skins ──
        "skins:fetchByName" => {
            let name = s(&o).trim().to_string();
            if name.is_empty() { return Ok(Some(json!({ "error": "Empty name" }))); }
            let r: Result<Value> = async {
                let pr: Value = crate::http::get_json(&format!("https://api.mojang.com/users/profiles/minecraft/{}", urlencoding::encode(&name))).await.map_err(|_| anyhow!("Player not found"))?;
                let id = pr["id"].as_str().ok_or_else(|| anyhow!("Player not found"))?;
                let prof: Value = crate::http::get_json(&format!("https://sessionserver.mojang.com/session/minecraft/profile/{id}")).await?;
                let tex = prof["properties"].as_array().into_iter().flatten().find(|p| p["name"] == "textures").ok_or_else(|| anyhow!("No textures for this player"))?;
                let dec: Value = serde_json::from_slice(&b64().decode(tex["value"].as_str().unwrap_or(""))?)?;
                let url = dec.pointer("/textures/SKIN/url").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("This player has no custom skin"))?;
                let slim = dec.pointer("/textures/SKIN/metadata/model").and_then(|v| v.as_str()) == Some("slim");
                Ok(json!({ "base64": b64().encode(fetch_png(url).await?), "name": pr["name"].as_str().unwrap_or(&name), "variant": if slim { "slim" } else { "classic" }, "uuid": id }))
            }.await;
            r.unwrap_or_else(|e| json!({ "error": e.to_string() }))
        }
        "skins:fetchUrl" => {
            let url = s(&o["url"]);
            if !regex::Regex::new(r"(?i)^https?://").unwrap().is_match(&url) { return Ok(Some(json!({ "error": "Bad URL" }))); }
            match fetch_png(&url).await {
                Err(e) => json!({ "error": e.to_string() }),
                Ok(buf) if buf.len() < 8 || buf[0] != 0x89 || buf[1] != 0x50 => json!({ "error": "Not a PNG" }),
                Ok(buf) => {
                    let variant = crate::skin_pixels::decode(&buf).map(|(px, w, h)| if crate::skin_pixels::slim_from_pixels(&px, w, h) { "slim" } else { "classic" });
                    json!({ "base64": b64().encode(buf), "variant": variant })
                }
            }
        }
        "skins:search" => {
            let q = s(&o["query"]).trim().to_string();
            if text_blocked(&q) { return Ok(Some(json!({ "results": [], "after": null, "more": false, "filtered": true }))); }
            let filter = if !q.is_empty() { q } else if !s(&o["seed"]).is_empty() { s(&o["seed"]) } else { BROWSE_TERMS[(now() as usize) % BROWSE_TERMS.len()].to_string() };
            let mut out = vec![];
            let mut cursor = o["after"].as_str().map(String::from).or_else(|| (!o["after"].is_null()).then(|| s(&o["after"])));
            let mut pages = 0;
            let r: Result<()> = async {
                loop {
                    let (res, next) = mineskin_page(b, &filter, cursor.as_deref()).await?;
                    out.extend(res);
                    cursor = next;
                    pages += 1;
                    if cursor.is_none() || out.len() >= 24 || pages >= 5 { break; }
                }
                Ok(())
            }.await;
            match r { Ok(()) => json!({ "results": out, "after": cursor, "more": cursor.is_some() }), Err(e) => json!({ "error": e.to_string(), "results": [] }) }
        }
        "starlight:info" => starlight_info(b).await,
        "starlight:generate" => {
            let q = o["query"].as_object().cloned().unwrap_or_default();
            match starlight_render(&s(&o["pathSeg"]), &q).await { Ok(buf) => json!({ "base64": b64().encode(buf) }), Err(e) => json!({ "error": e.to_string() }) }
        }
        "starlight:generateFromCode" => from_code(b, &s(&o["code"])).await,
        // ── Older calls no page makes any more ──
        "get-player" => {
            let id = arg(a, 0);
            accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id)).ok_or_else(|| anyhow!("Player not found"))?
        }
        // Another account's skin from a file on the computer.
        "set-player-skin" => {
            let id = o["playerId"].clone();
            let p = accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id));
            if p.as_ref().map(|p| p["type"] != "microsoft").unwrap_or(true) { bail!("Invalid Microsoft player"); }
            let path = std::path::PathBuf::from(s(&o["skinPath"]));
            let png = std::fs::read(&path)?;
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "skin.png".into());
            let t = token(b, Some(&id)).await?;
            let form = reqwest::multipart::Form::new().text("model", s(&o["model"]))
                .part("file", reqwest::multipart::Part::bytes(png).file_name(name).mime_str("image/png")?);
            let r = crate::http::CLIENT.post(format!("{SERVICES}/minecraft/profile/skins")).bearer_auth(t).multipart(form).send().await?;
            if !r.status().is_success() { bail!(http_error(r).await); }
            b.skins.profile.lock().clear();
            heads_follow(b, None).await;
            Value::Null
        }
        // Wears a skin found online: fetched, then posted.
        "mc:applySkin" => {
            let png = fetch_png(&s(&o["url"])).await?;
            post_png(b, png, &s(&o["variant"]), "skin.png").await?;
            json!(true)
        }
        // The first skin list, textures/skins.json.
        "skin:delete" => {
            let file = textures(b).join("skins.json");
            let mut list = read_list(&file);
            let Some(i) = list.iter().position(|x| x["hash"] == arg(a, 0)) else { return Ok(Some(json!(false))) };
            let gone = list.remove(i);
            if let Some(f) = gone["file"].as_str() { let _ = std::fs::remove_file(f); }
            write_list(&file, &list)?;
            json!(true)
        }
        "skin:add" => {
            use sha2::Digest;
            let dir = textures(b);
            std::fs::create_dir_all(&dir)?;
            let url = o["url"].as_str().filter(|u| !u.is_empty()).map(String::from);
            let path = if let Some(u) = &url {
                let path = dir.join(format!("{}.png", hex::encode(sha2::Sha256::digest(u.as_bytes()))));
                if !path.exists() { std::fs::write(&path, fetch_png(u).await?)?; }
                path
            } else if let Some(f) = o["localFile"].as_str() {
                let bytes = std::fs::read(f)?;
                let path = dir.join(format!("{}.png", hex::encode(sha2::Sha256::digest(&bytes))));
                std::fs::write(&path, bytes)?;
                path
            } else { bail!("No url or localFile provided") };
            // The JS hashed this by fetching the path as a URL, which always
            // failed and gave null; the file's own hash is what it meant.
            let hash = std::fs::read(&path).ok().map(|d| hex::encode(sha2::Sha256::digest(&d)));
            let file = dir.join("skins.json");
            let mut list = read_list(&file);
            list.push(json!({ "url": url, "file": path, "hash": hash }));
            write_list(&file, &list)?;
            json!({ "file": path, "hash": hash })
        }
        "capes:fetch" => {
            let dir = textures(b);
            std::fs::create_dir_all(&dir)?;
            let file = dir.join("capes.json");
            let got: Result<Vec<Value>> = async {
                let r = crate::http::CLIENT.get(format!("{SERVICES}/minecraft/profile")).bearer_auth(s(&arg(a, 0))).send().await?;
                if !r.status().is_success() { bail!("Mojang API error"); }
                let j: Value = r.json().await?;
                let mut capes = j["capes"].as_array().cloned().unwrap_or_default();
                for c in capes.iter_mut() {
                    let path = dir.join(format!("{}.png", s(&c["id"])));
                    if !path.exists() { std::fs::write(&path, fetch_png(&s(&c["url"])).await?)?; }
                    c["localFile"] = json!(path);
                }
                write_list(&file, &capes)?;
                Ok(capes)
            }.await;
            Value::Array(got.unwrap_or_else(|_| read_list(&file)))
        }
        _ => return Ok(None),
    }))
}
