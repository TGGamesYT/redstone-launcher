//! Instances from other launchers. A zipped Prism Launcher / MultiMC
//! instance: instance.cfg (name, icon), mmc-pack.json (game and loader),
//! patches/*.json (Java agents it adds to the launch), and the game folder as
//! .minecraft/ or minecraft/, copied as it is. A pack like ModFest's is a few
//! files and the unsup agent, which installs the mods itself at every start,
//! so the agent is kept and attached at launch, as Prism does.

use crate::modpacks::Hooks;
use crate::{profiles, Paths};
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};

pub fn ini_values(text: &str) -> HashMap<String, String> {
    let re = regex::Regex::new(r"^\s*([^=#;\[]+?)\s*=\s*(.*)$").unwrap();
    let mut out = HashMap::new();
    for l in text.lines() {
        if let Some(c) = re.captures(l.trim_end_matches('\r')) { out.entry(c[1].to_string()).or_insert_with(|| c[2].to_string()); }
    }
    out
}

pub fn is_mmc_zip(p: &Path) -> bool {
    let Ok(f) = std::fs::File::open(p) else { return false };
    let Ok(z) = zip::ZipArchive::new(f) else { return false };
    let re = regex::Regex::new(r"(^|/)(instance\.cfg|mmc-pack\.json)$").unwrap();
    let found = z.file_names().any(|n| re.is_match(n));
    found
}

pub async fn import_mmc_zip(paths: &Paths, zip_path: &Path, hooks: &Hooks) -> Result<Value> {
    let (paths, zip_path, on) = (paths.clone(), zip_path.to_path_buf(), hooks.on_progress.clone());
    tokio::task::spawn_blocking(move || -> Result<Value> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&zip_path)?)?;
        let names: Vec<String> = z.file_names().map(String::from).collect();
        let pick = |re: &str| { let r = regex::Regex::new(re).unwrap(); names.iter().find(|n| r.is_match(n)).cloned() };
        let cfg_entry = pick(r"(^|/)mmc-pack\.json$").or_else(|| pick(r"(^|/)instance\.cfg$")).ok_or_else(|| anyhow!("Not a Prism or MultiMC instance"))?;
        let root = cfg_entry[..cfg_entry.rfind('/').map(|i| i + 1).unwrap_or(0)].to_string();
        let mut read = |rel: &str| -> Option<Vec<u8>> { let mut e = z.by_name(&format!("{root}{rel}")).ok()?; let mut b = vec![]; e.read_to_end(&mut b).ok()?; Some(b) };
        let cfg = ini_values(&String::from_utf8_lossy(&read("instance.cfg").unwrap_or_default()));
        let pack: Value = serde_json::from_slice(&read("mmc-pack.json").unwrap_or_default()).unwrap_or(json!({}));
        let comps = pack["components"].as_array().cloned().unwrap_or_default();
        let comp = |uid: &str| comps.iter().find(|c| c["uid"] == uid).cloned();
        let mc = comp("net.minecraft").and_then(|c| c["version"].as_str().map(String::from)).ok_or_else(|| anyhow!("The instance does not say which Minecraft version it is (mmc-pack.json)"))?;
        let (mut loader, mut loader_version) = ("vanilla".to_string(), String::new());
        for (uid, id) in [("net.fabricmc.fabric-loader", "fabric"), ("org.quiltmc.quilt-loader", "quilt"), ("net.neoforged", "neoforge"), ("net.minecraftforge", "forge")] {
            if let Some(c) = comp(uid) { loader = id.into(); loader_version = c["version"].as_str().unwrap_or("").into(); break; }
        }
        let mut agents = vec![];
        for n in names.iter().filter(|n| n.starts_with(&format!("{root}patches/")) && n.ends_with(".json")) {
            let Some(b) = read(&n[root.len()..]) else { continue };
            let Ok(j) = serde_json::from_slice::<Value>(&b) else { continue };
            for a in j["+agents"].as_array().into_iter().flatten() {
                if let Some(nm) = a["name"].as_str() {
                    agents.push(json!({ "name": nm, "url": a["url"].as_str().unwrap_or("https://repo1.maven.org/maven2"), "from": if j["name"].is_null() { j["uid"].clone() } else { j["name"].clone() } }));
                }
            }
        }
        let game_root = [".minecraft/", "minecraft/"].iter().map(|d| format!("{root}{d}")).find(|d| names.iter().any(|n| n.starts_with(d.as_str())));
        let unsup = game_root.as_ref().and_then(|g| read(&format!("{}unsup.ini", &g[root.len()..]))).map(|b| ini_values(&String::from_utf8_lossy(&b)));
        let stem = zip_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = cfg.get("name").cloned().or_else(|| unsup.as_ref().and_then(|u| u.get("modpack_name").cloned())).filter(|n| !n.trim().is_empty())
            .unwrap_or(if stem.is_empty() { "Imported instance".into() } else { stem }).trim().to_string();
        let icon = cfg.get("iconKey").and_then(|k| read(&format!("{k}.png"))).map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b)));
        let id = profiles::unique_id(&paths, &name);
        let folder = paths.clients().join(&id);
        std::fs::create_dir_all(&folder)?;
        if let Some(g) = &game_root {
            let files: Vec<String> = names.iter().filter(|n| n.starts_with(g.as_str()) && !n.ends_with('/')).cloned().collect();
            for (i, n) in files.iter().enumerate() {
                let rel = &n[g.len()..];
                if let Some(dest) = crate::paths::inside(&folder, rel) {
                    let mut e = z.by_name(n)?;
                    let mut b = vec![];
                    e.read_to_end(&mut b)?;
                    if let Some(d) = dest.parent() { std::fs::create_dir_all(d)?; }
                    std::fs::write(dest, b)?;
                }
                if let Some(f) = &on { f(i + 1, files.len(), rel); }
            }
        }
        let mut p = json!({
            "id": id, "name": name, "version": mc, "loader": loader, "loaderVersion": loader_version, "icon": icon,
            "modpackIcon": icon, "modpackName": unsup.as_ref().and_then(|u| u.get("modpack_name").cloned()).unwrap_or(name.clone()),
            "importedFrom": "prism", "created": profiles::now_ms(), "lastUsed": profiles::now_ms(),
        });
        if !agents.is_empty() { p["agents"] = json!(agents); }
        if let Some(src) = unsup.as_ref().and_then(|u| u.get("source")) { p["unsup"] = json!({ "source": src, "format": unsup.as_ref().unwrap().get("source_format") }); }
        let mut list = profiles::load(&paths);
        list.push(p.clone());
        profiles::save(&paths, &list)?;
        Ok(p)
    }).await?
}

