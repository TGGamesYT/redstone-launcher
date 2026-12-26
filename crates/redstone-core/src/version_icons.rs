//! Which block or item stands for a Minecraft version: versions.json in the
//! launcher's repository maps versions to a model, an entry carries forward
//! until the next one (unless it is half a year stale), snapshots take the
//! icon of the release they lead to, and anything before 1.8 is legacy.
//! backend/version-icons.js, in Rust.

use crate::http::CLIENT;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

const VERSIONS_JSON_URL: &str = "https://raw.githubusercontent.com/TGGamesYT/redstone-launcher/main/versions.json";
const MANIFEST_URL: &str = "https://launchermeta.mojang.com/mc/game/version_manifest_v2.json";
const LIST_TTL: Duration = Duration::from_secs(24 * 60 * 60);
pub const STALE_AFTER_MS: i64 = 183 * 24 * 60 * 60 * 1000;
const FIRST_MODELLED: &str = "1.8";

pub fn version_parts(v: &str) -> Vec<u64> {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^\d+(\.\d+)*").unwrap());
    re.find(v).map(|m| m.as_str().split('.').filter(|p| !p.is_empty()).map(|p| p.parse::<u64>().unwrap_or(u64::MAX)).collect()).unwrap_or_default()
}
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let (x, y) = (version_parts(a), version_parts(b));
    for i in 0..x.len().max(y.len()) {
        let (p, q) = (x.get(i).copied().unwrap_or(0), y.get(i).copied().unwrap_or(0));
        if p != q { return p.cmp(&q); }
    }
    std::cmp::Ordering::Equal
}
pub fn looks_like_release(v: &str) -> bool {
    let v = v.trim();
    !v.is_empty() && v.split('.').all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
}

#[derive(Clone)]
pub struct Entry { pub version: String, pub kind: String, pub name: String, pub model: String }

#[derive(Clone)]
pub struct Meta { pub id: String, pub kind: String, pub url: String, pub at: Option<i64> }

#[derive(Clone, Default)]
pub struct Manifest { pub by: Vec<Meta>, pub latest: Value }
impl Manifest { pub fn get(&self, id: &str) -> Option<&Meta> { self.by.iter().find(|m| m.id == id) } }

struct State { data: Option<PathBuf>, list: Option<(Instant, Vec<Entry>)>, manifest: Option<Manifest> }
fn state() -> &'static Mutex<State> { static S: OnceLock<Mutex<State>> = OnceLock::new(); S.get_or_init(|| Mutex::new(State { data: None, list: None, manifest: None })) }
pub fn configure(data: PathBuf) { state().lock().data = Some(data); }
fn log(m: &str) { eprintln!("{m}"); }

fn parse_list(j: &Value) -> Vec<Entry> {
    let mut out = vec![];
    for (version, model) in j.as_object().into_iter().flatten() {
        let m = model.as_str().unwrap_or("").trim().to_string();
        let Some((kind, name)) = m.split_once('/').filter(|(k, n)| (*k == "block" || *k == "item") && !n.is_empty()) else {
            log(&format!("version icons: ignoring \"{version}\": \"{m}\" is not block/… or item/…"));
            continue;
        };
        out.push(Entry { version: version.clone(), kind: kind.into(), name: name.into(), model: format!("{kind}/{name}") });
    }
    out.sort_by(|a, b| compare_versions(&a.version, &b.version));
    out
}

pub async fn version_list(force: bool) -> Vec<Entry> {
    let data = {
        let s = state().lock();
        if !force { if let Some((at, e)) = &s.list { if at.elapsed() < LIST_TTL { return e.clone(); } } }
        s.data.clone()
    };
    let cache = data.map(|d| d.join("cache").join("versions.json"));
    let cached: Option<Value> = match &cache { Some(c) => tokio::fs::read(c).await.ok().and_then(|b| serde_json::from_slice(&b).ok()), None => None };
    let fetched: anyhow::Result<Value> = async {
        let r = CLIENT.get(VERSIONS_JSON_URL).send().await?;
        if !r.status().is_success() { anyhow::bail!("HTTP {}", r.status().as_u16()); }
        Ok(r.json().await?)
    }.await;
    match fetched.and_then(|j| { let e = parse_list(&j); if e.is_empty() { anyhow::bail!("the list is empty") } Ok((j, e)) }) {
        Ok((j, entries)) => {
            state().lock().list = Some((Instant::now(), entries.clone()));
            if let Some(c) = &cache {
                if let Some(p) = c.parent() { let _ = tokio::fs::create_dir_all(p).await; }
                let _ = tokio::fs::write(c, serde_json::to_vec(&j).unwrap_or_default()).await;
            }
            entries
        }
        Err(e) => {
            log(&format!("version icons: could not fetch the list ({e})"));
            if let Some(c) = cached {
                let entries = parse_list(&c);
                if !entries.is_empty() {
                    let at = Instant::now().checked_sub(LIST_TTL / 2).unwrap_or_else(Instant::now);
                    state().lock().list = Some((at, entries.clone()));
                    return entries;
                }
            }
            vec![]
        }
    }
}

pub fn parse_time(s: &str) -> Option<i64> { chrono::DateTime::parse_from_rfc3339(s).ok().map(|d| d.timestamp_millis()) }

