//! Players' heads and skins, as the Electron launcher found them
//! (backend/main.js, "head"): Mojang's profile for a uuid, the skin by its
//! texture hash (cached on disk for good, the hash being the content), and the
//! head as the face with the hat layer over it, at the sheet's own resolution.
//!
//! What Mojang said is kept in textures/profilecache.json across restarts,
//! requests to Mojang go one at a time with a gap, the same question is never
//! asked twice at once, and a lookup that failed is not repeated for ten
//! minutes. A player drawn as a default because nobody could say is asked
//! about again later, and the pages are told ("heads-changed") when the real
//! answer arrives.
//!
//! The default skins are the nine in the latest client jar, picked by the
//! game's own rule over the uuid.

use crate::events::SharedEmitter;
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

const TEXTURES_BASE: &str = "https://textures.minecraft.net/texture/";
const LEGACY_CLASSIC: &str = "1a4af718455d4aab528e7a61f86fa25e6a369d1768dcb13f7df319a713eb810b";
const LEGACY_SLIM: &str = "83cee5ca6afcdb171285aa00e8049c297b2dbeba0efb8ff970a5677a1b644032";
const PROFILE_TTL: i64 = 6 * 3600 * 1000;
const FAIL_TTL: i64 = 10 * 60 * 1000;
const PROFILE_KEEP: i64 = 30 * 24 * 3600 * 1000;
const MOJANG_GAP: i64 = 150;
const RENDER_MAX: usize = 600;

fn now() -> i64 { crate::profiles::now_ms() }
fn b64() -> base64::engine::GeneralPurpose { base64::engine::general_purpose::STANDARD }
fn strip(u: &str) -> String { u.replace('-', "") }

#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct Profile {
    pub hash: Option<String>,
    #[serde(default)] pub slim: bool,
    #[serde(default)] pub cape: Option<String>,
    #[serde(default)] pub name: Option<String>,
    pub at: i64,
}

#[derive(Clone)]
struct NameHit { uuid: Option<String>, name: Option<String>, at: i64 }

#[derive(Clone, serde::Serialize, serde::Deserialize)]
pub struct DefaultSkin { pub name: String, pub model: String, pub base64: String }

pub struct Heads {
    dir: PathBuf,
    data: PathBuf,
    emit: SharedEmitter,
    profiles: Mutex<HashMap<String, Profile>>,
    names: Mutex<HashMap<String, NameHit>>,
    fail: Mutex<HashMap<String, i64>>,
    rendered: Mutex<(HashMap<String, String>, Vec<String>)>,
    inflight: Mutex<HashMap<String, Arc<tokio::sync::Mutex<()>>>>,
    next: Mutex<i64>,
    save_soon: AtomicBool,
    guessed: Mutex<HashSet<String>>,
    retry_soon: AtomicBool,
    defaults: Mutex<Option<(std::time::SystemTime, String, Arc<Vec<DefaultSkin>>)>>,
    building: tokio::sync::Mutex<()>,
}

/// Java's UUID.hashCode over the 128-bit value, floor-modded by the count; a
/// string that is not a uuid is hashed as text so a name always gets the same face.
pub fn default_index(uuid: &str, n: usize) -> usize {
    let hex = strip(uuid);
    if hex.len() >= 32 {
        if let (Ok(hi), Ok(lo)) = (u64::from_str_radix(&hex[..16], 16), u64::from_str_radix(&hex[16..32], 16)) {
            let hilo = hi ^ lo;
            let h = ((hilo >> 32) ^ hilo) as u32 as i32 as i64;
            return h.rem_euclid(n as i64) as usize;
        }
    }
    let mut h: u32 = 0;
    for c in hex.encode_utf16() { h = h.wrapping_mul(31).wrapping_add(c as u32); }
    (h as usize) % n
}

