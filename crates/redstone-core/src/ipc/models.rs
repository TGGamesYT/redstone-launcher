//! Block, item and entity models as icons: where an instance's assets come
//! from (its packs, its mods, its dev projects, the client jar from disk or
//! read over HTTP), the searchable catalogue, a model ready for the page's
//! renderer, block faces to tile, entity layers dressed in the right skins,
//! a version's own icon, and title-screen panoramas.
//! backend/icon-models.js and its wiring in main.js, in Rust.

use super::{arg, s, Backend};
use crate::entity_models as em;
use crate::model_assets::{self as ma, Source, Stack};
use crate::version_icons as vi;
use anyhow::Result;
use futures::future::BoxFuture;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::OnceCell;

const LEGACY_TEXTURE_VERSION: &str = "1.13.2";
const FLATTENING: &str = "1.14";
const STACK_CACHE_MAX: usize = 10;
const STACK_TTL: Duration = Duration::from_secs(600);
const JARS_KEPT: usize = 6;
const OLDEST_ENTITY_VERSION: &str = "1.17.1";

/// An entity catalogue: names in order, each with its flattened layer.
#[derive(Default)]
pub struct Layers { pub list: Vec<(String, Value)>, at: HashMap<String, usize> }
impl Layers {
    fn from(list: Vec<(String, Value)>) -> Self { let at = list.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect(); Layers { list, at } }
    pub fn get(&self, k: &str) -> Option<&Value> { self.at.get(k).map(|&i| &self.list[i].1) }
    fn keys(&self) -> impl Iterator<Item = &String> { self.list.iter().map(|x| &x.0) }
}

pub struct St {
    pub models: Arc<Stack>,
    pub textures: Arc<Stack>,
    pub index: ma::Index,
    pub version: Option<String>,
    pub profile_id: Option<String>,
    pub overrides: bool,
    mod_entities: OnceCell<Arc<Layers>>,
}

type Cell<T> = Arc<OnceCell<T>>;

#[derive(Default)]
pub struct State {
    jars: Mutex<HashMap<String, Cell<Option<Arc<Source>>>>>,
    keeping: Mutex<HashSet<String>>,
    no_keep: AtomicUsize,
    stacks: Mutex<Vec<(String, Instant, Cell<Option<Arc<St>>>)>>,
    fallback: Mutex<Option<String>>,
    entities: Mutex<HashMap<String, Cell<Arc<Layers>>>>,
    colormaps: Mutex<HashMap<String, Cell<Option<[u8; 3]>>>>,
    coverage: Mutex<HashMap<String, Cell<Option<f64>>>>,
    banners: Mutex<HashMap<String, Value>>,
    panoramas: Mutex<HashMap<String, Value>>,
    pack_panoramas: Mutex<HashMap<String, (String, Value)>>,
}

fn cell<T>(m: &Mutex<HashMap<String, Cell<T>>>, k: &str) -> Cell<T> { m.lock().entry(k.to_string()).or_insert_with(|| Arc::new(OnceCell::new())).clone() }
fn log(m: &str) { eprintln!("{m}"); }
fn re(p: &str) -> regex::Regex { regex::Regex::new(p).unwrap() }
fn js_num(n: f64) -> String { if n == n.trunc() && n.abs() < 1e21 { format!("{}", n as i64) } else { format!("{n}") } }
fn nstr(v: &Value) -> String { match v { Value::Number(n) => js_num(n.as_f64().unwrap_or(0.0)), o => s(o) } }
fn truthy(v: &Value) -> bool { ma::truthy(v) }
fn with_faces(el: &Value, f: impl Fn(&str) -> String) -> Value {
    let mut faces = Map::new();
    for (d, fc) in el["faces"].as_object().into_iter().flatten() {
        let mut fc = fc.clone();
        let t = f(&s(&fc["texture"]));
        fc["texture"] = json!(t);
        faces.insert(d.clone(), fc);
    }
    Value::Object(faces)
}
fn set(el: &Value, kv: &[(&str, Value)]) -> Value { let mut e = el.clone(); for (k, v) in kv { e[*k] = v.clone(); } e }

// ── 4x4 matrices, column-major ─────────────────────────────────────────────
type M4 = [f64; 16];
fn mmul(a: &M4, b: &M4) -> M4 { em::mmul(a, b) }
const ID: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
fn translate(x: f64, y: f64, z: f64) -> M4 { [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.] }
fn rot(axis: &str, r: f64) -> M4 {
    let (c, s) = (r.cos(), r.sin());
    match axis { "x" => [1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.], "z" => [c, s, 0., 0., -s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.], _ => [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.] }
}
fn about(axis: &str, r: f64, o: [f64; 3]) -> M4 { mmul(&mmul(&translate(o[0], o[1], o[2]), &rot(axis, r)), &translate(-o[0], -o[1], -o[2])) }
fn m_of(v: &Value) -> Option<M4> { let a = v.as_array().filter(|a| a.len() == 16)?; let mut m = [0.0; 16]; for i in 0..16 { m[i] = a[i].as_f64().unwrap_or(f64::NAN); } Some(m) }
fn jm(m: &M4) -> Value { json!(m.iter().map(|v| serde_json::Number::from_f64(*v).map(Value::Number).unwrap_or(Value::Null)).collect::<Vec<_>>()) }
fn rotate_about(x: f64, y: f64) -> M4 {
    let (rx, ry) = (-x * PI / 180.0, -y * PI / 180.0);
    let (cx, sx, cy, sy) = (rx.cos(), rx.sin(), ry.cos(), ry.sin());
    let mut r = [cy, sx * sy, -cx * sy, 0., 0., cx, sx, 0., sy, -sx * cy, cx * cy, 0., 0., 0., 0., 1.];
    let t = [8.0, 8.0, 8.0];
    for i in 0..3 { r[12 + i] = t[i] - (r[i] * t[0] + r[4 + i] * t[1] + r[8 + i] * t[2]); }
    r
}

// ── Where a jar is ──────────────────────────────────────────────────────────
pub fn find_client_jar(b: &Backend, version: &str) -> Option<PathBuf> {
    for e in std::fs::read_dir(b.paths.clients()).ok()?.flatten() {
        let p = e.path().join("versions").join(version).join(format!("{version}.jar"));
        if p.exists() { return Some(p); }
    }
    None
}
fn downloaded_versions(b: &Backend) -> Vec<String> {
    let mut seen: Vec<String> = vec![];
    for e in std::fs::read_dir(b.paths.clients()).into_iter().flatten().flatten() {
        for v in std::fs::read_dir(e.path().join("versions")).into_iter().flatten().flatten() {
            let n = v.file_name().to_string_lossy().into_owned();
            if v.path().join(format!("{n}.jar")).exists() && !seen.contains(&n) { seen.push(n); }
        }
    }
    seen
}

pub fn jar_source(b: &Arc<Backend>, version: &str) -> BoxFuture<'static, Option<Arc<Source>>> {
    let b = b.clone();
    let v = version.trim().to_string();
    Box::pin(async move {
        if v.is_empty() { return None; }
        let c = cell(&b.models.jars, &v);
        c.get_or_init(|| async {
            if let Some(local) = find_client_jar(&b, &v) {
                let label = format!("{v} jar");
                if let Some(s) = tokio::task::spawn_blocking(move || Source::zip(&label, "jar", &local)).await.ok().flatten() { return Some(s); }
            }
            let cached = ma::cached_jar_path(&b.paths.data, &v);
            if cached.exists() {
                if let Ok(f) = std::fs::File::options().write(true).open(&cached) { let _ = f.set_modified(std::time::SystemTime::now()); }
                let label = format!("{v} jar");
                if let Some(s) = tokio::task::spawn_blocking(move || Source::zip(&label, "jar", &cached)).await.ok().flatten() { return Some(s); }
            }
            let manifest = vi::manifest_index().await;
            let meta = manifest.get(&v)?.clone();
            let vj: Value = match crate::http::get_json(&meta.url).await { Ok(j) => j, Err(e) => { log(&format!("icon models: no jar for {v}: {e}")); return None } };
            let url = vj["downloads"]["client"]["url"].as_str()?.to_string();
            keep_jar(&b, &v, &url, vj["downloads"]["client"]["sha1"].as_str().map(String::from), vj["downloads"]["client"]["size"].as_u64().unwrap_or(0));
            let r = Source::remote(&format!("{v} jar"), "jar", &url).await;
            if r.is_none() { log(&format!("icon models: could not open {v} jar over HTTP")); }
            r
        }).await.clone()
    })
}

fn keep_jar(b: &Arc<Backend>, version: &str, url: &str, sha1: Option<String>, size: u64) {
    if b.models.no_keep.load(Ordering::SeqCst) > 0 { return; }
    if !b.models.keeping.lock().insert(version.to_string()) { return; }
    let (b, version, url) = (b.clone(), version.to_string(), url.to_string());
    tokio::spawn(async move {
        let dest = ma::cached_jar_path(&b.paths.data, &version);
        let part = dest.with_extension("jar.part");
        let r: Result<()> = async {
            if let Some(p) = dest.parent() { tokio::fs::create_dir_all(p).await?; }
            let res = crate::http::CLIENT.get(&url).send().await?;
            if !res.status().is_success() { anyhow::bail!("HTTP {}", res.status().as_u16()); }
            let buf = res.bytes().await?;
            if size > 0 && buf.len() as u64 != size { anyhow::bail!("got {} bytes, expected {size}", buf.len()); }
            if let Some(want) = &sha1 {
                use sha1::Digest;
                if hex::encode(sha1::Sha1::digest(&buf)) != *want { anyhow::bail!("the checksum does not match"); }
            }
            tokio::fs::write(&part, &buf).await?;
            tokio::fs::rename(&part, &dest).await?;
            prune_jars(&dest);
            Ok(())
        }.await;
        match r {
            Ok(()) => log(&format!("icon models: kept the {version} jar, so the picker reads it from disk from now on")),
            Err(e) => { let _ = std::fs::remove_file(&part); log(&format!("icon models: could not keep the {version} jar: {e}")); b.models.keeping.lock().remove(&version); }
        }
    });
}
fn prune_jars(keep: &Path) {
    let Some(dir) = keep.parent() else { return };
    let mut jars: Vec<(PathBuf, std::time::SystemTime)> = std::fs::read_dir(dir).into_iter().flatten().flatten()
        .filter(|e| e.file_name().to_string_lossy().ends_with(".jar")).filter_map(|e| Some((e.path(), e.metadata().ok()?.modified().ok()?))).collect();
    jars.sort_by(|a, b| b.1.cmp(&a.1));
    for (f, _) in jars.into_iter().skip(JARS_KEPT) { if f != keep { let _ = std::fs::remove_file(f); } }
}

// ── An instance's own packs, mods and projects ─────────────────────────────
fn profile(b: &Backend, id: &str) -> Option<Value> { crate::profiles::get(&b.paths, id) }
fn instance_root(b: &Backend, id: &str) -> PathBuf { profile(b, id).map(|p| crate::profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.clients().join(id)) }
fn dev_mod_roots(b: &Backend, id: &str) -> Vec<(String, Option<String>)> {
    super::dev::load(b).get(&format!("instance:{id}")).and_then(|e| e["mods"].as_array().cloned()).unwrap_or_default().iter()
        .filter(|m| m["root"].is_string()).map(|m| (s(&m["root"]), m["modId"].as_str().map(String::from))).collect()
}
pub fn project_resource_dirs(root: &Path) -> Vec<PathBuf> {
    let mut bases = vec![root.to_path_buf()];
    for sub in ["common", "fabric", "neoforge", "forge", "quilt"] { bases.push(root.join(sub)); }
    let mut out = vec![];
    for base in bases {
        for rel in [["src", "main", "resources"], ["src", "client", "resources"], ["src", "generated", "resources"], ["src", "main", "generated"]] {
            let d = base.join(rel[0]).join(rel[1]).join(rel[2]);
            if d.join("assets").is_dir() { out.push(d); }
        }
    }
    out
}
fn same_dir(a: &str, b: &str) -> bool { std::path::absolute(a).ok() == std::path::absolute(b).ok() }

async fn instance_sources(b: &Arc<Backend>, profile_id: Option<&str>) -> Vec<Arc<Source>> {
    let Some(pid) = profile_id else { return vec![] };
    let (b2, pid) = (b.clone(), pid.to_string());
    tokio::task::spawn_blocking(move || {
        let b = b2;
        let root = instance_root(&b, &pid);
        let mut out: Vec<Arc<Source>> = vec![];
        let enabled: HashSet<String> = crate::content::enabled_packs(&root).into_iter().map(|p| p.strip_prefix("file/").map(String::from).unwrap_or(p)).collect();
        let mut packs: Vec<(PathBuf, String, bool, bool)> = vec![];
        for e in std::fs::read_dir(root.join("resourcepacks")).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let is_dir = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            if is_dir || n.to_lowercase().ends_with(".zip") { packs.push((e.path(), n.clone(), is_dir, enabled.contains(&n))); }
        }
        packs.sort_by_key(|p| !p.3);
        for (full, name, dir, _) in packs {
            let s = if dir { Some(Source::dir(&name, "pack", &full)) } else { Source::zip(&name, "pack", &full) };
            if let Some(s) = s { out.push(s); } else { log(&format!("model assets: could not open {name}")); }
        }
        let mut roots: Vec<(String, Option<String>)> = vec![];
        if let Some(p) = profile(&b, &pid) { if let Some(r) = p.pointer("/project/root").and_then(|v| v.as_str()) { roots.push((r.into(), p.pointer("/project/modId").and_then(|v| v.as_str()).map(String::from))); } }
        for m in dev_mod_roots(&b, &pid) { if !roots.iter().any(|r| same_dir(&r.0, &m.0)) { roots.push(m); } }
        for (r, mod_id) in roots {
            let rp = PathBuf::from(&r);
            for dir in project_resource_dirs(&rp) {
                let rel = dir.strip_prefix(&rp).map(|x| x.to_string_lossy().replace('\\', "/")).unwrap_or_default();
                let label = format!("{} ({rel})", mod_id.clone().unwrap_or_else(|| rp.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()));
                out.insert(0, Source::dir(&label, "mod", &dir));
            }
        }
        let mut mods: Vec<std::fs::DirEntry> = std::fs::read_dir(root.join("mods")).into_iter().flatten().flatten().collect();
        mods.sort_by_key(|e| e.file_name());
        for e in mods {
            let n = e.file_name().to_string_lossy().into_owned();
            if !e.file_type().map(|t| t.is_file()).unwrap_or(false) || !n.to_lowercase().ends_with(".jar") { continue; }
            if let Some(s) = Source::zip(&n, "mod", &e.path()) { out.push(s); }
        }
        out
    }).await.unwrap_or_default()
}

