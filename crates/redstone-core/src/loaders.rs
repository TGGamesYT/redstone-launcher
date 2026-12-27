//! Mod loaders: turning (game version, loader, loader version) into a version
//! file in the instance's `versions` folder that the launcher can run.
//!
//! Fabric and Quilt publish a ready version file. Forge and NeoForge publish
//! an installer, which is run headless against the instance's folder, as the
//! Electron app did; it writes the version file and the patched libraries.

use crate::http;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::path::Path;

pub fn normalize(loader: &str) -> String {
    let l = loader.trim().to_ascii_lowercase();
    if l.is_empty() { "vanilla".into() } else { l }
}

/// The newest stable loader build for a game version, when none was chosen.
pub async fn latest(loader: &str, game: &str) -> Result<String> {
    match normalize(loader).as_str() {
        "fabric" => {
            let list: Value = http::get_json(&format!("https://meta.fabricmc.net/v2/versions/loader/{game}")).await?;
            let a = list.as_array().ok_or_else(|| anyhow!("Fabric has no builds for {game}"))?;
            a.iter().find(|e| e["loader"]["stable"].as_bool() == Some(true)).or(a.first())
                .and_then(|e| e["loader"]["version"].as_str()).map(String::from).ok_or_else(|| anyhow!("Fabric has no builds for {game}"))
        }
        "quilt" => {
            let list: Value = http::get_json(&format!("https://meta.quiltmc.org/v3/versions/loader/{game}")).await?;
            list.as_array().and_then(|a| a.iter().find(|e| !e["loader"]["version"].as_str().unwrap_or("").contains('-')).or(a.first()))
                .and_then(|e| e["loader"]["version"].as_str()).map(String::from).ok_or_else(|| anyhow!("Quilt has no builds for {game}"))
        }
        "neoforge" => neoforge_builds(game).await?.into_iter().last().ok_or_else(|| anyhow!("NeoForge has no builds for {game}")),
        "forge" => {
            let promos: Value = http::get_json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await?;
            promos["promos"][format!("{game}-recommended")].as_str().or(promos["promos"][format!("{game}-latest")].as_str())
                .map(String::from).ok_or_else(|| anyhow!("Forge has no builds for {game}"))
        }
        l => bail!("No loader called {l}"),
    }
}

/// NeoForge's builds for a game version, oldest first. Its versions are
/// named after the game's: 1.21.1 is 21.1.x, 1.20.4 is 20.4.x, 26.1 is 26.1.x.
pub async fn neoforge_builds(game: &str) -> Result<Vec<String>> {
    let v: Value = http::get_json("https://maven.neoforged.net/api/maven/versions/releases/net/neoforged/neoforge").await?;
    let prefix = neoforge_prefix(game);
    let mut out: Vec<String> = v["versions"].as_array().into_iter().flatten()
        .filter_map(|x| x.as_str()).filter(|x| x.starts_with(&prefix) && !x.contains("beta") && !x.contains("alpha"))
        .map(String::from).collect();
    if out.is_empty() {
        out = v["versions"].as_array().into_iter().flatten().filter_map(|x| x.as_str())
            .filter(|x| x.starts_with(&prefix)).map(String::from).collect();
    }
    Ok(out)
}

pub fn neoforge_prefix(game: &str) -> String { neo_prefix(game).unwrap_or_else(|| format!("{game}.")) }

/// The start of the NeoForge builds for a game version: 1.21.1 is "21.1.",
/// 1.21 is "21.0.", 26.3 is "26.3.0." (backend/loader-versions.js neoPrefix).
pub fn neo_prefix(game: &str) -> Option<String> {
    let p: Vec<&str> = game.trim().split('.').collect();
    if p[0].is_empty() || !p[0].chars().all(|c| c.is_ascii_digit()) { return None; }
    let at = |i: usize| p.get(i).copied().filter(|s| !s.is_empty());
    if p[0] == "1" { return at(1).map(|m| format!("{m}.{}.", at(2).unwrap_or("0"))); }
    at(1).map(|m| format!("{}.{m}.{}.", p[0], at(2).unwrap_or("0")))
}

/// Loader versions in order: numbers as numbers, anything else as text after them.
pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let split = |s: &str| s.split(['.', '-', '+']).map(String::from).collect::<Vec<_>>();
    let (pa, pb) = (split(a), split(b));
    for i in 0..pa.len().max(pb.len()) {
        let (sa, sb) = (pa.get(i).map(String::as_str).unwrap_or(""), pb.get(i).map(String::as_str).unwrap_or(""));
        let num = |s: &str| { let d: String = s.chars().take_while(|c| c.is_ascii_digit()).collect(); d.parse::<i64>().unwrap_or(-1) };
        let (na, nb) = (num(sa), num(sb));
        if na != nb { return na.cmp(&nb); }
        if na == -1 && sa != sb { return sa.cmp(sb); }
    }
    std::cmp::Ordering::Equal
}

