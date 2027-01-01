//! The shell's channels: the first-run pages, the EULA, drafts, settings,
//! notifications, restarting, and where the shell should go next.

use super::{arg, s, Backend};
use crate::accounts;
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

fn notes_file(b: &Backend) -> std::path::PathBuf { b.paths.data.join("notifications.json") }
fn dismissals_file(b: &Backend) -> std::path::PathBuf { b.paths.data.join("notification-dismissals.json") }
fn read_json(f: &std::path::Path, d: Value) -> Value { std::fs::read_to_string(f).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or(d) }
fn write_json(f: &std::path::Path, v: &Value) { let _ = std::fs::write(f, serde_json::to_string_pretty(v).unwrap_or_default()); }

pub fn machine_id(b: &Backend) -> String {
    if let Some(id) = b.store.get("machineId").and_then(|v| v.as_str().map(String::from)) { return id; }
    let id = uuid::Uuid::new_v4().to_string();
    let _ = b.store.set("machineId", json!(id));
    id
}

fn unread(b: &Backend) -> Value {
    let me = machine_id(b);
    let d = read_json(&dismissals_file(b), json!({}));
    let now = crate::profiles::now_ms();
    json!(read_json(&notes_file(b), json!([])).as_array().into_iter().flatten().filter(|n| {
        let dismissed = d[n["id"].as_str().unwrap_or("")].as_array().map(|a| a.iter().any(|x| x == me.as_str())).unwrap_or(false);
        !dismissed && now - n["createdAt"].as_i64().unwrap_or(0) <= 7 * 24 * 3600 * 1000
    }).cloned().collect::<Vec<_>>())
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "eula:accept" => { b.store.set("eulaAcceptedAt", json!(crate::profiles::now_ms()))?; json!({ "success": true }) }
        "eula:status" => { let at = b.store.get("eulaAcceptedAt").and_then(|v| v.as_i64()).unwrap_or(0); json!({ "accepted": at > 0, "at": if at > 0 { json!(at) } else { Value::Null } }) }
        "shell:pending" => b.pending_nav.lock().take().map(Value::from).unwrap_or(Value::Null),
        "serverDraft:get" => b.store.get("serverDraft").unwrap_or(Value::Null),
        "instanceDraft:get" => b.store.get("instanceDraft").unwrap_or(Value::Null),
        "serverDraft:set" | "instanceDraft:set" => {
            let (key, ev) = if ch == "serverDraft:set" { ("serverDraft", "server-draft") } else { ("instanceDraft", "instance-draft") };
            if o.is_object() { b.store.set(key, o.clone())?; } else { b.store.delete(key)?; }
            b.emit.emit(ev, if o.is_object() { o } else { Value::Null });
            json!({ "success": true })
        }
        "get-system-ram" => {
            let mut sys = sysinfo::System::new();
            sys.refresh_memory();
            json!(sys.total_memory() / 1024 / 1024)
        }
        "get-unread-notifications" => unread(b),
        "get-all-notifications" => read_json(&notes_file(b), json!([])),
        "get-notification-stats" => {
            let n = read_json(&notes_file(b), json!([]));
            let d = read_json(&dismissals_file(b), json!({}));
            json!({ "totalNotifications": n.as_array().map(|a| a.len()).unwrap_or(0),
                "dismissalStats": n.as_array().into_iter().flatten().map(|x| json!({ "id": x["id"], "title": x["title"],
                    "totalDismissals": d[x["id"].as_str().unwrap_or("")].as_array().map(|a| a.len()).unwrap_or(0), "createdAt": x["createdAt"] })).collect::<Vec<_>>() })
        }
        "are-crackeds-allowed" => json!(accounts::load(&b.paths).iter().any(|p| p["type"] == "microsoft") || b.allow_cracked.load(std::sync::atomic::Ordering::SeqCst)),
        "get-allow-cracked-testing" => json!(b.allow_cracked.load(std::sync::atomic::Ordering::SeqCst)),
        // Offline accounts without a Microsoft one, for testing: behind a
        // password, for this run only (it was never saved).
        "update-allow-cracked-testing" => {
            const SALT: &[u8] = b"redstone-launcher-allow-cracked-salt-v1";
            const HASH: &str = "8309f4ba88041e24ba50328ed6155e3aa0866a97e1f61994dca9a083b7c3765ef770b38dac0aae967940472dd8807e7bbe02c7d258eeba543c504ea9c6c276ae";
            let mut out = [0u8; 64];
            let params = scrypt::Params::new(14, 8, 1, 64).unwrap();
            let _ = scrypt::scrypt(s(&o["password"]).as_bytes(), SALT, &params, &mut out);
            if hex::encode(out) == HASH {
                let v = o["value"].as_bool().unwrap_or(false);
                b.allow_cracked.store(v, std::sync::atomic::Ordering::SeqCst);
                json!({ "success": true, "value": v })
            } else { json!({ "success": false, "error": "Incorrect password" }) }
        }
        "app:relaunch" => {
            if !b.launching_empty() { return Ok(Some(json!({ "success": false, "error": "Something is being installed or launched. Restart once it has finished." }))); }
            let page = o["page"].as_str().filter(|p| regex::Regex::new(r"^[\w.-]+\.html(\?[\w=&.%-]*)?$").unwrap().is_match(p)).unwrap_or("settings.html");
            b.store.set("reopenPage", json!(page))?;
            b.ui.relaunch();
            json!({ "success": true })
        }
        "get-app-version" => json!(crate::VERSION),
        _ => return Ok(None),
    }))
}