/// The -javaagent arguments for an instance's agents (Maven coordinates),
/// each fetched once from its repository and checked against its SHA-1.
pub async fn java_agent_args(data: &Path, profile: &Value, log: impl Fn(String)) -> Vec<String> {
    let mut out = vec![];
    for a in profile["agents"].as_array().into_iter().flatten() {
        let name = a["name"].as_str().unwrap_or("");
        let r: Result<PathBuf> = async {
            let parts: Vec<&str> = name.split(':').collect();
            let (Some(g), Some(art), Some(v)) = (parts.first(), parts.get(1), parts.get(2)) else { bail!("\"{name}\" is not a Maven name") };
            if g.is_empty() || art.is_empty() || v.is_empty() || format!("{art}{v}").contains(['/', '\\']) || format!("{art}{v}").contains("..") { bail!("\"{name}\" is not a Maven name"); }
            let rel = format!("{}/{art}/{v}/{art}-{v}.jar", g.replace('.', "/"));
            let dest = rel.split('/').fold(data.join("agents"), |p, s| p.join(s));
            if !dest.is_file() {
                let base = a["url"].as_str().unwrap_or("").trim_end_matches('/').to_string();
                if !base.to_lowercase().starts_with("https://") { bail!("{name}: its repository is not an https address"); }
                log(format!("[INFO] Fetching the Java agent {name} from {base}"));
                let want = crate::http::CLIENT.get(format!("{base}/{rel}.sha1")).send().await.ok().filter(|r| r.status().is_success());
                let want = match want { Some(r) => r.text().await.ok().and_then(|t| t.split_whitespace().next().map(|s| s.to_lowercase())), None => None };
                crate::http::download(&crate::http::Fetch { url: format!("{base}/{rel}"), dest: dest.clone(), sha1: want, size: None }).await
                    .map_err(|e| anyhow!("{name} could not be fetched or did not match its repository's checksum: {e}"))?;
            }
            Ok(dest)
        }.await;
        match r {
            Ok(d) => out.push(format!("-javaagent:{}", d.display())),
            Err(e) => log(format!("[WARN] The Java agent {name} could not be used: {e}")),
        }
    }
    out
}

// ── Finding other launchers on this computer ──
//
// Each keeps instances in a folder of per-instance folders with a small file
// naming the game and loader; the vanilla launcher has profiles instead, and
// Lunar plays every version out of one folder. Nothing is copied by looking.

fn exists(p: &Path) -> bool { p.exists() }

/// home, the per-user app data folder, and the config folder.
fn search_roots() -> (PathBuf, PathBuf, PathBuf) {
    let home = dirs::home_dir().unwrap_or_default();
    let app_data = if cfg!(windows) { std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| home.join("AppData").join("Roaming")) }
        else if cfg!(target_os = "macos") { home.join("Library").join("Application Support") } else { home.join(".local").join("share") };
    let cfg = if cfg!(target_os = "linux") { home.join(".config") } else { app_data.clone() };
    (home, app_data, cfg)
}

fn modrinth_app_roots() -> Vec<PathBuf> {
    let (home, app_data, _) = search_roots();
    let mut bases = vec![app_data, home.join(".local/share"), home.join(".var/app/com.modrinth.ModrinthApp/data"),
        home.join(".var/app/com.modrinth.ModrinthApp/config"), home.join("snap/modrinth-app/current/.local/share")];
    if cfg!(target_os = "macos") { bases.push(home.join("Library/Application Support")); }
    let mut out = vec![];
    if let Some(d) = std::env::var_os("THESEUS_CONFIG_DIR") { out.push(PathBuf::from(d)); }
    for b in bases { for id in ["ModrinthApp", "com.modrinth.theseus", "ModrinthAppDev"] { out.push(b.join(id)); } }
    out
}

fn modrinth_db_path() -> Option<PathBuf> {
    modrinth_app_roots().into_iter().flat_map(|r| ["app.db", "theseus.db", "data.db"].map(|n| r.join(n)))
        .find(|p| std::fs::metadata(p).map(|m| m.len() > 0).unwrap_or(false))
}

/// A throwaway copy of the Modrinth App's database (with its WAL, where the
/// newest rows live until a checkpoint), handed to `f`.
#[cfg(not(target_os = "android"))]
fn with_modrinth_db<T>(f: impl FnOnce(&rusqlite::Connection) -> Option<T>) -> Option<T> {
    let db = modrinth_db_path()?;
    let tmp = std::env::temp_dir().join(format!("mr-{}-{}.db", std::process::id(), profiles::now_ms()));
    let side = |p: &Path, ext: &str| PathBuf::from(format!("{}{ext}", p.display()));
    let r = (|| {
        std::fs::copy(&db, &tmp).ok()?;
        for ext in ["-wal", "-shm"] { if side(&db, ext).exists() { let _ = std::fs::copy(side(&db, ext), side(&tmp, ext)); } }
        let c = rusqlite::Connection::open(&tmp).ok()?;
        f(&c)
    })();
    for p in [tmp.clone(), side(&tmp, "-wal"), side(&tmp, "-shm")] { let _ = std::fs::remove_file(p); }
    r
}
#[cfg(target_os = "android")]
fn with_modrinth_db<T>(_f: impl FnOnce(&()) -> Option<T>) -> Option<T> { None }

#[cfg(not(target_os = "android"))]
fn table_exists(c: &rusqlite::Connection, name: &str) -> bool {
    c.query_row("SELECT name FROM sqlite_master WHERE type='table' AND name=?1", [name], |_| Ok(())).is_ok()
}
#[cfg(not(target_os = "android"))]
fn columns(c: &rusqlite::Connection, table: &str) -> Vec<String> {
    let Ok(mut s) = c.prepare(&format!("PRAGMA table_info({table})")) else { return vec![] };
    s.query_map([], |r| r.get::<_, String>(1)).map(|i| i.flatten().collect()).unwrap_or_default()
}
/// Every row as name -> JSON value.
#[cfg(not(target_os = "android"))]
fn rows(c: &rusqlite::Connection, sql: &str) -> Vec<serde_json::Map<String, Value>> {
    let Ok(mut s) = c.prepare(sql) else { return vec![] };
    let names: Vec<String> = s.column_names().iter().map(|n| n.to_string()).collect();
    let Ok(mut q) = s.query([]) else { return vec![] };
    let mut out = vec![];
    while let Ok(Some(r)) = q.next() {
        let mut m = serde_json::Map::new();
        for (i, n) in names.iter().enumerate() {
            use rusqlite::types::ValueRef::*;
            let v = match r.get_ref(i) {
                Ok(Null) | Err(_) => Value::Null,
                Ok(Integer(x)) => json!(x),
                Ok(Real(x)) => json!(x),
                Ok(Text(t)) => json!(String::from_utf8_lossy(t)),
                Ok(Blob(b)) => json!({ "__blob": base64::engine::general_purpose::STANDARD.encode(b) }),
            };
            m.insert(n.clone(), v);
        }
        out.push(m);
    }
    out
}

