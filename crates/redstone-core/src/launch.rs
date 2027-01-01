//! Starting an instance: its loader's version file, the game's files, the
//! Java it needs, the command line built from the version file's own
//! arguments, and the running game watched until it exits. Progress and the
//! game's output go to the pages on the channels the Electron app used:
//! `launch-progress`, `launcher-log`, `running-instances-changed`.

use crate::accounts::GameAuth;
use crate::events::SharedEmitter;
use crate::http::{self, OnProgress};
use crate::{java, loaders, profiles, rules, versions, Paths};
use anyhow::{anyhow, Context, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use tokio::io::{AsyncBufReadExt, BufReader};

/// What a launch was asked for beyond the instance itself.
#[derive(Default, Clone)]
pub struct Options {
    pub ram_min_mb: u64,
    pub ram_max_mb: u64,
    pub custom_java: Option<String>,
    pub verify: bool,
    /// `{ type: "multiplayer" | "singleplayer", identifier }`
    pub quick_play: Option<Value>,
    pub extra_jvm: Vec<String>,
    /// Arguments added to the game's own, after them.
    pub extra_game: Vec<String>,
    /// The game window's size (Settings > Game); None: the game's own.
    pub window: Option<(u32, u32)>,
    pub fullscreen: bool,
    /// Only make the files ready: the phone hands the game to Amethyst,
    /// which brings its own Java and natives and builds its own command line.
    pub files_only: bool,
}

/// Everything needed to run it, once the files are in place.
pub struct Prepared {
    pub version_id: String,
    pub version: Value,
    pub java: Option<PathBuf>,
    pub args: Vec<String>,
    pub game_dir: PathBuf,
}

fn classpath_sep() -> &'static str { if cfg!(windows) { ";" } else { ":" } }

/// `${name}` in an argument, from `vars`.
fn subst(s: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("${") {
        out.push_str(&rest[..i]);
        match rest[i..].find('}') {
            Some(j) => {
                let key = &rest[i + 2..i + j];
                match vars.get(key) { Some(v) => out.push_str(v), None => out.push_str(&rest[i..i + j + 1]) }
                rest = &rest[i + j + 1..];
            }
            None => { out.push_str(&rest[i..]); rest = ""; }
        }
    }
    out.push_str(rest);
    out
}

/// The version file's argument list (strings, and rule-guarded groups), with
/// the rules applied and the placeholders filled.
fn args_of(list: Option<&Value>, vars: &HashMap<&str, String>, features: &[&str]) -> Vec<String> {
    let mut out = vec![];
    for a in list.and_then(|l| l.as_array()).into_iter().flatten() {
        match a {
            Value::String(s) => out.push(subst(s, vars)),
            Value::Object(o) => {
                if !rules::allowed(o.get("rules"), features) { continue; }
                match o.get("value") {
                    Some(Value::String(s)) => out.push(subst(s, vars)),
                    Some(Value::Array(v)) => out.extend(v.iter().filter_map(|x| x.as_str()).map(|x| subst(x, vars))),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    out
}

/// The whole command line, after the java binary. Pure: tested without
/// downloading anything.
pub fn build_args(v: &Value, version_id: &str, cp: &[PathBuf], game_dir: &Path, assets_root: &Path, asset_index: &str,
    natives: &Path, libdir: &Path, auth: &GameAuth, o: &Options) -> Vec<String> {
    let sep = classpath_sep();
    let classpath = cp.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>().join(sep);
    let legacy_assets = if asset_index == "legacy" || asset_index == "pre-1.6" { assets_root.join("virtual").join(asset_index) } else { assets_root.to_path_buf() };
    let mut vars: HashMap<&str, String> = HashMap::new();
    vars.insert("auth_player_name", auth.name.clone());
    vars.insert("version_name", version_id.to_string());
    vars.insert("game_directory", game_dir.to_string_lossy().into());
    vars.insert("assets_root", assets_root.to_string_lossy().into());
    vars.insert("game_assets", legacy_assets.to_string_lossy().into());
    vars.insert("assets_index_name", asset_index.to_string());
    vars.insert("auth_uuid", auth.uuid.clone());
    vars.insert("auth_access_token", auth.access_token.clone());
    vars.insert("auth_session", format!("token:{}:{}", auth.access_token, auth.uuid));
    vars.insert("clientid", "".into());
    vars.insert("auth_xuid", auth.xuid.clone());
    vars.insert("user_type", auth.user_type.into());
    vars.insert("user_properties", "{}".into());
    vars.insert("version_type", v["type"].as_str().unwrap_or("release").into());
    vars.insert("natives_directory", natives.to_string_lossy().into());
    vars.insert("library_directory", libdir.to_string_lossy().into());
    vars.insert("classpath_separator", sep.into());
    vars.insert("classpath", classpath.clone());
    vars.insert("launcher_name", "redstone-launcher".into());
    vars.insert("launcher_version", crate::VERSION.into());
    let mut features: Vec<&str> = vec![];
    if let Some((w, h)) = o.window {
        features.push("has_custom_resolution");
        vars.insert("resolution_width", w.to_string());
        vars.insert("resolution_height", h.to_string());
    }
    if let Some(q) = &o.quick_play {
        let id = q["identifier"].as_str().unwrap_or("").to_string();
        match q["type"].as_str() {
            Some("singleplayer") => { features.push("is_quick_play_singleplayer"); vars.insert("quickPlaySingleplayer", id); }
            Some("multiplayer") => { features.push("is_quick_play_multiplayer"); vars.insert("quickPlayMultiplayer", id); }
            _ => {}
        }
    }

    let mut args = vec![];
    if o.ram_max_mb > 0 { args.push(format!("-Xmx{}M", o.ram_max_mb)); }
    if o.ram_min_mb > 0 { args.push(format!("-Xms{}M", o.ram_min_mb.min(o.ram_max_mb.max(o.ram_min_mb)))); }
    args.extend(o.extra_jvm.iter().cloned());
    if let Some(log) = v.pointer("/logging/client") {
        if let (Some(arg), Some(id)) = (log["argument"].as_str(), log.pointer("/file/id").and_then(|x| x.as_str())) {
            let p = assets_root.join("log_configs").join(id);
            args.push(arg.replace("${path}", &p.to_string_lossy()));
        }
    }
    if v.pointer("/arguments/jvm").is_some() {
        args.extend(args_of(v.pointer("/arguments/jvm"), &vars, &features));
    } else {
        // Before 1.13 the version file gives no JVM arguments: the ones the
        // official launcher always added.
        if cfg!(target_os = "macos") { args.push("-XstartOnFirstThread".into()); }
        args.push(format!("-Djava.library.path={}", natives.display()));
        args.push("-cp".into());
        args.push(classpath);
    }
    args.push(v["mainClass"].as_str().unwrap_or("net.minecraft.client.main.Main").to_string());
    let modern = v.pointer("/arguments/game").is_some();
    if modern {
        args.extend(args_of(v.pointer("/arguments/game"), &vars, &features));
    } else if let Some(s) = v["minecraftArguments"].as_str() {
        args.extend(s.split_whitespace().map(|a| subst(a, &vars)));
    }
    // The window size: a version file that knows the feature has put it in
    // already; an older one is told the way the old launcher did.
    if let Some((w, h)) = o.window {
        if !args.iter().any(|a| a == "--width") { args.extend(["--width".into(), w.to_string(), "--height".into(), h.to_string()]); }
    }
    if o.fullscreen && !args.iter().any(|a| a == "--fullscreen") { args.push("--fullscreen".into()); }
    args.extend(o.extra_game.iter().cloned());
    // Joining a server the classic way (--server/--port), as before 1.20:
    // asked for as "legacy", or a multiplayer join on a version too old to
    // have Quick Play.
    if let Some(q) = &o.quick_play {
        if q["type"] == "legacy" || (q["type"] == "multiplayer" && !modern) {
            let id = q["identifier"].as_str().unwrap_or("").trim();
            let (host, port) = if let Some(rest) = id.strip_prefix('[') {
                match rest.split_once(']') { Some((h, p)) => (format!("[{h}]"), p.strip_prefix(':').filter(|p| p.parse::<u16>().is_ok()).unwrap_or("25565").to_string()), None => (id.to_string(), "25565".into()) }
            } else {
                id.rsplit_once(':').filter(|(_, p)| p.parse::<u16>().is_ok()).map(|(h, p)| (h.to_string(), p.to_string())).unwrap_or((id.to_string(), "25565".into()))
            };
            args.extend(["--server".into(), host, "--port".into(), port]);
        }
    }
    args
}

/// Makes everything ready to run an instance, and returns how to run it.
pub async fn prepare(paths: &Paths, profile: &Value, auth: &GameAuth, o: &Options, emit: &SharedEmitter) -> Result<Prepared> {
    let id = profiles::id_of(profile);
    let root = profiles::root_of(paths, profile);
    std::fs::create_dir_all(&root)?;
    let game = profile["version"].as_str().ok_or_else(|| anyhow!("This instance has no Minecraft version"))?.to_string();
    let loader = profile["loader"].as_str().unwrap_or("vanilla").to_string();
    let lv = profile["loaderVersion"].as_str().unwrap_or("").to_string();
    let progress = |label: &str, cur: Option<usize>, total: Option<usize>| {
        emit.emit("launch-progress", json!({ "profileId": id, "label": label, "current": cur, "total": total }));
    };
    let em = emit.clone(); let pid = id.clone();
    let log = move |m: String| em.emit("launcher-log", json!({ "profileId": pid, "run": Value::Null, "msg": m }));
    let on = |label: &'static str| -> Option<OnProgress> {
        let e = emit.clone(); let id = id.clone();
        Some(Arc::new(move |n: usize, t: usize, _f: &str| { e.emit("launch-progress", json!({ "profileId": id, "label": label, "current": n, "total": t })); }))
    };

    progress(&format!("Getting Minecraft {game}"), None, None);
    let base = versions::resolved(&root, &game).await?;
    // The Java is the game's (a loader runs on the game's Java), and a Forge
    // or NeoForge installer needs it before the loader exists.
    let java = if o.files_only { None } else {
        progress("Getting Java", None, None);
        Some(java::for_version(&paths.runtimes(), &base, o.custom_java.as_deref(), on("Downloading Java")).await?)
    };
    if loaders::normalize(&loader) != "vanilla" { progress(&format!("Setting up {loader}"), None, None); }
    let version_id = loaders::ensure(&root, &game, &loader, &lv, java.as_deref(), &log).await
        .with_context(|| format!("Setting up {loader}"))?;
    let v = if version_id == game { base } else { versions::resolved(&root, &version_id).await? };

    let libdir = root.join("libraries");
    let plan = versions::libraries(&v, &libdir);
    progress("Downloading libraries", Some(0), Some(plan.fetch.len()));
    http::download_all(plan.fetch.clone(), o.verify, 16, on("Downloading libraries")).await?;
    let mut client = versions::client_fetches(&v, &root, &paths.assets());
    client.retain(|f| !f.url.is_empty());
    http::download_all(client, o.verify, 2, None).await?;
    progress("Downloading assets", None, None);
    let asset_index = versions::assets(&v, &paths.assets(), &root, o.verify, on("Downloading assets")).await?;

    let natives = root.join("natives").join(&version_id);
    if !o.files_only {
        let _ = std::fs::remove_dir_all(&natives);
        { let (list, dir) = (plan.natives.clone(), natives.clone()); tokio::task::spawn_blocking(move || versions::extract_natives(&list, &dir)).await??; }
    }
    let mut cp = plan.classpath.clone();
    cp.push(versions::client_jar(&v, &root)?);
    let args = build_args(&v, &version_id, &cp, &root, &paths.assets(), &asset_index, &natives, &libdir, auth, o);
    Ok(Prepared { version_id, version: v, java, args, game_dir: root })
}

/// The games this launcher started that are still running.
#[derive(Default)]
pub struct Running {
    pub list: Mutex<Vec<(String, u32)>>,
    /// When each one started (by process id), for the play time and the pages.
    pub started: Mutex<std::collections::HashMap<u32, i64>>,
}

impl Running {
    pub fn snapshot(&self) -> Value {
        let started = self.started.lock();
        Value::Array(self.list.lock().iter().map(|(id, pid)| json!({ "id": id, "pid": pid, "startTime": started.get(pid) })).collect())
    }
}

/// Starts a prepared game and follows it: its output to the page, and the
/// running list told when it starts and when it ends.
pub async fn spawn(prepared: Prepared, profile_id: String, running: Arc<Running>, emit: SharedEmitter,
    on_exit: Box<dyn FnOnce(u32, Option<i32>, i64) + Send>) -> Result<u32> {
    let java = prepared.java.clone().ok_or_else(|| anyhow!("no Java to run it with"))?;
    let mut cmd = tokio::process::Command::new(&java);
    cmd.args(&prepared.args).current_dir(&prepared.game_dir)
        .stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped()).stdin(std::process::Stdio::null());
    // No console window, and a process group of its own: closing the
    // launcher (or stopping it from a terminal) leaves the game running.
    #[cfg(windows)]
    { cmd.creation_flags(0x08000000 | 0x00000200); }
    #[cfg(unix)]
    { cmd.process_group(0); }
    let mut child = cmd.spawn().with_context(|| format!("starting {}", java.display()))?;
    let pid = child.id().unwrap_or(0);
    running.started.lock().insert(pid, crate::profiles::now_ms());
    running.list.lock().push((profile_id.clone(), pid));
    emit.emit("launch-progress", json!({ "profileId": profile_id, "done": true }));
    emit.emit("running-instances-changed", running.snapshot());
    let pipe = |r: Box<dyn tokio::io::AsyncRead + Unpin + Send>, emit: SharedEmitter, id: String| {
        tokio::spawn(async move {
            let mut lines = BufReader::new(r).lines();
            let mut xml = XmlLog::default();
            while let Ok(Some(l)) = lines.next_line().await {
                if let Some(out) = xml.feed(&l) {
                    emit.emit("launcher-log", json!({ "profileId": id, "run": Value::Null, "msg": censor(&out) }));
                }
            }
        });
    };
    if let Some(o) = child.stdout.take() { pipe(Box::new(o), emit.clone(), profile_id.clone()); }
    if let Some(e) = child.stderr.take() { pipe(Box::new(e), emit.clone(), profile_id.clone()); }
    let started = crate::profiles::now_ms();
    tokio::spawn(async move {
        let status = child.wait().await;
        running.list.lock().retain(|(_, p)| *p != pid);
        running.started.lock().remove(&pid);
        let code = status.ok().and_then(|s| exit_code(&s));
        emit.emit("launcher-log", json!({ "profileId": profile_id, "run": Value::Null, "msg": format!("[Redstone] The game exited (code {})", code.map(|c| c.to_string()).unwrap_or("?".into())) }));
        emit.emit("running-instances-changed", running.snapshot());
        on_exit(pid, code, crate::profiles::now_ms() - started);
    });
    Ok(pid)
}

/// The exit code, or for a process ended by a signal (no code of its own on
/// Linux and macOS) the shell's 128 + signal, so a kill still reads as a crash.
pub fn exit_code(s: &std::process::ExitStatus) -> Option<i32> {
    if let Some(c) = s.code() { return Some(c); }
    #[cfg(unix)]
    { use std::os::unix::process::ExitStatusExt; if let Some(sig) = s.signal() { return Some(128 + sig); } }
    None
}

/// Mojang's logging config (which the game is given, as it carries their
/// fix for the Log4Shell hole on old versions) writes each line as a log4j
/// XML event. This turns those back into the usual
/// `[time] [thread/LEVEL]: message` lines; anything else passes through.
#[derive(Default)]
pub struct XmlLog { buf: Option<String> }

impl XmlLog {
    pub fn feed(&mut self, line: &str) -> Option<String> {
        let t = line.trim_start();
        if self.buf.is_none() && !t.starts_with("<log4j:Event") { return Some(line.to_string()); }
        let b = self.buf.get_or_insert_with(String::new);
        b.push_str(line); b.push('\n');
        if !t.contains("</log4j:Event>") { return None; }
        let ev = self.buf.take().unwrap_or_default();
        let attr = |name: &str| -> String {
            let k = format!("{name}=\"");
            ev.find(&k).and_then(|i| ev[i + k.len()..].split('"').next().map(String::from)).unwrap_or_default()
        };
        let msg = ev.split("<![CDATA[").nth(1).and_then(|m| m.rsplit_once("]]>").map(|x| x.0.to_string())).unwrap_or_default();
        let thrown = ev.split("<log4j:Throwable><![CDATA[").nth(1).and_then(|m| m.split("]]>").next()).map(|x| format!("\n{}", x.trim_end())).unwrap_or_default();
        let msg = if thrown.is_empty() { msg } else { msg.split("]]></log4j:Message>").next().unwrap_or("").to_string() };
        Some(format!("[{}] [{}/{}]: {}{}", clock(attr("timestamp").parse().unwrap_or(0)), attr("thread"), attr("level"), msg, thrown))
    }
}

/// A log time, in this computer's time zone, as the game prints it.
fn clock(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local.timestamp_millis_opt(ms).single().map(|t| t.format("%H:%M:%S").to_string()).unwrap_or_default()
}

/// The access token never goes to a log.
pub fn censor(line: &str) -> String {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)(--(?:accessToken|access_token|xuid|clientId|session)[=\s]+)(\S+)").unwrap());
    RE.replace_all(line, "$1****").into_owned()
}

pub fn stop(pid: u32) -> bool {
    // A dev instance's Gradle leads its own process group, with the game in
    // it: the whole group goes. Anything else is not a group leader.
    #[cfg(unix)]
    {
        let group = std::process::Command::new("kill").args(["-TERM", "--", &format!("-{pid}")]).stderr(std::process::Stdio::null()).status().map(|s| s.success()).unwrap_or(false);
        group || std::process::Command::new("kill").arg(pid.to_string()).status().map(|s| s.success()).unwrap_or(false)
    }
    #[cfg(windows)]
    { std::process::Command::new("taskkill").args(["/PID", &pid.to_string(), "/T", "/F"]).status().map(|s| s.success()).unwrap_or(false) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn modern_and_legacy_command_lines() {
        let auth = GameAuth { name: "Steve".into(), uuid: "u".into(), access_token: "tok".into(), xuid: "0".into(), user_type: "msa" };
        let o = Options { ram_min_mb: 1024, ram_max_mb: 2048, quick_play: Some(json!({ "type": "multiplayer", "identifier": "play.example.net:25570" })), ..Default::default() };
        let modern = json!({ "mainClass": "M", "type": "release",
            "arguments": {
              "jvm": ["-Djava.library.path=${natives_directory}", "-cp", "${classpath}"],
              "game": ["--username", "${auth_player_name}", "--accessToken", "${auth_access_token}",
                       { "rules": [{ "action": "allow", "features": { "is_quick_play_multiplayer": true } }], "value": ["--quickPlayMultiplayer", "${quickPlayMultiplayer}"] },
                       { "rules": [{ "action": "allow", "features": { "is_demo_user": true } }], "value": "--demo" }] } });
        let a = build_args(&modern, "1.21.4", &[PathBuf::from("/l/a.jar"), PathBuf::from("/v/c.jar")], Path::new("/g"), Path::new("/as"), "19", Path::new("/n"), Path::new("/l"), &auth, &o);
        let sep = classpath_sep();
        assert_eq!(a, vec!["-Xmx2048M".to_string(), "-Xms1024M".into(), "-Djava.library.path=/n".into(), "-cp".into(), format!("/l/a.jar{sep}/v/c.jar"), "M".into(),
            "--username".into(), "Steve".into(), "--accessToken".into(), "tok".into(), "--quickPlayMultiplayer".into(), "play.example.net:25570".into()]);
        let legacy = json!({ "mainClass": "net.minecraft.client.Minecraft", "minecraftArguments": "${auth_player_name} ${auth_session} --assetsDir ${game_assets}" });
        let b = build_args(&legacy, "1.5.2", &[], Path::new("/g"), Path::new("/as"), "pre-1.6", Path::new("/n"), Path::new("/l"), &auth, &o);
        let tail: Vec<&str> = b.iter().skip_while(|x| *x != "net.minecraft.client.Minecraft").map(|s| s.as_str()).collect();
        assert_eq!(tail, vec!["net.minecraft.client.Minecraft", "Steve", "token:tok:u", "--assetsDir", "/as/virtual/pre-1.6", "--server", "play.example.net", "--port", "25570"]);
        // A "legacy" join on a 1.13-1.19 version, which has no Quick Play.
        let o2 = Options { quick_play: Some(json!({ "type": "legacy", "identifier": "[::1]:25599" })), ..Default::default() };
        let c = build_args(&modern, "1.16.5", &[], Path::new("/g"), Path::new("/as"), "1", Path::new("/n"), Path::new("/l"), &auth, &o2);
        assert_eq!(&c[c.len() - 4..], &["--server", "[::1]", "--port", "25599"]);
        assert!(!c.iter().any(|x| x == "--quickPlayMultiplayer"));
        // Settings > Game: the window size through the version file's own
        // feature where it has one, by hand where it has not; fullscreen and
        // the extra game arguments last.
        let with_res = json!({ "mainClass": "M", "arguments": { "jvm": [], "game": ["--username", "${auth_player_name}",
            { "rules": [{ "action": "allow", "features": { "has_custom_resolution": true } }], "value": ["--width", "${resolution_width}", "--height", "${resolution_height}"] }] } });
        let o3 = Options { window: Some((1280, 720)), fullscreen: true, extra_game: vec!["--foo".into()], ..Default::default() };
        let d = build_args(&with_res, "1.21.4", &[], Path::new("/g"), Path::new("/as"), "1", Path::new("/n"), Path::new("/l"), &auth, &o3);
        assert_eq!(&d[d.len() - 6..], &["--width", "1280", "--height", "720", "--fullscreen", "--foo"]);
        assert_eq!(d.iter().filter(|x| *x == "--width").count(), 1);
        let e = build_args(&legacy, "1.5.2", &[], Path::new("/g"), Path::new("/as"), "pre-1.6", Path::new("/n"), Path::new("/l"), &auth, &o3);
        assert_eq!(&e[e.len() - 6..], &["--width", "1280", "--height", "720", "--fullscreen", "--foo"]);
        let f = build_args(&with_res, "1.21.4", &[], Path::new("/g"), Path::new("/as"), "1", Path::new("/n"), Path::new("/l"), &auth, &Options::default());
        assert!(!f.iter().any(|x| x == "--width" || x == "--fullscreen"));
    }
    #[test]
    fn xml_log_lines_read_as_text() {
        let mut x = XmlLog::default();
        assert_eq!(x.feed("plain").as_deref(), Some("plain"));
        assert!(x.feed(r#"  <log4j:Event logger="flk" timestamp="1798235195638" level="INFO" thread="Render thread">"#).is_none());
        assert!(x.feed("    <log4j:Message><![CDATA[Setting user: Tester]]></log4j:Message>").is_none());
        assert_eq!(x.feed("  </log4j:Event>").as_deref(), Some(format!("[{}] [Render thread/INFO]: Setting user: Tester", clock(1798235195638)).as_str()));
    }
    #[test]
    fn tokens_are_hidden() {
        assert_eq!(censor("x --accessToken abc.def y"), "x --accessToken **** y");
    }
}
