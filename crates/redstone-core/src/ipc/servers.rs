//! Servers: making, editing, starting, stopping, the console, the EULA, the
//! list, players and the first-start setup.
//!
//! Not here yet: a server's merged resource pack (server-rp, hosted for the
//! players), sharing over the relay, UPnP, event servers and making a server
//! from an instance.

use super::{arg, s, Backend};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

/// The Java a Minecraft version needs, downloaded if need be.
pub async fn java_for(b: &Backend, version: &str) -> PathBuf {
    if b.servers.has_runner() { return crate::servers::phone_java(crate::servers::java_major(version).await); }
    let r: Result<PathBuf> = async {
        let m: Value = crate::http::get_json("https://piston-meta.mojang.com/mc/game/version_manifest_v2.json").await?;
        let url = m["versions"].as_array().into_iter().flatten().find(|v| v["id"] == version).and_then(|v| v["url"].as_str()).ok_or_else(|| anyhow!("no such version"))?.to_string();
        let vj: Value = crate::http::get_json(&url).await?;
        let custom = b.settings()["customJavaPath"].as_str().filter(|c| !c.is_empty()).map(String::from);
        crate::java::for_version(&b.paths.runtimes(), &vj, custom.as_deref(), None).await
    }.await;
    r.unwrap_or_else(|e| { eprintln!("[Server] Java resolve failed, using system java: {e}"); PathBuf::from("java") })
}

fn remember_running(b: &Backend) { let _ = b.store.set("runningServers", b.servers.running_state()); }

pub fn ram(b: &Backend) -> (u64, u64) {
    let st = b.settings();
    let n = |k: &str, d: u64| st[k].as_u64().or_else(|| st[k].as_str().and_then(|x| x.chars().filter(|c| c.is_ascii_digit()).collect::<String>().parse().ok())).filter(|x| *x > 0).unwrap_or(d);
    (n("ramServersMin", 1024), n("ramServersMax", 4096))
}

/// Set once: console lines go to the pages, game rules picked when the
/// server was made are sent once it says it is done, and a server that was
/// left running is picked up again.
pub fn startup(b: &Arc<Backend>) {
    let me = b.clone();
    b.servers.on_line(Arc::new(move |name, line| {
        let Some(line) = line else { remember_running(&me); return };
        if line.contains("]: Done (") {
            let (m, n) = (me.clone(), name.to_string());
            tokio::spawn(async move { apply_pending_gamerules(&m, &n).await });
        }
        me.emit.emit("server-log", json!({ "name": name, "line": line }));
    }));
    let saved = b.store.get("runningServers").and_then(|v| v.as_array().cloned()).unwrap_or_default();
    if !saved.is_empty() {
        let _ = b.servers.list();
        let kept: Vec<String> = saved.iter().filter(|e| b.servers.adopt(e)).filter_map(|e| e["name"].as_str().map(String::from)).collect();
        if !kept.is_empty() { eprintln!("[Server] Picked up still-running: {}", kept.join(", ")); }
        remember_running(b);
        b.emit.emit("servers-changed", Value::Null);
    }
}

async fn apply_pending_gamerules(b: &Backend, name: &str) {
    let f = b.servers.root(name).join("serverinfo.json");
    let Some(mut info) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) else { return };
    let Some(rules) = info.get("pendingGamerules").and_then(|r| r.as_object()).cloned().filter(|r| !r.is_empty()) else { return };
    info.as_object_mut().unwrap().remove("pendingGamerules");
    let _ = std::fs::write(&f, serde_json::to_string_pretty(&info).unwrap_or_default());
    for (k, v) in rules { let _ = b.servers.command(name, &format!("gamerule {k} {}", s(&v))).await; }
}

const SETUP_PROPS: [(&str, &str); 17] = [("levelType", "level-type"), ("seed", "level-seed"), ("generatorSettings", "generator-settings"), ("structures", "generate-structures"),
    ("hardcore", "hardcore"), ("difficulty", "difficulty"), ("gamemode", "gamemode"), ("maxPlayers", "max-players"), ("viewDistance", "view-distance"),
    ("spawnProtection", "spawn-protection"), ("pvp", "pvp"), ("allowNether", "allow-nether"), ("allowFlight", "allow-flight"), ("motd", "motd"),
    ("whitelist", "white-list"), ("enforceWhitelist", "enforce-whitelist"), ("onlineMode", "online-mode")];

/// Sets server.properties values, one line each.
pub fn set_props(root: &std::path::Path, values: &[(String, String)]) -> Result<()> {
    let f = root.join("server.properties");
    let mut text = std::fs::read_to_string(&f).unwrap_or_default();
    for (k, v) in values {
        let v = regex::Regex::new(r"[\r\n]+").unwrap().replace_all(v, " ").into_owned();
        let line = format!("{k}={v}");
        let re = regex::Regex::new(&format!(r"(?m)^{}=.*$", regex::escape(k))).unwrap();
        if re.is_match(&text) { text = re.replace(&text, regex::NoExpand(&line)).into_owned(); }
        else { if !text.is_empty() && !text.ends_with('\n') { text.push('\n'); } text.push_str(&line); text.push('\n'); }
    }
    std::fs::write(f, text)?;
    Ok(())
}

