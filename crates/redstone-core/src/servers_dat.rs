//! An instance's multiplayer list (servers.dat), the options and servers
//! shared between instances (shared-config/), and asking a server how it is.

use crate::nbt;
use crate::paths::Paths;
use crate::profiles;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// The shortest servers.dat there can be; anything shorter was never finished.
const MIN: usize = 19;

pub fn read(file: &Path) -> Vec<Value> {
    let Ok(b) = std::fs::read(file) else { return vec![] };
    if b.len() < MIN { return vec![]; }
    nbt::parse(&b).ok().map(|(v, _, _)| nbt::simplify(&v)).and_then(|v| v["servers"].as_array().cloned()).unwrap_or_default()
}

pub fn write(file: &Path, list: &[Value]) -> anyhow::Result<()> {
    let items: Vec<Value> = list.iter().map(|s| {
        let mut m = serde_json::Map::new();
        let st = |v: &Value| match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() };
        m.insert("name".into(), json!({ "type": "string", "value": st(&s["name"]) }));
        m.insert("ip".into(), json!({ "type": "string", "value": st(&s["ip"]) }));
        if !s["icon"].is_null() && s["icon"] != "" { m.insert("icon".into(), json!({ "type": "string", "value": st(&s["icon"]) })); }
        let at = s["acceptTextures"].as_f64().map(|n| n != 0.0).unwrap_or(true);
        m.insert("acceptTextures".into(), json!({ "type": "byte", "value": at as i64 }));
        Value::Object(m)
    }).collect();
    let root = json!({ "type": "compound", "name": "", "value": { "servers": { "type": "list", "value": { "type": "compound", "value": items } } } });
    if let Some(d) = file.parent() { std::fs::create_dir_all(d)?; }
    let tmp = file.with_extension("dat.tmp");
    std::fs::write(&tmp, nbt::write(&root, "big")?)?;
    std::fs::rename(tmp, file)?;
    Ok(())
}

fn sig(list: &[Value]) -> String {
    serde_json::to_string(&list.iter().map(|s| json!([s["name"].as_str().unwrap_or(""), s["ip"].as_str().unwrap_or(""), s["icon"].as_str().unwrap_or(""),
        s["acceptTextures"].as_f64().map(|n| (n != 0.0) as i64).unwrap_or(1)])).collect::<Vec<_>>()).unwrap_or_default()
}

pub fn write_if_changed(file: &Path, list: &[Value]) -> anyhow::Result<bool> {
    if file.exists() && sig(&read(file)) == sig(list) { return Ok(false); }
    write(file, list)?;
    Ok(true)
}

pub fn key(s: &Value) -> String {
    format!("{}|{}", s["ip"].as_str().unwrap_or("").trim().to_lowercase(), s["name"].as_str().unwrap_or("").trim())
}

pub fn file_of(paths: &Paths, p: &Value) -> PathBuf { profiles::root_of(paths, p).join("servers.dat") }
pub fn shared_dir(paths: &Paths) -> PathBuf { paths.data.join("shared-config") }

/// The icon as servers.dat keeps it: bare base64.
pub fn normalize_icon(icon: &Value) -> Option<String> {
    let s = icon.as_str()?;
    if s.is_empty() { return None; }
    Some(regex::Regex::new(r"^data:image/\w+;base64,").unwrap().replace(s, "").into_owned())
}

// ── Shared options and servers ──

#[cfg(unix)]
fn same_file(a: &Path, b: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    match (std::fs::metadata(a), std::fs::metadata(b)) { (Ok(x), Ok(y)) => x.ino() == y.ino() && x.dev() == y.dev(), _ => false }
}
#[cfg(not(unix))]
fn same_file(a: &Path, b: &Path) -> bool {
    // Windows: hard links share a file index; compare contents and times as the best portable stand-in.
    match (std::fs::metadata(a), std::fs::metadata(b)) {
        (Ok(x), Ok(y)) => x.len() == y.len() && x.modified().ok() == y.modified().ok() && std::fs::read(a).ok() == std::fs::read(b).ok(),
        _ => false,
    }
}
pub fn is_same_file(a: &Path, b: &Path) -> bool { same_file(a, b) }

fn mtime(p: &Path) -> f64 { std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

/// Makes `target` the shared file (a hard link, or a copy where links fail),
/// keeping whichever of the two is newer.
pub fn relink(target: &Path, shared: &Path) -> &'static str {
    let r = (|| -> std::io::Result<&'static str> {
        if same_file(target, shared) { return Ok("linked"); }
        if target.exists() {
            if !shared.exists() || mtime(target) > mtime(shared) {
                if let Some(d) = shared.parent() { std::fs::create_dir_all(d)?; }
                std::fs::copy(target, shared)?;
            }
            std::fs::remove_file(target)?;
        }
        if !shared.exists() { return Ok("no-source"); }
        if let Some(d) = target.parent() { std::fs::create_dir_all(d)?; }
        Ok(if std::fs::hard_link(shared, target).is_ok() { "linked" } else { std::fs::copy(shared, target)?; "copied" })
    })();
    r.unwrap_or("failed")
}

