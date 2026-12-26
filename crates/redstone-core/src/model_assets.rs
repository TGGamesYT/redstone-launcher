//! Block and item models read out of whatever an instance actually has (its
//! resource packs, its mods, the client jar) and flattened into something a
//! renderer can draw without knowing Minecraft's model format: sources, a
//! stack of them where the first that has a file wins, parent chains, item
//! definitions, block states and which one to draw, the textures the game
//! builds from palettes rather than ships, and an index of everything a stack
//! holds. backend/model-assets.js, in Rust; nothing here renders.

use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

/// A value as JavaScript's String() writes it (numbers without a needless ".0").
pub fn st(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() { Some(f) if f == f.trunc() && f.abs() < 1e21 => format!("{}", f as i64), Some(f) => format!("{f}"), None => n.to_string() },
        o => o.to_string(),
    }
}
pub fn truthy(v: &Value) -> bool {
    match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(true), Value::String(s) => !s.is_empty(), _ => true }
}

type Zip = zip::ZipArchive<std::fs::File>;
enum Kind { Zip(Arc<std::sync::Mutex<Zip>>, Arc<Vec<String>>), Dir(PathBuf), Remote(Arc<crate::remote_zip::RemoteZip>, Arc<Vec<String>>) }

/// Where files come from. `label` says which (a version, a mod's file name),
/// `kind` what sort ("jar", "mod", "pack", "project").
pub struct Source { pub label: String, pub kind: String, inner: Kind, legacy: bool, names: OnceLock<Arc<Vec<String>>> }

impl Source {
    fn make(label: &str, kind: &str, inner: Kind) -> Arc<Source> {
        Arc::new(Source { label: label.into(), kind: kind.into(), inner, legacy: false, names: OnceLock::new() })
    }
    pub fn zip(label: &str, kind: &str, file: &Path) -> Option<Arc<Source>> {
        let z = zip::ZipArchive::new(std::fs::File::open(file).ok()?).ok()?;
        let names: Vec<String> = z.file_names().filter(|n| !n.ends_with('/')).map(|n| n.replace('\\', "/")).collect();
        Some(Self::make(label, kind, Kind::Zip(Arc::new(std::sync::Mutex::new(z)), Arc::new(names))))
    }
    pub fn dir(label: &str, kind: &str, root: &Path) -> Arc<Source> { Self::make(label, kind, Kind::Dir(root.into())) }
    /// A zip read over HTTP with range requests: a client jar is tens of
    /// megabytes and the few files wanted from it come to kilobytes.
    pub async fn remote(label: &str, kind: &str, url: &str) -> Option<Arc<Source>> {
        let z = crate::remote_zip::RemoteZip::open(url).await.ok()?;
        let names: Vec<String> = z.names().filter(|n| !n.ends_with('/')).map(String::from).collect();
        Some(Self::make(label, kind, Kind::Remote(Arc::new(z), Arc::new(names))))
    }
    /// The same files, also answering the pre-1.13 texture folders
    /// (textures/blocks, textures/items), which a pre-1.14 model asks for when
    /// its art is read out of the 1.13 jar.
    pub fn legacy_alias(src: &Arc<Source>) -> Arc<Source> {
        let inner = match &src.inner {
            Kind::Zip(z, n) => Kind::Zip(z.clone(), n.clone()),
            Kind::Dir(p) => Kind::Dir(p.clone()),
            Kind::Remote(z, n) => Kind::Remote(z.clone(), n.clone()),
        };
        Arc::new(Source { label: src.label.clone(), kind: src.kind.clone(), inner, legacy: true, names: OnceLock::new() })
    }

