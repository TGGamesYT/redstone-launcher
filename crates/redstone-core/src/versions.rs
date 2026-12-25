//! Minecraft's own files for a version: its version file (and the one a
//! loader's version file builds on), the libraries, the natives, the assets
//! and the client jar. Laid out as the official launcher and the Electron
//! app did: `versions/<id>/<id>.json|.jar` and `libraries/` in the instance,
//! `assets/` shared.

use crate::http::{self, Fetch, OnProgress};
use crate::rules;
use anyhow::{anyhow, bail, Context, Result};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub const MANIFEST_URL: &str = "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
const RESOURCES: &str = "https://resources.download.minecraft.net";
const LIBRARIES: &str = "https://libraries.minecraft.net/";

pub async fn manifest() -> Result<Value> { http::get_json(MANIFEST_URL).await }

/// A version's file: from disk if it is there, else from the manifest, and
/// written to disk either way.
pub async fn version_json(root: &Path, id: &str) -> Result<Value> {
    let file = root.join("versions").join(id).join(format!("{id}.json"));
    if let Ok(t) = std::fs::read_to_string(&file) {
        if let Ok(v) = serde_json::from_str::<Value>(&t) { return Ok(v); }
    }
    let m = manifest().await?;
    let entry = m["versions"].as_array().and_then(|a| a.iter().find(|v| v["id"] == id))
        .ok_or_else(|| anyhow!("Minecraft {id} is not a version Mojang lists"))?;
    let url = entry["url"].as_str().ok_or_else(|| anyhow!("no url for {id}"))?;
    let v: Value = http::get_json(url).await?;
    std::fs::create_dir_all(file.parent().unwrap())?;
    std::fs::write(&file, serde_json::to_vec_pretty(&v)?)?;
    Ok(v)
}

/// A version file with what it inherits from folded in: a loader's file
/// names the game version it builds on and lists only what it adds.
pub async fn resolved(root: &Path, id: &str) -> Result<Value> {
    let mut v = version_json(root, id).await?;
    let mut depth = 0;
    while let Some(parent) = v["inheritsFrom"].as_str().map(String::from) {
        depth += 1;
        if depth > 5 { bail!("{id} inherits too deep"); }
        let p = Box::pin(version_json(root, &parent)).await?;
        v = merge(p, v);
    }
    Ok(v)
}

/// `child` laid over `parent`: its libraries first, the arguments of both,
/// and anything it does not say taken from the parent.
pub fn merge(parent: Value, child: Value) -> Value {
    let mut out = parent.clone();
    let (Some(o), Some(c)) = (out.as_object_mut(), child.as_object()) else { return child };
    for (k, v) in c {
        match k.as_str() {
            "libraries" => {
                let mut libs = v.as_array().cloned().unwrap_or_default();
                libs.extend(parent["libraries"].as_array().cloned().unwrap_or_default());
                o.insert(k.clone(), Value::Array(libs));
            }
            "arguments" => {
                let mut args = parent["arguments"].clone();
                if !args.is_object() { args = json!({}); }
                for kind in ["game", "jvm"] {
                    let mut a = args[kind].as_array().cloned().unwrap_or_default();
                    a.extend(v[kind].as_array().cloned().unwrap_or_default());
                    args[kind] = Value::Array(a);
                }
                o.insert(k.clone(), args);
            }
            "inheritsFrom" => {}
            _ => { o.insert(k.clone(), v.clone()); }
        }
    }
    // The jar is the game's, unless the child names its own.
    if child.get("jar").is_none() {
        if let Some(pid) = parent["id"].as_str() { o.insert("jar".into(), json!(pid)); }
    }
    o.remove("inheritsFrom");
    out
}

/// "group:artifact:version[:classifier][@ext]" -> its path in a Maven repository.
pub fn maven_path(name: &str) -> Option<String> {
    let (coords, ext) = match name.split_once('@') { Some((c, e)) => (c, e), None => (name, "jar") };
    let p: Vec<&str> = coords.split(':').collect();
    if p.len() < 3 { return None; }
    let (g, a, v) = (p[0].replace('.', "/"), p[1], p[2]);
    let file = match p.get(3) { Some(c) => format!("{a}-{v}-{c}.{ext}"), None => format!("{a}-{v}.{ext}") };
    Some(format!("{g}/{a}/{v}/{file}"))
}

/// group:artifact[:classifier], for telling two versions of one library apart
/// from two different libraries.
fn lib_key(name: &str) -> String {
    let p: Vec<&str> = name.split('@').next().unwrap_or("").split(':').collect();
    match p.len() { 0..=2 => name.to_string(), 3 => format!("{}:{}", p[0], p[1]), _ => format!("{}:{}:{}", p[0], p[1], p[3]) }
}

fn natives_classifier(lib: &Value) -> Option<String> {
    let key = lib["natives"][rules::os_name()].as_str()?;
    Some(key.replace("${arch}", rules::arch_bits()))
}

