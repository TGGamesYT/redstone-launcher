//! Calls the Electron backend still answers but no page makes any more: the
//! first pack imports (one dialog per format, CurseForge share codes), the old
//! server.properties text editor, a plain file download into an instance or
//! server, the Modrinth website in the main window, and one content file's
//! name and icon. Kept so a plugin or an old page asking for them is answered.

use super::{arg, s, Backend};
use crate::content::{self, WORKER_URL};
use crate::http::CLIENT;
use crate::modpacks::{self, Hooks};
use crate::profiles;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Opens the Modrinth website. The Electron app loaded it in its own window
/// and caught .jar downloads; a Tauri window does not load other sites, so it
/// opens in the browser, and the mod browser is where installs happen now.
pub fn send(b: &Arc<Backend>, ch: &str, _a: &[Value]) -> bool {
    if ch != "open-modrinth-browser" { return false; }
    b.ui.open_url("https://modrinth.com");
    true
}

async fn import(b: &Arc<Backend>, file: &Path, cf: bool) -> Value {
    let r = if cf { modpacks::install_curseforge(&b.paths, &b.manual, file, &Hooks::default()).await } else { modpacks::install_mrpack(&b.paths, file, &Hooks::default()).await };
    b.profiles_updated();
    match r { Ok(p) => json!({ "success": true, "profile": p }), Err(e) => json!({ "success": false, "error": e.to_string() }) }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "import-mrpack" | "import-curseforge-zip" => {
            let cf = ch == "import-curseforge-zip";
            let (title, name, ext) = if cf { ("Select CurseForge .zip file", "CurseForge Modpack", "zip") } else { ("Select .mrpack file", "Modrinth Pack", "mrpack") };
            match b.ui.pick(title, &crate::ui::filters(&[(name, &[ext])]), false, false).into_iter().next() {
                Some(f) => import(b, &f, cf).await,
                None => json!({ "success": false, "error": "No file selected" }),
            }
        }
        "import-curseforge-code" => {
            let code = o.as_str().unwrap_or("").trim().to_string();
            if code.is_empty() { return Ok(Some(json!({ "success": false, "error": "No CurseForge code provided" }))); }
            if !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') { return Ok(Some(json!({ "success": false, "error": "Not a CurseForge code" }))); }
            let tmp = b.paths.data.join("temp");
            std::fs::create_dir_all(&tmp)?;
            let zip = tmp.join(format!("{code}.zip"));
            let got: Result<()> = async {
                let r = CLIENT.get(format!("https://api.curseforge.com/v1/shared-profile/{code}")).send().await?;
                if !r.status().is_success() { bail!("Failed to download CurseForge profile (HTTP {})", r.status().as_u16()); }
                std::fs::write(&zip, r.bytes().await?)?;
                Ok(())
            }.await;
            match got {
                Ok(()) => import(b, &zip, true).await,
                Err(e) => json!({ "success": false, "error": e.to_string() }),
            }
        }
        "get-server-properties" => json!(b.servers.properties(&s(&o))),
        "save-server-properties" => {
            let name = s(&o);
            if name.is_empty() || name.contains(['/', '\\']) || name == ".." { bail!("No such server"); }
            let f = b.servers.root(&name).join("server.properties");
            if let Some(d) = f.parent() { std::fs::create_dir_all(d)?; }
            std::fs::write(f, s(&arg(a, 1)))?;
            json!({ "success": true })
        }
        "download-file" => {
            let kind = s(&o["type"]);
            if kind != "client" && kind != "server" { bail!("Invalid type: {kind}"); }
            let (id, rel, url) = (s(&o["id"]), s(&o["relativePath"]), s(&o["fileUrl"]));
            if id.is_empty() || rel.is_empty() || url.is_empty() { bail!("Missing parameters: id, relativePath, or fileUrl"); }
            let root = b.paths.data.join(&kind).join(&id);
            let dir = crate::paths::inside(&root, &rel).ok_or_else(|| anyhow!("That folder is outside the {kind} folder"))?;
            let last = url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("");
            let name = urlencoding::decode(last).map(|c| c.into_owned()).unwrap_or_else(|_| last.to_string());
            if name.is_empty() || name.contains(['/', '\\']) || name == ".." { bail!("The link names no file"); }
            std::fs::create_dir_all(&dir)?;
            let full = dir.join(&name);
            let r = CLIENT.get(&url).send().await?;
            if r.status().as_u16() != 200 { bail!("Failed to download file: {}", r.status().as_u16()); }
            let part = full.with_extension("part");
            std::fs::write(&part, r.bytes().await?)?;
            std::fs::rename(&part, &full)?;
            json!({ "success": true, "path": full })
        }
        "get-instance-tab-file-info" => {
            let p = &b.paths;
            let (id, tab, file) = (s(&o["profileId"]), s(&o["tab"]), s(&o["filename"]));
            let prof = profiles::get(p, &id).ok_or_else(|| anyhow!("No such instance"))?;
            let base = profiles::root_of(p, &prof).join(&tab);
            let full = crate::paths::inside(&base, &file).ok_or_else(|| anyhow!("Not in that folder"))?;
            file_info(&full, &file, &content::tab_meta_file(p, "client", &id, &tab, "mods.json")).await
        }
        _ => return Ok(None),
    }))
}