pub async fn default_version(b: &Arc<Backend>) -> Option<String> {
    if let Some(v) = b.models.fallback.lock().clone() { return Some(v); }
    let mut have = downloaded_versions(b);
    have.sort_by(|x, y| vi::compare_versions(y, x));
    if let Some(v) = have.first() { *b.models.fallback.lock() = Some(v.clone()); return Some(v.clone()); }
    let m = vi::manifest_index().await;
    let latest = m.latest["release"].as_str().map(String::from)?;
    *b.models.fallback.lock() = Some(latest.clone());
    Some(latest)
}

#[derive(Clone)]
pub struct Q { pub profile_id: Option<String>, pub version: Option<String>, pub overrides: Option<bool> }
impl Q {
    fn from(o: &Value) -> Q {
        let pid = match &o["profileId"] { Value::Null => None, v => Some(nstr(v)) };
        Q { profile_id: pid, version: o["version"].as_str().filter(|v| !v.is_empty()).map(String::from), overrides: o["overrides"].as_bool().or_else(|| if o["overrides"].is_null() { None } else { Some(truthy(&o["overrides"])) }) }
    }
}

pub fn stack_for(b: &Arc<Backend>, q: &Q, default_overrides: bool) -> BoxFuture<'static, Option<Arc<St>>> {
    let (b, q) = (b.clone(), q.clone());
    Box::pin(async move {
        let overrides = q.overrides.unwrap_or(default_overrides);
        let version = match q.version.clone() { Some(v) => Some(v), None => default_version(&b).await };
        let key = format!("{}|{}|{}", q.profile_id.clone().unwrap_or("-".into()), version.clone().unwrap_or("-".into()), if overrides { "o" } else { "-" });
        let c = {
            let mut stacks = b.models.stacks.lock();
            let pos = stacks.iter().position(|x| x.0 == key);
            let fresh = pos.filter(|&i| q.profile_id.is_none() || stacks[i].1.elapsed() < STACK_TTL);
            match fresh {
                Some(i) => stacks[i].2.clone(),
                None => {
                    if let Some(i) = pos { stacks.remove(i); }
                    if stacks.len() >= STACK_CACHE_MAX { stacks.remove(0); }
                    let c: Cell<Option<Arc<St>>> = Arc::new(OnceCell::new());
                    stacks.push((key.clone(), Instant::now(), c.clone()));
                    c
                }
            }
        };
        c.get_or_init(|| async {
            let jar = match &version { Some(v) => jar_source(&b, v).await, None => None };
            let own = instance_sources(&b, q.profile_id.as_deref()).await;
            let mut sources: Vec<Arc<Source>> = vec![];
            if overrides { sources.extend(own.iter().cloned()); sources.extend(jar.iter().cloned()); } else { sources.extend(jar.iter().cloned()); sources.extend(own.iter().cloned()); }
            if sources.is_empty() { return None; }
            let models = Stack::new(sources);
            let mut textures = models.clone();
            if let Some(v) = &version {
                if vi::compare_versions(v, FLATTENING).is_lt() {
                    let legacy = jar_source(&b, LEGACY_TEXTURE_VERSION).await;
                    let borrowed: Vec<Arc<Source>> = [legacy, jar.clone()].into_iter().flatten().map(|s| Source::legacy_alias(&s)).collect();
                    let mut t: Vec<Arc<Source>> = vec![];
                    if overrides { t.extend(own.iter().cloned()); t.extend(borrowed); } else { t.extend(borrowed); t.extend(own.iter().cloned()); }
                    textures = Stack::new(t);
                }
            }
            let m2 = models.clone();
            let index = tokio::task::spawn_blocking(move || ma::index_stack(&m2)).await.ok()?;
            Some(Arc::new(St { models, textures, index, version: version.clone(), profile_id: q.profile_id.clone(), overrides, mod_entities: OnceCell::new() }))
        }).await.clone()
    })
}

// ── Entities ────────────────────────────────────────────────────────────────
async fn mappings_text(b: &Backend, version: &str) -> Option<String> {
    let file = b.paths.data.join("cache").join("mappings").join(format!("{}.txt", re(r"[^\w.\-]").replace_all(version, "_")));
    if let Ok(t) = tokio::fs::read_to_string(&file).await { return Some(t); }
    let manifest = vi::manifest_index().await;
    let meta = manifest.get(version)?.clone();
    let r: Result<String> = async {
        let vj: Value = crate::http::get_json(&meta.url).await?;
        let url = vj["downloads"]["client_mappings"]["url"].as_str().ok_or_else(|| anyhow::anyhow!("no mappings"))?.to_string();
        Ok(crate::http::CLIENT.get(url).send().await?.text().await?)
    }.await;
    match r {
        Ok(t) => { if let Some(p) = file.parent() { let _ = tokio::fs::create_dir_all(p).await; } let _ = tokio::fs::write(&file, &t).await; Some(t) }
        Err(e) => { log(&format!("icon models: no mappings for {version}: {e}")); None }
    }
}

pub fn entity_layers(b: &Arc<Backend>, version: Option<String>) -> BoxFuture<'static, Arc<Layers>> {
    let b = b.clone();
    Box::pin(async move {
        let v = version.clone().unwrap_or_default();
        let c = cell(&b.models.entities, &v);
        c.get_or_init(|| async {
            let own: Layers = async {
                let jar = jar_source(&b, &v).await?;
                let names: Vec<String> = (*jar.list()).clone();
                let maps = if names.iter().any(|n| n.starts_with("net/minecraft/client/model/")) { crate::mc_mappings::identity(&names) } else {
                    let text = mappings_text(&b, &v).await?;
                    tokio::task::spawn_blocking(move || crate::mc_mappings::parse(&text)).await.ok()?
                };
                let maps = Arc::new(maps);
                tokio::task::spawn_blocking(move || {
                    let mut e = em::EntityModels::new(vec![jar], maps, Box::new(log));
                    match e.layers() { Ok(l) => Some(Layers::from(l)), Err(err) => { log(&format!("icon models: {err}")); Some(Layers::default()) } }
                }).await.ok().flatten()
            }.await.unwrap_or_default();
            if !own.list.is_empty() || version.is_none() || vi::compare_versions(&v, OLDEST_ENTITY_VERSION).is_ge() { return Arc::new(own); }
            log(&format!("icon models: {v} has no layer definitions; using {OLDEST_ENTITY_VERSION}'s shapes"));
            entity_layers(&b, Some(OLDEST_ENTITY_VERSION.into())).await
        }).await.clone()
    })
}

async fn mod_entities_for(b: &Arc<Backend>, st: &Arc<St>, version: Option<&str>) -> Arc<Layers> {
    st.mod_entities.get_or_init(|| async {
        let v = st.version.clone().or(version.map(String::from)).unwrap_or_default();
        let client = jar_source(b, &v).await;
        let sources = st.models.sources.clone();
        tokio::task::spawn_blocking(move || Arc::new(Layers::from(em::mod_entity_layers(&sources, client.as_ref(), &log)))).await.unwrap_or_default()
    }).await.clone()
}

// ── Words ───────────────────────────────────────────────────────────────────
fn stem1(w: &str) -> String {
    let b = w.as_bytes();
    if b.len() >= 4 && b[b.len() - 1] == b's' && b[b.len() - 2] != b's' && b[b.len() - 4..b.len() - 1].iter().all(|c| c.is_ascii_lowercase()) { w[..w.len() - 1].to_string() } else { w.to_string() }
}
fn words(s: &str) -> Vec<String> { s.to_lowercase().split(['_', '/']).filter(|w| !w.is_empty()).map(stem1).collect() }
fn same_as(w: &str) -> Option<&'static [&'static str]> {
    Some(match w { "outer" => &["outer", "overlay"], "overlay" => &["overlay", "outer"], "armor" => &["armor", "armour"], "armour" => &["armour", "armor"], "leash" => &["leash", "lead"], "lead" => &["lead", "leash"], _ => return None })
}
fn carries(hay: &[String], w: &str) -> bool { match same_as(w) { Some(alts) => alts.iter().any(|x| hay.iter().any(|h| h == x)), None => hay.iter().any(|h| h == w) } }
fn same_words(a: &str, b: &str) -> bool { let (x, y): (HashSet<String>, HashSet<String>) = (words(a).into_iter().collect(), words(b).into_iter().collect()); x == y }
const OVERLAY_WORDS: [&str; 21] = ["overlay", "outer", "layer", "eyes", "armor", "armour", "beam", "exploding", "fireball", "wind", "saddle", "collar", "decor", "harness", "ropes", "glow", "shadow", "melting", "angry", "invulnerable", "charge"];
const PIECE_WORDS: [&str; 8] = ["base", "side", "head", "foot", "top", "bottom", "lid", "skull"];
const SOMETIMES: [&str; 18] = ["armor", "armour", "crackiness", "charge", "charged", "powered", "trim", "invulnerable", "exploding", "melting", "angry", "shadow", "saddle", "harness", "decor", "ropes", "carpet", "chest"];
fn worn(label: &str) -> bool { !label.split(|c: char| c.is_whitespace() || c == '_' || c == '/').any(|w| SOMETIMES.contains(&w.to_lowercase().as_str())) }
fn is_swirl(p: &str) -> bool { p.ends_with("/creeper_armor.png") || p.ends_with("/wither_armor.png") }
const TEX_ROOT: &str = "assets/minecraft/textures/entity/";
fn texture_by_name(n: &str) -> Option<&'static str> {
    Some(match n { "giant" => "entity/zombie/zombie.png", "shulker_bullet" => "entity/shulker/spark.png", "spin_attack" => "entity/trident_riptide.png", "player_head" => "entity/player/wide/steve.png", _ => return None })
}
const OVERLAY_GROW: f64 = 0.02;

#[derive(Clone)]
struct Choice { path: String, label: String, score: i64, folder: String, fname: String, fw: Vec<String>, layer: Option<String> }
fn choice_json(c: &Choice) -> Value { json!({ "path": c.path, "label": c.label, "layer": c.layer }) }

fn entity_texture_paths(stack: &Stack) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    let mut seen = HashSet::new();
    for s in &stack.sources { for n in s.list().iter() { if n.starts_with(TEX_ROOT) && n.ends_with(".png") && seen.insert(n.clone()) { out.push(n.clone()); } } }
    out
}

fn entity_texture_choices(stack: &Stack, name: &str, layers: &Layers, want_baby_override: Option<bool>) -> Vec<Choice> {
    let full = name.to_string();
    let base = full.split('/').next().unwrap_or("").to_string();
    let sub = full.contains('/').then(|| full.split('/').skip(1).collect::<Vec<_>>().join("_"));
    let want_baby = want_baby_override.unwrap_or_else(|| base.ends_with("_baby"));
    let stem0 = base.strip_suffix("_baby").unwrap_or(&base).to_string();
    let stem1_ = re(r"_(small|large|big|tiny|medium)$").replace(&stem0, "").into_owned();
    let stem = re(r"^(standing|wall|hanging|floor|ceiling)_").replace(&stem1_, "").into_owned();
    let squashed = stem.replace('_', "");
    let bare: HashSet<String> = words(&stem).into_iter().collect();
    let mut theirs: HashSet<String> = HashSet::new();
    for k in layers.keys() {
        if *k == full || k.contains('/') { continue; }
        let kw = words(k);
        if kw.is_empty() || !bare.iter().all(|w| kw.contains(w)) { continue; }
        for w in kw { if !bare.contains(&w) { theirs.insert(w); } }
    }
    let mut scored: Vec<Choice> = vec![];
    for p in entity_texture_paths(stack) {
        let file = &p[TEX_ROOT.len()..];
        let folder = file.rfind('/').map(|i| file[..i].to_string()).unwrap_or_default();
        let fname_full = &file[file.rfind('/').map(|i| i + 1).unwrap_or(0)..];
        let fname = fname_full.strip_suffix(".png").unwrap_or(fname_full).to_string();
        let fw = words(&fname);
        let extra: Vec<&String> = fw.iter().filter(|w| !bare.contains(*w)).collect();
        let spelt: Vec<String> = fname.to_lowercase().split(['_', '/']).filter(|w| !w.is_empty()).map(String::from).collect();
        let fold_w = words(&folder);
        let mut score: i64 = -1;
        if fname == stem { score = 100; }
        else if fname == squashed { score = 96; }
        else if same_words(&fname, &stem) { score = 92; }
        else if fw.len() > bare.len() && bare.iter().all(|w| fw.contains(w)) { score = 70; }
        else if folder == stem || folder == squashed { score = 50 - fw.len() as i64; }
        else if !fw.is_empty() && fw.iter().all(|w| bare.contains(w)) { score = 40 + fw.len() as i64; }
        else if !bare.is_empty() && bare.iter().all(|w| carries(&fw, w) || carries(&fold_w, w)) { score = 20 - fw.len() as i64; }
        if score < 0 { continue; }
        let is_overlay = extra.iter().any(|w| OVERLAY_WORDS.contains(&w.as_str()));
        if let Some(sub) = &sub {
            if !words(sub).iter().all(|w| match same_as(w) { Some(alts) => alts.iter().any(|x| fw.iter().any(|f| f == x)), None => fw.contains(w) }) { continue; }
            score += 30;
        } else if is_overlay { continue; }
        let is_baby = fw.iter().any(|w| w == "baby");
        if is_baby != want_baby { continue; }
        if folder == stem || folder == squashed { score += 12; } else if fold_w.iter().any(|w| bare.contains(w)) { score += 6; }
        if extra.iter().any(|w| *w == "temperate" || *w == "default" || *w == "normal") { score += 4; }
        score -= extra.iter().filter(|w| **w != "baby").count() as i64;
        score -= fw.iter().chain(fold_w.iter()).filter(|w| theirs.contains(*w)).count() as i64 * 20;
        let label0: Vec<&String> = spelt.iter().enumerate().filter(|(i, _)| fw.get(*i).map(|w| !bare.contains(w) && w != "baby").unwrap_or(true)).map(|(_, s)| s).collect();
        let label = if label0.is_empty() { fname.replace('_', " ") } else { label0.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" ") };
        scored.push(Choice { path: p.clone(), label, score, folder, fname, fw, layer: None });
    }
    scored.sort_by(|a, b| b.score.cmp(&a.score).then_with(|| a.path.cmp(&b.path)));
    if scored.is_empty() && want_baby { return entity_texture_choices(stack, name, layers, Some(false)); }
    if scored.is_empty() { return scored; }
    let home = scored[0].folder.clone();
    let mine: HashSet<String> = words(&stem).into_iter().collect();
    let squash = |s: &str| s.replace(['_', '/'], "");
    let others: Vec<&String> = layers.keys().filter(|n| **n != full && **n != base).collect();
    let count = |k: &str| layers.get(k).and_then(|l| l["elements"].as_array().map(|a| a.len())).unwrap_or(0);
    let my_boxes = layers.get(&full).or(layers.get(&base)).and_then(|l| l["elements"].as_array().map(|a| a.len())).unwrap_or(0);
    let same_shape = |l: &str| { let n = count(l); if n == 0 || my_boxes == 0 { return false; } (n as f64 - my_boxes as f64).abs() <= 2f64.max(n.max(my_boxes) as f64 * 0.3) };
    let owned_by = |fname: &str| others.iter().find(|l| fname == l.as_str() || squash(fname) == squash(l) || same_words(fname, l)).map(|l| l.to_string());
    let mut kept = vec![];
    for (i, c) in scored.into_iter().enumerate() {
        if i == 0 { kept.push(c); continue; }
        if c.folder != home { continue; }
        if !c.fw.is_empty() && c.fw.len() < mine.len() && c.fw.iter().all(|w| mine.contains(w)) { continue; }
        let owner = owned_by(&c.fname);
        if let Some(o) = &owner { if !same_shape(o) { continue; } }
        kept.push(Choice { layer: owner, ..c });
    }
    kept
}

