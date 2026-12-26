//! The Java a version runs on. The setting's own Java if it is the right
//! one; else Mojang's own runtime for that version (what the official
//! launcher uses); where Mojang has none for this machine (Linux on ARM), an
//! Eclipse Temurin JRE of the major version asked for; and last, a Java
//! already on the system. On a phone, Amethyst brings its own and this is
//! not used.

use crate::http::{self, Fetch, OnProgress};
use anyhow::{anyhow, bail, Context, Result};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const RUNTIMES: &str = "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

/// Mojang's name for this machine, if it publishes runtimes for it.
fn mojang_platform() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("linux", "x86_64") => Some("linux"),
        ("linux", "x86") => Some("linux-i386"),
        ("macos", "x86_64") => Some("mac-os"),
        ("macos", "aarch64") => Some("mac-os-arm64"),
        ("windows", "x86_64") => Some("windows-x64"),
        ("windows", "x86") => Some("windows-x86"),
        ("windows", "aarch64") => Some("windows-arm64"),
        _ => None,
    }
}

fn exe() -> &'static str { if cfg!(windows) { "javaw.exe" } else { "java" } }

/// The java binary inside an unpacked runtime, wherever its layout puts it.
pub fn java_in(home: &Path) -> Option<PathBuf> {
    for sub in ["bin", "jre.bundle/Contents/Home/bin", "Contents/Home/bin"] {
        let p = home.join(sub).join(exe());
        if p.exists() { return Some(p); }
    }
    // Temurin archives unpack into one folder named after the build.
    for e in std::fs::read_dir(home).ok()?.flatten() {
        if e.path().is_dir() {
            for sub in ["bin", "Contents/Home/bin"] {
                let p = e.path().join(sub).join(exe());
                if p.exists() { return Some(p); }
            }
        }
    }
    None
}

/// The major version a java binary reports, by running it.
pub fn major_of(java: &Path) -> Option<u32> {
    let out = Command::new(java).arg("-version").output().ok()?;
    let text = String::from_utf8_lossy(&out.stderr).to_string() + &String::from_utf8_lossy(&out.stdout);
    let v = text.split('"').nth(1)?;
    let mut parts = v.split(|c: char| c == '.' || c == '-' || c == '_' || c == '+');
    let first: u32 = parts.next()?.parse().ok()?;
    if first == 1 { parts.next()?.parse().ok() } else { Some(first) }
}

pub fn wanted(version: &Value) -> (String, u32) {
    let jv = &version["javaVersion"];
    (jv["component"].as_str().unwrap_or("jre-legacy").to_string(), jv["majorVersion"].as_u64().unwrap_or(8) as u32)
}

pub async fn for_version(runtimes: &Path, version: &Value, custom: Option<&str>, on: Option<OnProgress>) -> Result<PathBuf> {
    let (component, major) = wanted(version);
    if let Some(c) = custom.filter(|c| !c.is_empty()) {
        let p = PathBuf::from(c);
        if p.exists() && major_of(&p).map(|m| m == major || (major >= 17 && m >= major)).unwrap_or(false) { return Ok(p); }
    }
    if let Some(platform) = mojang_platform() {
        match mojang_runtime(runtimes, platform, &component, on.clone()).await {
            Ok(p) => return Ok(p),
            Err(e) => eprintln!("[java] Mojang runtime {component}: {e}"),
        }
    }
    match temurin(runtimes, major).await {
        Ok(p) => return Ok(p),
        Err(e) => eprintln!("[java] Temurin {major}: {e}"),
    }
    system_java(major).ok_or_else(|| anyhow!("No Java {major} could be found or downloaded for this computer"))
}

async fn mojang_runtime(runtimes: &Path, platform: &str, component: &str, on: Option<OnProgress>) -> Result<PathBuf> {
    let home = runtimes.join("mojang").join(component);
    if let Some(j) = java_in(&home) { if home.join(".complete").exists() { return Ok(j); } }
    let all: Value = http::get_json(RUNTIMES).await?;
    let entry = all[platform][component].as_array().and_then(|a| a.first())
        .ok_or_else(|| anyhow!("Mojang has no {component} for {platform}"))?.clone();
    mojang_install(&home, &entry, on).await
}