fn modrinth_instance_dirs() -> Vec<PathBuf> {
    let Some(db) = modrinth_db_path() else { return vec![] };
    let mut out = vec![];
    #[cfg(not(target_os = "android"))]
    if let Some(custom) = with_modrinth_db(|c| {
        if !table_exists(c, "settings") || !columns(c, "settings").contains(&"custom_dir".to_string()) { return None; }
        c.query_row("SELECT custom_dir FROM settings WHERE custom_dir IS NOT NULL", [], |r| r.get::<_, String>(0)).ok()
    }) { out.push(PathBuf::from(custom).join("profiles")); }
    if let Some(d) = db.parent() { out.push(d.join("profiles")); }
    out.into_iter().filter(|p| p.exists()).collect()
}

fn lunar_roots() -> Vec<PathBuf> {
    let (home, app_data, _) = search_roots();
    let mut v = vec![home.join(".lunarclient"), app_data.join(".lunarclient"), home.join(".var/app/com.lunarclient.LunarClient/data/.lunarclient"), home.join(".var/app/com.lunarclient.LunarClient/.lunarclient")];
    v.dedup();
    v
}
fn lunar_root() -> Option<PathBuf> { lunar_roots().into_iter().find(|p| p.exists()) }

fn vanilla_dirs() -> Vec<PathBuf> {
    let (home, app_data, _) = search_roots();
    if cfg!(windows) { vec![app_data.join(".minecraft")] } else if cfg!(target_os = "macos") { vec![home.join("Library/Application Support/minecraft")] } else { vec![home.join(".minecraft")] }
}

/// Where each launcher keeps its instances, most likely first.
pub fn known_launcher_paths() -> Vec<(&'static str, Vec<PathBuf>)> {
    let (home, app_data, cfg) = search_roots();
    let mut modrinth = modrinth_instance_dirs();
    modrinth.extend([app_data.join("com.modrinth.theseus/profiles"), app_data.join("ModrinthApp/profiles"), home.join(".local/share/ModrinthApp/profiles"),
        home.join(".local/share/com.modrinth.theseus/profiles"), home.join(".var/app/com.modrinth.ModrinthApp/data/ModrinthApp/profiles"),
        home.join(".var/app/com.modrinth.ModrinthApp/config/ModrinthApp/profiles"), home.join("snap/modrinth-app/current/.local/share/ModrinthApp/profiles")]);
    if cfg!(target_os = "macos") { modrinth.push(home.join("Library/Application Support/ModrinthApp/profiles")); modrinth.push(home.join("Library/Application Support/com.modrinth.theseus/profiles")); }
    vec![
        ("modrinth", modrinth),
        ("curseforge", vec![home.join("curseforge/minecraft/Instances"), home.join("Documents/curseforge/minecraft/Instances"), app_data.join("CurseForge/minecraft/Instances")]),
        ("prism", vec![app_data.join("PrismLauncher/instances"), cfg.join("PrismLauncher/instances"), home.join(".local/share/PrismLauncher/instances")]),
        ("multimc", vec![home.join("MultiMC/instances"), app_data.join("MultiMC/instances"), home.join(".local/share/multimc/instances")]),
        ("vanilla", vanilla_dirs()),
        ("lunar", lunar_roots()),
    ]
}

fn first_existing(list: &[PathBuf]) -> Option<PathBuf> { list.iter().find(|p| exists(p)).cloned() }
fn paths_of(kind: &str) -> Vec<PathBuf> { known_launcher_paths().into_iter().find(|x| x.0 == kind).map(|x| x.1).unwrap_or_default() }

fn icon_file(f: &Path) -> Option<String> {
    let m = std::fs::metadata(f).ok()?;
    if !m.is_file() || m.len() > 2 * 1024 * 1024 { return None; }
    let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() { "jpg" | "jpeg" => "image/jpeg", "webp" => "image/webp", _ => "image/png" };
    Some(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(std::fs::read(f).ok()?)))
}
fn icon_base(base: &Path) -> Option<String> {
    ["", ".png", ".jpg", ".jpeg", ".webp"].iter().find_map(|e| icon_file(&PathBuf::from(format!("{}{e}", base.display()))))
}
fn mmc_icon(dir: &Path, root: &Path) -> Option<String> {
    let key = std::fs::read_to_string(dir.join("instance.cfg")).ok().and_then(|t| ini_values(&t).get("iconKey").cloned()).map(|k| k.trim().to_string());
    if let Some(k) = key.filter(|k| !k.is_empty() && k != "default") {
        if let Some(d) = root.parent().and_then(|b| icon_base(&b.join("icons").join(&k))) { return Some(d); }
    }
    ["icon.png", ".minecraft/icon.png", "minecraft/icon.png"].iter().find_map(|r| icon_file(&dir.join(r)))
}
fn modrinth_icon(icon_path: Option<&str>, dir: &Path) -> Option<String> {
    let p = icon_path?;
    icon_file(Path::new(p)).or_else(|| icon_file(&dir.join(p)))
}

fn read_mmc_pack(dir: &Path) -> Option<(String, String, String)> {
    let j: Value = serde_json::from_str(&std::fs::read_to_string(dir.join("mmc-pack.json")).ok()?).ok()?;
    let comps = j["components"].as_array()?;
    let find = |uid: &str| comps.iter().find(|c| c["uid"] == uid);
    let mc = find("net.minecraft")?["version"].as_str()?.to_string();
    for (uid, name) in [("net.minecraftforge", "forge"), ("net.neoforged", "neoforge"), ("net.fabricmc.fabric-loader", "fabric"), ("org.quiltmc.quilt-loader", "quilt")] {
        if let Some(c) = find(uid) { return Some((mc, name.into(), c["version"].as_str().unwrap_or("").into())); }
    }
    Some((mc, "vanilla".into(), String::new()))
}

/// The loader of an instance nobody wrote down: marks it leaves, then what
/// a few of its mods say.
fn sniff_loader(dir: &Path) -> Option<String> {
    for (rel, l) in [(".fabric", "fabric"), ("quilt", "quilt"), ("config/fabric", "fabric")] { if dir.join(rel).exists() { return Some(l.into()); } }
    let mut votes: Vec<(&str, i32)> = vec![("fabric", 0), ("quilt", 0), ("neoforge", 0), ("forge", 0)];
    let jars: Vec<PathBuf> = std::fs::read_dir(dir.join("mods")).ok()?.flatten().map(|e| e.path()).filter(|p| p.extension().map(|e| e.eq_ignore_ascii_case("jar")).unwrap_or(false)).take(8).collect();
    for j in jars {
        let Ok(f) = std::fs::File::open(&j) else { continue };
        let Ok(z) = zip::ZipArchive::new(f) else { continue };
        let has = |n: &str| z.file_names().any(|x| x == n);
        let mut vote = |l: &str| { if let Some(v) = votes.iter_mut().find(|v| v.0 == l) { v.1 += 1; } };
        if has("META-INF/neoforge.mods.toml") { vote("neoforge") } else if has("META-INF/mods.toml") { vote("forge") }
        if has("quilt.mod.json") { vote("quilt") } else if has("fabric.mod.json") { vote("fabric") }
    }
    let best = votes.iter().max_by_key(|v| v.1)?;
    (best.1 > 0).then(|| best.0.to_string())
}

