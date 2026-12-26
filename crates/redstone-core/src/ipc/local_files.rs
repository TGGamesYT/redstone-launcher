//! Content from this computer: picking it, reading it, adding it.

use super::{arg, s, Backend};
use crate::{local, profiles};
use anyhow::Result;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Arc;

const CONTENT_FILES: [(&str, &str, &[&str]); 6] = [
    ("mods", "Mods", &["jar"]), ("plugins", "Plugins", &["jar"]), ("resourcepacks", "Resource packs", &["zip"]),
    ("shaderpacks", "Shader packs", &["zip"]), ("datapacks", "Data packs", &["zip"]), ("schematics", "Schematics", &["litematic", "schematic", "schem", "nbt"]),
];

pub fn content_dir(b: &Backend, kind: &str, id: &str, tab: &str) -> PathBuf {
    if kind == "server" { b.server_root(id).join(if tab == "datapacks" { "world/datapacks" } else { tab }) }
    else { profiles::get(&b.paths, id).map(|x| profiles::root_of(&b.paths, &x)).unwrap_or_else(|| b.paths.clients().join(id)).join(tab) }
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    Ok(Some(match ch {
        "files:pickLocal" => {
            let server = o["server"].as_bool().unwrap_or(false);
            let title = if server { "Mods, plugins, worlds or data packs" } else { "Mods, resource packs, shader packs, data packs, worlds or schematics" };
            let picked = b.ui.pick(title, &crate::ui::filters(&[("Minecraft content", &["jar", "zip", "litematic", "schem", "schematic", "nbt"])]), true, false);
            if picked.is_empty() { return Ok(Some(json!({ "canceled": true }))); }
            let (mut files, mut unknown) = (vec![], vec![]);
            for f in picked {
                let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                match local::kind_of(&f) {
                    None => unknown.push(json!(name)),
                    Some(k) => {
                        b.picked.lock().insert(f.clone());
                        let mut e = json!({ "path": f, "name": name, "title": regex::Regex::new(r"(?i)\.(jar|zip)$").unwrap().replace(&name, "").into_owned() });
                        for (kk, v) in k.as_object().unwrap() { e[kk] = v.clone(); }
                        files.push(e);
                    }
                }
            }
            json!({ "files": files, "unknown": unknown })
        }
        "files:localInfo" => {
            let list: Vec<PathBuf> = o["paths"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(PathBuf::from)).filter(|p| b.picked.lock().contains(p)).collect();
            let infos = futures::future::join_all(list.iter().map(|p| local::info(p))).await;
            json!({ "files": infos })
        }
        "instance:addLocalFiles" => {
            let id = s(&o["profileId"]);
            let root = content_dir(b, "instance", &id, "");
            let (mut added, mut failed) = (vec![], vec![]);
            for f in o["files"].as_array().into_iter().flatten() {
                let src = PathBuf::from(s(&f["path"]));
                let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let r = (|| -> Result<()> {
                    if !b.picked.lock().contains(&src) || !src.exists() { anyhow::bail!("not a file picked here"); }
                    let k = local::kind_of(&src).ok_or_else(|| anyhow::anyhow!("not something an instance can take"))?;
                    let t = k["type"].as_str().unwrap_or("");
                    if t == "plugin" { anyhow::bail!("a server plugin, not for an instance"); }
                    if t == "world" { local::unzip_world(&src, &root.join("saves"))?; return Ok(()); }
                    let tab = local::TABS.iter().find(|(k, _)| *k == t).map(|x| x.1).ok_or_else(|| anyhow::anyhow!("no place for it"))?;
                    std::fs::create_dir_all(root.join(tab))?;
                    std::fs::copy(&src, root.join(tab).join(&name))?;
                    Ok(())
                })();
                match r { Ok(()) => added.push(name), Err(e) => failed.push(format!("{name} ({e})")) }
            }
            b.emit.emit("mods-changed", json!({ "type": "instance", "id": id }));
            json!({ "success": failed.is_empty(), "added": added, "failed": failed })
        }
        "content:addFiles" => {
            let tab = s(&o["tab"]);
            let Some((_, label, exts)) = CONTENT_FILES.iter().find(|x| x.0 == tab) else { return Ok(Some(json!({ "success": false, "error": format!("There is nowhere to put a {tab}") }))) };
            let picked = b.ui.pick(&format!("Add {}", label.to_lowercase()), &crate::ui::filters(&[(label, exts), ("All files", &["*"])]), true, false);
            if picked.is_empty() { return Ok(Some(json!({ "success": false, "canceled": true }))); }
            let kind = s(&o["type"]);
            let id = s(&o["id"]);
            let base = content_dir(b, &kind, &id, &tab);
            std::fs::create_dir_all(&base)?;
            let (mut added, mut failed) = (vec![], vec![]);
            for src in picked {
                let name = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                let (stem, ext) = match name.rfind('.') { Some(i) if i > 0 => (name[..i].to_string(), name[i..].to_string()), _ => (name.clone(), String::new()) };
                let mut dest = base.join(&name);
                let mut n = 1;
                while dest.exists() && dest != src { dest = base.join(format!("{stem}-{n}{ext}")); n += 1; }
                match std::fs::copy(&src, &dest) { Ok(_) => added.push(dest.file_name().unwrap().to_string_lossy().into_owned()), Err(e) => failed.push(json!({ "name": name, "why": e.to_string() })) }
            }
            if kind == "server" && tab == "resourcepacks" { crate::server_packs::add_to_order(&b.paths, &id, &added); }
            json!({ "success": true, "added": added, "failed": failed })
        }
        _ => return Ok(None),
    }))
}