    async fn raw(&self, p: &str) -> Option<Vec<u8>> {
        match &self.inner {
            Kind::Zip(z, _) => {
                let (z, p) = (z.clone(), p.to_string());
                tokio::task::spawn_blocking(move || -> Option<Vec<u8>> {
                    let mut z = z.lock().ok()?;
                    let mut e = z.by_name(&p).ok()?;
                    let mut out = Vec::with_capacity(e.size() as usize);
                    std::io::Read::read_to_end(&mut e, &mut out).ok()?;
                    Some(out)
                }).await.ok().flatten()
            }
            Kind::Dir(root) => tokio::fs::read(crate::paths::inside(root, p)?).await.ok(),
            Kind::Remote(z, _) => z.get(p).await.ok().flatten(),
        }
    }
    /// A file, read on this thread: for the bytecode interpreter, which runs
    /// on a blocking thread from start to finish.
    pub fn get_blocking(&self, p: &str) -> Option<Vec<u8>> {
        match &self.inner {
            Kind::Zip(z, _) => {
                let mut z = z.lock().ok()?;
                let mut e = z.by_name(p).ok()?;
                let mut out = Vec::with_capacity(e.size() as usize);
                std::io::Read::read_to_end(&mut e, &mut out).ok()?;
                Some(out)
            }
            Kind::Dir(root) => std::fs::read(crate::paths::inside(root, p)?).ok(),
            Kind::Remote(z, _) => {
                let h = tokio::runtime::Handle::try_current().ok()?;
                h.block_on(z.get(p)).ok().flatten()
            }
        }
    }
    pub async fn get(&self, p: &str) -> Option<Vec<u8>> {
        if let Some(b) = self.raw(p).await { return Some(b); }
        if !self.legacy { return None; }
        let other = p.replacen("/textures/blocks/", "/textures/block/", 1).replacen("/textures/items/", "/textures/item/", 1);
        if other == p { None } else { self.raw(&other).await }
    }
    pub fn list(&self) -> Arc<Vec<String>> {
        self.names.get_or_init(|| {
            let base: Vec<String> = match &self.inner {
                Kind::Zip(_, n) | Kind::Remote(_, n) => (**n).clone(),
                Kind::Dir(root) => {
                    fn walk(d: &Path, rel: &str, out: &mut Vec<String>) {
                        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
                            let n = e.file_name().to_string_lossy().into_owned();
                            let r = if rel.is_empty() { n } else { format!("{rel}/{n}") };
                            if e.file_type().map(|t| t.is_dir()).unwrap_or(false) { walk(&e.path(), &r, out); } else { out.push(r); }
                        }
                    }
                    let mut v = vec![];
                    walk(root, "", &mut v);
                    v
                }
            };
            if !self.legacy { return Arc::new(base); }
            // Listed under both spellings, so an index finds what either vintage asks for.
            let mut all = base.clone();
            for p in &base {
                let back = p.replacen("/textures/block/", "/textures/blocks/", 1).replacen("/textures/item/", "/textures/items/", 1);
                if back != *p { all.push(back); }
            }
            Arc::new(all)
        }).clone()
    }
}

pub type Hit = (Arc<Vec<u8>>, String);

/// Sources in the game's order (resource packs, mods, the jar); the first
/// that has a file wins.
pub struct Stack { pub sources: Vec<Arc<Source>>, memo: Mutex<HashMap<String, Option<Hit>>>, palettes: Mutex<HashMap<String, Arc<Vec<Rule>>>> }

impl Stack {
    pub fn new(sources: Vec<Arc<Source>>) -> Arc<Stack> { Arc::new(Stack { sources, memo: Default::default(), palettes: Default::default() }) }
    pub async fn get(&self, p: &str) -> Option<Hit> {
        if let Some(v) = self.memo.lock().get(p).cloned() { return v; }
        let mut found = None;
        for s in &self.sources { if let Some(b) = s.get(p).await { found = Some((Arc::new(b), s.label.clone())); break; } }
        let mut m = self.memo.lock();
        if m.len() > 4000 { m.clear(); }
        m.insert(p.into(), found.clone());
        found
    }
    pub async fn json(&self, p: &str) -> Option<Value> { serde_json::from_slice(&self.get(p).await?.0).ok() }
}

// ── Ids ──────────────────────────────────────────────────────────────────────
pub fn split_id(id: &str) -> (String, String) {
    let s = id.strip_prefix('/').unwrap_or(id);
    match s.find(':') { None => ("minecraft".into(), s.into()), Some(i) => (if i == 0 { "minecraft".into() } else { s[..i].into() }, s[i + 1..].into()) }
}
pub fn model_path(id: &str) -> String { let (n, x) = split_id(id); format!("assets/{n}/models/{x}.json") }
pub fn texture_path(id: &str) -> String { let (n, x) = split_id(id); format!("assets/{n}/textures/{x}.png") }
pub fn blockstate_path(id: &str) -> String { let (n, x) = split_id(id); format!("assets/{n}/blockstates/{x}.json") }
pub fn item_def_path(id: &str) -> String { let (n, x) = split_id(id); format!("assets/{n}/items/{x}.json") }

fn ty(node: &Value) -> String { let t = st(&node["type"]); t.strip_prefix("minecraft:").unwrap_or(&t).to_string() }

