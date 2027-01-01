//! The app's own channels: updates, launcher plugins, Discord presence, and
//! the few the pages send that need no answer.

use super::{arg, s, Backend};
use crate::updates;
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

fn disabled(b: &Backend) -> Vec<String> {
    b.store.get("pluginsDisabled").and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Reads the plugins again and (re)starts their scripts. A script's updaters
/// register a moment after it starts, so the pages are told twice.
pub fn reload_plugins(b: &Backend) -> Value {
    b.ui.plugin_stop_all();
    // A phone runs them in workers of the launcher's page (WORKER_SHIM_JS).
    if b.mobile { b.plugins.drop_tokens(); b.emit.emit("plugin-host:stopAll", Value::Null); }
    b.plugins.scripts.store(b.mobile || b.ui.plugin_scripts(), std::sync::atomic::Ordering::SeqCst);
    b.plugins.load(&disabled(b));
    for (id, _) in b.plugins.scripts_to_run() {
        if b.mobile {
            let token = b.plugins.new_token(&id);
            b.emit.emit("plugin-host:start", json!({ "token": token }));
            continue;
        }
        if !b.ui.plugin_start(&id) { b.plugins.failed(&id, "the script could not be started"); }
    }
    b.emit.emit("plugins-changed", Value::Null);
    let em = b.emit.clone();
    tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_millis(1500)).await; em.emit("plugins-changed", Value::Null); });
    b.plugins.list()
}

// ── Plugin scripts ───────────────────────────────────────────────────────────
const MAX_FETCH: usize = 1024 * 1024;

/// What a plugin's sandboxed page asks of the launcher: to register an
/// updater, to say its script failed, to answer a check, or to fetch a page
/// from one of its own hosts. Answers (status, JSON body).
pub async fn plugin_message(b: &Backend, id: &str, what: &str, body: &[u8]) -> (u16, Value) {
    let text = String::from_utf8_lossy(body).into_owned();
    match what {
        "register" => {
            let raw: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
            if let Err(e) = b.plugins.register(id, &raw) { eprintln!("[plugin {id}] {e}"); }
            (200, json!({ "ok": true }))
        }
        "failed" => { eprintln!("[plugin {id}] {text}"); b.plugins.failed(id, &text); (200, json!({ "ok": true })) }
        "result" => { b.plugins.answer(id, &serde_json::from_str(&text).unwrap_or(Value::Null)); (200, json!({ "ok": true })) }
        "fetch" => (200, match plugin_fetch(b, id, text.trim()).await { Ok(v) => v, Err(e) => json!({ "error": e.to_string() }) }),
        _ => (404, json!({ "error": "no such thing" })),
    }
}

async fn plugin_fetch(b: &Backend, id: &str, url: &str) -> Result<Value> {
    let u = url::Url::parse(url).map_err(|_| anyhow::anyhow!("not a URL"))?;
    if u.scheme() != "https" { anyhow::bail!("only https:// addresses"); }
    let host = u.host_str().unwrap_or("").to_lowercase();
    if !b.plugins.hosts_of(id).contains(&host) { anyhow::bail!("{host} is not in this plugin's permissions.hosts"); }
    let client = reqwest::Client::builder().redirect(reqwest::redirect::Policy::none()).timeout(std::time::Duration::from_secs(15)).user_agent("RedstoneLauncher-Plugin").build()?;
    let mut res = client.get(u).send().await?;
    if res.status().is_redirection() { anyhow::bail!("the answer was a redirect, which plugins are not given"); }
    let status = res.status().as_u16();
    let mut buf: Vec<u8> = vec![];
    while let Some(chunk) = res.chunk().await? {
        buf.extend_from_slice(&chunk);
        if buf.len() > MAX_FETCH { anyhow::bail!("the answer is larger than 1 MB"); }
    }
    Ok(json!({ "status": status, "ok": (200..300).contains(&status), "text": String::from_utf8_lossy(&buf) }))
}