/// What a version needs from the libraries: the jars that go on the class
/// path, and the archives whose native code is unpacked beside the game.
pub struct LibPlan {
    pub fetch: Vec<Fetch>,
    pub classpath: Vec<PathBuf>,
    pub natives: Vec<(PathBuf, Vec<String>)>,
}

pub fn libraries(v: &Value, libdir: &Path) -> LibPlan {
    let mut plan = LibPlan { fetch: vec![], classpath: vec![], natives: vec![] };
    let mut seen = HashSet::new();
    for lib in v["libraries"].as_array().into_iter().flatten() {
        if !rules::allowed(lib.get("rules"), &[]) { continue; }
        let name = lib["name"].as_str().unwrap_or("");
        let excl: Vec<String> = lib.pointer("/extract/exclude").and_then(|e| e.as_array())
            .map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default();
        // Old-style natives: a separate classifier download, unpacked, never on the class path.
        if let Some(cls) = natives_classifier(lib) {
            let art = &lib["downloads"]["classifiers"][&cls];
            let path = art["path"].as_str().map(String::from)
                .or_else(|| maven_path(&format!("{name}:{cls}")));
            if let Some(path) = path {
                let dest = libdir.join(&path);
                let url = art["url"].as_str().map(String::from)
                    .unwrap_or_else(|| format!("{}{}", lib["url"].as_str().unwrap_or(LIBRARIES), path));
                plan.fetch.push(Fetch { url, dest: dest.clone(), sha1: art["sha1"].as_str().map(String::from), size: art["size"].as_u64() });
                plan.natives.push((dest, excl.clone()));
            }
            if lib.pointer("/downloads/artifact").is_none() { continue; }
        }
        let key = lib_key(name);
        if !seen.insert(key) { continue; }   // the child's copy wins, being listed first
        let art = &lib["downloads"]["artifact"];
        let path = match art["path"].as_str() { Some(p) => p.to_string(), None => match maven_path(name) { Some(p) => p, None => continue } };
        let dest = libdir.join(&path);
        let url = art["url"].as_str().map(String::from)
            .unwrap_or_else(|| { let base = lib["url"].as_str().unwrap_or(LIBRARIES); format!("{}{}{}", base, if base.ends_with('/') { "" } else { "/" }, path) });
        // An empty url is a file a loader's installer made itself.
        if !url.is_empty() && !url.ends_with('/') {
            plan.fetch.push(Fetch { url, dest: dest.clone(), sha1: art["sha1"].as_str().map(String::from), size: art["size"].as_u64() });
        }
        // New-style natives (1.19+) are ordinary jars with a "natives-" classifier:
        // on the class path, and unpacked as well so java.library.path finds them.
        if name.split(':').nth(3).map(|c| c.starts_with("natives-")).unwrap_or(false) {
            plan.natives.push((dest.clone(), excl));
        }
        plan.classpath.push(dest);
    }
    plan
}

/// The native code out of the natives archives, into `dir`.
pub fn extract_natives(list: &[(PathBuf, Vec<String>)], dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    for (jar, exclude) in list {
        let f = std::fs::File::open(jar).with_context(|| format!("opening {}", jar.display()))?;
        let mut z = zip::ZipArchive::new(f)?;
        for i in 0..z.len() {
            let mut e = z.by_index(i)?;
            let name = e.name().to_string();
            if e.is_dir() || name.starts_with("META-INF") || exclude.iter().any(|x| name.starts_with(x.as_str())) { continue; }
            let lower = name.to_ascii_lowercase();
            if !(lower.ends_with(".so") || lower.ends_with(".dll") || lower.ends_with(".dylib") || lower.ends_with(".jnilib")) { continue; }
            let base = Path::new(&name).file_name().map(|x| x.to_owned()).unwrap_or_default();
            let out = dir.join(base);
            let mut w = std::fs::File::create(&out)?;
            std::io::copy(&mut e, &mut w)?;
        }
    }
    Ok(())
}

/// The asset index and every object in it. Returns the index's id.
pub async fn assets(v: &Value, assets_root: &Path, game_dir: &Path, verify: bool, on: Option<OnProgress>) -> Result<String> {
    let ai = &v["assetIndex"];
    let id = ai["id"].as_str().or(v["assets"].as_str()).unwrap_or("legacy").to_string();
    let idx_file = assets_root.join("indexes").join(format!("{id}.json"));
    if let Some(url) = ai["url"].as_str() {
        http::download_all(vec![Fetch { url: url.into(), dest: idx_file.clone(), sha1: ai["sha1"].as_str().map(String::from), size: None }], verify, 1, None).await?;
    }
    let index: Value = serde_json::from_slice(&std::fs::read(&idx_file).with_context(|| format!("asset index {id}"))?)?;
    let mut list = vec![];
    let mut named = vec![];
    for (name, o) in index["objects"].as_object().into_iter().flatten() {
        let Some(h) = o["hash"].as_str() else { continue };
        let dest = assets_root.join("objects").join(&h[..2]).join(h);
        list.push(Fetch { url: format!("{RESOURCES}/{}/{}", &h[..2], h), dest: dest.clone(), sha1: Some(h.into()), size: o["size"].as_u64() });
        named.push((name.clone(), dest));
    }
    http::download_all(list, verify, 32, on).await?;
    // Old versions read assets by name: from assets/virtual/legacy, or from
    // the game folder's resources.
    let to = if index["map_to_resources"].as_bool() == Some(true) { Some(game_dir.join("resources")) }
        else if index["virtual"].as_bool() == Some(true) { Some(assets_root.join("virtual").join(&id)) } else { None };
    if let Some(to) = to {
        for (name, src) in named {
            let Some(dest) = crate::paths::inside(&to, &name) else { continue };
            if dest.exists() { continue; }
            if let Some(d) = dest.parent() { std::fs::create_dir_all(d)?; }
            let _ = std::fs::copy(&src, &dest);
        }
    }
    Ok(id)
}

