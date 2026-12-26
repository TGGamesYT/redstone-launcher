//! Moving an instance to another game version: each jar's build for the new
//! version (with what it needs), or set aside as `.toupdate` until there is
//! one; the set-aside ones checked again later; and the one-click fixes for
//! the problems the loader reports about mods.

use crate::http::{self, CLIENT};
use crate::{content, curseforge, profiles, Paths};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

/// Whether a Minecraft version is at least another ("1.20.1" >= "1.20"),
/// read as numbers from its leading digits.
pub fn version_at_least(version: &str, target: &str) -> bool {
    let parse = |v: &str| -> Vec<u64> {
        let lead: String = v.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect();
        lead.split('.').filter(|s| !s.is_empty()).filter_map(|s| s.parse().ok()).collect()
    };
    let (a, b) = (parse(version), parse(target));
    if a.is_empty() { return false; }
    for i in 0..a.len().max(b.len()) {
        let (x, y) = (a.get(i).copied().unwrap_or(0), b.get(i).copied().unwrap_or(0));
        if x != y { return x > y; }
    }
    true
}

pub const TOUPDATE: &str = ".toupdate";
const VERSIONED_TABS: [&str; 2] = ["mods", "plugins"];

pub async fn modrinth_project_for(p: &Path) -> Option<String> {
    let sha = content::sha1_of(p)?;
    let r = CLIENT.post("https://api.modrinth.com/v2/version_files").json(&json!({ "hashes": [sha], "algorithm": "sha1" })).send().await.ok()?;
    let m: Value = r.json().await.ok()?;
    m[&sha]["project_id"].as_str().map(String::from)
}

/// The newest build of a project for a game version (and loader, for mods).
pub async fn compatible(project: &str, game: &str, loader: &str, need_loader: bool) -> Option<Value> {
    let mut params = vec![("game_versions", serde_json::to_string(&[game]).ok()?)];
    if need_loader && !loader.is_empty() { params.push(("loaders", serde_json::to_string(&[if loader == "vanilla" { "minecraft" } else { loader }]).ok()?)); }
    let url = url::Url::parse_with_params(&format!("https://api.modrinth.com/v2/project/{project}/version"), &params).ok()?;
    let mut vs: Vec<Value> = http::get_json(url.as_str()).await.ok()?;
    vs.sort_by(|a, b| b["date_published"].as_str().cmp(&a["date_published"].as_str()));
    let n = vs.into_iter().next()?;
    let files = n["files"].as_array().cloned().unwrap_or_default();
    let f = files.iter().find(|f| f["primary"] == true).or(files.first())?;
    Some(json!({ "url": f["url"], "versionNumber": n["version_number"], "dependencies": n["dependencies"] }))
}

fn deps_ok<'a>(deps: &'a Value, game: &'a str, loader: &'a str, need: bool, seen: &'a mut std::collections::HashSet<String>) -> futures::future::BoxFuture<'a, bool> {
    Box::pin(async move {
        for d in deps.as_array().into_iter().flatten() {
            if d["dependency_type"] != "required" { continue; }
            let Some(pid) = d["project_id"].as_str() else { continue };
            if !seen.insert(pid.to_string()) { continue; }
            let Some(dv) = compatible(pid, game, loader, need).await else { return false };
            if !deps_ok(&dv["dependencies"], game, loader, need, seen).await { return false; }
        }
        true
    })
}

