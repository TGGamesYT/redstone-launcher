//! Event servers: saved definitions (event-servers.json), and running one:
//! its questions one at a time, making the server it describes with its
//! content, then each stage's commands as the server reaches it (started,
//! "Done", every player that joins), sharing it when the file says so.

use super::{arg, s, Backend};
use crate::event_server as ev;
use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::{Arc, Weak};

pub struct Run {
    def: Value,
    vars: ev::Vars,
    phase: String,
    server: Option<String>,
    share: bool,
    fully_started: bool,
}

#[derive(Default)]
pub struct State {
    runs: Mutex<HashMap<String, Run>>,
    hooked: std::sync::OnceLock<()>,
}

fn file(b: &Backend) -> std::path::PathBuf { b.paths.data.join("event-servers.json") }
fn load(b: &Backend) -> Vec<Value> { std::fs::read_to_string(file(b)).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).and_then(|v| v.as_array().cloned()).unwrap_or_default() }
fn save(b: &Backend, l: &[Value]) { let _ = std::fs::write(file(b), serde_json::to_string_pretty(l).unwrap_or_default()); }

fn say(b: &Backend, run: &str, text: &str, kind: Option<&str>) { b.emit.emit("eventserver-progress", json!({ "run": run, "text": text, "kind": kind })); }

fn step(run: &Run) -> Value {
    match ev::next_question(&run.def, &run.phase, &run.vars) {
        Some(q) => json!({ "done": false, "question": q, "phase": run.phase }),
        None => json!({ "done": false, "question": null, "phase": run.phase, "ready": true }),
    }
}
fn merge(mut a: Value, b: Value) -> Value { if let (Some(x), Some(y)) = (a.as_object_mut(), b.as_object()) { for (k, v) in y { x.insert(k.clone(), v.clone()); } } a }

fn base36(mut n: u64) -> String {
    let d = b"0123456789abcdefghijklmnopqrstuvwxyz";
    let mut out = vec![];
    loop { out.push(d[(n % 36) as usize]); n /= 36; if n == 0 { break; } }
    out.reverse();
    String::from_utf8(out).unwrap()
}

async fn send_commands(b: &Backend, run_id: &str, server: &str, cmds: Vec<String>) {
    for c in cmds {
        match b.servers.command(server, &c).await {
            Ok(_) => say(b, run_id, &format!("> {c}"), None),
            Err(e) => say(b, run_id, &format!("could not send \"{c}\": {e}"), Some("error")),
        }
    }
}

/// One piece of content into its folder of the server.
async fn install(b: &Backend, server: &str, kind: &str, r: &str, spec: &Value) -> Result<String> {
    let (provider, id) = ev::split_ref(r).ok_or_else(|| anyhow!("\"{r}\" is not a provider and an id."))?;
    let kinds = ev::content_kinds();
    let dir = kinds.as_array().unwrap().iter().find(|k| k["id"] == kind).and_then(|k| k["dir"].as_str()).ok_or_else(|| anyhow!("\"{kind}\" is not a kind of content."))?;
    let dir = b.servers.root(server).join(dir);
    std::fs::create_dir_all(&dir)?;
    let version = s(&spec["version"]);
    let (url, name) = if provider == "modrinth" {
        let r = crate::http::CLIENT.get(format!("https://api.modrinth.com/v2/project/{}/version", urlencoding::encode(&id))).send().await?;
        if !r.status().is_success() { bail!("Modrinth said {}", r.status().as_u16()); }
        let mut versions: Vec<Value> = r.json::<Value>().await?.as_array().cloned().unwrap_or_default();
        if versions.is_empty() { bail!("it has no files"); }
        let want = (kind == "mods").then(|| s(&spec["loader"]).trim_end_matches("-latest").to_string());
        let fits: Vec<Value> = versions.iter().filter(|v| v["game_versions"].as_array().map(|g| g.iter().any(|x| *x == json!(version))).unwrap_or(false)
            && want.as_ref().map(|l| v["loaders"].as_array().map(|ls| ls.iter().any(|x| x == l.as_str())).unwrap_or(false)).unwrap_or(true)).cloned().collect();
        if !fits.is_empty() { versions = fits; }
        versions.sort_by(|a, b| s(&b["date_published"]).cmp(&s(&a["date_published"])));
        let files = versions[0]["files"].as_array().cloned().unwrap_or_default();
        let f = files.iter().find(|x| x["primary"] == true).or(files.first()).ok_or_else(|| anyhow!("that version has no file"))?;
        (s(&f["url"]), s(&f["filename"]))
    } else {
        let r = crate::http::CLIENT.get(format!("{}/mods?modId={}", crate::content::WORKER_URL, urlencoding::encode(&id))).header("accept", "application/json").send().await?;
        if !r.status().is_success() { bail!("CurseForge said {}", r.status().as_u16()); }
        let d: Value = r.json().await?;
        let all = d["data"]["latestFiles"].as_array().cloned().unwrap_or_default();
        let mut fit: Vec<Value> = all.iter().filter(|f| version.is_empty() || f["gameVersions"].as_array().map(|g| g.iter().any(|x| *x == json!(version))).unwrap_or(false)).cloned().collect();
        fit.sort_by(|a, b| s(&b["fileDate"]).cmp(&s(&a["fileDate"])));
        let latest = fit.into_iter().next().or(all.first().cloned()).filter(|f| f["downloadUrl"].is_string()).ok_or_else(|| anyhow!("no downloadable file"))?;
        (s(&latest["downloadUrl"]), s(&latest["fileName"]))
    };
    let base = std::path::Path::new(&name).file_name().map(|f| f.to_string_lossy().into_owned()).filter(|f| !f.is_empty()).unwrap_or(format!("{id}.jar"));
    crate::http::download(&crate::http::Fetch { url, dest: dir.join(&base), sha1: None, size: None }).await?;
    Ok(base)
}

