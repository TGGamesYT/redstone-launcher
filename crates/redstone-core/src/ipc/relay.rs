//! Everything that goes through Redstone's relay: sharing a server or a LAN
//! world (relay:*), opening a router port (upnp:*), a server's resource packs
//! merged and hosted for its players (server-rp:*), suggestions, who of your
//! friends uses the launcher (friends:seen), the admin panel, signing a
//! theme, and carrying the skin library between computers (skins:cloudSync).
//!
//! The relay proves who is asking with Mojang's join/hasJoined, so all of it
//! needs a signed-in Microsoft account; an offline account reaches none of it.

use super::{arg, s, Backend};
use crate::{accounts, relay, serverpack, skinlib, upnp};
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

/// One thing being shared.
pub struct Share {
    tunnel: Option<relay::Tunnel>,
    shown: String,
    port: u16,
    direct: Option<String>,
    local_port: u16,
    upnp: bool,
    pack_player: String,
    /// "own", or "e4mc" with the hostname it assigned and how to end it.
    backend: &'static str,
    e4mc_domain: Option<String>,
    addresses: Option<Vec<String>>,
    closer: Option<Box<dyn Fn() + Send + Sync>>,
}

/// A server's merged pack, served on a local port under a random token.
struct PackHost { task: tokio::task::JoinHandle<()> }
impl Drop for PackHost { fn drop(&mut self) { self.task.abort(); } }

#[derive(Default)]
pub struct State {
    shares: Mutex<HashMap<String, Arc<Share>>>,
    packs: Mutex<HashMap<String, PackHost>>,
    pack_notes: Mutex<HashMap<String, String>>,
    admin: tokio::sync::Mutex<Option<Arc<relay::Session>>>,
    seen: Mutex<HashMap<String, (i64, Value)>>,
    sync_blocked_until: AtomicI64,
    sync_timer: Mutex<Option<tokio::task::JoinHandle<()>>>,
    /// The admin panel's session, for the phone, where the panel is a page
    /// in the launcher's frame rather than a window it was handed to.
    admin_session: Mutex<Option<Value>>,
}

fn now() -> i64 { crate::profiles::now_ms() }
fn verify(b: &Backend) -> bool { b.settings()["relayVerifyTls"] != false }
fn domain_base() -> String { relay::host() }

/// A label usable as a subdomain.
pub fn sub_label(v: &str) -> String {
    let t = regex::Regex::new(r"[^a-z0-9-]+").unwrap().replace_all(&v.to_lowercase(), "-").into_owned();
    t.trim_matches('-').chars().take(40).collect()
}

fn usable_token(p: &Value) -> bool {
    p.pointer("/auth/access_token").and_then(|v| v.as_str()).map(|t| !t.is_empty() && t != "0").unwrap_or(false)
}

/// Microsoft accounts that can sign in to the relay.
fn premium_accounts(b: &Backend) -> Value {
    Value::Array(accounts::load(&b.paths).into_iter().filter(|p| p["type"] == "microsoft" && usable_token(p)).map(|p| json!({
        "id": p["id"], "name": p.pointer("/auth/name").cloned().filter(|v| v.is_string()).unwrap_or(p["username"].clone()), "uuid": p["auth"]["uuid"],
    })).collect())
}

fn account_of(p: &Value) -> Option<relay::Account> {
    let a = &p["auth"];
    Some(relay::Account {
        access_token: a["access_token"].as_str()?.to_string(),
        uuid: s(&a["uuid"]),
        name: a["name"].as_str().map(String::from).unwrap_or_else(|| s(&p["username"])),
    })
}

/// That account (or the first usable Microsoft one), its sign-in renewed
/// first: Mojang's join check turns down a stale token.
async fn creds_fresh(b: &Backend, id: &Value) -> Option<relay::Account> {
    let list = accounts::load(&b.paths);
    let p = list.iter().find(|x| accounts::same_id(&x["id"], id) && x["type"] == "microsoft")
        .or_else(|| list.iter().find(|x| x["type"] == "microsoft" && usable_token(x)))?.clone();
    let p = match accounts::refresh(&b.paths, &p["id"], false).await {
        Ok(fresh) => fresh,
        Err(e) => { eprintln!("[Relay] could not renew the sign-in, carrying on with the token already in hand: {e}"); p }
    };
    account_of(&p)
}

/// The selected account, unless it is an offline one.
async fn for_sync(b: &Backend) -> Option<relay::Account> {
    let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let list = accounts::load(&b.paths);
    let sel = list.iter().find(|p| accounts::same_id(&p["id"], &id)).or(list.first());
    if sel.map(|p| p["type"] != "microsoft").unwrap_or(false) { return None; }
    creds_fresh(b, &id).await
}

async fn ask(b: &Backend, kind: (u8, u8), req: Value, none: &str) -> Value {
    let Some(account) = for_sync(b).await else { return json!({ "ok": false, "error": none }) };
    match relay::ask(&account, kind.0, kind.1, &req, verify(b)).await {
        Ok(v) => v,
        Err(e) => json!({ "ok": false, "error": e.to_string() }),
    }
}

/// Cloud syncing's relay side: { op: "config" | "secret" } on a verified connection.
pub async fn cloud_call(b: &Backend, req: Value) -> Value {
    ask(b, (relay::CLOUD, relay::CLOUD_DATA), req, "Sign in with a Microsoft account first.").await
}

/// Signing a theme: { op: "sign", hash } or { op: "key" }.
pub async fn theme_call(b: &Backend, req: Value) -> Value {
    ask(b, (relay::THEME, relay::THEME_DATA), req, "Sign in with a Microsoft account to sign a theme.").await
}

// ── Sharing ────────────────────────────────────────────────────────────────