fn url_name(u: &str) -> String {
    let raw = u.rsplit('/').next().unwrap_or("mod.jar");
    url::form_urlencoded::parse(format!("x={raw}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or(raw.to_string())
}

/// Every jar to its build for `game`, or set aside. `step` hears about each.
pub async fn migrate(root: &Path, game: &str, loader: &str, step: &(dyn Fn(Value) + Send + Sync)) -> Value {
    let mut report = json!({ "updated": [], "deferred": [], "unchanged": [] });
    let jar = regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap();
    let total: usize = VERSIONED_TABS.iter().map(|t| std::fs::read_dir(root.join(t)).map(|r| r.flatten().filter(|e| { let n = e.file_name().to_string_lossy().into_owned(); !n.ends_with(TOUPDATE) && jar.is_match(&n) }).count()).unwrap_or(0)).sum();
    let mut n = 0;
    for tab in VERSIONED_TABS {
        let dir = root.join(tab);
        let mut files: Vec<String> = std::fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
        files.sort();
        for f in files {
            if f.ends_with(TOUPDATE) || !jar.is_match(&f) { continue; }
            n += 1;
            let say = |state: &str, extra: Value| { let mut m = json!({ "tab": tab, "file": f, "state": state, "n": n, "total": total }); if let (Some(a), Some(b)) = (m.as_object_mut(), extra.as_object()) { for (k, v) in b { a.insert(k.clone(), v.clone()); } } step(m); };
            say("checking", json!({}));
            let full = dir.join(&f);
            let Some(pid) = modrinth_project_for(&full).await else { report["unchanged"].as_array_mut().unwrap().push(json!(f)); say("unchanged", json!({})); continue; };
            let need = tab == "mods";
            let c = compatible(&pid, game, loader, need).await;
            let ok = match &c { Some(c) => deps_ok(&c["dependencies"], game, loader, need, &mut Default::default()).await, None => false };
            if let (Some(c), true) = (c, ok) {
                say("downloading", json!({}));
                let url = c["url"].as_str().unwrap_or("").to_string();
                let name = url_name(&url);
                match http::download(&http::Fetch { url, dest: dir.join(&name), sha1: None, size: None }).await {
                    Ok(()) => {
                        if name != f { let _ = std::fs::remove_file(&full); }
                        report["updated"].as_array_mut().unwrap().push(json!({ "from": f, "to": name }));
                        say("updated", json!({ "to": name }));
                    }
                    Err(_) => { report["unchanged"].as_array_mut().unwrap().push(json!(f)); say("failed", json!({})); }
                }
            } else if std::fs::rename(&full, dir.join(format!("{f}{TOUPDATE}"))).is_ok() {
                report["deferred"].as_array_mut().unwrap().push(json!(f)); say("deferred", json!({}));
            } else { report["unchanged"].as_array_mut().unwrap().push(json!(f)); say("unchanged", json!({})); }
        }
    }
    report
}

/// The set-aside jars that now have a build for this version, put back.
pub async fn scan_toupdate(root: &Path, game: &str, loader: &str) -> Value {
    let mut report = json!({ "installed": [], "stillWaiting": [] });
    for tab in VERSIONED_TABS {
        let dir = root.join(tab);
        for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
            let f = e.file_name().to_string_lossy().into_owned();
            if !f.ends_with(TOUPDATE) { continue; }
            let wait = |r: &mut Value| r["stillWaiting"].as_array_mut().unwrap().push(json!(f));
            let Some(pid) = modrinth_project_for(&e.path()).await else { wait(&mut report); continue };
            let need = tab == "mods";
            let c = compatible(&pid, game, loader, need).await;
            let ok = match &c { Some(c) => deps_ok(&c["dependencies"], game, loader, need, &mut Default::default()).await, None => false };
            match (c, ok) {
                (Some(c), true) => {
                    let url = c["url"].as_str().unwrap_or("").to_string();
                    let name = url_name(&url);
                    if http::download(&http::Fetch { url, dest: dir.join(&name), sha1: None, size: None }).await.is_ok() {
                        let _ = std::fs::remove_file(e.path());
                        report["installed"].as_array_mut().unwrap().push(json!({ "from": f, "to": name }));
                    } else { wait(&mut report); }
                }
                _ => wait(&mut report),
            }
        }
    }
    report
}

// ── Renaming with the version or loader ──

const LOADER_LABEL: [(&str, &str); 5] = [("vanilla", "Vanilla"), ("fabric", "Fabric"), ("forge", "Forge"), ("neoforge", "NeoForge"), ("quilt", "Quilt")];
fn loader_label(p: &Value) -> String {
    let l = p["loader"].as_str().unwrap_or("vanilla").to_lowercase();
    LOADER_LABEL.iter().find(|(k, _)| *k == l).map(|(_, v)| v.to_string()).unwrap_or_else(|| p["loader"].as_str().unwrap_or("Vanilla").to_string())
}

/// `word` in the case pattern of `sample`, letter by letter and then however it ended.
fn match_case(sample: &str, word: &str) -> String {
    let s: Vec<char> = sample.chars().collect();
    let mut last = s.last().map(|c| c.is_uppercase()).unwrap_or(false);
    word.chars().enumerate().map(|(i, c)| {
        if let Some(x) = s.get(i) {
            if x.is_lowercase() { last = false; return c.to_lowercase().collect::<String>(); }
            if x.is_uppercase() { last = true; return c.to_uppercase().collect::<String>(); }
        }
        if last { c.to_uppercase().collect() } else { c.to_lowercase().collect() }
    }).collect()
}

/// An instance's name, with its old version and loader swapped for the new,
/// wherever they appear and in the case they were written in.
pub fn renamed_for_change(before: &Value, after: &Value) -> String {
    let mut name = after["name"].as_str().unwrap_or("").to_string();
    if name.is_empty() { return name; }
    let (bv, av) = (before["version"].as_str().unwrap_or(""), after["version"].as_str().unwrap_or(""));
    if !bv.is_empty() && bv != av {
        let re = regex::Regex::new(&format!(r"(^|[^\w.]){}($|[^\w.])", regex::escape(bv))).unwrap();
        // Repeated so adjacent matches sharing a separator are all replaced.
        loop { let n = re.replace_all(&name, format!("${{1}}{av}${{2}}")).into_owned(); if n == name { break; } name = n; }
    }
    let (was, now) = (loader_label(before), loader_label(after));
    if !was.eq_ignore_ascii_case(&now) {
        let re = regex::Regex::new(&format!(r"(?i)\b{}\b", regex::escape(&was))).unwrap();
        name = re.replace_all(&name, |c: &regex::Captures| {
            let hit = &c[0];
            if hit == was { now.clone() } else if hit == hit.to_lowercase() { now.to_lowercase() } else if hit == hit.to_uppercase() { now.to_uppercase() } else { match_case(hit, &now) }
        }).into_owned();
    }
    name
}

// ── Fixing what the loader complained about ──

fn mod_file(root: &Path, mod_id: &str) -> Option<(PathBuf, String)> {
    let dir = root.join("mods");
    std::fs::read_dir(&dir).ok()?.flatten().find(|e| {
        let n = e.file_name().to_string_lossy().to_lowercase();
        n.ends_with(".jar") && content::jar_meta(&e.path())["id"].as_str() == Some(mod_id)
    }).map(|e| (e.path(), e.file_name().to_string_lossy().into_owned()))
}

async fn build_for_file(full: &Path, version: &str, loader: &str) -> Option<Value> {
    if let Some(mr) = modrinth_project_for(full).await {
        if let Some(c) = compatible(&mr, version, loader, true).await {
            let u = c["url"].as_str().unwrap_or("").to_string();
            return Some(json!({ "url": u, "name": url_name(&u), "from": "Modrinth", "version": c["versionNumber"] }));
        }
    }
    let fp = content::fingerprint(&std::fs::read(full).ok()?);
    let d = curseforge::post("/fingerprints", json!({ "fingerprints": [fp] })).await?;
    let m = d.pointer("/data/exactMatches/0")?;
    let id = m["id"].as_u64().or(m["file"]["modId"].as_u64())?;
    curseforge::build_for(id, version, loader).await
}

async fn build_for_mod_id(mod_id: &str, version: &str, loader: &str) -> Option<Value> {
    let mut slugs = vec![mod_id.to_string()];
    let dashed = mod_id.replace('_', "-");
    if dashed != mod_id { slugs.push(dashed); }
    for slug in slugs {
        let Ok(p) = http::get_json::<Value>(&format!("https://api.modrinth.com/v2/project/{slug}")).await else { continue };
        if let Some(c) = compatible(p["id"].as_str().unwrap_or(""), version, loader, true).await {
            let u = c["url"].as_str().unwrap_or("").to_string();
            return Some(json!({ "url": u, "name": url_name(&u), "from": "Modrinth", "title": p["title"], "version": c["versionNumber"] }));
        }
    }
    None
}

async fn put_build(dir: &Path, b: &Value, replacing: Option<&(PathBuf, String)>) -> anyhow::Result<()> {
    let name = b["name"].as_str().unwrap_or("mod.jar");
    http::download(&http::Fetch { url: b["url"].as_str().unwrap_or("").into(), dest: dir.join(name), sha1: None, size: None }).await?;
    if let Some((full, n)) = replacing { if n != name { let _ = std::fs::remove_file(full); } }
    Ok(())
}

/// One fix: `action` replace | install | update | disable, on the mod or its dependency.
pub fn fix<'a>(paths: &'a Paths, profile_id: &'a str, issue: &'a Value, action: &'a str, target: &'a str) -> futures::future::BoxFuture<'a, Value> {
    Box::pin(async move {
        let Some(p) = profiles::get(paths, profile_id) else { return json!({ "success": false, "said": "No such instance" }) };
        let root = profiles::root_of(paths, &p);
        let (version, loader) = (p["version"].as_str().unwrap_or(""), p["loader"].as_str().unwrap_or("fabric"));
        let s = |k: &str| issue[k].as_str().map(String::from).or_else(|| issue[k].as_i64().map(|n| n.to_string())).unwrap_or_default();
        let id = if target == "dep" { s("depId") } else { s("modId") };
        if p["project"]["modId"].as_str() == Some(id.as_str()) {
            return json!({ "success": false, "said": format!("{id} is this project's own mod: what it needs is in its source (fabric.mod.json / mods.toml).") });
        }
        let file = mod_file(&root, &id);
        let label = if target == "dep" { issue["depName"].as_str() } else { issue["modName"].as_str() }.map(String::from).unwrap_or(id.clone());
        match action {
            "disable" => match file {
                Some((full, _)) => match std::fs::rename(&full, format!("{}.disabled", full.display())) {
                    Ok(()) => json!({ "success": true, "said": format!("Switched off {label}.") }),
                    Err(e) => json!({ "success": false, "said": e.to_string() }),
                },
                None => json!({ "success": false, "said": format!("{label} is not a file in the mods folder (it may be inside another mod).") }),
            },
            "install" => match build_for_mod_id(&id, version, loader).await {
                Some(b) => match put_build(&root.join("mods"), &b, None).await {
                    Ok(()) => json!({ "success": true, "said": format!("Installed {} {} from {}.", b["title"].as_str().unwrap_or(&label), b["version"].as_str().unwrap_or(""), b["from"].as_str().unwrap_or("")).replace(" .", ".").replace("  ", " ") }),
                    Err(e) => json!({ "success": false, "said": e.to_string() }),
                },
                None => json!({ "success": false, "said": format!("No build of {label} for {version} ({loader}) was found on Modrinth.") }),
            },
            _ => match file {
                None if action == "update" => fix(paths, profile_id, issue, "install", target).await,
                None => json!({ "success": false, "said": format!("{label} is not a file in the mods folder.") }),
                Some(f) => match build_for_file(&f.0, version, loader).await {
                    Some(b) => match put_build(&root.join("mods"), &b, Some(&f)).await {
                        Ok(()) => json!({ "success": true, "said": format!("{label}: {} replaced with {} from {}.", f.1, b["name"].as_str().unwrap_or(""), b["from"].as_str().unwrap_or("")) }),
                        Err(e) => json!({ "success": false, "said": e.to_string() }),
                    },
                    None => json!({ "success": false, "said": format!("{label} has no build for {version} ({loader}) on Modrinth or CurseForge.") }),
                },
            },
        }
    })
}

