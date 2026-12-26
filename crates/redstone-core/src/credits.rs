//! Who made the launcher, for the credits in Settings: the founders (by
//! uuid, shown by their current Minecraft name), contributors to the
//! launcher's and the website's repositories (most lines added first), and
//! everything in credits.json in the repository. Kept on disk for a day.
//! Ported from backend/credits.js.

use serde_json::{json, Value};
use std::path::Path;

pub const FOUNDERS: [(&str, &str); 2] = [("20bbb23e2f2246bab201c6bd435b445b", "TGdoesCode"), ("52af5540dd184ad99acb50eb11531180", "Muavees")];
const LAUNCHER: &str = "TGGamesYT/redstone-launcher";
const WEB: &str = "TGGamesYT/redstone-launcher-web";
const OTHER: &str = "https://raw.githubusercontent.com/TGGamesYT/redstone-launcher/main/credits.json";
const DAY: i64 = 24 * 3600 * 1000;

pub fn as_uuid(v: &Value) -> Option<String> {
    let s = crate::ipc::s(v).trim().to_lowercase();
    if s.len() == 32 && s.chars().all(|c| c.is_ascii_hexdigit()) { return Some(s); }
    if regex::Regex::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$").unwrap().is_match(&s) { return Some(s.replace('-', "")); }
    None
}

/// credits.json as sections: `{ "Section": { "Shown": "uuid or name" } | [..] | "one" }`.
pub fn read_other(j: &Value) -> Vec<Value> {
    let person = |v: &Value, label: Option<&str>| -> Option<Value> {
        if let Some(u) = as_uuid(v) { return Some(json!({ "uuid": u, "name": label })); }
        let t = crate::ipc::s(v).trim().to_string();
        if !t.is_empty() { Some(json!({ "uuid": null, "name": t })) } else { label.map(|l| json!({ "uuid": null, "name": l })) }
    };
    let Some(m) = j.as_object() else { return vec![] };
    m.iter().filter_map(|(sec, v)| {
        let people: Vec<Value> = match v {
            Value::Array(a) => a.iter().filter_map(|x| person(x, None)).collect(),
            Value::Object(o) => o.iter().filter_map(|(l, x)| person(x, Some(l))).collect(),
            x => person(x, None).into_iter().collect(),
        };
        (!people.is_empty()).then(|| json!({ "title": sec, "people": people }))
    }).collect()
}

async fn contributors(repo: &str, token: Option<&str>) -> Option<Value> {
    let get = |url: String| {
        let mut r = crate::http::CLIENT.get(url).header("Accept", "application/vnd.github+json").header("User-Agent", "redstone-launcher");
        if let Some(t) = token { r = r.bearer_auth(t); }
        r
    };
    for i in 0..5u64 {
        let Ok(res) = get(format!("https://api.github.com/repos/{repo}/stats/contributors")).send().await else { break };
        if res.status().as_u16() == 202 { tokio::time::sleep(std::time::Duration::from_millis(1500 * (i + 1))).await; continue; }
        if !res.status().is_success() { break; }
        let Ok(list) = res.json::<Vec<Value>>().await else { break };
        let mut out: Vec<Value> = list.iter().filter(|c| c["author"].is_object() && c["author"]["type"] != "Bot").map(|c| json!({
            "login": c["author"]["login"], "avatar": c["author"]["avatar_url"], "url": c["author"]["html_url"],
            "added": c["weeks"].as_array().into_iter().flatten().map(|w| w["a"].as_i64().unwrap_or(0)).sum::<i64>(), "commits": c["total"].as_i64().unwrap_or(0),
        })).collect();
        out.sort_by(|a, b| b["added"].as_i64().cmp(&a["added"].as_i64()).then(b["commits"].as_i64().cmp(&a["commits"].as_i64())));
        return Some(json!(out));
    }
    let res = get(format!("https://api.github.com/repos/{repo}/contributors?per_page=100")).send().await.ok()?;
    if !res.status().is_success() { return None; }
    let list: Vec<Value> = res.json().await.ok()?;
    let mut out: Vec<Value> = list.iter().filter(|c| c["type"] != "Bot").map(|c| json!({ "login": c["login"], "avatar": c["avatar_url"], "url": c["html_url"], "added": null, "commits": c["contributions"].as_i64().unwrap_or(0) })).collect();
    out.sort_by(|a, b| b["commits"].as_i64().cmp(&a["commits"].as_i64()));
    Some(json!(out))
}

pub async fn load(cache_dir: &Path, fresh: bool, token: Option<&str>, heads: &std::sync::Arc<crate::heads::Heads>) -> Value {
    let file = cache_dir.join("credits-cache.json");
    let cached: Option<Value> = std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok());
    if let Some(c) = &cached { if !fresh && crate::profiles::now_ms() - c["at"].as_i64().unwrap_or(0) < DAY { return c["data"].clone(); } }
    let (launcher, web, other) = tokio::join!(contributors(LAUNCHER, token), contributors(WEB, token), crate::http::get_json::<Value>(OTHER));
    let mut other = other.map(|j| read_other(&j)).unwrap_or_default();
    let named = |p: Value| async move {
        let Some(u) = p["uuid"].as_str().map(String::from) else { return p };
        let cur = heads.name_of(&u).await;
        let mut p = p;
        p["name"] = json!(cur.or(p["name"].as_str().map(String::from)).unwrap_or(u));
        p
    };
    let mut founders = vec![];
    for (u, n) in FOUNDERS { founders.push(named(json!({ "uuid": u, "name": n })).await); }
    for s in other.iter_mut() {
        let mut people = vec![];
        for p in s["people"].as_array().cloned().unwrap_or_default() { people.push(named(p).await); }
        s["people"] = json!(people);
    }
    let old = |k: &str| cached.as_ref().map(|c| c["data"][k].clone()).filter(|v| !v.is_null());
    let data = json!({
        "founders": founders,
        "launcher": launcher.or_else(|| old("launcher")),
        "web": web.or_else(|| old("web")),
        "other": if other.is_empty() { old("other").unwrap_or(json!([])) } else { json!(other) },
        "repos": { "launcher": LAUNCHER, "web": WEB },
    });
    let _ = std::fs::create_dir_all(cache_dir);
    let _ = std::fs::write(&file, json!({ "at": crate::profiles::now_ms(), "data": data }).to_string());
    data
}

#[cfg(test)]
mod tests {
    #[test]
    fn other_shapes() {
        let s = super::read_other(&serde_json::json!({ "Art": { "Bob": "20bbb23e-2f22-46ba-b201-c6bd435b445b" }, "Thanks": ["Alice", ""], "One": "Carol" }));
        assert_eq!(s.len(), 3);
        assert_eq!(s[0]["people"][0]["uuid"], "20bbb23e2f2246bab201c6bd435b445b");
        assert_eq!(s[0]["people"][0]["name"], "Bob");
        assert_eq!(s[1]["people"].as_array().unwrap().len(), 1);
    }
}