/// Steve or Alex, for before the nine defaults are known.
pub fn legacy_model(uuid: &str) -> &'static str {
    let hex = strip(uuid);
    if hex.len() != 32 { return "classic"; }
    let mut h: u32 = 0;
    for i in (0..32).step_by(8) { h ^= u32::from_str_radix(&hex[i..i + 8], 16).unwrap_or(0); }
    if h & 1 == 1 { "slim" } else { "classic" }
}

/// The id to choose a default skin by: the real uuid, or an offline account's.
pub fn identity(uuid: &str, name: &str, offline: bool) -> String {
    let id = strip(uuid);
    if id.len() == 32 { return id; }
    if offline && !name.is_empty() { return crate::accounts::offline_uuid(name); }
    id
}

pub fn content_key(buf: &[u8]) -> String { format!("b{}", &hex::encode(Sha1::digest(buf))[..16]) }

/// Face with the hat over it, at the sheet's resolution, as PNG.
pub fn head_from_skin(png: &[u8]) -> Result<Vec<u8>> {
    let img = image::load_from_memory(png)?.to_rgba8();
    let (w, h) = img.dimensions();
    if w == 0 || w % 64 != 0 { bail!("not a skin sheet ({w}x{h})"); }
    let s = w / 64;
    let mut face = image::imageops::crop_imm(&img, 8 * s, 8 * s, 8 * s, 8 * s).to_image();
    // Old 64x32 sheets left the second layer opaque, and the game ignores it
    // when it has no transparency anywhere; a modern sheet meant it.
    let legacy = h / s == 32;
    let usable = !legacy || image::imageops::crop_imm(&img, 32 * s, 0, 32 * s, 32 * s).to_image().pixels().any(|p| p[3] < 255);
    if usable && h >= 16 * s {
        let hat = image::imageops::crop_imm(&img, 40 * s, 8 * s, 8 * s, 8 * s).to_image();
        image::imageops::overlay(&mut face, &hat, 0, 0);
    }
    let mut out = std::io::Cursor::new(Vec::new());
    face.write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}

fn is_png(b: &[u8]) -> bool { b.len() >= 24 && b[0] == 0x89 && b[1] == 0x50 }

impl Heads {
    pub fn new(data: &Path, emit: SharedEmitter) -> Arc<Self> {
        let textures = data.join("textures");
        let mut profiles = HashMap::new();
        if let Ok(t) = std::fs::read_to_string(textures.join("profilecache.json")) {
            if let Ok(m) = serde_json::from_str::<HashMap<String, Profile>>(&t) {
                for (k, p) in m { if now() - p.at <= PROFILE_KEEP { profiles.insert(k, p); } }
            }
        }
        Arc::new(Heads {
            dir: textures.join("heads"), data: data.to_path_buf(), emit,
            profiles: Mutex::new(profiles), names: Default::default(), fail: Default::default(),
            rendered: Default::default(), inflight: Default::default(), next: Mutex::new(0),
            save_soon: AtomicBool::new(false), guessed: Default::default(), retry_soon: AtomicBool::new(false),
            defaults: Mutex::new(None), building: Default::default(),
        })
    }

    fn textures(&self) -> PathBuf { self.data.join("textures") }
    fn cracked_file(&self) -> PathBuf { self.data.join("crackedskins.json") }