/// What "fix it for me" does with each kind of problem.
pub async fn auto_fix(paths: &Paths, profile_id: &str, issue: &Value) -> Value {
    let kind = issue["kind"].as_str().unwrap_or("");
    match kind {
        "wrong-game" => {
            let r = fix(paths, profile_id, issue, "replace", "mod").await;
            if r["success"] == true { return r; }
            let off = fix(paths, profile_id, issue, "disable", "mod").await;
            if off["success"] == true { json!({ "success": true, "said": format!("{} Switched it off instead.", r["said"].as_str().unwrap_or("")) }) } else { r }
        }
        "missing" => {
            if regex::Regex::new("^(minecraft|java|fabricloader|quilt_loader|neoforge|forge)$").unwrap().is_match(issue["depId"].as_str().unwrap_or("")) {
                return json!({ "success": false, "said": format!("{} needs {} {}, which is the game or the loader itself.", issue["modName"].as_str().unwrap_or(""), issue["depName"].as_str().unwrap_or(""), issue["need"].as_str().unwrap_or("")) });
            }
            fix(paths, profile_id, issue, "install", "dep").await
        }
        "wrong-dep" => {
            let r = fix(paths, profile_id, issue, "update", "dep").await;
            if r["success"] == true { r } else { fix(paths, profile_id, issue, "replace", "mod").await }
        }
        _ => json!({ "success": false, "choice": true, "said": format!("{} will not run beside {}: pick which to switch off.", issue["modName"].as_str().unwrap_or(""), issue["depName"].as_str().unwrap_or("")) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renames_follow_the_change() {
        let r = |name: &str, bv: &str, bl: &str, av: &str, al: &str| renamed_for_change(&json!({ "version": bv, "loader": bl }), &json!({ "name": name, "version": av, "loader": al }));
        assert_eq!(r("Fabric 1.21.9", "1.21.9", "fabric", "1.21.10", "neoforge"), "NeoForge 1.21.10");
        assert_eq!(r("my 1.21 world", "1.21", "vanilla", "1.21.4", "vanilla"), "my 1.21.4 world");
        assert_eq!(r("pack 1.21.9", "1.21", "vanilla", "1.20", "vanilla"), "pack 1.21.9");
        assert_eq!(r("vaniLLA instance", "1.21", "vanilla", "1.21", "fabric"), "fabrIC instance");
        assert_eq!(r("FABRIC", "1", "fabric", "1", "quilt"), "QUILT");
    }
}