struct TexFile { url: String, path: String, choices: Option<Vec<Choice>> }

async fn take(stack: &Stack, p: &str) -> Option<TexFile> { stack.get(p).await.map(|h| TexFile { url: ma::data_url(&h.0), path: p.into(), choices: None }) }

async fn entity_texture_file(stack: Option<&Arc<Stack>>, name: &str, want: Option<&str>, layers: &Layers) -> Option<TexFile> {
    let stack = stack?;
    if let Some(w) = want.filter(|w| !w.is_empty()) {
        if w.starts_with("data:image/") { return Some(TexFile { url: w.into(), path: w.into(), choices: Some(vec![]) }); }
        if let Some(mut got) = take(stack, w).await { got.choices = Some(entity_texture_choices(stack, name, layers, None)); return Some(got); }
    }
    if let Some(named) = texture_by_name(name) { if let Some(got) = take(stack, &format!("assets/minecraft/textures/{named}")).await { return Some(got); } }
    let choices = entity_texture_choices(stack, name, layers, None);
    for c in &choices { if let Some(mut got) = take(stack, &c.path).await { got.choices = Some(choices.clone()); return Some(got); } }
    None
}

fn measure_alpha(buf: &[u8]) -> Option<f64> {
    let img = ma::rgba(buf)?;
    let n = img.pixels().len();
    Some(if n == 0 { 0.0 } else { img.pixels().filter(|p| p[3] > 8).count() as f64 / n as f64 })
}
async fn texture_coverage(b: &Backend, stack: &Stack, p: &str) -> Option<f64> {
    let c = cell(&b.models.coverage, p);
    *c.get_or_init(|| async {
        let hit = stack.get(p).await?;
        tokio::task::spawn_blocking(move || measure_alpha(&hit.0)).await.ok().flatten()
    }).await
}

// ── Tints ───────────────────────────────────────────────────────────────────
fn tint_family(id: &str) -> &'static str {
    let n = id.to_lowercase();
    if n.contains("water") || n.contains("bubble_column") { "water" } else if n.contains("lily_pad") { "lily" } else if n.contains("redstone") { "redstone" } else if n.contains("leaves") || n.contains("vine") { "foliage" } else { "grass" }
}
async fn tint_for(b: &Backend, stack: &Stack, id: &str) -> [f64; 3] {
    match tint_family(id) {
        "water" => return [0x3F as f64 / 255.0, 0x76 as f64 / 255.0, 0xE4 as f64 / 255.0],
        "lily" => return [0x20 as f64 / 255.0, 0x80 as f64 / 255.0, 0x30 as f64 / 255.0],
        "redstone" => return [0xC8 as f64 / 255.0, 0.0, 0.0],
        _ => {}
    }
    let which = if tint_family(id) == "foliage" { "foliage" } else { "grass" };
    let c = cell(&b.models.colormaps, which);
    let got = *c.get_or_init(|| async {
        let hit = stack.get(&format!("assets/minecraft/textures/colormap/{which}.png")).await?;
        let img = ma::rgba(&hit.0)?;
        let (w, h) = img.dimensions();
        if w == 0 || h == 0 { return None; }
        let p = img.get_pixel(51.min(w - 1), 173.min(h - 1));
        Some([p[0], p[1], p[2]])
    }).await;
    match got {
        Some(c) => [c[0] as f64 / 255.0, c[1] as f64 / 255.0, c[2] as f64 / 255.0],
        None => if which == "foliage" { [0x77 as f64 / 255.0, 0xAB as f64 / 255.0, 0x2F as f64 / 255.0] } else { [0x91 as f64 / 255.0, 0xBD as f64 / 255.0, 0x59 as f64 / 255.0] },
    }
}

// ── Describing a block or item ─────────────────────────────────────────────
fn block_id_of(id: &str) -> String {
    let (ns, name) = ma::split_id(id);
    let slashed = format!("/{name}");
    if re(r"(^|/)block/").is_match(&slashed) { format!("{ns}:{}", re(r"^.*\bblock/").replace(&name, "")) } else { id.to_string() }
}

fn tiny_model(flat: &Value) -> bool {
    let Some(els) = flat["elements"].as_array().filter(|e| flat["kind"] == "elements" && !e.is_empty()) else { return false };
    let mut a = 0.0;
    for el in els {
        let d: Vec<f64> = (0..3).map(|i| (el["to"][i].as_f64().unwrap_or(f64::NAN) - el["from"][i].as_f64().unwrap_or(f64::NAN)).abs()).collect();
        a += 2.0 * (d[0] * d[1] + d[1] * d[2] + d[0] * d[2]);
    }
    a < 6.0 * 16.0 * 16.0 * 0.12
}

async fn merge_parts(st: &St, parts: &[Value]) -> Option<Value> {
    let mut elements = vec![];
    let mut textures = Map::new();
    let mut i = 0;
    for part in parts {
        let flat = ma::renderable_model(&st.models, &s(&part["model"])).await;
        if flat["kind"] != "elements" || !flat["elements"].is_array() { continue; }
        let wt = ma::resolve_model_textures(&st.textures, &flat, true).await;
        let pre = format!("p{i}_");
        i += 1;
        for (k, v) in wt["textures"].as_object().into_iter().flatten() { textures.insert(format!("{pre}{k}"), v.clone()); }
        let (x, y) = (ma::num(&part["x"]), ma::num(&part["y"]));
        let turn = if x != 0.0 || y != 0.0 { jm(&rotate_about(x, y)) } else { Value::Null };
        for el in wt["elements"].as_array().into_iter().flatten() {
            let faces = with_faces(el, |t| format!("#{pre}{}", t.strip_prefix('#').unwrap_or(t)));
            elements.push(set(el, &[("transform", turn.clone()), ("faces", faces)]));
        }
    }
    (!elements.is_empty()).then(|| json!({ "kind": "elements", "elements": elements, "layers": null, "textures": textures }))
}

async fn tall_sibling(st: &St, id: &str, chosen: &Value) -> Option<Value> {
    let state = s(&chosen["state"]);
    let props: Vec<(String, String)> = state.split(',').filter(|p| !p.is_empty()).map(|p| match p.find('=') { Some(i) => (p[..i].to_string(), p[i + 1..].to_string()), None => (p[..p.len().saturating_sub(1)].to_string(), p.to_string()) }).collect();
    let get = |k: &str| props.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
    let (key, high) = [("half", "lower", "upper"), ("part", "foot", "head")].into_iter().find(|(k, low, _)| get(k) == Some(*low)).map(|(k, _, h)| (k, h))?;
    let states = ma::block_states(&st.models, id).await?;
    let mut want: Vec<String> = props.iter().map(|(k, v)| format!("{k}={}", if k == key { high } else { v })).collect();
    want.sort();
    let want = want.join(",");
    let other = states.iter().find(|x| { let mut p: Vec<&str> = x["state"].as_str().unwrap_or("").split(',').collect(); p.sort(); p.join(",") == want })?;
    if !other["parts"][0].is_object() { return None; }
    let upper = ma::renderable_model(&st.models, &s(&other["parts"][0]["model"])).await;
    if upper["approximated"] == true || upper["kind"] != "elements" { return None; }
    let below = merge_parts(st, chosen["parts"].as_array()?).await?;
    let above = merge_parts(st, other["parts"].as_array()?).await?;
    let mut textures = below["textures"].as_object().cloned().unwrap_or_default();
    let mut shift: HashMap<String, String> = HashMap::new();
    for (k, v) in above["textures"].as_object().into_iter().flatten() { textures.insert(format!("u_{k}"), v.clone()); shift.insert(format!("#{k}"), format!("#u_{k}")); }
    let step = if key == "part" {
        match get("facing") { Some("north") => [0.0, 0.0, -16.0], Some("south") => [0.0, 0.0, 16.0], Some("east") => [16.0, 0.0, 0.0], Some("west") => [-16.0, 0.0, 0.0], _ => [0.0, 0.0, -16.0] }
    } else { [0.0, 16.0, 0.0] };
    let up = translate(step[0], step[1], step[2]);
    let mut elements: Vec<Value> = below["elements"].as_array().cloned().unwrap_or_default();
    for el in above["elements"].as_array().into_iter().flatten() {
        let t = match m_of(&el["transform"]) { Some(m) => mmul(&up, &m), None => up };
        let faces = with_faces(el, |t| shift.get(t).cloned().unwrap_or_else(|| t.to_string()));
        elements.push(set(el, &[("transform", jm(&t)), ("faces", faces)]));
    }
    Some(json!({ "kind": "elements", "elements": elements, "layers": null, "textures": textures }))
}

fn block_entity_layer(layers: &Layers, id: &str) -> Option<String> {
    if layers.list.is_empty() { return None; }
    let last = id.rsplit(':').next().unwrap_or(id);
    let bare = last.strip_prefix("block/").unwrap_or(last).to_string();
    if layers.get(&bare).is_some() { return Some(bare); }
    let w = words(&bare);
    if layers.keys().any(|k| k.starts_with(&format!("{bare}/"))) { return Some(bare); }
    let mut best: Option<&String> = None;
    for key in layers.keys() {
        if key.contains('/') { continue; }
        let kw = words(key);
        if kw.is_empty() || !kw.iter().all(|x| w.contains(x)) { continue; }
        if best.map(|b| kw.len() > words(b).len()).unwrap_or(true) { best = Some(key); }
    }
    if let Some(b) = best { return Some(b.clone()); }
    let (mut pick, mut pick_words) = (None, 0);
    for key in layers.keys() {
        if key.contains('/') { continue; }
        let kw = words(key);
        if kw.iter().filter(|x| PIECE_WORDS.contains(&x.as_str())).count() != 1 { continue; }
        let rest: Vec<&String> = kw.iter().filter(|x| !PIECE_WORDS.contains(&x.as_str())).collect();
        if rest.is_empty() || !rest.iter().all(|x| w.contains(x)) { continue; }
        if rest.len() > pick_words { pick_words = rest.len(); pick = Some(key.clone()); }
    }
    pick
}

fn chest_half(p: &str) -> Option<(String, String)> { re(r"^(.*)_(left|right)\.png$").captures(p).map(|c| (c[1].to_string(), c[2].to_string())) }

async fn block_entity_model(b: &Arc<Backend>, q: &Q, id: &str, state: Value, variant: Option<String>) -> Option<Value> {
    let layers = entity_layers(b, q.version.clone()).await;
    let layer_name = block_entity_layer(&layers, id)?;
    let bare = id.rsplit(':').next().unwrap_or(id).to_string();
    let want = variant.filter(|v| !v.is_empty());
    let as_layer = if want.as_deref().map(|w| layer_name == "chest" && chest_half(w).is_some()).unwrap_or(false) { "double_chest_left".to_string() } else { layer_name.clone() };
    let desc = describe_entity(b, q.clone(), as_layer, want.clone(), Some(bare)).await;
    if desc["error"].is_string() || desc.is_null() { return None; }
    let mut d = desc;
    d["model"] = json!(format!("entity:{layer_name}"));
    d["state"] = if truthy(&state) { state } else { Value::Null };
    d["fromEntity"] = json!(layer_name);
    Some(d)
}