    pub fn cracked(&self) -> Value {
        std::fs::read_to_string(self.cracked_file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}))
    }
    pub fn set_cracked(&self, store: &Value) -> Result<()> {
        std::fs::write(self.cracked_file(), serde_json::to_string_pretty(store)?)?;
        Ok(())
    }

    fn cooling(&self, k: &str) -> bool { now() < self.fail.lock().get(k).copied().unwrap_or(0) }
    fn cool(&self, k: &str, ms: i64) { self.fail.lock().insert(k.to_string(), now() + ms); }

    /// Written now if a save is waiting (the launcher is closing).
    pub fn save_now(&self) {
        if !self.save_soon.swap(false, Ordering::SeqCst) { return; }
        let m = self.profiles.lock().clone();
        let _ = std::fs::create_dir_all(self.textures());
        let _ = std::fs::write(self.textures().join("profilecache.json"), serde_json::to_string_pretty(&m).unwrap_or_default());
    }

    fn profiles_changed(self: &Arc<Self>) {
        if self.save_soon.swap(true, Ordering::SeqCst) { return; }
        let me = self.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            me.save_now();
        });
    }

    /// One request to Mojang at a time per key, spaced out.
    async fn turn(&self, key: &str) -> tokio::sync::OwnedMutexGuard<()> {
        let lock = self.inflight.lock().entry(key.to_string()).or_default().clone();
        let guard = lock.lock_owned().await;
        let wait = {
            let mut n = self.next.lock();
            let wait = (*n - now()).max(0);
            *n = now() + wait + MOJANG_GAP;
            wait
        };
        if wait > 0 { tokio::time::sleep(std::time::Duration::from_millis(wait as u64)).await; }
        guard
    }

    /// The texture hash Mojang serves for a uuid (with slim, cape and name).
    pub async fn profile(self: &Arc<Self>, uuid: &str) -> Option<Profile> {
        let key = strip(uuid);
        if key.is_empty() { return None; }
        let fresh = |p: &Option<Profile>| p.as_ref().map(|p| now() - p.at < PROFILE_TTL).unwrap_or(false);
        let hit = self.profiles.lock().get(&key).cloned();
        if fresh(&hit) { return hit; }
        if self.cooling(&format!("p:{key}")) { return hit; }
        let _turn = self.turn(&format!("p:{key}")).await;
        let hit = self.profiles.lock().get(&key).cloned();
        if fresh(&hit) { return hit; }
        let r = async {
            let res = crate::http::CLIENT.get(format!("https://sessionserver.mojang.com/session/minecraft/profile/{key}")).send().await?;
            if res.status().as_u16() == 429 { return Ok(None); }
            if !res.status().is_success() { bail!("profile {}", res.status().as_u16()); }
            let prof: Value = res.json().await?;
            let tex = prof["properties"].as_array().into_iter().flatten().find(|p| p["name"] == "textures").ok_or_else(|| anyhow!("no textures property"))?;
            let decoded: Value = serde_json::from_slice(&b64().decode(tex["value"].as_str().unwrap_or(""))?)?;
            let url = decoded.pointer("/textures/SKIN/url").and_then(|v| v.as_str()).unwrap_or("");
            Ok(Some(Profile {
                hash: url.rsplit('/').next().filter(|s| !s.is_empty()).map(String::from),
                slim: decoded.pointer("/textures/SKIN/metadata/model").and_then(|v| v.as_str()) == Some("slim"),
                cape: decoded.pointer("/textures/CAPE/url").and_then(|v| v.as_str()).map(String::from),
                name: prof["name"].as_str().map(String::from),
                at: now(),
            }))
        }.await;
        match r {
            Ok(Some(p)) => { self.profiles.lock().insert(key, p.clone()); self.profiles_changed(); Some(p) }
            // Asked too often: a fact about this minute, not about the player.
            Ok(None) => { self.cool(&format!("p:{key}"), 60_000); hit }
            Err(e) => { self.cool(&format!("p:{key}"), FAIL_TTL); eprintln!("head: no profile for {key}: {e}"); hit }
        }
    }

    /// A name to its uuid, with Mojang's spelling of the name.
    pub async fn uuid_for_name(&self, name: &str) -> Option<(String, String)> {
        let key = name.trim().to_lowercase();
        if key.is_empty() { return None; }
        let fresh = |h: &Option<NameHit>| h.as_ref().map(|h| now() - h.at < PROFILE_TTL).unwrap_or(false);
        let out = |h: Option<NameHit>| h.and_then(|h| h.uuid.map(|u| (u, h.name.unwrap_or_else(|| name.trim().to_string()))));
        let hit = self.names.lock().get(&key).cloned();
        if fresh(&hit) || self.cooling(&format!("n:{key}")) { return out(hit); }
        let _turn = self.turn(&format!("n:{key}")).await;
        let hit = self.names.lock().get(&key).cloned();
        if fresh(&hit) { return out(hit); }
        let r = async {
            let res = crate::http::CLIENT.get(format!("https://api.mojang.com/users/profiles/minecraft/{}", urlencoding::encode(&key))).send().await?;
            let st = res.status().as_u16();
            if st == 429 { return Ok(None); }
            if st == 404 || st == 204 { return Ok(Some(NameHit { uuid: None, name: None, at: now() })); }
            if !res.status().is_success() { bail!("names {st}"); }
            let j: Value = res.json().await?;
            Ok(Some(NameHit { uuid: j["id"].as_str().map(String::from), name: j["name"].as_str().map(String::from), at: now() }))
        }.await;
        match r {
            Ok(Some(h)) => { self.names.lock().insert(key, h.clone()); out(Some(h)) }
            Ok(None) => { self.cool(&format!("n:{key}"), 60_000); out(hit) }
            Err(e) => { self.cool(&format!("n:{key}"), FAIL_TTL); eprintln!("head: could not resolve \"{key}\": {e}"); out(hit) }
        }
    }

    /// A skin PNG by its texture hash, kept on disk for good.
    pub async fn skin_by_hash(&self, hash: &str) -> Result<Vec<u8>> {
        if !hash.chars().all(|c| c.is_ascii_hexdigit()) || hash.is_empty() { bail!("not a texture hash"); }
        let file = self.dir.join(format!("tex-{hash}.png"));
        if let Ok(b) = tokio::fs::read(&file).await { return Ok(b); }
        let res = crate::http::CLIENT.get(format!("{TEXTURES_BASE}{hash}")).send().await?;
        if !res.status().is_success() { bail!("textures.minecraft.net says {}", res.status().as_u16()); }
        let buf = res.bytes().await?.to_vec();
        if !is_png(&buf) { bail!("not a PNG"); }
        let _ = tokio::fs::create_dir_all(&self.dir).await;
        let _ = tokio::fs::write(&file, &buf).await;
        Ok(buf)
    }

    /// A head out of a skin in hand, keyed by its content.
    pub async fn render_png(&self, png: &[u8], id: &str) -> Result<String> {
        if let Some(u) = self.rendered.lock().0.get(id) { return Ok(u.clone()); }
        let file = self.dir.join(format!("{id}.png"));
        let bytes = match tokio::fs::read(&file).await {
            Ok(b) => b,
            Err(_) => {
                let out = head_from_skin(png)?;
                let _ = tokio::fs::create_dir_all(&self.dir).await;
                let _ = tokio::fs::write(&file, &out).await;
                out
            }
        };
        let url = format!("data:image/png;base64,{}", b64().encode(&bytes));
        let mut r = self.rendered.lock();
        if r.1.len() >= RENDER_MAX { let old = r.1.remove(0); r.0.remove(&old); }
        r.0.insert(id.to_string(), url.clone());
        r.1.push(id.to_string());
        Ok(url)
    }

    async fn render_hash(&self, hash: &str) -> Result<String> { let png = self.skin_by_hash(hash).await?; self.render_png(&png, hash).await }

    // ── The default skins ──

    fn defaults_file(&self) -> PathBuf { self.textures().join("defaultskins.json") }

    pub fn cached_defaults(&self) -> Option<(String, Arc<Vec<DefaultSkin>>)> {
        let f = self.defaults_file();
        let mtime = std::fs::metadata(&f).and_then(|m| m.modified()).ok()?;
        if let Some((m, v, l)) = self.defaults.lock().clone() { if m == mtime { return Some((v, l)); } }
        let j: Value = serde_json::from_str(&std::fs::read_to_string(&f).ok()?).ok()?;
        let skins: Vec<DefaultSkin> = serde_json::from_value(j["skins"].clone()).ok()?;
        if skins.is_empty() { return None; }
        let v = j["version"].as_str().unwrap_or("").to_string();
        let l = Arc::new(skins);
        *self.defaults.lock() = Some((mtime, v.clone(), l.clone()));
        Some((v, l))
    }

    /// The nine defaults out of the latest release's client jar, once per
    /// release. The jar is kept in cache/jars for the icon renderer.
    pub async fn build_defaults(&self) -> Result<()> {
        let _one = self.building.lock().await;
        let manifest: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
        let latest = manifest["latest"]["release"].as_str().ok_or_else(|| anyhow!("no latest release"))?.to_string();
        if self.cached_defaults().map(|(v, _)| v == latest).unwrap_or(false) { return Ok(()); }
        let url = manifest["versions"].as_array().into_iter().flatten().find(|v| v["id"] == latest.as_str()).and_then(|v| v["url"].as_str()).ok_or_else(|| anyhow!("no {latest} in the manifest"))?;
        let vj: Value = crate::http::get_json(url).await?;
        let jar_url = vj.pointer("/downloads/client/url").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("no client jar"))?;
        let keep = cached_jar_path(&self.data, &latest);
        if !keep.is_file() {
            let bytes = crate::http::CLIENT.get(jar_url).send().await?.error_for_status()?.bytes().await?;
            if let Some(d) = keep.parent() { std::fs::create_dir_all(d)?; }
            let tmp = keep.with_extension("jar.part");
            std::fs::write(&tmp, &bytes)?;
            std::fs::rename(&tmp, &keep)?;
        }
        let jar = keep.clone();
        let skins = tokio::task::spawn_blocking(move || -> Result<Vec<DefaultSkin>> {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&jar)?)?;
            let mut out = vec![];
            for i in 0..z.len() {
                let mut e = z.by_index(i)?;
                let p = e.name().to_string();
                let Some(rest) = p.strip_prefix("assets/minecraft/textures/entity/player/") else { continue };
                let Some((model, file)) = rest.split_once('/') else { continue };
                if (model != "wide" && model != "slim") || !file.ends_with(".png") || file.contains('/') { continue; }
                let mut buf = vec![];
                std::io::Read::read_to_end(&mut e, &mut buf)?;
                out.push(DefaultSkin { name: file.trim_end_matches(".png").into(), model: model.into(), base64: b64().encode(buf) });
            }
            out.sort_by(|a, b| a.name.cmp(&b.name).then(a.model.cmp(&b.model)));
            Ok(out)
        }).await??;
        if skins.is_empty() { bail!("no player textures in the client jar"); }
        std::fs::create_dir_all(self.textures())?;
        std::fs::write(self.defaults_file(), serde_json::to_string(&json!({ "version": latest, "skins": skins }))?)?;
        Ok(())
    }

    /// Which default an account gets, when the nine are known.
    pub fn default_for(&self, uuid: &str, name: &str, offline: bool) -> Option<DefaultSkin> {
        let (_, list) = self.cached_defaults()?;
        Some(list[default_index(&identity(uuid, name, offline), list.len())].clone())
    }

    /// `mc:defaultSkinFor`.
    pub async fn default_skin_value(&self, uuid: &str, name: &str, offline: bool) -> Value {
        if let Some(d) = self.default_for(uuid, name, offline) { return json!(d); }
        let model = legacy_model(&identity(uuid, name, offline));
        match self.skin_by_hash(if model == "slim" { LEGACY_SLIM } else { LEGACY_CLASSIC }).await {
            Ok(png) => json!({ "name": if model == "slim" { "alex" } else { "steve" }, "model": if model == "slim" { "slim" } else { "wide" }, "base64": b64().encode(png) }),
            Err(e) => json!({ "error": e.to_string() }),
        }
    }

    async fn default_head(&self, uuid: &str, name: &str, offline: bool) -> Result<Value> {
        if let Some(d) = self.default_for(uuid, name, offline) {
            let png = b64().decode(&d.base64)?;
            return Ok(json!({ "url": self.render_png(&png, &content_key(&png)).await?, "from": "default" }));
        }
        let model = legacy_model(&identity(uuid, name, offline));
        Ok(json!({ "url": self.render_hash(if model == "slim" { LEGACY_SLIM } else { LEGACY_CLASSIC }).await?, "from": "default" }))
    }

    // ── When Mojang will not say ──

    /// What we have on disk from Mojang's last answer, or what a signed-in
    /// account says about itself. (png, slim, cape, via)
    async fn somewhere_else(self: &Arc<Self>, uuid: &str, player_id: &Value, players: &[Value]) -> Option<(Vec<u8>, bool, Option<String>, &'static str)> {
        let key = strip(uuid);
        if key.len() != 32 || !key.chars().all(|c| c.is_ascii_hexdigit()) { return None; }
        let known = self.profiles.lock().get(&key).cloned();
        if let Some(p) = known {
            if let Some(h) = &p.hash {
                if let Ok(png) = tokio::fs::read(self.dir.join(format!("tex-{h}.png"))).await { return Some((png, p.slim, p.cape, "what we had on disk")); }
            }
        }
        let mine = players.iter().find(|p| (!player_id.is_null() && crate::accounts::same_id(&p["id"], player_id))
            || strip(p.pointer("/auth/uuid").and_then(|v| v.as_str()).unwrap_or("")) == key)?;
        let token = mine.pointer("/auth/access_token").and_then(|v| v.as_str()).filter(|t| !t.is_empty() && *t != "0")?;
        let said = profile_from_services(token).await?;
        let hash = said["hash"].as_str()?.to_string();
        let slim = said["slim"] == true;
        let cape = said["cape"].as_str().map(String::from);
        self.profiles.lock().insert(key, Profile { hash: Some(hash.clone()), slim, cape: cape.clone(), name: said["name"].as_str().map(String::from), at: now() });
        self.profiles_changed();
        let png = self.skin_by_hash(&hash).await.ok()?;
        Some((png, slim, cape, "the account itself"))
    }

    /// Remembers a player drawn as a default we were not sure of, and asks
    /// about them again a little after the cool-down.
    fn guessed(self: &Arc<Self>, uuid: &str) {
        self.guessed.lock().insert(strip(uuid));
        if self.retry_soon.swap(true, Ordering::SeqCst) { return; }
        let me = self.clone();
        tokio::spawn(async move {
            let mut wait = 65u64;
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
                let want: Vec<String> = me.guessed.lock().iter().cloned().collect();
                let mut told = false;
                for u in want {
                    me.fail.lock().remove(&format!("p:{u}"));
                    if me.profile(&u).await.and_then(|p| p.hash).is_some() { me.guessed.lock().remove(&u); told = true; }
                }
                if told { me.emit.emit("heads-changed", json!({})); }
                if me.guessed.lock().is_empty() { me.retry_soon.store(false, Ordering::SeqCst); return; }
                wait = 600;
            }
        });
    }

    /// `head:get`: `{ url, from }`, from being "skin", "offline-skin" or "default".
    pub async fn head(self: &Arc<Self>, o: &Value, players: &[Value]) -> Value {
        let (name, offline) = (o["name"].as_str().unwrap_or(""), o["offline"] == true);
        let mut id = strip(o["uuid"].as_str().unwrap_or(""));
        let pid = &o["playerId"];
        if !pid.is_null() {
            let c = self.cracked();
            if let Some(b) = c[crate::ipc::s(pid)]["base64"].as_str() {
                if let Ok(png) = b64().decode(strip_data_url(b)) {
                    if let Ok(url) = self.render_png(&png, &content_key(&png)).await { return json!({ "url": url, "from": "offline-skin" }); }
                }
            }
        }
        if !offline {
            if id.is_empty() && !name.is_empty() { id = self.uuid_for_name(name).await.map(|x| x.0).unwrap_or_default(); }
            if !id.is_empty() {
                if let Some(h) = self.profile(&id).await.and_then(|p| p.hash) {
                    if let Ok(url) = self.render_hash(&h).await { return json!({ "url": url, "from": "skin" }); }
                }
                if let Some((png, _, _, via)) = self.somewhere_else(&id, pid, players).await {
                    if let Ok(url) = self.render_png(&png, &content_key(&png)).await { return json!({ "url": url, "from": "skin", "via": via }); }
                }
                self.guessed(&id);
            }
        }
        self.default_head(&id, name, offline).await.unwrap_or_else(|_| json!({ "url": Value::Null, "from": "none" }))
    }

    /// `head:skin`: the whole sheet, `{ base64, slim, from, capeUrl?, guessed? }`.
    pub async fn skin(self: &Arc<Self>, o: &Value, players: &[Value]) -> Value {
        let (name, offline) = (o["name"].as_str().unwrap_or(""), o["offline"] == true);
        let mut id = strip(o["uuid"].as_str().unwrap_or(""));
        let pid = &o["playerId"];
        if !pid.is_null() {
            let c = self.cracked();
            let e = &c[crate::ipc::s(pid)];
            if let Some(b) = e["base64"].as_str() {
                return json!({ "base64": strip_data_url(b), "slim": e["variant"] == "slim", "from": "offline-skin" });
            }
        }
        if !offline {
            if id.is_empty() && !name.is_empty() { id = self.uuid_for_name(name).await.map(|x| x.0).unwrap_or_default(); }
            if !id.is_empty() {
                if let Some(p) = self.profile(&id).await {
                    if let Some(h) = &p.hash {
                        if let Ok(png) = self.skin_by_hash(h).await {
                            return json!({ "base64": b64().encode(png), "slim": p.slim, "from": "skin", "capeUrl": p.cape });
                        }
                    }
                }
                if let Some((png, slim, cape, via)) = self.somewhere_else(&id, pid, players).await {
                    return json!({ "base64": b64().encode(png), "slim": slim, "from": "skin", "via": via, "guessed": false, "capeUrl": cape });
                }
            }
        }
        let guessed = !offline && !id.is_empty();
        if guessed { self.guessed(&id); }
        match self.default_skin_value(&id, name, offline).await {
            v if v.get("error").is_some() => v,
            v => json!({ "base64": v["base64"], "slim": v["model"] == "slim", "from": "default", "guessed": guessed }),
        }
    }

    /// What a skin change from this launcher left the account wearing (or
    /// None when that could not be found out, so the old answer is dropped).
    /// `cape`: the one worn now when known (`Some(None)` for none), else the
    /// one remembered is kept.
    pub fn learned(self: &Arc<Self>, uuid: &str, now_is: Option<(String, bool)>, cape: Option<Option<String>>) {
        let key = strip(uuid).to_lowercase();
        match now_is {
            Some((hash, slim)) => { let cape = cape.unwrap_or_else(|| self.profiles.lock().get(&key).and_then(|p| p.cape.clone())); self.profiles.lock().insert(key.clone(), Profile { hash: Some(hash), slim, cape, name: None, at: now() }); }
            None => { self.profiles.lock().remove(&key); }
        }
        self.fail.lock().remove(&format!("p:{key}"));
        self.guessed.lock().remove(&key);
        self.profiles_changed();
    }

    /// The uuid's name, as Mojang last said it.
    pub async fn name_of(self: &Arc<Self>, uuid: &str) -> Option<String> { self.profile(uuid).await.and_then(|p| p.name) }
}

