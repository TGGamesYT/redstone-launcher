//! The file browsers of an instance, a server, and an opened mod or pack
//! (`client-fs:*`, `server-fs:*`, `remod-fs:*`): one implementation rooted at
//! a folder, refusing anything outside it, that also looks inside .zip files
//! and .gz files (read-only), and edits NBT.

use crate::nbt;
use anyhow::Result;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

/// `rel` under `root`, or None if it would leave it.
pub fn safe_path(root: &Path, rel: &str) -> Option<PathBuf> {
    let mut out = root.to_path_buf();
    let rel = rel.replace('\\', "/");
    for c in Path::new(rel.trim_start_matches('/')).components() {
        match c {
            Component::Normal(p) => out.push(p),
            Component::CurDir => {}
            Component::ParentDir => { if !out.pop() || !out.starts_with(root) { return None; } }
            _ => return None,
        }
    }
    if out.starts_with(root) { Some(out) } else { None }
}

/// If a part of the path is a .zip file, that file and the path inside it.
fn archive(root: &Path, rel: &str) -> Option<(PathBuf, String)> {
    let parts: Vec<&str> = rel.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let mut cur = root.to_path_buf();
    for (i, p) in parts.iter().enumerate() {
        if *p == ".." { return None; }
        cur.push(p);
        if p.to_ascii_lowercase().ends_with(".zip") && cur.is_file() { return Some((cur, parts[i + 1..].join("/"))); }
    }
    None
}

fn binary(b: &[u8]) -> bool { b[..b.len().min(8000)].contains(&0) }
fn is_zip(n: &str) -> bool { n.to_ascii_lowercase().ends_with(".zip") }

fn sort(entries: &mut [Value]) {
    entries.sort_by(|a, b| {
        let fa = a["isDir"].as_bool().unwrap_or(false) || a["isArchive"].as_bool().unwrap_or(false);
        let fb = b["isDir"].as_bool().unwrap_or(false) || b["isArchive"].as_bool().unwrap_or(false);
        fb.cmp(&fa).then_with(|| a["name"].as_str().unwrap_or("").to_lowercase().cmp(&b["name"].as_str().unwrap_or("").to_lowercase()))
    });
}

pub fn list(root: &Path, rel: &str) -> Value {
    if let Some((zip, inner)) = archive(root, rel) {
        let prefix = if inner.is_empty() { String::new() } else { format!("{}/", inner.trim_end_matches('/')) };
        let mut seen: std::collections::BTreeMap<String, Value> = Default::default();
        if let Ok(mut z) = std::fs::File::open(&zip).map_err(anyhow::Error::from).and_then(|f| Ok(zip::ZipArchive::new(f)?)) {
            for i in 0..z.len() {
                let Ok(e) = z.by_index(i) else { continue };
                let name = e.name().to_string();
                let Some(rest) = name.strip_prefix(&prefix) else { continue };
                if rest.is_empty() { continue; }
                match rest.find('/') {
                    None => { if !e.is_dir() { seen.insert(rest.into(), json!({ "name": rest, "isDir": false, "isArchive": is_zip(rest), "size": e.size() })); } }
                    Some(s) => { let f = &rest[..s]; seen.entry(f.into()).or_insert_with(|| json!({ "name": f, "isDir": true, "isArchive": false, "size": 0 })); }
                }
            }
        }
        let mut entries: Vec<Value> = seen.into_values().collect();
        sort(&mut entries);
        return json!({ "path": inner, "entries": entries, "readOnly": true });
    }
    let Some(dir) = safe_path(root, rel).filter(|d| d.is_dir()) else { return json!({ "path": rel, "entries": [] }) };
    let mut entries: Vec<Value> = std::fs::read_dir(&dir).map(|r| r.flatten().map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        let md = e.metadata().ok();
        let is_dir = md.as_ref().map(|m| m.is_dir()).unwrap_or(false);
        json!({ "name": name, "isDir": is_dir, "isArchive": !is_dir && is_zip(&name), "size": if is_dir { 0 } else { md.map(|m| m.len()).unwrap_or(0) } })
    }).collect()).unwrap_or_default();
    sort(&mut entries);
    json!({ "path": rel.replace('\\', "/"), "entries": entries })
}

