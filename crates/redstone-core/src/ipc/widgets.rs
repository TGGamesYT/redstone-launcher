//! The phone's home-screen widgets: the desktop home page's segments, kept
//! up to date by the backend and drawn by Android (Widgets.kt).
//!
//! Each widget's data is a small JSON file in `<data>/widgets`, with any
//! pictures beside it, so a widget can be drawn while the launcher is not
//! running at all; the app is asked to redraw them when something changed.
//!
//!   theme.json     the launcher's colours, so they look like the launcher
//!   recent.json    Continue playing: the last three instances played
//!   news.json      Latest from Mojang: the newest article
//!   player.json    Your player: the selected account's head and name
//!   playtime.json  Play time: the total and the instance played most
//!   friends.json   Friends: who is online

use super::{s, Backend};
use crate::{accounts, profiles};
use base64::Engine;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn dir(b: &Backend) -> PathBuf { b.paths.data.join("widgets") }

fn write(d: &Path, name: &str, v: &Value) {
    let _ = std::fs::write(d.join(name), serde_json::to_string(v).unwrap_or_default());
}

/// A picture from what the pages are given -- a data: URL, a file URL or a
/// path -- written as `name` in the widget folder. Ok(name) when written.
async fn picture(d: &Path, name: &str, from: &str) -> Option<String> {
    let bytes = if let Some(rest) = from.strip_prefix("data:") {
        let b64 = rest.split_once(',')?.1;
        base64::engine::general_purpose::STANDARD.decode(b64.trim()).ok()?
    } else if from.starts_with("http://") || from.starts_with("https://") {
        if let Some(p) = crate::paths::path_from_file_url(from) { std::fs::read(p).ok()? } else {
            let r = crate::http::CLIENT.get(from).timeout(std::time::Duration::from_secs(15)).send().await.ok()?;
            if !r.status().is_success() { return None; }
            r.bytes().await.ok()?.to_vec()
        }
    } else if let Some(p) = crate::paths::path_from_file_url(from) { std::fs::read(p).ok()? } else { std::fs::read(from).ok()? };
    // Widgets are drawn from bitmaps; anything else is turned into a PNG,
    // and large pictures are made small (a widget's whole budget is a few MB).
    let img = image::load_from_memory(&bytes).ok()?;
    let img = if img.width() > 512 || img.height() > 512 { img.resize(512, 512, image::imageops::FilterType::Triangle) } else { img };
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    std::fs::write(d.join(name), out.into_inner()).ok()?;
    Some(name.to_string())
}

fn ago(ms: i64) -> String {
    let s = (profiles::now_ms() - ms).max(0) / 1000;
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=86399 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86400),
    }
}

fn played(ms: i64) -> String {
    let m = ms / 60000;
    if m < 60 { format!("{m} min") } else { format!("{} h {} min", m / 60, m % 60) }
}

