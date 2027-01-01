//! Updates from the GitHub releases, as the Electron launcher does them: the
//! newest release's asset for this system, downloaded and run. A check is
//! remembered for an hour unless forced.
//!
//! Update channels: Stable is the releases marked latest. A beta channel is
//! every release tagged with its prefix and a version ("B2.0.0"), published
//! without being marked latest. The channels are betas.json on the main
//! branch. This build knows which channel it belongs to (REDSTONE_CHANNEL and
//! REDSTONE_CHANNEL_PREFIX, set by the release workflow; a build without them
//! is Stable). Its own channel updates as usual; choosing another one offers
//! that channel's newest release as a switch, installed in place of this one.

use anyhow::{bail, Context, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const RELEASES: &str = "https://api.github.com/repos/tggamesyt/redstone-launcher/releases";
const BETAS_URL: &str = "https://raw.githubusercontent.com/TGGamesYT/redstone-launcher/main/betas.json";

/// The channel this build was released on, and its tag prefix.
/// (build.rs: the workflow's REDSTONE_CHANNEL, else the checkout's branch.)
pub const THIS_CHANNEL: &str = env!("REDSTONE_CHANNEL_BUILT");
pub const THIS_PREFIX: &str = env!("REDSTONE_PREFIX_BUILT");

pub fn asset_name() -> Option<&'static str> {
    match std::env::consts::OS {
        "windows" => Some("Redstone-Launcher.exe"),
        "linux" => Some("Redstone-Launcher.AppImage"),
        "macos" => Some("Redstone-Launcher.dmg"),
        _ => None,
    }
}

/// Is `latest` (x.y.z) newer than `current`? Missing parts count as 0.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let parts = |s: &str| s.split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    let (l, c) = (parts(latest), parts(current));
    for i in 0..l.len().max(c.len()) {
        let (a, b) = (l.get(i).copied().unwrap_or(0), c.get(i).copied().unwrap_or(0));
        if a != b { return a > b; }
    }
    false
}

/// "B2.0.0" -> "2.0.0" for prefix "B"; with no prefix, a stable tag: a bare
/// version ("1.23.3" or "v1.23.3").
pub fn version_in_tag(tag: &str, prefix: &str) -> Option<String> {
    let rest = if prefix.is_empty() { tag.strip_prefix(['v', 'V']).unwrap_or(tag) } else { tag.strip_prefix(prefix)? };
    rest.starts_with(|c: char| c.is_ascii_digit()).then(|| rest.to_string())
}

/// Stable's branch and the command that runs it from a checkout (betas.json
/// "stable"), as last read.
static STABLE: parking_lot::Mutex<Option<Value>> = parking_lot::const_mutex(None);
pub fn stable() -> Value { STABLE.lock().clone().unwrap_or_else(|| json!({ "branch": "main", "dev": "npm start" })) }

/// The beta channels: betas.json from the main branch, remembered for 15
/// minutes. Offline, at least this build's own channel.
pub async fn channels() -> Vec<Value> {
    static C: parking_lot::Mutex<Option<(Instant, Vec<Value>)>> = parking_lot::const_mutex(None);
    if let Some((at, v)) = C.lock().clone() { if at.elapsed() < Duration::from_secs(900) { return v; } }
    let clean = |j: &Value| -> Vec<Value> {
        j["channels"].as_array().into_iter().flatten().filter(|c| {
            c["id"].as_str().map(|i| !i.is_empty() && i != "stable").unwrap_or(false)
                && c["prefix"].as_str().map(|p| !p.is_empty() && p.chars().all(|ch| ch.is_ascii_alphabetic())).unwrap_or(false)
        }).map(|c| json!({ "id": c["id"], "prefix": c["prefix"], "name": c["name"].as_str().unwrap_or(c["id"].as_str().unwrap_or("")), "description": c["description"].as_str().unwrap_or(""), "branch": c["branch"], "dev": c["dev"],
            "store": if c["store"].is_object() { json!({ "how": c["store"]["how"].as_str().unwrap_or(""), "leave": c["store"]["leave"].as_str().unwrap_or("") }) } else { Value::Null } })).collect()
    };
    let list = match crate::http::get_json::<Value>(BETAS_URL).await {
        Ok(j) => {
            *STABLE.lock() = Some(json!({ "branch": j["stable"]["branch"].as_str().unwrap_or("main"), "dev": j["stable"]["dev"].as_str().unwrap_or("npm start") }));
            clean(&j)
        }
        Err(_) if THIS_CHANNEL != "stable" => vec![json!({ "id": THIS_CHANNEL, "prefix": THIS_PREFIX, "name": "This beta", "description": "" })],
        Err(_) => vec![],
    };
    *C.lock() = Some((Instant::now(), list.clone()));
    list
}

