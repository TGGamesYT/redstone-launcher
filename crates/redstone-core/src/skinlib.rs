//! The local skin library (textures/skinlibrary.json), in the Electron
//! launcher's format: `{ [account uuid]: [skin...], "__pool_order__": [ids],
//! "__deleted__": { [uuid]: { [pixelHash or "id:<id>"]: when } } }`.
//!
//! Skins are filed under the account that added them. With the
//! poolSkinsAcrossAccounts setting on, every account sees one pool, which is
//! a view over the same file. Deletions are remembered for half a year so a
//! sync does not bring a deleted skin back.

use base64::Engine;
use serde_json::{json, Map, Value};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};

pub const POOL_ORDER_KEY: &str = "__pool_order__";
pub const DELETED_KEY: &str = "__deleted__";
const TOMBSTONE_TTL: i64 = 183 * 24 * 3600 * 1000;

fn now() -> i64 { crate::profiles::now_ms() }
fn b64() -> base64::engine::GeneralPurpose { base64::engine::general_purpose::STANDARD }

pub fn file(data: &Path) -> PathBuf { data.join("textures").join("skinlibrary.json") }

/// The base64 of a PNG, without a data: prefix.
pub fn payload(b: &str) -> &str { crate::heads::strip_data_url(b) }

/// Holds an actual PNG (its base64 starts with the PNG signature).
pub fn is_skin_png(b: &str) -> bool {
    let p = payload(b);
    p.len() > 60 && p.starts_with("iVBORw0KGgo") && p.chars().all(|c| c.is_ascii_alphanumeric() || "+/= \n\r\t".contains(c))
}
pub fn is_skin_record(s: &Value) -> bool { s.is_object() && s["base64"].as_str().map(is_skin_png).unwrap_or(false) }

fn real(v: &Value) -> bool {
    let t = match v { Value::String(s) => s.trim().to_string(), Value::Null => return false, o => o.to_string() };
    !t.is_empty() && !matches!(t.to_lowercase().as_str(), "undefined" | "null" | "nan")
}

/// Fills in an id and a name an older version may have left out.
pub fn tidy(s: &Value, i: usize) -> Value {
    let name_ok = s["name"].is_string() && real(&s["name"]);
    if real(&s["id"]) && name_ok { return s.clone(); }
    let mut t = s.clone();
    if !real(&s["id"]) {
        let ph = s["pixelHash"].as_str().map(String::from).unwrap_or_else(|| i.to_string());
        t["id"] = json!(format!("old-{}-{}", ph, s["addedAt"].as_i64().unwrap_or(0)));
    }
    if !name_ok { t["name"] = json!("Skin"); }
    t
}

fn clean_buckets(obj: &mut Map<String, Value>) -> bool {
    let mut changed = false;
    for (k, v) in obj.iter_mut() {
        if k == POOL_ORDER_KEY || k == DELETED_KEY { continue; }
        let Some(arr) = v.as_array() else { continue };
        let clean: Vec<Value> = arr.iter().filter(|s| is_skin_record(s)).enumerate().map(|(i, s)| tidy(s, i)).collect();
        if clean != *arr { *v = Value::Array(clean); changed = true; }
    }
    changed
}

pub fn load(data: &Path) -> Map<String, Value> {
    let mut obj = std::fs::read_to_string(file(data)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_object().cloned()).unwrap_or_default();
    if clean_buckets(&mut obj) { let _ = save(data, &mut obj); }
    obj
}

pub fn save(data: &Path, obj: &mut Map<String, Value>) -> anyhow::Result<()> {
    clean_buckets(obj);
    std::fs::create_dir_all(data.join("textures"))?;
    std::fs::write(file(data), serde_json::to_string(obj)?)?;
    Ok(())
}

pub fn tombstones(lib: &Map<String, Value>, uuid: &str) -> Map<String, Value> {
    lib.get(DELETED_KEY).and_then(|d| d.get(uuid)).and_then(|m| m.as_object()).cloned().unwrap_or_default()
}
pub fn set_tombstones(lib: &mut Map<String, Value>, uuid: &str, marks: Map<String, Value>) {
    let cutoff = now() - TOMBSTONE_TTL;
    let kept: Map<String, Value> = marks.into_iter().filter(|(_, at)| at.as_f64().unwrap_or(0.0) > cutoff as f64).collect();
    let d = lib.entry(DELETED_KEY).or_insert(json!({}));
    if !d.is_object() { *d = json!({}); }
    d[uuid] = Value::Object(kept);
}

