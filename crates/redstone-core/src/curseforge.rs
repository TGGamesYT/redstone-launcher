//! CurseForge, through the launcher's own worker (which holds the API key):
//! fingerprints, mods, files, and the download link for a file.

use crate::content::WORKER_URL;
use crate::http::CLIENT;
use serde_json::{json, Value};

pub async fn post(path: &str, body: Value) -> Option<Value> {
    let r = CLIENT.post(format!("{WORKER_URL}{path}")).json(&body).timeout(std::time::Duration::from_secs(20)).send().await.ok()?;
    if !r.status().is_success() { return None; }
    r.json().await.ok()
}

pub async fn get(path: &str) -> Option<Value> {
    let r = CLIENT.get(format!("{WORKER_URL}{path}")).timeout(std::time::Duration::from_secs(20)).send().await.ok()?;
    if !r.status().is_success() { return None; }
    r.json().await.ok()
}

/// The CDN address a file has when CurseForge does not hand one out:
/// files/<first four digits of the id>/<the rest, without leading zeros>/<name>.
pub fn cdn_url(file_id: u64, name: &str) -> Option<String> {
    let id = file_id.to_string();
    if id.len() < 5 || name.is_empty() { return None; }
    let tail: u64 = id[4..].parse().ok()?;
    Some(format!("https://edge.forgecdn.net/files/{}/{}/{}", &id[..4], tail, url::form_urlencoded::byte_serialize(name.as_bytes()).collect::<String>().replace('+', "%20")))
}

/// A file's download link: from the API, or else the CDN address if it is there.
pub async fn download_url(project: u64, file: u64, name: &str) -> Option<String> {
    if let Some(d) = post("/download-url", json!({ "projectID": project, "fileID": file })).await {
        if let Some(u) = d["data"].as_str() { return Some(u.into()); }
    }
    let guess = cdn_url(file, name)?;
    let ok = CLIENT.head(&guess).send().await.map(|r| r.status().is_success()).unwrap_or(false);
    ok.then_some(guess)
}

/// The newest file of a mod for a game version and loader.
pub async fn build_for(mod_id: u64, version: &str, loader: &str) -> Option<Value> {
    let files = get(&format!("/files?projectID={mod_id}")).await?["data"].as_array().cloned().unwrap_or_default();
    let want = loader.to_lowercase();
    let mut fits: Vec<Value> = files.into_iter().filter(|f| {
        let gv: Vec<String> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(|s| s.to_lowercase())).collect();
        if !gv.contains(&version.to_lowercase()) { return false; }
        let named: Vec<&String> = gv.iter().filter(|x| !x.starts_with(|c: char| c.is_ascii_digit())).collect();
        named.is_empty() || named.iter().any(|n| **n == want)
    }).collect();
    fits.sort_by(|a, b| b["fileDate"].as_str().cmp(&a["fileDate"].as_str()));
    let pick = fits.into_iter().next()?;
    let name = pick["fileName"].as_str().unwrap_or("").to_string();
    let url = download_url(mod_id, pick["id"].as_u64()?, &name).await?;
    Some(json!({ "url": url, "name": name, "from": "CurseForge", "version": pick["displayName"].as_str().unwrap_or(&name) }))
}

#[cfg(test)]
mod tests {
    #[test]
    fn cdn() { assert_eq!(super::cdn_url(4560365, "a b.jar").unwrap(), "https://edge.forgecdn.net/files/4560/365/a%20b.jar"); }
}
