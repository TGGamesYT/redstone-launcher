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

/// A fresh name for the app's icon each time: the shells cache an icon by
/// its file, so writing the same name again left the old picture showing.
fn fresh_icon_path(dir: &Path, ext: &str) -> PathBuf {
    let ms = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
    let mut n = ms;
    let mut b36 = String::new();
    while n > 0 { b36.insert(0, std::char::from_digit((n % 36) as u32, 36).unwrap()); n /= 36; }
    dir.join(format!("app-{b36}{ext}"))
}
fn sweep_old_icons(dir: &Path, ext: &str, keep: &Path, still_used: &std::collections::HashSet<String>) {
    let re = regex::Regex::new(&format!(r"^app(-[0-9a-z]+)?{}$", regex::escape(ext))).unwrap();
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().into_owned();
        if !re.is_match(&n) || e.path() == keep { continue; }
        if still_used.contains(&e.path().to_string_lossy().to_lowercase()) { continue; }
        let _ = std::fs::remove_file(e.path());
    }
}

/// Every shortcut that starts this program, pointed at a new icon: the
/// desktop's, the Start menu's and the pinned ones on Windows (through one
/// PowerShell, then the shell told), the .desktop entries on Linux. What
/// was changed and what was left, as backend/shortcuts.js reports it.
/// `only_broken`: only shortcuts whose icon is one of ours that is gone (the
/// blank page on the taskbar), as checked at start.
pub async fn set_app_shortcut_icon(dir: &Path, png: &[u8], app_name: &str, exec: &Path, desktop_only: bool, only_broken: bool) -> Value {
    let _ = std::fs::create_dir_all(dir);
    let (mut updated, mut skipped): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let want = app_name.to_lowercase().split(' ').next().unwrap_or("").to_string();
    let home = dirs::home_dir().unwrap_or_default();
    let desktop = dirs::desktop_dir();
    if cfg!(windows) {
        let ico = fresh_icon_path(dir, ".ico");
        if let Err(e) = std::fs::write(&ico, png_to_ico(png)) { return serde_json::json!({ "updated": [], "skipped": [e.to_string()] }); }
        let roaming = home.join("AppData").join("Roaming").join("Microsoft");
        let start_menus = vec![roaming.join("Windows").join("Start Menu").join("Programs"),
            PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| "C:\\ProgramData".into())).join("Microsoft").join("Windows").join("Start Menu").join("Programs")];
        let mut places: Vec<PathBuf> = desktop.clone().into_iter().collect();
        if !desktop_only {
            places.extend(start_menus.iter().cloned());
            places.push(roaming.join("Internet Explorer").join("Quick Launch").join("User Pinned").join("TaskBar"));
            places.push(roaming.join("Internet Explorer").join("Quick Launch").join("User Pinned").join("StartMenu"));
            for sm in &start_menus {
                for d in std::fs::read_dir(sm).into_iter().flatten().flatten() {
                    if d.file_type().map(|t| t.is_dir()).unwrap_or(false) && d.file_name().to_string_lossy().to_lowercase().contains(&want) { places.push(d.path()); }
                }
            }
        }
        let mut links = vec![];
        for place in &places {
            for e in std::fs::read_dir(place).into_iter().flatten().flatten() {
                let n = e.file_name().to_string_lossy().to_lowercase();
                if n.ends_with(".lnk") && n.contains(&want) { links.push(e.path()); }
            }
        }
        let mut refs = std::collections::HashSet::new();
        // The same shortcuts, unchanged, already found to start another copy
        // of the launcher (a development build, say): PowerShell is not asked
        // again on every icon change.
        static NONE_OURS: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);
        let seen = {
            let mut k: Vec<String> = links.iter().map(|l| format!("{}@{:?}", l.display(), std::fs::metadata(l).and_then(|m| m.modified()).ok())).collect();
            k.sort();
            format!("{}|{}|{}", exec.display(), only_broken, k.join(";"))
        };
        if links.is_empty() && !only_broken { skipped.push("no shortcut found to change".into()); }
        else if NONE_OURS.lock().unwrap().as_deref() == Some(seen.as_str()) { skipped.push("none of the shortcuts start this copy of the launcher".into()); }
        else {
            let q = |v: &Path| v.to_string_lossy().replace('\'', "''");
            let (target, mine, icop) = (q(exec), q(dir), q(&ico));
            // At start (only_broken), also one of this program's own that does
            // not show one of our icons yet: what an installer just made (a
            // new install, or a switch between editions), which points at the
            // program's built-in icon and was otherwise left on it until the
            // theme next changed. Once pointed into our folder it is left be.
            let decide = if only_broken { format!("$do=($gone -or ($ours -and -not ($i -and $i.ToLower().StartsWith('{mine}'.ToLower()))));") } else { "$do=($ours -or $gone);".to_string() };
            let mut ps = String::from("$sh=New-Object -ComObject WScript.Shell;$u=@();");
            for lnk in &links {
                let l = q(lnk);
                ps += &format!("try{{$s=$sh.CreateShortcut('{l}');$i=($s.IconLocation -split ',')[0];\
                    $gone=($i -and $i.ToLower().StartsWith('{mine}'.ToLower()) -and -not (Test-Path -LiteralPath $i));\
                    $ours=([IO.Path]::GetFullPath($s.TargetPath) -ieq [IO.Path]::GetFullPath('{target}'));{decide}\
                    if($do){{$s.IconLocation='{icop},0';$s.Save();$u+='{l}';$i='{icop}';Write-Output ('OK ' + '{l}')}}else{{Write-Output ('SKIP ' + '{l}')}}\
                    if($i){{Write-Output ('REF ' + $i)}}}}catch{{Write-Output ('FAIL ' + '{l}' + ': ' + $_.Exception.Message)}};");
            }
            ps += "if($u.Count -gt 0){$sig='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode)]public static extern void SHChangeNotify(int wEventId,uint uFlags,string dwItem1,IntPtr dwItem2);';\
                $t=Add-Type -MemberDefinition $sig -Name Sh -Namespace W -PassThru;foreach($p in $u){$t::SHChangeNotify(0x00002000,0x0005,$p,[IntPtr]::Zero)}}";
            let mut cmd = tokio::process::Command::new("powershell.exe");
            cmd.args(["-NoProfile", "-NonInteractive", "-Command", &ps]);
            #[cfg(windows)]
            { cmd.creation_flags(0x0800_0000); }
            match tokio::time::timeout(std::time::Duration::from_secs(30), cmd.output()).await {
                Ok(Ok(o)) => for line in String::from_utf8_lossy(&o.stdout).lines() {
                    let t = line.trim();
                    if let Some(f) = t.strip_prefix("FAIL ") { skipped.push(f.to_string()); }
                    else if let Some(r) = t.strip_prefix("REF ") { refs.insert(r.to_lowercase()); }
                    else if let Some(u) = t.strip_prefix("OK ") { updated.push(u.to_string()); }
                    else if let Some(sk) = t.strip_prefix("SKIP ").filter(|_| !only_broken) { skipped.push(format!("{}: starts another copy of the launcher", Path::new(sk).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default())); }
                },
                Ok(Err(e)) => skipped.push(e.to_string()),
                Err(_) => skipped.push("PowerShell took too long".into()),
            }
        }
        if updated.is_empty() { let _ = std::fs::remove_file(&ico); }
        if updated.is_empty() && !skipped.iter().any(|s| !s.contains("another copy")) && !links.is_empty() { *NONE_OURS.lock().unwrap() = Some(seen); }
        let mut refreshed = Value::Null;
        if !updated.is_empty() && !desktop_only {
            sweep_old_icons(dir, ".ico", &ico, &refs);
            let ie4 = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())).join("System32").join("ie4uinit.exe");
            // Both without a window: the PowerShell here, started plainly, was
            // a console window popping up at every icon change.
            let hidden = |c: &mut tokio::process::Command| { #[cfg(windows)] { c.creation_flags(0x0800_0000); } let _ = &c; };
            let mut ie = tokio::process::Command::new(ie4);
            ie.arg("-show"); hidden(&mut ie);
            let mut said = match ie.output().await { Ok(_) => "ie4uinit ok".to_string(), Err(e) => format!("ie4uinit failed: {e}") };
            let assoc = "$sig='[DllImport(\"shell32.dll\")]public static extern void SHChangeNotify(int e,uint f,IntPtr a,IntPtr b);';$t=Add-Type -MemberDefinition $sig -Name ShA -Namespace W -PassThru;$t::SHChangeNotify(0x08000000,0x0000,[IntPtr]::Zero,[IntPtr]::Zero)";
            let mut na = tokio::process::Command::new("powershell.exe");
            na.args(["-NoProfile", "-NonInteractive", "-Command", assoc]); hidden(&mut na);
            said += &match na.output().await { Ok(_) => ", associations-changed sent".to_string(), Err(e) => format!(", associations-changed failed: {e}") };
            refreshed = Value::String(said);
        }
        return serde_json::json!({ "updated": updated, "skipped": skipped, "icon": ico, "refreshed": refreshed });
    }
    if cfg!(target_os = "macos") { return serde_json::json!({ "updated": [], "skipped": ["a macOS app's icon belongs to its signed bundle"] }); }
    let file = fresh_icon_path(dir, ".png");
    if let Err(e) = std::fs::write(&file, png) { return serde_json::json!({ "updated": [], "skipped": [e.to_string()] }); }
    let places: Vec<PathBuf> = desktop.into_iter().chain(std::iter::once(home.join(".local/share/applications"))).collect();
    let exec_s = exec.to_string_lossy().into_owned();
    let icon_re = regex::Regex::new(r"(?m)^Icon=.*$").unwrap();
    let head_re = regex::Regex::new(r"(?m)^\[Desktop Entry\]\s*$").unwrap();
    let mut found = 0;
    for place in places {
        for e in std::fs::read_dir(&place).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !n.to_lowercase().ends_with(".desktop") { continue; }
            let Ok(text) = std::fs::read_to_string(e.path()) else { continue };
            if !n.to_lowercase().contains(&want) && !text.contains(&exec_s) { continue; }
            found += 1;
            let line = format!("Icon={}", file.display());
            let next = if icon_re.is_match(&text) { icon_re.replace(&text, regex::NoExpand(&line)).into_owned() } else { head_re.replace(&text, regex::NoExpand(&format!("[Desktop Entry]\n{line}"))).into_owned() };
            match std::fs::write(e.path(), next) { Ok(()) => updated.push(e.path().to_string_lossy().into_owned()), Err(err) => skipped.push(format!("{n}: {err}")) }
        }
    }
    if found == 0 { skipped.push("no desktop entry found to change".into()); }
    if !updated.is_empty() { sweep_old_icons(dir, ".png", &file, &Default::default()); }
    serde_json::json!({ "updated": updated, "skipped": skipped, "icon": file })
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
        // A page of the launcher's own (the phone's widgets open these).
        "page" => {
            let p = get("p");
            let ok = regex::Regex::new(r"^[a-z_-]+\.html(\?[^#\s]*)?$").unwrap().is_match(&p);
            ok.then_some(p)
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
        assert_eq!(page_for("redstonelauncher://page?p=profile-manager.html").as_deref(), Some("profile-manager.html"));
        assert_eq!(page_for("redstonelauncher://page?p=https://evil.example/x.html"), None);
        let l = deep_link("instance", "My Pack", "", &json!({ "mode": "play", "account": 12, "x": null }));
        assert_eq!(l, "redstonelauncher://instance?id=My+Pack&mode=play&account=12");
        assert_eq!(page_for(&l).unwrap(), "instances.html?id=My+Pack&mode=play&account=12&i=My+Pack&shortcut=1");
        assert_eq!(page_for(&deep_link("server", "s 1", "", &Value::Null)).unwrap(), "server.html?srv=s%201&action=start");
        let ico = png_to_ico(&[0x89, b'P', b'N', b'G', 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0, 0, 32]);
        assert_eq!(&ico[..8], &[0, 0, 1, 0, 1, 0, 32, 32]);
    }
}