pub fn read(root: &Path, rel: &str) -> Value {
    if let Some((zip, inner)) = archive(root, rel) {
        let r = (|| -> Result<Vec<u8>> {
            let mut z = zip::ZipArchive::new(std::fs::File::open(&zip)?)?;
            let mut e = z.by_name(&inner)?;
            if e.is_dir() { anyhow::bail!("Not a file"); }
            let mut b = vec![]; e.read_to_end(&mut b)?; Ok(b)
        })();
        return match r {
            Ok(b) if binary(&b) => json!({ "binary": true, "readOnly": true }),
            Ok(b) => json!({ "text": String::from_utf8_lossy(&b), "readOnly": true }),
            Err(e) => json!({ "error": if e.to_string().contains("Not a file") || e.to_string().contains("not found") { "Not a file".into() } else { e.to_string() } }),
        };
    }
    let Some(p) = safe_path(root, rel).filter(|p| p.is_file()) else { return json!({ "error": "Not a file" }) };
    let b = match std::fs::read(&p) { Ok(b) => b, Err(e) => return json!({ "error": e.to_string() }) };
    let gz = p.to_string_lossy().to_ascii_lowercase().ends_with(".gz") || (b.len() > 1 && b[0] == 0x1f && b[1] == 0x8b);
    if gz {
        let mut out = vec![];
        return match flate2::read::GzDecoder::new(&b[..]).read_to_end(&mut out) {
            Ok(_) if binary(&out) => json!({ "binary": true, "readOnly": true }),
            Ok(_) => json!({ "text": String::from_utf8_lossy(&out), "readOnly": true }),
            Err(e) => json!({ "error": format!("Could not decompress: {e}") }),
        };
    }
    if binary(&b) { json!({ "binary": true }) } else { json!({ "text": String::from_utf8_lossy(&b) }) }
}

fn ro() -> Value { json!({ "error": "Files inside archives are read-only" }) }
fn res(r: std::io::Result<()>) -> Value { match r { Ok(()) => json!({ "success": true }), Err(e) => json!({ "error": e.to_string() }) } }

pub fn write(root: &Path, rel: &str, text: &str) -> Value {
    if archive(root, rel).is_some() { return ro(); }
    let Some(p) = safe_path(root, rel) else { return json!({ "error": "Invalid path" }) };
    if p.to_string_lossy().to_ascii_lowercase().ends_with(".gz") { return json!({ "error": "Compressed files are read-only" }); }
    res((|| { if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; } std::fs::write(&p, text) })())
}

pub fn delete(root: &Path, rel: &str) -> Value {
    if archive(root, rel).is_some() { return ro(); }
    let Some(p) = safe_path(root, rel).filter(|p| p != root) else { return json!({ "error": "Invalid path" }) };
    res(if p.is_dir() { std::fs::remove_dir_all(&p) } else if p.exists() { std::fs::remove_file(&p) } else { Ok(()) })
}

pub fn new_entry(root: &Path, dir: &str, name: &str, folder: bool) -> Value {
    if name.is_empty() { return json!({ "error": "Invalid path" }); }
    let joined = if dir.trim_matches('/').is_empty() { name.to_string() } else { format!("{}/{name}", dir.trim_end_matches('/')) };
    let Some(p) = safe_path(root, &joined) else { return json!({ "error": "Invalid path" }) };
    if p.exists() { return json!({ "error": "Already exists" }); }
    res(if folder { std::fs::create_dir_all(&p) } else { (|| { if let Some(d) = p.parent() { std::fs::create_dir_all(d)?; } std::fs::write(&p, b"") })() })
}