async fn open_share(b: &Arc<Backend>, o: &Value) -> Value {
    let name = s(&o["name"]);
    let key = o["key"].as_str().filter(|k| !k.is_empty()).map(String::from).unwrap_or_else(|| name.clone());
    if let Some(sh) = b.relay.shares.lock().get(&key) {
        return json!({ "success": true, "address": sh.shown, "port": sh.port, "already": true, "addresses": sh.addresses });
    }
    let mut local_port = o["localPort"].as_u64().map(|p| p as u16).filter(|p| *p > 0);
    if local_port.is_none() && !name.is_empty() { local_port = Some(b.servers.port(&name)); }
    let Some(local_port) = local_port else { return json!({ "success": false, "error": "No local port to share" }) };
    // Which relay carries it: the caller may say, otherwise the setting.
    if backend_in_use(b, o["backend"].as_str()) == "e4mc" { return open_via_e4mc(b, &key, &name, local_port).await; }
    let Some(account) = creds_fresh(b, &o["accountId"]).await else {
        return json!({ "success": false, "error": "Sharing over the internet needs a premium Minecraft account. Add one in the Login page first." });
    };
    let sub = o["subdomain"].as_str().filter(|v| !v.is_empty()).map(String::from).unwrap_or_else(|| sub_label(&account.name));
    let domain = o["domain"].as_str().filter(|v| !v.is_empty()).map(String::from).unwrap_or_else(domain_base);

    // A direct route first, when the router will open one: players then
    // reach the host without going through the relay.
    let (mut direct_ip, mut direct) = (None, None);
    match tokio::time::timeout(std::time::Duration::from_secs(12), upnp::open_port(local_port, "TCP", "Redstone Launcher")).await {
        Ok(Ok(up)) => if let Some(ip) = up.external_ip {
            direct = Some(if local_port == 25565 { ip.clone() } else { format!("{ip}:{local_port}") });
            direct_ip = Some(ip);
        },
        Ok(Err(e)) => eprintln!("[Relay] UPnP candidate unavailable: {e}"),
        Err(_) => eprintln!("[Relay] UPnP candidate unavailable: timed out"),
    }
    let tunnel = match relay::open(&account, &sub, Some(&domain), local_port, direct_ip.as_deref(), verify(b)).await {
        Ok(t) => t,
        Err(e) => {
            if direct_ip.is_some() { let _ = upnp::close_port(local_port, "TCP").await; }
            return json!({ "success": false, "error": e.to_string() });
        }
    };
    let shown = if tunnel.port == 25565 { tunnel.address.clone() } else { format!("{}:{}", tunnel.address, tunnel.port) };
    let port = tunnel.port;
    let share = Arc::new(Share { tunnel: Some(tunnel), shown: shown.clone(), port, direct: direct.clone(), local_port, upnp: direct_ip.is_some(), pack_player: sub_label(&account.name), backend: "own", e4mc_domain: None, addresses: None, closer: None });
    b.relay.shares.lock().insert(key.clone(), share);
    let mut resource_pack = Value::Null;
    if !name.is_empty() && key == name {
        match ensure_server_pack(b, &name, Some(&sub_label(&account.name))).await {
            Ok(v) => resource_pack = v,
            Err(e) => eprintln!("[Relay] pack host failed: {e}"),
        }
    }
    json!({ "success": true, "address": shown, "port": port, "directAddress": direct, "resourcePack": resource_pack })
}

// ── Sharing through e4mc instead ──────────────────────────────────────────
// The same job, through e4mc's relays: their QUIC tunnel (crate::quiclime)
// and the hostname they assign, which is what players are given. On the
// desktop it runs in a copy of the app started as the helper, detached, so a
// world shared to friends keeps going while the launcher is closed,
// restarted or updated; the launcher keeps its process id and log to find
// it again. The phone runs it inside the app.

fn e4mc_available(_b: &Backend) -> bool { true }

/// "auto" is e4mc when it can be reached at all, and the launcher's own relay otherwise.
fn backend_in_use(b: &Backend, asked: Option<&str>) -> &'static str {
    let set = b.settings()["relayBackend"].as_str().unwrap_or("auto").to_string();
    let want = asked.filter(|a| !a.is_empty()).map(String::from).unwrap_or(set);
    if want == "own" { return "own"; }
    if e4mc_available(b) { "e4mc" } else { "own" }
}

fn e4mc_event(b: &Arc<Backend>, key: &str, ev: &Value) {
    let mut out = json!({ "key": key });
    for (k, v) in ev.as_object().into_iter().flatten() { out[k] = v.clone(); }
    b.emit.emit("e4mc-event", out);
    if ev["type"] == "broadcast" { if let Some(m) = ev["message"].as_str().filter(|m| !m.is_empty()) { eprintln!("[e4mc] {m}"); } }
    if ev["type"] == "stopped" { b.relay.shares.lock().remove(key); forget_e4mc(b, key); }
}
fn remember_e4mc(b: &Backend, key: &str, entry: Value) {
    let mut all = b.store.get("e4mcShares").and_then(|v| v.as_object().cloned()).unwrap_or_default();
    all.insert(key.into(), entry);
    let _ = b.store.set("e4mcShares", Value::Object(all));
}
fn forget_e4mc(b: &Backend, key: &str) {
    let mut all = b.store.get("e4mcShares").and_then(|v| v.as_object().cloned()).unwrap_or_default();
    if all.remove(key).is_some() { let _ = b.store.set("e4mcShares", Value::Object(all)); }
}
fn stop_pid(pid: u32) { if pid > 0 { crate::launch::stop(pid); } }

/// A detached helper's log, read as it is written: JSON lines are events.
/// Calls `on` with each, and with {type:"stopped"} once the process is gone.
fn follow(pid: u32, log: PathBuf, from_end: bool, on: Arc<dyn Fn(Value) + Send + Sync>) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        let mut pos: u64 = if from_end { std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0) } else { 0 };
        let mut held = String::new();
        let read = |pos: &mut u64, held: &mut String| {
            let size = std::fs::metadata(&log).map(|m| m.len()).unwrap_or(0);
            if size < *pos { *pos = 0; }
            if size == *pos { return vec![]; }
            let Ok(mut f) = std::fs::File::open(&log) else { return vec![] };
            use std::io::{Read, Seek};
            let _ = f.seek(std::io::SeekFrom::Start(*pos));
            let mut buf = vec![];
            let _ = f.take(size - *pos).read_to_end(&mut buf);
            *pos = size;
            held.push_str(&String::from_utf8_lossy(&buf));
            let mut lines: Vec<String> = held.split('\n').map(|l| l.trim_end_matches('\r').to_string()).collect();
            *held = lines.pop().unwrap_or_default();
            lines.into_iter().filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok()).collect()
        };
        loop {
            for ev in read(&mut pos, &mut held) { on(ev); }
            if !crate::servers::alive(pid) {
                for ev in read(&mut pos, &mut held) { on(ev); }
                on(json!({ "type": "stopped", "code": null }));
                return;
            }
            tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        }
    })
}

