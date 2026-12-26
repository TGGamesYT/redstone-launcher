//! An easter egg: Wildfire's Female Gender Mod on the launcher's own player
//! renders. When an instance with the mod in it is running, or ran in the
//! last ten minutes, the renders wear what the mod is set to there
//! (frontend/gender-render.js draws it). The genderModRender setting can keep
//! it on for good ("always", from the last settings seen) or off ("never").
//!
//! The mod's settings are one file per player, config/FemaleGenderMod/<uuid>.json
//! (or config/WildfireGender), in a nested or an older flat shape; both are
//! read with the mod's own defaults and limits. Ported from backend/gender-mod.js.

use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const MOD_IDS: [&str; 2] = ["wildfire_gender", "female_gender_mod"];
const CONFIG_DIRS: [&str; 2] = ["FemaleGenderMod", "WildfireGender"];
const WINDOW_MS: f64 = 10.0 * 60.0 * 1000.0;
const DIRECTIONS: [&str; 5] = ["east", "west", "down", "up", "north"];

fn num(v: &Value) -> Option<f64> {
    match v { Value::Number(n) => n.as_f64(), Value::String(s) if !s.trim().is_empty() => s.trim().parse().ok(), Value::Bool(b) => Some(*b as u8 as f64), Value::Null => Some(0.0), _ => None }
        .filter(|x| x.is_finite())
}
/// Number(v) clamped, or the default when it is not a number.
fn clamp(v: Option<&Value>, lo: f64, hi: f64, d: f64) -> f64 {
    match v { None => d, Some(v) => num(v).map(|n| n.max(lo).min(hi)).unwrap_or(d) }
}
fn boolean(v: Option<&Value>, d: bool) -> bool { v.and_then(|v| v.as_bool()).unwrap_or(d) }

fn default_uvs() -> Value {
    json!({
        "skin": {
            "left": { "east": [24, 21, 27, 26], "west": [16, 21, 20, 26], "down": [20, 17, 24, 21], "up": [20, 25, 24, 27], "north": [20, 21, 24, 26] },
            "right": { "east": [28, 21, 32, 26], "west": [21, 21, 24, 26], "down": [24, 17, 28, 21], "up": [24, 25, 28, 27], "north": [24, 21, 28, 26] },
        },
        "overlay": {
            "left": { "east": [0, 0, 0, 0], "west": [17, 37, 20, 42], "down": [20, 34, 24, 37], "up": [20, 41, 24, 44], "north": [20, 37, 24, 42] },
            "right": { "east": [28, 37, 31, 42], "west": [0, 0, 0, 0], "down": [24, 34, 28, 37], "up": [24, 41, 28, 44], "north": [24, 37, 28, 42] },
        },
    })
}

fn read_gender(v: &Value) -> &'static str {
    const G: [&str; 3] = ["female", "male", "other"];
    if let Some(n) = v.as_f64() { return G[(((n as i64) % 3 + 3) % 3) as usize]; }
    let s = v.as_str().unwrap_or("").to_lowercase();
    G.iter().copied().find(|g| *g == s).unwrap_or("male")
}

fn read_quad(q: &Value) -> Option<Value> {
    if let Some(a) = q.as_array() {
        if a.len() == 4 { let n: Vec<f64> = a.iter().filter_map(num).collect(); if n.len() == 4 { return Some(json!(n)); } }
    }
    if q.is_object() {
        let n: Vec<f64> = ["x1", "y1", "x2", "y2"].iter().filter_map(|k| num(&q[*k]).filter(|_| !q[*k].is_null())).collect();
        if n.len() == 4 { return Some(json!(n)); }
    }
    None
}

fn read_layout(saved: &Value, dflt: &Value) -> Value {
    if !saved.is_object() { return dflt.clone(); }
    let mut out = Map::new();
    for d in DIRECTIONS { out.insert(d.into(), read_quad(&saved[d]).unwrap_or(Value::Null)); }
    Value::Object(out)
}