/// The channel chosen in Settings, or this build's own when none is.
pub fn selected(settings: &Value) -> String {
    settings["updateChannel"].as_str().filter(|c| !c.is_empty()).unwrap_or(THIS_CHANNEL).to_string()
}

static CACHE: parking_lot::Mutex<Option<(Instant, Value)>> = parking_lot::const_mutex(None);
pub fn forget() { *CACHE.lock() = None; }

pub async fn check(force: bool, want: &str) -> Value {
    if !force {
        if let Some((at, v)) = CACHE.lock().clone() { if at.elapsed() < Duration::from_secs(3600) && v["channel"] == want { return v; } }
    }
    let list = channels().await;
    let channel = list.iter().find(|c| c["id"] == want).cloned();
    let want = if channel.is_some() || want == "stable" { want.to_string() } else { "stable".to_string() };
    let switching = want != THIS_CHANNEL;
    let mut best: Option<(Value, String)> = None;
    let fetched: Result<()> = async {
        match &channel {
            None => {
                let r: Value = crate::http::get_json(&format!("{RELEASES}/latest")).await?;
                if let Some(v) = version_in_tag(r["tag_name"].as_str().unwrap_or(""), "") { best = Some((r, v)); }
            }
            Some(c) => {
                let prefix = c["prefix"].as_str().unwrap_or("");
                let all: Value = crate::http::get_json(&format!("{RELEASES}?per_page=100")).await?;
                for r in all.as_array().into_iter().flatten() {
                    if r["draft"] == true { continue; }
                    let Some(v) = version_in_tag(r["tag_name"].as_str().unwrap_or(""), prefix) else { continue };
                    if best.as_ref().map(|(_, b)| is_newer(&v, b)).unwrap_or(true) { best = Some((r.clone(), v)); }
                }
            }
        }
        Ok(())
    }.await;
    if let Err(e) = fetched { return json!({ "updateAvailable": false, "error": e.to_string() }); }
    // Within this build's channel, only a newer one; to another channel, its
    // newest, whatever the numbers say -- it is a different launcher. From a
    // checkout, another channel is a branch switch (Settings), not a download.
    if switching && dev_checkout().is_some() {
        let r = json!({ "updateAvailable": false, "devSwitch": true, "channel": want });
        *CACHE.lock() = Some((Instant::now(), r.clone()));
        return r;
    }
    let result = match best {
        Some((r, v)) if switching || is_newer(&v, crate::VERSION) => {
            let name = asset_name();
            match r["assets"].as_array().into_iter().flatten().find(|a| name.is_some() && a["name"].as_str() == name) {
                Some(a) => json!({ "updateAvailable": true, "version": if switching { r["tag_name"].clone() } else { json!(v) }, "switching": switching,
                    "channelName": channel.as_ref().map(|c| c["name"].clone()).unwrap_or(json!("Stable")),
                    "assetURL": a["browser_download_url"], "assetName": name, "channel": want }),
                None => json!({ "updateAvailable": false, "error": "No asset for this platform", "channel": want }),
            }
        }
        _ => json!({ "updateAvailable": false, "channel": want }),
    };
    *CACHE.lock() = Some((Instant::now(), result.clone()));
    result
}

/// Run from a checkout (a debug build made in the repository)? Its folder and
/// branch.
pub fn dev_checkout() -> Option<(PathBuf, String)> {
    if !cfg!(debug_assertions) || cfg!(target_os = "android") { return None; }
    let here = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let git = |a: &[&str]| std::process::Command::new("git").args(a).current_dir(&here).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    Some((PathBuf::from(git(&["rev-parse", "--show-toplevel"])?), git(&["rev-parse", "--abbrev-ref", "HEAD"])?))
}

