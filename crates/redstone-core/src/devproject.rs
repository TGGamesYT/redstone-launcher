//! A mod project as the launcher sees it, without running Gradle: which
//! loader, which Minecraft version, the run folder, the mod id and icon, the
//! Java it wants and how to run its Gradle -- and the jars a dev mod builds.
//! The rules of the Electron launcher's main.js, which every mod template
//! (Loom, ForgeGradle, NeoGradle, ModDevGradle, Architectury) satisfies.

use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const GRADLE_MARKERS: [&str; 6] = ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts", "gradlew", "gradlew.bat"];
const NOT_PROJECT_DIRS: [&str; 12] = ["build", ".gradle", ".git", "run", "runs", "src", "gradle", "node_modules", ".idea", "out", "logs", ".github"];

fn re(s: &str) -> regex::Regex { regex::Regex::new(s).unwrap() }

pub fn is_gradle_project(dir: &Path) -> bool { GRADLE_MARKERS.iter().any(|f| dir.join(f).exists()) }

/// The project a folder belongs to: at it or above it, the topmost of a run
/// of Gradle folders (a wrapper at the top beats a subproject's build file).
pub fn gradle_root_for(dir: &Path) -> Option<PathBuf> {
    let mut cur = std::path::absolute(dir).ok()?;
    let mut found = None;
    for _ in 0..8 {
        if is_gradle_project(&cur) { found = Some(cur.clone()); }
        let Some(up) = cur.parent().map(Path::to_path_buf) else { break };
        if up == cur { break; }
        cur = up;
        if found.is_some() && !is_gradle_project(&cur) { break; }
    }
    found
}

pub fn text(root: &Path, rel: &[&str]) -> String {
    let mut p = root.to_path_buf();
    for r in rel { p.push(r); }
    std::fs::read_to_string(p).unwrap_or_default()
}

fn kids(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).map(|r| r.flatten().filter(|e| e.path().is_dir()).map(|e| e.path()).collect()).unwrap_or_default();
    v.sort();
    v.into_iter().filter(|p| { let n = p.file_name().unwrap().to_string_lossy(); !n.starts_with('.') && !NOT_PROJECT_DIRS.contains(&n.as_ref()) }).collect()
}

/// The build scripts, the root's first, then two levels of subprojects.
pub fn script_files(root: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, left: u32, out: &mut Vec<PathBuf>) {
        for n in ["build.gradle", "build.gradle.kts", "settings.gradle", "settings.gradle.kts"] { let p = dir.join(n); if p.exists() { out.push(p); } }
        if left == 0 { return; }
        for k in kids(dir) { walk(&k, left - 1, out); }
    }
    let mut out = vec![];
    walk(root, 2, &mut out);
    out
}
pub fn scripts(root: &Path) -> String { script_files(root).iter().filter_map(|f| std::fs::read_to_string(f).ok()).collect::<Vec<_>>().join("\n") }

/// `name = value` from gradle.properties (the root's, then a subproject's).
pub fn gradle_prop(root: &Path, names: &[&str]) -> Option<String> {
    let mut files = vec![root.join("gradle.properties")];
    files.extend(kids(root).into_iter().map(|k| k.join("gradle.properties")));
    for f in files {
        let Ok(props) = std::fs::read_to_string(&f) else { continue };
        for n in names {
            if let Some(c) = re(&format!(r"(?mi)^[ \t]*{}[ \t]*[=:][ \t]*(.+?)[ \t]*\r?$", regex::escape(n))).captures(&props) {
                let v = c[1].trim().to_string();
                if !v.is_empty() { return Some(v); }
            }
        }
    }
    None
}