/// A settings file, in whichever shape, as one object with the mod's defaults.
pub fn read_config(j: &Value) -> Value {
    let nested = j.get("breasts").filter(|b| b.is_object());
    let phys = nested.and_then(|n| n.get("physics")).filter(|p| p.is_object());
    let off = nested.and_then(|n| n["offset"].as_array());
    let pick = |n: &str, flat: &str| -> Option<&Value> { match nested { Some(x) => x.get(n), None => j.get(flat) } };
    let ppick = |n: &str, flat: &str| -> Option<&Value> { match phys { Some(x) => x.get(n), None => j.get(flat) } };
    let offv = |i: usize, flat: &str| -> Option<&Value> { match off { Some(a) => a.get(i), None => j.get(flat) } };
    let dflt = default_uvs();
    let uvs_n = j.get("uvs").filter(|u| u.is_object());
    let layout = |layer: &str, side: &str, legacy: &str| -> Value {
        let saved = match uvs_n { Some(u) => u.get(layer).and_then(|l| l.get(side)).cloned().unwrap_or(Value::Null), None => j.get(legacy).cloned().unwrap_or(Value::Null) };
        read_layout(&saved, &dflt[layer][side])
    };
    let gender = read_gender(j.get("gender").unwrap_or(&Value::Null));
    json!({
        "gender": gender,
        "shows": gender != "male",
        "breasts": {
            "x": clamp(offv(0, "breasts_xOffset"), -1.0, 1.0, 0.0),
            "y": clamp(offv(1, "breasts_yOffset"), -1.0, 1.0, 0.0),
            "z": clamp(offv(2, "breasts_zOffset"), -1.0, 0.0, 0.0),
            "size": clamp(pick("size", "bust_size"), 0.0, 0.8, 0.6),
            "cleavage": clamp(pick("cleavage", "breasts_cleavage"), 0.0, 0.1, 0.0),
            "physics": {
                "enabled": boolean(ppick("enabled", "breast_physics"), true),
                "uniboob": boolean(ppick("uniboob", "breasts_uniboob"), true),
                "bounce": clamp(ppick("bounce_multiplier", "bounce_multiplier"), 0.0, 0.5, 0.333),
                "floppiness": clamp(ppick("floppiness", "floppy_multiplier"), 0.25, 1.0, 0.75),
            },
        },
        "uvs": {
            "skin": { "left": layout("skin", "left", "leftBreastUVLayout"), "right": layout("skin", "right", "rightBreastUVLayout") },
            "overlay": { "left": layout("overlay", "left", "leftBreastOverlayUVLayout"), "right": layout("overlay", "right", "rightBreastOverlayUVLayout") },
        },
        "showInArmor": boolean(j.get("show_in_armor"), true),
    })
}

fn mtime_ms(p: &Path) -> Option<f64> {
    std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs_f64() * 1000.0)
}

/// Every player's settings in an instance: uuid (no dashes) -> (config, at).
pub fn instance_configs(dir: &Path) -> HashMap<String, (Value, f64)> {
    let re = regex::Regex::new(r"(?i)^([0-9a-f-]{32,36})\.json$").unwrap();
    let mut out: HashMap<String, (Value, f64)> = HashMap::new();
    for sub in CONFIG_DIRS {
        for e in std::fs::read_dir(dir.join("config").join(sub)).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let Some(c) = re.captures(&n) else { continue };
            let Some(at) = mtime_ms(&e.path()) else { continue };
            let Some(raw) = std::fs::read_to_string(e.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
            let id = c[1].replace('-', "").to_lowercase();
            if out.get(&id).map(|x| x.1 >= at).unwrap_or(false) { continue; }
            out.insert(id, (read_config(&raw), at));
        }
    }
    out
}

pub fn looks_like_mod_jar(name: &str) -> bool {
    name.to_lowercase().ends_with(".jar") && regex::Regex::new(r"(?i)(female[\s._-]*gender|wildfire[\s._-]*gender|wildfire_gender)").unwrap().is_match(name)
}

pub struct Gender {
    data: PathBuf,
    jars: parking_lot::Mutex<HashMap<PathBuf, (String, bool)>>,
    live: parking_lot::Mutex<HashMap<String, (Value, f64)>>,
    sig: parking_lot::Mutex<Option<String>>,
}

fn read(f: &Path) -> Value { std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).filter(|v: &Value| v.is_object()).unwrap_or(json!({})) }

impl Gender {
    pub fn new(data: &Path) -> Self { Gender { data: data.to_path_buf(), jars: Default::default(), live: Default::default(), sig: Default::default() } }
    fn seen_file(&self) -> PathBuf { self.data.join("gender-seen.json") }
    fn saved_file(&self) -> PathBuf { self.data.join("gender-configs.json") }