pub fn send(b: &Arc<Backend>, ch: &str, a: &[Value]) -> bool {
    let o = arg(a, 0);
    match ch {
        "welcome:done" => { let _ = b.store.set("welcomeDone", json!(true)); b.ui.navigate("shell.html"); }
        // Launcher developer mode: the first-start welcome again, as if new.
        "welcome:again" => {
            if b.dev_on("launcherDev", "") { let _ = b.store.set("welcomeDone", json!(false)); b.ui.navigate("welcome.html"); }
        }
        "save-settings" => {
            let before = b.settings();
            if let Some(m) = o.as_object() { for (k, v) in m { let _ = b.store.set(k, v.clone()); } }
            super::appicon::settings_changed(b, &before, &b.settings());
            if o.get("discordPresence").is_some() { b.presence.set_enabled(b.settings()["discordPresence"].as_bool().unwrap_or(true)); }
            b.ui.allow_devtools(b.dev_on("launcherDev", "launcherDevtools"));
            b.emit.emit("settings-updated", b.settings());
        }
        "dismiss-notification" => {
            let id = s(&o);
            let me = machine_id(b);
            let mut d = read_json(&dismissals_file(b), json!({}));
            let l = d.as_object_mut().unwrap().entry(id.clone()).or_insert(json!([]));
            if !l.as_array().unwrap().iter().any(|x| x == me.as_str()) { l.as_array_mut().unwrap().push(json!(me)); write_json(&dismissals_file(b), &d); }
            b.emit.emit("notification-dismissed", json!(id));
        }
        "create-notification" => {
            let mut n = read_json(&notes_file(b), json!([]));
            n.as_array_mut().unwrap().push(json!({ "id": uuid::Uuid::new_v4().to_string(), "title": o["title"], "message": o["message"],
                "moreInfoUrl": o["moreInfoUrl"], "createdAt": crate::profiles::now_ms() }));
            write_json(&notes_file(b), &n);
        }
        "delete-notification" => {
            let id = s(&o);
            let n: Vec<Value> = read_json(&notes_file(b), json!([])).as_array().cloned().unwrap_or_default().into_iter().filter(|x| x["id"] != id.as_str()).collect();
            write_json(&notes_file(b), &json!(n));
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    #[test]
    fn scrypt_matches_node() {
        let mut out = [0u8; 64];
        scrypt::scrypt(b"x", b"redstone-launcher-allow-cracked-salt-v1", &scrypt::Params::new(14, 8, 1, 64).unwrap(), &mut out).unwrap();
        assert_eq!(&hex::encode(out)[..16], "5a68d0200a63bb54");
    }
}
