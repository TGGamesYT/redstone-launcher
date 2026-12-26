//! Remod: editing a mod jar or a pack that is already installed. Its name,
//! description, version, authors, icon and requirements live in whichever
//! manifest its loader reads, so the archive is unpacked into a workspace,
//! that manifest edited (TOML and YAML as text, in place), and the archive
//! packed back with its own structure. As backend/remod.js does it.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

pub struct Format { pub id: &'static str, pub file: &'static str, pub kind: &'static str }
const FORMATS: [Format; 8] = [
    Format { id: "quilt", file: "quilt.mod.json", kind: "mod" }, Format { id: "fabric", file: "fabric.mod.json", kind: "mod" },
    Format { id: "neoforge", file: "META-INF/neoforge.mods.toml", kind: "mod" }, Format { id: "forge", file: "META-INF/mods.toml", kind: "mod" },
    Format { id: "mcmod", file: "mcmod.info", kind: "mod" }, Format { id: "plugin", file: "plugin.yml", kind: "plugin" },
    Format { id: "paper", file: "paper-plugin.yml", kind: "plugin" }, Format { id: "pack", file: "pack.mcmeta", kind: "pack" },
];
fn supports(id: &str) -> Vec<&'static str> {
    match id {
        "plugin" | "paper" => vec!["name", "description", "version", "authors"],
        "pack" => vec!["description", "icon"],
        _ => vec!["name", "description", "version", "authors", "icon"],
    }
}

fn re(s: &str) -> regex::Regex { regex::Regex::new(s).unwrap() }
fn esc(s: &str) -> String { regex::escape(s) }
fn read(dir: &Path, rel: &str) -> Option<String> { std::fs::read_to_string(dir.join(rel)).ok() }
fn write(dir: &Path, rel: &str, t: &str) -> std::io::Result<()> { let p = dir.join(rel); if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; } std::fs::write(p, t) }
fn parse(t: &str) -> Value { serde_json::from_str(&re(r"[\x00-\x08\x0b\x0c\x0e-\x1f]").replace_all(t, "")).unwrap_or(Value::Null) }
fn pretty(v: &Value) -> String { serde_json::to_string_pretty(v).unwrap_or_default() }
fn st(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), o => o.to_string() } }
fn quoted(s: &str) -> String { serde_json::to_string(s).unwrap() }

fn authors_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Array(a) => a.iter().map(|x| if x.is_object() { st(&x["name"]) } else { st(x) }).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        Value::Object(o) => o.keys().cloned().collect::<Vec<_>>().join(", "),
        _ => String::new(),
    }
}
fn authors_list(t: &str) -> Vec<String> { t.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect() }

// ── TOML as text ───────────────────────────────────────────────────────────

fn mods_block(t: &str) -> Option<(usize, usize)> {
    let start = t.find("[[mods]]")?;
    let after = &t[start + 8..];
    let end = re(r"\n\s*\[\[").find(after).map(|m| start + 8 + m.start()).unwrap_or(t.len());
    Some((start, end))
}

/// `key = '''…'''`/`"""…"""` or `key = "…"`/`'…'` in `body`: (whole match range, delimiter, value).
fn toml_find(body: &str, key: &str) -> Option<(std::ops::Range<usize>, String, String, bool)> {
    for d in ["'''", "\"\"\""] {
        let r = re(&format!(r"(^|\n)(\s*){}\s*=\s*{}([\s\S]*?){}", esc(key), esc(d), esc(d)));
        if let Some(c) = r.captures(body) { return Some((c.get(0).unwrap().range(), d.into(), c[3].to_string(), true)); }
    }
    let mut best: Option<(std::ops::Range<usize>, String, String, bool)> = None;
    for d in ["\"", "'"] {
        let r = re(&format!(r"(^|\n)(\s*){}\s*=\s*{}([^\n]*?){}", esc(key), d, d));
        if let Some(c) = r.captures(body) {
            let m = c.get(0).unwrap().range();
            if best.as_ref().map(|b| m.start < b.0.start).unwrap_or(true) { best = Some((m, d.into(), c[3].to_string(), false)); }
        }
    }
    best
}