pub fn describe_model(b: &Arc<Backend>, q: Q, id: String, state: Option<String>, variant: Option<String>) -> BoxFuture<'static, Value> {
    let b = b.clone();
    Box::pin(async move {
        let Some(st) = stack_for(&b, &q, true).await else { return json!({ "error": "no assets for this version yet" }) };
        let (mut model_id, mut rx, mut ry, mut uvlock, mut chosen) = (id.clone(), 0.0, 0.0, false, None::<Value>);
        let (mut item_variants, mut layer_tints) = (None::<Vec<Value>>, Value::Null);
        let (ns, name) = ma::split_id(&id);
        let explicit_item = re(r"(^|:)items?/").is_match(&id) || re(r"/items?/").is_match(&id);
        let block_path = re(r"(^|:)block/").is_match(&id) || id.contains("/block/");
        let state_id = block_id_of(&id);
        let states = if explicit_item { None } else { ma::block_states(&st.models, &state_id).await };
        if let Some(states) = states.filter(|x| !x.is_empty()) {
            let pick = match &state { Some(sv) => match states.iter().find(|x| x["state"] == *sv) { Some(p) => Some(p.clone()), None => ma::choose_state(&st.models, &states).await }, None => ma::choose_state(&st.models, &states).await };
            let pick = pick.unwrap_or(Value::Null);
            model_id = s(&pick["parts"][0]["model"]);
            rx = ma::num(&pick["parts"][0]["x"]);
            ry = ma::num(&pick["parts"][0]["y"]);
            uvlock = truthy(&pick["parts"][0]["uvlock"]);
            if pick["parts"].as_array().map(|p| p.len() == 1).unwrap_or(false) && !re(r"(^|,)facing=").is_match(pick["state"].as_str().unwrap_or("")) {
                ry = (ry + ma::front_turn(&st.models, &model_id, ry).await) % 360.0;
            }
            chosen = Some(pick);
        } else if !block_path {
            let bare = re(r"^items?/").replace(&name, "").into_owned();
            let def = st.models.json(&ma::item_def_path(&format!("{ns}:{bare}"))).await;
            let all = def.map(|d| ma::models_from_item_def(&d)).unwrap_or_default();
            if !all.is_empty() {
                let want = variant.as_ref().and_then(|v| all.iter().find(|x| x["model"] == *v)).cloned();
                let w = want.unwrap_or_else(|| all[0].clone());
                model_id = s(&w["model"]);
                layer_tints = w["tints"].clone();
                item_variants = Some(all);
            }
        }
        let flat = ma::renderable_model(&st.models, &model_id).await;
        if flat["approximated"] == true || flat["kind"] == "unrenderable" || tiny_model(&flat) {
            let st_state = chosen.as_ref().map(|c| c["state"].clone()).unwrap_or_else(|| json!(state));
            if let Some(e) = block_entity_model(&b, &q, &state_id, st_state, variant.clone()).await { return e; }
        }
        if let Some(ch) = chosen.as_ref().filter(|c| truthy(&c["state"])) {
            if let Some(mut tall) = tall_sibling(&st, &state_id, ch).await {
                let tint = tint_for(&b, &st.textures, &id).await;
                for (k, v) in [("approximated", json!(false)), ("model", json!(model_id)), ("state", ch["state"].clone()), ("rotX", json!(0)), ("rotY", json!(0)), ("uvlock", json!(false)), ("tint", json!(tint)), ("tintAll", json!(false))] { tall[k] = v; }
                return tall;
            }
        }
        if let Some(ch) = chosen.as_ref().filter(|c| c["parts"].as_array().map(|p| p.len() > 1).unwrap_or(false)) {
            if let Some(mut merged) = merge_parts(&st, ch["parts"].as_array().unwrap()).await {
                let tint = tint_for(&b, &st.textures, &id).await;
                let state_v = if truthy(&ch["state"]) { ch["state"].clone() } else { Value::Null };
                for (k, v) in [("approximated", json!(false)), ("model", json!(model_id)), ("state", state_v), ("rotX", json!(0)), ("rotY", json!(0)), ("uvlock", json!(false)), ("tint", json!(tint)), ("tintAll", json!(false))] { merged[k] = v; }
                return merged;
            }
        }
        if flat["kind"] == "unrenderable" { return json!({ "error": format!("{model_id} has no geometry") }); }
        let wt = ma::resolve_model_textures(&st.textures, &flat, true).await;
        let tint = tint_for(&b, &st.textures, &id).await;
        let approximated = wt["approximated"] == true;
        json!({
            "kind": wt["kind"], "elements": if wt["elements"].is_null() { Value::Null } else { wt["elements"].clone() },
            "layers": wt["layers"], "textures": wt["textures"], "approximated": approximated, "model": model_id,
            "state": chosen.as_ref().map(|c| c["state"].clone()).unwrap_or(Value::Null),
            "rotX": rx, "rotY": ry, "uvlock": uvlock,
            "variants": item_variants.as_ref().filter(|v| v.len() > 1).map(|v| json!(v.iter().map(|x| json!({ "path": x["model"], "label": x["label"].as_str().filter(|l| !l.is_empty()).unwrap_or("plain") })).collect::<Vec<_>>())).unwrap_or(Value::Null),
            "variantOf": if item_variants.is_some() { json!(model_id) } else { Value::Null },
            "tint": tint, "layerTints": layer_tints,
            "tintAll": approximated && tint_family(&id) == "water",
        })
    })
}