/// Everything a plugin can change: instances and servers, as it sees them.
async fn plugin_targets(b: &Backend) -> Vec<Value> {
    let running: Vec<String> = b.running.list.lock().iter().map(|x| x.0.clone()).collect();
    let mut out = vec![];
    for p in crate::profiles::load(&b.paths) {
        let id = crate::profiles::id_of(&p);
        out.push(json!({ "kind": "instance", "id": id, "name": p["name"], "version": p["version"], "loader": p["loader"].as_str().filter(|l| !l.is_empty()).unwrap_or("vanilla"),
            "loaderVersion": s(&p["loaderVersion"]), "pluginSettings": if p["pluginSettings"].is_object() { p["pluginSettings"].clone() } else { json!({}) }, "running": running.contains(&id) }));
    }
    for row in b.servers.list().as_array().cloned().unwrap_or_default() {
        let mut sv = b.servers.info(&s(&row["name"])).unwrap_or_else(|| row.clone());
        sv["status"] = row["status"].clone();
        out.push(json!({ "kind": "server", "id": sv["name"], "name": sv["name"], "version": sv["version"], "loader": if crate::model_assets::truthy(&sv["type"]) { s(&sv["type"]).to_lowercase() } else { "vanilla".into() },
            "loaderVersion": s(&sv["loaderVersion"]), "pluginSettings": if sv["pluginSettings"].is_object() { sv["pluginSettings"].clone() } else { json!({}) },
            "running": sv["status"] == "running" || crate::model_assets::truthy(&sv["process"]) }));
    }
    out
}

async fn plugin_apply(b: &Arc<Backend>, kind: &str, id: &str, changes: &serde_json::Map<String, Value>, who: &str) -> Result<()> {
    if kind == "server" {
        let java = match changes.get("version").and_then(|v| v.as_str()) { Some(v) => super::servers::java_for(b, v).await, None => std::path::PathBuf::from("java") };
        b.servers.edit(id, &json!({ "version": changes.get("version"), "type": changes.get("loader"), "loaderVersion": changes.get("loaderVersion") }), &java).await?;
        b.emit.emit("servers-changed", Value::Null);
        return Ok(());
    }
    if changes.contains_key("loader") || changes.contains_key("loaderVersion") {
        let mut list = crate::profiles::load(&b.paths);
        let p = list.iter_mut().find(|x| crate::profiles::id_of(x) == id).ok_or_else(|| anyhow::anyhow!("Instance not found"))?;
        if let Some(l) = changes.get("loader") { p["loader"] = l.clone(); }
        if let Some(lv) = changes.get("loaderVersion") { p["loaderVersion"] = lv.clone(); } else if changes.contains_key("loader") { p["loaderVersion"] = json!(""); }
        crate::profiles::save(&b.paths, &list)?;
    }
    if let Some(v) = changes.get("version").and_then(|v| v.as_str()) {
        let r = super::instance::change_version(b, id, v, true).await;
        if r["success"] == false { anyhow::bail!(s(&r["error"])); }
    }
    b.profiles_updated();
    eprintln!("[plugins] {who} changed instance {id}: {}", Value::Object(changes.clone()));
    Ok(())
}

fn runs(b: &Backend) -> serde_json::Map<String, Value> { b.store.get("pluginRuns").and_then(|v| v.as_object().cloned()).unwrap_or_default() }
fn set_run(b: &Backend, key: &str, t: i64) { let mut r = runs(b); r.insert(key.into(), json!(t)); let _ = b.store.set("pluginRuns", Value::Object(r)); }

