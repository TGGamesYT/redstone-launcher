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
