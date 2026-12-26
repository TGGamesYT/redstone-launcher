//! CurseForge files that can only be downloaded by hand. An author can switch
//! off downloads by other apps, and then CurseForge names no link for the
//! file at all. The file goes on a list, the user is offered its page, and
//! the Downloads folder is watched: when the file is there and finished (no
//! .crdownload or .part beside it, its size steady for one look, the size
//! and fingerprint CurseForge has for it) it is copied to where it was going.
//! Or the user points at it, wherever it ended up.

use crate::events::SharedEmitter;
use crate::Paths;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

#[derive(Clone, Debug)]
pub struct Item {
    pub key: String, pub project: u64, pub file: u64,
    pub file_name: Option<String>, pub title: Option<String>, pub page: String,
    /// `{ dir }` or `{ server, id, projectType }`.
    pub dest: Value,
    pub where_: Option<String>, pub state: String, pub error: Option<String>,
    pub length: Option<u64>, pub fingerprint: Option<u64>, pub at: i64,
}

pub struct Manual {
    paths: Paths,
    emit: SharedEmitter,
    items: Mutex<Vec<Item>>,
    watching: AtomicBool,
    seen: Mutex<HashMap<PathBuf, String>>,
}

pub fn downloads_dir() -> Option<PathBuf> { dirs::download_dir().or_else(|| dirs::home_dir().map(|h| h.join("Downloads"))) }

fn sig(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    Some(format!("{}:{:?}", m.len(), m.modified().ok()))
}

impl Manual {
    pub fn new(paths: Paths, emit: SharedEmitter) -> Arc<Self> {
        Arc::new(Manual { paths, emit, items: Default::default(), watching: AtomicBool::new(false), seen: Default::default() })
    }

    pub fn list(&self) -> Value {
        json!(self.items.lock().iter().map(|i| json!({
            "key": i.key, "title": i.title, "fileName": i.file_name, "page": i.page, "state": i.state,
            "where": i.where_, "error": i.error, "size": i.length,
        })).collect::<Vec<_>>())
    }
    fn tell(&self) { self.emit.emit("curse-manual", self.list()); }

    /// Puts a file on the list (once) and starts watching Downloads.
    pub async fn queue(self: &Arc<Self>, project: u64, file: u64, file_name: Option<String>, title: Option<String>, dest: Value, where_: Option<String>) -> String {
        let d = if dest["dir"].is_string() { crate::ipc::s(&dest["dir"]) } else { format!("{}{}/{}", if dest["server"] == true { "s" } else { "i" }, crate::ipc::s(&dest["id"]), crate::ipc::s(&dest["projectType"])) };
        let key = format!("{project}:{file}:{d}");
        if self.items.lock().iter().any(|i| i.key == key && i.state == "waiting") { return key; }
        let mut item = Item { key: key.clone(), project, file, file_name, title, page: String::new(), dest, where_, state: "waiting".into(),
            error: None, length: None, fingerprint: None, at: crate::profiles::now_ms() };
        // What CurseForge knows: the name to look for, its size and
        // fingerprint to be sure, and the page to send the user to.
        if let Some(files) = crate::curseforge::get(&format!("/files?projectID={project}")).await {
            if let Some(f) = files["data"].as_array().into_iter().flatten().find(|f| f["id"].as_u64() == Some(file)) {
                item.file_name = f["fileName"].as_str().map(String::from).or(item.file_name);
                item.length = f["fileLength"].as_u64();
                item.fingerprint = f["fileFingerprint"].as_u64();
            }
        }
        if let Some(m) = crate::curseforge::get(&format!("/mods?modId={project}")).await {
            let m = &m["data"];
            if item.title.is_none() { item.title = m["name"].as_str().map(String::from); }
            if let Some(site) = m.pointer("/links/websiteUrl").and_then(|v| v.as_str()) { item.page = format!("{}/download/{file}", site.trim_end_matches('/')); }
        }
        if item.page.is_empty() { item.page = format!("https://www.curseforge.com/projects/{project}"); }
        if item.title.is_none() { item.title = Some(item.file_name.clone().unwrap_or_else(|| format!("CurseForge file {file}"))); }
        {
            let mut l = self.items.lock();
            l.retain(|i| i.key != key);
            l.push(item);
        }
        self.tell();
        self.watch();
        key
    }

    pub fn get(&self, key: &str) -> Option<Item> { self.items.lock().iter().find(|i| i.key == key).cloned() }

