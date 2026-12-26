//! Launcher plugins: folders in `<data>/plugins` with a plugin.json, checked
//! the same way the Electron launcher checks them (backend/plugins.js), their
//! style sheets added to every page, turned on and off, installed and removed.
//!
//! A plugin's script (its "updaters") runs in a hidden webview the app makes
//! for it (ui::Ui::plugin_start): no Tauri commands, no network but the
//! launcher's own scheme, through which it can only register updaters,
//! report results, and fetch from the hosts its plugin.json lists. An
//! updater's check() returns a DECISION -- a version, a loader, a loader
//! version -- which is checked here and carried out by the launcher itself.
//! Where the app cannot make such a webview (the phone), a plugin with a
//! script loads its styles and says plainly that its script is not run.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_STYLES: u64 = 512 * 1024;
const MAX_SCRIPT: u64 = 256 * 1024;
pub const SCHEDULES: [&str; 5] = ["launch", "startup", "daily", "hours", "time"];
const OPTION_TYPES: [&str; 4] = ["text", "number", "toggle", "select"];

fn id_ok(s: &str) -> bool {
    let b = s.as_bytes();
    !b.is_empty() && b.len() <= 40 && (b[0].is_ascii_lowercase() || b[0].is_ascii_digit())
        && b.iter().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || *c == b'-')
}

fn host_ok(h: &str) -> bool {
    let Some((head, tld)) = h.rsplit_once('.') else { return false };
    !head.is_empty() && head.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')
        && tld.len() >= 2 && tld.chars().all(|c| c.is_ascii_alphabetic())
}

fn read_small(file: &Path, max: u64) -> Result<String> {
    let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let md = std::fs::metadata(file)?;
    if !md.is_file() { bail!("{name} is not a file"); }
    if md.len() > max { bail!("{name} is larger than {} KB", max / 1024); }
    Ok(std::fs::read_to_string(file)?)
}

/// A file the manifest names, inside the plugin's own folder and nowhere else.
pub fn inside(dir: &Path, rel: &str) -> Result<PathBuf> {
    let p = Path::new(rel);
    if rel.is_empty() || p.is_absolute() || p.has_root() { bail!("bad file name {:?}", rel); }
    if p.components().any(|c| matches!(c, Component::ParentDir | Component::Prefix(_))) { bail!("{rel} is outside the plugin's folder"); }
    Ok(dir.join(p))
}

#[derive(Clone, Debug)]
pub struct Manifest {
    pub id: String, pub name: String, pub version: String, pub description: String, pub author: String,
    pub styles: Vec<String>, pub script: Option<String>, pub hosts: Vec<String>,
}

fn cut(v: &Value, n: usize) -> String {
    let s = match v { Value::String(s) => s.clone(), Value::Null => String::new(), o => o.to_string() };
    s.chars().take(n).collect()
}

/// plugin.json, checked. The error says what to change.
pub fn read_manifest(dir: &Path) -> Result<Manifest> {
    let file = dir.join("plugin.json");
    if !file.exists() { bail!("no plugin.json"); }
    let m: Value = read_small(&file, MAX_MANIFEST).and_then(|t| Ok(serde_json::from_str(&t)?)).map_err(|e| anyhow!("plugin.json: {e}"))?;
    if !m.is_object() { bail!("plugin.json is not an object"); }
    let id = match &m["id"] { Value::String(s) => s.clone(), Value::Null => String::new(), o => o.to_string() };
    if !id_ok(&id) { bail!("id must be 1-40 lowercase letters, digits and dashes"); }
    if !m["name"].as_str().map(|s| !s.is_empty()).unwrap_or(false) { bail!("name is missing"); }
    let styles: Vec<String> = match &m["styles"] {
        Value::Null => vec![],
        Value::Array(a) => a.iter().map(|x| x.as_str().map(String::from).unwrap_or_else(|| x.to_string())).collect(),
        o => vec![o.as_str().map(String::from).unwrap_or_else(|| o.to_string())],
    };
    for s in &styles {
        if !s.to_lowercase().ends_with(".css") { bail!("{s}: styles must be .css files"); }
        inside(dir, s)?;
    }
    let script = match &m["script"] {
        Value::Null => None,
        v => {
            let s = v.as_str().map(String::from).unwrap_or_else(|| v.to_string());
            if !s.to_lowercase().ends_with(".js") { bail!("script must be a .js file"); }
            inside(dir, &s)?;
            Some(s)
        }
    };
    let hosts = match &m["permissions"]["hosts"] { Value::Null => vec![], v => v.as_array().cloned().unwrap_or_else(|| vec![Value::Bool(false)]) };
    if hosts.iter().any(|h| !h.as_str().map(host_ok).unwrap_or(false)) {
        bail!("permissions.hosts must be a list of host names, like api.example.com");
    }
    Ok(Manifest {
        id,
        name: cut(&m["name"], 80),
        version: cut(&m["version"], 32),
        description: cut(&m["description"], 500),
        author: cut(&m["author"], 80),
        styles, script,
        hosts: hosts.iter().filter_map(|h| h.as_str()).map(|h| h.to_lowercase()).collect(),
    })
}