// ── Entities, described ─────────────────────────────────────────────────────
const IDLE_KEY: &str = "!idle";
fn idle_hidden(name: &str) -> Option<(&'static str, &'static [&'static str])> {
    Some(match name {
        "armadillo" | "armadillo_baby" => ("Rolled up", &["cube"]),
        "evoker" | "illusioner" | "pillager" | "vindicator" => ("Arms held out", &["right_arm", "left_arm"]),
        _ => return None,
    })
}
fn cart_family(n: &str) -> bool { re(r"^([a-z0-9_]+_)?minecart$").is_match(n) }
fn box_id(el: &Value) -> String {
    let j = |v: &Value| v.as_array().map(|a| a.iter().map(nstr).collect::<Vec<_>>().join(",")).unwrap_or_default();
    format!("{}|{}|{}", el["part"].as_str().unwrap_or(""), j(&el["from"]), j(&el["to"]))
}

async fn minecart_load(b: &Arc<Backend>, q: &Q, name: &str, slot: usize) -> Option<Value> {
    let m = re(r"^(.+)_minecart$").captures(name)?;
    let what = m[1].to_string();
    let block = describe_model(b, q.clone(), format!("minecraft:{what}"), None, None).await;
    if block["error"].is_string() || block["kind"] != "elements" || block["elements"].as_array().map(|a| a.is_empty()).unwrap_or(true) { return None; }
    if block["space"] == "entity" { return None; }
    let sc = 0.75;
    let place: M4 = [0., 0., -sc, 0., 0., sc, 0., 0., sc, 0., 0., 0., -8. * sc, -6., 8. * sc, 1.];
    let (ry, rx) = (ma::num(&block["rotY"]), ma::num(&block["rotX"]));
    let base = if ry != 0.0 || rx != 0.0 { mmul(&mmul(&place, &about("y", -ry * PI / 180.0, [8.0; 3])), &about("x", -rx * PI / 180.0, [8.0; 3])) } else { place };
    let key = |k: &str| format!("c{slot}_{k}");
    let mut textures = Map::new();
    for (k, v) in block["textures"].as_object().into_iter().flatten() { if truthy(v) { textures.insert(key(k), v.clone()); } }
    let mut elements = vec![];
    for el in block["elements"].as_array().into_iter().flatten() {
        let own = m_of(&el["transform"]).or_else(|| {
            let r = &el["rotation"];
            if truthy(&r["axis"]) && truthy(&r["angle"]) {
                let o = r["origin"].as_array().map(|a| [ma::num(&a[0]), ma::num(a.get(1).unwrap_or(&Value::Null)), ma::num(a.get(2).unwrap_or(&Value::Null))]).unwrap_or([8.0; 3]);
                Some(about(&s(&r["axis"]), ma::num(&r["angle"]) * PI / 180.0, o))
            } else { None }
        });
        let mut e = el.clone();
        if let Some(o) = e.as_object_mut() { o.remove("rotation"); }
        let faces = with_faces(el, |t| format!("#{}", key(t.strip_prefix('#').unwrap_or(t))));
        let t = match own { Some(o) => mmul(&base, &o), None => base };
        elements.push(set(&e, &[("group", json!("load")), ("transform", jm(&t)), ("faces", faces)]));
    }
    Some(json!({ "elements": elements, "textures": textures, "label": what.replace('_', " ") }))
}

async fn double_chest(b: &Arc<Backend>, q: &Q, name: &str, texture: Option<&str>) -> Option<Value> {
    if !re(r"^double_chest_(left|right)$").is_match(name) { return None; }
    let layers = entity_layers(b, q.version.clone()).await;
    let (left, right) = (layers.get("double_chest_left")?.clone(), layers.get("double_chest_right")?.clone());
    let st = stack_for(b, q, true).await?;
    let tx = &st.textures;
    let choices = entity_texture_choices(tx, "chest", &layers, None);
    let mut pairs: Vec<(String, String)> = vec![];
    for c in &choices {
        let Some((base, side)) = chest_half(&c.path) else { continue };
        if side != "left" { continue; }
        if choices.iter().any(|o| o.path == format!("{base}_right.png")) {
            pairs.push((base, format!("{} double", re(r"\s*left$").replace(&c.label, "")).trim().to_string()));
        }
    }
    if pairs.is_empty() { return None; }
    let asked = texture.and_then(chest_half);
    let pick = asked.and_then(|(a, _)| pairs.iter().find(|p| p.0 == a).cloned()).unwrap_or_else(|| pairs[0].clone());
    let mut sheets = HashMap::new();
    for side in ["left", "right"] { sheets.insert(side, ma::data_url(&tx.get(&format!("{}_{side}.png", pick.0)).await?.0)); }
    let textures = json!({ "0": { "url": sheets["right"], "width": right["texWidth"], "height": right["texHeight"], "frames": 1 }, "1": { "url": sheets["left"], "width": left["texWidth"], "height": left["texHeight"], "frames": 1 } });
    let over = translate(16.0, 0.0, 0.0);
    let mut elements = vec![];
    for (side, slot, shift, half) in [("right", 0, None, &right), ("left", 1, Some(over), &left)] {
        for el in half["elements"].as_array().into_iter().flatten() {
            let t = match shift { Some(sh) => jm(&mmul(&sh, &m_of(&el["transform"]).unwrap_or(ID))), None => el["transform"].clone() };
            elements.push(set(el, &[("group", json!(side)), ("transform", t), ("faces", with_faces(el, |_| format!("#{slot}")))]));
        }
    }
    Some(json!({ "kind": "elements", "space": "block", "elements": elements, "textures": textures, "rotY": 0, "texture": format!("{}_left.png", pick.0), "layer": name,
        "variantKey": format!("double:{}", pick.0), "variants": pairs.iter().map(|p| json!({ "path": format!("{}_left.png", p.0), "label": p.1, "layer": name, "key": format!("double:{}", p.0) })).collect::<Vec<_>>(), "parts": null }))
}

async fn bed_model(b: &Arc<Backend>, q: &Q, name: &str, texture: Option<&str>, texture_for: Option<&str>) -> Option<Value> {
    if !re(r"^bed_(head|foot)$").is_match(name) { return None; }
    let layers = entity_layers(b, q.version.clone()).await;
    let (head, foot) = (layers.get("bed_head")?.clone(), layers.get("bed_foot")?.clone());
    let st = stack_for(b, q, true).await?;
    let tx = &st.textures;
    let bed_re = re(r"^assets/[a-z0-9_.-]+/textures/entity/bed/([a-z0-9_]+)\.png$");
    let mut sheets: Vec<(String, String)> = vec![];
    for src in &tx.sources { for p in src.list().iter() { if let Some(m) = bed_re.captures(p) { if !sheets.iter().any(|c| c.0 == *p) { sheets.push((p.clone(), m[1].replace('_', " "))); } } } }
    if sheets.is_empty() { return None; }
    sheets.sort_by(|a, b| a.1.cmp(&b.1));
    let want = re(r"_?bed$").replace(texture_for.unwrap_or(""), "").into_owned();
    let pick = sheets.iter().find(|c| Some(c.0.as_str()) == texture).or_else(|| (!want.is_empty()).then(|| sheets.iter().find(|c| c.1.replace(' ', "_") == want)).flatten())
        .or_else(|| sheets.iter().find(|c| c.1 == "red")).unwrap_or(&sheets[0]).clone();
    let url = ma::data_url(&tx.get(&pick.0).await?.0);
    let stand = mmul(&translate(0.0, 9.0, 0.0), &rot("x", PI / 2.0));
    let mut elements = vec![];
    for (side, half, place) in [("foot", &foot, stand), ("head", &head, mmul(&translate(0.0, 0.0, -16.0), &stand))] {
        for el in half["elements"].as_array().into_iter().flatten() {
            let t = mmul(&place, &m_of(&el["transform"]).unwrap_or(ID));
            elements.push(set(el, &[("group", json!(side)), ("transform", jm(&t)), ("faces", with_faces(el, |_| "#0".into()))]));
        }
    }
    Some(json!({ "kind": "elements", "space": "block", "elements": elements, "rotY": 0,
        "textures": { "0": { "url": url, "width": head["texWidth"], "height": head["texHeight"], "frames": 1 } },
        "texture": pick.0, "layer": name, "variantKey": pick.0,
        "variants": sheets.iter().map(|c| json!({ "path": c.0, "label": c.1, "layer": name, "key": c.0 })).collect::<Vec<_>>(), "parts": null }))
}

async fn pieces_model(b: &Arc<Backend>, q: &Q, name: &str, texture: Option<&str>) -> Option<Value> {
    let cut = name.rfind('_').filter(|c| *c >= 1)?;
    let stem = &name[..cut];
    if !PIECE_WORDS.contains(&stem1(&name[cut + 1..]).as_str()) { return None; }
    if re(r"^bed_(head|foot)$").is_match(name) { return None; }
    let layers = entity_layers(b, q.version.clone()).await;
    let mut siblings: Vec<String> = layers.keys().filter(|k| !k.contains('/') && k.starts_with(&format!("{stem}_")) && PIECE_WORDS.contains(&stem1(&k[stem.len() + 1..]).as_str())).cloned().collect();
    if siblings.len() < 2 { return None; }
    if !siblings.iter().all(|k| layers.get(k).map(|l| l["blockSpace"] == true).unwrap_or(false)) { return None; }
    let st = stack_for(b, q, true).await?;
    let tx = &st.textures;
    let (mut elements, mut textures, mut slot) = (vec![], Map::new(), 0);
    siblings.sort();
    for k in &siblings {
        let l = layers.get(k).unwrap();
        let Some(hit) = entity_texture_file(Some(tx), k, if k == name { texture } else { None }, &layers).await else { continue };
        textures.insert(slot.to_string(), json!({ "url": hit.url, "width": l["texWidth"], "height": l["texHeight"], "frames": 1 }));
        let r = format!("#{slot}");
        slot += 1;
        for el in l["elements"].as_array().into_iter().flatten() {
            elements.push(set(el, &[("group", json!(&k[stem.len() + 1..])), ("faces", with_faces(el, |_| r.clone()))]));
        }
    }
    if elements.is_empty() || slot < 2 { return None; }
    let parts: Vec<Value> = siblings.iter().map(|k| { let g = &k[stem.len() + 1..]; json!({ "key": g, "label": g.replace('_', " "), "n": elements.iter().filter(|e| e["group"] == g).count() }) }).filter(|g| g["n"].as_u64().unwrap_or(0) > 0).collect();
    Some(json!({ "kind": "elements", "space": "block", "elements": elements, "textures": textures, "rotY": 0, "texture": null, "layer": name, "variantKey": null, "variants": [], "parts": parts }))
}

async fn describe_mod_entity(b: &Arc<Backend>, q: &Q, name: &str, texture: Option<&str>) -> Value {
    let Some(st) = stack_for(b, q, true).await else { return json!({ "error": format!("no entity layer called {name}") }) };
    let ents = mod_entities_for(b, &st, q.version.as_deref()).await;
    let Some(l) = ents.get(name) else { return json!({ "error": format!("no entity layer called {name}") }) };
    let tx = &st.textures;
    let (mut url, mut tex_path) = (None::<String>, None::<String>);
    if let Some(t) = texture.filter(|t| t.starts_with("data:image/")) { url = Some(t.into()); tex_path = Some(t.into()); }
    let mut cands: Vec<String> = vec![];
    if let Some(t) = texture.filter(|t| !t.is_empty() && url.is_none()) { cands.push(t.into()); }
    cands.extend(l["textures"].as_array().into_iter().flatten().map(|t| s(&t["path"])));
    for p in cands { if url.is_some() { break; } if let Some(h) = tx.get(&p).await { url = Some(ma::data_url(&h.0)); tex_path = Some(p); } }
    let Some(url) = url else { return json!({ "error": format!("no texture for {name}") }) };
    let dir_of = |p: &str| p.rfind('/').map(|i| p[..i].to_string()).unwrap_or_default();
    let home = l["textures"][0]["path"].as_str().map(dir_of);
    let variants: Vec<Value> = l["textures"].as_array().into_iter().flatten().filter(|t| Some(dir_of(&s(&t["path"]))) == home).take(12)
        .map(|t| { let p = s(&t["path"]); json!({ "path": p, "key": p, "label": p.rsplit('/').next().unwrap_or("").trim_end_matches(".png").replace('_', " ") }) }).collect();
    let block = l["blockSpace"] == true;
    json!({ "kind": "elements", "space": if block { "block" } else { "entity" }, "elements": l["elements"],
        "textures": { "0": { "url": url, "width": l["texWidth"], "height": l["texHeight"], "frames": 1 } },
        "rotY": if block { 0 } else { 180 }, "texture": tex_path, "layer": name, "variantKey": tex_path, "variants": variants, "parts": null })
}

pub fn describe_entity(b: &Arc<Backend>, q: Q, name: String, texture: Option<String>, texture_for: Option<String>) -> BoxFuture<'static, Value> {
    let b = b.clone();
    Box::pin(async move {
        if re(r"^[a-z0-9_.-]+:").is_match(&name) && !name.starts_with("minecraft:") { return describe_mod_entity(&b, &q, &name, texture.as_deref()).await; }
        if let Some(v) = double_chest(&b, &q, &name, texture.as_deref()).await { return v; }
        if let Some(v) = bed_model(&b, &q, &name, texture.as_deref(), texture_for.as_deref()).await { return v; }
        if let Some(v) = pieces_model(&b, &q, &name, texture.as_deref()).await { return v; }
        let layers = entity_layers(&b, q.version.clone()).await;
        let prefix = format!("{name}/");
        let l = match layers.get(&name) { Some(l) => l.clone(), None if layers.keys().any(|k| k.starts_with(&prefix)) => json!({ "elements": [], "texWidth": 64, "texHeight": 64 }), None => return json!({ "error": format!("no entity layer called {name}") }) };
        let st = stack_for(&b, &q, true).await;
        let tx = st.as_ref().map(|s| &s.textures);
        let tex0 = match entity_texture_file(tx, texture_for.as_deref().filter(|t| !t.is_empty()).unwrap_or(&name), texture.as_deref(), &layers).await {
            Some(t) => Some(t), None => entity_texture_file(tx, &name, texture.as_deref(), &layers).await,
        };
        let l_els: Vec<Value> = l["elements"].as_array().cloned().unwrap_or_default();
        if tex0.is_none() && !l_els.is_empty() { return json!({ "error": format!("no texture for {name}") }); }
        let parts: Vec<String> = layers.keys().filter(|k| k.starts_with(&prefix)).cloned().collect();
        let mut hosted = HashSet::new();
        for key in std::iter::once(&name).chain(parts.iter()) {
            for el in layers.get(key).and_then(|l| l["elements"].as_array()).into_iter().flatten() { if el["fits"] != false { hosted.insert(box_id(el)); } }
        }
        let mine = |el: &Value| el["fits"] != false || !hosted.contains(&box_id(el));
        let mut elements: Vec<Value> = l_els.iter().filter(|e| mine(e)).cloned().collect();
        let mut overlay_groups: Vec<Value> = vec![];
        let mut worn_paths: HashSet<String> = HashSet::new();
        let mut textures = Map::new();
        if let Some(t) = &tex0 { textures.insert("0".into(), json!({ "url": t.url, "width": l["texWidth"], "height": l["texHeight"], "frames": 1 })); }
        let mut slot = 1;
        for key in &parts {
            let Some(part) = layers.get(key) else { continue };
            let pt = entity_texture_file(tx, key, None, &layers).await;
            if pt.is_none() && tex0.is_none() { continue; }
            if let Some(p) = &pt { worn_paths.insert(p.path.clone()); }
            let url = pt.as_ref().or(tex0.as_ref()).map(|t| t.url.clone()).unwrap();
            textures.insert(slot.to_string(), json!({ "url": url, "width": part["texWidth"], "height": part["texHeight"], "frames": 1 }));
            let r = format!("#{slot}");
            slot += 1;
            let sometimes = !worn(&re(r"[_/]+").replace_all(&key[name.len() + 1..], " "));
            let glow = pt.as_ref().map(|p| is_swirl(&p.path)).unwrap_or(false);
            for el in part["elements"].as_array().into_iter().flatten().filter(|e| mine(e)) {
                let mut e = set(el, &[("group", json!(key))]);
                if sometimes { e["over"] = json!(true); }
                if glow { e["glow"] = json!(true); }
                e["faces"] = with_faces(el, |_| r.clone());
                elements.push(e);
            }
        }
        let mut skins: Vec<Choice> = vec![];
        let base_cover = match (&tex0, &st) { (Some(t), Some(st)) => texture_coverage(&b, &st.textures, &t.path).await, _ => None };
        for c in tex0.as_ref().and_then(|t| t.choices.clone()).unwrap_or_default() {
            if Some(c.path.as_str()) == tex0.as_ref().map(|t| t.path.as_str()) { skins.push(c); continue; }
            if worn_paths.contains(&c.path) { continue; }
            let cover = match &st { Some(st) => texture_coverage(&b, &st.textures, &c.path).await, None => None };
            let thin = matches!((cover, base_cover), (Some(cv), Some(bc)) if bc > 0.05 && cv < bc * 0.45);
            if !thin { skins.push(c); continue; }
            let hit = match &st { Some(st) => st.textures.get(&c.path).await.map(|h| ma::data_url(&h.0)), None => None };
            let Some(hit) = hit else { skins.push(c); continue };
            let key = format!("over:{}", c.path);
            textures.insert(slot.to_string(), json!({ "url": hit, "width": l["texWidth"], "height": l["texHeight"], "frames": 1 }));
            let r = format!("#{slot}");
            slot += 1;
            let glow = is_swirl(&c.path);
            for el in l_els.iter().filter(|e| mine(e)) {
                let grow = |v: &Value, d: f64| json!(v.as_array().map(|a| a.iter().map(|x| x.as_f64().map(|f| f + d)).collect::<Vec<_>>()).unwrap_or_default());
                let mut e = set(el, &[("group", json!(key)), ("over", json!(true))]);
                if glow { e["glow"] = json!(true); }
                e["from"] = grow(&el["from"], -OVERLAY_GROW);
                e["to"] = grow(&el["to"], OVERLAY_GROW);
                e["faces"] = with_faces(el, |_| r.clone());
                elements.push(e);
            }
            overlay_groups.push(json!({ "key": key, "label": c.label, "off": true }));
        }
        if let Some(load) = minecart_load(&b, &q, &name, slot).await {
            elements.extend(load["elements"].as_array().cloned().unwrap_or_default());
            for (k, v) in load["textures"].as_object().into_iter().flatten() { textures.insert(k.clone(), v.clone()); }
            overlay_groups.push(json!({ "key": "load", "label": load["label"] }));
        }
        let idle = idle_hidden(&name);
        if let Some((_, hide)) = idle {
            for el in elements.iter_mut() {
                if truthy(&el["group"]) { continue; }
                let part = nstr(&el["part"]);
                let leaf = part.rsplit('/').next().unwrap_or("");
                if hide.contains(&leaf) { el["group"] = json!(IDLE_KEY); }
            }
        }
        let own = elements.iter().filter(|e| !truthy(&e["group"])).count();
        let mut groups: Vec<Value> = if own > 0 { vec![json!({ "key": "", "label": "Body", "n": own })] } else { vec![] };
        if let Some((label, _)) = idle {
            let n = elements.iter().filter(|e| e["group"] == IDLE_KEY).count();
            if n > 0 { groups.push(json!({ "key": IDLE_KEY, "label": label, "n": n, "off": true })); }
        }
        for key in &parts {
            let n = elements.iter().filter(|e| e["group"] == *key).count();
            if n == 0 { continue; }
            let label = re(r"[_/]+").replace_all(&key[name.len() + 1..], " ").into_owned();
            let mut g = json!({ "key": key, "label": label, "n": n });
            if !worn(&label) { g["off"] = json!(true); }
            groups.push(g);
        }
        for g in overlay_groups {
            let n = elements.iter().filter(|e| e["group"] == g["key"]).count();
            if n > 0 { let mut g = g; g["n"] = json!(n); groups.push(g); }
        }
        let in_block = l["blockSpace"] == true;
        let family: Option<Vec<String>> = cart_family(&name).then(|| { let mut f: Vec<String> = layers.keys().filter(|k| cart_family(k)).cloned().collect(); f.sort(); f });
        let tex0_path = tex0.as_ref().map(|t| t.path.clone());
        let variants: Vec<Value> = match family.as_ref().filter(|f| f.len() > 1) {
            Some(f) => f.iter().map(|k| json!({ "path": tex0_path, "label": k.replace('_', " "), "layer": k, "key": format!("layer:{k}") })).collect(),
            None => skins.iter().flat_map(|c| {
                if let Some((base, side)) = chest_half(&c.path) {
                    if side == "right" { return vec![]; }
                    if skins.iter().any(|o| o.path == format!("{base}_right.png")) {
                        return vec![json!({ "path": c.path, "label": format!("{} double", re(r"\s*left$").replace(&c.label, "")).trim(), "layer": "double_chest_left", "key": format!("double:{base}") })];
                    }
                }
                vec![json!({ "path": c.path, "label": c.label, "layer": c.layer, "key": format!("{}{}", c.layer.as_ref().map(|l| format!("{l}|")).unwrap_or_default(), c.path) })]
            }).collect(),
        };
        let variant_key = variants.iter().find(|v| if family.is_some() { v["layer"] == name } else { v["path"].as_str() == tex0_path.as_deref() }).or(variants.first()).and_then(|v| v["key"].as_str().map(String::from));
        let _ = choice_json;
        json!({ "kind": "elements", "space": if in_block { "block" } else { "entity" }, "elements": elements, "textures": textures, "rotY": if in_block { 0 } else { 180 },
            "texture": tex0_path, "layer": name, "variantKey": variant_key, "variants": variants, "parts": if groups.len() > 1 { json!(groups) } else { Value::Null } })
    })
}

// ── The catalogue ───────────────────────────────────────────────────────────
pub async fn model_states(b: &Arc<Backend>, q: &Q, id: &str) -> Value {
    let Some(st) = stack_for(b, q, true).await else { return json!([]) };
    let Some(states) = ma::block_states(&st.models, &block_id_of(id)).await else { return json!([]) };
    let best = ma::choose_state(&st.models, &states).await;
    json!(states.iter().map(|x| json!({ "state": x["state"], "model": x["parts"][0]["model"], "x": ma::num(&x["parts"][0]["x"]), "y": ma::num(&x["parts"][0]["y"]), "uvlock": truthy(&x["parts"][0]["uvlock"]), "preferred": Some(x) == best.as_ref() })).collect::<Vec<_>>())
}