async fn mojang_install(home: &Path, entry: &Value, on: Option<OnProgress>) -> Result<PathBuf> {
    let home = home.to_path_buf();
    let manifest: Value = http::get_json(entry["manifest"]["url"].as_str().unwrap_or("")).await?;
    let mut fetch = vec![];
    let mut executables = vec![];
    let mut links = vec![];
    for (rel, f) in manifest["files"].as_object().ok_or_else(|| anyhow!("bad runtime manifest"))? {
        let Some(dest) = crate::paths::inside(&home, rel) else { continue };
        match f["type"].as_str() {
            Some("directory") => { std::fs::create_dir_all(&dest)?; }
            Some("file") => {
                let raw = &f["downloads"]["raw"];
                fetch.push(Fetch { url: raw["url"].as_str().unwrap_or("").into(), dest: dest.clone(), sha1: raw["sha1"].as_str().map(String::from), size: raw["size"].as_u64() });
                if f["executable"].as_bool() == Some(true) { executables.push(dest); }
            }
            Some("link") => { if let Some(t) = f["target"].as_str() { links.push((dest, t.to_string())); } }
            _ => {}
        }
    }
    http::download_all(fetch, true, 16, on).await?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for e in executables { let _ = std::fs::set_permissions(&e, std::fs::Permissions::from_mode(0o755)); }
        for (dest, target) in links { let _ = std::fs::remove_file(&dest); let _ = std::os::unix::fs::symlink(target, dest); }
    }
    #[cfg(not(unix))]
    { let _ = (executables, links); }
    std::fs::write(home.join(".complete"), b"")?;
    if let Some(v) = entry["version"]["name"].as_str() { let _ = std::fs::write(home.join(".release"), v); }
    java_in(&home).ok_or_else(|| anyhow!("the runtime has no java in it"))
}

/// A JDK of this major version (Gradle needs javac): the custom Java when it
/// is one, else the launcher's own Temurin JDK, else one on the computer.
pub async fn jdk(runtimes: &Path, major: u32, custom: Option<&str>) -> Result<PathBuf> {
    let has_javac = |java: &Path| java.parent().map(|bin| bin.join(if cfg!(windows) { "javac.exe" } else { "javac" }).exists()).unwrap_or(false);
    if let Some(c) = custom.filter(|c| !c.is_empty()) {
        let p = PathBuf::from(c);
        if p.exists() && major_of(&p) == Some(major) && has_javac(&p) { return Ok(p); }
    }
    match temurin_image(runtimes, major, "jdk").await {
        Ok(p) => return Ok(p),
        Err(e) => eprintln!("[java] Temurin JDK {major}: {e}"),
    }
    system_java(major).filter(|j| has_javac(j)).ok_or_else(|| anyhow!("No JDK {major} could be found or downloaded for this computer"))
}

/// The folder a java binary is the bin/ of.
pub fn home_of(java: &Path) -> PathBuf { java.parent().and_then(|b| b.parent()).map(Path::to_path_buf).unwrap_or_default() }

async fn temurin(runtimes: &Path, major: u32) -> Result<PathBuf> { temurin_image(runtimes, major, "jre").await }

fn temurin_platform() -> Result<(&'static str, &'static str)> {
    let os = match std::env::consts::OS { "macos" => "mac", "windows" => "windows", "linux" => "linux", o => bail!("no Temurin for {o}") };
    let arch = match std::env::consts::ARCH { "x86_64" => "x64", "aarch64" => "aarch64", "x86" => "x86-32", "arm" => "arm", a => bail!("no Temurin for {a}") };
    Ok((os, arch))
}

/// The newest Temurin build's name (its release, like "jdk-21.0.5+11").
async fn temurin_latest(major: u32, image: &str) -> Result<String> {
    let (os, arch) = temurin_platform()?;
    let j: Value = http::get_json(&format!("https://api.adoptium.net/v3/assets/latest/{major}/hotspot?architecture={arch}&os={os}&image_type={image}&vendor=eclipse")).await?;
    j[0]["release_name"].as_str().map(String::from).ok_or_else(|| anyhow!("Adoptium named no release"))
}

async fn temurin_image(runtimes: &Path, major: u32, image: &str) -> Result<PathBuf> {
    let home = if image == "jre" { runtimes.join("temurin").join(major.to_string()) } else { runtimes.join(format!("temurin-{image}")).join(major.to_string()) };
    if let Some(j) = java_in(&home) { if home.join(".complete").exists() { return Ok(j); } }
    temurin_install(&home, major, image).await
}

async fn temurin_install(home: &Path, major: u32, image: &str) -> Result<PathBuf> {
    let home = home.to_path_buf();
    let (os, arch) = temurin_platform()?;
    let release = temurin_latest(major, image).await.ok();
    let url = format!("https://api.adoptium.net/v3/binary/latest/{major}/ga/{os}/{arch}/{image}/hotspot/normal/eclipse");
    let r = http::CLIENT.get(&url).send().await?;
    if !r.status().is_success() { bail!("Temurin {major}: HTTP {}", r.status()); }
    let bytes = r.bytes().await?;
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home)?;
    if os == "windows" {
        zip::ZipArchive::new(std::io::Cursor::new(bytes))?.extract(&home).context("unpacking Temurin")?;
    } else {
        tar::Archive::new(flate2::read::GzDecoder::new(std::io::Cursor::new(bytes))).unpack(&home).context("unpacking Temurin")?;
    }
    std::fs::write(home.join(".complete"), b"")?;
    if let Some(r) = release { let _ = std::fs::write(home.join(".release"), r); }
    java_in(&home).ok_or_else(|| anyhow!("the Temurin archive has no java in it"))
}