/// The client jar and the logging config, beside the version file.
pub fn client_fetches(v: &Value, root: &Path, assets_root: &Path) -> Vec<Fetch> {
    let mut out = vec![];
    let jar_id = v["jar"].as_str().or(v["id"].as_str()).unwrap_or("").to_string();
    if let Some(c) = v.pointer("/downloads/client") {
        out.push(Fetch { url: c["url"].as_str().unwrap_or("").into(), dest: root.join("versions").join(&jar_id).join(format!("{jar_id}.jar")),
            sha1: c["sha1"].as_str().map(String::from), size: c["size"].as_u64() });
    }
    if let Some(f) = v.pointer("/logging/client/file") {
        if let (Some(id), Some(url)) = (f["id"].as_str(), f["url"].as_str()) {
            out.push(Fetch { url: url.into(), dest: assets_root.join("log_configs").join(id), sha1: f["sha1"].as_str().map(String::from), size: f["size"].as_u64() });
        }
    }
    out
}

/// The game jar on the class path: always under the version's OWN name, as
/// the official launcher does. A loader's version runs a copy of the game's
/// jar named after the loader version -- which matters, because NeoForge and
/// Forge tell their bootstrap to skip exactly `${version_name}.jar`; under the
/// game's name it is loaded twice and the game stops ("Module minecraft
/// contains package ...").
pub fn client_jar(v: &Value, root: &Path) -> Result<PathBuf> {
    let id = v["id"].as_str().unwrap_or("");
    let own = root.join("versions").join(id).join(format!("{id}.jar"));
    let jar_id = v["jar"].as_str().unwrap_or(id);
    if jar_id != id {
        let src = root.join("versions").join(jar_id).join(format!("{jar_id}.jar"));
        let stale = match (std::fs::metadata(&own), std::fs::metadata(&src)) {
            (Ok(a), Ok(b)) => a.len() != b.len(),
            (Err(_), Ok(_)) => true,
            _ => false,
        };
        if stale { std::fs::copy(&src, &own).with_context(|| format!("copying the {jar_id} jar for {id}"))?; }
    }
    Ok(own)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn maven() {
        assert_eq!(maven_path("net.fabricmc:fabric-loader:0.16.10").unwrap(), "net/fabricmc/fabric-loader/0.16.10/fabric-loader-0.16.10.jar");
        assert_eq!(maven_path("org.lwjgl:lwjgl:3.3.3:natives-linux").unwrap(), "org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-linux.jar");
        assert_eq!(maven_path("a.b:c:1@zip").unwrap(), "a/b/c/1/c-1.zip");
    }
    #[test]
    fn child_libraries_win_and_arguments_add_up() {
        let parent = json!({ "id": "1.21.4", "mainClass": "net.minecraft.client.main.Main",
            "libraries": [{ "name": "org.ow2.asm:asm:9.6" }, { "name": "com.mojang:brigadier:1.0" }],
            "arguments": { "game": ["--a"], "jvm": ["-Dx"] } });
        let child = json!({ "id": "fabric", "inheritsFrom": "1.21.4", "mainClass": "net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries": [{ "name": "org.ow2.asm:asm:9.7", "url": "https://maven.fabricmc.net/" }],
            "arguments": { "game": [], "jvm": ["-Dy"] } });
        let m = merge(parent, child);
        assert_eq!(m["mainClass"], "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(m["jar"], "1.21.4");
        assert_eq!(m["arguments"]["jvm"], json!(["-Dx", "-Dy"]));
        let plan = libraries(&m, Path::new("/l"));
        let cp: Vec<String> = plan.classpath.iter().map(|p| p.to_string_lossy().into_owned()).collect();
        assert_eq!(cp, vec!["/l/org/ow2/asm/asm/9.7/asm-9.7.jar", "/l/com/mojang/brigadier/1.0/brigadier-1.0.jar"]);
        assert_eq!(plan.fetch[0].url, "https://maven.fabricmc.net/org/ow2/asm/asm/9.7/asm-9.7.jar");
    }
}