/// The first concrete model in an item definition's tree, depth first; a
/// `special` model is reported as such with its `base`.
pub fn model_from_item_def(def: &Value) -> Option<Value> {
    fn walk(node: &Value, depth: u32) -> Option<Value> {
        if !node.is_object() || depth > 64 { return None; }
        let t = ty(node);
        if t == "model" && truthy(&node["model"]) { return Some(json!({ "model": node["model"] })); }
        if t == "special" { return Some(json!({ "special": true, "base": if truthy(&node["base"]) { node["base"].clone() } else { Value::Null } })); }
        for k in ["cases", "entries", "models"] {
            for c in node[k].as_array().into_iter().flatten() {
                if let Some(h) = walk(if truthy(&c["model"]) { &c["model"] } else { c }, depth + 1) { return Some(h); }
            }
        }
        for k in ["on_true", "on_false", "fallback", "model"] { if let Some(h) = walk(&node[k], depth + 1) { return Some(h); } }
        None
    }
    walk(&def["model"], 0)
}

/// An item definition's `tints`, one [r,g,b] in 0..1 per layer.
fn def_tints(t: &Value) -> Value {
    let Some(a) = t.as_array().filter(|a| !a.is_empty()) else { return Value::Null };
    let out: Vec<Value> = a.iter().map(|x| match x["default"].as_f64() {
        Some(n) => { let n = n as i64 as i32; json!([((n >> 16) & 255) as f64 / 255.0, ((n >> 8) & 255) as f64 / 255.0, (n & 255) as f64 / 255.0]) }
        None => Value::Null,
    }).collect();
    if out.iter().any(|x| !x.is_null()) { json!(out) } else { Value::Null }
}

/// Every model an item definition can resolve to, named by the branch it was
/// found down; the plainest first.
pub fn models_from_item_def(def: &Value) -> Vec<Value> {
    fn add(model: &Value, trail: &[String], tints: Value, out: &mut Vec<Value>) {
        if !truthy(model) || out.iter().any(|x| x["model"] == *model) { return; }
        out.push(json!({ "model": model, "label": trail.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join(" "), "tints": tints }));
    }
    fn walk(node: &Value, trail: Vec<String>, out: &mut Vec<Value>, depth: u32) {
        if !node.is_object() || depth > 64 { return; }
        let t = ty(node);
        if t == "model" && truthy(&node["model"]) { return add(&node["model"], &trail, def_tints(&node["tints"]), out); }
        if t == "special" && truthy(&node["base"]) { return add(&node["base"], &trail, Value::Null, out); }
        for k in ["cases", "entries", "models"] {
            for c in node[k].as_array().into_iter().flatten() {
                if !c.is_object() { continue; }
                let name = if c.get("when").is_some() {
                    let w = st(if c["when"].is_array() { &c["when"][0] } else { &c["when"] });
                    w.strip_prefix("minecraft:").unwrap_or(&w).to_string()
                } else if c.get("threshold").is_some() { st(&c["threshold"]) } else { String::new() };
                let mut t2 = trail.clone(); t2.push(name);
                walk(if truthy(&c["model"]) { &c["model"] } else { c }, t2, out, depth + 1);
            }
        }
        for (k, l) in [("on_false", ""), ("on_true", "on"), ("fallback", ""), ("model", "")] {
            if truthy(&node[k]) { let mut t2 = trail.clone(); t2.push(l.into()); walk(&node[k], t2, out, depth + 1); }
        }
    }
    let mut out = vec![];
    walk(&def["model"], vec![], &mut out, 0);
    out.sort_by_key(|x| x["label"].as_str().map(|l| !l.is_empty()).unwrap_or(false));
    out
}

// ── Flattening a model ──────────────────────────────────────────────────────
const MAX_PARENTS: usize = 16;

fn resolve_texture_refs(map: &Map<String, Value>) -> Map<String, Value> {
    let mut out = Map::new();
    for k in map.keys() {
        let mut v = map[k].clone();
        let mut hops = 0;
        while let Some(r) = v.as_str().filter(|s| s.starts_with('#')).map(String::from) {
            if hops >= MAX_PARENTS { break; }
            hops += 1;
            v = map.get(&r[1..]).cloned().unwrap_or(Value::Null);
        }
        out.insert(k.clone(), if v.as_str().map(|s| !s.starts_with('#')).unwrap_or(false) { v } else { Value::Null });
    }
    out
}