struct Plugin { folder: String, dir: PathBuf, manifest: Option<Manifest>, enabled: bool, error: Option<String>, styles: String, script: Option<String>, updaters: Vec<Value> }

type Waiting = tokio::sync::oneshot::Sender<std::result::Result<Value, String>>;

pub struct Plugins {
    pub dir: PathBuf,
    list: parking_lot::Mutex<Vec<Plugin>>,
    /// Whether this app can run a plugin's script at all.
    pub scripts: std::sync::atomic::AtomicBool,
    pending: parking_lot::Mutex<std::collections::HashMap<u64, (String, Waiting)>>,
    seq: std::sync::atomic::AtomicU64,
    /// On a phone a plugin's script runs in a sandboxed frame of the
    /// launcher's page, not a webview of its own, so it is known by an
    /// unguessable token in its address: token -> plugin id.
    tokens: parking_lot::Mutex<std::collections::HashMap<String, String>>,
}

impl Plugins {
    /// A fresh token for a plugin's frame (any older one for it is dropped).
    pub fn new_token(&self, id: &str) -> String {
        use rand::RngCore;
        let mut b = [0u8; 24];
        rand::thread_rng().fill_bytes(&mut b);
        let tok = hex::encode(b);
        let mut m = self.tokens.lock();
        m.retain(|_, v| v != id);
        m.insert(tok.clone(), id.to_string());
        tok
    }
    pub fn token_owner(&self, token: &str) -> Option<String> { self.tokens.lock().get(token).cloned() }
    pub fn token_of(&self, id: &str) -> Option<String> { self.tokens.lock().iter().find(|(_, v)| *v == id).map(|(k, _)| k.clone()) }
    pub fn drop_tokens(&self) { self.tokens.lock().clear(); }
    /// The running frames, for a page that starts after they were started.
    pub fn hosts(&self) -> Vec<(String, String)> { self.tokens.lock().iter().map(|(k, v)| (v.clone(), k.clone())).collect() }

    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Plugins { dir, list: parking_lot::Mutex::new(vec![]), scripts: Default::default(), pending: Default::default(), seq: Default::default(), tokens: Default::default() }
    }

    /// Reads every plugin folder again. `disabled` are the ids turned off.
    pub fn load(&self, disabled: &[String]) {
        let can_run = self.scripts.load(std::sync::atomic::Ordering::SeqCst);
        let mut out: Vec<Plugin> = vec![];
        let mut entries: Vec<_> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let dir = e.path();
            let folder = e.file_name().to_string_lossy().into_owned();
            let mut p = Plugin { folder, dir: dir.clone(), manifest: None, enabled: false, error: None, styles: String::new(), script: None, updaters: vec![] };
            match read_manifest(&dir) {
                Ok(m) if out.iter().any(|q| q.manifest.as_ref().map(|x| x.id == m.id).unwrap_or(false)) => {
                    p.error = Some(format!("another plugin already has the id \"{}\"", m.id));
                }
                Ok(m) => {
                    p.enabled = !disabled.contains(&m.id);
                    if p.enabled {
                        let css: Result<Vec<String>> = m.styles.iter().map(|s| Ok(format!("/* {}: {} */\n{}", m.id, s, read_small(&inside(&dir, s)?, MAX_STYLES)?))).collect();
                        match css { Ok(c) => p.styles = c.join("\n"), Err(e) => p.error = Some(e.to_string()) }
                        if let Some(sc) = &m.script {
                            if !can_run {
                                if p.error.is_none() { p.error = Some("This version of the launcher does not run plugin scripts; only its styles are used.".into()); }
                            } else {
                                match inside(&dir, sc).and_then(|f| read_small(&f, MAX_SCRIPT)) { Ok(code) => p.script = Some(code), Err(e) => p.error = Some(e.to_string()) }
                            }
                        }
                    }
                    p.manifest = Some(m);
                }
                Err(e) => p.error = Some(e.to_string()),
            }
            out.push(p);
        }
        *self.list.lock() = out;
    }

    pub fn styles(&self) -> String {
        self.list.lock().iter().filter(|p| p.enabled && !p.styles.is_empty()).map(|p| p.styles.clone()).collect::<Vec<_>>().join("\n")
    }

    pub fn list(&self) -> Value {
        json!(self.list.lock().iter().map(|p| {
            let m = p.manifest.as_ref();
            json!({
                "id": m.map(|m| m.id.clone()), "folder": p.folder,
                "name": m.map(|m| m.name.clone()).unwrap_or_else(|| p.folder.clone()),
                "version": m.map(|m| m.version.clone()).unwrap_or_default(),
                "description": m.map(|m| m.description.clone()).unwrap_or_default(),
                "author": m.map(|m| m.author.clone()).unwrap_or_default(),
                "hosts": m.map(|m| m.hosts.clone()).unwrap_or_default(),
                "hasStyles": m.map(|m| !m.styles.is_empty()).unwrap_or(false),
                "hasScript": m.map(|m| m.script.is_some()).unwrap_or(false),
                "enabled": p.enabled, "error": p.error, "updaters": p.updaters,
            })
        }).collect::<Vec<_>>())
    }

    /// Copies a plugin folder in after checking its plugin.json. Nothing in it
    /// is run by installing it.
    pub fn install(&self, from: &Path) -> Result<String> {
        let m = read_manifest(from)?;
        let dest = self.dir.join(&m.id);
        if std::fs::canonicalize(from).ok() == std::fs::canonicalize(&dest).ok() && dest.exists() { return Ok(m.id); }
        let _ = std::fs::remove_dir_all(&dest);
        copy_dir(from, &dest)?;
        Ok(m.id)
    }

    /// The enabled plugins with a script to run, as (id, code).
    pub fn scripts_to_run(&self) -> Vec<(String, String)> {
        self.list.lock().iter().filter(|p| p.enabled).filter_map(|p| Some((p.manifest.as_ref()?.id.clone(), p.script.clone()?))).collect()
    }
    /// A plugin's script, wrapped so a throw at the top level is reported.
    pub fn wrapped_script(&self, id: &str) -> Option<String> {
        let code = self.list.lock().iter().find(|p| p.enabled && p.manifest.as_ref().map(|m| m.id == id).unwrap_or(false))?.script.clone()?;
        Some(format!("(()=>{{try{{{code}\n}}catch(e){{launcher._failed(String(e&&e.stack||e))}}}})();"))
    }
    pub fn hosts_of(&self, id: &str) -> Vec<String> {
        self.list.lock().iter().find_map(|p| p.manifest.as_ref().filter(|m| m.id == id).map(|m| m.hosts.clone())).unwrap_or_default()
    }
    pub fn name_of(&self, id: &str) -> String {
        self.list.lock().iter().find_map(|p| p.manifest.as_ref().filter(|m| m.id == id).map(|m| m.name.clone())).unwrap_or_default()
    }
    fn with<R>(&self, id: &str, f: impl FnOnce(&mut Plugin) -> R) -> Option<R> {
        self.list.lock().iter_mut().find(|p| p.manifest.as_ref().map(|m| m.id == id).unwrap_or(false)).map(f)
    }
    /// An updater the plugin's script declared.
    pub fn register(&self, id: &str, raw: &Value) -> std::result::Result<(), String> {
        let r = clean_updater(raw).map_err(|e| e.to_string());
        self.with(id, |p| match &r {
            Ok(u) => { let uid = u["id"].clone(); match p.updaters.iter().position(|x| x["id"] == uid) { Some(i) => p.updaters[i] = u.clone(), None => p.updaters.push(u.clone()) } }
            Err(e) => p.error = Some(e.clone()),
        });
        r.map(|_| ())
    }
    pub fn failed(&self, id: &str, msg: &str) { self.with(id, |p| p.error = Some(msg.chars().take(500).collect())); }
    pub fn updater(&self, id: &str, uid: &str) -> Option<(Value, bool)> {
        self.list.lock().iter().find(|p| p.manifest.as_ref().map(|m| m.id == id).unwrap_or(false)).map(|p| (p.updaters.iter().find(|u| u["id"] == uid).cloned().unwrap_or(Value::Null), p.enabled))
    }
    /// A check asked for: its number, and where its answer arrives.
    pub fn expect(&self, id: &str) -> (u64, tokio::sync::oneshot::Receiver<std::result::Result<Value, String>>) {
        let n = self.seq.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
        let (tx, rx) = tokio::sync::oneshot::channel();
        self.pending.lock().insert(n, (id.to_string(), tx));
        (n, rx)
    }
    pub fn forget(&self, n: u64) { self.pending.lock().remove(&n); }
    /// A check's answer, from the plugin that was asked and no other.
    pub fn answer(&self, id: &str, msg: &Value) {
        let Some(n) = msg["id"].as_u64() else { return };
        let mut pend = self.pending.lock();
        if pend.get(&n).map(|w| w.0 != id).unwrap_or(true) { return; }
        let (_, tx) = pend.remove(&n).unwrap();
        let _ = tx.send(if msg["ok"] == true { Ok(msg["value"].clone()) } else { Err(msg["error"].as_str().filter(|e| !e.is_empty()).unwrap_or("the check failed").to_string()) });
    }

    /// The folder of the plugin with this id, or this folder name.
    pub fn folder_of(&self, id: &str, folder: &str) -> Option<PathBuf> {
        self.list.lock().iter().find(|p| (!id.is_empty() && p.manifest.as_ref().map(|m| m.id == id).unwrap_or(false)) || (!folder.is_empty() && p.manifest.is_none() && p.folder == folder))
            .map(|p| p.dir.clone())
    }
}