/// A copy of the app to run the helper from, outside the install folder: on
/// Windows a running program cannot be replaced, so the original would hold
/// up an update for as long as a world was shared.
fn runnable_copy(b: &Backend) -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    let dir = b.paths.data.join("sidecar-run");
    let r: Result<PathBuf> = (|| {
        std::fs::create_dir_all(&dir)?;
        let md = std::fs::metadata(&exe)?;
        let mtime = md.modified()?.duration_since(std::time::UNIX_EPOCH)?.as_millis();
        let ext = exe.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
        let name = format!("quiclime-{}-{mtime}{ext}", md.len());
        let dest = dir.join(&name);
        if !dest.exists() {
            std::fs::copy(&exe, &dest)?;
            #[cfg(unix)]
            { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(&dest, std::fs::Permissions::from_mode(0o755))?; }
        }
        for e in std::fs::read_dir(&dir)?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if n != name && n.starts_with("quiclime-") { let _ = std::fs::remove_file(e.path()); }
        }
        Ok(dest)
    })();
    r.unwrap_or(exe)
}

struct E4mcSession { domain: String, pid: Option<u32>, log: Option<PathBuf>, closer: Box<dyn Fn() + Send + Sync> }

async fn share_e4mc(b: &Arc<Backend>, key: &str, local_port: u16, relay_host: &str, relay_port: u64) -> Result<E4mcSession> {
    let (tx, rx) = tokio::sync::oneshot::channel::<std::result::Result<String, String>>();
    let tx = Arc::new(parking_lot::Mutex::new(Some(tx)));
    let settle = { let tx = tx.clone(); move |r: std::result::Result<String, String>| { if let Some(t) = tx.lock().take() { let _ = t.send(r); } } };
    let relay = format!("{relay_host}:{relay_port}");
    let (bk, k) = (b.clone(), key.to_string());
    let problems = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
    let on: Arc<dyn Fn(Value) + Send + Sync> = {
        let (settle, problems) = (settle.clone(), problems.clone());
        Arc::new(move |ev: Value| {
            e4mc_event(&bk, &k, &ev);
            match ev["type"].as_str() {
                Some("domain") => if let Some(d) = ev["domain"].as_str().filter(|d| !d.is_empty()) { settle(Ok(d.to_string())); },
                Some("error") => settle(Err(ev["error"].as_str().unwrap_or("e4mc could not be reached").to_string())),
                Some("stopped") => { let why = problems.lock().iter().rev().take(3).cloned().collect::<Vec<_>>().join(" / "); settle(Err(if why.is_empty() { "The e4mc helper stopped".into() } else { format!("The e4mc helper stopped: {why}") })); }
                _ => {}
            }
        })
    };
    let session = if b.mobile {
        let task = tokio::spawn({
            let on = on.clone();
            let sni = relay_host.to_string();
            async move {
                if let Err(e) = crate::quiclime::run(relay, sni, local_port, None, on.clone()).await { on(json!({ "type": "error", "error": e })); }
                on(json!({ "type": "stopped", "code": null }));
            }
        });
        let abort = task.abort_handle();
        E4mcSession { domain: String::new(), pid: None, log: None, closer: Box::new(move || abort.abort()) }
    } else {
        let log = b.paths.data.join("shares").join(format!("{}.log", regex::Regex::new(r"[^\w.-]+").unwrap().replace_all(key, "_")));
        if let Some(p) = log.parent() { std::fs::create_dir_all(p)?; }
        let out = std::fs::File::create(&log)?;
        let mut cmd = std::process::Command::new(runnable_copy(b));
        cmd.args(["--quiclime", "--relay", &relay, "--local-port", &local_port.to_string(), "--detached"])
            .stdin(std::process::Stdio::null()).stdout(out.try_clone()?).stderr(out);
        #[cfg(unix)]
        { use std::os::unix::process::CommandExt; cmd.process_group(0); }
        #[cfg(windows)]
        { use std::os::windows::process::CommandExt; cmd.creation_flags(0x0000_0008 | 0x0000_0200 | 0x0800_0000); }
        let mut child = cmd.spawn().map_err(|e| anyhow!("The e4mc helper would not start: {e}"))?;
        let pid = child.id();
        // Collected when it ends, or it would linger and look alive.
        std::thread::spawn(move || { let _ = child.wait(); });
        let follower = follow(pid, log.clone(), false, on.clone());
        let stop = follower.abort_handle();
        E4mcSession { domain: String::new(), pid: Some(pid), log: Some(log), closer: Box::new(move || { stop.abort(); stop_pid(pid); }) }
    };
    match tokio::time::timeout(std::time::Duration::from_secs(25), rx).await {
        Ok(Ok(Ok(domain))) => Ok(E4mcSession { domain, ..session }),
        Ok(Ok(Err(e))) => { (session.closer)(); Err(anyhow!(e)) }
        _ => { (session.closer)(); Err(anyhow!("e4mc did not assign a hostname in time")) }
    }
}

/// Their hostname's SRV record, if it has one: a name on another port.
async fn resolve_srv(domain: &str) -> Option<(String, u16)> {
    let r = hickory_resolver::TokioAsyncResolver::tokio_from_system_conf().ok()?;
    let srv = r.srv_lookup(format!("_minecraft._tcp.{domain}")).await.ok()?;
    let best = srv.iter().min_by_key(|x| (x.priority(), std::cmp::Reverse(x.weight())))?;
    Some((best.target().to_utf8().trim_end_matches('.').to_string(), best.port()))
}