/// A model's parent chain merged into one description:
/// { kind: elements | layers | unrenderable, elements, layers, textures (key -> id), chain, guiLight, display, builtin }.
pub async fn flatten_model(stack: &Stack, id: &str) -> Value {
    let mut chain = vec![];
    let mut textures = Map::new();
    let (mut elements, mut gui_light, mut display, mut builtin) = (Value::Null, Value::Null, Value::Null, Value::Null);
    let mut cursor = id.to_string();
    for _ in 0..MAX_PARENTS {
        if cursor.is_empty() { break; }
        let (ns, name) = split_id(&cursor);
        if let Some(b) = name.strip_prefix("builtin/") { builtin = json!(b); break; }
        let Some(j) = stack.json(&model_path(&cursor)).await else { chain.push(json!({ "id": format!("{ns}:{name}"), "missing": true })); break };
        chain.push(json!({ "id": format!("{ns}:{name}") }));
        for (k, v) in j["textures"].as_object().into_iter().flatten() { if !textures.contains_key(k) { textures.insert(k.clone(), v.clone()); } }
        if elements.is_null() && j["elements"].is_array() { elements = j["elements"].clone(); }
        if gui_light.is_null() && truthy(&j["gui_light"]) { gui_light = j["gui_light"].clone(); }
        if !truthy(&display) && truthy(&j["display"]) { display = j["display"].clone(); }
        cursor = if truthy(&j["parent"]) { st(&j["parent"]) } else { String::new() };
    }
    let resolved = resolve_texture_refs(&textures);
    let mut layer_keys: Vec<&String> = resolved.keys().filter(|k| k.len() > 5 && k.starts_with("layer") && k[5..].bytes().all(|b| b.is_ascii_digit())).collect();
    layer_keys.sort_by_key(|k| k[5..].parse::<u64>().unwrap_or(0));
    let mut out = json!({ "textures": resolved, "chain": chain, "guiLight": gui_light, "display": display, "builtin": builtin });
    if elements.is_null() && !layer_keys.is_empty() {
        out["kind"] = json!("layers");
        out["layers"] = json!(layer_keys.iter().filter_map(|k| resolved[*k].as_str()).collect::<Vec<_>>());
    } else if elements.is_null() {
        out["kind"] = json!("unrenderable");
    } else {
        out["kind"] = json!("elements");
        out["elements"] = elements;
    }
    out
}

/// flatten_model, with a model that has only a particle texture (chests,
/// signs, a copper golem statue) drawn as a full cube of it, marked `approximated`.
pub async fn renderable_model(stack: &Stack, id: &str) -> Value {
    let mut f = flatten_model(stack, id).await;
    if f["kind"] == "elements" || f["kind"] == "layers" { return f; }
    if let Some(p) = f["textures"]["particle"].as_str().filter(|s| !s.is_empty()).map(String::from) {
        let face = |d: &str| json!({ "texture": "#all", "cullface": d });
        f["kind"] = json!("elements");
        f["approximated"] = json!(true);
        f["elements"] = json!([{ "from": [0, 0, 0], "to": [16, 16, 16], "faces": { "down": face("down"), "up": face("up"), "north": face("north"), "south": face("south"), "west": face("west"), "east": face("east") } }]);
        f["textures"]["all"] = json!(p);
    }
    f
}

// ── Textures ────────────────────────────────────────────────────────────────
pub fn png_size(b: &[u8]) -> Option<(u32, u32)> {
    if b.len() < 24 || b[0] != 0x89 || b[1] != 0x50 { return None; }
    Some((u32::from_be_bytes(b[16..20].try_into().ok()?), u32::from_be_bytes(b[20..24].try_into().ok()?)))
}

/// A texture the game stitches from a palette: `<base>_<name>` is `<base>`
/// with `key`'s colours swapped for `to`'s (armour trims).
#[derive(Clone)]
pub struct Rule { name: String, key: String, to: String }