pub async fn manifest_index() -> Manifest {
    if let Some(m) = state().lock().manifest.clone() { return m; }
    let got: anyhow::Result<Value> = async {
        let r = CLIENT.get(MANIFEST_URL).send().await?;
        if !r.status().is_success() { anyhow::bail!("HTTP {}", r.status().as_u16()); }
        Ok(r.json().await?)
    }.await;
    let m = match got {
        Ok(j) => {
            let mut by: Vec<Meta> = vec![];
            for v in j["versions"].as_array().into_iter().flatten() {
                let meta = Meta { id: v["id"].as_str().unwrap_or("").into(), kind: v["type"].as_str().unwrap_or("").into(), url: v["url"].as_str().unwrap_or("").into(), at: v["releaseTime"].as_str().and_then(parse_time) };
                match by.iter().position(|x| x.id == meta.id) { Some(i) => by[i] = meta, None => by.push(meta) }
            }
            Manifest { by, latest: if j["latest"].is_object() { j["latest"].clone() } else { json!({}) } }
        }
        Err(e) => { log(&format!("version icons: no version manifest ({e})")); Manifest { by: vec![], latest: json!({}) } }
    };
    state().lock().manifest = Some(m.clone());
    m
}

fn snapshot_target(v: &str, entries: &[Entry], manifest: &Manifest) -> Option<String> {
    if let Some(at) = manifest.get(v).and_then(|m| m.at) {
        let mut best: Option<&Meta> = None;
        for m in &manifest.by {
            let Some(mat) = m.at else { continue };
            if m.kind != "release" || mat <= at { continue; }
            if best.map(|b| mat < b.at.unwrap_or(i64::MAX)).unwrap_or(true) { best = Some(m); }
        }
        if let Some(b) = best { return Some(b.id.clone()); }
    }
    let newest = entries.last()?.version.clone();
    let out = manifest.get(&newest).map(|nm| nm.kind == "release" || looks_like_release(&nm.id)).unwrap_or(false);
    if out { None } else { Some(newest) }
}

/// { kind: model | snapshot | release | legacy, reason, ... }.
pub async fn resolve_version_icon(version: &str) -> Value {
    let mut v = version.trim().to_string();
    let mut via: Option<(String, String)> = None;
    loop {
        if v.is_empty() { return json!({ "kind": "legacy", "reason": "no version given" }); }
        let (entries, manifest) = tokio::join!(version_list(false), manifest_index());
        let meta = manifest.get(&v).cloned();
        if !looks_like_release(&v) {
            if via.is_none() {
                if let Some(target) = snapshot_target(&v, &entries, &manifest) { via = Some((v.clone(), target.clone())); v = target; continue; }
            }
            if let Some((orig, _)) = &via { return json!({ "kind": "snapshot", "reason": format!("{orig} is not a release") }); }
            return json!({ "kind": "snapshot", "reason": format!("{v} is not a release") });
        }
        let r = (|| {
            if compare_versions(&v, FIRST_MODELLED).is_lt() {
                return json!({ "kind": "legacy", "reason": format!("{v} is older than {FIRST_MODELLED}, which is where block models start") });
            }
            if entries.is_empty() { return json!({ "kind": "release", "reason": "no version list available" }); }
            let mut pick: Option<&Entry> = None;
            for e in &entries { if compare_versions(&e.version, &v).is_le() { pick = Some(e); } else { break; } }
            let Some(pick) = pick else { return json!({ "kind": "legacy", "reason": format!("{v} is older than the first listed version ({})", entries[0].version) }) };
            if let (Some(at), Some(pat)) = (meta.as_ref().and_then(|m| m.at), manifest.get(&pick.version).and_then(|m| m.at)) {
                let gap = at - pat;
                if gap > STALE_AFTER_MS {
                    let days = (gap as f64 / (24.0 * 60.0 * 60.0 * 1000.0)).round() as i64;
                    return json!({ "kind": "release", "reason": format!("the newest listed version ({}) came out {days} days before {v}", pick.version), "staleFrom": pick.version });
                }
            }
            json!({ "kind": "model", "model": pick.model, "modelKind": pick.kind, "name": pick.name, "from": pick.version, "exact": pick.version == v,
                "reason": if pick.version == v { format!("{v} is listed") } else { format!("{v} carries forward from {}", pick.version) } })
        })();
        return match via {
            None => r,
            Some((orig, target)) => {
                if r["kind"] == "model" {
                    let mut r = r;
                    let reason = format!("{orig} is on the way to {target}, which is {}", r["reason"].as_str().unwrap_or(""));
                    r["forVersion"] = json!(target);
                    r["reason"] = json!(reason);
                    r
                } else { json!({ "kind": "snapshot", "reason": format!("{orig} is not a release") }) }
            }
        };
    }
}

pub async fn picker_versions() -> Value {
    let (entries, manifest) = tokio::join!(version_list(false), manifest_index());
    let (mut releases, mut snapshots): (Vec<&Meta>, Vec<&Meta>) = manifest.by.iter().partition(|m| m.kind == "release");
    releases.sort_by_key(|m| std::cmp::Reverse(m.at.unwrap_or(0)));
    snapshots.sort_by_key(|m| std::cmp::Reverse(m.at.unwrap_or(0)));
    let row = |m: &&Meta| json!({ "id": m.id, "at": m.at, "type": m.kind });
    let newest = entries.last().map(|e| e.version.clone());
    let out = newest.as_ref().and_then(|n| manifest.get(n)).map(|nm| nm.kind == "release" || looks_like_release(&nm.id)).unwrap_or(false);
    json!({ "releases": releases.iter().map(row).collect::<Vec<_>>(), "snapshots": snapshots.iter().map(row).collect::<Vec<_>>(),
        "latest": manifest.latest, "next": if out { Value::Null } else { json!(newest) } })
}