/// Everything written again, then the widgets told. Cheap enough to do
/// whenever anything they show may have changed.
pub async fn refresh(b: &Arc<Backend>) {
    let d = dir(b);
    if std::fs::create_dir_all(&d).is_err() { return; }
    let st = b.settings();
    write(&d, "theme.json", &json!({
        "base": st["baseColor"], "secondary": st["secondaryColor"], "third": st["thirdColor"], "text": st["textColor"],
    }));

    // Continue playing.
    let list = profiles::sort_by(profiles::load(&b.paths), "lastused-desc", &[]).await;
    let mut recent = vec![];
    for (i, p) in list.iter().filter(|p| p["installing"] != true).take(3).enumerate() {
        let id = profiles::id_of(p);
        let mut icon = None;
        if let Some(src) = p["icon"].as_str().filter(|x| !x.is_empty()) { icon = picture(&d, &format!("recent-{i}.png"), src).await; }
        if icon.is_none() {
            // The block the instance's version shows, as on the desktop's cards.
            let v = super::models::version_icon(b, p["version"].as_str().unwrap_or(""), Some(id.clone()), false).await;
            if let Some(f) = v["file"].as_str() { icon = picture(&d, &format!("recent-{i}.png"), f).await; }
        }
        let loader = p["loader"].as_str().filter(|l| *l != "vanilla").unwrap_or("");
        let sub = [p["version"].as_str().unwrap_or(""), loader].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" · ");
        recent.push(json!({
            "name": p["name"].as_str().unwrap_or(&id), "sub": sub, "icon": icon,
            "played": p["lastUsed"].as_i64().map(ago),
            "link": crate::shortcuts::deep_link("instance", &id, p["name"].as_str().unwrap_or(""), &json!({ "mode": "play" })),
        }));
    }
    write(&d, "recent.json", &json!({ "items": recent }));

    // Latest from Mojang.
    if let Ok(Some(n)) = b.clone().invoke("home:mcnews", vec![json!({ "count": 1 })]).await {
        if let Some(e) = n["items"].as_array().and_then(|a| a.first()) {
            let image = match e["image"].as_str() { Some(u) => picture(&d, "news.png", u).await, None => None };
            write(&d, "news.json", &json!({ "title": e["title"], "tag": e["tag"], "at": e["at"], "image": image, "url": e["url"] }));
        }
    }

    // Your player.
    let sel = b.store.get("selectedPlayerId").unwrap_or(Value::Null);
    let players = accounts::load(&b.paths);
    if let Some(p) = players.iter().find(|p| accounts::same_id(&p["id"], &sel)).or(players.first()) {
        let name = p["username"].as_str().or(p["auth"]["name"].as_str()).unwrap_or("Player").to_string();
        let uuid = p["auth"]["uuid"].as_str().or(p["uuid"].as_str()).unwrap_or("").to_string();
        let offline = p["type"] == "cracked";
        let h = b.heads.head(&json!({ "name": name, "uuid": uuid, "offline": offline, "playerId": if offline { p["id"].clone() } else { Value::Null } }), &players).await;
        let head = match h["url"].as_str() { Some(u) => picture(&d, "player.png", u).await, None => None };
        write(&d, "player.json", &json!({ "name": name, "head": head, "kind": if offline { "Offline account" } else { "Microsoft account" } }));
    } else {
        write(&d, "player.json", &json!({ "name": "No account", "head": Value::Null, "kind": "Sign in in the launcher" }));
    }

    // Play time.
    let pt = crate::runs::playtime(&b.paths, None);
    let top = pt["instances"].as_object().and_then(|m| m.iter().max_by_key(|(_, v)| v["total"].as_i64().unwrap_or(0)).map(|(k, v)| (k.clone(), v["total"].as_i64().unwrap_or(0))));
    write(&d, "playtime.json", &json!({
        "total": played(pt["total"].as_i64().unwrap_or(0)), "sessions": pt["sessions"],
        "top": top.map(|(id, t)| format!("Most: {} ({})", profiles::get(&b.paths, &id).and_then(|p| p["name"].as_str().map(String::from)).unwrap_or(id), played(t))),
    }));

    // Friends: who is online, for the selected Microsoft account.
    let mut friends = vec![];
    if let Some(p) = players.iter().find(|p| accounts::same_id(&p["id"], &sel)).filter(|p| p["type"] == "microsoft") {
        let list = b.clone().invoke("friends:list", vec![json!({ "accountId": p["id"] })]).await.ok().flatten().unwrap_or(Value::Null);
        let pres = b.clone().invoke("friends:presence", vec![json!({ "accountId": p["id"] })]).await.ok().flatten().unwrap_or(Value::Null);
        let mut all: Vec<(String, String, String)> = list["friends"].as_array().into_iter().flatten().map(|f| {
            let id = s(&f["profileId"]).replace('-', "");
            let name = f["name"].as_str().or(f["profileName"].as_str()).unwrap_or("").to_string();
            let status = pres["presence"][&id].as_str().unwrap_or("OFFLINE").to_string();
            (id, name, status)
        }).collect();
        all.sort_by_key(|(_, n, st)| (st == "OFFLINE", n.to_lowercase()));
        for (i, (id, name, status)) in all.iter().take(4).enumerate() {
            let h = b.heads.head(&json!({ "name": name, "uuid": id }), &players).await;
            let head = match h["url"].as_str() { Some(u) => picture(&d, &format!("friend-{i}.png"), u).await, None => None };
            friends.push(json!({ "name": name, "online": status != "OFFLINE", "status": status.to_lowercase(), "head": head }));
        }
        let online = all.iter().filter(|x| x.2 != "OFFLINE").count();
        write(&d, "friends.json", &json!({ "items": friends, "online": online, "total": all.len() }));
    } else {
        write(&d, "friends.json", &json!({ "items": [], "online": 0, "total": 0, "note": "Sign in with a Microsoft account to see your friends" }));
    }

    b.ui.widgets_changed(&d);
}

/// Kept up to date while the launcher runs: a little after starting, when the
/// instances or accounts change (debounced), and every fifteen minutes.
pub fn start(b: &Arc<Backend>) {
    if !b.mobile { return; }
    let me = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(10)).await;
        loop {
            refresh(&me).await;
            tokio::time::sleep(std::time::Duration::from_secs(15 * 60)).await;
        }
    });
}

/// Something a widget shows changed: written again a few seconds later.
pub fn soon(b: &Arc<Backend>) {
    use std::sync::atomic::{AtomicU64, Ordering};
    static GEN: AtomicU64 = AtomicU64::new(0);
    if !b.mobile { return; }
    let gen = GEN.fetch_add(1, Ordering::SeqCst) + 1;
    let me = b.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
        if GEN.load(Ordering::SeqCst) == gen { refresh(&me).await; }
    });
}