pub async fn maven_versions(metadata_url: &str) -> Result<Vec<String>> {
    let r = http::CLIENT.get(metadata_url).send().await?;
    if !r.status().is_success() { anyhow::bail!("HTTP {}", r.status().as_u16()); }
    let xml = r.text().await?;
    Ok(regex::Regex::new(r"<version>([^<]+)</version>").unwrap().captures_iter(&xml).map(|c| c[1].to_string()).collect())
}

const FORGE_META: &str = "https://maven.minecraftforge.net/net/minecraftforge/forge/maven-metadata.xml";
const NEO_META: &str = "https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml";

/// `loader:versions`: Forge or NeoForge builds for a game version, newest first.
pub async fn builds(loader: &str, game: &str) -> Result<Vec<String>> {
    match loader {
        "neoforge" => {
            let Some(prefix) = neo_prefix(game) else { return Ok(vec![]) };
            let mut l: Vec<String> = maven_versions(NEO_META).await?.into_iter().filter(|v| v.starts_with(&prefix) && !v.contains("-beta")).collect();
            l.sort_by(|a, b| compare_versions(a, b));
            l.reverse();
            Ok(l)
        }
        "forge" => {
            let p = format!("{game}-");
            let mut l: Vec<String> = maven_versions(FORGE_META).await?.into_iter().filter_map(|v| v.strip_prefix(&p).map(String::from)).collect();
            l.sort_by(|a, b| compare_versions(a, b));
            l.reverse();
            Ok(l)
        }
        _ => Ok(vec![]),
    }
}

static SUPPORT: once_cell::sync::Lazy<parking_lot::Mutex<std::collections::HashMap<String, (i64, Value)>>> = once_cell::sync::Lazy::new(Default::default);

/// Which loaders have a build for a game version: true, false, or null when
/// it could not be asked.
pub async fn supported(game: &str) -> Value {
    if game.is_empty() { return json!({ "vanilla": true }); }
    if let Some((at, v)) = SUPPORT.lock().get(game).cloned() { if crate::profiles::now_ms() - at < 6 * 3600 * 1000 { return v; } }
    async fn any(url: String) -> Option<bool> {
        let r = http::CLIENT.get(url).send().await.ok()?;
        if !r.status().is_success() { return None; }
        r.json::<Value>().await.ok().map(|v| v.as_array().map(|a| !a.is_empty()).unwrap_or(false))
    }
    let e = urlencoding::encode(game).into_owned();
    let (fabric, quilt, forge, neo) = tokio::join!(
        any(format!("https://meta.fabricmc.net/v2/versions/loader/{e}")),
        any(format!("https://meta.quiltmc.org/v3/versions/loader/{e}")),
        async { maven_versions(FORGE_META).await.ok().map(|l| l.iter().any(|x| x.starts_with(&format!("{game}-")))) },
        async { match neo_prefix(game) { None => Some(false), Some(p) => maven_versions(NEO_META).await.ok().map(|l| l.iter().any(|x| x.starts_with(&p) && !x.contains("-beta"))) } },
    );
    let v = json!({ "vanilla": true, "fabric": fabric, "quilt": quilt, "forge": forge, "neoforge": neo });
    if [fabric, quilt, forge, neo].iter().all(|x| x.is_some()) { SUPPORT.lock().insert(game.to_string(), (crate::profiles::now_ms(), v.clone())); }
    v
}

/// The id of the version file to run, made first if it is not there yet.
pub async fn ensure(root: &Path, game: &str, loader: &str, loader_version: &str, java: Option<&Path>, log: &(dyn Fn(String) + Send + Sync)) -> Result<String> {
    let loader = normalize(loader);
    if loader == "vanilla" { return Ok(game.to_string()); }
    let lv = if loader_version.trim().is_empty() { latest(&loader, game).await? } else { loader_version.trim().to_string() };
    match loader.as_str() {
        "fabric" | "quilt" => {
            let url = if loader == "fabric" {
                format!("https://meta.fabricmc.net/v2/versions/loader/{game}/{lv}/profile/json")
            } else {
                format!("https://meta.quiltmc.org/v3/versions/loader/{game}/{lv}/profile/json")
            };
            let v: Value = http::get_json(&url).await.with_context(|| format!("{loader} {lv} for {game}"))?;
            let id = v["id"].as_str().ok_or_else(|| anyhow!("{loader} sent a version file with no id"))?.to_string();
            let dir = root.join("versions").join(&id);
            std::fs::create_dir_all(&dir)?;
            std::fs::write(dir.join(format!("{id}.json")), serde_json::to_vec_pretty(&v)?)?;
            Ok(id)
        }
        "forge" | "neoforge" => run_installer(root, game, &loader, &lv, java, log).await,
        l => bail!("No loader called {l}"),
    }
}