pub async fn list_models(b: &Arc<Backend>, o: &Value) -> Value {
    let q = Q::from(o);
    let Some(st) = stack_for(b, &q, false).await else { return json!({ "items": [], "total": 0 }) };
    let kinds: Vec<String> = o["kinds"].as_array().filter(|k| !k.is_empty()).map(|k| k.iter().map(s).collect()).unwrap_or_else(|| vec!["block".into(), "item".into(), "entity".into()]);
    let want = |k: &str| kinds.iter().any(|x| x == k);
    let query = s(&o["query"]).trim().to_lowercase();
    let limit = o["limit"].as_f64().unwrap_or(200.0).max(0.0) as usize;
    let offset = o["offset"].as_f64().unwrap_or(0.0).max(0.0) as usize;
    let vanilla = o["vanilla"].as_bool().unwrap_or(true);
    let modded = o["modded"].as_bool().unwrap_or(true);
    let wanted = |e: &Value| if e["source"] == "jar" { vanilla } else { modded };
    let mut items: Vec<Value> = vec![];
    if want("block") {
        for x in &st.index.states.list { if wanted(x) { items.push(json!({ "kind": "block", "id": x["id"], "name": x["name"], "ns": x["ns"], "from": x["from"] })); } }
        let has_states: HashSet<String> = st.index.states.list.iter().map(|x| s(&x["ns"])).collect();
        for m in &st.index.models.list {
            if m["kind"] != "block" || has_states.contains(&s(&m["ns"])) || !wanted(m) || ma::looks_like_template(&s(&m["name"])) { continue; }
            items.push(json!({ "kind": "item", "id": m["id"], "name": m["name"], "ns": m["ns"], "from": m["from"] }));
        }
    }
    if want("item") {
        let has_defs: HashSet<String> = st.index.items.list.iter().map(|x| s(&x["ns"])).collect();
        for d in &st.index.items.list { if wanted(d) { items.push(json!({ "kind": "item", "id": format!("{}:item/{}", s(&d["ns"]), s(&d["name"])), "name": d["name"], "ns": d["ns"], "from": d["from"] })); } }
        for m in &st.index.models.list {
            if m["kind"] != "item" || has_defs.contains(&s(&m["ns"])) || !wanted(m) || ma::looks_like_template(&s(&m["name"])) { continue; }
            items.push(json!({ "kind": "item", "id": m["id"], "name": m["name"], "ns": m["ns"], "from": m["from"] }));
        }
    }
    if want("entity") && modded && q.profile_id.is_some() {
        for (key, l) in &mod_entities_for(b, &st, q.version.as_deref()).await.list { items.push(json!({ "kind": "entity", "id": format!("entity:{key}"), "name": l["name"], "ns": l["ns"], "from": l["from"] })); }
    }
    if want("entity") && vanilla {
        for name in entity_layers(b, q.version.clone()).await.keys() { if !name.contains('/') { items.push(json!({ "kind": "entity", "id": format!("entity:{name}"), "name": name, "ns": "minecraft", "from": "client jar" })); } }
    }
    let blocks: HashSet<String> = items.iter().filter(|i| i["kind"] == "block").map(|i| format!("{}:{}", s(&i["ns"]), s(&i["name"]))).collect();
    if !blocks.is_empty() { items.retain(|i| i["kind"] == "block" || !blocks.contains(&format!("{}:{}", s(&i["ns"]), s(&i["name"])))); }
    let terms: Vec<&str> = query.split_whitespace().collect();
    let q_flat = re(r"[\s_]+").replace_all(&query, "").into_owned();
    let flat_re = re(r"[_/]+");
    let mut matched: Vec<Value> = if query.is_empty() { items } else {
        items.into_iter().filter(|it| {
            let name = s(&it["name"]).to_lowercase();
            let flat = flat_re.replace_all(&name, "").into_owned();
            let ns = s(&it["ns"]).to_lowercase();
            name.contains(&query) || flat.contains(&q_flat) || ns.contains(&query) || terms.iter().all(|t| name.contains(t) || flat.contains(t))
        }).collect()
    };
    let qn = !query.is_empty();
    matched.sort_by(|a, b| {
        let (an, bn) = (s(&a["name"]), s(&b["name"]));
        (if qn { an.encode_utf16().count().cmp(&bn.encode_utf16().count()) } else { std::cmp::Ordering::Equal })
            .then_with(|| locale_cmp(&s(&a["ns"]), &s(&b["ns"]))).then_with(|| locale_cmp(&an, &bn))
    });
    let total = matched.len();
    json!({ "items": matched.into_iter().skip(offset).take(limit).collect::<Vec<_>>(), "total": total })
}

/// Close to how `localeCompare` orders names: punctuation, then digits, then
/// letters regardless of case, with lower case first on a tie.
fn locale_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn key(c: char) -> (u32, u32) {
        match c {
            '_' => (1, 0), '-' => (2, 0), ',' => (3, 0), ';' => (4, 0), ':' => (5, 0), '!' => (6, 0), '?' => (7, 0), '.' => (8, 0), '\'' => (9, 0), '"' => (10, 0),
            '(' | ')' | '[' | ']' | '{' | '}' => (11, c as u32), '@' => (12, 0), '*' => (13, 0), '/' => (14, 0), '\\' => (15, 0), '&' => (16, 0), '#' => (17, 0), '%' => (18, 0),
            '0'..='9' => (100 + c as u32 - '0' as u32, 0),
            c if c.is_alphabetic() => (200 + c.to_lowercase().next().unwrap_or(c) as u32, if c.is_uppercase() { 1 } else { 0 }),
            c => (50, c as u32),
        }
    }
    let (ka, kb): (Vec<(u32, u32)>, Vec<(u32, u32)>) = (a.chars().map(key).collect(), b.chars().map(key).collect());
    let prim = |k: &Vec<(u32, u32)>| k.iter().map(|x| x.0).collect::<Vec<_>>();
    prim(&ka).cmp(&prim(&kb)).then_with(|| ka.cmp(&kb))
}

// ── Block faces ─────────────────────────────────────────────────────────────
fn spans_cube(e: &Value) -> bool { (0..3).all(|i| e["from"][i].as_f64() == Some(0.0) && e["to"][i].as_f64() == Some(16.0)) }
fn is_full_cube(flat: &Value) -> bool { flat["kind"] == "elements" && flat["elements"].as_array().map(|a| a.iter().any(spans_cube)).unwrap_or(false) }
const FACE_KEYS: [&str; 8] = ["all", "side", "texture", "north", "end", "particle", "top", "up"];
fn face_texture_id(flat: &Value) -> Option<String> {
    let t = &flat["textures"];
    for k in FACE_KEYS { if truthy(&t[k]) { return Some(s(&t[k])); } }
    t.as_object().and_then(|o| o.values().find(|v| truthy(v)).map(s))
}
fn cube_faces(flat: &Value) -> Vec<(String, String, Value)> {
    let el = flat["elements"].as_array().and_then(|a| a.iter().find(|e| spans_cube(e)));
    let mut out = vec![];
    for (name, f) in el.and_then(|e| e["faces"].as_object()).into_iter().flatten() {
        if !truthy(&f["texture"]) { continue; }
        let t = s(&f["texture"]);
        let key = t.strip_prefix('#').unwrap_or(&t);
        let id = flat["textures"][key].as_str().filter(|s| !s.is_empty()).map(String::from).or_else(|| (!t.starts_with('#')).then(|| t.clone()));
        let Some(id) = id else { continue };
        out.push((name.clone(), id, f["tintindex"].clone()));
    }
    if out.is_empty() { if let Some(id) = face_texture_id(flat) { for n in ["up", "down", "north", "south", "east", "west"] { out.push((n.into(), id.clone(), Value::Null)); } } }
    out
}
fn face_group_label(names: &[String]) -> String {
    let set: Vec<&String> = { let mut v: Vec<&String> = vec![]; for n in names { if !v.contains(&n) { v.push(n); } } v };
    if set.len() >= 6 { return "All sides".into(); }
    if set.len() == 4 && ["north", "south", "east", "west"].iter().all(|n| set.iter().any(|x| x == n)) { return "Sides".into(); }
    set.iter().map(|n| match n.as_str() { "up" => "Top", "down" => "Bottom", "north" => "North", "south" => "South", "east" => "East", "west" => "West", o => o }.to_string()).collect::<Vec<_>>().join(" & ")
}

pub async fn block_faces(b: &Arc<Backend>, q: &Q, id: &str) -> Value {
    let Some(st) = stack_for(b, q, false).await else { return json!({ "error": "no assets for this version yet" }) };
    let Some(j) = st.models.json(&ma::blockstate_path(id)).await else { return json!({ "error": "that block has no blockstate" }) };
    let mut placements: Vec<(String, i64)> = vec![];
    let mut random = false;
    fn take(v: &Value, placements: &mut Vec<(String, i64)>, random: &mut bool) {
        let list: Vec<Value> = if let Some(a) = v.as_array() { a.clone() } else { vec![v.clone()] };
        if list.len() > 1 { *random = true; }
        for p in list { if truthy(&p["model"]) { placements.push((ma::blockstate_model_id(&s(&p["model"])), ((ma::num(&p["y"]) as i64 % 360) + 360) % 360)); } }
    }
    if let Some(vs) = j["variants"].as_object() {
        if let Some((_, v)) = vs.iter().find(|(k, _)| k.is_empty() || *k == "normal") { take(v, &mut placements, &mut random); } else if let Some((_, v)) = vs.iter().next() { take(v, &mut placements, &mut random); }
    } else if let Some(mp) = j["multipart"].as_array() {
        for part in mp { if !truthy(&part["when"]) { take(&part["apply"], &mut placements, &mut random); } }
        if placements.is_empty() { if let Some(f) = mp.first() { take(&f["apply"], &mut placements, &mut random); } }
    }
    if placements.is_empty() { return json!({ "error": "that block has no model to read" }); }
    let mut stacks: Vec<(String, Vec<(String, bool)>)> = vec![];
    let first = placements[0].0.clone();
    let mut order: Vec<String> = vec![first.clone()];
    for p in &placements { if p.0 != first { order.push(p.0.clone()); } }
    for model in order {
        let flat = ma::flatten_model(&st.models, &model).await;
        if !is_full_cube(&flat) { continue; }
        for el in flat["elements"].as_array().into_iter().flatten() {
            if !spans_cube(el) { continue; }
            for (name, f) in el["faces"].as_object().into_iter().flatten() {
                if !truthy(&f["texture"]) { continue; }
                let t = s(&f["texture"]);
                let key = t.strip_prefix('#').unwrap_or(&t);
                let Some(tex) = flat["textures"][key].as_str().filter(|s| !s.is_empty()).map(String::from).or_else(|| (!t.starts_with('#')).then(|| t.clone())) else { continue };
                let i = match stacks.iter().position(|x| x.0 == *name) { Some(i) => i, None => { stacks.push((name.clone(), vec![])); stacks.len() - 1 } };
                if !stacks[i].1.iter().any(|l| l.0 == tex) { stacks[i].1.push((tex, !f["tintindex"].is_null())); }
            }
        }
        if stacks.is_empty() { if let Some(only) = face_texture_id(&flat) { for n in ["up", "down", "north", "south", "east", "west"] { stacks.push((n.into(), vec![(only.clone(), false)])); } } }
    }
    if stacks.is_empty() { return json!({ "error": "that block is not a full cube" }); }
    let mut groups: Vec<(String, Vec<(String, bool)>, Vec<String>)> = vec![];
    for (name, list) in &stacks {
        let sig = list.iter().map(|l| format!("{}{}", l.0, if l.1 { "~t" } else { "" })).collect::<Vec<_>>().join("|");
        match groups.iter_mut().find(|g| g.0 == sig) { Some(g) => g.2.push(name.clone()), None => groups.push((sig, list.clone(), vec![name.clone()])) }
    }
    let tint = tint_for(b, &st.textures, id).await;
    let mut wanted: Vec<String> = vec![];
    for g in &groups { for l in &g.1 { if !wanted.contains(&l.0) { wanted.push(l.0.clone()); } } }
    let loaded = ma::load_textures(&st.textures, &wanted, false).await;
    let (ns, name) = ma::split_id(id);
    let mut faces: Vec<Value> = vec![];
    for g in &groups {
        let layers: Vec<Value> = g.1.iter().filter_map(|l| { let t = loaded.get(&l.0).filter(|v| !v.is_null())?; Some(json!({ "texture": l.0, "tinted": l.1, "url": t["url"], "width": t["width"], "height": t["height"], "frames": t["frames"] })) }).collect();
        if layers.is_empty() { continue; }
        faces.push(json!({ "texture": layers.iter().map(|l| s(&l["texture"])).collect::<Vec<_>>().join("|"), "label": face_group_label(&g.2), "faces": g.2,
            "tinted": layers.iter().any(|l| l["tinted"] == true), "url": layers.last().unwrap()["url"], "width": layers[0]["width"], "height": layers[0]["height"], "frames": layers[0]["frames"], "layers": layers }));
    }
    let rank = |f: &Value| match f["label"].as_str().unwrap_or("") { "All sides" => 0, "Sides" => 1, "Top" => 3, "Bottom" => 4, _ => 2 };
    faces.sort_by_key(rank);
    let mut rotations: Vec<i64> = if random { let mut r: Vec<i64> = placements.iter().map(|p| p.1).collect(); r.sort(); r.dedup(); r } else { vec![0] };
    rotations.dedup();
    json!({ "id": id, "ns": ns, "name": name, "faces": faces, "rotations": rotations, "random": random, "tint": tint.iter().map(|v| (v * 255.0).round() as i64).collect::<Vec<_>>() })
}

pub async fn list_block_faces(b: &Arc<Backend>, o: &Value) -> Value {
    let q = Q { overrides: Some(false), ..Q::from(o) };
    let Some(st) = stack_for(b, &q, false).await else { return json!({ "items": [], "total": 0 }) };
    let limit = o["limit"].as_f64().unwrap_or(60.0).max(0.0) as usize;
    let offset = o["offset"].as_f64().unwrap_or(0.0).max(0.0) as usize;
    let mut lo = o.clone();
    lo["kinds"] = json!(["block"]); lo["limit"] = json!(1e9); lo["offset"] = json!(0); lo["overrides"] = Value::Null;
    let all = list_models(b, &lo).await;
    let (mut items, mut seen, mut skipped) = (vec![], 0usize, 0usize);
    for bl in all["items"].as_array().into_iter().flatten() {
        if items.len() >= limit { break; }
        let states = ma::block_states(&st.models, &s(&bl["id"])).await.unwrap_or_default();
        let chosen = ma::preferred_state(&states);
        let Some(model_id) = chosen.as_ref().and_then(|c| c["parts"][0]["model"].as_str().map(String::from)) else { skipped += 1; continue };
        let flat = ma::flatten_model(&st.models, &model_id).await;
        if !is_full_cube(&flat) { skipped += 1; continue; }
        let Some(face) = face_texture_id(&flat) else { skipped += 1; continue };
        let tinted = cube_faces(&flat).iter().any(|(_, id, ti)| *id == face && !ti.is_null());
        let prev = seen;
        seen += 1;
        if prev < offset { continue; }
        let loaded = ma::load_textures(&st.textures, std::slice::from_ref(&face), false).await;
        let Some(tex) = loaded.get(&face).filter(|v| !v.is_null()) else { skipped += 1; continue };
        let tint = if tinted { json!(tint_for(b, &st.textures, &s(&bl["id"])).await.iter().map(|v| (v * 255.0).round() as i64).collect::<Vec<_>>()) } else { Value::Null };
        items.push(json!({ "id": bl["id"], "name": bl["name"], "ns": bl["ns"], "from": bl["from"], "url": tex["url"], "width": tex["width"], "height": tex["height"], "frames": tex["frames"], "tinted": tinted, "tint": tint }));
    }
    json!({ "items": items, "total": all["total"], "skipped": skipped })
}