async fn open_via_e4mc(b: &Arc<Backend>, key: &str, name: &str, local_port: u16) -> Value {
    let relay = crate::quiclime::pick_relay().await;
    if relay["from"] == "fallback" { eprintln!("[e4mc] the broker could not be reached ({}); using {}", s(&relay["why"]), s(&relay["host"])); }
    let session = match share_e4mc(b, key, local_port, &s(&relay["host"]), relay["port"].as_u64().unwrap_or(25575)).await {
        Ok(x) => x,
        Err(e) => return json!({ "success": false, "error": e.to_string() }),
    };
    if let (Some(pid), Some(log)) = (session.pid, &session.log) {
        remember_e4mc(b, key, json!({ "name": name, "pid": pid, "logFile": log, "domain": session.domain, "localPort": local_port, "startedAt": now() }));
    }
    let srv = resolve_srv(&session.domain).await;
    let port = srv.as_ref().map(|x| x.1).unwrap_or(25565);
    let addresses = vec![session.domain.clone()];
    let k2 = key.to_string();
    let b2 = b.clone();
    let closer = session.closer;
    b.relay.shares.lock().insert(key.to_string(), Arc::new(Share {
        tunnel: None, shown: session.domain.clone(), port, direct: None, local_port, upnp: false, pack_player: String::new(),
        backend: "e4mc", e4mc_domain: Some(session.domain.clone()), addresses: Some(addresses.clone()),
        closer: Some(Box::new(move || { closer(); forget_e4mc(&b2, &k2); })),
    }));
    json!({ "success": true, "address": session.domain, "port": port, "directAddress": null, "addresses": addresses, "backend": "e4mc",
        "e4mc": { "domain": session.domain, "relay": relay["host"], "srv": srv.map(|(t, p)| json!({ "target": t, "port": p })) }, "note": null })
}

/// Shares a launcher before this one left running: picked up again, so they
/// can be seen and closed.
pub fn adopt_e4mc_shares(b: &Arc<Backend>) {
    let all = b.store.get("e4mcShares").and_then(|v| v.as_object().cloned()).unwrap_or_default();
    let mut kept = vec![];
    for (k, sh) in all {
        let pid = sh["pid"].as_u64().unwrap_or(0) as u32;
        if pid == 0 || !crate::servers::alive(pid) || b.relay.shares.lock().contains_key(&k) {
            if !b.relay.shares.lock().contains_key(&k) { forget_e4mc(b, &k); }
            continue;
        }
        let (bk, kk) = (b.clone(), k.clone());
        let follower = follow(pid, PathBuf::from(s(&sh["logFile"])), true, Arc::new(move |ev| e4mc_event(&bk, &kk, &ev)));
        let stop = follower.abort_handle();
        let domain = s(&sh["domain"]);
        let (b2, k2) = (b.clone(), k.clone());
        b.relay.shares.lock().insert(k.clone(), Arc::new(Share {
            tunnel: None, shown: domain.clone(), port: 25565, direct: None, local_port: sh["localPort"].as_u64().unwrap_or(0) as u16, upnp: false, pack_player: String::new(),
            backend: "e4mc", e4mc_domain: Some(domain.clone()), addresses: Some(vec![domain.clone()]),
            closer: Some(Box::new(move || { stop.abort(); stop_pid(pid); forget_e4mc(&b2, &k2); })),
        }));
        kept.push(format!("{k} ({domain})"));
    }
    if !kept.is_empty() { eprintln!("[e4mc] Picked up still-shared: {}", kept.join(", ")); }
}

pub(crate) async fn close_share(b: &Arc<Backend>, key: &str, name: &str) {
    let sh = b.relay.shares.lock().remove(key);
    if let Some(sh) = sh {
        if let Some(t) = &sh.tunnel { t.close(); }
        if let Some(c) = &sh.closer { c(); }
        if sh.backend == "e4mc" { forget_e4mc(b, key); }
        if sh.upnp { let _ = upnp::close_port(sh.local_port, "TCP").await; }
        if !name.is_empty() && key == name {
            b.relay.packs.lock().remove(name);
            set_rp_props(b, name, None, None, false);
        }
    }
}

// ── Server resource packs ──────────────────────────────────────────────────

fn pack_dir(b: &Backend, name: &str) -> PathBuf { b.servers.root(name).join("resourcepacks") }
fn pack_cfg_path(b: &Backend, name: &str) -> PathBuf {
    let p = crate::content::meta_dir(&b.paths, "servers", name).join("resourcepack-config.json");
    let old = b.servers.root(name).join("resourcepack-config.json");
    if old.exists() {
        if !p.exists() { let _ = std::fs::create_dir_all(p.parent().unwrap()); let _ = std::fs::rename(&old, &p); } else { let _ = std::fs::remove_file(&old); }
    }
    p
}
fn load_cfg(b: &Backend, name: &str) -> Value {
    let c: Value = std::fs::read_to_string(pack_cfg_path(b, name)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(Value::Null);
    json!({ "order": if c["order"].is_array() { c["order"].clone() } else { json!([]) }, "required": c["required"] == true, "disabled": if c["disabled"].is_array() { c["disabled"].clone() } else { json!([]) } })
}
fn save_cfg(b: &Backend, name: &str, c: &Value) {
    let p = pack_cfg_path(b, name);
    let _ = std::fs::create_dir_all(p.parent().unwrap());
    let _ = std::fs::write(p, c.to_string());
}
fn strs(v: &Value) -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }

/// The server's packs in order (any not yet in the order go last), each with
/// whether it is used.
fn pack_list(b: &Backend, name: &str) -> Vec<(String, bool)> {
    let files: Vec<String> = std::fs::read_dir(pack_dir(b, name)).map(|d| d.flatten().map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|f| f.to_lowercase().ends_with(".zip")).collect()).unwrap_or_default();
    let mut cfg = load_cfg(b, name);
    let mut ordered: Vec<String> = strs(&cfg["order"]).into_iter().filter(|f| files.contains(f)).collect();
    let mut rest: Vec<String> = files.into_iter().filter(|f| !ordered.contains(f)).collect();
    rest.sort();
    ordered.extend(rest);
    if json!(ordered) != cfg["order"] { cfg["order"] = json!(ordered); save_cfg(b, name, &cfg); }
    let off = strs(&cfg["disabled"]);
    ordered.into_iter().map(|f| { let on = !off.contains(&f); (f, on) }).collect()
}
fn packs_json(l: &[(String, bool)]) -> Value { Value::Array(l.iter().map(|(f, on)| json!({ "filename": f, "enabled": on })).collect()) }

