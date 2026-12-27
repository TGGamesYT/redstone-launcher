//! Servers: making one (its jar or loader installed), editing it, starting
//! and stopping it, its console, its list, its files and server.properties.
//! Each lives in <data>/servers/<name> with serverinfo.json beside its files,
//! as in the Electron launcher (backend/serverManager.js).
//!
//! A server can outlive the launcher (serversOutliveLauncher): it is started
//! on its own, its console read from logs/latest.log as it is written, and
//! it is talked to over RCON (on for every server, on the loopback, with a
//! password of its own). Its pid is kept so the next launcher finds it.

use crate::events::SharedEmitter;
use crate::http::Fetch;
use anyhow::{anyhow, bail, Context, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt};

const PAPER_API: &str = "https://fill.papermc.io/v3";
const PAPER_UA: &str = "RedstoneLauncher (https://github.com/TGGamesYT/redstone-launcher)";
const CONSOLE_TAIL: usize = 1500;

pub struct Live {
    pub status: String,
    pub stdin: Option<Arc<tokio::sync::Mutex<tokio::process::ChildStdin>>>,
    pub pid: Option<u32>,
    pub detached_pid: Option<u32>,
    pub logs: Vec<String>,
    pub started_at: Option<i64>,
    pub rcon: Option<(u16, String)>,
}
impl Default for Live { fn default() -> Self { Live { status: "stopped".into(), stdin: None, pid: None, detached_pid: None, logs: vec![], started_at: None, rcon: None } } }

pub type LineHook = Arc<dyn Fn(&str, Option<&str>) + Send + Sync>;

pub struct Servers {
    pub dir: PathBuf,
    emit: SharedEmitter,
    live: Mutex<HashMap<String, Live>>,
    /// Told every console line as it comes (name, line), and (name, None) when a server stops.
    hooks: Mutex<Vec<LineHook>>,
    /// On a phone Java cannot be started as a program: a jar is run by the
    /// app (in a process of its own) through this, which says the process id.
    runner: Mutex<Option<JavaRunner>>,
    /// On a phone: how to run Java as a program of its own, for a major
    /// version, where that works (see `JavaCmd`). None: use the runner.
    java_cmd: Mutex<Option<JavaCmdFor>>,
    /// Told how many servers run as programs of this app's own (a phone keeps
    /// itself alive while there are any).
    on_children: Mutex<Option<Arc<dyn Fn(usize) + Send + Sync>>>,
}

/// Java as a program: `program <pre...> <java args...>` with `env` set. On a
/// phone the program is Android's loader (`/system/bin/linker64`) and `pre`
/// begins with the runtime's `bin/java`: a program the app downloaded cannot
/// be started directly, but the loader may run it (as Termux does).
#[derive(Clone, Debug, Default)]
pub struct JavaCmd {
    pub program: PathBuf,
    pub pre: Vec<String>,
    pub env: Vec<(String, String)>,
}

impl JavaCmd {
    pub fn plain(java: &Path) -> Self { JavaCmd { program: java.to_path_buf(), ..Default::default() } }
    fn command(&self) -> tokio::process::Command {
        let mut c = tokio::process::Command::new(&self.program);
        c.args(&self.pre).envs(self.env.iter().map(|(k, v)| (k, v)));
        c
    }
}

pub type JavaCmdFor = Arc<dyn Fn(u32) -> Option<JavaCmd> + Send + Sync>;

/// (folder, arguments after `java`, the Java major version, memory in MB) -> process id.
pub type JavaRunner = Arc<dyn Fn(&Path, &[String], u32, u64) -> std::result::Result<u32, String> + Send + Sync>;

/// What stands for Java on a phone, where the app runs it: only which major version.
pub fn phone_java(major: u32) -> PathBuf { PathBuf::from(format!("app-java-{major}")) }

/// The Java major version a Minecraft version wants (its version file says).
pub async fn java_major(version: &str) -> u32 {
    let r: Result<u32> = async {
        let m: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
        let url = m["versions"].as_array().into_iter().flatten().find(|v| v["id"] == version).and_then(|v| v["url"].as_str()).ok_or_else(|| anyhow!("no such version"))?.to_string();
        let vj: Value = crate::http::get_json(&url).await?;
        Ok(crate::java::wanted(&vj).1)
    }.await;
    r.unwrap_or(21)
}

/// A jar run through a runner, waited for: Ok when its process has gone.
async fn run_and_wait(runner: &JavaRunner, dir: &Path, args: &[String], major: u32) -> Result<()> {
    let pid = runner(dir, args, major, 2048).map_err(anyhow::Error::msg)?;
    while alive(pid) { tokio::time::sleep(std::time::Duration::from_millis(800)).await; }
    Ok(())
}

pub fn alive(pid: u32) -> bool {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut s = System::new();
    s.refresh_processes(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true);
    s.process(Pid::from_u32(pid)).map(|p| !matches!(p.status(), sysinfo::ProcessStatus::Zombie | sysinfo::ProcessStatus::Dead)).unwrap_or(false)
}

fn read_json(p: &Path) -> Option<Value> { std::fs::read_to_string(p).ok().and_then(|t| serde_json::from_str(&t).ok()) }
fn write_json(p: &Path, v: &Value) -> Result<()> { std::fs::write(p, serde_json::to_string_pretty(v)?)?; Ok(()) }