/// One updater on one target: ask its script, check the answer, carry it out.
async fn run_one(b: &Arc<Backend>, t: &Value, key: &str, cfg: &Value, why: &str) -> Result<Value> {
    let (pid, uid) = key.split_once('/').unwrap_or((key, ""));
    let Some((u, enabled)) = b.plugins.updater(pid, uid) else { anyhow::bail!("the plugin is not installed or is turned off") };
    if !enabled { anyhow::bail!("the plugin is not installed or is turned off"); }
    if u.is_null() { anyhow::bail!("the plugin has no such updater"); }
    let kind = s(&t["kind"]);
    if !u["targets"].as_array().map(|a| a.iter().any(|x| *x == kind)).unwrap_or(false) { anyhow::bail!("it is not for {kind}s"); }
    let m = crate::version_icons::manifest_index().await;
    let ids: Vec<String> = m.by.iter().map(|x| x.id.clone()).collect();
    let mut options = serde_json::Map::new();
    for o in u["options"].as_array().into_iter().flatten() {
        let oid = s(&o["id"]);
        let v = cfg["options"].get(&oid).filter(|v| !v.is_null()).cloned().unwrap_or_else(|| o["default"].clone());
        options.insert(oid, v);
    }
    let ctx = json!({
        "target": { "kind": kind, "name": t["name"], "version": t["version"], "loader": t["loader"], "loaderVersion": s(&t["loaderVersion"]) },
        "options": options, "reason": why,
        "minecraft": { "latest": m.latest, "versions": ids.iter().take(1500).collect::<Vec<_>>() },
    });
    let (n, rx) = b.plugins.expect(pid);
    let ask = json!({ "id": n, "updater": uid, "ctx": ctx });
    let sent = if b.mobile {
        match b.plugins.token_of(pid) { Some(token) => { b.emit.emit("plugin-host:check", json!({ "token": token, "check": ask })); true } None => false }
    } else { b.ui.plugin_eval(pid, &format!("window.__rlCheck({ask})")) };
    if !sent { b.plugins.forget(n); anyhow::bail!("the plugin is not running"); }
    let raw = match tokio::time::timeout(std::time::Duration::from_secs(30), rx).await {
        Ok(Ok(Ok(v))) => v,
        Ok(Ok(Err(e))) => anyhow::bail!(e),
        Ok(Err(_)) => anyhow::bail!("the plugin is not running"),
        Err(_) => { b.plugins.forget(n); anyhow::bail!("the check took longer than 30 seconds") }
    };
    let decision = crate::plugins::validate_decision(&raw, &kind, &ids.iter().cloned().collect())?;
    set_run(b, &format!("{kind}:{}:{key}", s(&t["id"])), crate::profiles::now_ms());
    let Some(d) = decision else { return Ok(json!({ "changed": false })) };
    let mut changes = serde_json::Map::new();
    if let Some(v) = d.get("version") { if *v != t["version"] { changes.insert("version".into(), v.clone()); } }
    if let Some(l) = d.get("loader") { if *l != t["loader"] { changes.insert("loader".into(), l.clone()); } }
    if let Some(lv) = d.get("loaderVersion") { if s(lv) != s(&t["loaderVersion"]) { changes.insert("loaderVersion".into(), lv.clone()); } }
    if changes.is_empty() { return Ok(json!({ "changed": false })); }
    plugin_apply(b, &kind, &s(&t["id"]), &changes, &format!("{}: {}", b.plugins.name_of(pid), s(&u["name"]))).await?;
    Ok(json!({ "changed": true, "changes": changes }))
}

/// Every enabled updater on every target that is due for this event.
pub async fn run_plugins(b: &Arc<Backend>, event: &str, only: Option<(&str, &str)>) {
    if !b.plugins.scripts.load(std::sync::atomic::Ordering::SeqCst) { return; }
    let now = crate::profiles::now_ms();
    let r = runs(b);
    for t in plugin_targets(b).await {
        if let Some((k, id)) = only { if t["kind"] != k || s(&t["id"]) != id { continue; } }
        for (key, cfg) in t["pluginSettings"].as_object().cloned().unwrap_or_default() {
            if cfg["enabled"] != true { continue; }
            let rk = format!("{}:{}:{key}", s(&t["kind"]), s(&t["id"]));
            if !crate::plugins::is_due(&cfg, r.get(&rk).and_then(|v| v.as_i64()), now, event) { continue; }
            if t["running"] == true && event != "launch" { continue; }
            match run_one(b, &t, &key, &cfg, event).await {
                Ok(out) => if out["changed"] == true { eprintln!("[plugins] {} {}: {} ({key})", s(&t["kind"]), s(&t["name"]), out["changes"]); },
                Err(e) => { eprintln!("[plugins] {} {}, {key}: {e}", s(&t["kind"]), s(&t["name"])); set_run(b, &rk, now); }
            }
        }
    }
}

/// "Check now", from an instance's or a server's settings.
async fn check_now(b: &Arc<Backend>, o: &Value) -> Value {
    if !b.plugins.scripts.load(std::sync::atomic::Ordering::SeqCst) { return json!({ "success": false, "error": "This version of the launcher does not run plugin scripts." }); }
    let (kind, id, key) = (s(&o["kind"]), s(&o["id"]), s(&o["key"]));
    let Some(t) = plugin_targets(b).await.into_iter().find(|x| x["kind"] == kind && s(&x["id"]) == id) else { return json!({ "success": false, "error": "not found" }) };
    if t["running"] == true { return json!({ "success": false, "error": format!("Stop the {} first", if kind == "server" { "server" } else { "game" }) }); }
    let cfg = if o["cfg"].is_object() { o["cfg"].clone() } else { t["pluginSettings"][&key].clone() };
    match run_one(b, &t, &key, if cfg.is_object() { &cfg } else { &Value::Null }, "manual").await {
        Ok(mut out) => { out["success"] = json!(true); out }
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

/// The scripts started, and checked at start and every minute after.
pub fn start_plugins(b: &Arc<Backend>) {
    reload_plugins(b);
    let b = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(20)).await;
        run_plugins(&b, "startup", None).await;
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            run_plugins(&b, "tick", None).await;
        }
    });
}