fn set_rp_props(b: &Backend, name: &str, url: Option<&str>, sha1: Option<&str>, required: bool) {
    let p = b.servers.root(name).join("server.properties");
    let text = std::fs::read_to_string(&p).unwrap_or_default();
    let mut lines: Vec<String> = text.split('\n').map(|l| l.trim_end_matches('\r').to_string())
        .filter(|l| !["resource-pack=", "resource-pack-sha1=", "require-resource-pack="].iter().any(|d| l.starts_with(d))).collect();
    if let Some(u) = url {
        lines.push(format!("resource-pack={u}"));
        if let Some(h) = sha1 { lines.push(format!("resource-pack-sha1={h}")); }
        lines.push(format!("require-resource-pack={required}"));
    }
    let _ = std::fs::create_dir_all(b.servers.root(name));
    let out: Vec<String> = lines.into_iter().filter(|l| !l.is_empty()).collect();
    let _ = std::fs::write(p, out.join("\n") + "\n");
}

fn merged_pack(b: &Backend, name: &str) -> Option<serverpack::Merged> {
    let dir = pack_dir(b, name);
    let packs: Vec<(String, Vec<u8>)> = pack_list(b, name).into_iter().filter(|(_, on)| *on)
        .filter_map(|(f, _)| std::fs::read(dir.join(&f)).ok().map(|d| (f, d))).collect();
    if packs.is_empty() { return None; }
    let m = serverpack::merge(&packs)?;
    let said = m.notes.join("\n");
    if !said.is_empty() && b.relay.pack_notes.lock().get(name) != Some(&said) {
        b.relay.pack_notes.lock().insert(name.to_string(), said);
        for l in &m.notes { eprintln!("[packs] {name}: {l}"); }
    }
    Some(m)
}

