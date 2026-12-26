//! A server's resource packs: the order they are merged in, which are
//! switched off, and whether players must take them
//! (meta/servers/<name>/resourcepack-config.json).

use crate::paths::Paths;
use serde_json::{json, Value};
use std::path::PathBuf;

pub fn cfg_path(p: &Paths, name: &str) -> PathBuf {
    let f = p.data.join("meta").join("servers").join(name).join("resourcepack-config.json");
    let old = p.data.join("servers").join(name).join("resourcepack-config.json");
    if old.exists() {
        if !f.exists() { let _ = std::fs::create_dir_all(f.parent().unwrap()); let _ = std::fs::rename(&old, &f); } else { let _ = std::fs::remove_file(&old); }
    }
    f
}

pub fn load(p: &Paths, name: &str) -> Value {
    let c: Value = std::fs::read_to_string(cfg_path(p, name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(json!({}));
    json!({ "order": c["order"].as_array().cloned().unwrap_or_default(), "required": c["required"].as_bool().unwrap_or(false), "disabled": c["disabled"].as_array().cloned().unwrap_or_default() })
}

pub fn save(p: &Paths, name: &str, cfg: &Value) {
    let f = cfg_path(p, name);
    let _ = std::fs::create_dir_all(f.parent().unwrap());
    let _ = std::fs::write(f, serde_json::to_string(cfg).unwrap_or_default());
}

pub fn add_to_order(p: &Paths, name: &str, files: &[String]) {
    let mut c = load(p, name);
    for f in files { if !c["order"].as_array().unwrap().iter().any(|x| x == f.as_str()) { c["order"].as_array_mut().unwrap().push(json!(f)); } }
    save(p, name, &c);
}
