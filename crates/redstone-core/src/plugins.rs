//! Launcher plugins: folders in `<data>/plugins` with a plugin.json, checked
//! the same way the Electron launcher checks them (backend/plugins.js), their
//! style sheets added to every page, turned on and off, installed and removed.
//!
//! A plugin's script (its "updaters") ran in a hidden, sandboxed Electron
//! window. That sandbox is not built here yet, so a plugin with a script loads
//! its styles and says plainly that its script is not run.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Component, Path, PathBuf};

const MAX_MANIFEST: u64 = 64 * 1024;
const MAX_STYLES: u64 = 512 * 1024;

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

struct Plugin { folder: String, dir: PathBuf, manifest: Option<Manifest>, enabled: bool, error: Option<String>, styles: String }

pub struct Plugins {
    pub dir: PathBuf,
    list: parking_lot::Mutex<Vec<Plugin>>,
}

impl Plugins {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Plugins { dir, list: parking_lot::Mutex::new(vec![]) }
    }

    /// Reads every plugin folder again. `disabled` are the ids turned off.
    pub fn load(&self, disabled: &[String]) {
        let mut out: Vec<Plugin> = vec![];
        let mut entries: Vec<_> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten()
            .filter(|e| e.file_type().map(|t| t.is_dir()).unwrap_or(false)).collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let dir = e.path();
            let folder = e.file_name().to_string_lossy().into_owned();
            let mut p = Plugin { folder, dir: dir.clone(), manifest: None, enabled: false, error: None, styles: String::new() };
            match read_manifest(&dir) {
                Ok(m) if out.iter().any(|q| q.manifest.as_ref().map(|x| x.id == m.id).unwrap_or(false)) => {
                    p.error = Some(format!("another plugin already has the id \"{}\"", m.id));
                }
                Ok(m) => {
                    p.enabled = !disabled.contains(&m.id);
                    if p.enabled {
                        let css: Result<Vec<String>> = m.styles.iter().map(|s| Ok(format!("/* {}: {} */\n{}", m.id, s, read_small(&inside(&dir, s)?, MAX_STYLES)?))).collect();
                        match css { Ok(c) => p.styles = c.join("\n"), Err(e) => p.error = Some(e.to_string()) }
                        if m.script.is_some() && p.error.is_none() {
                            p.error = Some("This version of the launcher does not run plugin scripts yet; only its styles are used.".into());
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
                "enabled": p.enabled, "error": p.error, "updaters": [],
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

    /// The folder of the plugin with this id, or this folder name.
    pub fn folder_of(&self, id: &str, folder: &str) -> Option<PathBuf> {
        self.list.lock().iter().find(|p| (!id.is_empty() && p.manifest.as_ref().map(|m| m.id == id).unwrap_or(false)) || (!folder.is_empty() && p.manifest.is_none() && p.folder == folder))
            .map(|p| p.dir.clone())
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