    fn has_mod(&self, root: &Path) -> bool {
        for e in std::fs::read_dir(root.join("mods")).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.to_lowercase().ends_with(".jar") { continue; }
            if looks_like_mod_jar(&n) { return true; }
            let p = e.path();
            let Ok(md) = std::fs::metadata(&p) else { continue };
            let sig = format!("{}:{:?}", md.len(), md.modified().ok());
            if let Some((s, is)) = self.jars.lock().get(&p) { if *s == sig { if *is { return true; } continue; } }
            let is = crate::content::jar_meta(&p)["id"].as_str().map(|id| MOD_IDS.contains(&id)).unwrap_or(false);
            self.jars.lock().insert(p, (sig, is));
            if is { return true; }
        }
        false
    }

    /// Looks at what is running; true when what the renders should show changed.
    pub fn tick(&self, running: &[String], roots: impl Fn(&str) -> Option<PathBuf>, mode: &str) -> bool {
        let now = crate::profiles::now_ms() as f64;
        let mut seen = read(&self.seen_file());
        let mut changed = false;
        for id in running { seen[id.as_str()] = json!(now); changed = true; }
        let old: Vec<String> = seen.as_object().unwrap().iter().filter(|(_, at)| now - at.as_f64().unwrap_or(0.0) > WINDOW_MS).map(|(k, _)| k.clone()).collect();
        for k in old { seen.as_object_mut().unwrap().remove(&k); changed = true; }
        if changed { let _ = std::fs::write(self.seen_file(), seen.to_string()); }
        let mut live: HashMap<String, (Value, f64)> = HashMap::new();
        for id in seen.as_object().unwrap().keys() {
            let Some(root) = roots(id) else { continue };
            if !self.has_mod(&root) { continue; }
            for (uuid, (c, at)) in instance_configs(&root) {
                if live.get(&uuid).map(|x| x.1 < at).unwrap_or(true) { live.insert(uuid, (c, at)); }
            }
        }
        if !live.is_empty() {
            let mut saved = read(&self.saved_file());
            let mut ch = false;
            for (u, (c, at)) in &live {
                if saved[u.as_str()]["at"].as_f64() != Some(*at) { saved[u.as_str()] = json!({ "config": c, "at": at }); ch = true; }
            }
            if ch { let _ = std::fs::write(self.saved_file(), saved.to_string()); }
        }
        let mut keys: Vec<_> = live.iter().map(|(k, v)| format!("{k}:{}", v.1)).collect();
        keys.sort();
        let sig = format!("{mode}|{}", keys.join(","));
        *self.live.lock() = live;
        let mut old = self.sig.lock();
        let first = old.is_none();
        let differs = old.as_deref() != Some(&sig);
        *old = Some(sig);
        differs && !first
    }

    /// Forget the last state, so the next tick says what it sees.
    pub fn reset(&self) { *self.sig.lock() = Some(String::new()); }

    pub fn status(&self, mode: &str) -> Value {
        json!({ "mode": mode, "available": !self.live.lock().is_empty(), "saved": read(&self.saved_file()).as_object().map(|m| !m.is_empty()).unwrap_or(false) })
    }

    /// The config to draw for any of these uuids, or None.
    pub fn config_for(&self, ids: &[String], mode: &str) -> Option<Value> {
        if mode == "never" { return None; }
        let live = self.live.lock();
        if let Some(c) = ids.iter().find_map(|i| live.get(i)) { return Some(c.0.clone()); }
        if mode == "always" {
            let saved = read(&self.saved_file());
            return ids.iter().find_map(|i| saved.get(i.as_str()).map(|e| e["config"].clone()));
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_both_shapes() {
        let flat = super::read_config(&serde_json::json!({ "gender": 0, "bust_size": 2, "breasts_xOffset": "0.5" }));
        assert_eq!(flat["gender"], "female");
        assert_eq!(flat["breasts"]["size"], 0.8);
        assert_eq!(flat["breasts"]["x"], 0.5);
        assert_eq!(flat["uvs"]["skin"]["left"]["east"], serde_json::json!([24, 21, 27, 26]));
        let nested = super::read_config(&serde_json::json!({ "gender": "OTHER", "breasts": { "offset": [0, 0, -0.5], "physics": { "enabled": false } },
            "uvs": { "skin": { "left": { "east": { "x1": 1, "y1": 2, "x2": 3, "y2": 4 } } } } }));
        assert_eq!(nested["shows"], true);
        assert_eq!(nested["breasts"]["z"], -0.5);
        assert_eq!(nested["breasts"]["physics"]["enabled"], false);
        assert_eq!(nested["uvs"]["skin"]["left"]["east"], serde_json::json!([1.0, 2.0, 3.0, 4.0]));
        assert_eq!(nested["uvs"]["skin"]["left"]["west"], serde_json::Value::Null);
        assert!(super::looks_like_mod_jar("FemaleGenderMod-4.2.jar"));
    }
}
