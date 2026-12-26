//! Desktop shortcuts that open the launcher's redstonelauncher:// links: a
//! .url file on Windows, a .desktop file on Linux, a small .app on macOS,
//! with the icon wrapped as .ico / .icns (both can hold a PNG as it is), as
//! backend/shortcuts.js makes them.

use anyhow::Result;
use serde_json::Value;
use std::path::{Path, PathBuf};

pub const SCHEME: &str = "redstonelauncher";

fn png_size(png: &[u8]) -> (u32, u32) {
    if png.len() >= 24 { (u32::from_be_bytes(png[16..20].try_into().unwrap()), u32::from_be_bytes(png[20..24].try_into().unwrap())) } else { (256, 256) }
}

pub fn png_to_ico(png: &[u8]) -> Vec<u8> {
    let (w, h) = png_size(png);
    let mut v = vec![0, 0, 1, 0, 1, 0];
    v.push(if w >= 256 { 0 } else { w as u8 });
    v.push(if h >= 256 { 0 } else { h as u8 });
    v.extend_from_slice(&[0, 0, 1, 0, 32, 0]);
    v.extend_from_slice(&(png.len() as u32).to_le_bytes());
    v.extend_from_slice(&22u32.to_le_bytes());
    v.extend_from_slice(png);
    v
}

pub fn png_to_icns(png: &[u8]) -> Vec<u8> {
    let mut entry = b"ic08".to_vec();
    entry.extend_from_slice(&((8 + png.len()) as u32).to_be_bytes());
    entry.extend_from_slice(png);
    let mut v = b"icns".to_vec();
    v.extend_from_slice(&((8 + entry.len()) as u32).to_be_bytes());
    v.extend(entry);
    v
}

fn safe_name(s: &str) -> String {
    let t = regex::Regex::new(r#"[<>:"/\\|?*\x00-\x1f]+"#).unwrap().replace_all(s, " ").trim().to_string();
    if t.is_empty() { "shortcut".into() } else { t }
}

/// redstonelauncher://server?name=… or ://instance?id=…&…
pub fn deep_link(kind: &str, id: &str, name: &str, action: &Value) -> String {
    let mut q = url::form_urlencoded::Serializer::new(String::new());
    if kind == "server" { q.append_pair("name", if name.is_empty() { id } else { name }); }
    else {
        q.append_pair("id", id);
        for (k, v) in action.as_object().into_iter().flatten() {
            let v = match v { Value::Null => continue, Value::String(s) => s.clone(), o => o.to_string() };
            if !v.is_empty() { q.append_pair(k, &v); }
        }
    }
    format!("{SCHEME}://{kind}?{}", q.finish())
}

/// The shortcut file and its icon file (kept so it can be rewritten).
pub fn create(icons: &Path, kind: &str, id: &str, name: &str, action: &Value, png: Option<&[u8]>) -> Result<(PathBuf, Option<PathBuf>)> {
    let label = safe_name(if name.is_empty() { id } else { name });
    let url = deep_link(kind, id, name, action);
    let desktop = dirs::desktop_dir().or_else(|| dirs::home_dir().map(|h| h.join("Desktop"))).unwrap_or_else(|| PathBuf::from("."));
    std::fs::create_dir_all(&desktop)?;
    std::fs::create_dir_all(icons)?;
    if cfg!(windows) {
        let mut icon_line = String::new();
        let mut icon_path = None;
        if let Some(p) = png {
            let ip = icons.join(format!("{label}.ico"));
            std::fs::write(&ip, png_to_ico(p))?;
            icon_line = format!("IconFile={}\nIconIndex=0\n", ip.display());
            icon_path = Some(ip);
        }
        let file = desktop.join(format!("{label}.url"));
        std::fs::write(&file, format!("[InternetShortcut]\nURL={url}\n{icon_line}"))?;
        return Ok((file, icon_path));
    }
    if cfg!(target_os = "macos") {
        let app = desktop.join(format!("{label}.app"));
        let (macos, res) = (app.join("Contents/MacOS"), app.join("Contents/Resources"));
        std::fs::create_dir_all(&macos)?;
        std::fs::create_dir_all(&res)?;
        let mut icon_path = None;
        if let Some(p) = png { let ip = res.join("icon.icns"); std::fs::write(&ip, png_to_icns(p))?; icon_path = Some(ip); }
        std::fs::write(app.join("Contents/Info.plist"), format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n<plist version=\"1.0\"><dict>\n<key>CFBundleName</key><string>{label}</string>\n<key>CFBundleExecutable</key><string>run</string>\n<key>CFBundlePackageType</key><string>APPL</string>\n{}</dict></plist>\n",
            if icon_path.is_some() { "<key>CFBundleIconFile</key><string>icon</string>\n" } else { "" }))?;
        let run = macos.join("run");
        std::fs::write(&run, format!("#!/bin/bash\nopen \"{url}\"\n"))?;
        set_exec(&run);
        return Ok((app, icon_path));
    }
    let mut icon_path = None;
    if let Some(p) = png { let ip = icons.join(format!("{label}.png")); std::fs::write(&ip, p)?; icon_path = Some(ip); }
    let exe = std::env::current_exe().unwrap_or_default();
    let file = desktop.join(format!("{label}.desktop"));
    std::fs::write(&file, format!("[Desktop Entry]\nType=Application\nName={label}\nExec=\"{}\" \"{url}\"\n{}Terminal=false\nCategories=Game;\n",
        exe.display(), icon_path.as_ref().map(|i| format!("Icon={}\n", i.display())).unwrap_or_default()))?;
    set_exec(&file);
    Ok((file, icon_path))
}

/// An icon file written again from a new PNG, in the format its name says.
pub fn rewrite_icon(icon: &Path, png: &[u8]) -> bool {
    let ext = icon.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let data = match ext.as_str() { "ico" => png_to_ico(png), "icns" => png_to_icns(png), _ => png.to_vec() };
    std::fs::write(icon, data).is_ok()
}

#[allow(unused_variables)]
fn set_exec(p: &Path) {
    #[cfg(unix)]
    { use std::os::unix::fs::PermissionsExt; let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o755)); }
}

/// The page a shortcut's link opens in the shell, as the Electron launcher
/// routed it: a server's page (and start it), or the instance's.
pub fn page_for(link: &str) -> Option<String> {
    let u = url::Url::parse(link).ok()?;
    if u.scheme() != SCHEME { return None; }
    let get = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned()).unwrap_or_default();
    match u.host_str()? {
        "server" => Some(format!("server.html?srv={}&action=start", urlencoding::encode(&get("name")))),
        "instance" => {
            let mut q = url::form_urlencoded::Serializer::new(String::new());
            for (k, v) in u.query_pairs() { if k != "i" && k != "shortcut" { q.append_pair(&k, &v); } }
            q.append_pair("i", &get("id"));
            q.append_pair("shortcut", "1");
            Some(format!("instances.html?{}", q.finish()))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn links() {
        let l = deep_link("instance", "My Pack", "", &json!({ "mode": "play", "account": 12, "x": null }));
        assert_eq!(l, "redstonelauncher://instance?id=My+Pack&mode=play&account=12");
        assert_eq!(page_for(&l).unwrap(), "instances.html?id=My+Pack&mode=play&account=12&i=My+Pack&shortcut=1");
        assert_eq!(page_for(&deep_link("server", "s 1", "", &Value::Null)).unwrap(), "server.html?srv=s%201&action=start");
        let ico = png_to_ico(&[0x89, b'P', b'N', b'G', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0, 0, 32]);
        assert_eq!(&ico[..8], &[0, 0, 1, 0, 1, 0, 32, 32]);
    }
}