    fn dest_dir(&self, dest: &Value) -> PathBuf {
        if let Some(d) = dest["dir"].as_str() { return PathBuf::from(d); }
        let server = dest["server"] == true;
        let id = crate::ipc::s(&dest["id"]);
        let base = if server { self.paths.data.join("servers").join(&id) } else {
            crate::profiles::get(&self.paths, &id).map(|p| crate::profiles::root_of(&self.paths, &p)).unwrap_or_else(|| self.paths.instance_root(&id, None))
        };
        let kind = dest["projectType"].as_str().unwrap_or("mod");
        base.join(crate::modrinth::folder_for(kind, server).unwrap_or("mods"))
    }

    /// Is this the file CurseForge has? By size, then fingerprint.
    pub fn is_the_file(item: &Item, f: &Path) -> bool {
        let Ok(m) = std::fs::metadata(f) else { return false };
        if item.length.map(|l| l != m.len()).unwrap_or(false) { return false; }
        match item.fingerprint {
            Some(fp) => std::fs::read(f).map(|b| crate::content::fingerprint(&b) as u64 == fp).unwrap_or(false),
            None => true,
        }
    }

    /// Copies (or for a world, unpacks) the file to where it was going.
    pub fn install(&self, key: &str, src: &Path) -> anyhow::Result<()> {
        let item = self.get(key).ok_or_else(|| anyhow::anyhow!("Nothing waiting"))?;
        let dest = &item.dest;
        let kind = dest["projectType"].as_str().unwrap_or("mod").to_string();
        let server = dest["server"] == true;
        if kind == "world" && !server && dest["dir"].is_null() {
            let id = crate::ipc::s(&dest["id"]);
            let root = crate::profiles::get(&self.paths, &id).map(|p| crate::profiles::root_of(&self.paths, &p)).unwrap_or_else(|| self.paths.instance_root(&id, None));
            crate::local::unzip_world(src, &root.join("saves"))?;
        } else {
            let dir = self.dest_dir(dest);
            std::fs::create_dir_all(&dir)?;
            let name = item.file_name.clone().unwrap_or_else(|| src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            std::fs::copy(src, dir.join(&name))?;
            if dest["dir"].is_null() && (kind == "mod" || kind == "plugin") { crate::content::replace_same_mod_id(&dir, &name); }
        }
        if let Some(i) = self.items.lock().iter_mut().find(|i| i.key == key) { i.state = "done".into(); i.error = None; }
        self.tell();
        if !dest["id"].is_null() { self.emit.emit("mods-changed", json!({ "type": if server { "server" } else { "instance" }, "id": dest["id"] })); }
        Ok(())
    }

    pub fn skip(&self, key: &str) {
        if let Some(i) = self.items.lock().iter_mut().find(|i| i.key == key) { i.state = "skipped".into(); }
        self.tell();
    }
    pub fn clear(&self) { self.items.lock().retain(|i| i.state == "waiting"); self.tell(); }

    /// Every second and a half while something is waiting.
    fn watch(self: &Arc<Self>) {
        if self.watching.swap(true, Ordering::SeqCst) { return; }
        let me = self.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
                let waiting: Vec<Item> = me.items.lock().iter().filter(|i| i.state == "waiting" && i.file_name.is_some()).cloned().collect();
                if waiting.is_empty() { me.watching.store(false, Ordering::SeqCst); me.seen.lock().clear(); return; }
                let Some(dir) = downloads_dir() else { continue };
                let names: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
                let busy_re = regex::Regex::new(r"(?i)\.(crdownload|part|download|opdownload|tmp)$").unwrap();
                let busy: std::collections::HashSet<String> = names.iter().filter(|n| busy_re.is_match(n)).map(|n| busy_re.replace(n, "").into_owned()).collect();
                for item in waiting {
                    let fname = item.file_name.clone().unwrap();
                    let (base, ext) = match fname.rfind('.') { Some(i) if i > 0 => (&fname[..i], &fname[i..]), _ => (fname.as_str(), "") };
                    let re = regex::Regex::new(&format!(r"(?i)^{}(?: \(\d+\))?{}$", regex::escape(base), regex::escape(ext))).unwrap();
                    for n in names.iter().filter(|n| re.is_match(n)) {
                        if busy.contains(n) { continue; }
                        let full = dir.join(n);
                        let Some(s) = sig(&full) else { continue };
                        // Unchanged since the last look: finished being written.
                        let was = me.seen.lock().insert(full.clone(), s.clone());
                        if was.as_deref() != Some(s.as_str()) { continue; }
                        if !Manual::is_the_file(&item, &full) { continue; }
                        if let Err(e) = me.install(&item.key, &full) {
                            if let Some(i) = me.items.lock().iter_mut().find(|i| i.key == item.key) { i.error = Some(e.to_string()); }
                            me.tell();
                        }
                        break;
                    }
                }
            }
        });
    }
}