/// Switches the checkout to another channel's branch (scripts/dev-switch.mjs
/// does the switch once this app has quit). True when the caller should quit.
pub async fn dev_switch(channel: &str) -> std::result::Result<String, Value> {
    let err = |m: String| json!({ "success": false, "error": m });
    let Some((repo, branch)) = dev_checkout() else { return Err(err("Not running from a checkout.".into())) };
    let list = channels().await;
    let stable = stable();
    let target = if channel == "stable" { stable.clone() } else {
        list.iter().find(|c| c["id"] == channel).cloned().ok_or_else(|| err("Unknown channel.".into()))?
    };
    let Some(to) = target["branch"].as_str().map(String::from) else { return Err(err("That channel names no branch in betas.json.".into())) };
    if to == branch { return Err(err(format!("This checkout is already on {branch}."))); }
    let here = list.iter().find(|c| c["branch"] == branch.as_str()).cloned().or_else(|| (stable["branch"] == branch.as_str()).then(|| stable.clone()));
    let git = |a: &[&str]| std::process::Command::new("git").args(a).current_dir(&repo).output();
    let st = git(&["status", "--porcelain", "--untracked-files=no"]).map_err(|e| err(format!("git: {e}")))?;
    if !st.status.success() { return Err(err(format!("git status failed: {}", String::from_utf8_lossy(&st.stderr).trim()))); }
    let lines: Vec<String> = String::from_utf8_lossy(&st.stdout).lines().filter(|l| !l.is_empty()).map(String::from).collect();
    if !lines.is_empty() {
        let n = lines.len();
        return Err(json!({ "success": false, "files": lines.iter().take(20).collect::<Vec<_>>(),
            "error": format!("This checkout has {n} uncommitted change{}. Commit or stash {} first.", if n == 1 { "" } else { "s" }, if n == 1 { "it" } else { "them" }) }));
    }
    let f = git(&["fetch", "origin", &to]).map_err(|e| err(format!("git: {e}")))?;
    if !f.status.success() { return Err(err(format!("git fetch origin {to} failed: {}", String::from_utf8_lossy(&f.stderr).trim()))); }
    let gd = git(&["rev-parse", "--git-dir"]).ok().map(|o| repo.join(String::from_utf8_lossy(&o.stdout).trim())).unwrap_or_else(|| repo.join(".git"));
    let dev_of = |c: &Value, d: &str| c["dev"].as_str().filter(|s| !s.is_empty()).unwrap_or(d).to_string();
    let req = json!({ "branch": to, "dev": dev_of(&target, if channel == "stable" { "npm start" } else { "npm run dev" }),
        "back": { "branch": branch, "dev": here.as_ref().map(|h| dev_of(h, "npm run dev")).unwrap_or_else(|| "npm run dev".into()) } });
    std::fs::write(gd.join("redstone-switch.json"), req.to_string()).map_err(|e| err(e.to_string()))?;
    if std::env::var("RL_DEV_RUNNER").as_deref() != Ok("1") {
        // Not started by npm run dev: a helper of its own waits for this app
        // to go and does the switch (a console window of its own on Windows).
        let tmp = std::env::temp_dir().join(format!("redstone-dev-switch-{}.mjs", std::process::id()));
        std::fs::copy(repo.join("scripts/dev-switch.mjs"), &tmp).map_err(|e| err(format!("scripts/dev-switch.mjs: {e}")))?;
        let pid = std::process::id().to_string();
        let spawned = if cfg!(windows) {
            let line = format!("start \"Redstone Launcher - switching edition\" cmd /k node \"{}\" --wait {pid} \"{}\"", tmp.display(), repo.display());
            let mut c = std::process::Command::new("cmd.exe");
            #[cfg(windows)] { use std::os::windows::process::CommandExt; c.raw_arg("/d /c").raw_arg(&line); }
            #[cfg(not(windows))] { c.arg(&line); }
            c.current_dir(&repo).spawn()
        } else {
            let log = std::fs::OpenOptions::new().create(true).append(true).open(gd.join("redstone-switch.log")).map_err(|e| err(e.to_string()))?;
            std::process::Command::new("node").arg(&tmp).args(["--wait", &pid]).arg(&repo)
                .stdin(std::process::Stdio::null()).stdout(log.try_clone().map_err(|e| err(e.to_string()))?).stderr(log)
                .current_dir(&repo).spawn()
        };
        spawned.map_err(|e| err(format!("Could not start the switch helper (is Node on PATH?): {e}")))?;
    }
    Ok(to)
}