pub fn strip_data_url(b: &str) -> &str {
    if b.starts_with("data:image/") { b.split_once(',').map(|x| x.1).unwrap_or(b) } else { b }
}

/// Where a downloaded client jar is kept (shared with the icon renderer).
pub fn cached_jar_path(data: &Path, version: &str) -> PathBuf {
    let safe: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' { c } else { '_' }).collect();
    data.join("cache").join("jars").join(format!("{safe}.jar"))
}

/// What an account says about itself, with its own token
/// (api.minecraftservices.com, a different service from the session server).
pub async fn profile_from_services(token: &str) -> Option<Value> {
    let res = crate::http::CLIENT.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(token).send().await.ok()?;
    if !res.status().is_success() { return None; }
    let data: Value = res.json().await.ok()?;
    let skins = data["skins"].as_array().cloned().unwrap_or_default();
    let skin = skins.iter().find(|s| s["state"].as_str().map(|x| x.eq_ignore_ascii_case("ACTIVE")).unwrap_or(false)).or(skins.first())?;
    let url = skin["url"].as_str()?;
    let cape = data["capes"].as_array().into_iter().flatten().find(|c| c["state"].as_str().map(|x| x.eq_ignore_ascii_case("ACTIVE")).unwrap_or(false));
    Some(json!({
        "hash": url.rsplit('/').next(), "url": url,
        "slim": skin["variant"].as_str().map(|v| v.eq_ignore_ascii_case("SLIM")).unwrap_or(false),
        "cape": cape.and_then(|c| c["url"].as_str()), "id": data["id"], "name": data["name"],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_choice_matches_java() {
        // Java: new UUID(0x0123456789abcdefL, 0xfedcba9876543210L).hashCode()
        //   hilo = hi ^ lo = 0xffffffffffffffff; (int)(hilo >> 32) ^ (int)hilo = 0
        assert_eq!(default_index("0123456789abcdeffedcba9876543210", 9), 0);
        // hilo = 0x0000000100000000 -> (1) ^ (0) = 1
        assert_eq!(default_index("00000001000000000000000000000000", 9), 1);
        // A negative hash is floor-modded: hilo = 0x00000000ffffffff -> -1 -> 8
        assert_eq!(default_index("00000000ffffffff0000000000000000", 9), 8);
        assert_eq!(legacy_model("00000001000000000000000000000000"), "slim");
        assert_eq!(legacy_model("00000002000000000000000000000000"), "classic");
    }

    #[test]
    fn head_is_face_with_hat() {
        let mut img = image::RgbaImage::new(64, 64);
        for y in 8..16 { for x in 8..16 { img.put_pixel(x, y, image::Rgba([255, 0, 0, 255])); } }
        img.put_pixel(40, 8, image::Rgba([0, 0, 255, 255]));
        let mut png = std::io::Cursor::new(vec![]);
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let head = image::load_from_memory(&head_from_skin(png.get_ref()).unwrap()).unwrap().to_rgba8();
        assert_eq!(head.dimensions(), (8, 8));
        assert_eq!(head.get_pixel(0, 0).0, [0, 0, 255, 255]);
        assert_eq!(head.get_pixel(1, 0).0, [255, 0, 0, 255]);
    }

    #[test]
    fn legacy_opaque_overlay_is_ignored() {
        let mut img = image::RgbaImage::from_pixel(64, 32, image::Rgba([0, 255, 0, 255]));
        for y in 8..16 { for x in 8..16 { img.put_pixel(x, y, image::Rgba([255, 0, 0, 255])); } }
        let mut png = std::io::Cursor::new(vec![]);
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let head = image::load_from_memory(&head_from_skin(png.get_ref()).unwrap()).unwrap().to_rgba8();
        assert_eq!(head.get_pixel(3, 3).0, [255, 0, 0, 255]);
    }
}