async fn palette_rules(stack: &Stack, ns: &str) -> Arc<Vec<Rule>> {
    if let Some(r) = stack.palettes.lock().get(ns).cloned() { return r; }
    let esc = regex::escape(ns);
    let atlas_re = regex::Regex::new(&format!(r"^assets/{esc}/atlases/[a-z0-9_.-]+\.json$")).unwrap();
    let pal_re = regex::Regex::new(&format!(r"^assets/{esc}/textures/palettes/([a-z0-9_.-]+)/([a-z0-9_.-]+)\.png$")).unwrap();
    let mut rules: Vec<Rule> = vec![];
    let mut atlases: Vec<String> = vec![];
    for s in &stack.sources {
        for p in s.list().iter() {
            if atlas_re.is_match(p) { if !atlases.contains(p) { atlases.push(p.clone()); } continue; }
            if let Some(c) = pal_re.captures(p) {
                if !rules.iter().any(|r| r.name == c[2]) {
                    rules.push(Rule { name: c[2].into(), key: format!("assets/{ns}/textures/palettes/{}_base.png", &c[1]), to: format!("assets/{ns}/textures/palettes/{}/{}.png", &c[1], &c[2]) });
                }
            }
        }
    }
    for a in atlases {
        let Some(j) = stack.json(&a).await else { continue };
        for src in j["sources"].as_array().into_iter().flatten() {
            if !st(&src["type"]).ends_with("paletted_permutations") { continue; }
            for (name, pal) in src["permutations"].as_object().into_iter().flatten() {
                let r = Rule { name: name.clone(), key: texture_path(&st(&src["palette_key"])), to: texture_path(&st(pal)) };
                match rules.iter().position(|x| x.name == *name) { Some(i) => rules[i] = r, None => rules.push(r) }
            }
        }
    }
    rules.sort_by_key(|r| std::cmp::Reverse(r.name.encode_utf16().count()));
    let r = Arc::new(rules);
    stack.palettes.lock().insert(ns.into(), r.clone());
    r
}

pub fn encode_png(img: &image::RgbaImage) -> Option<Vec<u8>> {
    let mut c = std::io::Cursor::new(Vec::new());
    img.write_to(&mut c, image::ImageFormat::Png).ok()?;
    Some(c.into_inner())
}
pub fn rgba(buf: &[u8]) -> Option<image::RgbaImage> { image::load_from_memory(buf).ok().map(|i| i.to_rgba8()) }

/// One palette swapped for another: each of the mask's colours found in
/// `key` comes out as the colour at the same place in `to`; alpha is the mask's.
pub fn recolor(mask: &[u8], key: &[u8], to: &[u8]) -> Option<Vec<u8>> {
    let (m, k, t) = (rgba(mask)?, rgba(key)?, rgba(to)?);
    let mut map = HashMap::new();
    for (a, b) in k.pixels().zip(t.pixels()) { map.insert((a[0], a[1], a[2]), (b[0], b[1], b[2])); }
    let mut out = m;
    for p in out.pixels_mut() { if let Some(&(r, g, b)) = map.get(&(p[0], p[1], p[2])) { p[0] = r; p[1] = g; p[2] = b; } }
    encode_png(&out)
}

async fn paletted(stack: &Stack, id: &str) -> Option<Hit> {
    let (ns, name) = split_id(id);
    for rule in palette_rules(stack, &ns).await.iter() {
        let Some(stem) = name.strip_suffix(&format!("_{}", rule.name)) else { continue };
        let Some(base) = stack.get(&format!("assets/{ns}/textures/{stem}.png")).await else { continue };
        let (Some(k), Some(t)) = (stack.get(&rule.key).await, stack.get(&rule.to).await) else { continue };
        let (b, k, t) = (base.0.clone(), k.0, t.0);
        if let Some(png) = tokio::task::spawn_blocking(move || recolor(&b, &k, &t)).await.ok().flatten() { return Some((Arc::new(png), base.1)); }
    }
    None
}

/// How colourful a texture is, by its typical (median) solid pixel: 0 for a
/// grey one, which is what a texture the game tints is drawn in.
pub fn measure_saturation(buf: &[u8]) -> Option<f64> {
    let img = rgba(buf)?;
    let mut sats: Vec<f64> = img.pixels().filter(|p| p[3] >= 200).map(|p| {
        let (mx, mn) = (p[0].max(p[1]).max(p[2]) as f64, p[0].min(p[1]).min(p[2]) as f64);
        if mx > 0.0 { (mx - mn) / mx } else { 0.0 }
    }).collect();
    if sats.is_empty() { return Some(0.0); }
    sats.sort_by(|a, b| a.partial_cmp(b).unwrap());
    Some(sats[sats.len() >> 1])
}
pub const TINT_MAX_SATURATION: f64 = 0.04;

pub fn data_url(png: &[u8]) -> String { format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(png)) }
pub fn from_data_url(u: &str) -> Vec<u8> {
    let s = match (u.starts_with("data:image/"), u.find(";base64,")) { (true, Some(i)) => &u[i + 8..], _ => u };
    base64::engine::general_purpose::STANDARD.decode(s.trim()).unwrap_or_default()
}