fn toml_get(t: &str, key: &str) -> String {
    let body = mods_block(t).map(|(a, b)| &t[a..b]).unwrap_or(t);
    match toml_find(body, key) {
        Some((_, _, v, true)) => v.strip_prefix('\n').unwrap_or(&v).strip_suffix('\n').map(String::from).unwrap_or_else(|| v.strip_prefix('\n').unwrap_or(&v).to_string()),
        Some((_, _, v, false)) => v,
        None => String::new(),
    }
}

fn toml_set(t: &str, key: &str, value: &str) -> String {
    let block = mods_block(t);
    let (from, to) = block.unwrap_or((0, t.len()));
    let body = &t[from..to];
    let out = match toml_find(body, key) {
        Some((range, d, _, triple)) => {
            let m = &body[range.clone()];
            let lead: String = m.chars().take_while(|c| c.is_whitespace()).collect();
            let line = if triple { format!("{lead}{key}={d}{value}{d}") } else { format!("{lead}{key}={}", quoted(value)) };
            format!("{}{}{}", &body[..range.start], line, &body[range.end..])
        }
        None if block.is_some() => {
            let r = re(r"^(\[\[mods\]\][^\n]*\n)");
            if r.is_match(body) { r.replace(body, |c: &regex::Captures| format!("{}{key}={}\n", &c[1], quoted(value))).into_owned() } else { format!("{body}\n{key}={}\n", quoted(value)) }
        }
        None => format!("{body}\n[[mods]]\n{key}={}\n", quoted(value)),
    };
    format!("{}{}{}", &t[..from], out, &t[to..])
}

fn root_end(t: &str) -> usize { re(r"\n\s*\[").find(t).map(|m| m.start()).unwrap_or(t.len()) }
fn toml_get_root(t: &str, key: &str) -> String { toml_find(&t[..root_end(t)], key).filter(|x| !x.3).map(|x| x.2).unwrap_or_default() }
fn toml_set_root(t: &str, key: &str, value: &str) -> String {
    let end = root_end(t);
    let head = &t[..end];
    let line = format!("{key}={}", quoted(value));
    if let Some((range, _, _, false)) = toml_find(head, key) {
        let m = &head[range.clone()];
        let lead: String = m.chars().take_while(|c| c.is_whitespace()).collect();
        return format!("{}{lead}{line}{}{}", &head[..range.start], &head[range.end..], &t[end..]);
    }
    format!("{}\n{line}\n{}", head.trim_end_matches('\n'), &t[end..])
}