/// The version an instance last ran: its log, then any world. (version, loader?, loaderVersion?, from)
fn sniff_version(dir: &Path) -> Option<(String, Option<String>, Option<String>, &'static str)> {
    for rel in ["logs/latest.log", "logs/debug.log"] {
        let Ok(b) = std::fs::read(dir.join(rel)) else { continue };
        let head = String::from_utf8_lossy(&b[..b.len().min(20000)]).into_owned();
        if let Some(c) = regex::Regex::new(r"(?i)Loading Minecraft (\S+) with (\w+) Loader (\S+)").unwrap().captures(&head) {
            return Some((c[1].into(), Some(c[2].to_lowercase()), Some(c[3].into()), "log"));
        }
        if let Some(c) = regex::Regex::new(r"(?i)Minecraft Version: (\S+)").unwrap().captures(&head).or_else(|| regex::Regex::new(r"--version,\s*(\S+?),").unwrap().captures(&head)) {
            return Some((c[1].into(), None, None, "log"));
        }
    }
    for w in std::fs::read_dir(dir.join("saves")).into_iter().flatten().flatten().take(12) {
        let Ok(buf) = std::fs::read(w.path().join("level.dat")) else { continue };
        let mut raw = vec![];
        if std::io::Read::read_to_end(&mut flate2::read::GzDecoder::new(&buf[..]), &mut raw).is_err() { raw = buf; }
        let txt: String = raw.iter().map(|&b| b as char).collect();
        let Some(i) = txt.find("Name") else { continue };
        let win: String = txt.chars().skip(txt[..i].chars().count()).take(64).collect();
        if let Some(c) = regex::Regex::new(r"(\d+\.\d+(?:\.\d+)?|\d{2}w\d{2}[a-z])").unwrap().captures(&win) { return Some((c[1].into(), None, None, "world")); }
    }
    None
}

#[cfg(not(target_os = "android"))]
fn modrinth_db_profiles() -> Option<HashMap<String, Value>> {
    with_modrinth_db(|c| {
        let mut rs = if table_exists(c, "instances") && table_exists(c, "instance_content_sets") {
            let mut r = rows(c, "SELECT i.path AS path, i.name AS name, i.icon_path AS icon_path, cs.game_version AS game_version, cs.loader AS loader, cs.loader_version AS loader_version FROM instances i LEFT JOIN instance_content_sets cs ON cs.id = i.applied_content_set_id");
            if r.iter().any(|x| x.get("game_version").map(|v| v.is_null()).unwrap_or(true)) {
                let fb = rows(c, "SELECT i.path AS path, cs.game_version AS game_version, cs.loader AS loader, cs.loader_version AS loader_version FROM instances i JOIN instance_content_sets cs ON cs.instance_id = i.id ORDER BY cs.modified DESC");
                for x in r.iter_mut() {
                    if !x.get("game_version").map(|v| v.is_null()).unwrap_or(true) { continue; }
                    if let Some(f) = fb.iter().find(|f| f.get("path") == x.get("path")) { for (k, v) in f { x.insert(k.clone(), v.clone()); } }
                }
            }
            r
        } else if table_exists(c, "profiles") {
            rows(c, "SELECT path, name, icon_path, game_version, mod_loader AS loader, mod_loader_version AS loader_version FROM profiles")
        } else { return None };
        let mut out = HashMap::new();
        for r in rs.drain(..) {
            let key = r.get("path").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if key.is_empty() { continue; }
            let e = json!({ "name": r.get("name"), "version": r.get("game_version"), "loader": r.get("loader").and_then(|v| v.as_str()).unwrap_or("vanilla").to_lowercase(),
                "loaderVersion": r.get("loader_version").and_then(|v| v.as_str()).unwrap_or(""), "iconPath": r.get("icon_path") });
            let base = Path::new(&key).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            out.insert(key, e.clone());
            out.insert(base, e);
        }
        (!out.is_empty()).then_some(out)
    })
}
#[cfg(target_os = "android")]
fn modrinth_db_profiles() -> Option<HashMap<String, Value>> { None }