/// Serves one file at one path; everything else is a 404.
async fn serve_pack(listener: tokio::net::TcpListener, want: String, body: Arc<Vec<u8>>) {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    loop {
        let Ok((mut sock, _)) = listener.accept().await else { return };
        let (want, body) = (want.clone(), body.clone());
        tokio::spawn(async move {
            let mut buf = vec![0u8; 8192];
            let mut got = 0;
            loop {
                let Ok(Ok(n)) = tokio::time::timeout(std::time::Duration::from_secs(15), sock.read(&mut buf[got..])).await else { return };
                if n == 0 { return; }
                got += n;
                if buf[..got].windows(4).any(|w| w == b"\r\n\r\n") || got == buf.len() { break; }
            }
            let head = String::from_utf8_lossy(&buf[..got]);
            let path = head.split_whitespace().nth(1).unwrap_or("").split('?').next().unwrap_or("").to_string();
            let head_only = head.starts_with("HEAD ");
            if path != want {
                let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot found").await;
            } else {
                let h = format!("HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
                if sock.write_all(h.as_bytes()).await.is_ok() && !head_only { let _ = sock.write_all(&body).await; }
            }
            let _ = sock.shutdown().await;
        });
    }
}

async fn start_pack_http(b: &Backend, name: &str, player: Option<&str>) -> Option<(u16, String, String, String)> {
    b.relay.packs.lock().remove(name);
    let m = merged_pack(b, name)?;
    let token = hex::encode(&uuid::Uuid::new_v4().as_bytes()[..9]);
    let label = |v: &str, d: &str| { let l = sub_label(v); if l.is_empty() { d.to_string() } else { l } };
    let want = format!("/{}/{}/{}.zip", label(player.unwrap_or("host"), "host"), token, label(name, "pack"));
    let listener = tokio::net::TcpListener::bind("0.0.0.0:0").await.ok()?;
    let port = listener.local_addr().ok()?.port();
    let task = tokio::spawn(serve_pack(listener, want.clone(), Arc::new(m.buf)));
    b.relay.packs.lock().insert(name.to_string(), PackHost { task });
    Some((port, token, m.sha1, want))
}

/// Merge, host and expose a server's packs, and point server.properties at
/// them: through the relay's HTTP tunnel when the server is shared, else on
/// this machine's LAN address.
pub async fn ensure_server_pack(b: &Arc<Backend>, name: &str, player: Option<&str>) -> Result<Value> {
    let cfg = load_cfg(b, name);
    let required = cfg["required"] == true;
    if !pack_list(b, name).iter().any(|(_, on)| *on) { b.relay.packs.lock().remove(name); set_rp_props(b, name, None, None, false); return Ok(Value::Null); }
    let share = b.relay.shares.lock().get(name).cloned();
    let player = player.map(String::from).or_else(|| share.as_ref().map(|s| s.pack_player.clone()));
    let Some((port, token, sha1, want)) = start_pack_http(b, name, player.as_deref()).await else {
        b.relay.packs.lock().remove(name); set_rp_props(b, name, None, None, false); return Ok(Value::Null);
    };
    let mut base = None;
    if let Some(t) = share.as_ref().and_then(|s| s.tunnel.as_ref()) {
        if let Some(public) = t.open_http(port, &token).await { base = Some(format!("http://{}:{public}", relay::host())); }
    }
    let base = base.unwrap_or_else(|| format!("http://{}:{port}", upnp::local_ipv4()));
    let url = format!("{base}{want}");
    set_rp_props(b, name, Some(&url), Some(&sha1), required);
    Ok(json!({ "url": url, "sha1": sha1, "required": required }))
}

// ── Skin library sync ──────────────────────────────────────────────────────

fn touched(s: &Value) -> i64 { s["updatedAt"].as_i64().unwrap_or(0).max(s["addedAt"].as_i64().unwrap_or(0)) }

/// Both sides of a library in one: the later edit of a skin wins, the one
/// that knows its Mojang address keeps it, and tombstones newer than a skin
/// bury it.
pub fn merge_skin_lists(mine: &[Value], theirs: &[Value], gone: &Map<String, Value>) -> Vec<Value> {
    let buried = |s: &Value| {
        let id_key = if s["id"].is_null() { None } else { Some(format!("id:{}", id_text(&s["id"]))) };
        [s["pixelHash"].as_str().map(String::from), id_key].into_iter().flatten()
            .any(|k| gone.get(&k).and_then(|v| v.as_f64()).map(|at| at as i64 >= touched(s)).unwrap_or(false))
    };
    let mut out: Vec<Value> = vec![];
    let mut by_id: HashMap<String, usize> = HashMap::new();
    let mut by_hash: HashMap<String, usize> = HashMap::new();
    for s in mine.iter().chain(theirs) {
        if !skinlib::is_skin_record(s) || buried(s) { continue; }
        let id_key = if s["id"].is_null() { None } else { Some(format!("id:{}", id_text(&s["id"]))) };
        let hash = s["pixelHash"].as_str().filter(|h| !h.is_empty()).map(String::from);
        let have = id_key.as_ref().and_then(|k| by_id.get(k)).or_else(|| hash.as_ref().and_then(|h| by_hash.get(h))).copied();
        if let Some(at) = have {
            if touched(s) > touched(&out[at]) {
                let mut n = s.clone();
                if out[at]["mojangUrl"].as_str().map(|u| !u.is_empty()).unwrap_or(false) && n.get("mojangUrl").is_none() {
                    n["mojangUrl"] = out[at]["mojangUrl"].clone();
                    n["mojangAt"] = out[at]["mojangAt"].clone();
                }
                out[at] = n;
                if let Some(h) = hash { by_hash.insert(h, at); }
            } else if out[at]["mojangUrl"].as_str().map(|u| u.is_empty()).unwrap_or(true) && s["mojangUrl"].as_str().map(|u| !u.is_empty()).unwrap_or(false) {
                out[at]["mojangUrl"] = s["mojangUrl"].clone();
                out[at]["mojangAt"] = s["mojangAt"].clone();
            }
            continue;
        }
        let at = out.len();
        out.push(s.clone());
        if let Some(k) = id_key { by_id.insert(k, at); }
        if let Some(h) = hash { by_hash.insert(h, at); }
    }
    out.sort_by_key(|s| std::cmp::Reverse(s["addedAt"].as_i64().unwrap_or(0)));
    out
}
fn id_text(v: &Value) -> String { match v { Value::String(s) => s.clone(), other => other.to_string() } }

async fn sync_skins_now(b: &Arc<Backend>) -> Result<Value> {
    let Some(account) = for_sync(b).await else { return Ok(json!({ "success": false, "skipped": true, "reason": "no Microsoft account signed in" })) };
    let uuid = account.uuid.replace('-', "");
    let remote = relay::ask(&account, relay::SYNC, relay::SYNC_DATA, &json!({ "op": "get", "kind": "skins", "data": null }), verify(b)).await?;
    let data = b.paths.data.clone();
    let mut lib = skinlib::load(&data);
    let mine: Vec<Value> = lib.get(&uuid).and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let theirs: Vec<Value> = remote.pointer("/data/skins").and_then(|v| v.as_array()).cloned().unwrap_or_default();
    let mut marks: Map<String, Value> = remote.pointer("/data/deleted").and_then(|v| v.as_object()).cloned().unwrap_or_default();
    for (k, at) in skinlib::tombstones(&lib, &uuid) {
        let at = at.as_f64().unwrap_or(0.0);
        if marks.get(&k).and_then(|v| v.as_f64()).map(|m| at > m).unwrap_or(true) { marks.insert(k, json!(at as i64)); }
    }
    let merged = merge_skin_lists(&mine, &theirs, &marks);
    lib.insert(uuid.clone(), Value::Array(merged.clone()));
    skinlib::set_tombstones(&mut lib, &uuid, marks);
    skinlib::save(&data, &mut lib)?;
    // Only skins already on Mojang's servers leave this computer.
    let uploaded: Vec<Value> = merged.iter().filter(|s| s["mojangUrl"].as_str().map(|u| !u.is_empty()).unwrap_or(false)).cloned().collect();
    let deleted = skinlib::tombstones(&lib, &uuid);
    relay::ask(&account, relay::SYNC, relay::SYNC_DATA, &json!({ "op": "put", "kind": "skins", "data": { "skins": uploaded, "deleted": deleted } }), verify(b)).await?;
    b.emit.emit("heads-changed", json!({}));
    Ok(json!({ "success": true, "local": mine.len(), "remote": theirs.len(), "total": merged.len(), "shared": uploaded.len(), "deleted": deleted.len() }))
}

const SYNC_BACKOFF: i64 = 10 * 60 * 1000;

/// After the library changes: one push a few seconds later, quietly, and a
/// ten-minute pause after a failure so a relay that is down is not dialled
/// on every change.
pub fn schedule_skin_sync(b: &Arc<Backend>) {
    let id = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let offline = accounts::load(&b.paths).into_iter().find(|p| accounts::same_id(&p["id"], &id)).map(|p| p["type"] != "microsoft").unwrap_or(true);
    if offline || now() < b.relay.sync_blocked_until.load(Ordering::Relaxed) { return; }
    let me = b.clone();
    let t = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        if let Err(e) = sync_skins_now(&me).await {
            me.relay.sync_blocked_until.store(now() + SYNC_BACKOFF, Ordering::Relaxed);
            eprintln!("skin sync failed, pausing for 10 minutes: {e}");
        }
    });
    if let Some(old) = b.relay.sync_timer.lock().replace(t) { old.abort(); }
}

// ── Admin ──────────────────────────────────────────────────────────────────

async fn admin_call(b: &Backend, req: Value) -> Value {
    let Some(account) = for_sync(b).await else {
        *b.relay.admin.lock().await = None;
        return json!({ "ok": false, "error": "Sign in with a Microsoft account first." });
    };
    let session = {
        let mut g = b.relay.admin.lock().await;
        if g.as_ref().map(|s| !s.is_for(&account.uuid)).unwrap_or(false) { *g = None; }
        g.get_or_insert_with(|| Arc::new(relay::Session::new(account, verify(b)))).clone()
    };
    match session.ask(relay::ADMIN, relay::ADMIN_DATA, &req).await {
        Ok(v) => v,
        Err(e) => { *b.relay.admin.lock().await = None; json!({ "ok": false, "error": e.to_string() }) }
    }
}