/// The launcher's own Java runtimes moved onto the newest build of theirs,
/// as the Electron launcher did a minute after starting and then daily: each
/// is fetched beside the one in use and swapped in, and one that is in use
/// (a running game, on Windows) is left for the next check.
pub async fn update_all(runtimes: &Path, log: impl Fn(String)) {
    let swap = |home: &Path, fresh: &Path| -> Result<()> {
        let old = home.with_extension(format!("old-{}", crate::profiles::now_ms()));
        std::fs::rename(home, &old)?;
        if let Err(e) = std::fs::rename(fresh, home) { let _ = std::fs::rename(&old, home); return Err(e.into()); }
        let _ = std::fs::remove_dir_all(&old);
        Ok(())
    };
    let had = |home: &Path| std::fs::read_to_string(home.join(".release")).ok().map(|s| s.trim().to_string());
    // Mojang's runtimes, by the version Mojang lists for each.
    if let Some(platform) = mojang_platform() {
        let dirs: Vec<PathBuf> = std::fs::read_dir(runtimes.join("mojang")).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir() && p.join(".complete").exists()).collect();
        if !dirs.is_empty() {
            if let Ok(all) = http::get_json::<Value>(RUNTIMES).await {
                for home in dirs {
                    let component = home.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                    let Some(entry) = all[platform][&component].as_array().and_then(|a| a.first()).cloned() else { continue };
                    let Some(latest) = entry["version"]["name"].as_str().map(String::from) else { continue };
                    let was = had(&home);
                    if was.as_deref() == Some(latest.as_str()) { continue; }
                    let fresh = home.with_extension("new");
                    let _ = std::fs::remove_dir_all(&fresh);
                    match mojang_install(&fresh, &entry, None).await.and_then(|_| swap(&home, &fresh)) {
                        Ok(()) => log(format!("[Java] Updated {component}: {} -> {latest}", was.unwrap_or_else(|| "an older build".into()))),
                        Err(e) => { let _ = std::fs::remove_dir_all(&fresh); log(format!("[Java] {component} {latest} could not be swapped in yet: {e}")); }
                    }
                }
            }
        }
    }
    // Temurin, by Adoptium's newest release of each major version.
    for (folder, image) in [("temurin", "jre"), ("temurin-jdk", "jdk")] {
        for e in std::fs::read_dir(runtimes.join(folder)).into_iter().flatten().flatten() {
            let home = e.path();
            let Some(major) = home.file_name().and_then(|n| n.to_str()).and_then(|n| n.parse::<u32>().ok()) else { continue };
            if !home.join(".complete").exists() { continue; }
            let Ok(latest) = temurin_latest(major, image).await else { continue };
            let was = had(&home);
            if was.as_deref() == Some(latest.as_str()) { continue; }
            let fresh = home.with_extension("new");
            let _ = std::fs::remove_dir_all(&fresh);
            match temurin_install(&fresh, major, image).await.and_then(|_| swap(&home, &fresh)) {
                Ok(()) => log(format!("[Java] Updated Java {major} ({image}): {} -> {latest}", was.unwrap_or_else(|| "an older build".into()))),
                Err(e) => { let _ = std::fs::remove_dir_all(&fresh); log(format!("[Java] Java {major} {latest} could not be swapped in yet: {e}")); }
            }
        }
    }
    // Old copies a swap could not delete at the time.
    for folder in ["mojang", "temurin", "temurin-jdk"] {
        for e in std::fs::read_dir(runtimes.join(folder)).into_iter().flatten().flatten() {
            if e.file_name().to_string_lossy().contains(".old-") { let _ = std::fs::remove_dir_all(e.path()); }
        }
    }
}

fn system_java(major: u32) -> Option<PathBuf> {
    let mut cands = vec![];
    if let Ok(h) = std::env::var("JAVA_HOME") { cands.push(PathBuf::from(h).join("bin").join(exe())); }
    if let Ok(path) = std::env::var("PATH") {
        for d in std::env::split_paths(&path) { cands.push(d.join(if cfg!(windows) { "java.exe" } else { "java" })); }
    }
    cands.into_iter().find(|p| p.exists() && major_of(p) == Some(major))
}
