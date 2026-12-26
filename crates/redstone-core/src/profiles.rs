//! Instances ("profiles"), kept in profiles.json as a JSON array exactly as
//! the Electron launcher kept them. Fields this backend does not know about
//! are carried through untouched, so nothing set by the other app is lost.

use crate::paths::{safe_folder_name, Paths};
use anyhow::{bail, Result};
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::time::{SystemTime, UNIX_EPOCH};

static LOCK: Mutex<()> = Mutex::new(());

pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub fn load(paths: &Paths) -> Vec<Value> {
    std::fs::read_to_string(paths.profiles()).ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn save(paths: &Paths, list: &[Value]) -> Result<()> {
    let tmp = paths.profiles().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(list)?)?;
    std::fs::rename(&tmp, paths.profiles())?;
    Ok(())
}

pub fn id_of(p: &Value) -> String {
    match p.get("id") { Some(Value::String(s)) => s.clone(), Some(v) => v.to_string(), None => String::new() }
}

pub fn get(paths: &Paths, id: &str) -> Option<Value> {
    load(paths).into_iter().find(|p| id_of(p) == id)
}

/// Where an instance's files are: its own folder, or a dev instance's project
/// run folder.
pub fn root_of(paths: &Paths, p: &Value) -> std::path::PathBuf {
    let dir = p.pointer("/project/dir").and_then(|v| v.as_str());
    paths.instance_root(&id_of(p), dir)
}

/// A folder name nobody has: not a folder already there, and not an id
/// another instance has (a dev instance has no folder of ours).
pub fn unique_id(paths: &Paths, name: &str) -> String {
    let _ = std::fs::create_dir_all(paths.clients());
    let mut taken: Vec<String> = std::fs::read_dir(paths.clients()).map(|r| r.flatten()
        .filter(|e| e.path().is_dir()).filter_map(|e| e.file_name().to_str().map(String::from)).collect()).unwrap_or_default();
    taken.extend(load(paths).iter().map(id_of));
    let safe = safe_folder_name(name);
    let mut out = safe.clone();
    let mut n = 1;
    while taken.contains(&out) { out = format!("{safe}-{n}"); n += 1; }
    out
}

/// `create-profile`: the same fields, filled in the same way.
pub fn create(paths: &Paths, input: &Value) -> Result<Value> {
    let _g = LOCK.lock();
    let name = input.get("name").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if name.is_empty() { bail!("An instance needs a name"); }
    let s = |k: &str, d: &str| input.get(k).and_then(|v| v.as_str()).filter(|x| !x.is_empty()).unwrap_or(d).to_string();
    let mut p = json!({
        "id": unique_id(paths, &name),
        "name": name,
        "version": s("version", "1.20.1"),
        "loader": s("loader", "vanilla"),
        "loaderVersion": s("loaderVersion", ""),
        "icon": input.get("icon").cloned().filter(|v| !v.is_null() && v != "").unwrap_or(Value::Null),
        "alwaysUpdate": input.get("alwaysUpdate").and_then(|v| v.as_bool()).unwrap_or(false),
        "autoUpdateVersion": input.get("autoUpdateVersion").or(input.get("alwaysUpdate")).and_then(|v| v.as_bool()).unwrap_or(false),
        "launchArgs": s("launchArgs", ""),
        "ramMin": input.get("ramMin").cloned().filter(|v| !v.is_null()).unwrap_or(Value::Null),
        "ramMax": input.get("ramMax").cloned().filter(|v| !v.is_null()).unwrap_or(Value::Null),
        "created": now_ms(),
        "lastUsed": now_ms(),
    });
    for k in ["pluginSettings", "fromProject", "keepProjectUpdated"] {
        if let Some(v) = input.get(k) { if !v.is_null() { p[k] = v.clone(); } }
    }
    if let Some(proj) = input.get("project").filter(|v| v.get("root").and_then(|r| r.as_str()).is_some()) {
        let root = proj["root"].as_str().unwrap().to_string();
        let dir = proj.get("dir").and_then(|v| v.as_str()).map(String::from)
            .unwrap_or_else(|| std::path::Path::new(&root).join("run").to_string_lossy().into_owned());
        let _ = std::fs::create_dir_all(&dir);
        p["project"] = json!({ "root": root, "dir": dir,
            "task": proj.get("task").and_then(|v| v.as_str()).unwrap_or("runClient"),
            "modId": proj.get("modId").cloned().unwrap_or(Value::Null) });
    } else {
        let _ = std::fs::create_dir_all(paths.clients().join(id_of(&p)));
    }
    let mut list = load(paths);
    list.push(p.clone());
    save(paths, &list)?;
    Ok(p)
}