fn dashed(u: &str) -> String { format!("{}-{}-{}-{}-{}", &u[..8], &u[8..12], &u[12..16], &u[16..20], &u[20..]) }

/// A name's uuid: Mojang's on a server that checks accounts, the offline one otherwise.
async fn uuid_for_name(b: &Backend, name: &str, online: bool) -> Option<(String, String)> {
    let n = name.trim();
    if n.is_empty() || n.len() > 16 || !n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') { return None; }
    if !online { return Some((n.into(), dashed(&crate::accounts::offline_uuid(n)))); }
    let (u, real) = b.heads.uuid_for_name(n).await?;
    let u = u.replace('-', "");
    (u.len() == 32).then(|| (real, dashed(&u)))
}

fn valid_name(n: &str) -> bool { !n.is_empty() && n.len() <= 16 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') }

/// Whitelist or operators: as commands while it runs, in the files otherwise.
async fn set_players(b: &Backend, server: &str, list: &str, add: &[String], remove: &[String]) -> Value {
    let root = b.servers.root(server);
    let file = root.join(if list == "ops" { "ops.json" } else { "whitelist.json" });
    let online = !regex::Regex::new(r"(?m)^online-mode=false$").unwrap().is_match(&b.servers.properties(server));
    let (mut failed, mut done): (Vec<String>, Vec<String>) = (vec![], vec![]);
    if b.servers.runtime(server)["running"] == true {
        for n in add {
            if !valid_name(n) { failed.push(n.clone()); continue; }
            match b.servers.command(server, &if list == "ops" { format!("op {n}") } else { format!("whitelist add {n}") }).await { Ok(_) => done.push(n.clone()), Err(_) => failed.push(n.clone()) }
        }
        for n in remove {
            if !valid_name(n) { continue; }
            match b.servers.command(server, &if list == "ops" { format!("deop {n}") } else { format!("whitelist remove {n}") }).await { Ok(_) => done.push(n.clone()), Err(_) => failed.push(n.clone()) }
        }
        return json!({ "success": failed.is_empty(), "done": done, "failed": failed, "live": true });
    }
    let mut cur: Vec<Value> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    cur.retain(|e| !remove.iter().any(|r| r.to_lowercase() == s(&e["name"]).to_lowercase()));
    for n in add {
        if cur.iter().any(|e| s(&e["name"]).to_lowercase() == n.to_lowercase()) { done.push(n.clone()); continue; }
        let Some((name, uuid)) = uuid_for_name(b, n, online).await else { failed.push(n.clone()); continue };
        cur.push(if list == "ops" { json!({ "uuid": uuid, "name": name, "level": 4, "bypassesPlayerLimit": false }) } else { json!({ "uuid": uuid, "name": name }) });
        done.push(name);
    }
    let _ = std::fs::write(&file, serde_json::to_string_pretty(&cur).unwrap_or_default());
    json!({ "success": failed.is_empty(), "done": done, "failed": failed, "live": false })
}

fn strings(v: &Value) -> Vec<String> { v.as_array().map(|a| a.iter().map(s).collect()).unwrap_or_default() }

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let id = s(&o);
    Ok(Some(match ch {
        "server:pickJar" => match b.ui.pick("Choose the server jar to run", &crate::ui::filters(&[("Server jars", &["jar"]), ("All files", &["*"])]), false, false).into_iter().next() {
            Some(f) => {
                b.picked.lock().insert(f.clone());
                json!({ "success": true, "file": f, "name": f.file_name().map(|n| n.to_string_lossy().into_owned()), "size": std::fs::metadata(&f).map(|m| m.len()).unwrap_or(0) })
            }
            None => json!({ "canceled": true }),
        },
        "make-server" => {
            // A jar of your own only from this session's own dialog.
            if let Some(j) = o["jarPath"].as_str() { if !b.picked.lock().contains(&PathBuf::from(j)) { return Ok(Some(json!({ "success": false, "error": "Choose the jar with the button" }))); } }
            let java = java_for(b, o["version"].as_str().unwrap_or("")).await;
            let (em, name) = (b.emit.clone(), o["name"].clone());
            match b.servers.make(&o, &java, &move |label| em.emit("make-server:step", json!({ "name": name, "label": label }))).await {
                Ok(v) => { b.emit.emit("servers-changed", Value::Null); v }
                Err(e) => return Err(e),
            }
        }
        "edit-server" => {
            let name = s(&o["name"]);
            if let Some(j) = o["jarPath"].as_str() { if !b.picked.lock().contains(&PathBuf::from(j)) { return Ok(Some(json!({ "success": false, "error": "Choose the jar with the button" }))); } }
            let java = match o["version"].as_str() { Some(v) if !v.is_empty() => java_for(b, v).await, _ => PathBuf::from("java") };
            match b.servers.edit(&name, &o, &java).await {
                Ok(v) => { b.emit.emit("servers-changed", Value::Null); v }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "start-server" => {
            super::app::run_plugins(b, "launch", Some(("server", &id))).await;
            let version = b.servers.info(&id).and_then(|i| i["version"].as_str().map(String::from)).unwrap_or_default();
            let java = java_for(b, &version).await;
            // The server's resource packs merged and hosted first, so
            // server.properties names the current list.
            if let Err(e) = super::relay::ensure_server_pack(b, &id, None).await { eprintln!("[Server] pack setup failed: {e}"); }
            let detach = b.settings()["serversOutliveLauncher"] == true;
            b.servers.start(&id, &java, ram(b), detach)?;
            remember_running(b);
            b.emit.emit("servers-changed", Value::Null);
            Value::Null
        }
        "stop-server" => { b.servers.stop(&id).await?; remember_running(b); Value::Null }
        "restart-server" => {
            let version = b.servers.info(&id).and_then(|i| i["version"].as_str().map(String::from)).unwrap_or_default();
            let java = java_for(b, &version).await;
            if b.servers.runtime(&id)["running"] == true { let _ = b.servers.stop(&id).await; }
            let (me, detach, ram) = (b.clone(), b.settings()["serversOutliveLauncher"] == true, ram(b));
            tokio::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(5)).await;
                if let Err(e) = me.servers.start(&id, &java, ram, detach) { eprintln!("[Server] restart: {e}"); }
                remember_running(&me);
            });
            Value::Null
        }
        "server-eula:get" => json!({ "accepted": std::fs::read_to_string(b.servers.root(&id).join("eula.txt")).map(|t| regex::Regex::new(r"(?i)eula\s*=\s*true").unwrap().is_match(&t)).unwrap_or(false) }),
        "server-eula:accept" => {
            let dir = b.servers.root(&id);
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(dir.join("eula.txt"), "eula=true\n")) {
                Ok(()) => json!({ "success": true }), Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "list-servers" => b.servers.list(),
        "server-console" => b.servers.console(&id),
        "send-server-command" => b.servers.command(&id, &s(&arg(a, 1))).await?,
        "delete-server" => { let r = b.servers.delete(&id); remember_running(b); b.emit.emit("servers-changed", Value::Null); r }
        "get-server-info" => b.servers.info_full(&id),
        "server:setPlayers" => {
            let name = s(&o["name"]);
            if name.is_empty() || b.servers.info(&name).is_none() { return Ok(Some(json!({ "success": false, "error": "No such server" }))); }
            let list = s(&o["list"]);
            if list != "ops" && list != "whitelist" { return Ok(Some(json!({ "success": false, "error": "Which list?" }))); }
            set_players(b, &name, &list, &strings(&o["add"]), &strings(&o["remove"])).await
        }
        "server:setWhitelistOn" => {
            let name = s(&o["name"]);
            let on = o["on"] == true;
            set_props(&b.servers.root(&name), &[("white-list".into(), on.to_string()), ("enforce-whitelist".into(), on.to_string())])?;
            if b.servers.runtime(&name)["running"] == true { let _ = b.servers.command(&name, &format!("whitelist {}", if on { "on" } else { "off" })).await; }
            json!({ "success": true })
        }
        "server:applySetup" => {
            let name = s(&o["name"]);
            let root = b.servers.root(&name);
            if name.is_empty() || b.servers.info(&name).is_none() { return Ok(Some(json!({ "success": false, "error": "No such server" }))); }
            let st = &o["setup"];
            let mut props: Vec<(String, String)> = SETUP_PROPS.iter().filter(|(k, _)| !st[*k].is_null() && st[*k] != "").map(|(k, key)| (key.to_string(), s(&st[*k]))).collect();
            if !st["whitelist"].is_null() { props.push(("enforce-whitelist".into(), (st["whitelist"] == true).to_string())); }
            set_props(&root, &props)?;
            let mut players = serde_json::Map::new();
            for (list, key) in [("ops", "ops"), ("whitelist", "whitelisted")] {
                let add = strings(&st[key]);
                if !add.is_empty() { players.insert(list.into(), set_players(b, &name, list, &add, &[]).await); }
            }
            if let Some(rules) = st["gamerules"].as_object().filter(|r| !r.is_empty()) {
                let ok = regex::Regex::new(r"^[A-Za-z_:.]+$").unwrap();
                let keep: serde_json::Map<String, Value> = rules.iter().filter(|(k, v)| ok.is_match(k) && (v.is_boolean() || v.as_f64().is_some() || v.as_str().and_then(|x| x.parse::<f64>().ok()).is_some())).map(|(k, v)| (k.clone(), v.clone())).collect();
                let f = root.join("serverinfo.json");
                if let Some(mut info) = std::fs::read_to_string(&f).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()) {
                    info["pendingGamerules"] = Value::Object(keep);
                    std::fs::write(&f, serde_json::to_string_pretty(&info)?)?;
                }
            }
            json!({ "success": true, "players": players })
        }
        _ => return Ok(None),
    }))
}