/// What a Forge/NeoForge installer is doing, from a line it printed:
/// (is a library download, label).
pub fn installer_step(line: &str) -> Option<(bool, String)> {
    let l = line.trim();
    if l.is_empty() { return None; }
    if let Some(c) = regex::Regex::new(r"(?i)^Downloading library from (\S+)").unwrap().captures(l) {
        let last = c[1].rsplit(['/', '\\']).next().unwrap_or(&c[1]).to_string();
        return Some((true, urlencoding::decode(&last).map(|s| s.into_owned()).unwrap_or(last)));
    }
    if regex::Regex::new(r"(?i)^Downloading libraries\b").unwrap().is_match(l) { return Some((false, "fetching the libraries the server runs on".into())); }
    if regex::Regex::new(r"(?i)^Processor:").unwrap().is_match(l) {
        let rest = regex::Regex::new(r"(?i)^Processor:\s*").unwrap().replace(l, "").into_owned();
        let parts: Vec<&str> = regex::Regex::new(r"\s*->\s*|:\s+").unwrap().split(&rest).collect();
        let tool = parts[0].rsplit(':').next().unwrap_or("");
        let what = parts[1..].join(", ").replace('_', " ").to_lowercase();
        return Some((false, format!("preparing the game's files ({tool}{})", if what.is_empty() { String::new() } else { format!(", {what}") })));
    }
    if regex::Regex::new(r"(?i)^The server installed successfully").unwrap().is_match(l) { return Some((false, "installed".into())); }
    None
}

async fn download(url: &str, dest: &Path) -> Result<()> {
    crate::http::download(&Fetch { url: url.into(), dest: dest.to_path_buf(), sha1: None, size: None }).await
}

/// The download for a server type and game version.
async fn jar_url(version: &str, kind: &str, loader_version: &str) -> Result<String> {
    match kind.to_lowercase().as_str() {
        "vanilla" => {
            let m: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
            let e = m["versions"].as_array().into_iter().flatten().find(|v| v["id"] == version).ok_or_else(|| anyhow!("Vanilla version {version} not found"))?;
            let meta: Value = crate::http::get_json(e["url"].as_str().unwrap_or("")).await?;
            Ok(meta.pointer("/downloads/server/url").and_then(|v| v.as_str()).ok_or_else(|| anyhow!("Minecraft {version} has no server download"))?.into())
        }
        p @ ("paper" | "folia" | "velocity" | "waterfall") => {
            let r = crate::http::CLIENT.get(format!("{PAPER_API}/projects/{p}/versions/{version}/builds")).header("User-Agent", PAPER_UA).send().await?;
            let builds: Value = r.json().await?;
            let Some(list) = builds.as_array().filter(|a| !a.is_empty()) else {
                let why = builds["message"].as_str().or(builds["error"].as_str());
                bail!("{kind} has no builds for {version}{}", why.map(|w| format!(" ({w})")).unwrap_or_default());
            };
            let b = list.iter().find(|b| b["channel"] == "STABLE").unwrap_or(&list[0]);
            let d = &b["downloads"];
            let f = d.get("server:default").or_else(|| d.as_object().and_then(|m| m.values().next())).ok_or_else(|| anyhow!("{kind} build {} has no server download", b["id"]))?;
            Ok(f["url"].as_str().ok_or_else(|| anyhow!("{kind} build has no server download"))?.into())
        }
        "purpur" => Ok(format!("https://api.purpurmc.org/v2/purpur/{version}/latest/download")),
        "fabric" => {
            let lv = if loader_version.is_empty() {
                let xml = crate::http::CLIENT.get("https://maven.fabricmc.net/net/fabricmc/fabric-loader/maven-metadata.xml").send().await?.text().await?;
                regex::Regex::new(r"<release>(.*?)</release>").unwrap().captures(&xml).map(|c| c[1].to_string()).ok_or_else(|| anyhow!("Could not find release in metadata XML"))?
            } else { loader_version.into() };
            Ok(format!("https://meta.fabricmc.net/v2/versions/loader/{version}/{lv}/1.1.0/server/jar"))
        }
        "quilt" => {
            let lv = if loader_version.is_empty() {
                let v: Value = crate::http::get_json("https://meta.quiltmc.org/v3/versions/loader").await?;
                v[0]["version"].as_str().unwrap_or("").to_string()
            } else { loader_version.into() };
            Ok(format!("https://meta.quiltmc.org/v3/versions/loader/{version}/{lv}/server/jar"))
        }
        _ => bail!("Unknown server type {kind}"),
    }
}

/// The folder (under the server) holding Forge's unix_args.txt / win_args.txt.
fn arg_file_dir(root: &Path, base: &Path) -> Option<String> {
    let mut stack = vec![base.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); continue; }
            let n = e.file_name();
            if n == "unix_args.txt" || n == "win_args.txt" { return p.parent()?.strip_prefix(root).ok().map(|r| r.to_string_lossy().replace('\\', "/")); }
        }
    }
    None
}

/// Puts a server's jar or loader in place; returns the launch fields for serverinfo.json.
pub async fn provision(dir: &Path, version: &str, kind: &str, java: &Path, loader_version: &str, jar: Option<&Path>, step: &(dyn Fn(String) + Send + Sync)) -> Result<Value> {
    provision_with(dir, version, kind, &JavaCmd::plain(java), loader_version, jar, step, None).await
}