/// The empty page a plugin's script runs in. Nothing loads from anywhere but
/// the page's own scheme, and the script's only way out is `launcher`.
pub const HOST_HTML: &str = "<!doctype html><html><head><meta charset=\"utf-8\">\
<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; script-src 'self' 'unsafe-eval'; connect-src 'self'\">\
<title>plugin</title><script src=\"shim.js\"></script><script src=\"plugin.js\"></script></head><body></body></html>";
pub const HOST_CSP: &str = "default-src 'none'; script-src 'self' 'unsafe-eval'; connect-src 'self'";

/// A plugin's script on a phone, where there is no webview of its own to run
/// it in: a Web Worker the launcher's page starts (shell.js). A worker gets
/// none of the app's injected scripts, and this takes its own ways out away
/// before the script runs -- fetch, XMLHttpRequest, sockets, importScripts,
/// further workers -- so its one way out is a message to the page, which
/// hands it to the backend under this plugin's name (plugins:workerMessage),
/// the same checks as the desktop's.
pub const WORKER_SHIM_JS: &str = r#"(() => {
  "use strict";
  const send = self.postMessage.bind(self);
  const pending = new Map();
  let seq = 0;
  const post = (what, body) => new Promise((resolve) => {
    const id = ++seq;
    pending.set(id, resolve);
    send({ id, what, body: typeof body === "string" ? body : JSON.stringify(body) });
  });
  for (const k of ["fetch", "XMLHttpRequest", "WebSocket", "EventSource", "importScripts", "Worker", "SharedWorker",
                   "WebTransport", "BroadcastChannel", "indexedDB", "caches", "Request", "navigator"]) {
    try { delete self[k]; } catch (e) { }
    try { Object.defineProperty(self, k, { value: undefined, writable: false, configurable: false }); } catch (e) { }
  }
  const checks = new Map();
  async function fetchText(url) {
    const r = await post("fetch", String(url));
    if (!r || r.error) throw new Error((r && r.error) || "no answer");
    if (!r.ok) throw new Error(`${url} answered ${r.status}`);
    return r.text;
  }
  async function fetchJSON(url) { return JSON.parse(await fetchText(url)); }
  const launcher = Object.freeze({
    addUpdater(def) {
      if (!def || typeof def.check !== "function") throw new Error("addUpdater needs a check() function");
      checks.set(String(def.id), def.check);
      const meta = {};
      for (const k of ["id", "name", "description", "targets", "schedules", "defaultSchedule", "options"]) {
        if (def[k] !== undefined) meta[k] = JSON.parse(JSON.stringify(def[k]));
      }
      post("register", meta);
    },
    fetchText, fetchJSON,
    _failed(msg) { post("failed", String(msg)); },
  });
  Object.defineProperty(self, "launcher", { value: launcher, writable: false, configurable: false });
  Object.defineProperty(self, "window", { value: self, writable: false, configurable: false });
  self.onmessage = async (e) => {
    const m = e.data || {};
    if (m.reply) { const r = pending.get(m.reply); if (r) { pending.delete(m.reply); r(m.value); } return; }
    if (!m.rlCheck) return;
    const { id, updater, ctx } = m.rlCheck;
    try {
      const fn = checks.get(updater);
      if (!fn) throw new Error(`no updater "${updater}"`);
      const value = await fn({ ...ctx, fetchText, fetchJSON });
      post("result", { id, ok: true, value: value == null ? null : JSON.parse(JSON.stringify(value)) });
    } catch (err) {
      post("result", { id, ok: false, error: String((err && err.message) || err) });
    }
  };
})();
"#;