/// The later stages follow the server's console: one hook for every run.
fn hook(b: &Arc<Backend>) {
    let weak: Weak<Backend> = Arc::downgrade(b);
    b.events.hooked.get_or_init(|| {
        b.servers.on_line(Arc::new(move |name: &str, line: Option<&str>| {
            let (Some(b), Some(line)) = (weak.upgrade(), line) else { return };
            let done = regex::Regex::new(r"\bDone \([\d.]+s\)!").unwrap().is_match(line);
            let joined = regex::Regex::new(r"([A-Za-z0-9_]{3,16}) joined the game").unwrap().captures(line).map(|c| c[1].to_string());
            if !done && joined.is_none() { return; }
            let mut todo: Vec<(String, Vec<String>, bool)> = vec![];
            {
                let mut runs = b.events.runs.lock();
                for (id, run) in runs.iter_mut().filter(|(_, r)| r.server.as_deref() == Some(name)) {
                    if done && !run.fully_started {
                        run.fully_started = true;
                        run.phase = "onfullystarted".into();
                        todo.push((id.clone(), ev::commands_for(&run.def, "onfullystarted", &run.vars), run.share));
                    }
                    if let Some(p) = &joined {
                        let mut v = run.vars.clone();
                        v.insert("player".into(), json!(p));
                        todo.push((id.clone(), ev::commands_for(&run.def, "onplayerjoin", &v), false));
                    }
                }
            }
            let name = name.to_string();
            let fully = done;
            tokio::spawn(async move {
                for (id, cmds, share) in todo {
                    if fully { say(&b, &id, "It has finished starting.", None); }
                    if share {
                        say(&b, &id, "Sharing it over the internet\u{2026}", None);
                        let r = b.invoke("relay:open", vec![json!({ "name": name })]).await.ok().flatten().unwrap_or(Value::Null);
                        if r["success"] == true { say(&b, &id, &format!("Anybody can join at {}", s(&r["address"])), None); }
                        else { say(&b, &id, &format!("It could not be shared: {}", r["error"].as_str().unwrap_or("no reason given")), Some("error")); }
                    }
                    send_commands(&b, &id, &name, cmds).await;
                }
            });
        }));
    });
}

