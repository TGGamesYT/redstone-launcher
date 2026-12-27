//! Where everything is. The same layout as the Electron launcher's
//! `app.getPath("userData")`, so an existing install's instances and
//! accounts are picked up as they are.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Paths {
    pub data: PathBuf,
}

impl Paths {
    /// The folder the Electron app kept its data in: `<config dir>/Redstone Launcher`
    /// (%APPDATA% on Windows, ~/Library/Application Support on macOS,
    /// ~/.config on Linux). The phone app passes its own folder instead.
    pub fn desktop_default() -> Self {
        let base = dirs::config_dir().unwrap_or_else(|| PathBuf::from("."));
        Self::at(base.join("Redstone Launcher"))
    }

    pub fn at(data: impl Into<PathBuf>) -> Self {
        let data = data.into();
        let _ = std::fs::create_dir_all(&data);
        Self { data }
    }

    pub fn profiles(&self) -> PathBuf { self.data.join("profiles.json") }
    pub fn players(&self) -> PathBuf { self.data.join("players.json") }
    /// electron-store's file: settings and other remembered values, one JSON object.
    pub fn config(&self) -> PathBuf { self.data.join("config.json") }
    pub fn clients(&self) -> PathBuf { self.data.join("client") }
    pub fn assets(&self) -> PathBuf { self.data.join("assets") }
    pub fn runtimes(&self) -> PathBuf { self.data.join("runtimes") }
    pub fn cache(&self) -> PathBuf { self.data.join("cache") }

    /// An instance's folder: its game directory, which also holds the
    /// `versions` and `libraries` it runs from. A dev instance (a mod project)
    /// is its project's own run folder instead.
    pub fn instance_root(&self, id: &str, project_dir: Option<&str>) -> PathBuf {
        match project_dir {
            Some(d) if !d.is_empty() => PathBuf::from(d),
            _ => self.clients().join(id),
        }
    }
}

/// A folder name Windows accepts, from whatever a person typed: its forbidden
/// characters and control characters turned to spaces, runs of space folded,
/// and no trailing dot or space. The same rule as the Electron launcher's.
pub fn safe_folder_name(name: &str) -> String {
    let mut s: String = name
        .chars()
        .map(|c| if "<>:\"/\\|?*".contains(c) || (c as u32) < 0x20 { ' ' } else { c })
        .collect();
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    while s.ends_with('.') || s.ends_with(' ') { s.pop(); }
    const RESERVED: [&str; 22] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9"];
    let stem = s.split('.').next().unwrap_or("").to_ascii_uppercase();
    if RESERVED.contains(&stem.as_str()) { s = format!("_{s}"); }
    // Windows limits the whole path, so long names are cut.
    if s.chars().count() > 64 {
        s = s.chars().take(64).collect::<String>();
        s = s.trim().to_string();
        while s.ends_with('.') || s.ends_with(' ') { s.pop(); }
    }
    if s.is_empty() { "Instance".into() } else { s }
}

static FILE_URL_BASE: once_cell::sync::OnceCell<String> = once_cell::sync::OnceCell::new();

/// How the app's webview loads a file on disk. Electron took file:// URLs;
/// Tauri serves them through its asset protocol, whose address it sets here
/// at start ("asset://localhost/" or "http://asset.localhost/").
pub fn set_file_url_base(base: &str) { let _ = FILE_URL_BASE.set(base.to_string()); }

/// A URL for a file on disk that the pages can show.
pub fn file_url(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    match FILE_URL_BASE.get() {
        Some(base) => format!("{base}{}", url::form_urlencoded::byte_serialize(s.as_bytes()).collect::<String>().replace('+', "%20")),
        None => url::Url::from_file_path(p).map(|u| u.to_string()).unwrap_or_else(|_| format!("file://{s}")),
    }
}

/// The file a URL from `file_url` (or a file:// one) names.
pub fn path_from_file_url(u: &str) -> Option<PathBuf> {
    if u.starts_with("file://") { return url::Url::parse(u).ok()?.to_file_path().ok(); }
    // A `?` or `#` in the path itself is always encoded by `file_url`, so a
    // bare one starts a query (a cache-buster) that is not part of the name.
    let configured = FILE_URL_BASE.get().map(|s| s.as_str());
    for base in ["asset://localhost/", "http://asset.localhost/", "https://asset.localhost/"].into_iter().chain(configured) {
        if let Some(rest) = u.strip_prefix(base) {
            let rest = rest.split(['?', '#']).next().unwrap_or(rest);
            return Some(PathBuf::from(urlencoding::decode(rest).ok()?.into_owned()));
        }
    }
    None
}

/// `rel` under `root`, refusing anything that would land outside it.
pub fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.replace('\\', "/");
    if rel.starts_with('/') || rel.split('/').any(|p| p == "..") || rel.contains(':') { return None; }
    Some(root.join(rel))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_names() {
        assert_eq!(safe_folder_name("My: Pack?"), "My Pack");
        assert_eq!(safe_folder_name("trail. "), "trail");
        assert_eq!(safe_folder_name("con"), "_con");
        assert_eq!(safe_folder_name("  "), "Instance");
    }
    #[test]
    fn no_escape() {
        let r = Path::new("/x");
        assert!(inside(r, "../a").is_none());
        assert!(inside(r, "mods/a.jar").is_some());
    }
}
