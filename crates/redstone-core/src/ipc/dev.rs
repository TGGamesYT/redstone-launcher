//! Mod development: dev mods (a project's built jar kept in an instance or a
//! server, swapped for each new build), an instance that IS a mod project
//! (launched through its own Gradle's run task), building either, the
//! project's git repository and signing in to GitHub, and Yarn names for
//! crash logs.
//!
//! The Electron launcher watched build folders with fs.watch; here each one
//! is looked at every two seconds, which sees the same builds.

use super::{arg, s, Backend};
use crate::{devproject as dp, git, profiles};
use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub struct State {
    watchers: Mutex<HashMap<String, tokio::task::JoinHandle<()>>>,
    builds: Mutex<HashSet<String>>,
    signing_in: tokio::sync::Mutex<()>,
    projects: Mutex<HashMap<String, Vec<(PathBuf, Option<std::time::SystemTime>)>>>,
}

const TOKEN_KEY: &str = "gitGithubToken";
const PLUGIN_SERVERS: [&str; 5] = ["paper", "purpur", "folia", "spigot", "bukkit"];

fn store_file(b: &Backend) -> PathBuf { b.paths.data.join("devmods.json") }
pub(crate) fn load(b: &Backend) -> Map<String, Value> { std::fs::read_to_string(store_file(b)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }
fn save(b: &Backend, m: &Map<String, Value>) { let _ = std::fs::write(store_file(b), serde_json::to_string_pretty(m).unwrap_or_default()); }
fn key(t: &str, id: &str) -> String { format!("{t}:{id}") }
fn token(b: &Backend) -> Option<String> { b.settings()[TOKEN_KEY].as_str().filter(|t| !t.is_empty()).map(String::from) }
fn git_bin(b: &Backend) -> (Option<PathBuf>, Option<&'static str>) { git::which(&b.paths.data) }
fn dists(b: &Backend) -> PathBuf { b.paths.data.join("gradle_dists") }

/// Where a dev mod goes in an instance or a server, and that one's loader.
fn target(b: &Backend, t: &str, id: &str) -> (PathBuf, String) {
    if t == "server" {
        let loader = b.servers.info(id).map(|i| s(&i["type"]).to_lowercase()).unwrap_or_default();
        let sub = if PLUGIN_SERVERS.contains(&loader.as_str()) { "plugins" } else { "mods" };
        return (b.servers.root(id).join(sub), loader);
    }
    let p = profiles::get(&b.paths, id);
    let root = p.as_ref().map(|p| profiles::root_of(&b.paths, p)).unwrap_or_else(|| b.paths.clients().join(id));
    (root.join("mods"), p.map(|p| s(&p["loader"]).to_lowercase()).unwrap_or_default())
}

fn is_project_instance(b: &Backend, t: &str, id: &str) -> bool {
    t == "instance" && profiles::get(&b.paths, id).map(|p| p.pointer("/project/root").and_then(|v| v.as_str()).is_some()).unwrap_or(false)
}

/// The newest build (or the one picked) of a dev mod, into its place.
async fn swap(b: &Backend, t: &str, id: &str, mod_id: Option<&str>, folder: &Path, pinned: Option<&str>) -> Value {
    let jar = pinned.map(|p| folder.join(p)).filter(|p| p.exists()).or_else(|| dp::newest_jar(folder));
    let Some(jar) = jar else { return json!({ "success": false, "error": "No built jar in that folder yet" }) };
    if !dp::wait_for_stable_jar(&jar).await { return json!({ "success": false, "error": "The jar is still being written" }); }
    let info = dp::jar_mod_info(&jar);
    let (mods, loader) = target(b, t, id);
    if let Some((_, ls)) = &info { if !loader.is_empty() && !ls.contains(&loader.as_str()) { return json!({ "success": false, "error": format!("Built for {}, not {loader}", ls.join("/")) }); } }
    let Some(mod_id) = mod_id.map(String::from).or(info.as_ref().map(|i| i.0.clone())) else { return json!({ "success": false, "error": "That jar says no mod id" }) };
    if std::fs::create_dir_all(&mods).is_err() { return json!({ "success": false, "error": "The mods folder could not be made" }); }
    let dest_name = format!("{mod_id}-dev.jar");
    let off = dp::clear_dev_jars(&mods, &dest_name, &mod_id, info.as_ref().map(|i| i.0.as_str()));
    let dest = format!("{dest_name}{}", if off { ".disabled" } else { "" });
    let from = dp::build_stamp(&jar);
    match std::fs::copy(&jar, mods.join(&dest)) {
        Ok(_) => json!({ "success": true, "jar": jar.file_name().map(|f| f.to_string_lossy().into_owned()), "dest": dest, "disabled": off, "from": from }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

fn remember_build(b: &Backend, t: &str, id: &str, folder: &str, stamp: &Value) {
    if stamp.is_null() { return; }
    let mut st = load(b);
    if let Some(m) = st.get_mut(&key(t, id)).and_then(|e| e["mods"].as_array_mut()).and_then(|a| a.iter_mut().find(|m| m["folder"] == folder)) {
        if m["builtFrom"] == *stamp { return; }
        m["builtFrom"] = stamp.clone();
        save(b, &st);
    }
}

fn mods_changed(b: &Backend, t: &str, id: &str) { b.emit.emit("mods-changed", json!({ "type": t, "id": id })); }

/// Every registered dev mod brought up to its newest build (at start and
/// before each launch: a rebuild while the launcher was closed is caught).
pub async fn sync(b: &Backend, t: &str, id: &str) {
    let entry = load(b).get(&key(t, id)).cloned().unwrap_or(Value::Null);
    if entry["enabled"] != true { return; }
    for m in entry["mods"].as_array().cloned().unwrap_or_default() {
        if m["self"] == true { continue; }
        let (folder, mod_id) = (PathBuf::from(s(&m["folder"])), s(&m["modId"]));
        if mod_id.is_empty() || !folder.exists() { continue; }
        let pinned = m["pinnedJar"].as_str().filter(|p| folder.join(p).exists());
        let src = pinned.map(|p| folder.join(p)).or_else(|| dp::newest_jar(&folder));
        if let Some(src) = &src {
            let (mods, _) = target(b, t, id);
            let dest = mods.join(format!("{mod_id}-dev.jar"));
            let in_place = dp::build_stamp(src).map(|x| json!(x) == m["builtFrom"]).unwrap_or(false) && (dest.exists() || dest.with_extension("jar.disabled").exists());
            if in_place { continue; }
        }
        let r = swap(b, t, id, Some(&mod_id), &folder, m["pinnedJar"].as_str()).await;
        if r["success"] == true { remember_build(b, t, id, &s(&m["folder"]), &r["from"]); }
    }
}

/// Watches a target's dev mod folders for new builds.
fn watch(b: &Arc<Backend>, t: &str, id: &str) {
    let k = key(t, id);
    if let Some(h) = b.dev.watchers.lock().remove(&k) { h.abort(); }
    let entry = load(b).get(&k).cloned().unwrap_or(Value::Null);
    if entry["enabled"] != true { return; }
    let folders: Vec<String> = entry["mods"].as_array().into_iter().flatten().filter(|m| m["self"] != true).map(|m| s(&m["folder"])).filter(|f| Path::new(f).exists()).collect();
    if folders.is_empty() { return; }
    let (me, t, id) = (b.clone(), t.to_string(), id.to_string());
    let h = tokio::spawn(async move {
        let mut seen: HashMap<String, Option<String>> = folders.iter().map(|f| (f.clone(), dp::newest_jar(Path::new(f)).and_then(|j| dp::build_stamp(&j)))).collect();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            for f in &folders {
                let now = dp::newest_jar(Path::new(f)).and_then(|j| dp::build_stamp(&j));
                if now.is_none() || seen.get(f) == Some(&now) { continue; }
                tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                let cur = load(&me).get(&key(&t, &id)).and_then(|e| e["mods"].as_array().cloned()).unwrap_or_default().into_iter().find(|m| m["folder"] == f.as_str());
                let Some(m) = cur else { continue };
                let r = swap(&me, &t, &id, m["modId"].as_str(), Path::new(f), m["pinnedJar"].as_str()).await;
                if r["success"] == true {
                    remember_build(&me, &t, &id, f, &r["from"]);
                    if t == "instance" { me.log_run(&id, None, &format!("[dev-mod] swapped {} -> {}", s(&m["modId"]), s(&r["jar"]))); }
                    mods_changed(&me, &t, &id);
                    seen.insert(f.clone(), dp::newest_jar(Path::new(f)).and_then(|j| dp::build_stamp(&j)));
                }
            }
        }
    });
    b.dev.watchers.lock().insert(k, h);
}

pub fn startup(b: &Arc<Backend>) {
    for (k, e) in load(b) {
        if e["enabled"] != true { continue; }
        let Some((t, id)) = k.split_once(':') else { continue };
        let (me, t, id) = (b.clone(), t.to_string(), id.to_string());
        tokio::spawn(async move { sync(&me, &t, &id).await; watch(&me, &t, &id); });
    }
    // A dev instance follows its project's branch and gradle.properties.
    let me = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        loop { watch_projects(&me).await; tokio::time::sleep(std::time::Duration::from_secs(3)).await; }
    });
}

fn head_file_of(root: &Path) -> Option<PathBuf> {
    let mut dir = root.to_path_buf();
    for _ in 0..8 {
        let g = dir.join(".git");
        if g.is_dir() { return Some(g.join("HEAD")); }
        if let Ok(t) = std::fs::read_to_string(&g) {
            if let Some(c) = regex::Regex::new(r"gitdir:\s*(.+)").unwrap().captures(&t) { return Some(dir.join(c[1].trim()).join("HEAD")); }
        }
        if !dir.pop() { break; }
    }
    None
}

async fn watch_projects(b: &Arc<Backend>) {
    let mtime = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    for p in profiles::load(&b.paths) {
        let Some(root) = p.pointer("/project/root").and_then(|v| v.as_str()).map(PathBuf::from) else { continue };
        let id = profiles::id_of(&p);
        let files: Vec<PathBuf> = [head_file_of(&root), Some(root.join("gradle.properties"))].into_iter().flatten().collect();
        let now: Vec<(PathBuf, Option<std::time::SystemTime>)> = files.iter().map(|f| (f.clone(), mtime(f))).collect();
        let changed = { let mut g = b.dev.projects.lock(); let was = g.insert(id.clone(), now.clone()); was.map(|w| w != now).unwrap_or(false) };
        if changed { let _ = after_project_changed(b, &id, false).await; }
    }
}

/// Reads the project again and writes down what changed (version, loader,
/// run folder, mod id); a version or loader change moves the mods.
/// `wait`: the mods moved before it answers (a launch waits for them), with
/// the report under "report"; otherwise they move in the background.
pub(crate) async fn after_project_changed(b: &Arc<Backend>, id: &str, wait: bool) -> Value {
    let Some(p) = profiles::get(&b.paths, id) else { return Value::Null };
    let Some(root) = p.pointer("/project/root").and_then(|v| v.as_str()).map(PathBuf::from) else { return Value::Null };
    let info = dp::info(&root, &dists(b));
    if info["success"] != true { return Value::Null; }
    let mut list = profiles::load(&b.paths);
    let Some(x) = list.iter_mut().find(|x| profiles::id_of(x) == id) else { return Value::Null };
    let mut changed = vec![];
    if let Some(v) = info["version"].as_str() { if x["version"] != v { changed.push(json!({ "what": "Minecraft version", "from": x["version"], "to": v })); x["version"] = json!(v); } }
    if info["knownLoader"] == true && x["loader"] != info["loader"] { changed.push(json!({ "what": "loader", "from": x["loader"], "to": info["loader"] })); x["loader"] = info["loader"].clone(); }
    if !x["project"].is_object() { x["project"] = json!({}); }
    if !info["dir"].is_null() && x["project"]["dir"] != info["dir"] { changed.push(json!({ "what": "run folder", "from": x["project"]["dir"], "to": info["dir"] })); x["project"]["dir"] = info["dir"].clone(); }
    if !info["modId"].is_null() && x["project"]["modId"] != info["modId"] { changed.push(json!({ "what": "mod id", "from": x["project"]["modId"], "to": info["modId"] })); x["project"]["modId"] = info["modId"].clone(); }
    if !info["icon"].is_null() && !x["icon"].is_null() && x["icon"] != info["icon"] && x["iconFromProject"] == true { x["icon"] = info["icon"].clone(); }
    if changed.is_empty() { return json!({ "changed": [], "info": info }); }
    let (version, loader, game_root) = (s(&x["version"]), x["loader"].as_str().unwrap_or("vanilla").to_string(), profiles::root_of(&b.paths, x));
    let _ = profiles::save(&b.paths, &list);
    b.profiles_updated();
    if changed.iter().any(|c| c["what"] == "Minecraft version" || c["what"] == "loader") {
        let (me, id2) = (b.clone(), id.to_string());
        let job = async move {
            let tell = |m: Value| { let mut v = json!({ "profileId": id2, "version": version }); for (k, x) in m.as_object().into_iter().flatten() { v[k] = x.clone(); } me.emit.emit("instance-migrate", v); };
            tell(json!({ "start": true }));
            let report = crate::migrate::migrate(&game_root, &version, &loader, &tell).await;
            tell(json!({ "done": true, "report": report }));
            me.emit.emit("mods-changed", json!({ "type": "instance", "id": id2 }));
            report
        };
        if wait { let report = job.await; return json!({ "changed": changed, "info": info, "report": report }); }
        tokio::spawn(job);
    }
    json!({ "changed": changed, "info": info })
}

async fn project_info_with_icon(b: &Backend, folder: &Path) -> Value {
    let mut info = dp::info(folder, &dists(b));
    if info["success"] == true && info["icon"].is_null() {
        if let Some(icon) = icon_online(b, Path::new(&s(&info["root"])), info["modId"].as_str()).await { info["icon"] = json!(icon); info["iconFrom"] = json!("Modrinth"); }
    }
    info
}

/// The mod's icon from Modrinth, only when Modrinth names this clone's repository.
pub(crate) async fn icon_online(b: &Backend, root: &Path, mod_id: Option<&str>) -> Option<String> {
    use base64::Engine;
    let mod_id = mod_id?;
    let (bin, _) = git_bin(b);
    let origin = git::run(bin.as_deref(), &["remote", "get-url", "origin"], &git::Opts { cwd: Some(root.into()), timeout_s: Some(10), ..Default::default() }, None).await;
    let repo = |u: &str| regex::Regex::new(r"(?i)github\.com[/:]([^/]+)/([^/.\s]+?)(?:\.git)?/?$").unwrap().captures(u).map(|c| format!("{}/{}", &c[1], &c[2]).to_lowercase());
    let mine = repo(origin.out.trim()).filter(|_| origin.ok)?;
    let p: Value = crate::http::get_json(&format!("https://api.modrinth.com/v2/project/{}", urlencoding::encode(mod_id))).await.ok()?;
    if repo(p["source_url"].as_str().unwrap_or("")) != Some(mine) { return None; }
    let r = crate::http::CLIENT.get(p["icon_url"].as_str()?).send().await.ok()?;
    let ty = r.headers().get("content-type").and_then(|v| v.to_str().ok()).unwrap_or("image/png").split(';').next().unwrap_or("").to_string();
    let body = r.bytes().await.ok()?;
    (ty.starts_with("image/") && body.len() <= 2 * 1024 * 1024).then(|| format!("data:{ty};base64,{}", base64::engine::general_purpose::STANDARD.encode(body)))
}

fn folder_info(picked: &Path) -> Value {
    let (jar_dir, root) = dp::resolve_dev_folder(picked);
    let jar = dp::newest_jar(&jar_dir);
    let info = jar.as_ref().and_then(|j| dp::jar_mod_info(j));
    json!({ "picked": picked, "folder": jar_dir, "root": root, "modId": info.map(|i| i.0), "jar": jar.and_then(|j| j.file_name().map(|f| f.to_string_lossy().into_owned())),
        "buildable": root.is_some(), "java": root.as_ref().map(|r| dp::required_java(r, None)) })
}

/// Java for a project's Gradle: the JDK it pins, else one of the version it wants.
async fn project_java(b: &Backend, root: &Path, label: &(dyn Fn(String) + Send + Sync)) -> Result<(PathBuf, PathBuf, u32, bool)> {
    let major = dp::java_major(root).await;
    if let Some(home) = dp::own_java_home(root) {
        let java = crate::java::java_in(&home).unwrap_or_else(|| home.join("bin").join(if cfg!(windows) { "java.exe" } else { "java" }));
        return Ok((java, home, major, true));
    }
    label(format!("[INFO] Getting Java {major} ready for this project…"));
    let custom = b.settings()["customJavaPath"].as_str().filter(|c| !c.is_empty()).map(String::from);
    let java = crate::java::jdk(&b.paths.runtimes(), major, custom.as_deref()).await.map_err(|e| anyhow!("Java {major} is needed for this project and could not be prepared: {e}"))?;
    let home = crate::java::home_of(&java);
    Ok((java, home, major, false))
}

/// `gradle build -x test` in a project, each line to `on_line`.
async fn build(b: &Backend, root: &Path, on_line: Arc<dyn Fn(String) + Send + Sync>) -> Value {
    let say = on_line.clone();
    let (java, home, major, own) = match project_java(b, root, &*say).await { Ok(x) => x, Err(e) => return json!({ "success": false, "error": e.to_string() }) };
    let Some(how) = dp::invocation(root, Some(&java), &dists(b), &*say).await else {
        return json!({ "success": false, "error": "There is nothing here to run Gradle with: this project has no wrapper (gradle/wrapper/gradle-wrapper.jar), its wrapper settings name no distribution, and there is no gradle on your PATH." });
    };
    let mut args = how.lead.clone();
    args.extend(["build".into(), "-x".into(), "test".into()]);
    if !own { args.push(format!("-Dorg.gradle.java.home={}", home.display())); }
    args.push("--console=plain".into());
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let l2 = lines.clone();
    let say2 = move |l: String| { l2.lock().push(l.clone()); on_line(l); };
    say2(format!("> {} {}", how.file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), args.join(" ")));
    say2(format!("  in {}", root.display()));
    say2(format!("  with Java {major} at {}", home.display()));
    let mut cmd = dp::command(&how.file, &args);
    cmd.current_dir(root).env("JAVA_HOME", &home).env("GRADLE_OPTS", "-Dorg.gradle.daemon=false")
        .stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let mut cmd = tokio::process::Command::from(cmd);
    let out = match cmd.spawn() {
        Err(e) => json!({ "success": false, "error": e.to_string() }),
        Ok(mut child) => {
            use tokio::io::AsyncBufReadExt;
            let pipe = |r: Box<dyn tokio::io::AsyncRead + Unpin + Send>, f: Arc<dyn Fn(String) + Send + Sync>| tokio::spawn(async move {
                let mut it = tokio::io::BufReader::new(r).lines();
                while let Ok(Some(l)) = it.next_line().await { f(l); }
            });
            let f: Arc<dyn Fn(String) + Send + Sync> = Arc::new(say2);
            let (a, c) = (pipe(Box::new(child.stdout.take().unwrap()), f.clone()), pipe(Box::new(child.stderr.take().unwrap()), f));
            let code = child.wait().await.ok().and_then(|x| x.code()).unwrap_or(-1);
            let _ = (a.await, c.await);
            if code == 0 { json!({ "success": true }) } else { json!({ "success": false, "error": format!("Gradle exited with {code}") }) }
        }
    };
    let mut out = out;
    out["lines"] = json!(*lines.lock());
    out["java"] = json!(major);
    out["root"] = json!(root);
    out
}

/// Launching a dev instance: its project's run task, through Gradle.
pub async fn launch_gradle(b: &Arc<Backend>, id: &str, profile: &Value, auth: &crate::accounts::GameAuth, run: &str) -> Result<()> {
    let root = PathBuf::from(s(&profile["project"]["root"]));
    if !root.exists() { bail!("The project folder is gone: {}", root.display()); }
    let dir = profile["project"]["dir"].as_str().map(PathBuf::from).unwrap_or_else(|| root.join("run"));
    let task = profile["project"]["task"].as_str().filter(|t| !t.is_empty()).unwrap_or("runClient").to_string();
    let (me, rid, run_s) = (b.clone(), id.to_string(), run.to_string());
    let log: Arc<dyn Fn(String) + Send + Sync> = Arc::new(move |l: String| me.log_run(&rid, Some(&run_s), &l));
    let progress = |label: &str| b.emit.emit("launch-progress", json!({ "profileId": id, "label": label }));
    progress("Getting Java ready");
    let (java, home, major, own) = project_java(b, &root, &*log).await?;
    if !b.launching.lock().contains_key(id) { bail!("Launch cancelled"); }
    progress("Getting Gradle ready");
    let how = dp::invocation(&root, Some(&java), &dists(b), &*log).await
        .ok_or_else(|| anyhow!("There is nothing here to run Gradle with: this project has no wrapper (gradle/wrapper/gradle-wrapper.jar), its wrapper settings name no distribution, and there is no gradle on your PATH."))?;
    let mut args = how.lead.clone();
    args.push(task);
    if !own { args.push(format!("-Dorg.gradle.java.home={}", home.display())); }
    args.push("--console=plain".into());
    let sets = dp::sets_username(&root);
    let mut game = vec![];
    if !auth.name.is_empty() && !sets {
        game.extend(["--username".to_string(), auth.name.clone()]);
        if !auth.uuid.is_empty() && auth.uuid != "0" { game.extend(["--uuid".into(), auth.uuid.replace('-', "")]); }
        if !auth.access_token.is_empty() && auth.access_token != "0" { game.extend(["--accessToken".into(), auth.access_token.clone()]); }
    }
    let with_args = if game.is_empty() { None } else { Some(format!("--args={}", game.join(" "))) };
    let spoken: Vec<String> = args.iter().cloned().chain(with_args.as_ref().map(|_| format!("--args={}", game.iter().enumerate().map(|(i, g)| if i > 0 && game[i - 1] == "--accessToken" { "<token>".to_string() } else { g.clone() }).collect::<Vec<_>>().join(" ")))).collect();
    log(format!("[INFO] {}: {} {}", how.how, how.file.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(), spoken.join(" ")));
    log(if own { format!("[INFO] in {}, on the JDK the project pins ({})", root.display(), home.display()) }
        else { format!("[INFO] in {}, on Java {major}{}", root.display(), dp::wrapper_version(&root).map(|v| format!(" with Gradle {v}")).unwrap_or_default()) });
    log(format!("[INFO] The game runs in {}", dir.display()));
    if sets { log("[INFO] The project sets its own --username, so the launcher's account is left out of it.".into()); }
    std::fs::create_dir_all(&dir)?;
    b.launching.lock().remove(id);
    profiles::touch(&b.paths, id);
    progress("Gradle is building the project");
    start_gradle(b.clone(), id.to_string(), run.to_string(), root, home, how.file, args, with_args, log);
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn start_gradle(b: Arc<Backend>, id: String, run: String, root: PathBuf, home: PathBuf, file: PathBuf, args: Vec<String>, with_args: Option<String>, log: Arc<dyn Fn(String) + Send + Sync>) {
    let logs = b.paths.data.join("logs");
    let _ = std::fs::create_dir_all(&logs);
    let log_path = logs.join(format!("gradle-{}.log", regex::Regex::new(r"[^\w.-]").unwrap().replace_all(&id, "_")));
    let mut argv = args.clone();
    if let Some(a) = &with_args { argv.push(a.clone()); }
    let spawned = (|| -> Result<std::process::Child> {
        let out = std::fs::File::create(&log_path)?;
        let mut c = dp::command(&file, &argv);
        c.current_dir(&root).env("JAVA_HOME", &home).env("GRADLE_OPTS", "-Dorg.gradle.daemon=false")
            .stdin(std::process::Stdio::null()).stdout(out.try_clone()?).stderr(out);
        // Its own process group, so stopping it stops the game it starts.
        #[cfg(unix)]
        { use std::os::unix::process::CommandExt; c.process_group(0); }
        Ok(c.spawn()?)
    })();
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => { log(format!("[ERROR] {e}")); b.emit.emit("launch-progress", json!({ "profileId": id, "done": true, "error": e.to_string() })); return; }
    };
    let pid = child.id();
    b.running.started.lock().insert(pid, profiles::now_ms());
    b.running.list.lock().push((id.clone(), pid));
    b.runs.started(&id, &run, pid);
    b.emit.emit("running-instances-changed", b.running.snapshot());
    b.emit.emit("launch-progress", json!({ "profileId": id, "done": true, "label": "Gradle is running the game" }));
    log(format!("[INFO] Launched through Gradle (PID {pid})"));
    let started = profiles::now_ms();
    tokio::spawn(async move {
        let mut read_to = 0u64;
        let mut rest = String::new();
        let mut said = String::new();
        let mut pump = |rest: &mut String, said: &mut String| {
            let Ok(mut f) = std::fs::File::open(&log_path) else { return };
            let size = f.metadata().map(|m| m.len()).unwrap_or(0);
            if size <= read_to { return; }
            use std::io::{Read, Seek};
            let _ = f.seek(std::io::SeekFrom::Start(read_to));
            let mut buf = vec![0; (size - read_to) as usize];
            if f.read_exact(&mut buf).is_err() { return; }
            read_to = size;
            let t = String::from_utf8_lossy(&buf);
            if said.len() < 4000 { said.push_str(&t); }
            rest.push_str(&t);
            while let Some(i) = rest.find('\n') { let l: String = rest.drain(..=i).collect(); log(l.trim_end_matches(['\r', '\n']).to_string()); }
        };
        let code = loop {
            pump(&mut rest, &mut said);
            match child.try_wait() { Ok(Some(st)) => break st.code().unwrap_or(-1), Ok(None) => {}, Err(_) => break -1 }
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        };
        pump(&mut rest, &mut said);
        if !rest.is_empty() { log(rest.clone()); }
        b.running.list.lock().retain(|(_, p)| *p != pid);
        b.running.started.lock().remove(&pid);
        b.emit.emit("running-instances-changed", b.running.snapshot());
        if with_args.is_some() && code != 0 && said.contains("Unknown command-line option '--args'") {
            log("[INFO] This project's run task will not take arguments, so it is started again without the account.".into());
            start_gradle(b, id, run, root, home, file, args, None, log);
            return;
        }
        if code != 0 { log("[ERROR] Gradle did not finish. The lines above are its own.".into()); }
        log(format!("[INFO] Gradle exited with code {code}"));
        b.runs.ended(&id, &run);
        crate::runs::add_playtime(&b.paths, &id, profiles::now_ms() - started);
        b.game_presence();
    });
}

/// Git operations share one shape: find git and the repository, run, then
/// read the project again for what the checkout changed.
async fn git_op<F, Fut>(b: &Arc<Backend>, o: &Value, work: F) -> Value
where F: FnOnce(Option<PathBuf>, PathBuf, git::Opts) -> Fut, Fut: std::future::Future<Output = git::Out> {
    let (bin, _) = git_bin(b);
    if bin.is_none() { return json!({ "success": false, "error": "There is no Git on this computer.", "advice": git::no_git_advice() }); }
    let pid = s(&o["profileId"]);
    let dir = o["dir"].as_str().map(PathBuf::from).or_else(|| profiles::get(&b.paths, &pid).and_then(|p| p.pointer("/project/root").and_then(|v| v.as_str()).map(PathBuf::from)));
    let Some(dir) = dir else { return json!({ "success": false, "error": "That instance is not a mod project" }) };
    let Some(top) = git::top_level(bin.as_deref(), &dir).await else { return json!({ "success": false, "error": "That project is not in a Git repository" }) };
    let origin = git::run(bin.as_deref(), &["remote", "get-url", "origin"], &git::Opts { cwd: Some(top.clone()), ..Default::default() }, None).await;
    let opts = git::Opts { token: token(b), url: origin.ok.then(|| origin.out.trim().to_string()), ..Default::default() };
    let r = work(bin, top, opts).await;
    let after = if r.ok && !pid.is_empty() { after_project_changed(b, &pid, false).await } else { Value::Null };
    json!({ "success": r.ok, "error": if r.ok { Value::Null } else { json!(if r.err.trim().is_empty() { "Git could not do that".to_string() } else { r.err.trim().to_string() }) },
        "output": format!("{}{}", r.out, r.err), "changed": if after["changed"].is_array() { after["changed"].clone() } else { json!([]) }, "project": after["info"] })
}

async fn fetch_own_gh(b: &Backend, say: &(dyn Fn(String) + Send + Sync)) -> Result<PathBuf> {
    say("Asking GitHub CLI's releases which version is current…".into());
    let rel: Value = crate::http::CLIENT.get("https://api.github.com/repos/cli/cli/releases/latest").header("User-Agent", "minecraft-launcher").header("Accept", "application/vnd.github+json").send().await?.json().await?;
    let asset = git::gh_asset(&rel).ok_or_else(|| anyhow!("No GitHub CLI download was found for this computer."))?;
    let name = s(&asset["name"]);
    let home = b.paths.data.join("gh");
    let archive = b.paths.data.join(if name.ends_with(".tar.gz") { "gh-download.tar.gz" } else { "gh-download.zip" });
    say(format!("Downloading {name}…"));
    crate::http::download(&crate::http::Fetch { url: s(&asset["browser_download_url"]), dest: archive.clone(), sha1: None, size: None }).await?;
    say("Unpacking it…".into());
    let _ = std::fs::remove_dir_all(&home);
    std::fs::create_dir_all(&home)?;
    let (a2, h2) = (archive.clone(), home.clone());
    tokio::task::spawn_blocking(move || -> Result<()> {
        if a2.extension().map(|e| e == "zip").unwrap_or(false) { zip::ZipArchive::new(std::fs::File::open(&a2)?)?.extract(&h2)?; }
        else { tar::Archive::new(flate2::read::GzDecoder::new(std::fs::File::open(&a2)?)).unpack(&h2)?; }
        Ok(())
    }).await??;
    let _ = std::fs::remove_file(&archive);
    let exe = git::own_gh(&b.paths.data).ok_or_else(|| anyhow!("GitHub CLI was downloaded but its program is not in it."))?;
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)); }
    say("GitHub CLI is ready.".into());
    Ok(exe)
}