fn install_plugin(b: &Backend, from: &std::path::Path) -> Value {
    match b.plugins.install(from) {
        Ok(id) => json!({ "success": true, "id": id, "list": reload_plugins(b) }),
        Err(e) => json!({ "success": false, "error": e.to_string() }),
    }
}

fn updates_dir(b: &Backend) -> std::path::PathBuf { b.paths.data.join("updates") }

/// Before the window opens: runs an update staged on an earlier run, if it is
/// still newer and still there. True when it was started and the app should quit.
pub fn apply_staged_update(b: &Backend) -> bool {
    let Some(p) = b.store.get("pendingUpdate").filter(|v| v.is_object()) else { return false };
    let file = std::path::PathBuf::from(s(&p["path"]));
    // Staged from the channel still chosen, and still newer than this build.
    let same_channel = p["channel"].as_str().unwrap_or(updates::THIS_CHANNEL) == updates::selected(&b.settings());
    let newer = same_channel && p["version"].as_str().map(|v| updates::is_newer(v, crate::VERSION)).unwrap_or(false);
    // Cleared first, so a failing installer cannot start on every launch.
    let _ = b.store.delete("pendingUpdate");
    if !newer || !file.is_file() {
        let _ = std::fs::remove_file(&file);
        return false;
    }
    match updates::install(&file) {
        Ok(()) => true,
        Err(e) => { eprintln!("Failed to apply staged update: {e}"); false }
    }
}