async fn public_ip_external() -> Result<String> {
    let t = crate::http::CLIENT.get("https://api.ipify.org").timeout(std::time::Duration::from_secs(6)).send().await?.text().await?;
    let ip = t.trim().to_string();
    if regex::Regex::new(r"^\d{1,3}(\.\d{1,3}){3}$").unwrap().is_match(&ip) { Ok(ip) } else { anyhow::bail!("Bad response") }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "relay:accounts" => premium_accounts(b),
        "relay:adminInfo" => match creds_fresh(b, &o["accountId"]).await {
            None => json!({ "isAdmin": false, "domains": [] }),
            Some(acc) => relay::query(&acc, verify(b)).await.unwrap_or_else(|e| json!({ "isAdmin": false, "domains": [], "error": e.to_string() })),
        },
        "relay:domain" => json!(domain_base()),
        "relay:backend" => json!({ "setting": b.settings()["relayBackend"].as_str().unwrap_or("auto"), "inUse": backend_in_use(b, None), "e4mcAvailable": e4mc_available(b) }),
        "relay:setBackend" => {
            let want = o["backend"].as_str().unwrap_or("auto").to_string();
            if !["auto", "e4mc", "own"].contains(&want.as_str()) { json!({ "success": false, "error": "Unknown relay" }) }
            else { b.store.set("relayBackend", json!(want))?; json!({ "success": true, "setting": want, "inUse": backend_in_use(b, None) }) }
        }
        "relay:open" => open_share(b, &o).await,
        "relay:close" => {
            let name = s(&o["name"]);
            let key = o["key"].as_str().filter(|k| !k.is_empty()).map(String::from).unwrap_or_else(|| name.clone());
            close_share(b, &key, &name).await;
            json!({ "success": true })
        }
        "relay:status" => {
            let key = o["key"].as_str().filter(|k| !k.is_empty()).map(String::from).unwrap_or_else(|| s(&o["name"]));
            match b.relay.shares.lock().get(&key) {
                Some(sh) => json!({ "active": true, "address": sh.shown, "port": sh.port, "directAddress": sh.direct, "backend": sh.backend, "e4mcDomain": sh.e4mc_domain, "addresses": sh.addresses, "note": null }),
                None => json!({ "active": false }),
            }
        }
        "upnp:open" => {
            let port = o["port"].as_u64().unwrap_or(0) as u16;
            let desc = o["description"].as_str().unwrap_or("Redstone Launcher server").to_string();
            match upnp::open_port(port, "TCP", &desc).await {
                Ok(r) => { let _ = upnp::open_port(port, "UDP", &desc).await; json!({ "success": true, "internal": r.internal, "port": port, "externalIP": r.external_ip }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "upnp:close" => {
            let port = o["port"].as_u64().unwrap_or(0) as u16;
            match upnp::close_port(port, "TCP").await {
                Ok(()) => { let _ = upnp::close_port(port, "UDP").await; json!({ "success": true, "port": port }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "upnp:externalIp" => match upnp::external_ip().await {
            Ok(Some(ip)) => json!({ "success": true, "ip": ip }),
            _ => match public_ip_external().await {
                Ok(ip) => json!({ "success": true, "ip": ip, "viaExternal": true }),
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            },
        },
        "server-rp:list" => { let n = s(&o["name"]); json!({ "packs": packs_json(&pack_list(b, &n)), "required": load_cfg(b, &n)["required"] }) }
        "server-rp:add" => {
            let n = s(&o["name"]);
            let picked = b.ui.pick("Add resource packs", &crate::ui::filters(&[("Resource packs", &["zip"])]), true, false);
            if picked.is_empty() { return Ok(Some(json!({ "success": false, "canceled": true }))); }
            let dir = pack_dir(b, &n);
            std::fs::create_dir_all(&dir)?;
            let mut cfg = load_cfg(b, &n);
            let mut order = strs(&cfg["order"]);
            for src in picked {
                let base = src.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
                let stem = regex::Regex::new(r"(?i)\.zip$").unwrap().replace(&base, "").into_owned();
                let (mut dest, mut i) = (dir.join(&base), 1);
                while dest.exists() && dest.canonicalize().ok() != src.canonicalize().ok() { dest = dir.join(format!("{stem}-{i}.zip")); i += 1; }
                if std::fs::copy(&src, &dest).is_ok() {
                    let f = dest.file_name().unwrap().to_string_lossy().into_owned();
                    if !order.contains(&f) { order.push(f); }
                }
            }
            cfg["order"] = json!(order);
            save_cfg(b, &n, &cfg);
            json!({ "success": true, "packs": packs_json(&pack_list(b, &n)) })
        }
        "server-rp:remove" => {
            let (n, f) = (s(&o["name"]), s(&o["filename"]));
            if !f.contains('/') && !f.contains('\\') && f != ".." { let _ = std::fs::remove_file(pack_dir(b, &n).join(&f)); }
            let mut cfg = load_cfg(b, &n);
            cfg["order"] = json!(strs(&cfg["order"]).into_iter().filter(|x| *x != f).collect::<Vec<_>>());
            cfg["disabled"] = json!(strs(&cfg["disabled"]).into_iter().filter(|x| *x != f).collect::<Vec<_>>());
            save_cfg(b, &n, &cfg);
            json!({ "success": true, "packs": packs_json(&pack_list(b, &n)) })
        }
        "server-rp:reorder" => {
            let n = s(&o["name"]);
            let mut cfg = load_cfg(b, &n);
            cfg["order"] = json!(strs(&o["order"]));
            save_cfg(b, &n, &cfg);
            json!({ "success": true, "packs": packs_json(&pack_list(b, &n)) })
        }
        "server-rp:setEnabled" => {
            let (n, f) = (s(&o["name"]), s(&o["filename"]));
            let mut cfg = load_cfg(b, &n);
            let mut off: Vec<String> = strs(&cfg["disabled"]).into_iter().filter(|x| *x != f).collect();
            if o["enabled"] != true { off.push(f); }
            cfg["disabled"] = json!(off);
            save_cfg(b, &n, &cfg);
            json!({ "success": true, "packs": packs_json(&pack_list(b, &n)) })
        }
        "server-rp:setRequired" => {
            let n = s(&o["name"]);
            let mut cfg = load_cfg(b, &n);
            cfg["required"] = json!(o["required"] == true);
            save_cfg(b, &n, &cfg);
            json!({ "success": true })
        }
        "server-rp:apply" => match ensure_server_pack(b, &s(&o["name"]), None).await {
            Ok(Value::Object(mut m)) => { m.insert("success".into(), json!(true)); Value::Object(m) }
            Ok(_) => json!({ "success": true }),
            Err(e) => json!({ "success": false, "error": e.to_string() }),
        },
        "suggest:submit" => ask(b, (relay::SUGGEST, relay::SUGGEST_DATA), json!({ "op": "submit", "title": o["title"], "body": o["body"] }), "Sign in with a Microsoft account to send a suggestion.").await,
        "suggest:mine" => ask(b, (relay::SUGGEST, relay::SUGGEST_DATA), json!({ "op": "mine" }), "Sign in with a Microsoft account to send a suggestion.").await,
        "friends:seen" => {
            let want: Vec<String> = o["uuids"].as_array().cloned().unwrap_or_default().iter()
                .map(|u| s(u).replace('-', "").to_lowercase()).filter(|u| u.len() == 32 && u.chars().all(|c| c.is_ascii_hexdigit())).collect();
            if want.is_empty() { return Ok(Some(json!({ "success": true, "users": {} }))); }
            let t = now();
            let mut users = Map::new();
            let mut missing = vec![];
            {
                let cache = b.relay.seen.lock();
                for u in &want {
                    match cache.get(u) { Some((at, v)) if t - at < 30 * 60 * 1000 => { users.insert(u.clone(), v.clone()); } _ => missing.push(u.clone()) }
                }
            }
            if missing.is_empty() { return Ok(Some(json!({ "success": true, "users": users }))); }
            let Some(account) = for_sync(b).await else { return Ok(Some(json!({ "success": true, "users": users, "partial": true, "reason": "no Microsoft account signed in" }))) };
            missing.truncate(50);
            match relay::ask(&account, relay::SEEN, relay::SEEN_DATA, &json!({ "uuids": missing }), verify(b)).await {
                Ok(got) => {
                    for (u, v) in got["users"].as_object().cloned().unwrap_or_default() {
                        b.relay.seen.lock().insert(u.clone(), (t, v.clone()));
                        users.insert(u, v);
                    }
                    json!({ "success": true, "users": users })
                }
                Err(e) => json!({ "success": true, "users": users, "partial": true, "reason": e.to_string() }),
            }
        }
        "skins:cloudSync" => {
            if o["force"] != true && now() < b.relay.sync_blocked_until.load(Ordering::Relaxed) { return Ok(Some(json!({ "success": false, "skipped": true }))); }
            match sync_skins_now(b).await {
                Ok(r) => { if r["success"] == true { b.relay.sync_blocked_until.store(0, Ordering::Relaxed); } r }
                Err(e) => { b.relay.sync_blocked_until.store(now() + SYNC_BACKOFF, Ordering::Relaxed); json!({ "success": false, "error": e.to_string() }) }
            }
        }
        "admin:call" => {
            let mut req = if o["args"].is_object() { o["args"].clone() } else { json!({}) };
            req["op"] = o["op"].clone();
            req["password"] = o["password"].clone();
            admin_call(b, req).await
        }
        "admin:currentSession" => b.relay.admin_session.lock().clone().unwrap_or(Value::Null),
        "admin:open" => {
            let r = admin_call(b, json!({ "op": "panels", "password": o["password"] })).await;
            if r["ok"] != true {
                let err = if r["error"] == "no" { "That password is not right.".to_string() } else { r["error"].as_str().unwrap_or("Could not reach the relay.").to_string() };
                return Ok(Some(json!({ "ok": false, "error": err })));
            }
            let panels = if r["panels"].is_array() { r["panels"].clone() } else { json!([]) };
            let session = json!({ "password": o["password"], "panels": panels, "panel": o["panel"] });
            // Already open: it is handed the new session; otherwise it gets it
            // the moment it starts listening.
            b.emit.emit("admin:session", session.clone());
            // A phone has one window: the panel is shown in the launcher's
            // own frame, and asks for its session when it starts.
            if b.mobile {
                *b.relay.admin_session.lock() = Some(session);
                b.show_in_shell("adminpanel.html");
                return Ok(Some(json!({ "ok": true, "panels": panels.as_array().map(|a| a.len()).unwrap_or(0) })));
            }
            b.ui.open_window(&crate::ui::Window {
                label: "admin".into(), url: "adminpanel.html".into(), title: "Redstone admin".into(),
                size: (1100.0, 760.0), min_size: (820.0, 520.0), ours: true, sticky: vec![("admin:session".into(), session)], hosts: vec![], downloads: None,
            });
            json!({ "ok": true, "panels": panels.as_array().map(|a| a.len()).unwrap_or(0) })
        }
        _ => return Ok(None),
    }))
}

pub fn send(b: &Arc<Backend>, ch: &str, _a: &[Value]) -> bool {
    match ch {
        // The website's news admin: somebody else's page, in a window with
        // nothing of ours in it.
        "admin:openApi" if b.mobile => { b.ui.open_url("https://rlscapi.muaves.com/admin"); true }
        "admin:openApi" => { b.ui.open_window(&crate::ui::Window {
            label: "news-admin".into(), url: "https://rlscapi.muaves.com/admin".into(), title: "Website News Admin".into(),
            size: (1100.0, 800.0), min_size: (700.0, 500.0), ours: false, sticky: vec![], hosts: vec![], downloads: None,
        }); true }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn labels() {
        assert_eq!(sub_label("My Server!!"), "my-server");
        assert_eq!(sub_label("--Ab_c--"), "ab-c");
    }
    #[test]
    fn skin_merge() {
        let png = format!("data:image/png;base64,iVBORw0KGgo{}", "A".repeat(80));
        let png = png.as_str();
        let a = json!({ "id": 1, "pixelHash": "h1", "base64": png, "addedAt": 10, "name": "mine" });
        let a2 = json!({ "id": 1, "pixelHash": "h1", "base64": png, "addedAt": 10, "updatedAt": 50, "name": "theirs", "mojangUrl": "u" });
        let c = json!({ "id": 3, "pixelHash": "h3", "base64": png, "addedAt": 30 });
        let mut gone = Map::new();
        gone.insert("h3".into(), json!(40));
        let out = merge_skin_lists(&[a], &[a2, c], &gone);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0]["name"], "theirs");
    }
}