/// `launcher`, the one thing a plugin's script is given: addUpdater,
/// fetchText and fetchJSON (through the launcher, to the plugin's own hosts),
/// and the launcher asking for a check (window.__rlCheck).
pub const SHIM_JS: &str = r#"(() => {
  "use strict";
  const post = (what, body) => fetch(what, { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body) });
  const checks = new Map();
  async function fetchText(url) {
    const r = await (await post("fetch", String(url))).json();
    if (r.error) throw new Error(r.error);
    if (!r.ok) throw new Error(`${url} answered ${r.status}`);
    return r.text;
  }
  async function fetchJSON(url) { return JSON.parse(await fetchText(url)); }
  const launcher = Object.freeze({
    addUpdater(def) {
      if (!def || typeof def.check !== "function") throw new Error("addUpdater needs a check() function");
      checks.set(String(def.id), def.check);
      const meta = {};
      for (const k of ["id", "name", "description", "targets", "schedules", "defaultSchedule", "options"]) {
        if (def[k] !== undefined) meta[k] = JSON.parse(JSON.stringify(def[k]));
      }
      post("register", meta);
    },
    fetchText, fetchJSON,
    _failed(msg) { post("failed", String(msg)); },
  });
  Object.defineProperty(window, "launcher", { value: launcher, writable: false, configurable: false });
  Object.defineProperty(window, "__rlCheck", { writable: false, configurable: false, value: async ({ id, updater, ctx }) => {
    try {
      const fn = checks.get(updater);
      if (!fn) throw new Error(`no updater "${updater}"`);
      const value = await fn({ ...ctx, fetchText, fetchJSON });
      post("result", { id, ok: true, value: value == null ? null : JSON.parse(JSON.stringify(value)) });
    } catch (e) {
      post("result", { id, ok: false, error: String((e && e.message) || e) });
    }
  } });
})();
"#;