/// `edit-profile`: the fields sent are laid over the instance as it is on
/// disk now; everything else is kept.
pub fn edit(paths: &Paths, updated: &Value) -> Result<Value> {
    let _g = LOCK.lock();
    let id = id_of(updated);
    let mut list = load(paths);
    let Some(p) = list.iter_mut().find(|p| id_of(p) == id) else { bail!("No instance {id}") };
    let before = p.clone();
    if let (Some(dst), Some(src)) = (p.as_object_mut(), updated.as_object()) {
        for (k, v) in src { if k != "id" { dst.insert(k.clone(), v.clone()); } }
    }
    // A name left as it was follows a version or loader change.
    if p["name"] == before["name"] { p["name"] = json!(crate::migrate::renamed_for_change(&before, p)); }
    let out = p.clone();
    save(paths, &list)?;
    Ok(out)
}

/// Mark an instance as just played, which the "last used" sort goes by.
pub fn touch(paths: &Paths, id: &str) {
    let _g = LOCK.lock();
    let mut list = load(paths);
    if let Some(p) = list.iter_mut().find(|p| id_of(p) == id) { p["lastUsed"] = json!(now_ms()); let _ = save(paths, &list); }
}

/// `delete-profile`: a bare id or `{ id, remove }`. Its own folder goes with
/// it; a dev instance's project is only touched when asked ("run" removes
/// the run folder; the project's sources are never deleted from here).
pub fn delete(paths: &Paths, arg: &Value) -> Result<()> {
    let _g = LOCK.lock();
    let id = match arg { Value::Object(o) => o.get("id").map(|v| match v { Value::String(s) => s.clone(), v => v.to_string() }).unwrap_or_default(), Value::String(s) => s.clone(), v => v.to_string() };
    let remove = arg.get("remove").and_then(|v| v.as_str()).unwrap_or("instance");
    let mut list = load(paths);
    let Some(i) = list.iter().position(|p| id_of(p) == id) else { bail!("Profile with id {id} not found") };
    let p = list.remove(i);
    save(paths, &list)?;
    // What the launcher kept about it: its content indexes and dev mods.
    let _ = std::fs::remove_dir_all(paths.data.join("meta").join("client").join(&id));
    if let Ok(t) = std::fs::read_to_string(paths.data.join("devmods.json")) {
        if let Ok(mut v) = serde_json::from_str::<Value>(&t) {
            if let Some(o) = v.as_object_mut() { if o.remove(&format!("instance:{id}")).is_some() { let _ = std::fs::write(paths.data.join("devmods.json"), serde_json::to_string_pretty(&v).unwrap_or_default()); } }
        }
    }
    match p.pointer("/project/dir").and_then(|v| v.as_str()) {
        Some(dir) => { if remove == "run" { let _ = std::fs::remove_dir_all(dir); } }
        None => { let _ = std::fs::remove_dir_all(paths.clients().join(&id)); }
    }
    Ok(())
}

/// The short form `get-profiles-list` gives.
pub fn short_list(paths: &Paths) -> Vec<Value> {
    load(paths).iter().map(|p| {
        let mut m = Map::new();
        for k in ["id", "name", "version", "loader"] { m.insert(k.into(), p.get(k).cloned().unwrap_or(Value::Null)); }
        Value::Object(m)
    }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn create_edit_delete() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path());
        // An Electron-made instance with a field this backend has never heard of.
        save(&paths, &[json!({ "id": "Old", "name": "Old", "version": "1.20.1", "groups": ["x"] })]).unwrap();
        let a = create(&paths, &json!({ "name": "Old", "version": "1.21.4", "loader": "fabric" })).unwrap();
        assert_eq!(a["id"], "Old-1");
        assert!(paths.clients().join("Old-1").is_dir());
        edit(&paths, &json!({ "id": "Old", "name": "Renamed" })).unwrap();
        let old = get(&paths, "Old").unwrap();
        assert_eq!((old["name"].as_str(), old["groups"][0].as_str()), (Some("Renamed"), Some("x")));
        delete(&paths, &json!("Old-1")).unwrap();
        assert!(get(&paths, "Old-1").is_none() && !paths.clients().join("Old-1").exists());
    }
}

