//! Updates from the GitHub releases, as the Electron launcher does them: the
//! newest release's asset for this system, downloaded and run. A check is
//! remembered for an hour unless forced.

use anyhow::{bail, Context, Result};
use futures::StreamExt;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LATEST: &str = "https://api.github.com/repos/tggamesyt/redstone-launcher/releases/latest";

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

static CACHE: parking_lot::Mutex<Option<(Instant, Value)>> = parking_lot::const_mutex(None);

pub async fn check(force: bool) -> Value {
    if !force {
        if let Some((at, v)) = CACHE.lock().clone() { if at.elapsed() < Duration::from_secs(3600) { return v; } }
    }
    let latest: Value = match crate::http::get_json(LATEST).await {
        Ok(v) => v,
        Err(e) => return json!({ "updateAvailable": false, "error": e.to_string() }),
    };
    let version = latest["tag_name"].as_str().unwrap_or("").trim_start_matches(['v', 'V']).to_string();
    let result = if version.is_empty() || !is_newer(&version, crate::VERSION) {
        json!({ "updateAvailable": false })
    } else {
        let name = asset_name();
        match latest["assets"].as_array().into_iter().flatten().find(|a| name.is_some() && a["name"].as_str() == name) {
            Some(a) => json!({ "updateAvailable": true, "version": version, "assetURL": a["browser_download_url"], "assetName": name }),
            None => json!({ "updateAvailable": false, "error": "No asset for this platform" }),
        }
    };
    *CACHE.lock() = Some((Instant::now(), result.clone()));
    result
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

#[cfg(test)]
mod tests {
    #[test]
    fn newer() {
        assert!(super::is_newer("2.0.1", "2.0.0"));
        assert!(super::is_newer("1.24", "1.23.2"));
        assert!(!super::is_newer("1.23.2", "2.0.0"));
        assert!(!super::is_newer("2.0.0", "2.0.0"));
    }
}