fn owns_servers(p: &Value) -> bool { !p["modpack"].is_null() || !p["serverProjectId"].is_null() || !p["serverAddress"].is_null() }

fn merge_for(paths: &Paths, p: &Value, shared: &[Value]) -> (Vec<Value>, Vec<Value>, Vec<String>) {
    let file = file_of(paths, p);
    let current = read(&file);
    let recorded: Option<Vec<Value>> = p["ownServers"].as_array().cloned();
    let mut shared_keys: std::collections::HashSet<String> = shared.iter().map(key).collect();
    let own_keys: std::collections::HashSet<String> = recorded.as_ref().unwrap_or(&current).iter().map(key).collect();
    let last: std::collections::HashSet<String> = p["syncedServers"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let mut next = shared.to_vec();
    for s in &current {
        let k = key(s);
        if shared_keys.contains(&k) || own_keys.contains(&k) || last.contains(&k) { continue; }
        next.push(s.clone()); shared_keys.insert(k);
    }
    let own: Vec<Value> = current.iter().filter(|s| own_keys.contains(&key(s))).cloned().collect();
    let own_set: std::collections::HashSet<String> = own.iter().map(key).collect();
    let rest: Vec<Value> = next.iter().filter(|s| !own_set.contains(&key(s))).cloned().collect();
    let merged: Vec<Value> = if !p["serverProjectId"].is_null() || !p["serverAddress"].is_null() { own.iter().chain(rest.iter()).cloned().collect() } else { rest.iter().chain(own.iter()).cloned().collect() };
    let _ = write_if_changed(&file, &merged);
    (next, own, rest.iter().map(key).collect())
}

/// Puts the shared options.txt and servers.dat into every instance that takes
/// them; instances made from a server or a pack keep their own servers first.
pub fn apply(paths: &Paths, store: &crate::store::Store) -> Value {
    let on = |k: &str| store.get(k).and_then(|v| v.as_bool()).unwrap_or(false);
    let (opts, srvs) = (on("syncOptions"), on("syncServers"));
    if !opts && !srvs { return json!({ "success": true, "skipped": true }); }
    let mut list = profiles::load(paths);
    let dir = shared_dir(paths);
    let _ = std::fs::create_dir_all(&dir);
    let mut dirty = false;
    let skip = |p: &Value, flag: &str| p[flag].as_bool().unwrap_or(false) || p["installing"].as_bool().unwrap_or(false);
    if opts {
        let shared = dir.join("options.txt");
        for p in &list { if !skip(p, "noSyncOptions") { relink(&profiles::root_of(paths, p).join("options.txt"), &shared); } }
    }
    if srvs {
        let shared = dir.join("servers.dat");
        let mut shared_list = read(&shared);
        let at = mtime(&shared);
        let mut newest: Option<(PathBuf, f64)> = None;
        for p in &list {
            if skip(p, "noSyncServers") || owns_servers(p) { continue; }
            let f = file_of(paths, p);
            if !f.exists() || same_file(&f, &shared) { continue; }
            let m = mtime(&f);
            if m > at && newest.as_ref().map(|n| m > n.1).unwrap_or(true) { newest = Some((f, m)); }
        }
        if let Some((f, _)) = newest { shared_list = read(&f); }
        for p in list.iter_mut() {
            if skip(p, "noSyncServers") || !owns_servers(p) { continue; }
            let (next, own, _) = merge_for(paths, p, &shared_list);
            shared_list = next;
            let rec = json!(own.iter().map(|s| json!({ "name": s["name"], "ip": s["ip"] })).collect::<Vec<_>>());
            if p["ownServers"] != rec { p["ownServers"] = rec; dirty = true; }
        }
        let _ = write_if_changed(&shared, &shared_list);
        for p in &list { if !skip(p, "noSyncServers") && !owns_servers(p) { relink(&file_of(paths, p), &shared); } }
        for p in list.iter_mut() {
            if skip(p, "noSyncServers") || !owns_servers(p) { continue; }
            let (_, _, keys) = merge_for(paths, p, &shared_list);
            if p["syncedServers"] != json!(keys) { p["syncedServers"] = json!(keys); dirty = true; }
        }
    }
    if dirty { let _ = profiles::save(paths, &list); }
    json!({ "success": true })
}

// ── Asking a server how it is ──

pub fn split_host_port(addr: &str) -> (String, u16) {
    let s = addr.trim();
    let re = regex::Regex::new(r"^(\[[^\]]+\]|[^:]+)(?::(\d+))?$").unwrap();
    match re.captures(s) {
        Some(c) => (c[1].trim_start_matches('[').trim_end_matches(']').to_string(), c.get(2).and_then(|m| m.as_str().parse().ok()).unwrap_or(25565)),
        None => (s.to_string(), 25565),
    }
}

pub fn is_local(host: &str) -> bool {
    let h = host.to_lowercase();
    if h == "localhost" || h.ends_with(".local") || h.ends_with(".localhost") || h.starts_with("127.") || h == "0.0.0.0" || h == "::1"
        || h.starts_with("10.") || h.starts_with("192.168.") || h.starts_with("169.254.") { return true; }
    if let Some(c) = regex::Regex::new(r"^172\.(\d+)\.").unwrap().captures(&h) { if let Ok(o) = c[1].parse::<u8>() { return (16..=31).contains(&o); } }
    false
}

fn varint(mut n: u32, out: &mut Vec<u8>) { loop { let mut b = (n & 0x7f) as u8; n >>= 7; if n != 0 { b |= 0x80; } out.push(b); if n == 0 { break; } } }

/// The server list ping: handshake for status, then the status JSON.
pub async fn ping(host: &str, port: u16, say_host: Option<&str>) -> Option<Value> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let fut = async {
        let mut s = tokio::net::TcpStream::connect((host, port)).await.ok()?;
        let mut body = vec![0u8];
        varint(765, &mut body);
        let h = say_host.unwrap_or(host).as_bytes();
        varint(h.len() as u32, &mut body); body.extend_from_slice(h);
        body.extend_from_slice(&port.to_be_bytes());
        varint(1, &mut body);
        let mut pkt = vec![]; varint(body.len() as u32, &mut pkt); pkt.extend(body);
        pkt.extend([1u8, 0u8]);
        s.write_all(&pkt).await.ok()?;
        let mut buf = vec![];
        let mut chunk = [0u8; 8192];
        loop {
            let n = s.read(&mut chunk).await.ok()?;
            if n == 0 { return None; }
            buf.extend_from_slice(&chunk[..n]);
            let rd = |b: &[u8], off: usize| -> Option<(u32, usize)> {
                let (mut v, mut sh, mut p) = (0u32, 0, off);
                while p < b.len() { let x = b[p]; p += 1; v |= ((x & 0x7f) as u32) << sh; if x & 0x80 == 0 { return Some((v, p - off)); } sh += 7; if sh > 35 { return None; } }
                None
            };
            let Some((len, a)) = rd(&buf, 0) else { continue };
            if buf.len() < a + len as usize { continue; }
            let (_, b2) = rd(&buf, a)?;
            let (sl, c) = rd(&buf, a + b2)?;
            let start = a + b2 + c;
            return serde_json::from_slice(buf.get(start..start + sl as usize)?).ok();
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(4), fut).await.ok().flatten()
}

/// `get-server-status`: the game's own ping (after its SRV record), and the
/// public mcsrvstat.us lookup when that fails for a server on the internet.
pub async fn status(ip: &str) -> Value {
    if ip.is_empty() { return json!({ "online": false }); }
    let (mut host, mut port) = split_host_port(ip);
    let mut say = None;
    let explicit = regex::Regex::new(r":\d+$").unwrap().is_match(ip.trim());
    let literal = regex::Regex::new(r"^\d+\.\d+\.\d+\.\d+$").unwrap().is_match(&host) || host.contains(':');
    if !explicit && !is_local(&host) && !literal {
        if let Ok(r) = hickory_resolver::TokioAsyncResolver::tokio_from_system_conf() {
            if let Ok(srv) = r.srv_lookup(format!("_minecraft._tcp.{host}")).await {
                if let Some(rec) = srv.iter().next() {
                    host = rec.target().to_utf8().trim_end_matches('.').to_string();
                    port = rec.port();
                    say = Some(format!("{host}."));
                }
            }
        }
    }
    if let Some(d) = ping(&host, port, say.as_deref()).await {
        return json!({ "online": true, "motd": d["description"], "players": if d["players"].is_object() { json!({ "online": d["players"]["online"], "max": d["players"]["max"] }) } else { Value::Null },
            "version": d["version"]["name"], "icon": d["favicon"] });
    }
    if is_local(&host) { return json!({ "online": false }); }
    match crate::http::get_json::<Value>(&format!("https://api.mcsrvstat.us/3/{}", url::form_urlencoded::byte_serialize(ip.as_bytes()).collect::<String>())).await {
        Ok(d) => {
            let join = |k: &str| d["motd"][k].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).collect::<Vec<_>>().join("\n").trim().to_string()).filter(|s| !s.is_empty());
            json!({ "online": d["online"].as_bool().unwrap_or(false), "motd": join("raw").or(join("clean")),
                "players": if d["players"].is_object() { json!({ "online": d["players"]["online"], "max": d["players"]["max"] }) } else { Value::Null },
                "version": d["version"], "icon": d["icon"] })
        }
        Err(_) => json!({ "online": false }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn servers_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("servers.dat");
        write(&f, &[json!({ "name": "A", "ip": "a.net", "icon": "AAA" }), json!({ "name": "B", "ip": "b.net", "acceptTextures": 0 })]).unwrap();
        let l = read(&f);
        assert_eq!((l[0]["ip"].as_str(), l[0]["icon"].as_str(), l[1]["acceptTextures"].as_i64()), (Some("a.net"), Some("AAA"), Some(0)));
        assert!(!write_if_changed(&f, &l).unwrap());
        assert_eq!(split_host_port("[::1]:25570"), ("::1".into(), 25570));
        assert!(is_local("172.20.1.1") && !is_local("172.40.1.1"));
    }
}