/// Java for a loader's installer: below normal priority, so its processors
/// (busy on every core for a while) do not starve the launcher's window, and
/// on Windows without a console window of its own.
pub fn background_java(java: &Path) -> tokio::process::Command {
    #[cfg(unix)]
    {
        if Path::new("/usr/bin/nice").exists() {
            let mut c = tokio::process::Command::new("/usr/bin/nice");
            c.arg("-n").arg("10").arg(java);
            return c;
        }
    }
    #[allow(unused_mut)]
    let mut c = tokio::process::Command::new(java);
    #[cfg(windows)]
    { c.creation_flags(0x0800_0000 | 0x0000_4000); } // CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS
    c
}

async fn run_installer(root: &Path, game: &str, loader: &str, lv: &str, java: Option<&Path>, log: &(dyn Fn(String) + Send + Sync)) -> Result<String> {
    let (url, label) = if loader == "neoforge" {
        (format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{lv}/neoforge-{lv}-installer.jar"), "NeoForge")
    } else {
        // Forge's builds are named game-build; a bare build number is the build for this game.
        let full = if lv.starts_with(&format!("{game}-")) { lv.to_string() } else { format!("{game}-{lv}") };
        (format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{full}/forge-{full}-installer.jar"), "Forge")
    };
    let cache = root.join(".installers");
    std::fs::create_dir_all(&cache)?;
    let jar = cache.join(url.rsplit('/').next().unwrap_or("installer.jar"));
    if !jar.exists() {
        log(format!("[{label}] Downloading the {label} {lv} installer"));
        http::download(&http::Fetch { url: url.clone(), dest: jar.clone(), sha1: None, size: None }).await?;
    }
    // The installer names the version it makes in its own version.json.
    let id = {
        let f = std::fs::File::open(&jar)?;
        let mut z = zip::ZipArchive::new(f).context("the installer is not a jar")?;
        let mut s = String::new();
        use std::io::Read;
        z.by_name("version.json").context("This installer is too old to install without a window (Forge before 1.13)")?.read_to_string(&mut s)?;
        let v: Value = serde_json::from_str(&s)?;
        v["id"].as_str().map(String::from).ok_or_else(|| anyhow!("the installer's version.json has no id"))?
    };
    if root.join("versions").join(&id).join(format!("{id}.json")).exists() { return Ok(id); }
    // It refuses to run without a launcher profile file to add itself to.
    let lp = root.join("launcher_profiles.json");
    if !lp.exists() { std::fs::write(&lp, br#"{"profiles":{}}"#)?; }
    let java = java.ok_or_else(|| anyhow!("{label} needs Java to install"))?;
    log(format!("[{label}] Installing {label} {lv}"));
    let out = background_java(java).arg("-jar").arg(&jar).arg("--installClient").arg(root)
        .current_dir(root).output().await.context("running the installer")?;
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    for line in text.lines().filter(|l| l.starts_with("Processor") || l.starts_with("Downloading library")) { log(format!("[{label}] {line}")); }
    if !out.status.success() {
        bail!("The {label} installer failed: {}", text.lines().rev().take(6).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>().join("\n"));
    }
    Ok(id)
}

#[cfg(test)]
mod prefix_tests {
    #[test]
    fn neo() {
        assert_eq!(super::neo_prefix("1.21.1").as_deref(), Some("21.1."));
        assert_eq!(super::neo_prefix("1.21").as_deref(), Some("21.0."));
        assert_eq!(super::neo_prefix("26.3").as_deref(), Some("26.3.0."));
        assert_eq!(super::neo_prefix("26.3.1").as_deref(), Some("26.3.1."));
        assert_eq!(super::neo_prefix("1").as_deref(), None);
        assert_eq!(super::compare_versions("21.1.10", "21.1.9"), std::cmp::Ordering::Greater);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn neoforge_names() {
        assert_eq!(neoforge_prefix("1.21.1"), "21.1.");
        assert_eq!(neoforge_prefix("1.21"), "21.0.");
        assert_eq!(neoforge_prefix("26.1"), "26.1.0.");
    }
}