async fn sign_in(b: &Arc<Backend>) -> Value {
    let data = b.paths.data.clone();
    let em = b.emit.clone();
    let tell = move |v: Value| em.emit("github-signin", v);
    if git::gh_bin(&data).is_none() {
        let t2 = tell.clone();
        if let Err(e) = fetch_own_gh(b, &move |l: String| t2(json!({ "line": l }))).await {
            return json!({ "success": false, "error": format!("GitHub CLI could not be fetched: {e} You can paste a token instead.") });
        }
    }
    let Some(gh) = git::gh_bin(&data) else { return json!({ "success": false, "error": "GitHub CLI is not here yet." }) };
    let _ = git::adopt_system_sign_in(&data).await;
    let st = git::gh(&data, &gh, &["auth", "status", "--hostname", "github.com"], None, false, 20, None).await;
    let mut login = if st.ok { git::login_from_status(&format!("{}\n{}", st.out, st.err)) } else { None };
    if !st.ok {
        let told = std::sync::atomic::AtomicBool::new(false);
        let ui = b.ui.clone();
        let on = |t: &str| {
            if told.load(std::sync::atomic::Ordering::SeqCst) { return; }
            if let Some(code) = git::code_from_gh(t) {
                told.store(true, std::sync::atomic::Ordering::SeqCst);
                let url = "https://github.com/login/device";
                tell(json!({ "code": code, "url": url }));
                ui.open_url(url);
            }
        };
        let r = git::gh(&data, &gh, &["auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--web", "--scopes", "repo", "--insecure-storage"], Some("\n"), false, 15 * 60, Some(&on)).await;
        if !r.ok {
            let t = if r.err.trim().is_empty() { r.out } else { r.err };
            let last: Vec<&str> = t.trim().lines().collect();
            return json!({ "success": false, "error": if last.is_empty() { "GitHub CLI could not sign in".to_string() } else { last[last.len().saturating_sub(2)..].join(" ") } });
        }
    }
    let tok = git::gh(&data, &gh, &["auth", "token", "--hostname", "github.com"], None, false, 20, None).await;
    if tok.ok && !tok.out.trim().is_empty() { let _ = b.store.set(TOKEN_KEY, json!(tok.out.trim())); }
    if login.is_none() { login = git::gh_account(&data).await["login"].as_str().map(String::from); }
    json!({ "success": true, "via": "gh", "login": login, "gitHelper": false })
}