async fn create(b: &Arc<Backend>, run_id: &str) -> Result<Value> {
    let spec = {
        let runs = b.events.runs.lock();
        let run = runs.get(run_id).ok_or_else(|| anyhow!("That run is over."))?;
        ev::server_spec(&run.def, &run.vars)
    };
    let spec = spec.ok_or_else(|| anyhow!("This file does not say what server to make."))?;
    let version = s(&spec["version"]);
    if version.is_empty() { bail!("This file does not say which Minecraft version."); }
    let base = crate::paths::safe_folder_name(&s(&spec["name"]));
    let taken: Vec<String> = b.servers.list().as_array().into_iter().flatten().map(|x| s(&x["name"])).collect();
    let (mut name, mut n) = (base.clone(), 1);
    while taken.contains(&name) || b.servers.root(&name).exists() { name = format!("{base}-{n}"); n += 1; }
    let loader = s(&spec["loader"]);
    say(b, run_id, &format!("Making \"{name}\" -- {loader} {version}"), None);
    let java = super::servers::java_for(b, &version).await;
    let kind = loader.trim_end_matches("-latest").to_string();
    b.servers.make(&json!({ "name": name, "version": version, "type": kind, "launchArgs": "" }), &java, &|_| {}).await?;
    b.emit.emit("servers-changed", Value::Null);
    if let Some(r) = b.events.runs.lock().get_mut(run_id) { r.server = Some(name.clone()); }
    for (k, items) in spec["content"].as_object().into_iter().flatten() {
        for r in items.as_array().into_iter().flatten().filter_map(|x| x.as_str()) {
            match install(b, &name, k, r, &spec).await {
                Ok(f) => say(b, run_id, &format!("Added {f}"), None),
                Err(e) => say(b, run_id, &format!("Could not add {r}: {e}"), Some("error")),
            }
        }
    }
    if spec["autoEula"] == true {
        match std::fs::write(b.servers.root(&name).join("eula.txt"), "eula=true\n") {
            Ok(()) => say(b, run_id, "Accepted the EULA, as the file asked.", None),
            Err(e) => say(b, run_id, &format!("Could not write eula.txt: {e}"), Some("error")),
        }
    }
    let st = {
        let mut runs = b.events.runs.lock();
        let run = runs.get_mut(run_id).ok_or_else(|| anyhow!("That run is over."))?;
        run.phase = "onstarted".into();
        run.share = spec["autoShare"] == true;
        step(run)
    };
    if spec["autoStart"] != true { return Ok(merge(json!({ "created": name, "started": false }), st)); }
    say(b, run_id, "Starting it\u{2026}", None);
    hook(b);
    let ram = super::servers::ram(b);
    b.servers.start(&name, &java, ram, false).map_err(|e| anyhow!("It was made, but would not start: {e}"))?;
    b.emit.emit("servers-changed", Value::Null);
    Ok(merge(json!({ "created": name, "started": true }), st))
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "eventserver:schema" => json!({ "success": true, "phases": ev::phases(), "questionTypes": ev::question_types(), "loaders": ev::loaders(), "contentKinds": ev::content_kinds(), "providers": ev::PROVIDERS }),
        "eventserver:list" => json!({ "success": true, "items": load(b) }),
        "eventserver:validate" => { let (ok, problems, value) = ev::parse(&o["text"]); json!({ "success": ok, "problems": problems, "value": value }) }
        "eventserver:save" => {
            let (ok, problems, value) = ev::parse(&o["text"]);
            if !ok { return Ok(Some(json!({ "success": false, "problems": problems }))); }
            let mut list = load(b);
            let id = o["id"].as_str().filter(|x| !x.is_empty()).map(String::from).unwrap_or_else(|| format!("ev-{}", base36(crate::profiles::now_ms() as u64)));
            let text = match &o["text"] { Value::String(t) => t.clone(), v => serde_json::to_string_pretty(v)? };
            let entry = json!({ "id": id, "name": value["name"], "description": value["description"], "text": text, "at": crate::profiles::now_ms() });
            match list.iter().position(|x| x["id"] == json!(id)) { Some(i) => list[i] = entry, None => list.push(entry) }
            save(b, &list);
            json!({ "success": true, "id": id, "items": list })
        }
        "eventserver:delete" => {
            let list: Vec<Value> = load(b).into_iter().filter(|x| x["id"] != o["id"]).collect();
            save(b, &list);
            json!({ "success": true, "items": list })
        }
        "eventserver:begin" => {
            let src = if o["text"].is_null() { load(b).into_iter().find(|x| x["id"] == o["id"]).map(|x| x["text"].clone()) } else { Some(o["text"].clone()) };
            let Some(src) = src.filter(|v| !v.is_null()) else { return Ok(Some(json!({ "success": false, "error": "There is no such event server." }))) };
            let (ok, problems, def) = ev::parse(&src);
            if !ok { return Ok(Some(json!({ "success": false, "error": "That file has problems.", "problems": problems }))); }
            let id = format!("run-{}", base36(crate::profiles::now_ms() as u64));
            let run = Run { def: def.clone(), vars: Default::default(), phase: "oncreated".into(), server: None, share: false, fully_started: false };
            let st = step(&run);
            b.events.runs.lock().insert(id.clone(), run);
            merge(json!({ "success": true, "run": id, "name": def["name"] }), st)
        }
        "eventserver:answer" => {
            let mut runs = b.events.runs.lock();
            let Some(run) = runs.get_mut(&s(&o["run"])) else { return Ok(Some(json!({ "success": false, "error": "That run is over." }))) };
            if let Some(q) = ev::next_question(&run.def, &run.phase, &run.vars) {
                let v = match &o["value"] { Value::Null => String::new(), Value::String(x) => x.clone(), x => x.to_string() };
                run.vars.insert(s(&q["var"]), json!(v));
            }
            merge(json!({ "success": true }), step(run))
        }
        "eventserver:go" => {
            let id = s(&o["run"]);
            let (phase, server, cmds) = {
                let runs = b.events.runs.lock();
                let Some(run) = runs.get(&id) else { return Ok(Some(json!({ "success": false, "error": "That run is over." }))) };
                (run.phase.clone(), run.server.clone(), ev::commands_for(&run.def, "onstarted", &run.vars))
            };
            match phase.as_str() {
                "oncreated" => match create(b, &id).await { Ok(v) => merge(json!({ "success": true }), v), Err(e) => json!({ "success": false, "error": e.to_string() }) },
                "onstarted" => {
                    if let Some(sv) = server { send_commands(b, &id, &sv, cmds).await; }
                    json!({ "success": true, "waiting": "onfullystarted" })
                }
                _ => json!({ "success": true, "finished": true }),
            }
        }
        "eventserver:stop" => { b.events.runs.lock().remove(&s(&o["run"])); json!({ "success": true }) }
        _ => return Ok(None),
    }))
}