/// [[dependencies.<who>]] blocks: (who, start, end).
fn dep_blocks(t: &str) -> Vec<(String, usize, usize)> {
    let r = re(r"(^|\n)[ \t]*\[\[dependencies\.([^\]]+)\]\][ \t]*");
    let next = re(r"\n[ \t]*\[");
    r.captures_iter(t).map(|c| {
        let m = c.get(0).unwrap();
        let start = m.start() + if c[1].is_empty() { 0 } else { 1 };
        let end = next.find(&t[m.end()..]).map(|n| m.end() + n.start() + 1).unwrap_or(t.len());
        (c[2].trim_matches(|ch| ch == '"' || ch == '\'').to_string(), start, end)
    }).collect()
}
fn block_get(body: &str, key: &str) -> String {
    if let Some((_, _, v, false)) = toml_find(body, key) { return v; }
    re(&format!(r#"(?:^|\n)\s*{}\s*=\s*([^\s"'][^\n]*)"#, esc(key))).captures(body).map(|c| c[1].trim().to_string()).unwrap_or_default()
}

// ── YAML lines ─────────────────────────────────────────────────────────────

fn yml_get(t: &str, key: &str) -> String {
    re(&format!(r"(?m)^{}:\s*(.*)$", esc(key))).captures(t).map(|c| c[1].trim().trim_matches(|ch| ch == '"' || ch == '\'').to_string()).unwrap_or_default()
}
fn yml_set(t: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {}", quoted(value));
    let r = re(&format!(r"(?m)^{}:.*$", esc(key)));
    if r.is_match(t) { r.replace(t, regex::NoExpand(&line)).into_owned() } else { format!("{}\n{line}\n", t.trim_end_matches('\n')) }
}

// ── Fields ─────────────────────────────────────────────────────────────────

pub fn detect(dir: &Path) -> Option<&'static Format> { FORMATS.iter().find(|f| dir.join(f.file).exists()) }

fn first_mod(a: &Value) -> Value { if a.is_array() { a[0].clone() } else { a["modList"][0].clone() } }

pub fn read_fields(dir: &Path, f: Option<&Format>) -> Value {
    let Some(f) = f else { return json!({ "fields": {}, "supports": [] }) };
    let mut fl = json!({ "name": "", "description": "", "version": "", "authors": "", "icon": "" });
    let t = read(dir, f.file).unwrap_or_default();
    let mut set = |k: &str, v: String| fl[k] = json!(v);
    match f.id {
        "quilt" => { let j = parse(&t); let q = &j["quilt_loader"]; let md = &q["metadata"];
            set("name", st(if md["name"].is_null() { &q["id"] } else { &md["name"] })); set("description", st(&md["description"])); set("version", st(&q["version"]));
            set("authors", authors_text(&md["contributors"])); set("icon", md["icon"].as_str().unwrap_or("").into()); }
        "fabric" => { let j = parse(&t);
            set("name", st(if j["name"].is_null() { &j["id"] } else { &j["name"] })); set("description", st(&j["description"])); set("version", st(&j["version"]));
            set("authors", authors_text(&j["authors"])); set("icon", j["icon"].as_str().unwrap_or("").into()); }
        "forge" | "neoforge" => { set("name", toml_get(&t, "displayName")); set("description", toml_get(&t, "description")); set("version", toml_get(&t, "version")); set("authors", toml_get(&t, "authors")); set("icon", toml_get(&t, "logoFile")); }
        "mcmod" => { let m = first_mod(&parse(&t));
            set("name", st(if m["name"].is_null() { &m["modid"] } else { &m["name"] })); set("description", st(&m["description"])); set("version", st(&m["version"]));
            set("authors", authors_text(if m["authorList"].is_null() { &m["authors"] } else { &m["authorList"] })); set("icon", st(&m["logoFile"])); }
        "plugin" | "paper" => { set("name", yml_get(&t, "name")); set("description", yml_get(&t, "description")); set("version", yml_get(&t, "version"));
            let a = yml_get(&t, "author"); set("authors", if a.is_empty() { yml_get(&t, "authors") } else { a }); }
        _ => { let j = parse(&t); let d = &j["pack"]["description"];
            set("description", if let Some(s) = d.as_str() { s.into() } else if d.is_null() { "\"\"".into() } else { d.to_string() });
            set("icon", if dir.join("pack.png").exists() { "pack.png".into() } else { String::new() }); }
    }
    json!({ "fields": fl, "supports": supports(f.id), "format": f.id, "kind": f.kind, "manifest": f.file })
}

pub fn write_fields(dir: &Path, f: Option<&Format>, fields: &Map<String, Value>) -> Value {
    let Some(f) = f else { return json!({ "error": "Nothing in this file declares a name to change" }) };
    let has = |k: &str| fields.contains_key(k);
    let g = |k: &str| st(fields.get(k).unwrap_or(&Value::Null));
    let t = read(dir, f.file).unwrap_or_default();
    let out: Result<String, String> = (|| Ok(match f.id {
        "quilt" => {
            let mut j = parse(&t); if !j.is_object() { j = json!({}); }
            if !j["quilt_loader"].is_object() { j["quilt_loader"] = json!({}); }
            if !j["quilt_loader"]["metadata"].is_object() { j["quilt_loader"]["metadata"] = json!({}); }
            let q = &mut j["quilt_loader"];
            if has("name") { q["metadata"]["name"] = json!(g("name")); }
            if has("description") { q["metadata"]["description"] = json!(g("description")); }
            if has("version") { q["version"] = json!(g("version")); }
            if has("authors") {
                let old = q["metadata"]["contributors"].clone();
                let mut o = Map::new();
                for a in authors_list(&g("authors")) { let role = old.get(&a).cloned().unwrap_or(json!("Author")); o.insert(a, role); }
                q["metadata"]["contributors"] = Value::Object(o);
            }
            if has("icon") && !g("icon").is_empty() { q["metadata"]["icon"] = json!(g("icon")); }
            pretty(&j)
        }
        "fabric" => {
            let mut j = parse(&t); if !j.is_object() { j = json!({}); }
            if has("name") { j["name"] = json!(g("name")); }
            if has("description") { j["description"] = json!(g("description")); }
            if has("version") { j["version"] = json!(g("version")); }
            if has("authors") { j["authors"] = json!(authors_list(&g("authors"))); }
            if has("icon") && !g("icon").is_empty() { j["icon"] = json!(g("icon")); }
            pretty(&j)
        }
        "forge" | "neoforge" => {
            let mut t = t.clone();
            if has("name") { t = toml_set(&t, "displayName", &g("name")); }
            if has("description") { t = toml_set(&t, "description", &g("description")); }
            if has("version") { t = toml_set(&t, "version", &g("version")); }
            if has("authors") { t = toml_set(&t, "authors", &g("authors")); }
            if has("icon") && !g("icon").is_empty() { t = toml_set(&t, "logoFile", &g("icon")); }
            t
        }
        "mcmod" => {
            let mut a = parse(&t);
            let m = if a.is_array() { a.get_mut(0) } else { a.get_mut("modList").and_then(|l| l.get_mut(0)) };
            let Some(m) = m else { return Err("mcmod.info has no mod in it".to_string()) };
            if has("name") { m["name"] = json!(g("name")); }
            if has("description") { m["description"] = json!(g("description")); }
            if has("version") { m["version"] = json!(g("version")); }
            if has("authors") { m["authorList"] = json!(authors_list(&g("authors"))); }
            if has("icon") && !g("icon").is_empty() { m["logoFile"] = json!(g("icon")); }
            pretty(&a)
        }
        "plugin" | "paper" => {
            let mut t = t.clone();
            if has("name") { t = yml_set(&t, "name", &g("name")); }
            if has("description") { t = yml_set(&t, "description", &g("description")); }
            if has("version") { t = yml_set(&t, "version", &g("version")); }
            if has("authors") { let k = if re(r"(?m)^authors:").is_match(&t) { "authors" } else { "author" }; t = yml_set(&t, k, &g("authors")); }
            t
        }
        _ => {
            let mut j = parse(&t); if !j.is_object() { j = json!({}); }
            if !j["pack"].is_object() { j["pack"] = json!({}); }
            if has("description") {
                let was = j["pack"]["description"].clone();
                let next = g("description");
                j["pack"]["description"] = if !was.is_null() && !was.is_string() { serde_json::from_str(&next).unwrap_or(json!(next)) } else { json!(next) };
            }
            pretty(&j)
        }
    }))();
    match out.and_then(|o| write(dir, f.file, &o).map_err(|e| e.to_string())) { Ok(()) => json!({ "success": true }), Err(e) => json!({ "error": e }) }
}

// ── Requirements ───────────────────────────────────────────────────────────

const DEP_KINDS: [&str; 5] = ["required", "optional", "recommended", "breaks", "conflicts"];
const FABRIC_KEYS: [(&str, &str); 5] = [("depends", "required"), ("recommends", "recommended"), ("suggests", "optional"), ("breaks", "breaks"), ("conflicts", "conflicts")];
fn range_text(v: &Value) -> String { match v { Value::Array(a) => a.iter().map(st).collect::<Vec<_>>().join(" || "), o => st(o) } }
fn range_value(t: &str) -> Value {
    let s = t.trim();
    if s.is_empty() { return json!("*"); }
    let parts: Vec<&str> = s.split("||").map(|x| x.trim()).filter(|x| !x.is_empty()).collect();
    if parts.len() > 1 { json!(parts) } else { json!(s) }
}

fn yml_list(t: &str, key: &str) -> Vec<String> {
    if let Some(c) = re(&format!(r"(?m)^{}:\s*\[(.*)\]\s*$", esc(key))).captures(t) {
        return c[1].split(',').map(|s| s.trim().trim_matches(|ch| ch == '"' || ch == '\'').to_string()).filter(|s| !s.is_empty()).collect();
    }
    if let Some(c) = re(&format!(r"(?m)^{}:\s*\n((?:\s*-\s*.*\n?)+)", esc(key))).captures(t) {
        return c[1].lines().map(|l| re(r"^\s*-\s*").replace(l, "").trim().trim_matches(|ch| ch == '"' || ch == '\'').to_string()).filter(|s| !s.is_empty()).collect();
    }
    vec![]
}

pub fn read_requirements(dir: &Path, f: Option<&Format>) -> Value {
    let none = json!({ "supports": false, "deps": [], "loaderVersion": null, "kinds": [] });
    let Some(f) = f else { return none };
    let t = read(dir, f.file).unwrap_or_default();
    match f.id {
        "fabric" => {
            let j = parse(&t);
            let mut deps = vec![];
            for (k, kind) in FABRIC_KEYS { for (id, v) in j[k].as_object().into_iter().flatten() { deps.push(json!({ "id": id, "kind": kind, "versions": range_text(v) })); } }
            json!({ "supports": true, "deps": deps, "loaderVersion": null, "kinds": DEP_KINDS })
        }
        "quilt" => {
            let q = parse(&t)["quilt_loader"].clone();
            let rd = |v: &Value, kind: &str| -> Vec<Value> { v.as_array().into_iter().flatten().map(|d| if let Some(s) = d.as_str() { json!({ "id": s, "kind": kind, "versions": "*" }) }
                else { json!({ "id": st(&d["id"]), "kind": if kind == "required" && d["optional"] == true { "optional" } else { kind }, "versions": range_text(&d["versions"]) }) }).collect() };
            let mut deps = rd(&q["depends"], "required");
            deps.extend(rd(&q["breaks"], "breaks"));
            json!({ "supports": true, "deps": deps, "loaderVersion": null, "kinds": ["required", "optional", "breaks"] })
        }
        "forge" | "neoforge" => {
            let mine = toml_get(&t, "modId");
            let mut deps = vec![];
            for (who, a, b) in dep_blocks(&t) {
                if !mine.is_empty() && who != mine { continue; }
                let body = &t[a..b];
                let ty = block_get(body, "type");
                let kind = if !ty.is_empty() { match ty.to_lowercase().as_str() { "optional" => "optional", "incompatible" => "breaks", "discouraged" => "conflicts", _ => "required" } }
                    else if block_get(body, "mandatory").eq_ignore_ascii_case("false") { "optional" } else { "required" };
                deps.push(json!({ "id": block_get(body, "modId"), "kind": kind, "versions": block_get(body, "versionRange"), "ordering": block_get(body, "ordering"), "side": block_get(body, "side") }));
            }
            let kinds: Vec<&str> = if f.id == "neoforge" { DEP_KINDS.iter().copied().filter(|k| *k != "recommended").collect() } else { vec!["required", "optional"] };
            json!({ "supports": true, "deps": deps, "loaderVersion": toml_get_root(&t, "loaderVersion"), "kinds": kinds, "ordering": true })
        }
        "mcmod" => {
            let m = first_mod(&parse(&t));
            let mut seen: Vec<String> = vec![];
            for x in m["requiredMods"].as_array().into_iter().flatten().chain(m["dependencies"].as_array().into_iter().flatten()) { let s = st(x); if !seen.contains(&s) { seen.push(s); } }
            let deps: Vec<Value> = seen.iter().map(|s| match s.find('@') { None => json!({ "id": s, "kind": "required", "versions": "" }), Some(i) => json!({ "id": &s[..i], "kind": "required", "versions": &s[i + 1..] }) }).collect();
            json!({ "supports": true, "deps": deps, "loaderVersion": null, "kinds": ["required"] })
        }
        "plugin" | "paper" => {
            let mut deps: Vec<Value> = yml_list(&t, "depend").into_iter().map(|id| json!({ "id": id, "kind": "required", "versions": "" })).collect();
            deps.extend(yml_list(&t, "softdepend").into_iter().map(|id| json!({ "id": id, "kind": "optional", "versions": "" })));
            json!({ "supports": true, "deps": deps, "loaderVersion": null, "kinds": ["required", "optional"], "versionless": true })
        }
        _ => none,
    }
}

pub fn write_requirements(dir: &Path, f: Option<&Format>, req: &Value) -> Value {
    let Some(f) = f else { return json!({ "error": "Nothing in this file declares what it needs" }) };
    struct Row { id: String, kind: String, versions: String, ordering: String, side: String }
    let rows: Vec<Row> = req["deps"].as_array().into_iter().flatten().map(|d| Row {
        id: st(&d["id"]).trim().into(), kind: { let k = st(&d["kind"]); if DEP_KINDS.contains(&k.as_str()) { k } else { "required".into() } },
        versions: st(&d["versions"]).trim().into(), ordering: st(&d["ordering"]).trim().into(), side: st(&d["side"]).trim().into(),
    }).filter(|r| !r.id.is_empty()).collect();
    let mut notes: Vec<String> = vec![];
    let t = read(dir, f.file).unwrap_or_default();
    let out: Result<String, String> = match f.id {
        "fabric" => {
            let mut j = parse(&t); if !j.is_object() { j = json!({}); }
            for (k, _) in FABRIC_KEYS { j.as_object_mut().unwrap().remove(k); }
            for d in &rows {
                let k = match d.kind.as_str() { "recommended" => "recommends", "optional" => "suggests", "breaks" => "breaks", "conflicts" => "conflicts", _ => "depends" };
                if !j[k].is_object() { j[k] = json!({}); }
                j[k][&d.id] = range_value(&d.versions);
            }
            Ok(pretty(&j))
        }
        "quilt" => {
            let mut j = parse(&t); if !j.is_object() { j = json!({}); }
            if !j["quilt_loader"].is_object() { j["quilt_loader"] = json!({}); }
            let (mut dep, mut brk) = (vec![], vec![]);
            for d in &rows {
                let mut e = json!({ "id": d.id, "versions": range_value(&d.versions) });
                if d.kind == "breaks" || d.kind == "conflicts" {
                    if d.kind == "conflicts" { notes.push(format!("Quilt has no \"conflicts\"; {} is written as breaks", d.id)); }
                    brk.push(e);
                } else {
                    if d.kind == "optional" || d.kind == "recommended" { e["optional"] = json!(true); }
                    if d.kind == "recommended" { notes.push(format!("Quilt has no \"recommended\"; {} is written as an optional dependency", d.id)); }
                    dep.push(e);
                }
            }
            let q = j["quilt_loader"].as_object_mut().unwrap();
            q.remove("depends"); q.remove("breaks");
            if !dep.is_empty() { q.insert("depends".into(), json!(dep)); }
            if !brk.is_empty() { q.insert("breaks".into(), json!(brk)); }
            Ok(pretty(&j))
        }
        "forge" | "neoforge" => {
            let mut t = t.clone();
            let lv = st(&req["loaderVersion"]);
            if !req["loaderVersion"].is_null() && !lv.is_empty() { t = toml_set_root(&t, "loaderVersion", &lv); }
            let mine = toml_get(&t, "modId");
            let blocks: Vec<(String, usize, usize)> = dep_blocks(&t).into_iter().filter(|b| mine.is_empty() || b.0 == mine).collect();
            for (_, a, b) in blocks.iter().rev() { t = format!("{}{}", &t[..*a], &t[*b..]); }
            t = re(r"\n{3,}$").replace(&t, "\n\n").into_owned();
            let who = if mine.is_empty() { "mod".to_string() } else { mine };
            let mut out = vec![];
            for d in &rows {
                let mut lines = vec![format!("[[dependencies.{who}]]"), format!("modId={}", quoted(&d.id))];
                if f.id == "neoforge" {
                    lines.push(format!("type={}", quoted(match d.kind.as_str() { "optional" | "recommended" => "optional", "breaks" => "incompatible", "conflicts" => "discouraged", _ => "required" })));
                } else {
                    if d.kind == "breaks" || d.kind == "conflicts" { notes.push(format!("Forge cannot say \"{}\"; {} is written as an optional dependency, which is the closest it has", d.kind, d.id)); }
                    else if d.kind == "recommended" { notes.push(format!("Forge has no \"recommended\"; {} is written as optional", d.id)); }
                    lines.push(format!("mandatory={}", d.kind == "required"));
                }
                lines.push(format!("versionRange={}", quoted(if d.versions.is_empty() { "[0,)" } else { &d.versions })));
                lines.push(format!("ordering={}", quoted(if d.ordering.is_empty() { "NONE" } else { &d.ordering })));
                lines.push(format!("side={}", quoted(if d.side.is_empty() { "BOTH" } else { &d.side })));
                out.push(lines.join("\n"));
            }
            if !out.is_empty() { t = format!("{}\n\n{}\n", t.trim_end_matches('\n'), out.join("\n\n")); }
            Ok(t)
        }
        "mcmod" => {
            let mut a = parse(&t);
            let m = if a.is_array() { a.get_mut(0) } else { a.get_mut("modList").and_then(|l| l.get_mut(0)) };
            match m {
                None => Err("mcmod.info has no mod in it".into()),
                Some(m) => {
                    let mut req_ = vec![];
                    for d in &rows {
                        if d.kind != "required" { notes.push(format!("mcmod.info can only say \"required\"; {} was left out", d.id)); continue; }
                        req_.push(if d.versions.is_empty() { d.id.clone() } else { format!("{}@{}", d.id, d.versions) });
                    }
                    m["requiredMods"] = json!(req_); m["dependencies"] = json!(req_);
                    Ok(pretty(&a))
                }
            }
        }
        "plugin" | "paper" => {
            let (mut hard, mut soft) = (vec![], vec![]);
            for d in &rows {
                if !d.versions.is_empty() { notes.push(format!("A plugin.yml cannot state a version range; {}'s was dropped", d.id)); }
                match d.kind.as_str() { "required" => hard.push(d.id.clone()), "optional" | "recommended" => soft.push(d.id.clone()), k => notes.push(format!("A plugin.yml cannot say \"{k}\"; {} was left out", d.id)) }
            }
            let set_list = |text: &str, key: &str, items: &[String]| -> String {
                let line = (!items.is_empty()).then(|| format!("{key}: [{}]", items.iter().map(|i| quoted(i)).collect::<Vec<_>>().join(", ")));
                let inline = re(&format!(r"(?m)^{}:\s*\[.*\]\s*$", esc(key)));
                let block = re(&format!(r"(?m)^{}:\s*\n(?:\s*-\s*.*\n?)+", esc(key)));
                if inline.is_match(text) { return match &line { Some(l) => inline.replace(text, regex::NoExpand(l)).into_owned(), None => re(r"\n{3,}").replace_all(&inline.replace(text, ""), "\n\n").into_owned() }; }
                if block.is_match(text) { return match &line { Some(l) => block.replace(text, regex::NoExpand(&format!("{l}\n"))).into_owned(), None => block.replace(text, "").into_owned() }; }
                match line { Some(l) => format!("{}\n{l}\n", text.trim_end_matches('\n')), None => text.to_string() }
            };
            let t = set_list(&t, "depend", &hard);
            Ok(set_list(&t, "softdepend", &soft))
        }
        other => Err(format!("A {other} file does not declare dependencies")),
    };
    match out.and_then(|o| write(dir, f.file, &o).map_err(|e| e.to_string())) { Ok(()) => json!({ "success": true, "notes": notes }), Err(e) => json!({ "error": e }) }
}

// ── Icon ───────────────────────────────────────────────────────────────────

pub fn icon_path(dir: &Path, f: Option<&Format>) -> Option<String> {
    let f = f?;
    if f.id == "pack" { return Some("pack.png".into()); }
    let declared = re(r"^[./]+").replace(read_fields(dir, Some(f))["fields"]["icon"].as_str().unwrap_or(""), "").into_owned();
    if !declared.is_empty() && !declared.contains("${") { return Some(declared); }
    Some(["icon.png", "logo.png", "pack.png", "assets/icon.png"].into_iter().find(|n| dir.join(n).exists()).unwrap_or("icon.png").into())
}

pub fn read_icon(dir: &Path, f: Option<&Format>) -> Option<(String, String)> {
    use base64::Engine;
    let rel = icon_path(dir, f)?;
    let b = std::fs::read(dir.join(&rel)).ok().filter(|b| !b.is_empty())?;
    Some((rel, format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))))
}