/// After the window is open: downloads the newest update to install on the
/// next launch, if updates are on.
pub async fn stage_update(b: Arc<Backend>) {
    if b.mobile || crate::paths::from_the_store() || b.settings()["autoUpdates"].as_bool() == Some(false) { return; }
    let r = updates::check(true, &updates::selected(&b.settings())).await;
    // Switching to another edition is asked for each time, never done quietly.
    if r["updateAvailable"] != true || r["switching"] == true { return; }
    let version = s(&r["version"]);
    if let Some(p) = b.store.get("pendingUpdate") {
        if p["version"] == version.as_str() && std::path::Path::new(&s(&p["path"])).is_file() { return; }
    }
    match updates::download(&s(&r["assetURL"]), &s(&r["assetName"]), &updates_dir(&b), |_| {}).await {
        Ok(path) => {
            let _ = b.store.set("pendingUpdate", json!({ "version": version, "path": path, "assetName": r["assetName"], "channel": r["channel"] }));
            eprintln!("Update {version} staged; it will install on next launch.");
        }
        Err(e) => eprintln!("Background update staging failed: {e}"),
    }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        // Updates. A phone gets its updates from wherever its APK came from.
        "check-for-updates" | "force-check-for-updates" if b.mobile => json!({ "updateAvailable": false }),
        // A Microsoft Store copy is updated by the Store, never by itself.
        "check-for-updates" | "force-check-for-updates" if crate::paths::from_the_store() =>
            json!({ "updateAvailable": false, "current": crate::VERSION, "latest": crate::VERSION, "managedBy": "Microsoft Store" }),
        "check-for-updates" => updates::check(false, &updates::selected(&b.settings())).await,
        "force-check-for-updates" => updates::check(true, &updates::selected(&b.settings())).await,
        // Settings > General > Update channel.
        "updates:channels" => {
            let list = updates::channels().await;
            let sel = updates::selected(&b.settings());
            let known = sel == "stable" || list.iter().any(|c| c["id"] == sel.as_str());
            let dev = if b.mobile { None } else { updates::dev_checkout() };
            json!({ "current": updates::THIS_CHANNEL, "selected": if known { sel } else { "stable".into() }, "channels": list,
                "managedBy": if b.mobile { json!("your app store") } else if crate::paths::from_the_store() { json!("Microsoft Store") } else { Value::Null },
                "dev": dev.map(|(_, br)| json!({ "branch": br })), "stableBranch": updates::stable()["branch"] })
        }
        // From a checkout: switch it to the channel's branch and run that.
        "updates:devSwitch" if !b.mobile => match updates::dev_switch(&s(&o["channel"])).await {
            Ok(branch) => {
                let _ = b.store.set("updateChannel", o["channel"].clone());
                let ui = b.ui.clone();
                tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_millis(300)).await; ui.quit(); });
                json!({ "success": true, "branch": branch })
            }
            Err(e) => e,
        },
        "updates:setChannel" if !b.mobile && !crate::paths::from_the_store() => {
            let list = updates::channels().await;
            let want = s(&o["channel"]);
            let id = if list.iter().any(|c| c["id"] == want.as_str()) { want } else { "stable".into() };
            b.store.set("updateChannel", json!(id))?;
            updates::forget();
            updates::check(true, &id).await
        }
        "get-pending-update" => b.store.get("pendingUpdate").unwrap_or(Value::Null),
        "apply-staged-update" => {
            let p = b.store.get("pendingUpdate").unwrap_or(Value::Null);
            let file = std::path::PathBuf::from(s(&p["path"]));
            if !file.is_file() { return Ok(Some(json!({ "success": false, "error": "No staged update available" }))); }
            b.store.delete("pendingUpdate")?;
            match updates::install(&file) {
                Ok(()) => { b.ui.quit(); json!({ "success": true }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "download-and-install" => {
            let (url, name, switching) = (s(&arg(a, 0)), s(&arg(a, 1)), arg(a, 2) == true);
            let em = b.emit.clone();
            let r = updates::download(&url, &name, &std::env::temp_dir(), move |p| em.emit("update-progress", p)).await
                .and_then(|f| if switching { updates::switch_edition(&f) } else { updates::install(&f) });
            match r {
                Ok(()) => { b.ui.quit(); json!({ "success": true }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }

        // Launcher plugins.
        "plugins:list" => b.plugins.list(),
        // A phone's plugin workers (shell.js): which are running, the code
        // one runs, and what one says, under the plugin its token names.
        // A Minecraft Wiki page, as the wiki renders it (its API): what the
        // launcher shows from the wiki, read live -- the argument pickers'
        // list and descriptions (game-settings.js). Kept a day; when the
        // wiki cannot be reached, the copy kept last.
        "wiki:page" => wiki_page(b, &s(&o["title"])).await,
        // Settings > Game: a Java program to run the game with, and whether it
        // runs (its `-version`).
        "game:pickJava" => {
            let ui = b.ui.clone();
            let picked = tokio::task::spawn_blocking(move || ui.pick("The Java to run Minecraft with", &[], false, false)).await.unwrap_or_default();
            match picked.into_iter().next() {
                None => json!({ "cancelled": true }),
                Some(p) => {
                    let out = tokio::process::Command::new(&p).arg("-version").output().await;
                    match out {
                        Ok(o) if o.status.success() => {
                            let said = String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("").to_string();
                            json!({ "path": p, "version": said })
                        }
                        _ => json!({ "error": format!("{} is not a Java that runs", p.display()) }),
                    }
                }
            }
        }
        // Amethyst's settings and buttons, on a phone (frontend/amethyst-settings.js).
        "amethyst:settings" => amethyst(b, "prefs", json!({})).await,
        "amethyst:set" => amethyst(b, "setPref", json!({ "key": o["key"], "type": o["type"], "value": o["value"] })).await,
        "amethyst:action" => {
            let name = s(&o["name"]);
            // A file first, for the two that need one: picked here, so it is
            // a path the app can read.
            let path = match name.as_str() {
                "importControls" | "runJar" => {
                    let (what, ext) = if name == "runJar" { ("Run a .jar", "jar") } else { ("Import a control layout", "json") };
                    let ui = b.ui.clone();
                    let f = vec![crate::ui::Filter { name: what.into(), extensions: vec![ext.into()] }];
                    let picked = tokio::task::spawn_blocking(move || ui.pick(what, &f, false, false)).await.unwrap_or_default();
                    match picked.into_iter().next() { Some(p) => Some(p), None => return Ok(Some(json!({ "cancelled": true }))) }
                }
                _ => None,
            };
            amethyst(b, "action", json!({ "name": name, "path": path })).await
        }
        "plugins:hosts" if b.mobile => json!(b.plugins.hosts().into_iter().map(|(_, t)| t).collect::<Vec<_>>()),
        "plugins:workerSource" if b.mobile => match b.plugins.token_owner(&s(&o["token"])).and_then(|id| b.plugins.wrapped_script(&id)) {
            Some(code) => json!({ "code": format!("{}\n{}", crate::plugins::WORKER_SHIM_JS, code) }),
            None => Value::Null,
        },
        "plugins:workerMessage" if b.mobile => match b.plugins.token_owner(&s(&o["token"])) {
            Some(id) => plugin_message(b, &id, &s(&o["what"]), s(&o["body"]).as_bytes()).await.1,
            None => json!({ "error": "that plugin is not running" }),
        },
        "plugins:styles" => json!(b.plugins.styles()),
        "plugins:dir" => json!(b.plugins.dir),
        "plugins:reload" => reload_plugins(b),
        "plugins:setEnabled" => {
            let id = s(&o["id"]);
            let mut off = disabled(b);
            off.retain(|x| *x != id);
            if o["enabled"] != true { off.push(id); }
            b.store.set("pluginsDisabled", json!(off))?;
            reload_plugins(b)
        }
        "plugins:install" => install_plugin(b, std::path::Path::new(&s(&o["from"]))),
        "plugins:pickAndInstall" => match b.ui.pick("The plugin's folder (the one with plugin.json in it)", &[], false, true).into_iter().next() {
            Some(dir) => install_plugin(b, &dir),
            None => json!({ "canceled": true }),
        },
        "plugins:remove" => match b.plugins.folder_of(&s(&o["id"]), &s(&o["folder"])) {
            Some(dir) => { let _ = std::fs::remove_dir_all(dir); json!({ "success": true, "list": reload_plugins(b) }) }
            None => json!({ "success": false, "error": "not installed" }),
        },
        "plugins:checkNow" => check_now(b, &o).await,

        _ => return Ok(None),
    }))
}

pub fn send(b: &Arc<Backend>, ch: &str, a: &[Value]) -> bool {
    let o = arg(a, 0);
    match ch {
        "update-discord-presence" => {
            *b.ui_activity.lock() = (o["details"].as_str().unwrap_or("In launcher").to_string(), o["state"].as_str().unwrap_or("Idle").to_string());
            b.game_presence();
        }
        // The Electron launcher never listened for this one either.
        "track-page" => {}
        _ => return false,
    }
    true
}

/// A call to Amethyst (a phone only), off the async threads: Ok({...}) or
/// {"error": why}.
async fn amethyst(b: &Backend, cmd: &'static str, args: Value) -> Value {
    if !b.mobile { return json!({ "error": "Only on a phone" }); }
    let ui = b.ui.clone();
    match tokio::task::spawn_blocking(move || ui.amethyst(cmd, &args)).await {
        Ok(Ok(v)) => v,
        Ok(Err(e)) => json!({ "error": e }),
        Err(e) => json!({ "error": e.to_string() }),
    }
}

/// `{ title, revid, html, fetchedAt, stale? }` for a minecraft.wiki page, or
/// `{ error }`.
async fn wiki_page(b: &Backend, title: &str) -> Value {
    let title = title.trim();
    if title.is_empty() || title.len() > 200 { return json!({ "error": "No page" }); }
    let cache = super::icons::cache_file(b, "wiki", title, ".json");
    let kept: Option<Value> = std::fs::read_to_string(&cache).ok().and_then(|t| serde_json::from_str(&t).ok());
    let now = crate::profiles::now_ms();
    if let Some(k) = &kept {
        if now - k["fetchedAt"].as_i64().unwrap_or(0) < 24 * 60 * 60 * 1000 { return k.clone(); }
    }
    let url = format!("https://minecraft.wiki/api.php?action=parse&page={}&prop=text%7Crevid&format=json&formatversion=2&redirects=1", urlencoding::encode(title));
    let got: anyhow::Result<Value> = async {
        let v: Value = crate::http::get_json(&url).await?;
        let p = &v["parse"];
        let html = p["text"].as_str().ok_or_else(|| anyhow::anyhow!("{}", v["error"]["info"].as_str().unwrap_or("no page")))?;
        Ok(json!({ "title": p["title"], "revid": p["revid"], "html": html, "fetchedAt": now }))
    }.await;
    match got {
        Ok(v) => {
            if let Some(d) = cache.parent() { let _ = std::fs::create_dir_all(d); }
            let _ = std::fs::write(&cache, v.to_string());
            v
        }
        Err(e) => match kept {
            Some(mut k) => { k["stale"] = json!(true); k }
            None => json!({ "error": e.to_string() }),
        },
    }
}