/// An updater as a script declared it, cut down to plain data.
pub fn clean_updater(u: &Value) -> Result<Value> {
    if !u.is_object() { bail!("addUpdater needs an object"); }
    let uid = cut(&u["id"], 1000);
    if !id_ok(&uid) { bail!("an updater's id must be 1-40 lowercase letters, digits and dashes"); }
    let targets: Vec<String> = match u["targets"].as_array() { Some(a) => a.iter().filter_map(|t| t.as_str()).filter(|t| *t == "instance" || *t == "server").map(String::from).collect(), None => vec!["instance".into(), "server".into()] };
    let schedules: Vec<String> = match u["schedules"].as_array() { Some(a) => a.iter().filter_map(|t| t.as_str()).filter(|t| SCHEDULES.contains(t)).map(String::from).collect(), None => SCHEDULES.iter().map(|x| x.to_string()).collect() };
    let opt_re = regex::Regex::new(r"^[A-Za-z][A-Za-z0-9_-]{0,39}$").unwrap();
    let mut options = vec![];
    for o in u["options"].as_array().into_iter().flatten().take(20) {
        let oid = if o.is_object() { cut(&o["id"], 1000) } else { String::new() };
        if !opt_re.is_match(&oid) { bail!("an option's id must be 1-40 letters, digits, _ and -, starting with a letter"); }
        let ty = o["type"].as_str().filter(|t| OPTION_TYPES.contains(t)).unwrap_or("text");
        let label = if crate::model_assets::truthy(&o["label"]) { cut(&o["label"], 80) } else { oid.chars().take(80).collect() };
        let mut out = json!({ "id": oid, "type": ty, "label": label, "hint": cut(&o["hint"], 300) });
        if !o["placeholder"].is_null() { out["placeholder"] = json!(cut(&o["placeholder"], 120)); }
        if let Some(d) = o.get("default") {
            out["default"] = match ty { "toggle" => json!(crate::model_assets::truthy(d)), "number" => json!(d.as_f64().or_else(|| d.as_str().and_then(|x| x.trim().parse().ok())).unwrap_or(f64::NAN)), _ => json!(crate::model_assets::st(d)) };
        }
        if ty == "select" {
            out["choices"] = json!(o["choices"].as_array().into_iter().flatten().take(50).map(|c| if c.is_object() {
                let v = crate::model_assets::st(&c["value"]);
                json!({ "value": v, "label": if crate::model_assets::truthy(&c["label"]) { crate::model_assets::st(&c["label"]) } else { v.clone() } })
            } else { let v = crate::model_assets::st(c); json!({ "value": v, "label": v }) }).collect::<Vec<_>>());
        }
        options.push(out);
    }
    let targets = if targets.is_empty() { vec!["instance".to_string(), "server".to_string()] } else { targets };
    let schedules = if schedules.is_empty() { vec!["daily".to_string()] } else { schedules };
    let def = u["defaultSchedule"].as_str().filter(|d| SCHEDULES.contains(d) && schedules.iter().any(|x| x == d)).map(String::from).unwrap_or_else(|| schedules[0].clone());
    Ok(json!({ "id": uid, "name": if crate::model_assets::truthy(&u["name"]) { cut(&u["name"], 80) } else { uid.chars().take(80).collect::<String>() },
        "description": cut(&u["description"], 500), "targets": targets, "schedules": schedules, "defaultSchedule": def, "options": options }))
}