/// Each texture id as { url, width, height, frames, from, saturation }, or null.
pub async fn load_textures(stack: &Stack, ids: &[String], measure: bool) -> Map<String, Value> {
    let mut out = Map::new();
    for id in ids {
        if id.is_empty() || out.contains_key(id) { continue; }
        let hit = match stack.get(&texture_path(id)).await { Some(h) => Some(h), None => paletted(stack, id).await };
        let v = match hit.and_then(|h| png_size(&h.0).filter(|s| s.0 > 0).map(|s| (h, s))) {
            None => Value::Null,
            Some(((buf, from), (w, h))) => {
                let sat = if measure { let b = buf.clone(); json!(tokio::task::spawn_blocking(move || measure_saturation(&b)).await.ok().flatten()) } else { Value::Null };
                json!({ "url": data_url(&buf), "width": w, "height": h, "frames": if h % w == 0 { h / w } else { 1 }, "from": from, "saturation": sat })
            }
        };
        out.insert(id.clone(), v);
    }
    out
}

/// A flattened model with its textures as pixels, keyed by the model's own
/// texture keys, and `layers` as keys too; the ids stay in `textureIds`.
pub async fn resolve_model_textures(stack: &Stack, flat: &Value, measure: bool) -> Value {
    let tex = flat["textures"].as_object().cloned().unwrap_or_default();
    let ids: Vec<String> = tex.values().filter_map(|v| v.as_str().filter(|s| !s.is_empty()).map(String::from)).collect();
    let by = load_textures(stack, &ids, measure).await;
    let mut textures = Map::new();
    for (k, v) in &tex { textures.insert(k.clone(), v.as_str().and_then(|id| by.get(id).cloned()).unwrap_or(Value::Null)); }
    let layers: Vec<String> = flat["layers"].as_array().into_iter().flatten().filter_map(|id| tex.iter().find(|(_, v)| *v == id).map(|(k, _)| k.clone())).collect();
    let mut out = flat.clone();
    out["textures"] = Value::Object(textures);
    out["layers"] = json!(layers);
    out["textureIds"] = Value::Object(tex);
    out
}

// ── Blockstates ─────────────────────────────────────────────────────────────
/// A bare model name in a blockstate is a block model (pre-1.13 style).
pub fn blockstate_model_id(model: &str) -> String { let (n, x) = split_id(model); if x.contains('/') { format!("{n}:{x}") } else { format!("{n}:block/{x}") } }

pub fn num(v: &Value) -> f64 { v.as_f64().unwrap_or(0.0) }

/// A block's states: [{ state, parts: [{ model, x, y, uvlock }] }].
pub async fn block_states(stack: &Stack, block: &str) -> Option<Vec<Value>> {
    let j = stack.json(&blockstate_path(block)).await?;
    let one = |v: &Value| -> Option<Value> {
        let p = if v.is_array() { &v[0] } else { v };
        if !truthy(&p["model"]) { return None; }
        Some(json!({ "model": blockstate_model_id(&st(&p["model"])), "x": num(&p["x"]), "y": num(&p["y"]), "uvlock": truthy(&p["uvlock"]) }))
    };
    if let Some(vs) = j["variants"].as_object() {
        let out: Vec<Value> = vs.iter().filter_map(|(state, v)| one(v).map(|p| json!({ "state": state, "parts": [p] }))).collect();
        return (!out.is_empty()).then_some(out);
    }
    let mp = j["multipart"].as_array()?;
    let always: Vec<Value> = mp.iter().filter(|p| !truthy(&p["when"])).filter_map(|p| one(&p["apply"])).collect();
    let every = |w: &Value, val: &str| w.as_object().map(|o| !truthy(&w["OR"]) && !truthy(&w["AND"]) && o.values().all(|v| st(v) == val)).unwrap_or(false);
    let pick = |val: &str| -> Vec<Value> { mp.iter().filter(|p| every(&p["when"], val)).filter_map(|p| one(&p["apply"])).collect() };
    let mut parts = if !always.is_empty() { let mut a = always.clone(); a.extend(pick("false")); a } else { pick("true") };
    if parts.is_empty() && !mp.is_empty() { if let Some(f) = one(&mp[0]["apply"]) { parts.push(f); } }
    (!parts.is_empty()).then(|| vec![json!({ "state": "", "parts": parts })])
}