// ── Pictures ────────────────────────────────────────────────────────────────
fn first_frame(buf: &[u8]) -> Vec<u8> {
    let Some(img) = ma::rgba(buf) else { return buf.to_vec() };
    let (w, h) = img.dimensions();
    if w == 0 || h <= w || h % w != 0 { return buf.to_vec(); }
    ma::encode_png(&image::imageops::crop_imm(&img, 0, 0, w, w).to_image()).unwrap_or_else(|| buf.to_vec())
}
fn tint_texture(buf: &[u8], rgb: &[f64]) -> Vec<u8> {
    let Some(mut img) = ma::rgba(buf) else { return buf.to_vec() };
    for p in img.pixels_mut() { if p[3] == 0 { continue; } for i in 0..3 { p[i] = (p[i] as f64 * rgb[i] / 255.0).round() as u8; } }
    ma::encode_png(&img).unwrap_or_else(|| buf.to_vec())
}
fn face_layers_png(layers: &[Value], tint: Option<&[f64]>) -> Option<Vec<u8>> {
    let mut prepared = vec![];
    for l in layers {
        let mut buf = first_frame(&ma::from_data_url(&s(&l["url"])));
        if l["tinted"] == true { if let Some(t) = tint { buf = tint_texture(&buf, t); } }
        prepared.push(buf);
    }
    if prepared.is_empty() { return None; }
    if prepared.len() == 1 { return prepared.pop(); }
    let base = ma::rgba(&prepared[0])?;
    let n = if base.width() > 0 { base.width() } else { 16 };
    let mut out = image::imageops::resize(&base, n, n, image::imageops::FilterType::Nearest);
    for buf in &prepared[1..] {
        let Some(img) = ma::rgba(buf) else { continue };
        let img = if img.width() == n && img.height() == n { img } else { image::imageops::resize(&img, n, n, image::imageops::FilterType::Nearest) };
        image::imageops::overlay(&mut out, &img, 0, 0);
    }
    ma::encode_png(&out)
}
fn block_tile_png(buf: &[u8], rotations: &[i64], cells: u32) -> Option<(Vec<u8>, u32)> {
    let base = ma::rgba(buf)?;
    let n = if base.width() > 0 { base.width() } else { 16 };
    let turns: Vec<i64> = if rotations.is_empty() { vec![0] } else { rotations.iter().map(|r| ((r % 360) + 360) % 360).collect() };
    if cells <= 1 || turns.len() <= 1 { return Some((ma::encode_png(&base)?, 1)); }
    let rotated: HashMap<i64, image::RgbaImage> = turns.iter().map(|t| (*t, match t { 90 => image::imageops::rotate90(&base), 180 => image::imageops::rotate180(&base), 270 => image::imageops::rotate270(&base), _ => base.clone() })).collect();
    let mut out = image::RgbaImage::new(n * cells, n * cells);
    use rand::Rng;
    let mut rng = rand::thread_rng();
    for y in 0..cells { for x in 0..cells {
        let t = turns[rng.gen_range(0..turns.len())];
        image::imageops::overlay(&mut out, &rotated[&t], (x * n) as i64, (y * n) as i64);
    } }
    Some((ma::encode_png(&out)?, cells))
}

async fn newest_block_version(asked: Option<String>) -> Option<String> {
    if let Some(a) = asked.filter(|a| !a.is_empty()) { return Some(a); }
    let m = vi::manifest_index().await;
    m.latest["snapshot"].as_str().or(m.latest["release"].as_str()).map(String::from)
}

// ── A version's icon ────────────────────────────────────────────────────────
pub async fn version_icon(b: &Arc<Backend>, version: &str, profile_id: Option<String>, warm: bool) -> Value {
    if warm { b.models.no_keep.fetch_add(1, Ordering::SeqCst); }
    let r = version_icon_inner(b, version, profile_id).await;
    if warm { b.models.no_keep.fetch_sub(1, Ordering::SeqCst); }
    r
}
async fn version_icon_inner(b: &Arc<Backend>, version: &str, profile_id: Option<String>) -> Value {
    let mut r = vi::resolve_version_icon(version).await;
    if r["kind"] != "model" { return r; }
    let src = r["from"].as_str().filter(|f| !f.is_empty()).map(String::from).unwrap_or_else(|| version.to_string());
    r["cacheAs"] = json!(src);
    super::icons::sweep(b, "version-icons");
    let f = super::icons::version_icon_file(b, &src);
    if f.exists() { r["fileUrl"] = json!(crate::paths::file_url(&f)); r["file"] = json!(f); return r; }
    let name = s(&r["name"]);
    let item = r["modelKind"] == "item";
    let id = if item { format!("minecraft:item/{name}") } else { format!("minecraft:{name}") };
    let q = Q { profile_id: profile_id.clone(), version: Some(src.clone()), overrides: None };
    let desc = describe_model(b, q.clone(), id, None, None).await;
    if desc["error"].is_string() && item {
        if let Some(st) = stack_for(b, &q, true).await {
            if let Some(via) = st.models.json(&ma::item_def_path(&format!("minecraft:{name}"))).await.and_then(|d| ma::model_from_item_def(&d)) {
                let m = if truthy(&via["model"]) { s(&via["model"]) } else { s(&via["base"]) };
                if !m.is_empty() {
                    let second = describe_model(b, q.clone(), m, None, None).await;
                    if !second["error"].is_string() { r["draw"] = second; return r; }
                }
            }
        }
    }
    if desc["error"].is_string() { r["kind"] = json!("release"); r["reason"] = desc["error"].clone(); return r; }
    r["draw"] = desc;
    r
}

// ── Panoramas ───────────────────────────────────────────────────────────────
const PANORAMA_ASSET_PREFIX: &str = "minecraft/textures/gui/title/background/panorama_";
const PANORAMA_BASES: [&str; 3] = ["assets/minecraft/textures/gui/title/background/", "assets/minecraft/textures/gui/title/background/panorama/", "assets/minecraft/textures/gui/background/"];
fn usable_face(b: &[u8]) -> bool { ma::png_size(b).map(|(w, h)| w >= 16 && h >= 16).unwrap_or(false) }
struct Faces { faces: Vec<Vec<u8>>, overlay: Option<Vec<u8>> }

fn panorama_from(get: &dyn Fn(&str) -> Option<Vec<u8>>) -> Option<Faces> {
    for base in PANORAMA_BASES {
        let mut found = vec![];
        for i in 0..6 { match get(&format!("{base}panorama_{i}.png")) { Some(d) if usable_face(&d) => found.push(d), _ => break } }
        let overlay = get(&format!("{base}panorama_overlay.png")).filter(|d| usable_face(d));
        if found.len() != 6 { if overlay.is_none() { continue; } return Some(Faces { faces: vec![], overlay }); }
        return Some(Faces { faces: found, overlay });
    }
    None
}
fn panorama_from_dir(root: &Path) -> Option<Faces> { panorama_from(&|p: &str| std::fs::read(crate::paths::inside(root, p)?).ok()) }
fn panorama_from_archive(file: &Path) -> Option<Faces> {
    let src = Source::zip("", "", file)?;
    panorama_from(&|p: &str| src.get_blocking(p))
}
fn panorama_urls(f: &Faces) -> (Vec<String>, Option<String>) {
    let faces = f.faces.iter().map(|raw| {
        let small = ma::rgba(raw).map(|img| image::imageops::resize(&img, 512, 512, image::imageops::FilterType::Lanczos3)).and_then(|img| {
            let mut c = std::io::Cursor::new(Vec::new());
            let enc = image::codecs::png::PngEncoder::new_with_quality(&mut c, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
            img.write_with_encoder(enc).ok()?;
            Some(c.into_inner())
        });
        ma::data_url(small.as_deref().unwrap_or(raw))
    }).collect();
    (faces, f.overlay.as_ref().map(|o| ma::data_url(o)))
}

fn asset_object(b: &Backend, hash: &str) -> PathBuf { b.paths.assets().join("objects").join(&hash[..2.min(hash.len())]).join(hash) }
fn find_asset_index(b: &Backend, version: &str) -> Option<PathBuf> {
    let idx = b.paths.assets().join("indexes");
    let try_index = |id: &str| { let p = idx.join(format!("{id}.json")); (!id.is_empty() && p.exists()).then_some(p) };
    for e in std::fs::read_dir(b.paths.clients()).into_iter().flatten().flatten() {
        let vd = e.path().join("versions");
        for v in std::fs::read_dir(&vd).into_iter().flatten().flatten() {
            let name = v.file_name().to_string_lossy().into_owned();
            for file in [format!("{name}.json"), format!("{version}.json")] {
                let Some(j) = std::fs::read_to_string(vd.join(&name).join(&file)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
                if j["id"] != version && j["inheritsFrom"] != version { continue; }
                let id = j["assetIndex"]["id"].as_str().or(j["assets"].as_str()).unwrap_or("");
                if let Some(h) = try_index(id) { return Some(h); }
            }
        }
    }
    let major = re(r"^(\d+\.\d+)").captures(version).map(|c| c[1].to_string());
    try_index(version).or_else(|| major.and_then(|m| try_index(&m)))
}
async fn fetch_object(b: &Backend, hash: &str) -> Result<Vec<u8>> {
    let dest = asset_object(b, hash);
    if let Ok(d) = tokio::fs::read(&dest).await { return Ok(d); }
    let r = crate::http::CLIENT.get(format!("https://resources.download.minecraft.net/{}/{hash}", &hash[..2])).send().await?;
    if !r.status().is_success() { anyhow::bail!("HTTP {}", r.status().as_u16()); }
    let buf = r.bytes().await?.to_vec();
    if let Some(p) = dest.parent() { let _ = tokio::fs::create_dir_all(p).await; }
    let _ = tokio::fs::write(&dest, &buf).await;
    Ok(buf)
}
async fn panorama_from_files(b: &Arc<Backend>, version: &str) -> Option<Faces> {
    let st = stack_for(b, &Q { profile_id: None, version: Some(version.into()), overrides: Some(true) }, true).await?;
    let mut out = vec![];
    for i in 0..6 {
        let hit = st.models.get(&format!("assets/minecraft/textures/gui/title/background/panorama_{i}.png")).await?;
        if !usable_face(&hit.0) { return None; }
        out.push((*hit.0).clone());
    }
    Some(Faces { faces: out, overlay: None })
}
async fn fetch_panorama(b: &Arc<Backend>, version: &str) -> Result<Faces> {
    let manifest = vi::manifest_index().await;
    let meta = manifest.get(version).ok_or_else(|| anyhow::anyhow!("Mojang has no version called {version}"))?.clone();
    let vj: Value = crate::http::get_json(&meta.url).await?;
    let ai = &vj["assetIndex"];
    let url = ai["url"].as_str().ok_or_else(|| anyhow::anyhow!("{version} has no asset index"))?;
    let objects: Value = crate::http::get_json::<Value>(url).await?["objects"].clone();
    let dir = b.paths.assets().join("indexes");
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::write(dir.join(format!("{}.json", s(&ai["id"]))), serde_json::to_string(&json!({ "objects": objects })).unwrap_or_default());
    if objects[format!("{PANORAMA_ASSET_PREFIX}0.png")].is_null() {
        return panorama_from_files(b, version).await.ok_or_else(|| anyhow::anyhow!("{version} has no panorama, in its assets or its jar"));
    }
    let mut faces = vec![];
    for i in 0..6 {
        let h = objects[format!("{PANORAMA_ASSET_PREFIX}{i}.png")]["hash"].as_str().ok_or_else(|| anyhow::anyhow!("{version}'s asset index has no panorama_{i}"))?;
        faces.push(fetch_object(b, h).await.map_err(|e| anyhow::anyhow!("panorama_{i}: {e}"))?);
    }
    let overlay = match objects[format!("{PANORAMA_ASSET_PREFIX}overlay.png")]["hash"].as_str() { Some(h) => fetch_object(b, h).await.ok(), None => None };
    Ok(Faces { faces, overlay })
}

async fn version_panorama(b: &Arc<Backend>, version: &str) -> Value {
    let v = version.trim().to_string();
    if v.is_empty() { return json!({ "error": "no version given" }); }
    if let Some(x) = b.models.panoramas.lock().get(&v).cloned() { return x; }
    let cache = super::icons::cache_file(b, "version-panoramas", &v, ".json");
    if let Some(x) = std::fs::read(&cache).ok().and_then(|t| serde_json::from_slice::<Value>(&t).ok()) { b.models.panoramas.lock().insert(v.clone(), x.clone()); return x; }
    let mut faces: Option<Faces> = None;
    if let Some(idx) = find_asset_index(b, &v) {
        if let Some(objects) = std::fs::read_to_string(&idx).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).map(|j| j["objects"].clone()) {
            let mut bufs = vec![];
            for i in 0..6 {
                let Some(h) = objects[format!("{PANORAMA_ASSET_PREFIX}{i}.png")]["hash"].as_str() else { break };
                let Ok(d) = std::fs::read(asset_object(b, h)) else { break };
                bufs.push(d);
            }
            if bufs.len() == 6 {
                let overlay = objects[format!("{PANORAMA_ASSET_PREFIX}overlay.png")]["hash"].as_str().and_then(|h| std::fs::read(asset_object(b, h)).ok());
                faces = Some(Faces { faces: bufs, overlay });
            } else { log(&format!("panorama: {v} asset index has {}/6 faces downloaded", bufs.len())); }
        }
    }
    if faces.is_none() { if let Some(jar) = find_client_jar(b, &v) { faces = tokio::task::spawn_blocking(move || panorama_from_archive(&jar)).await.ok().flatten(); } }
    let faces = match faces { Some(f) => f, None => match fetch_panorama(b, &v).await { Ok(f) => f, Err(e) => return json!({ "error": format!("Couldn't get {v}'s panorama: {e}") }) } };
    let (urls, overlay) = tokio::task::spawn_blocking(move || panorama_urls(&faces)).await.unwrap_or_default();
    let forward = if urls.len() == 6 { Some(urls[0].clone()) } else { overlay.clone() };
    let Some(forward) = forward else { return json!({ "error": format!("{v} has no panorama") }) };
    let answer = json!({ "faces": urls, "forward": forward, "overlay": overlay });
    b.models.panoramas.lock().insert(v.clone(), answer.clone());
    if let Some(p) = cache.parent() { let _ = std::fs::create_dir_all(p); }
    let _ = std::fs::write(&cache, serde_json::to_vec(&answer).unwrap_or_default());
    answer
}

fn pack_folder_signature(root: &Path) -> String {
    let mut parts = vec![];
    for sub in ["resourcepacks", "mods"] {
        for e in std::fs::read_dir(root.join(sub)).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            match e.metadata() {
                Ok(m) => parts.push(format!("{sub}/{n}:{}:{}", m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0), m.len())),
                Err(_) => parts.push(format!("{sub}/{n}")),
            }
        }
    }
    if let Ok(m) = std::fs::metadata(root.join("options.txt")) { parts.push(format!("options:{}", m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0))); }
    parts.sort();
    parts.join("|")
}