pub fn loaders_for(kind: &str) -> &'static [&'static str] {
    if kind == "server" { &["vanilla", "paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge"] } else { &["vanilla", "fabric", "quilt", "forge", "neoforge"] }
}

/// What a check may come back with; a value that is not what it claims to
/// be refuses the whole decision.
pub fn validate_decision(d: &Value, kind: &str, ids: &std::collections::HashSet<String>) -> Result<Option<serde_json::Map<String, Value>>> {
    if d.is_null() { return Ok(None); }
    if !d.is_object() { bail!("check() must return an object or null"); }
    let mut out = serde_json::Map::new();
    if !d["version"].is_null() {
        let v = crate::model_assets::st(&d["version"]);
        if !ids.contains(&v) { bail!("\"{v}\" is not a Minecraft version"); }
        out.insert("version".into(), json!(v));
    }
    if !d["loader"].is_null() {
        let l = crate::model_assets::st(&d["loader"]).to_lowercase();
        if !loaders_for(kind).contains(&l.as_str()) { bail!("\"{l}\" is not a loader {} can run", if kind == "server" { "a server" } else { "an instance" }); }
        out.insert("loader".into(), json!(l));
    }
    if !d["loaderVersion"].is_null() {
        let lv = crate::model_assets::st(&d["loaderVersion"]);
        if !lv.is_empty() && !regex::Regex::new(r"^[A-Za-z0-9][A-Za-z0-9.+_-]{0,63}$").unwrap().is_match(&lv) { bail!("\"{lv}\" is not a loader version"); }
        out.insert("loaderVersion".into(), json!(lv));
    }
    Ok((!out.is_empty()).then_some(out))
}

/// Whether an updater is due, for this event. `last` is when it last ran (ms).
pub fn is_due(cfg: &Value, last: Option<i64>, now: i64, event: &str) -> bool {
    let sch = cfg["schedule"].as_str().unwrap_or("");
    match sch {
        "launch" => return event == "launch",
        "startup" => return event == "startup",
        _ => {}
    }
    if event != "tick" && event != "startup" { return false; }
    let last = last.filter(|l| *l != 0);
    match sch {
        "daily" => last.map(|l| now - l >= 24 * 3_600_000).unwrap_or(true),
        "hours" => {
            let h = cfg["hours"].as_f64().or_else(|| cfg["hours"].as_str().and_then(|x| x.trim().parse().ok())).filter(|h: &f64| *h != 0.0 && h.is_finite()).unwrap_or(6.0).clamp(1.0, 24.0 * 7.0);
            last.map(|l| (now - l) as f64 >= h * 3_600_000.0).unwrap_or(true)
        }
        "time" => {
            let Some(c) = regex::Regex::new(r"^(\d{1,2}):(\d{2})$").unwrap().captures(cfg["time"].as_str().unwrap_or("")) else { return false };
            use chrono::TimeZone;
            let Some(today) = chrono::Local.timestamp_millis_opt(now).single() else { return false };
            let (h, m): (u32, u32) = (c[1].parse().unwrap_or(99), c[2].parse().unwrap_or(99));
            let Some(at) = today.date_naive().and_hms_opt(h.min(23), m.min(59), 0).and_then(|t| chrono::Local.from_local_datetime(&t).earliest()) else { return false };
            let at = at.timestamp_millis();
            now >= at && last.map(|l| l < at).unwrap_or(true)
        }
        _ => false,
    }
}

fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    std::fs::create_dir_all(to)?;
    for e in std::fs::read_dir(from)? {
        let e = e?;
        let name = e.file_name();
        if name == "node_modules" || name == ".git" { continue; }
        let t = e.file_type()?;
        if t.is_dir() { copy_dir(&e.path(), &to.join(&name))?; } else if t.is_file() { std::fs::copy(e.path(), to.join(&name))?; }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn updater_rules() {
        let u = clean_updater(&json!({ "id": "latest", "targets": ["instance", "bogus"], "schedules": ["daily", "nope"], "options": [{ "id": "channel", "type": "select", "choices": ["a", { "value": "b" }] }] })).unwrap();
        assert_eq!(u["targets"], json!(["instance"]));
        assert_eq!(u["schedules"], json!(["daily"]));
        assert_eq!(u["defaultSchedule"], "daily");
        assert_eq!(u["options"][0]["choices"][1], json!({ "value": "b", "label": "b" }));
        assert!(clean_updater(&json!({ "id": "Bad" })).is_err());
        let ids: std::collections::HashSet<String> = ["1.21.4".to_string()].into_iter().collect();
        assert_eq!(validate_decision(&json!({ "version": "1.21.4", "loader": "Fabric" }), "instance", &ids).unwrap().unwrap()["loader"], "fabric");
        assert!(validate_decision(&json!({ "version": "9.9" }), "instance", &ids).is_err());
        assert!(validate_decision(&json!({ "loader": "paper" }), "instance", &ids).is_err());
        assert!(validate_decision(&json!({ "loaderVersion": "../x" }), "server", &ids).is_err());
        assert!(validate_decision(&Value::Null, "server", &ids).unwrap().is_none());
        let day = 24 * 3_600_000;
        assert!(is_due(&json!({ "schedule": "daily" }), None, day * 10, "tick"));
        assert!(!is_due(&json!({ "schedule": "daily" }), Some(day * 10 - 5), day * 10, "tick"));
        assert!(!is_due(&json!({ "schedule": "daily" }), None, day, "launch"));
        assert!(is_due(&json!({ "schedule": "launch" }), None, day, "launch"));
        assert!(is_due(&json!({ "schedule": "hours", "hours": "2" }), Some(0), 2 * 3_600_000, "tick"));
    }

    #[test]
    fn manifest_rules() {
        let d = std::env::temp_dir().join(format!("rl-plug-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("p")).unwrap();
        let w = |s: &str| std::fs::write(d.join("p/plugin.json"), s).unwrap();
        w(r#"{"id":"Bad","name":"x"}"#);
        assert!(read_manifest(&d.join("p")).unwrap_err().to_string().starts_with("id must"));
        w(r#"{"id":"ok","name":"x","styles":"../a.css"}"#);
        assert!(read_manifest(&d.join("p")).unwrap_err().to_string().contains("outside"));
        w(r#"{"id":"ok","name":"x","permissions":{"hosts":["http://a.com"]}}"#);
        assert!(read_manifest(&d.join("p")).is_err());
        w(r#"{"id":"ok","name":"Nice","styles":["a.css"],"permissions":{"hosts":["API.Example.com"]}}"#);
        std::fs::write(d.join("p/a.css"), "body{color:red}").unwrap();
        let m = read_manifest(&d.join("p")).unwrap();
        assert_eq!(m.hosts, vec!["api.example.com"]);
        let ps = Plugins::new(d.join("plugins"));
        assert_eq!(ps.install(&d.join("p")).unwrap(), "ok");
        ps.load(&[]);
        assert!(ps.styles().contains("/* ok: a.css */\nbody{color:red}"));
        ps.load(&["ok".into()]);
        assert_eq!(ps.styles(), "");
        let _ = std::fs::remove_dir_all(&d);
    }
}