fn scan_launcher(kind: &str, root: &Path, db: &Option<HashMap<String, Value>>) -> Vec<Value> {
    let mut out = vec![];
    for e in std::fs::read_dir(root).into_iter().flatten().flatten().filter(|e| e.path().is_dir()) {
        let dir = e.path();
        let fname = e.file_name().to_string_lossy().into_owned();
        let d = dir.to_string_lossy().into_owned();
        match kind {
            "prism" | "multimc" => {
                let Some((v, l, lv)) = read_mmc_pack(&dir) else { continue };
                let sub = ["minecraft", ".minecraft"].iter().map(|s| dir.join(s)).find(|p| p.exists()).unwrap_or(dir.clone());
                let name = std::fs::read_to_string(dir.join("instance.cfg")).ok().and_then(|t| ini_values(&t).get("name").map(|n| n.trim().to_string())).unwrap_or(fname.clone());
                out.push(json!({ "kind": kind, "dir": d, "gameDir": sub, "icon": mmc_icon(&dir, root), "name": name, "version": v, "loader": l, "loaderVersion": lv }));
            }
            "curseforge" => {
                let Some(j) = std::fs::read_to_string(dir.join("minecraftinstance.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
                let gv = j["gameVersion"].as_str().unwrap_or("");
                let (l, lv) = crate::modpacks::loader_from_curse_id(j.pointer("/baseModLoader/name").and_then(|v| v.as_str()).unwrap_or(""), gv);
                let ip = &j["installedModpack"];
                let icon = ip["thumbnailUrl"].as_str().or(if ip["addonID"].is_null() { None } else { ip["iconUrl"].as_str() }).or(j["thumbnailUrl"].as_str());
                out.push(json!({ "kind": kind, "dir": d, "gameDir": d, "icon": icon, "name": j["name"].as_str().unwrap_or(&fname),
                    "version": if gv.is_empty() { j.pointer("/baseModLoader/minecraftVersion").cloned().unwrap_or(Value::Null) } else { json!(gv) },
                    "loader": if l.is_empty() { "vanilla".into() } else { l }, "loaderVersion": lv }));
            }
            "modrinth" => {
                if let Some(j) = ["profile.json", "instance.json"].iter().map(|n| dir.join(n)).find(|p| p.exists()).and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    let meta = if j["metadata"].is_object() { &j["metadata"] } else { &j };
                    let lv = &meta["loader_version"];
                    out.push(json!({ "kind": kind, "dir": d, "gameDir": d,
                        "icon": modrinth_icon(j["icon_path"].as_str().or(meta["icon_path"].as_str()), &dir),
                        "name": meta["name"].as_str().or(j["name"].as_str()).unwrap_or(&fname),
                        "version": if meta["game_version"].is_null() { j["game_version"].clone() } else { meta["game_version"].clone() },
                        "loader": meta["loader"].as_str().unwrap_or("vanilla").to_lowercase(),
                        "loaderVersion": lv["id"].as_str().or(lv["version"].as_str()).unwrap_or("") }));
                    continue;
                }
                let from_db = db.as_ref().and_then(|m| m.get(&fname).or_else(|| m.get(&d))).cloned();
                let looks = ["mods", "config", "saves", "options.txt", "resourcepacks"].iter().any(|n| dir.join(n).exists());
                if from_db.is_none() && !looks { continue; }
                let db_v = from_db.as_ref().and_then(|x| x["version"].as_str().map(String::from));
                let sniffed = if db_v.is_some() { None } else { sniff_version(&dir) };
                let version = db_v.clone().or(sniffed.as_ref().map(|s| s.0.clone()));
                let mut loader = from_db.as_ref().and_then(|x| x["loader"].as_str().map(String::from)).or(sniffed.as_ref().and_then(|s| s.1.clone()));
                if loader.as_deref().map(|l| l == "vanilla").unwrap_or(true) { loader = sniff_loader(&dir).or(loader).or(Some("vanilla".into())); }
                out.push(json!({ "kind": kind, "dir": d, "gameDir": d,
                    "icon": modrinth_icon(from_db.as_ref().and_then(|x| x["iconPath"].as_str()), &dir),
                    "name": from_db.as_ref().and_then(|x| x["name"].as_str()).unwrap_or(&fname),
                    "version": version, "loader": loader,
                    "loaderVersion": from_db.as_ref().and_then(|x| x["loaderVersion"].as_str().filter(|s| !s.is_empty()).map(String::from)).or(sniffed.as_ref().and_then(|s| s.2.clone())).unwrap_or_default(),
                    "versionUnknown": version.is_none(),
                    "versionFrom": if sniffed.is_some() { json!(sniffed.as_ref().unwrap().3) } else if from_db.is_some() { json!("database") } else { Value::Null } }));
            }
            _ => {}
        }
    }
    out.into_iter().filter(|i| !i["version"].is_null() || i["versionUnknown"] == true).collect()
}

const MC_VERSION: &str = r"(\d+\.\d+(?:\.\d+)?(?:-(?:pre|rc)\d+)?|\d{2}w\d{2}[a-z])";

fn loader_from_version_json(j: &Value) -> (String, String) {
    let libs: Vec<String> = j["libraries"].as_array().into_iter().flatten().filter_map(|l| l["name"].as_str().map(String::from)).collect();
    let find = |p: &str| libs.iter().find(|n| n.starts_with(p)).cloned();
    let ver = |n: &str| n.split(':').nth(2).unwrap_or("").to_string();
    if let Some(h) = find("net.fabricmc:fabric-loader") { return ("fabric".into(), ver(&h)); }
    if let Some(h) = find("org.quiltmc:quilt-loader") { return ("quilt".into(), ver(&h)); }
    if let Some(h) = find("net.neoforged:neoforge").or_else(|| find("net.neoforged.fancymodloader")) { return ("neoforge".into(), ver(&h)); }
    if let Some(h) = find("net.minecraftforge:forge").or_else(|| find("net.minecraftforge:fmlloader")) {
        let v = ver(&h);
        return ("forge".into(), match v.find('-') { Some(d) if d > 0 => v[d + 1..].to_string(), _ => v });
    }
    ("vanilla".into(), String::new())
}

/// version, loader, loaderVersion, approximate
fn parse_vanilla_id(id: &str) -> (String, String, String, bool) {
    if let Some(c) = regex::Regex::new(r"^(fabric|quilt)-loader-(.+?)-(.+)$").unwrap().captures(id) { return (c[3].into(), c[1].into(), c[2].into(), false); }
    let mcre = regex::Regex::new(MC_VERSION).unwrap();
    if let Some(c) = regex::Regex::new(r"(?i)^(.+?)-forge-?(.*)$").unwrap().captures(id) {
        if mcre.is_match(&c[1]) {
            let rest = c.get(2).map(|m| m.as_str()).unwrap_or("");
            let stripped = regex::Regex::new(r"^.*?-").unwrap().replace(rest, "").into_owned();
            return (c[1].into(), "forge".into(), if stripped.is_empty() { rest.into() } else { stripped }, false);
        }
    }
    if let Some(c) = regex::Regex::new(r"^neoforge-(\d+)\.(\d+)\.").unwrap().captures(id) { return (format!("1.{}.{}", &c[1], &c[2]), "neoforge".into(), id["neoforge-".len()..].into(), false); }
    if let Some(c) = mcre.captures(id) { if &c[1] != id { return (c[1].into(), "vanilla".into(), String::new(), true); } }
    (id.into(), "vanilla".into(), String::new(), false)
}

fn read_vanilla_version(root: &Path, id: &str) -> (String, String, String, bool) {
    if let Some(j) = std::fs::read_to_string(root.join("versions").join(id).join(format!("{id}.json"))).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        let (l, lv) = loader_from_version_json(&j);
        let v = j["inheritsFrom"].as_str().or(j["id"].as_str()).unwrap_or(id).to_string();
        if regex::Regex::new(MC_VERSION).unwrap().is_match(&v) { return (v, l, lv, false); }
    }
    parse_vanilla_id(id)
}

fn title_of_loader(l: &str) -> &'static str { match l { "fabric" => "Fabric", "quilt" => "Quilt", "forge" => "Forge", "neoforge" => "NeoForge", _ => "" } }