pub fn write_icon(dir: &Path, f: Option<&Format>, png: &[u8]) -> Value {
    let Some(f) = f else { return json!({ "error": "Nothing in this file declares an icon" }) };
    let rel = icon_path(dir, Some(f)).unwrap_or("icon.png".into());
    if let Err(e) = write_bytes(&dir.join(&rel), png) { return json!({ "error": e.to_string() }); }
    if f.id != "pack" { let mut m = Map::new(); m.insert("icon".into(), json!(rel)); write_fields(dir, Some(f), &m); }
    json!({ "success": true, "path": rel })
}
fn write_bytes(p: &Path, b: &[u8]) -> std::io::Result<()> { if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; } std::fs::write(p, b) }

// ── Unpacking and packing back ─────────────────────────────────────────────

/// Unpacks, and says which folder entries the archive had.
pub fn unpack(archive: &Path, dest: &Path) -> anyhow::Result<Vec<String>> {
    let _ = std::fs::remove_dir_all(dest);
    std::fs::create_dir_all(dest)?;
    let mut z = zip::ZipArchive::new(std::fs::File::open(archive)?)?;
    let mut dirs = vec![];
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        let name = e.name().to_string();
        let Some(out) = crate::paths::inside(dest, name.trim_end_matches('/')) else { continue };
        if e.is_dir() { dirs.push(name.trim_end_matches('/').to_string()); std::fs::create_dir_all(&out)?; continue; }
        if let Some(p) = out.parent() { std::fs::create_dir_all(p)?; }
        std::io::copy(&mut e, &mut std::fs::File::create(&out)?)?;
    }
    Ok(dirs)
}

