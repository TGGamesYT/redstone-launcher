//! Bringing instances, accounts and skins in from other launchers on this
//! computer (Prism, MultiMC, CurseForge, the Modrinth App, the vanilla
//! launcher; Lunar Client for its accounts only). Looking copies nothing.

use super::{arg, s, Backend};
use crate::{accounts, imports, skinlib};
use anyhow::Result;
use serde_json::{json, Value};
use std::sync::Arc;

/// The library the current account's skins go in.
fn current_uuid(b: &Backend) -> Option<String> {
    let sel = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let list = accounts::load(&b.paths);
    let p = list.iter().find(|p| accounts::same_id(&p["id"], &sel)).or(list.first())?;
    let u = p.pointer("/auth/uuid").filter(|v| v.is_string()).or(p.get("uuid").filter(|v| !v.is_null())).unwrap_or(&p["id"]);
    Some(s(u).replace('-', "")).filter(|u| !u.is_empty())
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "import:scan" => imports::scan().await,
        "import:instance" => match imports::import_instance(&b.paths, &o["entry"]) {
            Ok(id) => { b.profiles_updated(); json!({ "success": true, "profileId": id }) }
            Err(e) => json!({ "success": false, "error": e.to_string() }),
        },
        "import:accounts" => imports::accounts(&accounts::load(&b.paths)),
        // A refresh token is kept the way this launcher's own sign-in keeps
        // one; without one, the access token is used until it runs out.
        "import:accountsAdd" => {
            let mut players = accounts::load(&b.paths);
            let (mut added, mut first) = (0i64, None);
            for a in o["accounts"].as_array().into_iter().flatten() {
                let Some(name) = a["username"].as_str().filter(|n| !n.is_empty()) else { continue };
                if players.iter().any(|p| s(&p["username"]).to_lowercase() == name.to_lowercase()) { continue; }
                let id = json!(crate::profiles::now_ms() + added);
                let at = a["accessToken"].as_str().filter(|t| !t.is_empty());
                let rt = a["refreshToken"].as_str().filter(|t| !t.is_empty());
                if a["offline"] == true || (at.is_none() && rt.is_none()) {
                    players.push(json!({ "id": id, "type": "cracked", "username": name }));
                } else {
                    let exp = a["tokenExpiresAt"].as_i64().filter(|x| *x > 0).or_else(|| at.and_then(accounts::access_token_expiry));
                    players.push(json!({ "id": id, "type": "microsoft", "authKind": "live", "username": name,
                        "auth": { "name": name, "uuid": s(&a["uuid"]).replace('-', ""), "access_token": at.unwrap_or("0"), "client_token": null,
                            "user_properties": "{}", "meta": { "type": "msa", "demo": false } },
                        "refresh": rt.unwrap_or(""), "lastRefresh": if rt.is_some() { 0 } else { crate::profiles::now_ms() },
                        "tokenExpiresAt": exp, "importedFrom": a["source"] }));
                }
                if first.is_none() { first = Some(id); }
                added += 1;
            }
            accounts::save(&b.paths, &players)?;
            b.emit.emit("players-updated", Value::Array(players.clone()));
            // Nobody selected yet: the first one brought in is the one in use.
            let sel = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
            if let Some(f) = first { if sel.is_null() || !players.iter().any(|p| accounts::same_id(&p["id"], &sel)) {
                b.store.set("selectedPlayerId", f.clone())?;
                b.emit.emit("selected-player-changed", f);
            } }
            json!({ "success": true, "added": added })
        }
        "import:skins" => {
            let have: std::collections::HashSet<String> = current_uuid(b).and_then(|u| skinlib::load(&b.paths.data).get(&u).and_then(|v| v.as_array()).cloned())
                .unwrap_or_default().iter().filter_map(|x| x["pixelHash"].as_str().map(String::from)).collect();
            imports::skins(&have)
        }
        "import:skinsAdd" => {
            let Some(uuid) = current_uuid(b) else { return Ok(Some(json!({ "success": false, "error": "no account selected" }))) };
            let mut lib = skinlib::load(&b.paths.data);
            let mut added = 0;
            for sk in o["skins"].as_array().into_iter().flatten() {
                let Some(raw) = sk["base64"].as_str().filter(|x| !x.is_empty()) else { continue };
                let raw = skinlib::payload(raw).to_string();
                let ph = skinlib::pixel_hash(&raw);
                let arr = lib.entry(uuid.clone()).or_insert(json!([]));
                if !arr.is_array() { *arr = json!([]); }
                let list = arr.as_array_mut().unwrap();
                added += 1;
                if list.iter().any(|x| x["pixelHash"] == ph.as_str()) { continue; }
                let id = crate::profiles::now_ms() + list.len() as i64;
                list.insert(0, json!({ "id": id, "pixelHash": ph, "name": sk["name"].as_str().unwrap_or("Imported skin"), "base64": raw,
                    "variant": sk["variant"].as_str().unwrap_or("classic"), "addedAt": crate::profiles::now_ms(), "editorType": "advanced", "creatorState": null, "layerState": null }));
            }
            skinlib::save(&b.paths.data, &mut lib)?;
            json!({ "success": true, "added": added })
        }
        _ => return Ok(None),
    }))
}