async fn vanilla_profiles(root: &Path) -> Vec<Value> {
    let Some(j) = std::fs::read_to_string(root.join("launcher_profiles.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    let profs = j["profiles"].as_object().cloned().unwrap_or_default();
    let latest = if profs.values().any(|p| p["lastVersionId"].as_str().map(|v| v.starts_with("latest-")).unwrap_or(false)) {
        crate::http::get_json::<Value>("https://launchermeta.mojang.com/mc/game/version_manifest_v2.json").await.ok().map(|m| m["latest"].clone())
    } else { None };
    let mut out = vec![];
    for p in profs.values() {
        let vid = p["lastVersionId"].as_str().unwrap_or("").to_string();
        if vid.is_empty() { continue; }
        let (v, l, lv, approx, jar) = if vid.starts_with("latest-") {
            let want = latest.as_ref().and_then(|l| l[if vid == "latest-snapshot" { "snapshot" } else { "release" }].as_str().map(String::from));
            let Some(w) = want else { continue };
            (w.clone(), "vanilla".to_string(), String::new(), false, w)
        } else { let (v, l, lv, a) = read_vanilla_version(root, &vid); (v, l, lv, a, vid.clone()) };
        let auto = match vid.as_str() { "latest-release" => "Latest Release".into(), "latest-snapshot" => "Latest Snapshot".into(),
            _ => format!("{}{v}", if l != "vanilla" { format!("{} ", title_of_loader(&l)) } else { String::new() }) };
        let icon = p["icon"].as_str().filter(|i| i.starts_with("data:image/"));
        let name = p["name"].as_str().map(|n| n.trim()).filter(|n| !n.is_empty()).map(String::from).unwrap_or(auto);
        if v.is_empty() { continue; }
        out.push(json!({ "kind": "vanilla", "dir": root, "gameDir": p["gameDir"].as_str().map(PathBuf::from).unwrap_or(root.to_path_buf()), "icon": icon, "name": name,
            "version": v, "loader": l, "loaderVersion": lv, "versionId": jar, "versionRoot": root, "approximate": approx }));
    }
    out
}

fn looks_played(d: &Path) -> bool { ["saves", "servers.dat", "options.txt", "resourcepacks", "config"].iter().any(|n| d.join(n).exists()) }

fn lunar_game_dirs() -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(root) = lunar_root() { for sub in ["minecraft", ".minecraft", "game"] { let d = root.join(sub); if d.exists() && looks_played(&d) { out.push(d); } } }
    if let Some(v) = vanilla_dirs().into_iter().find(|p| p.exists() && looks_played(p)) { out.push(v); }
    out
}

fn version_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let p = |s: &str| s.split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    p(a).cmp(&p(b))
}

fn lunar_instances() -> Vec<Value> {
    let Some(root) = lunar_root() else { return vec![] };
    let Some(game) = lunar_game_dirs().into_iter().next() else { return vec![] };
    let profiles: Vec<String> = std::fs::read_to_string(game.join("config/lunar/profile_manager.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .map(|j| { let l = if j.is_array() { j } else if j["profiles"].is_array() { j["profiles"].clone() } else { j["profileList"].clone() };
            l.as_array().into_iter().flatten().filter_map(|p| p["displayName"].as_str().or(p["name"].as_str()).map(String::from)).collect() }).unwrap_or_default();
    let label = if profiles.len() == 1 { format!(" ({})", profiles[0]) } else { String::new() };
    let mut versions = std::collections::BTreeSet::new();
    let names: Vec<String> = std::fs::read_dir(root.join("offline")).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    let plain = regex::Regex::new(r"^(\d+\.\d+(?:\.\d+)?)$").unwrap();
    let jar = regex::Regex::new(r"(?i)^v(1)_(\d+)(?:_(\d+))?[-_.]").unwrap();
    for n in &names { if plain.is_match(n) { versions.insert(n.clone()); } }
    let mut subs = vec!["multiver".to_string()];
    subs.extend(names.iter().filter(|n| *n != "multiver").cloned());
    for sub in subs {
        for f in std::fs::read_dir(root.join("offline").join(&sub)).into_iter().flatten().flatten() {
            if let Some(c) = jar.captures(&f.file_name().to_string_lossy()) { versions.insert(format!("{}.{}{}", &c[1], &c[2], c.get(3).map(|m| format!(".{}", m.as_str())).unwrap_or_default())); }
        }
    }
    let mut versions: Vec<String> = versions.into_iter().collect();
    versions.sort_by(|a, b| version_cmp(a, b));
    let mut out: Vec<Value> = versions.iter().map(|v| json!({ "kind": "lunar", "dir": game, "gameDir": game, "icon": null, "name": format!("Lunar Client {v}{label}"),
        "version": v, "loader": "vanilla", "loaderVersion": "", "versionFrom": "lunar" })).collect();
    if out.is_empty() {
        let s = sniff_version(&game).filter(|s| plain.is_match(&s.0));
        out.push(json!({ "kind": "lunar", "dir": game, "gameDir": game, "icon": null, "name": format!("Lunar Client{label}"),
            "version": s.as_ref().map(|x| x.0.clone()), "loader": "vanilla", "loaderVersion": "", "versionUnknown": s.is_none(), "versionFrom": s.as_ref().map(|x| x.3) }));
    }
    out
}

/// `import:scan`: what there is to import, by launcher.
pub async fn scan() -> Value {
    let mut found = serde_json::Map::new();
    for (kind, roots) in known_launcher_paths() {
        match kind {
            "vanilla" => {
                let Some(root) = first_existing(&roots) else { continue };
                let list = vanilla_profiles(&root).await;
                if !list.is_empty() { found.insert(kind.into(), json!({ "root": root, "instances": list })); }
            }
            "lunar" => {
                let Some(root) = lunar_root() else { continue };
                let list = lunar_instances();
                if !list.is_empty() { found.insert(kind.into(), json!({ "root": root, "instances": list })); }
            }
            _ => {
                let db = if kind == "modrinth" { modrinth_db_profiles() } else { None };
                for root in roots.iter().filter(|r| r.exists()) {
                    let list = scan_launcher(kind, root, &db);
                    if !list.is_empty() { found.insert(kind.into(), json!({ "root": root, "instances": list })); break; }
                }
            }
        }
    }
    Value::Object(found)
}

// ── Accounts and skins in other launchers ──

fn accounts_from_prism(root: &Path) -> Vec<Value> {
    let Some(j) = std::fs::read_to_string(root.join("accounts.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    j["accounts"].as_array().into_iter().flatten().filter_map(|a| {
        let name = a.pointer("/profile/name")?.as_str()?;
        Some(json!({ "source": "prism", "username": name, "uuid": a.pointer("/profile/id"),
            "accessToken": a.pointer("/ygg/token").or(a.pointer("/msa/access_token")), "refreshToken": a.pointer("/msa/refresh_token"),
            "offline": a["type"].as_str().map(|t| t.eq_ignore_ascii_case("offline")).unwrap_or(false) }))
    }).collect()
}

