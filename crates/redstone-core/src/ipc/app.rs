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

fn reload_plugins(b: &Backend) -> Value {
    b.plugins.load(&disabled(b));
    b.emit.emit("plugins-changed", Value::Null);
    b.plugins.list()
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
    let newer = p["version"].as_str().map(|v| updates::is_newer(v, crate::VERSION)).unwrap_or(false);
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
    if b.mobile || b.settings()["autoUpdates"].as_bool() == Some(false) { return; }
    let r = updates::check(true).await;
    if r["updateAvailable"] != true { return; }
    let version = s(&r["version"]);
    if let Some(p) = b.store.get("pendingUpdate") {
        if p["version"] == version.as_str() && std::path::Path::new(&s(&p["path"])).is_file() { return; }
    }
    match updates::download(&s(&r["assetURL"]), &s(&r["assetName"]), &updates_dir(&b), |_| {}).await {
        Ok(path) => {
            let _ = b.store.set("pendingUpdate", json!({ "version": version, "path": path, "assetName": r["assetName"] }));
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
        "check-for-updates" => updates::check(false).await,
        "force-check-for-updates" => updates::check(true).await,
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
            let (url, name) = (s(&arg(a, 0)), s(&arg(a, 1)));
            let em = b.emit.clone();
            let r = updates::download(&url, &name, &std::env::temp_dir(), move |p| em.emit("update-progress", p)).await
                .and_then(|f| updates::install(&f));
            match r {
                Ok(()) => { b.ui.quit(); json!({ "success": true }) }
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }

        // Launcher plugins.
        "plugins:list" => b.plugins.list(),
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
        "plugins:checkNow" => json!({ "success": false, "error": "This version of the launcher does not run plugin scripts yet." }),

        // Files CurseForge does not let launchers download, waiting to be
        // downloaded by hand. Nothing in this backend queues one yet.
        "curse-manual:list" => json!([]),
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