async fn deobf(b: &Backend, mc: &str) -> Value {
    if mc.is_empty() { return json!({ "error": "no version" }); }
    let cache = b.paths.data.join(format!("deobf-{}.json", regex::Regex::new(r"[^0-9a-zA-Z.\-]").unwrap().replace_all(mc, "_")));
    if let Some(v) = std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) { return v; }
    let r: Result<Value> = async {
        let list: Value = crate::http::get_json(&format!("https://meta.fabricmc.net/v2/versions/yarn/{}", urlencoding::encode(mc))).await?;
        let ver = list[0]["version"].as_str().ok_or_else(|| anyhow!("No Yarn mappings for {mc}"))?.to_string();
        let jar = crate::http::CLIENT.get(format!("https://maven.fabricmc.net/net/fabricmc/yarn/{ver}/yarn-{ver}-v2.jar")).send().await?.bytes().await?;
        let mut z = zip::ZipArchive::new(std::io::Cursor::new(jar))?;
        let mut text = String::new();
        std::io::Read::read_to_string(&mut z.by_name("mappings/mappings.tiny").map_err(|_| anyhow!("mappings.tiny missing"))?, &mut text)?;
        let (mut classes, mut methods, mut fields) = (Map::new(), Map::new(), Map::new());
        for line in text.split('\n') {
            let p: Vec<&str> = line.split('\t').collect();
            if line.starts_with("c\t") {
                let (i, n) = (p.get(1).unwrap_or(&"").rsplit('/').next().unwrap_or(""), p.get(2).unwrap_or(&"").rsplit('/').next().unwrap_or(""));
                if !i.is_empty() && !n.is_empty() && i != n { classes.insert(i.into(), json!(n)); }
            } else if line.starts_with("\tm\t") || line.starts_with("\tf\t") {
                if let (Some(a), Some(c)) = (p.get(3), p.get(4)) { if !a.is_empty() && !c.is_empty() && a != c { if line.starts_with("\tm") { methods.insert((*a).into(), json!(c.trim_end())); } else { fields.insert((*a).into(), json!(c.trim_end())); } } }
            }
        }
        Ok(json!({ "classes": classes, "methods": methods, "fields": fields, "yarn": ver }))
    }.await;
    match r {
        Ok(v) => { let _ = std::fs::write(&cache, v.to_string()); v }
        Err(e) => json!({ "error": e.to_string() }),
    }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let (t, id, folder) = (s(&o["type"]), s(&o["id"]), s(&o["folder"]));
    Ok(Some(match ch {
        "devmod:get" => load(b).get(&key(&t, &id)).cloned().unwrap_or_else(|| json!({ "enabled": is_project_instance(b, &t, &id), "mods": [] })),
        "devmod:setEnabled" => {
            let mut st = load(b);
            let e = st.entry(key(&t, &id)).or_insert(json!({ "enabled": false, "mods": [] }));
            e["enabled"] = json!(o["enabled"] == true);
            let out = e.clone();
            save(b, &st);
            watch(b, &t, &id);
            let mut r = json!({ "success": true });
            for (k, v) in out.as_object().into_iter().flatten() { r[k] = v.clone(); }
            r
        }
        "devmod:pickFolder" => match b.ui.pick("Select the mod's project folder, its build folder, or build/libs", &[], false, true).into_iter().next() {
            Some(p) => folder_info(&p), None => json!({ "canceled": true }),
        },
        "devmod:inspect" => folder_info(Path::new(&folder)),
        "devmod:known" => {
            let st = load(b);
            let here: Vec<String> = st.get(&key(&t, &id)).and_then(|e| e["mods"].as_array().cloned()).unwrap_or_default().iter().map(|m| s(&m["folder"])).collect();
            let mut rows: Vec<Value> = vec![];
            for (k, e) in &st {
                for m in e["mods"].as_array().into_iter().flatten() {
                    let f = s(&m["folder"]);
                    if f.is_empty() { continue; }
                    let (kt, kid) = k.split_once(':').unwrap_or((k, ""));
                    let name = if kt == "server" { b.servers.info(kid).map(|i| s(&i["name"])).unwrap_or(kid.into()) } else { profiles::get(&b.paths, kid).map(|p| s(&p["name"])).unwrap_or(kid.into()) };
                    let used = json!({ "type": kt, "id": kid, "name": name });
                    if let Some(r) = rows.iter_mut().find(|r| r["folder"] == f.as_str()) { r["usedBy"].as_array_mut().unwrap().push(used); continue; }
                    let root = m["root"].as_str().map(PathBuf::from).or_else(|| dp::gradle_root_for(Path::new(&f)));
                    rows.push(json!({ "folder": f, "modId": m["modId"], "root": root, "exists": Path::new(&f).exists(), "usedBy": [used], "added": here.contains(&f) }));
                }
            }
            for r in rows.iter_mut() {
                let f = PathBuf::from(s(&r["folder"]));
                let jar = if r["exists"] == true { dp::jars(&f).into_iter().next() } else { None };
                r["jar"] = json!(jar.as_ref().map(|j| j.0.clone()));
                r["builtAt"] = json!(jar.as_ref().map(|j| j.1));
                r["valid"] = json!(r["exists"] == true && (jar.is_some() || dp::gradle_root_for(&f).is_some()));
                r["buildable"] = json!(r["root"].as_str().map(|x| dp::is_gradle_project(Path::new(x))).unwrap_or(false));
            }
            rows.sort_by(|a, b| (a["added"] == true).cmp(&(b["added"] == true)).then(b["builtAt"].as_i64().unwrap_or(0).cmp(&a["builtAt"].as_i64().unwrap_or(0))));
            json!({ "success": true, "mods": rows })
        }
        "devmod:add" => {
            if folder.is_empty() { return Ok(Some(json!({ "success": false, "error": "A folder is required" }))); }
            let (jar_dir, root) = dp::resolve_dev_folder(Path::new(&folder));
            let root = o["root"].as_str().map(PathBuf::from).or(root);
            let mod_id = o["modId"].as_str().filter(|x| !x.is_empty()).map(String::from).or_else(|| dp::newest_jar(&jar_dir).and_then(|j| dp::jar_mod_info(&j)).map(|i| i.0));
            let Some(mod_id) = mod_id else { return Ok(Some(json!({ "success": false, "error": "No built jar to read the mod id from — build it first, or type the id in" }))) };
            let jd = jar_dir.to_string_lossy().into_owned();
            let mut st = load(b);
            let e = st.entry(key(&t, &id)).or_insert(json!({ "enabled": true, "mods": [] }));
            e["enabled"] = json!(true);
            let mut mods: Vec<Value> = e["mods"].as_array().cloned().unwrap_or_default().into_iter().filter(|m| m["folder"] != jd.as_str()).collect();
            mods.push(json!({ "folder": jd, "modId": mod_id, "root": root }));
            e["mods"] = json!(mods);
            save(b, &st);
            let sw = swap(b, &t, &id, Some(&mod_id), &jar_dir, None).await;
            if sw["success"] == true { remember_build(b, &t, &id, &jd, &sw["from"]); mods_changed(b, &t, &id); }
            watch(b, &t, &id);
            json!({ "success": true, "mods": mods, "modId": mod_id, "folder": jd, "root": root, "swap": sw })
        }
        "devmod:build" | "project:build" => {
            let project = ch == "project:build";
            let (t, id) = if project { ("project".to_string(), s(&o["profileId"])) } else { (t, id) };
            let entry = load(b).get(&key(&t, &id)).and_then(|e| e["mods"].as_array().cloned()).unwrap_or_default().into_iter().find(|m| m["folder"] == folder.as_str());
            let root = if project { profiles::get(&b.paths, &id).and_then(|p| p.pointer("/project/root").and_then(|v| v.as_str()).map(PathBuf::from)) }
                else { entry.as_ref().and_then(|m| m["root"].as_str().map(PathBuf::from)).or_else(|| dp::gradle_root_for(Path::new(&folder))) };
            let Some(root) = root else { return Ok(Some(json!({ "success": false, "error": if project { "This instance is not a mod project" } else { "No Gradle project above that folder" } }))) };
            let folder = if project { root.to_string_lossy().into_owned() } else { folder };
            let bk = format!("{t}:{id}:{folder}");
            if !b.dev.builds.lock().insert(bk.clone()) { return Ok(Some(json!({ "success": false, "error": if project { "It is already building" } else { "That mod is already building" } }))); }
            let (em, t2, id2, f2) = (b.emit.clone(), t.clone(), id.clone(), folder.clone());
            let r = build(b, &root, Arc::new(move |l: String| em.emit("devmod:buildLog", json!({ "type": t2, "id": id2, "folder": f2, "line": l })))).await;
            b.dev.builds.lock().remove(&bk);
            let mut r = r;
            if project {
                let libs = root.join("build/libs");
                r["libs"] = json!(libs);
                r["jar"] = json!(dp::newest_jar(&libs).and_then(|j| j.file_name().map(|f| f.to_string_lossy().into_owned())));
            } else if r["success"] == true {
                let sw = swap(b, &t, &id, entry.as_ref().and_then(|m| m["modId"].as_str()), Path::new(&folder), entry.as_ref().and_then(|m| m["pinnedJar"].as_str())).await;
                if sw["success"] == true { remember_build(b, &t, &id, &folder, &sw["from"]); mods_changed(b, &t, &id); }
                r["swap"] = sw;
            }
            r
        }
        "devmod:listJars" => json!(dp::jars(Path::new(&folder)).into_iter().map(|(n, m)| json!({ "name": n, "mtime": m })).collect::<Vec<_>>()),
        "devmod:swapTo" => {
            let jar = s(&o["jar"]);
            let mod_id = s(&o["modId"]);
            let src = Path::new(&folder).join(&jar);
            if jar.contains(['/', '\\']) || !src.exists() { return Ok(Some(json!({ "error": "That jar no longer exists" }))); }
            let (mods, _) = target(b, &t, &id);
            std::fs::create_dir_all(&mods)?;
            let dest_name = format!("{mod_id}-dev.jar");
            let info = dp::jar_mod_info(&src);
            let off = dp::clear_dev_jars(&mods, &dest_name, &mod_id, info.as_ref().map(|i| i.0.as_str()));
            let dest = format!("{dest_name}{}", if off { ".disabled" } else { "" });
            let from = dp::build_stamp(&src);
            std::fs::copy(&src, mods.join(&dest))?;
            let mut st = load(b);
            if let Some(m) = st.get_mut(&key(&t, &id)).and_then(|e| e["mods"].as_array_mut()).and_then(|a| a.iter_mut().find(|m| m["folder"] == folder.as_str())) {
                m["pinnedJar"] = json!(jar); m["builtFrom"] = json!(from);
                save(b, &st);
            }
            json!({ "success": true, "dest": dest, "pinnedJar": jar, "disabled": off })
        }
        "devmod:unpin" => {
            let mut st = load(b);
            let Some(m) = st.get_mut(&key(&t, &id)).and_then(|e| e["mods"].as_array_mut()).and_then(|a| a.iter_mut().find(|m| m["folder"] == folder.as_str())) else { return Ok(Some(json!({ "error": "Not registered" }))) };
            m.as_object_mut().unwrap().remove("pinnedJar");
            let mid = s(&m["modId"]);
            save(b, &st);
            let r = swap(b, &t, &id, Some(&mid), Path::new(&folder), None).await;
            if r["success"] == true { remember_build(b, &t, &id, &folder, &r["from"]); json!({ "success": true, "dest": r["dest"] }) } else { json!({ "error": r["error"].as_str().unwrap_or("Swap failed") }) }
        }
        "devmod:remove" => {
            let mut st = load(b);
            let mods = match st.get_mut(&key(&t, &id)) {
                Some(e) => { let m: Vec<Value> = e["mods"].as_array().cloned().unwrap_or_default().into_iter().filter(|m| m["folder"] != folder.as_str()).collect(); e["mods"] = json!(m); m }
                None => vec![],
            };
            save(b, &st);
            watch(b, &t, &id);
            json!({ "success": true, "mods": mods })
        }
        "project:inspect" => project_info_with_icon(b, Path::new(&folder)).await,
        "project:pick" => match b.ui.pick("Select the mod project's folder", &[], false, true).into_iter().next() {
            Some(p) => project_info_with_icon(b, &p).await, None => json!({ "canceled": true }),
        },
        "deobf:get" => deobf(b, &s(&arg(a, 0))).await,
        "git:available" => {
            let (bin, how) = git_bin(b);
            json!({ "success": true, "bin": bin.as_ref().and_then(|p| p.file_name().map(|f| f.to_string_lossy().into_owned())), "how": how,
                "advice": if bin.is_some() { Value::Null } else { git::no_git_advice() }, "hasToken": token(b).is_some() })
        }
        "git:setToken" => {
            let tk = s(&o["token"]).trim().to_string();
            if tk.is_empty() { b.store.delete(TOKEN_KEY)?; json!({ "success": true, "hasToken": false }) } else { b.store.set(TOKEN_KEY, json!(tk))?; json!({ "success": true, "hasToken": true }) }
        }
        "github:account" => {
            if let Some(tk) = git::adopt_system_sign_in(&b.paths.data).await { if token(b).is_none() { b.store.set(TOKEN_KEY, json!(tk))?; } }
            let mut r = git::gh_account(&b.paths.data).await;
            r["success"] = json!(true);
            r["hasToken"] = json!(token(b).is_some());
            r
        }
        "github:signIn" => { let _g = b.dev.signing_in.lock().await; sign_in(b).await }
        "github:signOut" => {
            if let Some(gh) = git::gh_bin(&b.paths.data) { let _ = git::gh(&b.paths.data, &gh, &["auth", "logout", "--hostname", "github.com"], Some("y\n"), false, 20, None).await; }
            b.store.delete(TOKEN_KEY)?;
            json!({ "success": true })
        }
        "git:info" => {
            let (bin, _) = git_bin(b);
            if bin.is_none() { return Ok(Some(json!({ "success": true, "git": false, "advice": git::no_git_advice() }))); }
            let dir = o["dir"].as_str().map(PathBuf::from).or_else(|| profiles::get(&b.paths, &s(&o["profileId"])).and_then(|p| p.pointer("/project/root").and_then(|v| v.as_str()).map(PathBuf::from)));
            let Some(dir) = dir else { return Ok(Some(json!({ "success": false, "error": "That instance is not a mod project" }))) };
            let mut r = git::info(bin.as_deref(), &dir).await;
            if r["repo"] != true { return Ok(Some(json!({ "success": true, "git": true, "repo": false, "dir": dir }))); }
            r["branches"] = git::branches(bin.as_deref(), Path::new(&s(&r["dir"]))).await;
            r["success"] = json!(true); r["git"] = json!(true); r["hasToken"] = json!(token(b).is_some());
            r
        }
        "git:fetch" => git_op(b, &o, |bin, top, op| async move { git::fetch_all(bin.as_deref(), &top, &op).await }).await,
        "git:pull" => git_op(b, &o, |bin, top, op| async move { git::pull(bin.as_deref(), &top, &op).await }).await,
        "git:checkout" => { let (r, ab) = (s(&o["ref"]), o["asBranch"] == true); git_op(b, &o, |bin, top, op| async move { git::checkout(bin.as_deref(), &top, &r, ab, &op).await }).await }
        "git:setRemote" => { let (n, u) = (s(&o["name"]), s(&o["url"])); git_op(b, &o, |bin, top, op| async move { git::set_remote(bin.as_deref(), &top, &n, &u, &op).await }).await }
        "git:cloneTarget" => match git::read_clone_url(&s(&o["url"])) {
            Err(e) => json!({ "success": false, "error": e }),
            Ok((url, name, host)) => {
                let into = o["parent"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| b.paths.data.join("projects"));
                let dest = into.join(&name);
                let taken = std::fs::read_dir(&dest).map(|mut r| r.next().is_some()).unwrap_or(false);
                let (bin, _) = git_bin(b);
                let already = taken && bin.is_some() && git::same_repository(&git::origin_of(bin.as_deref(), &dest).await.unwrap_or_default(), &url);
                json!({ "success": true, "url": url, "name": name, "host": host, "parent": into, "dest": dest, "taken": taken, "alreadyCloned": already })
            }
        },
        "git:pickParent" => match b.ui.pick("Where should the project be cloned to?", &[], false, true).into_iter().next() {
            Some(p) => json!({ "success": true, "parent": p }), None => json!({ "canceled": true }),
        },
        "git:clone" => {
            let (bin, _) = git_bin(b);
            if bin.is_none() { return Ok(Some(json!({ "success": false, "error": "There is no Git on this computer.", "advice": git::no_git_advice() }))); }
            let into = o["parent"].as_str().filter(|p| !p.is_empty()).map(PathBuf::from).unwrap_or_else(|| b.paths.data.join("projects"));
            if let Err(e) = std::fs::create_dir_all(&into) { return Ok(Some(json!({ "success": false, "error": format!("That folder could not be made: {e}") }))); }
            let em = b.emit.clone();
            let r = git::clone(bin.as_deref(), &s(&o["url"]), &into, o["name"].as_str(), o["branch"].as_str(), token(b), &move |l: &str| em.emit("git-progress", json!({ "line": l }))).await;
            match r {
                Err((err, host)) => json!({ "success": false, "error": if err.is_empty() { "It could not be cloned".to_string() } else { err.clone() },
                    "needsAuth": regex::Regex::new(r#"(?i)Authentication failed|could not read Username|terminal prompts disabled|repository ['"]?.*['"]? not found"#).unwrap().is_match(&err), "host": host }),
                Ok((dest, _, _, _)) => {
                    let info = project_info_with_icon(b, &dest).await;
                    let ok = info["success"] == true;
                    json!({ "success": true, "dir": dest, "project": if ok { info.clone() } else { Value::Null }, "error": if ok { Value::Null } else { info["error"].clone() } })
                }
            }
        }
        "git:install" => {
            if !cfg!(windows) { return Ok(Some(json!({ "success": false, "error": git::no_git_advice()["say"] }))); }
            let say = |l: &str| b.emit.emit("git-progress", json!({ "line": l }));
            say("Asking git-for-windows which version is current…");
            let rel: Value = match crate::http::CLIENT.get("https://api.github.com/repos/git-for-windows/git/releases/latest").header("User-Agent", "minecraft-launcher").header("Accept", "application/vnd.github+json").send().await {
                Ok(r) => r.json().await.unwrap_or(Value::Null), Err(_) => Value::Null };
            let Some(asset) = git::min_git_asset(&rel) else { return Ok(Some(json!({ "success": false, "error": "The download could not be found. Install Git yourself and the launcher will use it." }))) };
            let home = b.paths.data.join("git");
            let zip_at = b.paths.data.join("git-download.zip");
            say(&format!("Downloading {}…", s(&asset["name"])));
            let r: Result<()> = async {
                crate::http::download(&crate::http::Fetch { url: s(&asset["browser_download_url"]), dest: zip_at.clone(), sha1: None, size: None }).await?;
                let _ = std::fs::remove_dir_all(&home);
                std::fs::create_dir_all(&home)?;
                zip::ZipArchive::new(std::fs::File::open(&zip_at)?)?.extract(&home)?;
                Ok(())
            }.await;
            let _ = std::fs::remove_file(&zip_at);
            if let Err(e) = r { return Ok(Some(json!({ "success": false, "error": format!("It could not be fetched: {e}") }))); }
            match git::own_git(&b.paths.data) {
                Some(p) => { say("Done."); json!({ "success": true, "bin": p.file_name().map(|f| f.to_string_lossy().into_owned()), "how": "own" }) }
                None => json!({ "success": false, "error": "It was downloaded but there is no git.exe in it." }),
            }
        }
        _ => return Ok(None),
    }))
}