/// The vanilla launcher's launcher_accounts.json and Lunar's accounts.json,
/// which share a shape.
fn accounts_from_launcher_json(file: &Path, source: &str) -> Vec<Value> {
    let Some(j) = std::fs::read_to_string(file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    let uuid_re = regex::Regex::new(r"(?i)^[0-9a-f]{8}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{4}-?[0-9a-f]{12}$").unwrap();
    fn refresh_in(v: &Value, depth: u32) -> Option<String> {
        if depth > 3 { return None; }
        for (k, x) in v.as_object()? {
            if let Some(s) = x.as_str() { if k.to_lowercase().contains("refresh") && s.len() > 20 { return Some(s.into()); } }
            if x.is_object() { if let Some(r) = refresh_in(x, depth + 1) { return Some(r); } }
        }
        None
    }
    j["accounts"].as_object().into_iter().flatten().filter_map(|(_, a)| {
        let name = a.pointer("/minecraftProfile/name").and_then(|v| v.as_str()).or(a["username"].as_str())?;
        let token = a["accessToken"].as_str().filter(|t| !t.is_empty());
        let is_uuid = token.map(|t| uuid_re.is_match(t)).unwrap_or(false);
        let exp = ["accessTokenExpiresAt", "expiresAt", "tokenExpiresAt"].iter().find_map(|k| a[*k].as_str())
            .and_then(|s| chrono::DateTime::parse_from_rfc3339(s).ok()).map(|d| d.timestamp_millis());
        Some(json!({ "source": source, "username": name, "uuid": a.pointer("/minecraftProfile/id").or(a.get("localId")),
            "accessToken": if is_uuid { None } else { token }, "refreshToken": refresh_in(a, 0), "tokenExpiresAt": exp, "offline": is_uuid || token.is_none() }))
    }).collect()
}

#[cfg(not(target_os = "android"))]
fn accounts_from_modrinth() -> Vec<Value> {
    with_modrinth_db(|c| {
        let table = ["minecraft_users", "users", "accounts"].into_iter().find(|t| table_exists(c, t))?;
        let cols = columns(c, table);
        let pick = |w: &[&str]| w.iter().find(|x| cols.iter().any(|c| c == *x)).map(|s| s.to_string());
        let name = pick(&["username", "name"])?;
        let (u, acc, rf) = (pick(&["uuid", "id"]), pick(&["access_token", "accessToken", "token"]), pick(&["refresh_token", "refreshToken"]));
        Some(rows(c, &format!("SELECT * FROM {table}")).into_iter().filter_map(|r| {
            let n = r.get(&name)?.as_str()?.to_string();
            let g = |k: &Option<String>| k.as_ref().and_then(|k| r.get(k)).cloned().unwrap_or(Value::Null);
            Some(json!({ "source": "modrinth", "username": n, "uuid": g(&u), "accessToken": g(&acc), "refreshToken": g(&rf), "offline": false }))
        }).collect())
    }).unwrap_or_default()
}
#[cfg(target_os = "android")]
fn accounts_from_modrinth() -> Vec<Value> { vec![] }

/// `import:accounts`: accounts in other launchers, one per name, marked
/// when this launcher already has them.
pub fn accounts(mine: &[Value]) -> Value {
    let mut found = vec![];
    for kind in ["prism", "multimc"] {
        if let Some(root) = first_existing(&paths_of(kind)) { if let Some(p) = root.parent() { found.extend(accounts_from_prism(p)); } }
    }
    if let Some(v) = first_existing(&paths_of("vanilla")) { found.extend(accounts_from_launcher_json(&v.join("launcher_accounts.json"), "vanilla")); }
    if let Some(l) = lunar_root() { found.extend(accounts_from_launcher_json(&l.join("settings/game/accounts.json"), "lunar")); }
    found.extend(accounts_from_modrinth());
    let mut seen = std::collections::HashSet::new();
    json!(found.into_iter().filter(|a| seen.insert(crate::ipc::s(&a["username"]).to_lowercase())).map(|mut a| {
        let n = crate::ipc::s(&a["username"]).to_lowercase();
        a["already"] = json!(mine.iter().any(|p| crate::ipc::s(&p["username"]).to_lowercase() == n));
        a
    }).collect::<Vec<_>>())
}

fn skins_from_dir(dir: &Path, source: &str) -> Vec<Value> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().take(200).filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        if !n.to_lowercase().ends_with(".png") { return None; }
        let m = e.metadata().ok()?;
        if !m.is_file() || m.len() > 200 * 1024 { return None; }
        let b = std::fs::read(e.path()).ok()?;
        if b.len() < 24 || b[0] != 0x89 || b[1] != 0x50 { return None; }
        let (w, h) = (u32::from_be_bytes(b[16..20].try_into().ok()?), u32::from_be_bytes(b[20..24].try_into().ok()?));
        if w != 64 || (h != 64 && h != 32) { return None; }
        Some(json!({ "source": source, "name": n[..n.len() - 4].to_string(), "base64": base64::engine::general_purpose::STANDARD.encode(b) }))
    }).collect()
}

#[cfg(not(target_os = "android"))]
fn skins_from_modrinth_db() -> Vec<Value> {
    with_modrinth_db(|c| {
        if !table_exists(c, "custom_minecraft_skin_textures") { return Some(vec![]); }
        let join = table_exists(c, "custom_minecraft_skins");
        let order = join && columns(c, "custom_minecraft_skins").iter().any(|x| x == "display_order");
        let mut names = HashMap::new();
        if table_exists(c, "minecraft_users") {
            for r in rows(c, "SELECT uuid, username FROM minecraft_users") { names.insert(crate::ipc::s(&r["uuid"]).replace('-', "").to_lowercase(), crate::ipc::s(&r["username"])); }
        }
        let rs = if join { rows(c, &format!("SELECT t.texture AS texture, s.variant AS variant, s.minecraft_user_uuid AS uuid FROM custom_minecraft_skins s JOIN custom_minecraft_skin_textures t ON t.texture_key = s.texture_key ORDER BY {}s.rowid ASC", if order { "s.display_order ASC, " } else { "" })) }
            else { rows(c, "SELECT texture FROM custom_minecraft_skin_textures") };
        Some(rs.into_iter().filter_map(|r| {
            let b64 = r.get("texture")?.get("__blob")?.as_str()?.to_string();
            if !b64.starts_with("iVBORw0KGgo") { return None; }
            let who = r.get("uuid").map(|u| crate::ipc::s(u).replace('-', "").to_lowercase()).and_then(|u| names.get(&u).cloned());
            Some(json!({ "source": "modrinth", "name": who.map(|w| format!("{w}'s skin")).unwrap_or_else(|| "Modrinth skin".into()), "base64": b64,
                "variant": if r.get("variant").map(|v| crate::ipc::s(v).to_uppercase() == "SLIM").unwrap_or(false) { "slim" } else { "classic" } }))
        }).collect())
    }).unwrap_or_default()
}
#[cfg(target_os = "android")]
fn skins_from_modrinth_db() -> Vec<Value> { vec![] }