#[allow(clippy::too_many_arguments)]
pub async fn provision_with(dir: &Path, version: &str, kind: &str, java: &JavaCmd, loader_version: &str, jar: Option<&Path>, step: &(dyn Fn(String) + Send + Sync), runner: Option<JavaRunner>) -> Result<Value> {
    let t = kind.to_lowercase();
    if t == "custom" {
        let jar = jar.ok_or_else(|| anyhow!("No server jar was chosen"))?;
        if !jar.is_file() { bail!("There is no file at {}", jar.display()); }
        std::fs::copy(jar, dir.join("server.jar"))?;
        return Ok(json!({ "launchType": "jar", "customJar": jar.file_name().map(|n| n.to_string_lossy().into_owned()) }));
    }
    if t == "forge" || t == "neoforge" {
        let neo = t == "neoforge";
        let name = if neo { "NeoForge" } else { "Forge" };
        step(format!("Finding the {name} build for {version}"));
        let build = if neo {
            let prefix = crate::loaders::neo_prefix(version);
            let all = crate::loaders::maven_versions("https://maven.neoforged.net/releases/net/neoforged/neoforge/maven-metadata.xml").await?;
            match prefix { Some(p) => all.into_iter().filter(|v| v.starts_with(&p)).last(), None => all.last().cloned() }
        } else {
            let promo: Value = crate::http::get_json("https://files.minecraftforge.net/net/minecraftforge/forge/promotions_slim.json").await?;
            promo["promos"][format!("{version}-recommended")].as_str().or(promo["promos"][format!("{version}-latest")].as_str()).map(String::from)
        }.ok_or_else(|| anyhow!("No {kind} build found for Minecraft {version}"))?;
        let url = if neo { format!("https://maven.neoforged.net/releases/net/neoforged/neoforge/{build}/neoforge-{build}-installer.jar") }
            else { format!("https://maven.minecraftforge.net/net/minecraftforge/forge/{version}-{build}/forge-{version}-{build}-installer.jar") };
        step(format!("Downloading the {name} {build} installer"));
        download(&url, &dir.join("installer.jar")).await?;
        step(format!("Installing {name} {build}"));
        // A phone: the installer is run by the app, and its log read after.
        if let Some(r) = runner {
            let args: Vec<String> = ["-Djava.awt.headless=true", "-jar", "installer.jar", "--installServer"].iter().map(|s| s.to_string()).collect();
            run_and_wait(&r, dir, &args, java_major(version).await).await?;
            let Some(ad) = arg_file_dir(dir, &dir.join("libraries")).or_else(|| arg_file_dir(dir, dir)) else {
                let log = std::fs::read_to_string(dir.join("installer.jar.log")).unwrap_or_default();
                bail!("The {name} installer did not finish\n{}", &log[log.len().saturating_sub(500)..]);
            };
            return Ok(json!({ "launchType": "argfile", "argFileDir": ad, "buildVersion": build }));
        }
        let mut child = java.command().args(["-jar", "installer.jar", "--installServer"]).current_dir(dir)
            .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).spawn().context("starting the installer")?;
        let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
        let tail = Arc::new(Mutex::new(String::new()));
        let libs = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let read = |r: Box<dyn tokio::io::AsyncRead + Unpin + Send>| {
            let (tail, libs, name, build) = (tail.clone(), libs.clone(), name.to_string(), build.clone());
            let step: &(dyn Fn(String) + Send + Sync) = step;
            async move {
                let mut lines = tokio::io::BufReader::new(r).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    { let mut t = tail.lock(); t.push_str(&l); t.push('\n'); let n = t.len(); if n > 4000 { *t = t[n - 2000..].to_string(); } }
                    if let Some((lib, label)) = installer_step(&l) {
                        if lib { let n = libs.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1; step(format!("Installing {name} {build}: fetching library {n}, {label}")); }
                        else { step(format!("Installing {name} {build}: {label}")); }
                    }
                }
            }
        };
        tokio::join!(read(Box::new(out)), read(Box::new(err)));
        let status = child.wait().await?;
        if !status.success() {
            let t = tail.lock().clone();
            bail!("Installer exited {}\n{}", status.code().unwrap_or(-1), &t[t.len().saturating_sub(500)..]);
        }
        let ad = arg_file_dir(dir, &dir.join("libraries")).or_else(|| arg_file_dir(dir, dir)).ok_or_else(|| anyhow!("{kind} installed but no launch args file was produced"))?;
        return Ok(json!({ "launchType": "argfile", "argFileDir": ad, "buildVersion": build }));
    }
    step(format!("Finding the {} jar for {version}", if kind.is_empty() { "server" } else { kind }));
    let url = jar_url(version, kind, loader_version).await?;
    step(format!("Downloading the {} {version} jar", if kind.is_empty() { "server" } else { kind }));
    download(&url, &dir.join("server.jar")).await?;
    Ok(json!({ "launchType": "jar", "customJar": null }))
}

impl Servers {
    pub fn new(data: &Path, emit: SharedEmitter) -> Arc<Self> {
        let dir = data.join("servers");
        let _ = std::fs::create_dir_all(&dir);
        Arc::new(Servers { dir, emit, live: Default::default(), hooks: Default::default(), runner: Default::default(), java_cmd: Default::default(), on_children: Default::default() })
    }

    pub fn root(&self, name: &str) -> PathBuf { self.dir.join(name) }
    pub fn info(&self, name: &str) -> Option<Value> { read_json(&self.root(name).join("serverinfo.json")) }
    pub fn on_line(&self, f: LineHook) { self.hooks.lock().push(f); }

    fn tell(&self, name: &str, line: Option<&str>) {
        let hooks = self.hooks.lock().clone();
        for h in hooks { h(name, line); }
    }