fn sid(v: &Value) -> String { crate::ipc::s(v) }

/// Every account's skins as one list, a skin saved by two accounts once, in
/// the stored pooled order (new ones first).
pub fn pooled(lib: &Map<String, Value>) -> Vec<Value> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    // Only accounts' buckets: the pooled order is a list too, of ids.
    for arr in lib.iter().filter(|(k, _)| k.as_str() != POOL_ORDER_KEY).filter_map(|(_, v)| v.as_array()) {
        for s in arr {
            let key = s["pixelHash"].as_str().map(String::from).unwrap_or_else(|| format!("id:{}", sid(&s["id"])));
            if seen.insert(key) { out.push(s.clone()); }
        }
    }
    let added = |s: &Value| s["addedAt"].as_f64().unwrap_or(0.0);
    match lib.get(POOL_ORDER_KEY).and_then(|o| o.as_array()).filter(|o| !o.is_empty()) {
        Some(order) => {
            let rank: std::collections::HashMap<String, i64> = order.iter().enumerate().map(|(i, id)| (sid(id), i as i64)).collect();
            out.sort_by(|a, b| {
                let (ra, rb) = (rank.get(&sid(&a["id"])).copied().unwrap_or(-1), rank.get(&sid(&b["id"])).copied().unwrap_or(-1));
                ra.cmp(&rb).then(added(b).partial_cmp(&added(a)).unwrap_or(std::cmp::Ordering::Equal))
            });
        }
        None => out.sort_by(|a, b| added(b).partial_cmp(&added(a)).unwrap_or(std::cmp::Ordering::Equal)),
    }
    out
}

/// What a page is shown: the pool, or this account's own skins.
pub fn view(lib: &Map<String, Value>, uuid: &str, pooling: bool) -> Value {
    let list = if pooling { pooled(lib) } else { lib.get(uuid).and_then(|v| v.as_array()).cloned().unwrap_or_default() };
    json!(list.iter().filter(|s| is_skin_record(s)).enumerate().map(|(i, s)| tidy(s, i)).collect::<Vec<_>>())
}

/// Where a skin is filed: (bucket uuid, index). With pooling it may be in
/// another account's bucket.
pub fn find(lib: &Map<String, Value>, uuid: &str, id: &Value, pooling: bool) -> Option<(String, usize)> {
    let want = sid(id);
    let in_bucket = |u: &str| -> Option<(String, usize)> {
        if u == POOL_ORDER_KEY { return None; }
        lib.get(u)?.as_array()?.iter().position(|s| sid(&s["id"]) == want).map(|i| (u.to_string(), i))
    };
    if let Some(h) = in_bucket(uuid) { return Some(h); }
    if !pooling { return None; }
    lib.keys().find_map(|u| in_bucket(u))
}

pub fn get_mut<'a>(lib: &'a mut Map<String, Value>, at: &(String, usize)) -> &'a mut Value { &mut lib.get_mut(&at.0).unwrap()[at.1] }

/// SHA-1 of the decoded RGBA pixels, so the same picture encoded twice is
/// one skin; of the text when it does not decode.
pub fn pixel_hash(b: &str) -> String {
    let raw = payload(b);
    match b64().decode(raw.trim()).ok().and_then(|png| crate::skin_pixels::decode(&png)) {
        Some((rgba, _, _)) => hex::encode(Sha1::digest(&rgba)),
        None => hex::encode(Sha1::digest(raw.as_bytes())),
    }
}

/// A skin moved to the other arm model, as base64 PNG; None for a 64x32 skin
/// or one that does not decode.
pub fn convert_base64(b: &str, to: &str) -> Option<String> {
    let png = b64().decode(payload(b).trim()).ok()?;
    let (rgba, w, h) = crate::skin_pixels::decode(&png)?;
    let out = crate::skin_pixels::convert(&rgba, w, h, to)?;
    Some(b64().encode(crate::skin_pixels::encode(out, w, h)?))
}

/// The picture changed, so it is no longer what was uploaded to Mojang, and
/// the old picture must not come back from a sync as a skin of its own.
pub fn forget_mojang_upload(lib: &mut Map<String, Value>, uuid: &str, at: &(String, usize), was: Option<String>) {
    let s = get_mut(lib, at);
    if let Some(o) = s.as_object_mut() { o.remove("mojangUrl"); o.remove("mojangAt"); }
    let now_hash = s["pixelHash"].as_str().map(String::from);
    if let Some(w) = was.filter(|w| Some(w) != now_hash.as_ref()) {
        let mut m = tombstones(lib, uuid);
        m.insert(w, json!(now()));
        set_tombstones(lib, uuid, m);
    }
}