async fn pack_panoramas(b: &Arc<Backend>, pid: &str) -> Value {
    let root = instance_root(b, pid);
    let sig = pack_folder_signature(&root);
    if let Some((s0, v)) = b.models.pack_panoramas.lock().get(pid).cloned() { if s0 == sig { return v; } }
    let value = {
        let root = root.clone();
        tokio::task::spawn_blocking(move || {
            let enabled: HashSet<String> = crate::content::enabled_packs(&root).into_iter().map(|p| p.strip_prefix("file/").map(String::from).unwrap_or(p)).collect();
            let mut cands: Vec<(PathBuf, String, &str, bool, bool)> = vec![];
            for e in std::fs::read_dir(root.join("resourcepacks")).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                let d = e.file_type().map(|t| t.is_dir()).unwrap_or(false);
                if d || n.to_lowercase().ends_with(".zip") { cands.push((e.path(), n.clone(), "pack", d, enabled.contains(&n))); }
            }
            for e in std::fs::read_dir(root.join("mods")).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().into_owned();
                if e.file_type().map(|t| t.is_file()).unwrap_or(false) && n.to_lowercase().ends_with(".jar") { cands.push((e.path(), n, "mod", false, false)); }
            }
            cands.sort_by(|a, b| b.4.cmp(&a.4).then_with(|| (a.2 != "pack").cmp(&(b.2 != "pack"))));
            let (mut panoramas, mut scanned) = (vec![], 0);
            for (full, name, kind, dir, on) in cands {
                if panoramas.len() >= 6 { break; }
                let s0 = scanned; scanned += 1;
                if s0 >= 150 { break; }
                let Some(f) = (if dir { panorama_from_dir(&full) } else { panorama_from_archive(&full) }) else { continue };
                let (urls, overlay) = panorama_urls(&f);
                panoramas.push(json!({ "name": re(r"(?i)\.(zip|jar)$").replace(&name, ""), "kind": kind, "enabled": on, "faces": urls, "overlayOnly": urls.len() < 6,
                    "forward": if urls.len() == 6 { json!(urls[0]) } else { json!(overlay) }, "overlay": overlay }));
            }
            json!({ "panoramas": panoramas, "scanned": scanned, "truncated": scanned >= 150 })
        }).await.unwrap_or_else(|_| json!({ "panoramas": [] }))
    };
    let mut m = b.models.pack_panoramas.lock();
    if m.len() > 12 { m.clear(); }
    m.insert(pid.to_string(), (sig, value.clone()));
    value
}

async fn version_banner(b: &Arc<Backend>, version: &str) -> Value {
    let v = version.trim().to_string();
    if v.is_empty() { return Value::Null; }
    if let Some(x) = b.models.banners.lock().get(&v).cloned() { return x; }
    let cache = super::icons::cache_file(b, "version-banners", &v, ".bin");
    if let Ok(c) = std::fs::read(&cache) {
        if let Some(nl) = c.iter().position(|x| *x == b'\n') {
            use base64::Engine;
            let out = json!({ "url": null, "dataUrl": format!("data:{};base64,{}", String::from_utf8_lossy(&c[..nl]), base64::engine::general_purpose::STANDARD.encode(&c[nl + 1..])) });
            b.models.banners.lock().insert(v.clone(), out.clone());
            return out;
        }
    }
    for name in [format!("{v}_banner.png"), format!("{v}_banner.jpg"), format!("{v}.jpg"), format!("{v}.png")] {
        let url = format!("https://minecraft.wiki/images/{}", urlencoding::encode(&name));
        let Ok(r) = crate::http::CLIENT.get(&url).send().await else { continue };
        if !r.status().is_success() { continue; }
        let ct = r.headers().get("content-type").and_then(|h| h.to_str().ok()).unwrap_or("").to_string();
        if !ct.starts_with("image/") { continue; }
        let Ok(buf) = r.bytes().await else { continue };
        let mut file = format!("{}\n", ct.split(';').next().unwrap_or("")).into_bytes();
        file.extend_from_slice(&buf);
        if let Some(p) = cache.parent() { let _ = std::fs::create_dir_all(p); }
        let _ = std::fs::write(&cache, &file);
        use base64::Engine;
        let out = json!({ "url": url, "dataUrl": format!("data:{ct};base64,{}", base64::engine::general_purpose::STANDARD.encode(&buf)) });
        b.models.banners.lock().insert(v.clone(), out.clone());
        return out;
    }
    b.models.banners.lock().insert(v, Value::Null);
    Value::Null
}

async fn project_icons(b: &Arc<Backend>, pid: &str) -> Value {
    let mut out: Vec<Value> = vec![];
    let Some(p) = profile(b, pid) else { return json!({ "icons": out }) };
    let mut roots: Vec<(String, Option<String>)> = vec![];
    if let Some(r) = p.pointer("/project/root").and_then(|v| v.as_str()) { roots.push((r.into(), p.pointer("/project/modId").and_then(|v| v.as_str()).map(String::from))); }
    for m in dev_mod_roots(b, pid) { if !roots.iter().any(|r| same_dir(&r.0, &m.0)) { roots.push(m); } }
    for (r, mod_id) in roots {
        let rp = PathBuf::from(&r);
        let mod_id = mod_id.or_else(|| crate::devproject::mod_id(&rp));
        let icon = match crate::devproject::icon(&rp, mod_id.as_deref()) { Some(i) => Some(i), None => super::dev::icon_online(b, &rp, mod_id.as_deref()).await };
        if let Some(icon) = icon { out.push(json!({ "name": format!("{} (project)", mod_id.clone().unwrap_or_else(|| rp.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())), "icon": icon })); }
    }
    let from = &p["fromProject"];
    if truthy(&from["id"]) {
        let id = nstr(&from["id"]);
        let r: Option<Value> = async {
            if from["source"] == "curseforge" {
                let r = crate::http::CLIENT.get(format!("{}/mods?modId={}", crate::content::WORKER_URL, urlencoding::encode(&id))).header("accept", "application/json").timeout(Duration::from_secs(8)).send().await.ok()?;
                let d = r.json::<Value>().await.ok()?["data"].clone();
                let icon = d["logo"]["thumbnailUrl"].as_str().filter(|x| !x.is_empty()).or(d["logo"]["url"].as_str())?.to_string();
                Some(json!({ "name": format!("{} (made from)", d["name"].as_str().filter(|x| !x.is_empty()).or(from["title"].as_str()).unwrap_or("The mod")), "icon": icon }))
            } else {
                let r = crate::http::CLIENT.get(format!("https://api.modrinth.com/v2/project/{}", urlencoding::encode(&id))).timeout(Duration::from_secs(8)).send().await.ok()?;
                let d: Value = r.json().await.ok()?;
                let icon = d["icon_url"].as_str().filter(|x| !x.is_empty())?.to_string();
                Some(json!({ "name": format!("{} (made from)", d["title"].as_str().filter(|x| !x.is_empty()).or(from["title"].as_str()).unwrap_or("The mod")), "icon": icon }))
            }
        }.await;
        if let Some(r) = r { out.push(r); }
    }
    json!({ "icons": out })
}

fn hex(p: &image::Rgba<u8>) -> String { format!("#{:02x}{:02x}{:02x}", p[0], p[1], p[2]) }
fn block_colors(src: &[u8]) -> Value {
    let Ok(img) = image::load_from_memory(src) else { return json!({ "error": "that texture could not be read" }) };
    let (w, h) = (img.width(), img.height());
    let img = if w > 160 || h > 160 { img.resize(160, 160, image::imageops::FilterType::Lanczos3) } else { img };
    let img = img.to_rgba8();
    let mut px: Vec<(image::Rgba<u8>, f64)> = img.pixels().filter(|p| p[3] >= 128).map(|p| (*p, (0.2126 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.0722 * p[2] as f64) / 255.0)).collect();
    if px.is_empty() { return json!({ "error": "that texture has nothing solid in it" }); }
    px.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
    let n = px.len();
    json!({ "success": true, "dark": hex(&px[(n as f64 * 0.25) as usize].0), "light": hex(&px[(n as f64 * 0.75) as usize].0), "count": n })
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let q = Q::from(&o);
    let opt = |v: &Value| v.as_str().filter(|x| !x.is_empty()).map(String::from);
    Ok(Some(match ch {
        "model:list" => list_models(b, &o).await,
        "model:describe" => describe_model(b, q, s(&o["id"]), o["state"].as_str().map(String::from), opt(&o["variant"])).await,
        "model:states" => model_states(b, &q, &s(&o["id"])).await,
        "model:entity" => describe_entity(b, q, s(&o["name"]), opt(&o["texture"]), opt(&o["textureFor"])).await,
        "model:blockFaces" => {
            let Some(version) = newest_block_version(q.version.clone()).await else { return Ok(Some(json!({ "items": [], "total": 0, "error": "No Minecraft version could be read yet" }))) };
            let mut o2 = o.clone();
            o2["version"] = json!(version);
            let mut got = list_block_faces(b, &o2).await;
            let items = got["items"].as_array().cloned().unwrap_or_default();
            let items = tokio::task::spawn_blocking(move || items.into_iter().map(|mut it| {
                let mut buf = first_frame(&ma::from_data_url(&s(&it["url"])));
                if it["tinted"] == true { if let Some(t) = it["tint"].as_array() { let t: Vec<f64> = t.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect(); buf = tint_texture(&buf, &t); } }
                it["url"] = json!(ma::data_url(&buf));
                it["height"] = it["width"].clone();
                it["frames"] = json!(1);
                it
            }).collect::<Vec<_>>()).await.unwrap_or_default();
            got["items"] = json!(items);
            got
        }
        "model:blockFace" => {
            let Some(version) = newest_block_version(q.version.clone()).await else { return Ok(Some(json!({ "error": "No Minecraft version could be read yet" }))) };
            let mut got = block_faces(b, &Q { version: Some(version), ..q }, &s(&o["id"])).await;
            if got["error"].is_string() { return Ok(Some(got)); }
            let tint: Option<Vec<f64>> = got["tint"].as_array().map(|t| t.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
            let faces = got["faces"].as_array().cloned().unwrap_or_default();
            let faces = tokio::task::spawn_blocking(move || faces.into_iter().map(|mut f| {
                if let Some(png) = face_layers_png(f["layers"].as_array().map(|v| v.as_slice()).unwrap_or(&[]), tint.as_deref()) {
                    f["url"] = json!(ma::data_url(&png)); f["height"] = f["width"].clone(); f["frames"] = json!(1);
                }
                if let Some(m) = f.as_object_mut() { m.remove("layers"); }
                f
            }).collect::<Vec<_>>()).await.unwrap_or_default();
            got["faces"] = json!(faces);
            got
        }
        "model:blockTile" => {
            let Some(version) = newest_block_version(q.version.clone()).await else { return Ok(Some(json!({ "error": "No Minecraft version could be read yet" }))) };
            let id = s(&o["id"]);
            let got = block_faces(b, &Q { version: Some(version), overrides: Some(truthy(&o["overrides"])), ..q }, &id).await;
            if got["error"].is_string() { return Ok(Some(got)); }
            let faces = got["faces"].as_array().cloned().unwrap_or_default();
            let Some(face) = faces.iter().find(|f| f["texture"] == o["texture"]).or(faces.first()).cloned() else { return Ok(Some(json!({ "error": "that block has no face to tile" }))) };
            let tint: Option<Vec<f64>> = got["tint"].as_array().map(|t| t.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect());
            let rotations: Vec<i64> = got["rotations"].as_array().map(|r| r.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default();
            let cells = if truthy(&o["random"]) && got["random"] == true { 16 } else { 1 };
            let f2 = face.clone();
            let tile = tokio::task::spawn_blocking(move || {
                let buf = face_layers_png(f2["layers"].as_array().map(|v| v.as_slice()).unwrap_or(&[]), tint.as_deref())?;
                block_tile_png(&buf, &rotations, cells)
            }).await.ok().flatten();
            let Some((png, cells)) = tile else { return Ok(Some(json!({ "error": "that face has no texture" }))) };
            json!({ "success": true, "id": id, "texture": face["texture"], "label": face["label"], "url": ma::data_url(&png), "cells": cells, "rotations": got["rotations"], "random": got["random"] == true, "tinted": face["tinted"] })
        }
        "model:blockColors" => {
            let src = if truthy(&o["file"]) { std::fs::read(s(&o["file"])).ok() } else if truthy(&o["url"]) { Some(ma::from_data_url(&s(&o["url"]))) } else { return Ok(Some(json!({ "error": "no texture" }))) };
            match src { Some(src) => tokio::task::spawn_blocking(move || block_colors(&src)).await.unwrap_or(Value::Null), None => json!({ "error": "that file could not be read" }) }
        }
        "icon:versionIcon" => version_icon(b, &s(&o["version"]), q.profile_id, truthy(&o["warm"])).await,
        "icon:pickerVersions" => vi::picker_versions().await,
        "icon:projectIcons" => match q.profile_id { Some(p) => project_icons(b, &p).await, None => json!({ "icons": [] }) },
        "icon:versionBanner" => version_banner(b, &s(&o["version"])).await,
        "icon:packPanoramas" => match q.profile_id { Some(p) => pack_panoramas(b, &p).await, None => json!({ "panoramas": [] }) },
        "icon:versionPanorama" => version_panorama(b, &s(&o["version"])).await,
        _ => return Ok(None),
    }))
}
