//! Content from Modrinth: search, a project's builds for a game version and
//! loader, and putting a file into an instance where its kind belongs.

use crate::http;
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

const API: &str = "https://api.modrinth.com/v2";

/// The folder a kind of content goes in, inside an instance or a server.
pub fn folder_for(kind: &str, server: bool) -> Result<&'static str> {
    Ok(match kind {
        "mod" => "mods",
        "resourcepack" => "resourcepacks",
        "datapack" => if server { "world/datapacks" } else { "datapacks" },
        "shader" => "shaderpacks",
        "plugin" => "plugins",
        k => bail!("Unknown project type: {k}"),
    })
}

pub async fn search(query: &str, kind: &str, game: Option<&str>, loader: Option<&str>, offset: u32, limit: u32) -> Result<Value> {
    let mut facets = vec![vec![format!("project_type:{kind}")]];
    if let Some(g) = game.filter(|g| !g.is_empty()) { facets.push(vec![format!("versions:{g}")]); }
    if let Some(l) = loader.filter(|l| !l.is_empty() && *l != "vanilla") { if kind == "mod" { facets.push(vec![format!("categories:{l}")]); } }
    let url = url::Url::parse_with_params(&format!("{API}/search"), &[
        ("query", query.to_string()), ("facets", serde_json::to_string(&facets)?),
        ("offset", offset.to_string()), ("limit", limit.min(100).to_string()), ("index", "relevance".into()),
    ])?;
    http::get_json(url.as_str()).await
}

/// A project's builds that run on this game version (and loader, for a mod),
/// newest first.
pub async fn versions_for(project: &str, game: &str, loader: Option<&str>) -> Result<Vec<Value>> {
    let mut params = vec![("game_versions", serde_json::to_string(&[game])?)];
    if let Some(l) = loader.filter(|l| !l.is_empty() && *l != "vanilla") { params.push(("loaders", serde_json::to_string(&[l])?)); }
    let url = url::Url::parse_with_params(&format!("{API}/project/{project}/version"), &params)?;
    let v: Value = http::get_json(url.as_str()).await?;
    Ok(v.as_array().cloned().unwrap_or_default())
}

/// A file, by URL, into `<base>/<kind's folder>`. Its own name is kept.
pub async fn download_into(base: &Path, kind: &str, server: bool, file_url: &str, sha1: Option<&str>) -> Result<PathBuf> {
    let dir = base.join(folder_for(kind, server)?);
    std::fs::create_dir_all(&dir)?;
    let u = url::Url::parse(file_url)?;
    let raw = u.path_segments().and_then(|s| s.last()).ok_or_else(|| anyhow!("no file name in {file_url}"))?;
    let name = url::form_urlencoded::parse(format!("x={raw}").as_bytes()).next().map(|(_, v)| v.into_owned()).unwrap_or(raw.to_string());
    let name = name.replace(['/', '\\'], "_");
    let dest = dir.join(&name);
    http::download(&http::Fetch { url: file_url.into(), dest: dest.clone(), sha1: sha1.map(String::from), size: None }).await?;
    Ok(dest)
}

/// A project's newest build for the instance, and the projects it needs,
/// installed. Returns the files written.
pub async fn install(base: &Path, project: &str, kind: &str, game: &str, loader: &str) -> Result<Vec<String>> {
    let mut done = vec![];
    let mut queue = vec![project.to_string()];
    let mut seen = std::collections::HashSet::new();
    while let Some(p) = queue.pop() {
        if !seen.insert(p.clone()) { continue; }
        let is_root = p == project;
        let builds = versions_for(&p, game, if kind == "mod" { Some(loader) } else { None }).await?;
        let Some(b) = builds.first() else {
            if is_root { bail!("No build of it for Minecraft {game}{}", if kind == "mod" { format!(" on {loader}") } else { String::new() }); }
            continue;
        };
        let file = b["files"].as_array().and_then(|f| f.iter().find(|x| x["primary"] == true).or(f.first()))
            .ok_or_else(|| anyhow!("that build has no file"))?;
        let path = download_into(base, if is_root { kind } else { "mod" }, false,
            file["url"].as_str().unwrap_or(""), file.pointer("/hashes/sha1").and_then(|h| h.as_str())).await?;
        done.push(path.file_name().unwrap().to_string_lossy().into_owned());
        for d in b["dependencies"].as_array().into_iter().flatten() {
            if d["dependency_type"] == "required" { if let Some(id) = d["project_id"].as_str() { queue.push(id.to_string()); } }
        }
    }
    Ok(done)
}

/// The jars, packs and shaders in an instance, by folder.
pub fn list_content(root: &Path) -> Value {
    let mut out = serde_json::Map::new();
    for dir in ["mods", "resourcepacks", "shaderpacks", "datapacks"] {
        let mut files: Vec<Value> = std::fs::read_dir(root.join(dir)).map(|r| r.flatten().filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok()?;
            Some(json!({ "name": name, "size": meta.len(), "enabled": !name.ends_with(".disabled"), "isDir": meta.is_dir() }))
        }).collect()).unwrap_or_default();
        files.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
        out.insert(dir.into(), Value::Array(files));
    }
    Value::Object(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folders() {
        assert_eq!(folder_for("datapack", false).unwrap(), "datapacks");
        assert_eq!(folder_for("datapack", true).unwrap(), "world/datapacks");
        assert!(folder_for("nonsense", false).is_err());
    }
}