    /// `make-server`.
    pub async fn make(&self, p: &Value, java: &Path, step: &(dyn Fn(String) + Send + Sync)) -> Result<Value> {
        let name = p["name"].as_str().filter(|n| !n.is_empty()).ok_or_else(|| anyhow!("A server needs a name"))?.to_string();
        if name.contains(['/', '\\']) || name == "." || name == ".." { bail!("That name cannot be a folder"); }
        let dir = self.root(&name);
        std::fs::create_dir_all(&dir)?;
        let s = |k: &str| p[k].as_str().unwrap_or("").to_string();
        let jar = p["jarPath"].as_str().map(PathBuf::from);
        // A phone: the installer as a program where its Java can be one, else
        // run by the app.
        let runner = self.runner.lock().clone();
        let (cmd, runner) = match runner {
            None => (JavaCmd::plain(java), None),
            Some(r) => {
                let major = java_major(&s("version")).await;
                let me = self.java_cmd.lock().clone();
                match tokio::task::spawn_blocking(move || me.and_then(|f| f(major))).await.ok().flatten() {
                    Some(c) => (c, None),
                    None => (JavaCmd::plain(java), Some(r)),
                }
            }
        };
        let meta = provision_with(&dir, &s("version"), &s("type"), &cmd, &s("loaderVersion"), jar.as_deref(), step, runner).await?;
        std::fs::write(dir.join("eula.txt"), "eula=false\n")?;
        if !dir.join("server.properties").exists() { std::fs::write(dir.join("server.properties"), format!("motd={name}\nserver-port=25565\n"))?; }
        let mut info = json!({ "name": name, "version": s("version"), "type": s("type"), "launchArgs": s("launchArgs"), "loaderVersion": s("loaderVersion"), "icon": s("icon") });
        for (k, v) in meta.as_object().unwrap() { info[k] = v.clone(); }
        write_json(&dir.join("serverinfo.json"), &info)?;
        self.live.lock().insert(name.clone(), Live::default());
        let mut out = info.clone();
        out["dir"] = json!(dir);
        out["status"] = json!("stopped");
        out["logs"] = json!([]);
        Ok(out)
    }

    fn running(&self, name: &str) -> bool {
        let l = self.live.lock();
        l.get(name).map(|x| x.stdin.is_some() || x.detached_pid.map(alive).unwrap_or(false)).unwrap_or(false)
    }

    /// `edit-server`.
    pub async fn edit(&self, name: &str, c: &Value, java: &Path) -> Result<Value> {
        let dir = self.root(name);
        let mut info = self.info(name).ok_or_else(|| anyhow!("Server not found"))?;
        let running = self.running(name);
        let st = |k: &str| c[k].as_str().filter(|x| !x.is_empty());
        let changed_jar = c["jarPath"].is_string()
            || st("version").map(|v| Some(v) != info["version"].as_str()).unwrap_or(false)
            || st("type").map(|t| t.to_lowercase() != info["type"].as_str().unwrap_or("").to_lowercase()).unwrap_or(false)
            || (c.get("loaderVersion").is_some() && !c["loaderVersion"].is_null() && c["loaderVersion"] != info["loaderVersion"]);
        let new_name = st("newName").filter(|n| *n != name).map(String::from);
        if running && (changed_jar || new_name.is_some()) {
            bail!(if new_name.is_some() && !changed_jar { "Stop the server before renaming it" } else { "Stop the server before changing its version, type or jar" });
        }
        if let Some(v) = st("version") { info["version"] = json!(v); }
        if let Some(t) = st("type") { info["type"] = json!(t); }
        for k in ["launchArgs", "loaderVersion", "icon"] { if c.get(k).is_some() && !c[k].is_null() { info[k] = c[k].clone(); } }
        if c["pluginSettings"].is_object() { info["pluginSettings"] = c["pluginSettings"].clone(); }
        if changed_jar {
            let jar = c["jarPath"].as_str().map(PathBuf::from);
            let meta = provision(&dir, info["version"].as_str().unwrap_or(""), info["type"].as_str().unwrap_or(""), java, info["loaderVersion"].as_str().unwrap_or(""), jar.as_deref(), &|_| {}).await?;
            if let Some(o) = info.as_object_mut() { o.remove("launchType"); o.remove("argFileDir"); o.remove("buildVersion"); }
            for (k, v) in meta.as_object().unwrap() { info[k] = v.clone(); }
        }
        write_json(&dir.join("serverinfo.json"), &info)?;
        let mut final_name = name.to_string();
        if let Some(n) = new_name {
            if n.contains(['/', '\\']) { bail!("That name cannot be a folder"); }
            let target = self.root(&n);
            if target.exists() { bail!("A server with that name already exists"); }
            std::fs::rename(&dir, &target)?;
            info["name"] = json!(n);
            write_json(&target.join("serverinfo.json"), &info)?;
            let mut l = self.live.lock();
            let was = l.remove(name).unwrap_or_default();
            l.insert(n.clone(), was);
            final_name = n;
        }
        Ok(json!({ "success": true, "name": final_name }))
    }

    /// RCON switched on with this server's own port and password, kept in serverinfo.json.
    fn ensure_rcon(&self, name: &str) -> (u16, String) {
        let dir = self.root(name);
        let props = dir.join("server.properties");
        let text = std::fs::read_to_string(&props).unwrap_or_default();
        let mut info = self.info(name).unwrap_or(json!({}));
        let (t, port, pw) = crate::rcon::rcon_props(&text, info["rconPort"].as_u64().map(|p| p as u16), info["rconPassword"].as_str());
        if t != text { let _ = std::fs::write(&props, t); }
        if info["rconPort"].as_u64() != Some(port as u64) || info["rconPassword"].as_str() != Some(pw.as_str()) {
            info["rconPort"] = json!(port);
            info["rconPassword"] = json!(pw);
            let _ = write_json(&dir.join("serverinfo.json"), &info);
        }
        (port, pw)
    }

