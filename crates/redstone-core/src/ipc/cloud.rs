//! Cloud sync channels (cloud:*): signing in to Google, the kinds kept in
//! step (settings, themes, server list, accounts, skins), instances and
//! worlds pushed and pulled, who has a world open, and syncing every five
//! minutes when asked to. The work is in crate::cloud; this is cloud.js's
//! service and main.js's channels.

use super::{arg, s, Backend};
use crate::cloud::{self as cl, Syncer};
use anyhow::{anyhow, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::sync::{Arc, Weak};

#[derive(Default)]
pub struct State {
    syncer: std::sync::OnceLock<Arc<Syncer>>,
    access: Mutex<Option<(String, i64, Option<String>)>>,
    relay_half: Mutex<Option<String>>,
    legacy_half: Mutex<Option<String>>,
    client: Mutex<Option<cl::Client>>,
    one_at_a_time: tokio::sync::Mutex<()>,
    auto: Mutex<Option<tokio::task::JoinHandle<()>>>,
    told: Mutex<std::collections::HashSet<String>>,
}

const KINDS: [(&str, &str); 5] = [("settings", "Settings"), ("themes", "Themes"), ("accounts", "Accounts"), ("servers", "Server list"), ("skins", "Skins")];

fn setting(b: &Backend, k: &str) -> Value { b.store.get(k).unwrap_or(Value::Null) }
fn verify(b: &Backend) -> bool { b.settings()["relayVerifyTls"] != false }

/// One call to the relay's cloud side, as main.js's relayCall.
async fn relay_call(b: &Backend, req: Value) -> Value {
    if req["op"] == "config" {
        let kept = setting(b, "cloudGoogleClient");
        if kept["clientId"].is_string() { let mut k = kept; k["ok"] = json!(true); return k; }
        if let Ok(r) = crate::relay::cloud_config_anonymous(&json!({ "op": "config" }), verify(b)).await {
            if r["ok"] == true && r["clientId"].is_string() {
                let _ = b.store.set("cloudGoogleClient", json!({ "clientId": r["clientId"], "clientSecret": r["clientSecret"].as_str().unwrap_or("") }));
                return r;
            }
        }
    }
    if req["op"] == "secret-google" {
        return crate::relay::cloud_config_anonymous(&req, verify(b)).await.unwrap_or_else(|e| json!({ "ok": false, "error": format!("The relay could not give the Google-tied key: {e}") }));
    }
    let r = super::relay::cloud_call(b, req.clone()).await;
    if req["op"] == "config" && r["ok"] == true && r["clientId"].is_string() {
        let _ = b.store.set("cloudGoogleClient", json!({ "clientId": r["clientId"], "clientSecret": r["clientSecret"].as_str().unwrap_or("") }));
    }
    r
}

async fn client(b: &Backend) -> Result<cl::Client> {
    if let Some(c) = b.cloud.client.lock().clone() { return Ok(c); }
    let r = relay_call(b, json!({ "op": "config" })).await;
    if r["ok"] != true { return Err(anyhow!(r["error"].as_str().unwrap_or("Could not ask the relay about Google sign-in.").to_string())); }
    let c = cl::Client { id: s(&r["clientId"]), secret: s(&r["clientSecret"]) };
    *b.cloud.client.lock() = Some(c.clone());
    Ok(c)
}

async fn token(b: &Backend) -> Result<String> {
    let saved = setting(b, "cloudGoogle");
    let Some(rt) = saved["refreshToken"].as_str() else { return Err(anyhow!("Not signed in to Google.")) };
    if let Some((t, until, _)) = b.cloud.access.lock().clone() { if until > crate::profiles::now_ms() + 60_000 { return Ok(t); } }
    let r = cl::refresh(&client(b).await?, rt).await?;
    *b.cloud.access.lock() = Some((r.access.clone(), r.expires_at, r.id_token));
    Ok(r.access)
}

async fn relay_half(b: &Backend) -> Result<String> {
    if let Some(h) = b.cloud.relay_half.lock().clone() { return Ok(h); }
    token(b).await?;
    let Some(id_token) = b.cloud.access.lock().as_ref().and_then(|a| a.2.clone()) else {
        return Err(anyhow!("Sign in to Google again in Settings, so the relay can tell which Google account this is."));
    };
    let r = relay_call(b, json!({ "op": "secret-google", "idToken": id_token })).await;
    let h = r["half"].as_str().filter(|_| r["ok"] == true).map(String::from).ok_or_else(|| anyhow!(r["error"].as_str().unwrap_or("Could not get the key for your synced accounts from the relay.").to_string()))?;
    *b.cloud.relay_half.lock() = Some(h.clone());
    Ok(h)
}
async fn legacy_half(b: &Backend) -> Result<String> {
    if let Some(h) = b.cloud.legacy_half.lock().clone() { return Ok(h); }
    let r = relay_call(b, json!({ "op": "secret" })).await;
    let h = r["half"].as_str().filter(|_| r["ok"] == true).map(String::from).ok_or_else(|| anyhow!(r["error"].as_str().unwrap_or("No Minecraft account to open the older accounts file with.").to_string()))?;
    *b.cloud.legacy_half.lock() = Some(h.clone());
    Ok(h)
}
fn forget_halves(b: &Backend) { *b.cloud.relay_half.lock() = None; *b.cloud.legacy_half.lock() = None; }

fn device(b: &Backend) -> (String, String) {
    let mut id = s(&setting(b, "cloudDeviceId"));
    if id.len() != 32 || !id.chars().all(|c| c.is_ascii_hexdigit()) { id = hex::encode(uuid::Uuid::new_v4().as_bytes()); let _ = b.store.set("cloudDeviceId", json!(id)); }
    let mut name = s(&setting(b, "cloudDeviceName"));
    if name.is_empty() { name = cl::host_name(); let _ = b.store.set("cloudDeviceName", json!(name)); }
    (id, name)
}

/// A synced world being played is claimed while the game runs, so another
/// computer is warned (renewed every two minutes), and given back after.
pub(crate) async fn world_claim(b: &Arc<Backend>, instance: &str, world: &str, give: bool) {
    if setting(b, "cloudGoogle").is_null() { return; }
    let key = format!("{instance}:{world}");
    let _ = if give { syncer(b).lock_give(&key).await } else { syncer(b).lock_take(&key, world).await };
}

fn syncer(b: &Arc<Backend>) -> Arc<Syncer> {
    b.cloud.syncer.get_or_init(|| {
        let w: Weak<Backend> = Arc::downgrade(b);
        let (w1, w2, w3) = (w.clone(), w.clone(), w);
        let tok: cl::TokenFn = Arc::new(move || { let w = w1.clone(); Box::pin(async move { let b = w.upgrade().ok_or_else(|| anyhow!("closing"))?; token(&b).await }) });
        let rh: cl::HalfFn = Arc::new(move || { let w = w2.clone(); Box::pin(async move { let b = w.upgrade().ok_or_else(|| anyhow!("closing"))?; relay_half(&b).await }) });
        let lh: cl::HalfFn = Arc::new(move || { let w = w3.clone(); Box::pin(async move { let b = w.upgrade().ok_or_else(|| anyhow!("closing"))?; legacy_half(&b).await }) });
        let (id, name) = device(b);
        Arc::new(Syncer::new(Arc::new(cl::Drive::new(tok)), rh, lh, id, name))
    }).clone()
}

// ── the kinds ──────────────────────────────────────────────────────────────

fn read_kind(b: &Backend, kind: &str) -> Option<Value> {
    match kind {
        "settings" => Some(cl::settings_for(&b.store.all())),
        "themes" => Some(Value::Array(crate::themes::load(&b.paths.data))),
        "accounts" => Some(cl::accounts_for(&crate::accounts::load(&b.paths))),
        "servers" => Some(Value::Array(crate::servers_dat::read(&crate::servers_dat::shared_dir(&b.paths).join("servers.dat")))),
        "skins" => Some(Value::Object(crate::skinlib::load(&b.paths.data))),
        _ => None,
    }
}

fn write_kind(b: &Backend, kind: &str, v: Value) {
    match kind {
        "settings" => {
            let set = cl::settings_to_apply(&v);
            for (k, x) in &set { let _ = b.store.set(k, x.clone()); }
            if !set.is_empty() { b.emit.emit("settings-updated", b.settings()); }
        }
        "themes" => {
            let list = cl::merge_themes(&crate::themes::load(&b.paths.data), v.as_array().map(|a| a.as_slice()).unwrap_or(&[]));
            crate::themes::save(&b.paths.data, &list);
            b.emit.emit("themes-updated", Value::Array(list));
        }
        "accounts" => {
            let (players, folded) = cl::merge_accounts(&crate::accounts::load(&b.paths), v.as_array().map(|a| a.as_slice()).unwrap_or(&[]));
            let _ = crate::accounts::save(&b.paths, &players);
            if let Some(sel) = b.store.get("selectedPlayerId") { if let Some(to) = folded.get(&s(&sel)) { let _ = b.store.set("selectedPlayerId", to.clone()); b.emit.emit("selected-player-changed", to.clone()); } }
            let mut skins = b.heads.cracked();
            let mut moved = false;
            if let Some(m) = skins.as_object_mut() {
                for (from, to) in &folded {
                    let to = s(to);
                    if let Some(x) = m.get(from).cloned() { if !m.contains_key(&to) { m.insert(to, x); } m.remove(from); moved = true; }
                }
            }
            if moved { let _ = b.heads.set_cracked(&skins); }
            b.emit.emit("players-updated", Value::Array(players));
        }
        "servers" => {
            let file = crate::servers_dat::shared_dir(&b.paths).join("servers.dat");
            let mut here = crate::servers_dat::read(&file);
            for e in v.as_array().into_iter().flatten() {
                let key = |x: &Value| format!("{}\u{0}{}", s(&x["ip"]), s(&x["name"]));
                if !here.iter().any(|h| key(h) == key(e)) { here.push(e.clone()); }
            }
            let _ = std::fs::create_dir_all(file.parent().unwrap());
            let _ = crate::servers_dat::write(&file, &here);
        }
        "skins" => {
            let lib = cl::merge_skins(&Value::Object(crate::skinlib::load(&b.paths.data)), &v);
            if let Value::Object(mut m) = lib { let _ = crate::skinlib::save(&b.paths.data, &mut m); }
            b.emit.emit("skins-updated", json!({ "from": "cloud" }));
        }
        _ => {}
    }
}

fn agreed(b: &Backend, key: &str) -> Value { setting(b, "cloudAgreed")[key].clone() }
fn agree(b: &Backend, key: &str, v: Value) { let mut a = setting(b, "cloudAgreed"); if !a.is_object() { a = json!({}); } a[key] = v; let _ = b.store.set("cloudAgreed", a); }
fn forget(b: &Backend, key: &str) { let mut a = setting(b, "cloudAgreed"); if let Some(m) = a.as_object_mut() { m.remove(key); } let _ = b.store.set("cloudAgreed", a); }
fn kinds(b: &Backend) -> Value { let k = setting(b, "cloudKinds"); if k.is_object() { k } else { json!({}) } }
fn set_kind(b: &Backend, kind: &str, on: bool) -> Value { let mut k = kinds(b); k[kind] = json!(on); let _ = b.store.set("cloudKinds", k.clone()); k }

async fn push(b: &Arc<Backend>, kind: &str, id: Option<&str>, bytes: &[u8], name: &str) -> Result<Value> {
    let key = cl::key_of(kind, id);
    let base = agreed(b, &key);
    let r = syncer(b).push(kind, id, bytes, Some(name), Some(&base)).await?;
    if r["ok"] == true { agree(b, &key, json!({ "version": r["version"], "hash": r["hash"] })); }
    forget_halves(b);
    Ok(r)
}
async fn push_over(b: &Arc<Backend>, kind: &str, bytes: &[u8], name: &str) -> Result<Value> {
    let sy = syncer(b);
    let m = sy.read_manifest().await?;
    let base = json!(m["items"][kind]["version"].as_i64().unwrap_or(0));
    let r = sy.push(kind, None, bytes, Some(name), Some(&base)).await?;
    if r["ok"] == true { agree(b, kind, json!({ "version": r["version"], "hash": r["hash"] })); }
    forget_halves(b);
    Ok(r)
}
async fn pull(b: &Arc<Backend>, kind: &str, id: Option<&str>) -> Result<std::result::Result<(Vec<u8>, bool), Value>> {
    let key = cl::key_of(kind, id);
    let r = syncer(b).pull(kind, id).await?;
    forget_halves(b);
    Ok(match r {
        Ok((bytes, version, _, legacy)) => { agree(b, &key, json!({ "version": version, "hash": cl::sha256_hex(&bytes) })); Ok((bytes, legacy)) }
        Err(v) => Err(v),
    })
}

async fn reseal_if_old(b: &Arc<Backend>, kind: &str, legacy: Option<bool>) {
    let r: Result<()> = async {
        match legacy { Some(false) => return Ok(()), None => if !syncer(b).on_old_key(kind).await? { return Ok(()); }, _ => {} }
        relay_half(b).await?;
        let Some(mine) = read_kind(b, kind) else { return Ok(()) };
        push_over(b, kind, &serde_json::to_vec(&mine)?, KINDS.iter().find(|k| k.0 == kind).map(|k| k.1).unwrap_or(kind)).await?;
        Ok(())
    }.await;
    let _ = r;
}

async fn sync_now(b: &Arc<Backend>, only: Option<&str>) -> Value {
    let _g = b.cloud.one_at_a_time.lock().await;
    let want = kinds(b);
    let mut out = vec![];
    for (kind, label) in KINDS {
        if only.map(|o| o != kind).unwrap_or(false) || want[kind] != true { continue; }
        let r: Result<Value> = async {
            let Some(mine) = read_kind(b, kind) else { return Ok(json!({ "kind": kind, "did": "nothing", "why": "there is nothing here to sync yet" })) };
            let bytes = serde_json::to_vec(&mine)?;
            let m = syncer(b).read_manifest().await?;
            let plan = Syncer::compare(Some(&cl::sha256_hex(&bytes)), &m["items"][kind], &agreed(b, kind));
            Ok(match plan["do"].as_str().unwrap_or("") {
                "push" => { let r = push(b, kind, None, &bytes, label).await?; json!({ "kind": kind, "did": if r["ok"] == true { "pushed" } else { "conflict" }, "why": if r["why"].is_null() { plan["why"].clone() } else { r["why"].clone() }, "version": r["version"] }) }
                "pull" => match pull(b, kind, None).await? {
                    Ok((bytes, legacy)) => { write_kind(b, kind, serde_json::from_slice(&bytes)?); reseal_if_old(b, kind, Some(legacy)).await; json!({ "kind": kind, "did": "pulled", "why": plan["why"], "first": plan["first"] == true }) }
                    Err(v) => json!({ "kind": kind, "did": "nothing", "why": if v["inManifest"] == true { "it is missing from the Drive" } else { "there is nothing to take" } }),
                },
                d => { if d == "nothing" { reseal_if_old(b, kind, None).await; } json!({ "kind": kind, "did": d, "why": plan["why"], "mine": plan["mine"], "theirs": plan["theirs"] }) }
            })
        }.await;
        out.push(r.unwrap_or_else(|e| json!({ "kind": kind, "did": "failed", "why": e.to_string(), "signedOut": cl::signed_out(&e) })));
    }
    forget_halves(b);
    let _ = b.store.set("cloudLastSync", json!(crate::profiles::now_ms()));
    json!({ "ok": true, "results": out, "at": crate::profiles::now_ms() })
}

async fn status(b: &Arc<Backend>) -> Value {
    let (id, name) = device(b);
    let saved = setting(b, "cloudGoogle");
    if saved.is_null() { return json!({ "ok": true, "signedIn": false, "device": { "id": id, "name": name } }); }
    let mut out = json!({ "ok": true, "signedIn": true, "email": saved["email"], "device": { "id": id, "name": name }, "kinds": kinds(b), "auto": setting(b, "cloudAutoSync") == true });
    let sy = syncer(b);
    match async { Ok::<_, anyhow::Error>((sy.drive.room().await?, sy.list().await?)) }.await {
        Ok((room, items)) => { out["room"] = room; out["items"] = json!(items); }
        Err(e) => { out["error"] = json!(e.to_string()); out["signedOut"] = json!(cl::signed_out(&e)); }
    }
    out
}

async fn sign_in(b: &Arc<Backend>) -> Result<Value> {
    let c = client(b).await?;
    let ui = b.ui.clone();
    let (t, email) = cl::sign_in(&c, move |u| ui.open_url(u)).await?;
    b.store.set("cloudGoogle", json!({ "refreshToken": t.refresh, "email": email, "at": crate::profiles::now_ms() }))?;
    *b.cloud.access.lock() = Some((t.access, t.expires_at, t.id_token));
    // A Drive that already has things in it (signed in on another computer
    // first) turns those on here, and takes them.
    let mut turned_on = vec![];
    let mut first = Value::Null;
    if !kinds(b).as_object().unwrap().values().any(|v| v == true) {
        if let Ok(m) = syncer(b).read_manifest().await {
            for (k, _) in KINDS {
                if m["items"][k].is_null() { continue; }
                if k == "accounts" && relay_half(b).await.is_err() && legacy_half(b).await.is_err() { continue; }
                set_kind(b, k, true);
                turned_on.push(k);
            }
            if !turned_on.is_empty() { first = sync_now(b, None).await; }
        }
    }
    Ok(json!({ "ok": true, "email": email, "turnedOn": turned_on, "firstSync": first }))
}

fn profile_of(b: &Backend, id: &str) -> Result<Value> { crate::profiles::get(&b.paths, id).ok_or_else(|| anyhow!("No such instance.")) }
fn instance_dir(b: &Backend, id: &str) -> std::path::PathBuf {
    crate::profiles::get(&b.paths, id).map(|p| crate::profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.clients().join(id))
}
fn list_worlds(b: &Backend, id: &str) -> Vec<String> {
    let saves = instance_dir(b, id).join("saves");
    let mut v: Vec<String> = std::fs::read_dir(&saves).map(|r| r.flatten().filter(|e| e.path().join("level.dat").exists()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default();
    v.sort();
    v
}

async fn push_world(b: &Arc<Backend>, iid: &str, world: &str) -> Result<Value> {
    let dir = crate::paths::inside(&instance_dir(b, iid).join("saves"), world).ok_or_else(|| anyhow!("That is not a world."))?;
    let (d2, w2) = (dir.clone(), world.to_string());
    let bytes = tokio::task::spawn_blocking(move || cl::pack_world(&d2, &w2)).await??;
    push(b, "worlds", Some(&format!("{iid}:{world}")), &bytes, world).await
}
async fn pull_world(b: &Arc<Backend>, iid: &str, world: &str, into: &str, as_: &str) -> Result<Value> {
    match pull(b, "worlds", Some(&format!("{iid}:{world}"))).await? {
        Err(v) => Ok(v),
        Ok((bytes, _)) => {
            let dir = crate::paths::inside(&instance_dir(b, into).join("saves"), if as_.is_empty() { world } else { as_ }).ok_or_else(|| anyhow!("That is not a world."))?;
            Ok(tokio::task::spawn_blocking(move || cl::unpack_world(&bytes, &dir)).await??)
        }
    }
}

async fn instance_parts(b: &Arc<Backend>, id: &str) -> Result<Value> {
    let p = profile_of(b, id)?;
    let plain = cl::pack_instance(&p, &instance_dir(b, id), &|_| false, &[]);
    let files = plain["files"].as_array().cloned().unwrap_or_default();
    let known = if files.is_empty() { vec![] } else { cl::knows_files(&files).await };
    let loose: Vec<Value> = files.iter().enumerate().filter(|(i, _)| !known.get(*i).copied().unwrap_or(false)).map(|(_, f)| json!({ "path": f["path"], "size": f["size"] })).collect();
    let loose_bytes: u64 = loose.iter().map(|f| f["size"].as_u64().unwrap_or(0)).sum();
    Ok(json!({ "name": p["name"], "describe": cl::describe(&plain), "worlds": list_worlds(b, id), "loose": loose, "looseBytes": loose_bytes }))
}

async fn push_instance(b: &Arc<Backend>, id: &str, worlds: Vec<String>, loose: bool) -> Result<Value> {
    let p = profile_of(b, id)?;
    let dir = instance_dir(b, id);
    let mut cannot: Vec<String> = vec![];
    if loose {
        let plain = cl::pack_instance(&p, &dir, &|_| false, &[]);
        let files = plain["files"].as_array().cloned().unwrap_or_default();
        let known = cl::knows_files(&files).await;
        cannot = files.iter().enumerate().filter(|(i, _)| !known.get(*i).copied().unwrap_or(false)).map(|(_, f)| s(&f["path"])).collect();
    }
    let pack = cl::pack_instance(&p, &dir, &|e| cannot.contains(&s(&e["path"])), &worlds);
    let mut r = push(b, "instances", Some(id), &serde_json::to_vec(&pack)?, &s(&p["name"])).await?;
    r["describe"] = cl::describe(&pack);
    if r["ok"] != true { return Ok(r); }
    let (mut sent, mut failed) = (vec![], vec![]);
    for w in pack["worlds"].as_array().cloned().unwrap_or_default() {
        let w = s(&w);
        match push_world(b, id, &w).await { Ok(x) if x["ok"] == true => sent.push(w), Ok(x) => failed.push(json!({ "world": w, "why": x["why"] })), Err(e) => failed.push(json!({ "world": w, "why": e.to_string() })) }
    }
    r["worlds"] = json!({ "sent": sent, "failed": failed });
    Ok(r)
}

async fn pull_instance(b: &Arc<Backend>, id: &str, into: Option<String>, worlds: Option<Vec<String>>) -> Result<Value> {
    let (bytes, _) = match pull(b, "instances", Some(id)).await? { Ok(x) => x, Err(v) => return Ok(v) };
    let pack: Value = serde_json::from_slice(&bytes)?;
    let target = into.unwrap_or_else(|| id.to_string());
    let mut out = cl::unpack_instance(&pack, &instance_dir(b, &target)).await?;
    if out["ok"] != true { return Ok(out); }
    let want = worlds.unwrap_or_else(|| pack["worlds"].as_array().into_iter().flatten().map(s).collect());
    let (mut got, mut missing) = (vec![], vec![]);
    for w in want {
        match pull_world(b, id, &w, &target, "").await { Ok(x) if x["ok"] != false => got.push(w), Ok(x) => missing.push(json!({ "world": w, "why": x["why"] })), Err(e) => missing.push(json!({ "world": w, "why": e.to_string() })) }
    }
    out["worlds"] = json!({ "got": got, "missing": missing });
    Ok(out)
}

pub fn startup(b: &Arc<Backend>) { if setting(b, "cloudAutoSync") == true { auto_start(b, true); } }

fn auto_start(b: &Arc<Backend>, delayed: bool) {
    if b.cloud.auto.lock().is_some() { return; }
    let w = Arc::downgrade(b);
    let h = tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(if delayed { 20 } else { 0 })).await;
        loop {
            let Some(b) = w.upgrade() else { return };
            if setting(&b, "cloudAutoSync") == true && !setting(&b, "cloudGoogle").is_null() {
                let r = sync_now(&b, None).await;
                let stuck: Vec<Value> = r["results"].as_array().into_iter().flatten().filter(|x| x["did"] == "conflict").cloned().collect();
                for c in &stuck {
                    let key = format!("cloud-conflict:{}", s(&c["kind"]));
                    if b.cloud.told.lock().insert(key) { b.emit.emit("cloud-conflict", json!({ "kind": c["kind"], "why": c["why"] })); }
                }
                if stuck.is_empty() { b.cloud.told.lock().clear(); }
            }
            drop(b);
            tokio::time::sleep(std::time::Duration::from_secs(300)).await;
        }
    });
    *b.cloud.auto.lock() = Some(h);
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    if !ch.starts_with("cloud:") { return Ok(None); }
    let o = arg(a, 0);
    let said = |e: anyhow::Error| json!({ "ok": false, "error": e.to_string(), "signedOut": cl::signed_out(&e) });
    let r: Result<Value> = async { Ok(match ch {
        "cloud:status" => status(b).await,
        "cloud:signIn" => sign_in(b).await?,
        "cloud:signOut" => {
            if o["andRemove"] == true { let _ = syncer(b).unsync_all().await; }
            if let Some(rt) = setting(b, "cloudGoogle")["refreshToken"].as_str() { cl::revoke(rt).await; }
            b.store.delete("cloudGoogle")?;
            b.store.set("cloudAgreed", json!({}))?;
            *b.cloud.access.lock() = None;
            forget_halves(b);
            syncer(b).reset().await;
            json!({ "ok": true })
        }
        "cloud:setAuto" => {
            let on = o["on"] == true;
            b.store.set("cloudAutoSync", json!(on))?;
            if on { auto_start(b, false); } else if let Some(h) = b.cloud.auto.lock().take() { h.abort(); }
            json!({ "ok": true, "auto": on })
        }
        "cloud:setKind" => json!({ "ok": true, "kinds": set_kind(b, &s(&o["kind"]), o["on"] == true) }),
        "cloud:list" => json!({ "ok": true, "items": syncer(b).list().await? }),
        "cloud:unsync" => {
            let (kind, id) = (s(&o["kind"]), o["id"].as_str().filter(|x| !x.is_empty()).map(String::from));
            let r = syncer(b).unsync(&kind, id.as_deref()).await?;
            forget(b, &cl::key_of(&kind, id.as_deref()));
            r
        }
        "cloud:unsyncAll" => { let r = syncer(b).unsync_all().await?; b.store.set("cloudAgreed", json!({}))?; r }
        "cloud:syncNow" => sync_now(b, o["only"].as_str()).await,
        "cloud:resolve" => {
            let kind = s(&o["kind"]);
            let Some((_, label)) = KINDS.iter().find(|k| k.0 == kind) else { return Err(anyhow!("Nothing called {kind} is synced.")) };
            let _g = b.cloud.one_at_a_time.lock().await;
            if o["keep"] == "mine" {
                match read_kind(b, &kind) { Some(m) => push_over(b, &kind, &serde_json::to_vec(&m)?, label).await?, None => json!({ "ok": false, "why": "there is nothing here to send" }) }
            } else {
                match pull(b, &kind, None).await? {
                    Ok((bytes, legacy)) => { write_kind(b, &kind, serde_json::from_slice(&bytes)?); reseal_if_old(b, &kind, Some(legacy)).await; json!({ "ok": true }) }
                    Err(_) => json!({ "ok": false, "why": "there is nothing in the Drive to take" }),
                }
            }
        }
        "cloud:instances" => {
            let profiles = crate::profiles::load(&b.paths);
            let items = syncer(b).list().await.unwrap_or_default();
            let up: Vec<Value> = items.into_iter().filter(|i| i["kind"] == "instances").collect();
            let find = |id: &str| up.iter().find(|i| s(&i["id"]) == id).cloned();
            json!({ "ok": true,
                "instances": profiles.iter().map(|p| json!({ "id": p["id"], "name": p["name"], "version": p["version"], "loader": p["loader"], "synced": find(&s(&p["id"])) })).collect::<Vec<_>>(),
                "elsewhere": up.iter().filter(|i| !profiles.iter().any(|p| s(&p["id"]) == s(&i["id"]))).cloned().collect::<Vec<_>>() })
        }
        "cloud:previewInstance" => { let id = s(&o["id"]); let p = profile_of(b, &id)?; json!({ "ok": true, "pack": cl::describe(&cl::pack_instance(&p, &instance_dir(b, &id), &|_| false, &[])) }) }
        "cloud:instanceParts" => json!({ "ok": true, "parts": instance_parts(b, &s(&o["id"])).await? }),
        "cloud:pushInstance" => push_instance(b, &s(&o["id"]), o["worlds"].as_array().into_iter().flatten().map(s).collect(), o["loose"] == true).await?,
        "cloud:pullInstance" => pull_instance(b, &s(&o["id"]), o["intoId"].as_str().filter(|x| !x.is_empty()).map(String::from).or(o["intoId"].as_i64().map(|x| x.to_string())),
            o["worlds"].as_array().map(|a| a.iter().map(s).collect())).await?,
        "cloud:pushWorld" => push_world(b, &s(&o["instanceId"]), &s(&o["world"])).await?,
        "cloud:pullWorld" => { let iid = s(&o["instanceId"]); let into = o["intoId"].as_str().filter(|x| !x.is_empty()).map(String::from).unwrap_or(iid.clone()); pull_world(b, &iid, &s(&o["world"]), &into, &s(&o["as"])).await? }
        "cloud:worlds" => {
            let mut w: Vec<Value> = syncer(b).list().await?.into_iter().filter(|i| s(&i["key"]).starts_with("worlds/")).map(|i| {
                let rest = s(&i["key"])["worlds/".len()..].to_string();
                let (iid, world) = rest.split_once(':').map(|(x, y)| (x.to_string(), y.to_string())).unwrap_or((String::new(), rest.clone()));
                json!({ "key": i["key"], "instanceId": iid, "world": world, "name": i["name"], "size": i["size"].as_u64().unwrap_or(0), "at": i["at"].as_i64().unwrap_or(0), "deviceName": i["deviceName"], "deviceId": i["deviceId"] })
            }).collect();
            w.sort_by_key(|x| std::cmp::Reverse(x["at"].as_i64().unwrap_or(0)));
            json!({ "ok": true, "worlds": w })
        }
        "cloud:worldsOpen" => json!({ "ok": true, "open": syncer(b).lock_all().await? }),
        "cloud:openingWorld" => syncer(b).lock_take(&format!("{}:{}", s(&o["instanceId"]), s(&o["world"])), &s(&o["world"])).await?,
        "cloud:closedWorld" => syncer(b).lock_give(&format!("{}:{}", s(&o["instanceId"]), s(&o["world"]))).await?,
        _ => return Ok(Value::Null),
    }) }.await;
    Ok(Some(match r { Ok(Value::Null) => return Ok(None), Ok(v) => v, Err(e) => said(e) }))
}