/// Downloads `url` into `dir/name`, saying how far it has got as whole percents.
pub async fn download(url: &str, name: &str, dir: &Path, on: impl Fn(Value)) -> Result<PathBuf> {
    if name.contains(['/', '\\']) || name.starts_with('.') { bail!("bad file name"); }
    std::fs::create_dir_all(dir)?;
    let dest = dir.join(name);
    let r = reqwest::Client::builder().user_agent("RedstoneLauncher-Updater").build()?.get(url).send().await?;
    if !r.status().is_success() { bail!("Download failed. Status: {}", r.status().as_u16()); }
    let total = r.content_length().unwrap_or(0);
    let tmp = dest.with_extension("part");
    let mut f = tokio::fs::File::create(&tmp).await?;
    let (mut got, mut last) = (0u64, -1i64);
    let mut body = r.bytes_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.context("download")?;
        got += chunk.len() as u64;
        tokio::io::AsyncWriteExt::write_all(&mut f, &chunk).await?;
        let pct = if total > 0 { (got * 100 / total) as i64 } else { -2 };
        if pct != last { last = pct; on(json!({ "got": got, "total": total, "pct": if total > 0 { json!(pct) } else { Value::Null } })); }
    }
    tokio::io::AsyncWriteExt::flush(&mut f).await?;
    drop(f);
    std::fs::rename(&tmp, &dest)?;
    Ok(dest)
}

/// Runs a downloaded installer (or opens the disk image on a Mac). The caller
/// then quits the app.
pub fn install(file: &Path) -> Result<()> {
    match std::env::consts::OS {
        "windows" => { std::process::Command::new(file).spawn()?; }
        "linux" => {
            #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; std::fs::set_permissions(file, std::fs::Permissions::from_mode(0o755))?; }
            std::process::Command::new(file).spawn()?;
        }
        "macos" => { std::process::Command::new("open").arg(file).spawn()?; }
        _ => bail!("Updates are not installed this way on this system"),
    }
    Ok(())
}

/// Switching editions on Windows: the other edition's installer run silently
/// once this launcher has quit, then this edition uninstalled and the new one
/// started (assets/switch-edition.ps1, the same script as the Electron
/// edition's). Elsewhere, the installer as for an update.
pub fn switch_edition(file: &Path) -> Result<()> {
    if !cfg!(windows) { return install(file); }
    let q = |p: &Path| p.to_string_lossy().replace('\'', "''");
    let exe = std::env::current_exe()?;
    let script = include_str!("../assets/switch-edition.ps1")
        .replace("@INSTALLER@", &q(file)).replace("@OLDEXE@", &q(&exe)).replace("@PID@", &std::process::id().to_string());
    let path = std::env::temp_dir().join(format!("redstone-switch-{}.ps1", std::process::id()));
    std::fs::write(&path, script)?;
    // Through `cmd /c start`, as the Electron edition does: there, a
    // PowerShell started directly was killed as the launcher quit, and only
    // this way survived (switch-test.yml on main).
    let mut cmd = std::process::Command::new("cmd.exe");
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.raw_arg(format!("/d /c start \"\" /min powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File \"{}\"", path.display()));
        cmd.creation_flags(0x0800_0000);
    }
    cmd.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn newer() {
        assert!(super::is_newer("2.0.1", "2.0.0"));
        assert!(super::is_newer("1.24", "1.23.2"));
        assert!(!super::is_newer("1.23.2", "2.0.0"));
        assert!(!super::is_newer("2.0.0", "2.0.0"));
    }

    #[test]
    fn tags_by_channel() {
        use super::version_in_tag as v;
        assert_eq!(v("B2.0.0", "B").as_deref(), Some("2.0.0"));
        assert_eq!(v("1.23.3", "B"), None);
        assert_eq!(v("Beta", "B"), None);
        assert_eq!(v("1.23.3", "").as_deref(), Some("1.23.3"));
        assert_eq!(v("v1.23.3", "").as_deref(), Some("1.23.3"));
        assert_eq!(v("B2.0.0", ""), None);
    }
}