    /// `start-server`: `ram` is (min MB, max MB).
    pub fn set_runner(&self, r: JavaRunner) { *self.runner.lock() = Some(r); }
    pub fn set_java_cmd(&self, f: JavaCmdFor) { *self.java_cmd.lock() = Some(f); }
    pub fn set_on_children(&self, f: Arc<dyn Fn(usize) + Send + Sync>) { *self.on_children.lock() = Some(f); }

    /// How many servers run as this app's own programs (console attached).
    fn tell_children(&self) {
        let n = self.live.lock().values().filter(|x| x.status == "running" && x.pid.is_some()).count();
        let f = self.on_children.lock().clone();
        if let Some(f) = f { f(n); }
    }
    pub fn has_runner(&self) -> bool { self.runner.lock().is_some() }

    /// On a phone: run by the app in a process of its own (`major` is the
    /// Java it needs), and followed as a detached server is -- its log read
    /// as it is written, its commands over RCON.
    pub fn start_external(self: &Arc<Self>, name: &str, major: u32, ram: (u64, u64)) -> Result<()> {
        let runner = self.runner.lock().clone().ok_or_else(|| anyhow!("Servers cannot be run here"))?;
        let info = self.info(name).ok_or_else(|| anyhow!("Server not found"))?;
        if self.running(name) { return Ok(()); }
        let dir = self.root(name);
        let rcon = self.ensure_rcon(name);
        let mut args: Vec<String> = info["launchArgs"].as_str().unwrap_or("").split_whitespace().filter(|a| !a.starts_with("-Xm")).map(String::from).collect();
        args.insert(0, "-Djava.awt.headless=true".into());
        if info["launchType"] == "argfile" && info["argFileDir"].is_string() {
            let f = format!("{}/unix_args.txt", info["argFileDir"].as_str().unwrap());
            if !dir.join(&f).is_file() { bail!("Server launch args file missing (reinstall the server)"); }
            args.push(format!("@{f}"));
        } else {
            let jar = dir.join("server.jar");
            if !jar.is_file() { bail!("Server jar missing"); }
            args.push("-jar".into());
            args.push(jar.to_string_lossy().into_owned());
        }
        args.push("nogui".into());
        let pid = runner(&dir, &args, major, ram.1).map_err(anyhow::Error::msg)?;
        {
            let mut l = self.live.lock();
            *l.entry(name.to_string()).or_default() = Live { status: "running".into(), detached_pid: Some(pid), started_at: Some(crate::profiles::now_ms()), rcon: Some(rcon), ..Default::default() };
        }
        self.tail(name);
        self.watch_pid(name, pid);
        Ok(())
    }

    pub fn start(self: &Arc<Self>, name: &str, java: &Path, ram: (u64, u64), detach: bool) -> Result<()> {
        let cmd = if self.has_runner() {
            // On a phone the "java" is only the major version (see `phone_java`):
            // Java as a program where it can be one (17 and later), its
            // console attached as on the desktop; else run by the app.
            let major = java.to_string_lossy().rsplit('-').next().and_then(|m| m.parse().ok()).unwrap_or(21);
            let f = self.java_cmd.lock().clone();
            match f.and_then(|f| f(major)) {
                Some(c) => c,
                None => return self.start_external(name, major, ram),
            }
        } else { JavaCmd::plain(java) };
        let detach = detach && !self.has_runner();
        let info = self.info(name).ok_or_else(|| anyhow!("Server not found"))?;
        if self.running(name) { return Ok(()); }
        let dir = self.root(name);
        let rcon = self.ensure_rcon(name);
        let extra: Vec<String> = info["launchArgs"].as_str().unwrap_or("").split_whitespace().map(String::from).collect();
        let mut args = vec![format!("-Xms{}m", ram.0), format!("-Xmx{}m", ram.1)];
        args.extend(extra);
        if info["launchType"] == "argfile" && info["argFileDir"].is_string() {
            let f = format!("{}/{}", info["argFileDir"].as_str().unwrap(), if cfg!(windows) { "win_args.txt" } else { "unix_args.txt" });
            if !dir.join(&f).is_file() { bail!("Server launch args file missing (reinstall the server)"); }
            args.push(format!("@{f}"));
        } else {
            let jar = dir.join("server.jar");
            if !jar.is_file() { bail!("Server jar missing"); }
            args.push("-jar".into());
            args.push(jar.to_string_lossy().into_owned());
        }
        args.push("nogui".into());
        let mut cmd = cmd.command();
        cmd.args(&args).current_dir(&dir);
        if detach {
            cmd.stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
            #[cfg(unix)] cmd.process_group(0);
            let mut child = cmd.spawn()?;
            let pid = child.id().unwrap_or(0);
            // Reaped when it ends (or it would linger as a zombie and look
            // alive); its own process group keeps it running past the launcher.
            tokio::spawn(async move { let _ = child.wait().await; });
            {
                let mut l = self.live.lock();
                let e = l.entry(name.to_string()).or_default();
                *e = Live { status: "running".into(), detached_pid: Some(pid), started_at: Some(crate::profiles::now_ms()), rcon: Some(rcon), ..Default::default() };
            }
            self.tail(name);
            self.watch_pid(name, pid);
            return Ok(());
        }
        cmd.stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let mut child = cmd.spawn()?;
        let pid = child.id();
        let stdin = Arc::new(tokio::sync::Mutex::new(child.stdin.take().unwrap()));
        {
            let mut l = self.live.lock();
            *l.entry(name.to_string()).or_default() = Live { status: "running".into(), stdin: Some(stdin), pid, started_at: Some(crate::profiles::now_ms()), rcon: Some(rcon), ..Default::default() };
        }
        for (r, prefix) in [(Box::new(child.stdout.take().unwrap()) as Box<dyn tokio::io::AsyncRead + Unpin + Send>, ""), (Box::new(child.stderr.take().unwrap()), "[ERR] ")] {
            let (me, n) = (self.clone(), name.to_string());
            tokio::spawn(async move {
                let mut lines = tokio::io::BufReader::new(r).lines();
                while let Ok(Some(l)) = lines.next_line().await {
                    let line = format!("{prefix}{l}");
                    if let Some(x) = me.live.lock().get_mut(&n) { x.logs.push(format!("{line}\n")); }
                    if !line.is_empty() { me.tell(&n, Some(&line)); }
                }
            });
        }
        let (me, n) = (self.clone(), name.to_string());
        tokio::spawn(async move {
            let _ = child.wait().await;
            if let Some(x) = me.live.lock().get_mut(&n) { x.stdin = None; x.pid = None; x.status = "stopped".into(); }
            me.tell(&n, None);
            me.tell_children();
            me.emit.emit("servers-changed", Value::Null);
        });
        self.tell_children();
        Ok(())
    }