pub fn loader(root: &Path) -> Option<String> {
    let meta: [(&str, &[&str]); 4] = [
        ("quilt", &["src", "main", "resources", "quilt.mod.json"]), ("fabric", &["src", "main", "resources", "fabric.mod.json"]),
        ("neoforge", &["src", "main", "resources", "META-INF", "neoforge.mods.toml"]), ("forge", &["src", "main", "resources", "META-INF", "mods.toml"]),
    ];
    for (l, rel) in meta {
        let mut p = root.to_path_buf();
        for r in rel { p.push(r); }
        if !p.exists() { continue; }
        if l == "forge" && re(r"(?i)net\.neoforged").is_match(&scripts(root)) { return Some("neoforge".into()); }
        return Some(l.into());
    }
    let s = scripts(root);
    for (l, r) in [("quilt", r"(?i)org\.quiltmc[.\w]*loom|quilt-loom"), ("neoforge", r"(?i)net\.neoforged|neogradle|moddev(gradle)?|userdev"),
        ("forge", r"(?i)net\.minecraftforge\.gradle|ForgeGradle"), ("fabric", r"(?i)fabric-loom|net\.fabricmc")] {
        if re(r).is_match(&s) { return Some(l.into()); }
    }
    None
}

pub fn version(root: &Path) -> Option<String> {
    if let Some(p) = gradle_prop(root, &["minecraft_version", "minecraftVersion", "mc_version", "minecraft"]) {
        if let Some(c) = re(r"(\d+\.\d+(?:\.\d+)?(?:-\w+)?)\s*$").captures(&p) { return Some(c[1].to_string()); }
    }
    let s = scripts(root);
    if let Some(c) = re(r"com\.mojang:minecraft:([\w.\-+]+)").captures(&s) { return Some(c[1].to_string()); }
    if let Some(c) = re(r"net\.(?:minecraftforge|neoforged):forge:([\d.]+?)-").captures(&s).or_else(|| re(r#"mappings\s+channel:[^\n]*version:\s*["']([\d.]+)["']"#).captures(&s)) { return Some(c[1].to_string()); }
    if let Some(c) = re(r#"mappings\s+channel:\s*["']parchment["'][^\n]*version:\s*["'][\d.]+-(1\.\d+(?:\.\d+)?)["']"#).captures(&s) { return Some(c[1].to_string()); }
    if let Some(c) = re(r#"(?i)neoForge\s*(?:\{|\()[^})]*version\s*[=(]\s*["']v?(\d+)\.(\d+)\."#).captures(&s).or_else(|| re(r"(?i)net\.neoforged:neoforge:(\d+)\.(\d+)\.").captures(&s)) {
        return Some(format!("1.{}.{}", &c[1], &c[2]));
    }
    for toml in ["neoforge.mods.toml", "mods.toml"] {
        let t = text(root, &["src", "main", "resources", "META-INF", toml]);
        if let Some(c) = re(r#"modId\s*=\s*["']minecraft["'][\s\S]*?versionRange\s*=\s*["'][\[(]\s*(\d+\.\d+(?:\.\d+)?)"#).captures(&t) { return Some(c[1].to_string()); }
    }
    if let Ok(fmj) = serde_json::from_str::<Value>(&text(root, &["src", "main", "resources", "fabric.mod.json"])) {
        let want = &fmj["depends"]["minecraft"];
        let w = match want { Value::Array(a) => a.first().map(|x| x.as_str().unwrap_or("").to_string()).unwrap_or_default(), Value::String(s) => s.clone(), _ => String::new() };
        if !w.contains("${") { if let Some(c) = re(r"(\d+\.\d+(?:\.\d+)?)").captures(&w) { return Some(c[1].to_string()); } }
    }
    None
}

pub fn run_dir(root: &Path) -> PathBuf {
    let s = scripts(root);
    let rel = re(r#"runDir[\s=(]+["']([^"']+)["']"#).captures(&s).or_else(|| re(r#"workingDirectory[\s=(]+(?:project\.file\()?["']([^"']+)["']"#).captures(&s))
        .map(|c| c[1].to_string()).unwrap_or_else(|| "run".into());
    root.join(rel)
}

pub fn sets_username(root: &Path) -> bool { scripts(root).contains("--username") }

pub fn mod_id(root: &Path) -> Option<String> {
    gradle_prop(root, &["mod_id", "modid", "archives_base_name", "mod_name"])
        .or_else(|| serde_json::from_str::<Value>(&text(root, &["src", "main", "resources", "fabric.mod.json"])).ok().and_then(|j| j["id"].as_str().map(String::from)))
}

pub fn icon(root: &Path, mod_id: Option<&str>) -> Option<String> {
    use base64::Engine;
    let res = root.join("src/main/resources");
    let mut named: Vec<String> = vec![];
    if let Ok(f) = serde_json::from_str::<Value>(&text(root, &["src", "main", "resources", "fabric.mod.json"])) {
        match &f["icon"] { Value::String(s) => named.push(s.clone()), Value::Object(o) => named.extend(o.values().filter_map(|v| v.as_str().map(String::from))), _ => {} }
    }
    if let Ok(q) = serde_json::from_str::<Value>(&text(root, &["src", "main", "resources", "quilt.mod.json"])) {
        if let Some(i) = q.pointer("/quilt_loader/metadata/icon").and_then(|v| v.as_str()) { named.push(i.into()); }
    }
    for toml in ["neoforge.mods.toml", "mods.toml"] {
        if let Some(c) = re(r#"logoFile\s*=\s*["']([^"']+)["']"#).captures(&text(root, &["src", "main", "resources", "META-INF", toml])) { named.push(c[1].to_string()); }
    }
    if let Some(m) = mod_id { named.extend([format!("assets/{m}/icon.png"), format!("assets/{m}/logo.png"), format!("assets/{m}/textures/icon.png")]); }
    named.extend(["icon.png".into(), "logo.png".into(), "pack.png".into()]);
    for rel in named {
        let at = rel.split(['/', '\\']).filter(|s| !s.is_empty()).fold(res.clone(), |p, s| p.join(s));
        let Ok(m) = std::fs::metadata(&at) else { continue };
        if !m.is_file() || m.len() > 2 * 1024 * 1024 { continue; }
        let ext = at.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or("png".into());
        if let Ok(b) = std::fs::read(&at) { return Some(format!("data:image/{};base64,{}", if ext == "jpg" { "jpeg" } else { &ext }, base64::engine::general_purpose::STANDARD.encode(b))); }
    }
    None
}

// ── Java ───────────────────────────────────────────────────────────────────

/// The Java a Minecraft version wants, without asking Mojang.
pub fn java_for_minecraft(v: &str) -> u32 {
    let parts: Vec<i64> = v.split(['.', '-', '+']).map(|n| n.parse().unwrap_or(0)).collect();
    let old: &[(&[i64], u32)] = &[(&[1, 20, 5], 21), (&[1, 18, 0], 17), (&[1, 17, 0], 16)];
    let new: &[(&[i64], u32)] = &[(&[26, 0], 25)];
    let table = if parts.first() == Some(&1) { old } else { new };
    for (at, major) in table {
        for i in 0..at.len() {
            let x = parts.get(i).copied().unwrap_or(0);
            if x > at[i] { return *major; }
            if x < at[i] { break; }
            if i == at.len() - 1 { return *major; }
        }
    }
    if parts.first() == Some(&1) { 8 } else { 25 }
}

pub fn wrapper_version(root: &Path) -> Option<String> {
    let t = std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties")).ok()?.replace('\\', "");
    re(r"distributionUrl=.*?gradle-([\d.]+)-(?:bin|all)\.zip").captures(&t).map(|c| c[1].to_string())
}

pub fn compare_versions(a: &str, b: &str) -> std::cmp::Ordering {
    let (x, y): (Vec<&str>, Vec<&str>) = (a.split('.').collect(), b.split('.').collect());
    for i in 0..x.len().max(y.len()) {
        let p = |v: &[&str]| v.get(i).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
        match p(&x).cmp(&p(&y)) { std::cmp::Ordering::Equal => continue, o => return o }
    }
    std::cmp::Ordering::Equal
}

/// The Java range a Gradle can run on, from Gradle's compatibility table.
pub fn java_range_for_gradle(v: Option<&str>) -> (u32, u32) {
    let Some(v) = v else { return (8, 21) };
    for (at, max) in [("9.1", 25), ("9.0", 24), ("8.14", 24), ("8.10", 23), ("8.8", 22), ("8.5", 21), ("8.3", 20), ("8.0", 19), ("7.6", 19), ("7.5", 18), ("7.3", 17), ("7.0", 16), ("6.7", 15)] {
        if compare_versions(v, at) != std::cmp::Ordering::Less { return (if compare_versions(v, "9.0") != std::cmp::Ordering::Less { 17 } else { 8 }, max); }
    }
    (8, 14)
}

pub fn java_from_scripts(root: &Path, s: &str) -> Option<u32> {
    let number = |raw: &str| -> Option<u32> {
        if let Some(c) = re(r"^\s*(\d+)\s*$").captures(raw) { return c[1].parse().ok(); }
        let named = re(r"^(?:project|rootProject)\.").replace(raw, "").trim().to_string();
        if re(r"^[A-Za-z_][\w.]*$").is_match(&named) {
            let v = gradle_prop(root, &[&named]).or_else(|| gradle_prop(root, &[&named.replace('.', "_")]));
            if let Some(c) = v.as_deref().and_then(|v| re(r"^\s*(?:1\.)?(\d+)\s*$").captures(v)) { return c[1].parse().ok(); }
            if let Some(c) = re(&format!(r"(?:^|\n)\s*(?:def|val|var|int)\s+{}\s*=\s*(\d+)", regex::escape(&named))).captures(s) { return c[1].parse().ok(); }
        }
        None
    };
    if let Some(c) = re(r"JavaLanguageVersion\.of\(\s*([^)]+?)\s*\)").captures(s) {
        let raw = c[1].trim_matches(|ch| ch == '"' || ch == '\'');
        if let Some(n) = number(raw) { return Some(n); }
    }
    for r in [r"JavaVersion\.VERSION_1_(\d+)", r"JavaVersion\.VERSION_(\d+)", r#"(?:source|target)Compatibility\s*=?\s*["']?(?:1\.)?(\d+)["']?"#,
        r#"JavaVersion\.toVersion\(\s*["']?(?:1\.)?(\d+)["']?\s*\)"#, r"release(?:\.set\(|\s*=\s*)\s*(\d+)",
        r#"(?i)(?:^|\n)[ \t]*(?:def|val|var|int|final[ \t]+int)?[ \t]*(?:target)?java_?version[ \t]*=[ \t]*["']?(?:1\.)?(\d+)["']?[ \t]*(?:$|\n)"#] {
        if let Some(c) = re(r).captures(s) { return c[1].parse().ok(); }
    }
    None
}

/// A JDK the project pins in gradle.properties, when it is there.
pub fn own_java_home(root: &Path) -> Option<PathBuf> {
    let h = gradle_prop(root, &["org.gradle.java.home"])?.replace("\\\\", "\\").replace("\\:", ":");
    let p = PathBuf::from(h);
    p.exists().then_some(p)
}

pub fn required_java(root: &Path, mc_java: Option<u32>) -> u32 {
    let (min, max) = java_range_for_gradle(wrapper_version(root).as_deref());
    let clamp = |n: u32| n.clamp(min, max);
    if let Some(n) = java_from_scripts(root, &scripts(root)) { return clamp(n); }
    if let Some(c) = gradle_prop(root, &["java_version", "javaVersion", "java"]).as_deref().and_then(|p| re(r"^\s*(?:1\.)?(\d+)\s*$").captures(p).and_then(|c| c[1].parse().ok())) { return clamp(c); }
    if let Some(j) = mc_java { return clamp(j); }
    if let Some(mc) = gradle_prop(root, &["minecraft_version", "minecraftVersion", "mc_version", "minecraft"]) {
        return clamp(java_for_minecraft(re(r"^.*:").replace(&mc, "").as_ref()));
    }
    clamp(17)
}

/// The same, allowed to ask Mojang for the version's own Java.
pub async fn java_major(root: &Path) -> u32 {
    if java_from_scripts(root, &scripts(root)).is_some() { return required_java(root, None); }
    if gradle_prop(root, &["java_version", "javaVersion", "java"]).map(|p| re(r"^\s*(?:1\.)?\d+\s*$").is_match(&p)).unwrap_or(false) { return required_java(root, None); }
    if let Some(mc) = gradle_prop(root, &["minecraft_version", "minecraftVersion", "mc_version", "minecraft"]) {
        let mc = re(r"^.*:").replace(&mc, "").into_owned();
        if let Ok(j) = mc_java_online(&mc).await { return required_java(root, Some(j)); }
    }
    required_java(root, None)
}

async fn mc_java_online(v: &str) -> Result<u32> {
    let m: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
    let url = m["versions"].as_array().into_iter().flatten().find(|x| x["id"] == v).and_then(|x| x["url"].as_str()).ok_or_else(|| anyhow!("unknown version"))?.to_string();
    let j: Value = crate::http::get_json(&url).await?;
    Ok(j["javaVersion"]["majorVersion"].as_u64().ok_or_else(|| anyhow!("no java"))? as u32)
}

// ── Gradle ─────────────────────────────────────────────────────────────────

pub fn gradle_on_path() -> Option<PathBuf> {
    let names: &[&str] = if cfg!(windows) { &["gradle.bat", "gradle.cmd", "gradle.exe", "gradle"] } else { &["gradle"] };
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

/// The distribution the wrapper's settings name: (url, version).
pub fn wrapper_distribution(root: &Path) -> Option<(String, String)> {
    let t = std::fs::read_to_string(root.join("gradle/wrapper/gradle-wrapper.properties")).ok()?;
    let raw = re(r"distributionUrl\s*=\s*(\S+)").captures(&t)?[1].to_string();
    let url = re(r"\\(.)").replace_all(&raw, "$1").into_owned();
    let v = re(r"gradle-([\d.]+(?:-\w+)?)-(?:bin|all)\.zip").captures(&url)?[1].to_string();
    url.starts_with("http").then_some((url, v))
}

fn launcher_jar(dir: &Path) -> Option<PathBuf> {
    let r = re(r"^gradle-launcher-[\d.]+.*\.jar$");
    std::fs::read_dir(dir.join("lib")).ok()?.flatten().map(|e| e.path()).find(|p| r.is_match(&p.file_name().unwrap().to_string_lossy()))
}

async fn fetch_distribution(dists: &Path, url: &str, version: &str, say: &(dyn Fn(String) + Send + Sync)) -> Result<PathBuf> {
    let home = dists.join(version);
    if let Some(j) = launcher_jar(&home) { return Ok(j); }
    say(format!("[INFO] This project asks for Gradle {version} and does not carry it. Fetching it once…"));
    let tmp = std::env::temp_dir().join(format!("gradle-{version}-{}.zip", crate::profiles::now_ms()));
    crate::http::download(&crate::http::Fetch { url: url.into(), dest: tmp.clone(), sha1: None, size: None }).await?;
    let (t2, h2) = (tmp.clone(), home.clone());
    let r = tokio::task::spawn_blocking(move || -> Result<()> {
        let mut z = zip::ZipArchive::new(std::fs::File::open(&t2)?)?;
        for i in 0..z.len() {
            let mut e = z.by_index(i)?;
            let name = e.name().replace('\\', "/");
            let rel: Vec<&str> = name.split('/').skip(1).collect();
            let rel = rel.join("/");
            if rel.is_empty() { continue; }
            let Some(dest) = crate::paths::inside(&h2, &rel) else { continue };
            if e.is_dir() { std::fs::create_dir_all(&dest)?; continue; }
            if let Some(p) = dest.parent() { std::fs::create_dir_all(p)?; }
            let mut f = std::fs::File::create(&dest)?;
            std::io::copy(&mut e, &mut f)?;
            #[cfg(unix)]
            if let Some(m) = e.unix_mode() { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(m)); }
        }
        Ok(())
    }).await?;
    let _ = std::fs::remove_file(&tmp);
    r?;
    launcher_jar(&home).ok_or_else(|| anyhow!("Gradle {version} did not unpack into anything runnable"))
}

/// How to run a project's Gradle: the program, what goes before the task,
/// and how it is said.
pub struct Invocation { pub file: PathBuf, pub lead: Vec<String>, pub how: String }

pub async fn invocation(root: &Path, java: Option<&Path>, dists: &Path, say: &(dyn Fn(String) + Send + Sync)) -> Option<Invocation> {
    let jar = root.join("gradle/wrapper/gradle-wrapper.jar");
    if let Some(j) = java {
        if jar.exists() {
            return Some(Invocation { file: j.into(), lead: vec!["-Dorg.gradle.appname=gradlew".into(), "-classpath".into(), jar.to_string_lossy().into(), "org.gradle.wrapper.GradleWrapperMain".into()], how: "the project's own Gradle wrapper".into() });
        }
        if let Some((url, v)) = wrapper_distribution(root) {
            match fetch_distribution(dists, &url, &v, say).await {
                Ok(l) => return Some(Invocation { file: j.into(), lead: vec!["-classpath".into(), l.to_string_lossy().into(), "org.gradle.launcher.GradleMain".into()], how: format!("Gradle {v}, which this project's wrapper asks for") }),
                Err(e) => say(format!("[WARN] Gradle {v} could not be fetched: {e}")),
            }
        }
    }
    let script = root.join(if cfg!(windows) { "gradlew.bat" } else { "gradlew" });
    if script.exists() {
        #[cfg(unix)]
        { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)); }
        return Some(Invocation { file: script, lead: vec![], how: "the project's gradlew".into() });
    }
    gradle_on_path().map(|p| Invocation { how: format!("the Gradle on your PATH ({})", p.display()), file: p, lead: vec![] })
}

/// A command for it: a .bat through cmd.exe with its arguments kept apart.
pub fn command(file: &Path, args: &[String]) -> std::process::Command {
    let bat = file.extension().map(|e| { let e = e.to_string_lossy().to_lowercase(); e == "bat" || e == "cmd" }).unwrap_or(false);
    let mut c = if cfg!(windows) && bat {
        let mut c = std::process::Command::new(std::env::var("ComSpec").unwrap_or("cmd.exe".into()));
        c.args(["/d", "/s", "/c"]).arg(file);
        c
    } else { std::process::Command::new(file) };
    c.args(args);
    #[cfg(windows)]
    { use std::os::windows::process::CommandExt; c.creation_flags(0x08000000); }
    c
}

/// Everything the creator shows about a picked folder.
pub fn info(picked: &Path, dists: &Path) -> Value {
    let root = gradle_root_for(picked).or_else(|| is_gradle_project(picked).then(|| picked.to_path_buf()));
    let Some(root) = root else {
        return json!({ "success": false, "picked": picked, "error": "There is no Gradle project there. Pick the folder with build.gradle and gradlew in it." });
    };
    let wrapper = root.join("gradlew").exists() || root.join("gradlew.bat").exists();
    let l = loader(&root);
    let id = mod_id(&root);
    let how = if root.join("gradle/wrapper/gradle-wrapper.jar").exists() { Some("through its own Gradle wrapper".to_string()) }
        else if let Some((_, v)) = wrapper_distribution(&root) { Some(format!("with Gradle {v}, which its wrapper asks for (fetched once)")) }
        else if wrapper { Some("through its gradlew".into()) }
        else if gradle_on_path().is_some() { Some("with the Gradle on your PATH".into()) } else { None };
    let _ = dists;
    json!({
        "success": true, "picked": std::path::absolute(picked).unwrap_or(picked.to_path_buf()), "root": root, "name": root.file_name().map(|n| n.to_string_lossy().into_owned()),
        "dir": run_dir(&root), "task": "runClient", "loader": l.clone().unwrap_or("fabric".into()), "knownLoader": l.is_some(),
        "version": version(&root), "loaderVersion": gradle_prop(&root, &["loader_version", "fabric_loader_version", "neoforge_version", "forge_version"]).unwrap_or_default(),
        "modId": id, "icon": icon(&root, id.as_deref()), "java": required_java(&root, None), "wrapper": wrapper, "gradleHow": how, "setsUsername": sets_username(&root),
    })
}

// ── Built jars ─────────────────────────────────────────────────────────────

/// A jar's mod id and the loaders it is for.
pub fn jar_mod_info(jar: &Path) -> Option<(String, Vec<&'static str>)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(jar).ok()?).ok()?;
    let mut get = |n: &str| -> Option<String> { let mut e = z.by_name(n).ok()?; let mut s = String::new(); std::io::Read::read_to_string(&mut e, &mut s).ok()?; Some(s) };
    if let Some(j) = get("fabric.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) { if let Some(id) = j["id"].as_str() { return Some((id.into(), vec!["fabric", "quilt"])); } }
    if let Some(j) = get("quilt.mod.json").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        if let Some(id) = j.pointer("/quilt_loader/id").and_then(|v| v.as_str()).or(j["id"].as_str()) { return Some((id.into(), vec!["quilt", "fabric"])); }
    }
    let neo = get("META-INF/neoforge.mods.toml");
    let forge = get("META-INF/mods.toml");
    if let Some(t) = neo.as_ref().or(forge.as_ref()) {
        if let Some(c) = re(r#"modId\s*=\s*["']([^"']+)["']"#).captures(t) { return Some((c[1].into(), if neo.is_some() { vec!["neoforge"] } else { vec!["forge", "neoforge"] })); }
    }
    if let Some(a) = get("mcmod.info").and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
        let m = if a.is_array() { a[0].clone() } else { a["modList"][0].clone() };
        if let Some(id) = m["modid"].as_str() { return Some((id.into(), vec!["forge"])); }
    }
    if let Some(y) = get("plugin.yml").or_else(|| get("paper-plugin.yml")) {
        if let Some(c) = re(r#"(?m)^name:\s*["']?([^"'\r\n]+)["']?\s*$"#).captures(&y) { return Some((c[1].trim().into(), vec!["paper", "purpur", "folia", "spigot", "bukkit"])); }
    }
    None
}

fn build_jar(n: &str) -> bool { n.to_lowercase().ends_with(".jar") && !re(r"(?i)-(sources|dev|javadoc|slim)\.jar$").is_match(n) }

/// Real build jars in a folder, newest first: (name, mtime ms).
pub fn jars(folder: &Path) -> Vec<(String, i64)> {
    let mut v: Vec<(String, i64)> = std::fs::read_dir(folder).map(|r| r.flatten().filter_map(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        if !build_jar(&n) { return None; }
        let m = e.metadata().ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis() as i64;
        Some((n, m))
    }).collect()).unwrap_or_default();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    v
}
pub fn newest_jar(folder: &Path) -> Option<PathBuf> { jars(folder).first().map(|(n, _)| folder.join(n)) }

/// What a build was when copied in: name, size and time.
pub fn build_stamp(f: &Path) -> Option<String> {
    let m = std::fs::metadata(f).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_millis();
    Some(format!("{}|{}|{}", f.file_name()?.to_string_lossy(), m.len(), t))
}

/// The folder a dev mod's jars are in, and its project root, from whichever
/// of the project, its build folder or build/libs was picked.
pub fn resolve_dev_folder(picked: &Path) -> (PathBuf, Option<PathBuf>) {
    let cands = [picked.to_path_buf(), picked.join("libs"), picked.join("build/libs")];
    let jar_dir = cands.iter().find(|d| newest_jar(d).is_some()).cloned().unwrap_or_else(|| {
        if is_gradle_project(picked) { picked.join("build/libs") } else if picked.join("libs").exists() { picked.join("libs") } else { picked.to_path_buf() }
    });
    let root = gradle_root_for(&jar_dir);
    (jar_dir, root)
}

/// Waits until a jar stops changing and opens as a zip (a build writes it in place).
pub async fn wait_for_stable_jar(f: &Path) -> bool {
    let sig = |f: &Path| std::fs::metadata(f).ok().map(|m| (m.len(), m.modified().ok()));
    let mut last = None;
    for _ in 0..40 {
        let Some(s) = sig(f) else { return false };
        if Some(s) == last && s.0 > 0 && std::fs::File::open(f).ok().and_then(|x| zip::ZipArchive::new(x).ok()).map(|z| z.len() > 0).unwrap_or(false) { return true; }
        last = Some(s);
        tokio::time::sleep(std::time::Duration::from_millis(150)).await;
    }
    false
}

/// Removes the copies of a mod in a folder (by the dev name or the mod id),
/// and says whether every one of them was switched off.
pub fn clear_dev_jars(mods: &Path, dest_name: &str, mod_id: &str, built_id: Option<&str>) -> bool {
    let (mut found, mut off) = (0, 0);
    for e in std::fs::read_dir(mods).into_iter().flatten().flatten() {
        let f = e.file_name().to_string_lossy().into_owned();
        let lf = f.to_lowercase();
        if !(lf.ends_with(".jar") || lf.ends_with(".jar.disabled")) { continue; }
        let bare = if lf.ends_with(".disabled") { &f[..f.len() - 9] } else { &f[..] };
        let mine = bare == dest_name || jar_mod_info(&e.path()).map(|(id, _)| id == mod_id || Some(id.as_str()) == built_id).unwrap_or(false);
        if !mine { continue; }
        found += 1;
        if lf.ends_with(".disabled") { off += 1; }
        let _ = std::fs::remove_file(e.path());
    }
    found > 0 && off == found
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_a_project() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path().join("mymod");
        std::fs::create_dir_all(r.join("src/main/resources")).unwrap();
        std::fs::create_dir_all(r.join("gradle/wrapper")).unwrap();
        std::fs::write(r.join("build.gradle"), "plugins { id 'fabric-loom' version '1.9' }\ndef targetJavaVersion = 21\njava { toolchain { languageVersion = JavaLanguageVersion.of(targetJavaVersion) } }\nloom { runs { client { runDir 'runs/client' } } }\n").unwrap();
        std::fs::write(r.join("gradle.properties"), "minecraft_version=1.21.4\nloader_version=0.16.10\nmod_id = mymod\n").unwrap();
        std::fs::write(r.join("gradle/wrapper/gradle-wrapper.properties"), "distributionUrl=https\\://services.gradle.org/distributions/gradle-8.12-bin.zip\n").unwrap();
        std::fs::write(r.join("src/main/resources/fabric.mod.json"), r#"{"id":"mymod","icon":"assets/mymod/icon.png"}"#).unwrap();
        let i = info(&r.join("src"), Path::new("/nowhere"));
        assert_eq!(i["root"], json!(r));
        assert_eq!(i["loader"], "fabric");
        assert_eq!(i["version"], "1.21.4");
        assert_eq!(i["loaderVersion"], "0.16.10");
        assert_eq!(i["modId"], "mymod");
        assert_eq!(i["java"], 21);
        assert_eq!(i["dir"], json!(r.join("runs/client")));
        assert_eq!(i["gradleHow"], "with Gradle 8.12, which its wrapper asks for (fetched once)");
        assert_eq!(java_for_minecraft("26.3"), 25);
        assert_eq!(java_for_minecraft("1.20.4"), 17);
        assert_eq!(java_range_for_gradle(Some("8.12")), (8, 23));
    }
}
