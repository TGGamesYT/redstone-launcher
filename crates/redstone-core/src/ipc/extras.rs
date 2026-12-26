//! Smaller channels: the credits, loader builds and support, restarting a
//! running instance, its LAN port, a Modrinth server page by address, the
//! plugins folder.

use super::{arg, s, Backend};
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

/// A game's chat line saying its world is open to LAN, with the port.
pub fn lan_port(line: &str) -> Option<u16> {
    if !line.to_uppercase().contains("[CHAT]") { return None; }
    if regex::Regex::new(r"<[^>]{1,32}>").unwrap().is_match(line) { return None; }
    if !regex::Regex::new(r"(?i)(open to LAN|hosted on port|port number is)").unwrap().is_match(line) { return None; }
    regex::Regex::new(r"(?i)(?:on port|port number is)\s*\[?\s*(\d{2,5})\b").unwrap().captures(line)?[1].parse().ok().filter(|p| *p > 0)
}

async fn server_page_by_ip(ip: &str) -> Option<Value> {
    let norm = |a: &str| a.trim().to_lowercase().split_whitespace().collect::<String>().trim_end_matches(":25565").to_string();
    let target = norm(ip);
    if target.is_empty() { return None; }
    let host = target.split(':').next().unwrap_or("").to_string();
    let url = format!("https://api.modrinth.com/v2/search?facets={}&limit=20&query={}", urlencoding::encode(r#"[["project_type:minecraft_java_server"]]"#), urlencoding::encode(&host));
    let hits = crate::http::get_json::<Value>(&url).await.ok()?["hits"].as_array().cloned().unwrap_or_default();
    let mut host_match = None;
    for h in hits {
        let slug = h["slug"].as_str().or(h["project_id"].as_str()).unwrap_or("").to_string();
        let Ok(full) = crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v3/project/{}", urlencoding::encode(&slug))).await else { continue };
        let Some(addr) = full.pointer("/minecraft_java_server/address").and_then(|v| v.as_str()) else { continue };
        let na = norm(addr);
        if na == target { return Some(h); }
        if host_match.is_none() && na.split(':').next() == Some(host.as_str()) { host_match = Some(h); }
    }
    host_match
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "credits:get" => {
            let token = b.settings()["gitGithubToken"].as_str().filter(|t| !t.is_empty()).map(String::from);
            let mut v = crate::credits::load(&b.paths.data.join("textures"), o["fresh"] == true, token.as_deref(), &b.heads).await;
            if let Some(m) = v.as_object_mut() { m.insert("success".into(), json!(true)); }
            v
        }
        "loader:versions" => match crate::loaders::builds(&s(&o["loader"]).to_lowercase(), &s(&o["gameVersion"])).await {
            Ok(v) => json!({ "success": true, "versions": v }),
            Err(e) => json!({ "success": false, "error": e.to_string(), "versions": [] }),
        },
        "loader:supported" => {
            let l = crate::loaders::supported(&s(&o["gameVersion"])).await;
            let offer: Vec<String> = l.as_object().into_iter().flatten().filter(|(_, v)| **v != false).map(|(k, _)| k.clone()).collect();
            let modded = offer.iter().any(|k| k != "vanilla");
            json!({ "success": true, "loaders": l, "offer": offer, "modded": modded })
        }
        "instance:relaunch" => {
            let id = s(&o["profileId"]);
            let mine: Vec<u32> = b.running.list.lock().iter().filter(|(i, _)| *i == id).map(|(_, p)| *p).collect();
            for pid in mine { crate::launch::stop(pid); }
            for _ in 0..50 {
                if !b.running.list.lock().iter().any(|(i, _)| *i == id) { break; }
                tokio::time::sleep(std::time::Duration::from_millis(200)).await;
            }
            if crate::profiles::get(&b.paths, &id).is_none() { return Ok(Some(json!({ "success": false, "error": "No such instance" }))); }
            let me = b.clone();
            let go = json!({ "profileId": id, "playerId": b.store.get("selectedPlayerId").unwrap_or(Value::Null) });
            tokio::spawn(async move { me.launch(go).await });
            json!({ "success": true })
        }
        "instance:lan-port" => json!({ "port": b.lan.lock().get(&s(&o["profileId"])).copied() }),
        "modrinth:findServerByIp" => server_page_by_ip(&s(&o["ip"])).await.unwrap_or(Value::Null),
        "plugins:openDir" => { let d = b.paths.data.join("plugins"); let _ = std::fs::create_dir_all(&d); json!(if b.ui.open_path(&d) { "" } else { "Could not open the folder" }) }
        _ => return Ok(None),
    }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn lan_lines() {
        assert_eq!(super::lan_port("[System] [CHAT] This world is now open to LAN. The port number is [6767]"), Some(6767));
        assert_eq!(super::lan_port("[CHAT] Local game hosted on port 61181"), Some(61181));
        assert_eq!(super::lan_port("[CHAT] <Steve> Local game hosted on port 1234"), None);
    }
}