async fn file_info(full: &Path, name: &str, cache_file: &PathBuf) -> Value {
    let answer = |n: &str, icon: Value, details: &str| json!({ "name": n, "icon": icon, "path": full, "details": details });
    if full.is_dir() {
        let desc = std::fs::read_to_string(full.join("pack.mcmeta")).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|j| j["pack"]["description"].as_str().filter(|d| !d.is_empty()).map(String::from));
        return answer(name, Value::Null, desc.as_deref().unwrap_or("(folder)"));
    }
    if name == "mods.json" { return answer(name, Value::Null, "(cache file, ignored)"); }

    let mut cache = std::fs::read_to_string(cache_file).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok()).filter(|v| v.is_object())
        .unwrap_or_else(|| json!({ "modrinthFiles": {}, "modrinthProjects": {}, "curseFiles": {}, "curseProjects": {} }));
    for k in ["modrinthFiles", "modrinthProjects", "curseFiles", "curseProjects"] { if !cache[k].is_object() { cache[k] = json!({}); } }
    let sha1 = cache["modrinthFiles"][name].as_str().map(String::from).or_else(|| content::sha1_of(full)).unwrap_or_default();
    let print = match &cache["curseFiles"][name] { v @ Value::Number(_) => v.clone(), _ => std::fs::read(full).map(|d| json!(content::fingerprint(&d))).unwrap_or(Value::Null) };
    cache["modrinthFiles"][name] = json!(sha1);
    cache["curseFiles"][name] = print.clone();

    let mut mr = cache["modrinthProjects"][&sha1].as_str().map(String::from);
    if mr.is_none() && !sha1.is_empty() {
        if let Ok(r) = CLIENT.get(format!("https://api.modrinth.com/v2/version_file/{sha1}")).send().await {
            if r.status().is_success() {
                if let Some(pid) = r.json::<Value>().await.ok().and_then(|v| v["project_id"].as_str().map(String::from)) {
                    cache["modrinthProjects"][&sha1] = json!(pid);
                    mr = Some(pid);
                }
            }
        }
    }
    let pkey = match &print { Value::Number(n) => n.to_string(), _ => String::new() };
    let mut cf = None;
    if mr.is_none() && !pkey.is_empty() {
        cf = cache["curseProjects"].get(&pkey).filter(|v| !v.is_null()).cloned();
        if cf.is_none() {
            if let Ok(r) = CLIENT.post(format!("{WORKER_URL}/fingerprints")).json(&json!({ "fingerprints": [print] })).send().await {
                if let Some(mid) = r.json::<Value>().await.ok().map(|d| d["data"]["exactMatches"][0]["id"].clone()).filter(|v| !v.is_null()) {
                    cache["curseProjects"][&pkey] = mid.clone();
                    cf = Some(mid);
                }
            }
        }
    }
    if let Some(d) = cache_file.parent() { let _ = std::fs::create_dir_all(d); }
    let _ = std::fs::write(cache_file, serde_json::to_string_pretty(&cache).unwrap_or_default());

    let project = if let Some(pid) = mr {
        match CLIENT.get(format!("https://api.modrinth.com/v2/project/{pid}")).send().await { Ok(r) if r.status().is_success() => r.json::<Value>().await.ok(), _ => None }
    } else if let Some(mid) = cf {
        match CLIENT.post(format!("{WORKER_URL}/mods")).json(&json!({ "modId": mid })).send().await { Ok(r) if r.status().is_success() => r.json::<Value>().await.ok().map(|d| d["data"].clone()).filter(|v| !v.is_null()), _ => None }
    } else { None };
    match project {
        Some(pj) => {
            let n = pj["title"].as_str().or(pj["name"].as_str()).unwrap_or(name).to_string();
            let icon = if pj["icon_url"].is_string() { pj["icon_url"].clone() } else if pj["logo"]["url"].is_string() { pj["logo"]["url"].clone() } else { Value::Null };
            answer(&n, icon, name)
        }
        None => answer(name, Value::Null, &format!("SHA1: {sha1}, Fingerprint: {}", if pkey.is_empty() { "undefined".into() } else { pkey })),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Recorder;
    use crate::paths::Paths;

    #[tokio::test]
    async fn older_calls() {
        let d = tempfile::tempdir().unwrap();
        let b = Backend::new(Paths::at(d.path()), Arc::new(Recorder::default()), None, false);
        let call = |c: &str, a: Vec<Value>| { let b = b.clone(); let c = c.to_string(); async move { b.invoke(&c, a).await } };
        assert_eq!(call("save-server-properties", vec![json!("srv"), json!("motd=hi\n")]).await.unwrap().unwrap()["success"], true);
        assert_eq!(call("get-server-properties", vec![json!("srv")]).await.unwrap().unwrap(), "motd=hi\n");
        assert!(call("save-server-properties", vec![json!(".."), json!("x")]).await.is_err());
        assert!(call("download-file", vec![json!({ "type": "client", "id": "x", "relativePath": "../..", "fileUrl": "https://example.com/a.jar" })]).await.is_err());
        assert!(call("download-file", vec![json!({ "type": "other", "id": "x", "relativePath": "mods", "fileUrl": "https://example.com/a.jar" })]).await.is_err());
        assert_eq!(call("import-curseforge-code", vec![json!("  ")]).await.unwrap().unwrap()["success"], false);

        b.send("create-profile", vec![json!({ "name": "T", "version": "1.21.4" })]);
        let pack = d.path().join("client/T/resourcepacks/P");
        std::fs::create_dir_all(&pack).unwrap();
        std::fs::write(pack.join("pack.mcmeta"), r#"{"pack":{"description":"Shiny"}}"#).unwrap();
        let info = call("get-instance-tab-file-info", vec![json!({ "profileId": "T", "tab": "resourcepacks", "filename": "P" })]).await.unwrap().unwrap();
        assert_eq!(info["details"], "Shiny");
        assert!(call("get-instance-tab-file-info", vec![json!({ "profileId": "T", "tab": "resourcepacks", "filename": "../../x" })]).await.is_err());

        let png = d.path().join("s.png");
        std::fs::write(&png, b"\x89PNG fake").unwrap();
        let added = call("skin:add", vec![json!({ "localFile": png })]).await.unwrap().unwrap();
        assert!(std::path::Path::new(added["file"].as_str().unwrap()).exists());
        assert_eq!(call("skin:delete", vec![added["hash"].clone()]).await.unwrap().unwrap(), true);
        assert!(!std::path::Path::new(added["file"].as_str().unwrap()).exists());
        assert_eq!(call("skin:delete", vec![added["hash"].clone()]).await.unwrap().unwrap(), false);
        assert!(call("get-player", vec![json!(5)]).await.is_err());
    }
}