fn skins_from_vanilla_json(root: &Path) -> Vec<Value> {
    let Some(j) = std::fs::read_to_string(root.join("launcher_custom_skins.json")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return vec![] };
    let list = if j["customSkins"].is_object() { &j["customSkins"] } else { &j["skins"] };
    let re = regex::Regex::new(r"(?s)^data:image/\w+;base64,(.+)$").unwrap();
    list.as_object().into_iter().flatten().filter_map(|(_, s)| {
        let url = s["skinImage"].as_str().or(s["image"].as_str()).or(s["texture"].as_str())?;
        let b = re.captures(url)?[1].to_string();
        let slim = s["slim"] == true || s["modelType"].as_str().or(s["variant"].as_str()).map(|v| v.eq_ignore_ascii_case("slim")).unwrap_or(false);
        Some(json!({ "source": "vanilla", "name": s["name"].as_str().unwrap_or("Minecraft skin"), "base64": b, "variant": if slim { "slim" } else { "classic" } }))
    }).collect()
}

/// `import:skins`: skins other launchers hold, once each by their pixels.
pub fn skins(have: &std::collections::HashSet<String>) -> Value {
    let mut found = skins_from_modrinth_db();
    if let Some(v) = first_existing(&paths_of("vanilla")) {
        found.extend(skins_from_vanilla_json(&v));
        found.extend(skins_from_dir(&v.join("skins"), "vanilla"));
        found.extend(skins_from_dir(&v.join("assets/skins"), "vanilla"));
    }
    for kind in ["prism", "multimc"] {
        if let Some(root) = first_existing(&paths_of(kind)) { if let Some(p) = root.parent() { found.extend(skins_from_dir(&p.join("skins"), kind)); } }
    }
    let mut seen = std::collections::HashSet::new();
    json!(found.into_iter().filter_map(|mut s| {
        let b = crate::ipc::s(&s["base64"]);
        let h = crate::skinlib::pixel_hash(&b);
        if !seen.insert(h.clone()) { return None; }
        s["already"] = json!(have.contains(&h));
        s["pixelHash"] = json!(h);
        Some(s)
    }).collect::<Vec<_>>())
}

/// `import:instance`: copies one in. Shared caches the launcher manages
/// itself are left behind; the plain version jar comes along when it is there.
pub fn import_instance(paths: &Paths, e: &Value) -> Result<String> {
    let game = e["gameDir"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("incomplete instance"))?;
    let version = e["version"].as_str().filter(|s| !s.is_empty()).ok_or_else(|| anyhow!("this instance doesn't say which Minecraft version it is — set one and try again"))?;
    let name = e["name"].as_str().unwrap_or("Imported").to_string();
    let id = profiles::unique_id(paths, &name);
    let dest = paths.clients().join(&id);
    std::fs::create_dir_all(&dest)?;
    const SKIP: [&str; 9] = ["assets", "libraries", "versions", "logs", "crash-reports", "webcache", "webcache2", ".fabric", "natives"];
    fn copy(from: &Path, to: &Path) {
        for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if SKIP.contains(&n.to_lowercase().as_str()) { continue; }
            let (s, d) = (e.path(), to.join(&n));
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() { let _ = std::fs::create_dir_all(&d); copy(&s, &d); } else if t.is_file() { let _ = std::fs::copy(&s, &d); }
        }
    }
    copy(Path::new(game), &dest);
    let vroot = e["versionRoot"].as_str().or(e["dir"].as_str()).map(PathBuf::from);
    if let Some(from) = vroot.map(|r| r.join("versions").join(version)) {
        if from.join(format!("{version}.jar")).is_file() {
            let to = dest.join("versions").join(version);
            let _ = std::fs::create_dir_all(&to);
            for n in [format!("{version}.jar"), format!("{version}.json")] { if from.join(&n).is_file() { let _ = std::fs::copy(from.join(&n), to.join(&n)); } }
        }
    }
    let icon = e["icon"].as_str().map(String::from).or_else(|| [e["gameDir"].as_str(), e["dir"].as_str()].into_iter().flatten()
        .flat_map(|b| ["icon.png", "instance.png", "pack.png"].map(|n| Path::new(b).join(n))).find(|p| p.is_file())
        .and_then(|p| std::fs::read(p).ok()).map(|b| format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(b))));
    let mut agents = vec![];
    if matches!(e["kind"].as_str(), Some("prism") | Some("multimc")) {
        if let Some(d) = e["dir"].as_str() {
            for f in std::fs::read_dir(Path::new(d).join("patches")).into_iter().flatten().flatten() {
                let Some(j) = std::fs::read_to_string(f.path()).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { continue };
                for a in j["+agents"].as_array().into_iter().flatten() {
                    if let Some(n) = a["name"].as_str() { agents.push(json!({ "name": n, "url": a["url"].as_str().unwrap_or("https://repo1.maven.org/maven2"), "from": if j["name"].is_null() { j["uid"].clone() } else { j["name"].clone() } })); }
                }
            }
        }
    }
    let mut p = json!({ "id": id, "name": name, "version": version, "loader": e["loader"].as_str().unwrap_or("vanilla"),
        "loaderVersion": e["loaderVersion"].as_str().unwrap_or(""), "icon": icon, "importedFrom": e["kind"], "created": profiles::now_ms(), "lastUsed": profiles::now_ms() });
    if !agents.is_empty() { p["agents"] = json!(agents); }
    if let Ok(t) = std::fs::read_to_string(dest.join("unsup.ini")) {
        let v = ini_values(&t);
        if let Some(s) = v.get("source") { p["unsup"] = json!({ "source": s, "format": v.get("source_format") }); }
    }
    let mut list = profiles::load(paths);
    list.push(p);
    profiles::save(paths, &list)?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn vanilla_ids() {
        assert_eq!(parse_vanilla_id("fabric-loader-0.16.14-1.20.1"), ("1.20.1".into(), "fabric".into(), "0.16.14".into(), false));
        assert_eq!(parse_vanilla_id("1.20.1-forge-47.2.0"), ("1.20.1".into(), "forge".into(), "47.2.0".into(), false));
        assert_eq!(parse_vanilla_id("neoforge-21.1.169"), ("1.21.1".into(), "neoforge".into(), "21.1.169".into(), false));
        assert_eq!(parse_vanilla_id("vivecraft-1.19.2-jrbudda-VR-2-b8"), ("1.19.2".into(), "vanilla".into(), "".into(), true));
        assert_eq!(parse_vanilla_id("1.21.4"), ("1.21.4".into(), "vanilla".into(), "".into(), false));
        assert_eq!(ini_values("name=Foo\n[x]\niconKey = bar\nname=Other").get("name").map(String::as_str), Some("Foo"));
    }
}