const PLAIN_VALUE: [&str; 52] = ["axis=y", "half=bottom", "type=bottom", "shape=straight", "facing=north", "shape=north_south",
    "powered=false", "open=false", "lit=false", "waterlogged=false", "snowy=false",
    "attached=false", "triggered=false", "extended=false", "conditional=false",
    "in_wall=false", "short=false", "disarmed=false", "occupied=false",
    "hanging=false", "signal_fire=false", "has_bottle_0=false", "bottom=false",
    "up=false", "down=false", "north=false", "south=false", "east=false", "west=false",
    "hinge=left", "part=foot", "face=wall", "mode=compare", "orientation=north_up",
    "level=0", "age=0", "power=0", "bites=0", "honey_level=0", "charges=0",
    "distance=0", "delay=1", "note=0", "rotation=0", "layers=1", "eggs=1",
    "hatch=0", "moisture=0", "stage=0", "pickles=1", "candles=1", "flower_amount=1"];

fn plain_score(s: &Value) -> f64 {
    let state = st(&s["state"]);
    let props: Vec<&str> = state.split(',').filter(|p| !p.is_empty()).collect();
    props.iter().filter(|p| PLAIN_VALUE.contains(&p.trim())).count() as f64 - props.len() as f64 / 100.0
}
/// The state that means "plain": no state, "normal", or the one with the most plain values.
pub fn preferred_state(states: &[Value]) -> Option<Value> {
    if states.is_empty() { return None; }
    if let Some(p) = states.iter().find(|s| s["state"] == "" || s["state"] == "normal") { return Some(p.clone()); }
    let mut best: Option<&Value> = None;
    let mut score = f64::NEG_INFINITY;
    for s in states { let sc = plain_score(s); if sc > score { score = sc; best = Some(s); } }
    Some(best.unwrap_or(&states[0]).clone())
}

const SIDES: [&str; 4] = ["north", "east", "south", "west"];
fn side_index(d: &str) -> i64 { SIDES.iter().position(|x| *x == d).map(|i| i as i64).unwrap_or(-1) }
/// Where a side ends up after a blockstate's `y` (clockwise from above).
pub fn after_turn(dir: &str, y: f64) -> &'static str {
    let turns = (((y % 360.0) + 360.0) / 90.0).round() as i64;
    SIDES[(side_index(dir) + turns).rem_euclid(4) as usize]
}
fn side_textures(flat: &Value) -> HashMap<&'static str, String> {
    let resolve = |r: &str| {
        let k = r.strip_prefix('#').unwrap_or(r);
        flat["textures"][k].as_str().filter(|s| !s.is_empty()).map(String::from).unwrap_or_else(|| r.to_string())
    };
    SIDES.iter().map(|d| {
        let mut ids: Vec<String> = flat["elements"].as_array().into_iter().flatten()
            .filter_map(|e| e["faces"][*d]["texture"].as_str().filter(|s| !s.is_empty()).map(&resolve)).collect();
        ids.sort();
        (*d, ids.join("|"))
    }).collect()
}
/// The side painted unlike the other three, if exactly one is.
pub fn front_side(flat: &Value) -> Option<&'static str> {
    if !flat["elements"].is_array() { return None; }
    let sig = side_textures(flat);
    let alone: Vec<&'static str> = SIDES.iter().copied().filter(|d| SIDES.iter().all(|o| o == d || sig[o] != sig[d])).collect();
    (alone.len() == 1).then(|| alone[0])
}
pub fn sides_alike(flat: &Value) -> bool {
    if !flat["elements"].is_array() { return true; }
    let sig = side_textures(flat);
    SIDES.iter().all(|d| sig[d] == sig["north"])
}
/// How much further to turn a model so its front faces the viewer.
pub async fn front_turn(stack: &Stack, model: &str, y: f64) -> f64 {
    let flat = flatten_model(stack, model).await;
    if sides_alike(&flat) { return 0.0; }
    let Some(front) = front_side(&flat) else { return 0.0 };
    (((side_index("south") - side_index(after_turn(front, y))) * 90 + 360) % 360) as f64
}

pub fn props(s: &Value) -> Vec<(String, String)> {
    let mut m: Vec<(String, String)> = vec![];
    for p in st(&s["state"]).split(',') {
        let Some(i) = p.find('=').filter(|i| *i > 0) else { continue };
        let (k, v) = (p[..i].trim().to_string(), p[i + 1..].trim().to_string());
        match m.iter().position(|x| x.0 == k) { Some(j) => m[j].1 = v, None => m.push((k, v)) }
    }
    m
}
pub fn prop<'a>(m: &'a [(String, String)], k: &str) -> Option<&'a str> { m.iter().find(|x| x.0 == k).map(|x| x.1.as_str()) }