    /// The server's own log, read as it is written: the console of a server
    /// that runs on its own.
    fn tail(self: &Arc<Self>, name: &str) {
        let (me, n) = (self.clone(), name.to_string());
        let file = self.root(name).join("logs").join("latest.log");
        // The start of the file, to tell when the game replaces it with a new
        // one: the new one can outgrow the old before the first look.
        let head = |f: &Path| -> Vec<u8> { let mut b = vec![0u8; 64]; let n = std::fs::File::open(f).and_then(|mut x| std::io::Read::read(&mut x, &mut b)).unwrap_or(0); b.truncate(n); b };
        tokio::spawn(async move {
            let mut at = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
            let mut first = head(&file);
            let mut held = String::new();
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                let running = me.live.lock().get(&n).map(|x| x.detached_pid.is_some() && x.status == "running").unwrap_or(false);
                if !running { return; }
                let size = std::fs::metadata(&file).map(|m| m.len()).unwrap_or(0);
                let now_first = head(&file);
                if size < at || (now_first.len() >= first.len().min(64) && !first.is_empty() && now_first[..first.len().min(now_first.len())] != first[..first.len().min(now_first.len())]) { at = 0; held.clear(); }
                first = now_first;
                if size == at { continue; }
                let Ok(mut f) = std::fs::File::open(&file) else { continue };
                use std::io::{Read, Seek};
                if f.seek(std::io::SeekFrom::Start(at)).is_err() { continue; }
                let mut buf = vec![0u8; (size - at) as usize];
                if f.read_exact(&mut buf).is_err() { continue; }
                at = size;
                held.push_str(&String::from_utf8_lossy(&buf));
                let mut parts: Vec<String> = held.split('\n').map(|s| s.trim_end_matches('\r').to_string()).collect();
                held = parts.pop().unwrap_or_default();
                for l in parts.into_iter().filter(|l| !l.is_empty()) {
                    if let Some(x) = me.live.lock().get_mut(&n) { x.logs.push(format!("{l}\n")); }
                    me.tell(&n, Some(&l));
                }
            }
        });
    }

    fn watch_pid(self: &Arc<Self>, name: &str, pid: u32) {
        let (me, n) = (self.clone(), name.to_string());
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                if alive(pid) { continue; }
                if let Some(x) = me.live.lock().get_mut(&n) { if x.detached_pid == Some(pid) { x.status = "stopped".into(); x.detached_pid = None; } }
                me.tell(&n, None);
                me.emit.emit("servers-changed", Value::Null);
                return;
            }
        });
    }

    /// Picks up a server still running from a previous launcher.
    pub fn adopt(self: &Arc<Self>, e: &Value) -> bool {
        let (Some(name), Some(pid)) = (e["name"].as_str(), e["pid"].as_u64().map(|p| p as u32)) else { return false };
        if self.info(name).is_none() || !alive(pid) { return false; }
        let rcon = e["rconPort"].as_u64().zip(e["rconPassword"].as_str()).map(|(p, pw)| (p as u16, pw.to_string()));
        *self.live.lock().entry(name.to_string()).or_default() = Live { status: "running".into(), detached_pid: Some(pid), rcon, ..Default::default() };
        self.tail(name);
        self.watch_pid(name, pid);
        true
    }

    /// Every server the launcher is holding onto, to be written down.
    pub fn running_state(&self) -> Value {
        json!(self.live.lock().iter().filter(|(_, l)| l.status == "running").filter_map(|(n, l)| {
            let pid = l.detached_pid.or(l.pid)?;
            Some(json!({ "name": n, "pid": pid, "rconPort": l.rcon.as_ref().map(|r| r.0), "rconPassword": l.rcon.as_ref().map(|r| r.1.clone()) }))
        }).collect::<Vec<_>>())
    }

    fn rcon_of(&self, name: &str) -> Option<(u16, String)> {
        let l = self.live.lock();
        l.get(name).and_then(|x| x.rcon.clone()).or_else(|| { let i = self.info(name)?; Some((i["rconPort"].as_u64()? as u16, i["rconPassword"].as_str()?.to_string())) })
    }

    pub async fn stop(&self, name: &str) -> Result<()> {
        let (stdin, detached) = { let l = self.live.lock(); let x = l.get(name).ok_or_else(|| anyhow!("Server not running"))?; (x.stdin.clone(), x.detached_pid) };
        if let Some(s) = stdin { s.lock().await.write_all(b"stop\n").await?; return Ok(()); }
        if let Some(pid) = detached.filter(|p| alive(*p)) {
            let ok = match self.rcon_of(name) { Some((p, pw)) => crate::rcon::once(p, &pw, "stop").await.is_ok(), None => false };
            if !ok { crate::launch::stop(pid); }
            return Ok(());
        }
        bail!("Server not running")
    }

    /// A command, to its console or over RCON (the reply goes into the console).
    pub async fn command(&self, name: &str, cmd: &str) -> Result<Value> {
        let (stdin, detached) = { let l = self.live.lock(); l.get(name).map(|x| (x.stdin.clone(), x.detached_pid)).unwrap_or((None, None)) };
        if let Some(s) = stdin { s.lock().await.write_all(format!("{cmd}\n").as_bytes()).await?; return Ok(Value::Null); }
        if detached.map(alive).unwrap_or(false) {
            let (p, pw) = self.rcon_of(name).ok_or_else(|| anyhow!("No RCON for this server"))?;
            return Ok(match crate::rcon::once(p, &pw, cmd).await {
                Ok(reply) => {
                    if !reply.trim().is_empty() {
                        if let Some(x) = self.live.lock().get_mut(name) { x.logs.push(format!("{}\n", reply.trim_end())); }
                        for l in reply.lines().filter(|l| !l.is_empty()) { self.tell(name, Some(l)); }
                    }
                    json!({ "success": true, "reply": reply })
                }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            });
        }
        bail!("Server not running")
    }

    /// `list-servers`.
    pub fn list(&self) -> Value {
        let mut out = vec![];
        let mut dirs: Vec<_> = std::fs::read_dir(&self.dir).into_iter().flatten().flatten().filter(|e| e.path().is_dir()).collect();
        dirs.sort_by_key(|e| e.file_name());
        for e in dirs {
            let Some(info) = read_json(&e.path().join("serverinfo.json")) else { continue };
            let name = info["name"].as_str().unwrap_or("").to_string();
            let status = { let mut l = self.live.lock(); l.entry(name.clone()).or_default().status.clone() };
            out.push(json!({ "name": name, "version": info["version"], "type": info["type"], "status": status, "icon": info["icon"].as_str().unwrap_or("") }));
        }
        json!(out)
    }

    /// What the console shows: this run's lines, else the end of latest.log.
    pub fn console(&self, name: &str) -> Value {
        if let Some(l) = self.live.lock().get(name) { if !l.logs.is_empty() { return json!(l.logs); } }
        if let Ok(t) = std::fs::read_to_string(self.root(name).join("logs").join("latest.log")) {
            let mut lines: Vec<&str> = t.split('\n').map(|l| l.trim_end_matches('\r')).collect();
            while lines.last() == Some(&"") { lines.pop(); }
            if !lines.is_empty() {
                let mut out = vec!["[Loaded from latest.log]\n".to_string()];
                out.extend(lines[lines.len().saturating_sub(CONSOLE_TAIL)..].iter().map(|l| format!("{l}\n")));
                return json!(out);
            }
        }
        json!([])
    }

    pub fn delete(&self, name: &str) -> Value {
        if let Some(l) = self.live.lock().remove(name) {
            if let Some(p) = l.pid { crate::launch::stop(p); }
            if let Some(p) = l.detached_pid.filter(|p| alive(*p)) { crate::launch::stop(p); }
        }
        if !name.is_empty() && !name.contains(['/', '\\']) && name != ".." { let _ = std::fs::remove_dir_all(self.root(name)); }
        json!({ "success": true })
    }

    pub fn properties(&self, name: &str) -> String { std::fs::read_to_string(self.root(name).join("server.properties")).unwrap_or_default() }
    pub fn port(&self, name: &str) -> u16 {
        regex::Regex::new(r"(?m)^server-port\s*=\s*(\d+)").unwrap().captures(&self.properties(name)).and_then(|c| c[1].parse().ok()).unwrap_or(25565)
    }
    pub fn status(&self, name: &str) -> String { self.live.lock().get(name).map(|l| l.status.clone()).unwrap_or_else(|| "stopped".into()) }

    /// `get-server-info`.
    pub fn info_full(&self, name: &str) -> Value {
        let mut info = self.info(name).unwrap_or(json!({ "name": name }));
        info["dir"] = json!(self.root(name));
        info["status"] = json!(self.status(name));
        info["port"] = json!(self.port(name));
        info
    }

    /// The running process: whether, its pid and since when.
    pub fn runtime(&self, name: &str) -> Value {
        let l = self.live.lock();
        match l.get(name).filter(|x| x.status == "running") {
            Some(x) => json!({ "running": true, "pid": x.pid.or(x.detached_pid), "startedAt": x.started_at }),
            None => json!({ "running": false }),
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn installer_lines() {
        assert_eq!(super::installer_step("Downloading library from https://maven/x/y/foo%2Bbar.jar"), Some((true, "foo+bar.jar".into())));
        assert_eq!(super::installer_step("Processor: net.neoforged.installertools:installertools:2.1.2 -> DOWNLOAD_MOJMAPS").map(|x| x.1),
            Some("preparing the game's files (2.1.2, download mojmaps)".into()));
        assert_eq!(super::installer_step("some class name"), None);
    }

    /// A phone: the jar is run by the app (here a short shell in its place),
    /// followed by its process id and its log, and seen to stop.
    #[tokio::test]
    async fn runner_starts_and_follows() {
        let tmp = std::env::temp_dir().join(format!("rl-runner-{}", std::process::id()));
        let s = super::Servers::new(&tmp, std::sync::Arc::new(crate::events::NullEmitter));
        let dir = s.root("srv");
        std::fs::create_dir_all(dir.join("logs")).unwrap();
        std::fs::write(dir.join("server.jar"), b"").unwrap();
        std::fs::write(dir.join("serverinfo.json"), r#"{"name":"srv","version":"1.21.4","launchType":"jar","launchArgs":"-Xmx9G -Dfoo=1"}"#).unwrap();
        let seen = std::sync::Arc::new(parking_lot::Mutex::new(None));
        let seen2 = seen.clone();
        s.set_runner(std::sync::Arc::new(move |d: &std::path::Path, args: &[String], major, ram| {
            *seen2.lock() = Some((args.to_vec(), major, ram));
            let c = std::process::Command::new("sh").arg("-c").arg("echo '[Server thread/INFO]: Done (1.0s)!' >> logs/latest.log; sleep 2")
                .current_dir(d).spawn().map_err(|e| e.to_string())?;
            let pid = c.id();
            std::thread::spawn(move || { let mut c = c; let _ = c.wait(); });
            Ok(pid)
        }));
        s.start("srv", &super::phone_java(17), (512, 3000), false).unwrap();
        let (args, major, ram) = seen.lock().clone().unwrap();
        assert_eq!((major, ram), (17, 3000));
        assert_eq!(args.first().map(String::as_str), Some("-Djava.awt.headless=true"));
        assert!(args.contains(&"-Dfoo=1".to_string()) && !args.iter().any(|a| a.starts_with("-Xm")));
        assert_eq!(args.last().map(String::as_str), Some("nogui"));
        assert_eq!(s.runtime("srv")["running"], true);
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        assert_eq!(s.runtime("srv")["running"], false);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    /// A phone running Java as a program through the system loader, tried
    /// here with Linux's own loader (`ld-linux`), under which Java's launcher
    /// sees the loader as itself just as it does on Android: the server
    /// starts, its console takes a command and answers, "stop" ends it, and
    /// the count of attached servers goes 1 then 0.
    #[tokio::test]
    async fn java_through_the_loader() {
        let loader = std::path::PathBuf::from("/lib64/ld-linux-x86-64.so.2");
        let Ok(java) = std::fs::canonicalize("/usr/bin/java") else { return };
        if !loader.exists() || which("javac").is_none() { return; }
        let home = java.parent().unwrap().parent().unwrap().to_path_buf();
        let tmp = std::env::temp_dir().join(format!("rl-loader-{}", std::process::id()));
        let src = tmp.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("Srv.java"), r#"public class Srv { public static void main(String[] a) throws Exception {
            System.out.println("[Server thread/INFO]: Done (0.1s)! home=" + System.getProperty("java.home"));
            java.io.BufferedReader r = new java.io.BufferedReader(new java.io.InputStreamReader(System.in));
            for (String l; (l = r.readLine()) != null; ) { if (l.equals("stop")) { System.out.println("Stopping"); return; } System.out.println("got: " + l); } } }"#).unwrap();
        assert!(std::process::Command::new("javac").arg("-d").arg(&src).arg(src.join("Srv.java")).status().unwrap().success());
        std::fs::write(src.join("m.txt"), "Main-Class: Srv\n").unwrap();
        let s = super::Servers::new(&tmp, std::sync::Arc::new(crate::events::NullEmitter));
        let dir = s.root("srv");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(std::process::Command::new("jar").arg("cfm").arg(dir.join("server.jar")).arg(src.join("m.txt")).arg("-C").arg(&src).arg("Srv.class").status().unwrap().success());
        std::fs::write(dir.join("serverinfo.json"), r#"{"name":"srv","version":"1.21.4","launchType":"jar"}"#).unwrap();
        s.set_runner(std::sync::Arc::new(|_: &std::path::Path, _: &[String], _, _| Err("the runner is not wanted here".to_string())));
        let (h2, l2) = (home.clone(), loader.clone());
        s.set_java_cmd(std::sync::Arc::new(move |major| (major >= 17).then(|| super::JavaCmd {
            program: l2.clone(),
            pre: vec![h2.join("bin/java").to_string_lossy().into_owned()],
            env: vec![("LD_LIBRARY_PATH".into(), format!("{0}/lib/server:{0}/lib", h2.display()))],
        })));
        let counts = std::sync::Arc::new(parking_lot::Mutex::new(vec![]));
        let c2 = counts.clone();
        s.set_on_children(std::sync::Arc::new(move |n| c2.lock().push(n)));
        s.start("srv", &super::phone_java(21), (64, 256), true).unwrap();
        let wait_for = |what: &'static str| { let s = s.clone(); async move {
            for _ in 0..100 { if s.live.lock().get("srv").map(|x| x.logs.iter().any(|l| l.contains(what))).unwrap_or(false) { return true; } tokio::time::sleep(std::time::Duration::from_millis(100)).await; }
            false } };
        assert!(wait_for("Done").await, "no Done: {:?}", s.live.lock().get("srv").map(|x| x.logs.clone()));
        assert!(s.live.lock()["srv"].logs.iter().any(|l| l.contains(&format!("home={}", home.display()))));
        s.command("srv", "say hi").await.unwrap();
        assert!(wait_for("got: say hi").await);
        s.stop("srv").await.unwrap();
        for _ in 0..50 { if s.runtime("srv")["running"] == false { break; } tokio::time::sleep(std::time::Duration::from_millis(100)).await; }
        assert_eq!(s.runtime("srv")["running"], false);
        assert_eq!(*counts.lock(), vec![1, 0]);
        let _ = std::fs::remove_dir_all(&tmp);
    }

    fn which(p: &str) -> Option<std::path::PathBuf> {
        std::env::var_os("PATH").and_then(|ps| std::env::split_paths(&ps).map(|d| d.join(p)).find(|f| f.is_file()))
    }
}