// ── Grouping variations together ──

fn pixels64(b: &str) -> Option<Vec<u8>> {
    let png = b64().decode(payload(b).trim()).ok()?;
    let (rgba, w, h) = crate::skin_pixels::decode(&png)?;
    if w != 64 { return None; }
    let mut px = rgba;
    if h < 64 { px.resize(64 * 64 * 4, 0); }
    (px.len() == 64 * 64 * 4).then_some(px)
}

fn agreement(a: &[u8], b: &[u8], step: usize) -> f64 {
    let (mut same, mut counted) = (0, 0);
    let mut i = 0;
    while i < 64 * 64 {
        let o = i * 4;
        counted += 1;
        let (aa, ba) = (a[o + 3], b[o + 3]);
        if aa < 8 && ba < 8 { same += 1; } else if aa >= 8 && ba >= 8 && a[o..o + 3] == b[o..o + 3] { same += 1; }
        i += step;
    }
    if counted > 0 { same as f64 / counted as f64 } else { 0.0 }
}

/// The list in its own order, with each skin's variations (82% of pixels
/// the same) pulled up behind the first of them. `[{ id, rank, group }]`.
pub fn similarity_order(list: &[Value]) -> Value {
    if list.len() < 3 { return json!(list.iter().enumerate().map(|(i, s)| json!({ "id": s["id"], "rank": i, "group": i })).collect::<Vec<_>>()); }
    let px: Vec<Option<Vec<u8>>> = list.iter().map(|s| s["base64"].as_str().and_then(pixels64)).collect();
    let mut parent: Vec<usize> = (0..list.len()).collect();
    fn find(p: &mut [usize], mut i: usize) -> usize { while p[i] != i { p[i] = p[p[i]]; i = p[i]; } i }
    for i in 0..list.len() {
        let Some(a) = &px[i] else { continue };
        for j in i + 1..list.len() {
            let Some(b) = &px[j] else { continue };
            let (ri, rj) = (find(&mut parent, i), find(&mut parent, j));
            if ri == rj { continue; }
            if agreement(a, b, 16) < 0.82 - 0.15 { continue; }
            if agreement(a, b, 1) >= 0.82 { parent[ri.max(rj)] = ri.min(rj); }
        }
    }
    let mut groups: Vec<(usize, Vec<usize>)> = vec![];
    for i in 0..list.len() {
        let r = find(&mut parent, i);
        match groups.iter_mut().find(|g| g.0 == r) { Some(g) => g.1.push(i), None => groups.push((r, vec![i])) }
    }
    let mut out = vec![];
    for (g, (_, members)) in groups.iter().enumerate() {
        for &i in members { out.push(json!({ "id": list[i]["id"], "rank": out.len(), "group": g })); }
    }
    json!(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tidies_and_filters() {
        let png = "iVBORw0KGgo".to_string() + &"A".repeat(80);
        assert!(is_skin_png(&format!("data:image/png;base64,{png}")));
        assert!(!is_skin_png("data:image/png;base64,undefined"));
        let t = tidy(&json!({ "base64": png, "name": "undefined", "pixelHash": "ab", "addedAt": 5 }), 0);
        assert_eq!(t["id"], "old-ab-5");
        assert_eq!(t["name"], "Skin");
    }

    #[test]
    fn pooled_order() {
        let png = "iVBORw0KGgo".to_string() + &"A".repeat(80);
        let mut lib = Map::new();
        lib.insert("a".into(), json!([{ "id": 1, "pixelHash": "x", "base64": png, "name": "one", "addedAt": 1 }]));
        lib.insert("b".into(), json!([{ "id": 2, "pixelHash": "x", "base64": png, "name": "dup", "addedAt": 3 },
            { "id": 3, "pixelHash": "y", "base64": png, "name": "three", "addedAt": 2 }]));
        let ids: Vec<i64> = pooled(&lib).iter().map(|s| s["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, vec![3, 1]);
        lib.insert(POOL_ORDER_KEY.into(), json!(["1", "3"]));
        let ids: Vec<i64> = pooled(&lib).iter().map(|s| s["id"].as_i64().unwrap()).collect();
        assert_eq!(ids, vec![1, 3]);
        assert_eq!(find(&lib, "a", &json!("3"), true), Some(("b".into(), 1)));
        assert_eq!(find(&lib, "a", &json!("3"), false), None);
    }
}