// ── The order instances are listed in ──
//
// Kept where the Electron app kept it: electron-store's
// `instance-sorting.json` ({ sortMode, customOrder }).

fn sort_file(paths: &Paths) -> std::path::PathBuf { paths.data.join("instance-sorting.json") }

pub fn sort_settings(paths: &Paths) -> (String, Vec<String>) {
    let v: Value = std::fs::read_to_string(sort_file(paths)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    let mode = v["sortMode"].as_str().unwrap_or("created-desc").to_string();
    let order = v["customOrder"].as_array().map(|a| a.iter().map(|x| match x { Value::String(s) => s.clone(), x => x.to_string() }).collect()).unwrap_or_default();
    (mode, order)
}

pub fn set_sort(paths: &Paths, mode: &str, order: Option<&Value>) {
    let mut v: Value = std::fs::read_to_string(sort_file(paths)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    v["sortMode"] = json!(mode);
    if mode == "custom" { if let Some(o) = order.filter(|o| o.is_array()) { v["customOrder"] = o.clone(); } }
    let _ = std::fs::write(sort_file(paths), serde_json::to_string_pretty(&v).unwrap_or_default());
}

static VERSION_ORDER: once_cell::sync::OnceCell<Vec<String>> = once_cell::sync::OnceCell::new();

/// Mojang's version list, newest first, for sorting by version.
async fn version_order() -> Vec<String> {
    if let Some(v) = VERSION_ORDER.get() { return v.clone(); }
    match crate::versions::manifest().await {
        Ok(m) => {
            let ids: Vec<String> = m["versions"].as_array().into_iter().flatten().filter_map(|v| v["id"].as_str().map(String::from)).collect();
            let _ = VERSION_ORDER.set(ids.clone());
            ids
        }
        Err(_) => vec![],
    }
}

fn lc(v: &Value) -> String { v.as_str().unwrap_or("").to_lowercase() }

/// The instances in the chosen order, as `get-profiles` gives them.
pub async fn sorted(paths: &Paths) -> Vec<Value> {
    let (mode, order) = sort_settings(paths);
    sort_by(load(paths), &mode, &order).await
}

pub async fn sort_by(mut list: Vec<Value>, mode: &str, order: &[String]) -> Vec<Value> {
    let num = |v: &Value| v.as_f64().unwrap_or(0.0);
    match mode {
        "name-asc" => list.sort_by(|a, b| lc(&a["name"]).cmp(&lc(&b["name"]))),
        "name-desc" => list.sort_by(|a, b| lc(&b["name"]).cmp(&lc(&a["name"]))),
        "created-asc" => list.sort_by(|a, b| num(&a["created"]).total_cmp(&num(&b["created"]))),
        "created-desc" => list.sort_by(|a, b| num(&b["created"]).total_cmp(&num(&a["created"]))),
        "lastused-asc" => list.sort_by(|a, b| num(&a["lastUsed"]).total_cmp(&num(&b["lastUsed"]))),
        "lastused-desc" => list.sort_by(|a, b| num(&b["lastUsed"]).total_cmp(&num(&a["lastUsed"]))),
        "loader-asc" => list.sort_by(|a, b| lc(&a["loader"]).cmp(&lc(&b["loader"]))),
        "loader-desc" => list.sort_by(|a, b| lc(&b["loader"]).cmp(&lc(&a["loader"]))),
        "version-asc" | "version-desc" => {
            let ids = version_order().await;
            let idx = |v: &Value| ids.iter().position(|x| Some(x.as_str()) == v.as_str());
            // The manifest is newest first: "asc" is its order, unknown last.
            if mode == "version-asc" { list.sort_by_key(|p| idx(&p["version"]).unwrap_or(usize::MAX)); }
            else { list.sort_by_key(|p| std::cmp::Reverse(idx(&p["version"]).map(|i| i as i64).unwrap_or(-1))); }
        }
        "custom" if !order.is_empty() => list.sort_by_key(|p| order.iter().position(|o| *o == id_of(p)).unwrap_or(usize::MAX)),
        _ => {}
    }
    list
}