pub fn copy_tree(a: &Path, b: &Path) -> std::io::Result<()> {
    if a.is_dir() {
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)? { let e = e?; copy_tree(&e.path(), &b.join(e.file_name()))?; }
        Ok(())
    } else {
        if let Some(d) = b.parent() { std::fs::create_dir_all(d)?; }
        std::fs::copy(a, b).map(|_| ())
    }
}

/// "name.ext" -> "name copy.ext", "name copy 2.ext", ...
pub fn copy(root: &Path, rel: &str) -> Value {
    if archive(root, rel).is_some() { return ro(); }
    let Some(p) = safe_path(root, rel).filter(|p| p != root && p.exists()) else { return json!({ "error": "Invalid path" }) };
    let dir = p.parent().unwrap_or(root);
    let fname = p.file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let (base, ext) = match fname.rfind('.') { Some(i) if i > 0 && !p.is_dir() => (fname[..i].to_string(), fname[i..].to_string()), _ => (fname.clone(), String::new()) };
    let mut dest = dir.join(format!("{base} copy{ext}"));
    let mut n = 2;
    while dest.exists() { dest = dir.join(format!("{base} copy {n}{ext}")); n += 1; }
    res(copy_tree(&p, &dest))
}

pub fn read_nbt(root: &Path, rel: &str) -> Value {
    let Some(p) = safe_path(root, rel).filter(|p| p.exists()) else { return json!({ "error": "Not found" }) };
    match std::fs::read(&p).map_err(anyhow::Error::from).and_then(|b| nbt::parse(&b)) {
        Ok((v, ty, gz)) => json!({ "json": serde_json::to_string_pretty(&v).unwrap_or_default(), "gzip": gz, "type": ty }),
        Err(e) => json!({ "error": e.to_string() }),
    }
}

pub fn write_nbt(root: &Path, rel: &str, text: &str, gzip: bool, ty: &str) -> Value {
    let Some(p) = safe_path(root, rel) else { return json!({ "error": "Invalid path" }) };
    let r = (|| -> Result<()> {
        let v: Value = serde_json::from_str(text)?;
        let mut out = nbt::write(&v, if ty.is_empty() { "big" } else { ty })?;
        if gzip { out = nbt::gzip(&out); }
        std::fs::write(&p, out)?; Ok(())
    })();
    match r { Ok(()) => json!({ "success": true }), Err(e) => json!({ "error": e.to_string() }) }
}

/// The shared channel set for one kind of root.
pub fn dispatch(root: &Path, op: &str, o: &Value) -> Option<Value> {
    let rel = o["path"].as_str().unwrap_or("");
    let s = |k: &str| o[k].as_str().unwrap_or("").to_string();
    Some(match op {
        "list" => list(root, rel),
        "read" => read(root, rel),
        "write" => write(root, rel, &s("text")),
        "delete" => delete(root, rel),
        "mkdir" => new_entry(root, rel, &s("folder"), true),
        "newfile" => new_entry(root, rel, &s("file"), false),
        "copy" => copy(root, rel),
        "read-nbt" => read_nbt(root, rel),
        "write-nbt" => write_nbt(root, rel, &s("json"), o["gzip"].as_bool().unwrap_or(false), &s("type")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browse_and_guard() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        assert_eq!(new_entry(r, "", "a", true)["success"], true);
        assert_eq!(write(r, "a/x.txt", "hi")["success"], true);
        assert_eq!(read(r, "a/x.txt")["text"], "hi");
        assert_eq!(copy(r, "a/x.txt")["success"], true);
        assert!(r.join("a/x copy.txt").exists());
        assert!(safe_path(r, "../etc").is_none());
        assert_eq!(delete(r, "")["error"], "Invalid path");
        let l = list(r, "a");
        assert_eq!(l["entries"].as_array().unwrap().len(), 2);
    }
}