/// The state to draw a block in: the plain one, turned so a block with a front shows it.
pub async fn choose_state(stack: &Stack, states: &[Value]) -> Option<Value> {
    let plain = preferred_state(states)?;
    if states.len() < 2 { return Some(plain); }
    let base = props(&plain);
    if prop(&base, "facing").is_none() { return Some(plain); }
    let facings: Vec<&Value> = states.iter().filter(|s| {
        let m = props(s);
        m.len() == base.len() && prop(&m, "facing").is_some() && base.iter().all(|(k, v)| k == "facing" || prop(&m, k) == Some(v))
    }).filter(|s| s["parts"][0].is_object()).collect();
    if facings.is_empty() || !plain["parts"][0].is_object() { return Some(plain); }
    let mut read: HashMap<String, Value> = HashMap::new();
    let pm = st(&plain["parts"][0]["model"]);
    let f = flatten_model(stack, &pm).await;
    let alike = sides_alike(&f);
    read.insert(pm, f);
    if alike { return Some(plain); }
    for s in &facings {
        let m = st(&s["parts"][0]["model"]);
        if !read.contains_key(&m) { let f = flatten_model(stack, &m).await; read.insert(m.clone(), f); }
        if let Some(front) = front_side(&read[&m]) { if after_turn(front, num(&s["parts"][0]["y"])) == "south" { return Some((*s).clone()); } }
    }
    Some(facings.iter().find(|s| prop(&props(s), "facing") == Some("south")).map(|s| (*s).clone()).unwrap_or(plain))
}

// ── Indexing what a stack holds ─────────────────────────────────────────────
/// Insertion-ordered map where a later set replaces the value in place, as a JS Map does.
#[derive(Default)]
pub struct Ordered { pub list: Vec<Value>, at: HashMap<String, usize> }
impl Ordered {
    pub fn set(&mut self, k: String, v: Value) { match self.at.get(&k) { Some(&i) => self.list[i] = v, None => { self.at.insert(k, self.list.len()); self.list.push(v); } } }
    pub fn get(&self, k: &str) -> Option<&Value> { self.at.get(k).map(|&i| &self.list[i]) }
    pub fn has(&self, k: &str) -> bool { self.at.contains_key(k) }
}

pub struct Index { pub models: Ordered, pub states: Ordered, pub items: Ordered }

/// Every model, blockstate and item definition the stack offers, each with
/// the source that wins.
pub fn index_stack(stack: &Stack) -> Index {
    static RES: OnceLock<[regex::Regex; 3]> = OnceLock::new();
    let [mr, sr, ir] = RES.get_or_init(|| [
        regex::Regex::new(r"^assets/([a-z0-9_.-]+)/models/(block|item)/(.+)\.json$").unwrap(),
        regex::Regex::new(r"^assets/([a-z0-9_.-]+)/blockstates/(.+)\.json$").unwrap(),
        regex::Regex::new(r"^assets/([a-z0-9_.-]+)/items/(.+)\.json$").unwrap(),
    ]);
    let mut ix = Index { models: Ordered::default(), states: Ordered::default(), items: Ordered::default() };
    for s in stack.sources.iter().rev() {
        for p in s.list().iter() {
            if let Some(m) = mr.captures(p) {
                let id = format!("{}:{}/{}", &m[1], &m[2], &m[3]);
                ix.models.set(id.clone(), json!({ "id": id, "ns": &m[1], "kind": &m[2], "name": &m[3], "from": s.label, "source": s.kind }));
            } else if let Some(b) = sr.captures(p) {
                let id = format!("{}:{}", &b[1], &b[2]);
                ix.states.set(id.clone(), json!({ "id": id, "ns": &b[1], "name": &b[2], "from": s.label, "source": s.kind }));
            } else if let Some(d) = ir.captures(p) {
                let id = format!("{}:{}", &d[1], &d[2]);
                ix.items.set(id.clone(), json!({ "id": id, "ns": &d[1], "name": &d[2], "from": s.label, "source": s.kind }));
            }
        }
    }
    ix
}

pub fn looks_like_template(name: &str) -> bool {
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    RE.get_or_init(|| regex::Regex::new(r"(^|/)(template_|_template$|cube$|cube_all$|cube_column$|cube_mirrored|orientable$|cross$|generated$|handheld|thin_block$|block$|air$)").unwrap()).is_match(name)
}

pub fn jar_cache_dir(data: &Path) -> PathBuf { data.join("cache").join("jars") }
pub fn cached_jar_path(data: &Path, version: &str) -> PathBuf {
    let safe: String = version.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '-' { c } else { '_' }).collect();
    jar_cache_dir(data).join(format!("{safe}.jar"))
}