/// Packs the workspace back: same paths, a folder entry where the original
/// had one (and for an empty folder), written beside and moved into place.
pub fn repack(dir: &Path, archive: &Path, dirs: &[String]) -> anyhow::Result<()> {
    use std::io::Write;
    let tmp = PathBuf::from(format!("{}.remod-tmp", archive.display()));
    let mut z = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    fn walk(z: &mut zip::ZipWriter<std::fs::File>, abs: &Path, rel: &str, dirs: &[String], o: zip::write::SimpleFileOptions) -> anyhow::Result<()> {
        let mut es: Vec<std::fs::DirEntry> = std::fs::read_dir(abs).map(|r| r.flatten().collect()).unwrap_or_default();
        es.sort_by_key(|e| e.file_name());
        if !rel.is_empty() && (dirs.iter().any(|d| d == rel) || es.is_empty()) { z.add_directory(rel, o)?; }
        for e in es {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n } else { format!("{rel}/{n}") };
            let ft = e.file_type()?;
            if ft.is_dir() { walk(z, &e.path(), &r, dirs, o)?; } else if ft.is_file() { z.start_file(r.as_str(), o)?; z.write_all(&std::fs::read(e.path())?)?; }
        }
        Ok(())
    }
    walk(&mut z, dir, "", dirs, o)?;
    z.finish()?;
    std::fs::rename(tmp, archive)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn toml_in_place() {
        let t = "modLoader=\"javafml\" # keep\nloaderVersion=\"[47,)\"\n\n[[mods]]\nmodId=\"x\"\nversion=\"1.0\"\ndescription='''\nOld\n'''\n\n[[dependencies.x]]\nmodId=\"forge\"\nmandatory=true\nversionRange=\"[47,)\"\n";
        assert_eq!(toml_get(t, "version"), "1.0");
        assert_eq!(toml_get(t, "description"), "Old");
        let u = toml_set(t, "version", "2.0");
        let u = toml_set(&u, "displayName", "X Mod");
        let u = toml_set(&u, "description", "New");
        assert!(u.contains("modLoader=\"javafml\" # keep"));
        assert!(u.contains("[[mods]]\ndisplayName=\"X Mod\"\nmodId=\"x\"\nversion=\"2.0\"\ndescription='''New'''"));
        assert!(u.contains("versionRange=\"[47,)\""));
        assert_eq!(toml_get_root(&u, "loaderVersion"), "[47,)");
        assert_eq!(dep_blocks(&u).len(), 1);
        assert_eq!(yml_set("name: a\nversion: 1\n", "version", "2"), "name: a\nversion: \"2\"\n");
        assert_eq!(yml_list("depend: [Vault, \"Essentials\"]\n", "depend"), vec!["Vault", "Essentials"]);
    }
}
