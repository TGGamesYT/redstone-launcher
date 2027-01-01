//! What the backend needs from the window it runs behind: file dialogs and
//! opening things with the system. The Tauri app supplies it; tests and the
//! command line get `NoUi`.

use std::path::PathBuf;

#[derive(Clone, Debug, Default)]
pub struct Filter { pub name: String, pub extensions: Vec<String> }

pub trait Ui: Send + Sync {
    /// Files (or folders) to open; empty when cancelled.
    fn pick(&self, title: &str, filters: &[Filter], multiple: bool, folders: bool) -> Vec<PathBuf>;
    /// Where to save; None when cancelled.
    fn save_as(&self, title: &str, default_name: &str, filters: &[Filter]) -> Option<PathBuf>;
    /// The file `save_as` gave has been written. On a phone it was a file of
    /// the app's own, and this puts it where the person chose.
    fn finish_save(&self, _path: &std::path::Path) -> Result<(), String> { Ok(()) }
    /// Somebody else's site where the desktop opens a window: on a phone, a
    /// screen of its own, staying on `hosts`, its downloads whose names match
    /// `keep` saved into `dir`. Blocks until it is closed: (saved, refused).
    fn open_site(&self, _url: &str, _title: &str, _hosts: &[String], _dir: Option<&std::path::Path>, _keep: Option<&str>) -> Option<(Vec<PathBuf>, Vec<String>)> { None }
    /// The home-screen widgets' data was written again (a phone redraws them).
    fn widgets_changed(&self, _dir: &std::path::Path) {}
    /// A shortcut on the phone's home screen that opens `link`.
    /// Runs `java <args>` in `dir` (a phone, where Java is part of the app
    /// and cannot be started as a program): the process id, or why not.
    fn run_java(&self, _dir: &std::path::Path, _args: &[String], _major: u32, _ram_mb: u64) -> Result<u32, String> { Err("Not on this system".into()) }
    /// How to run Java of a major version as a program of its own (a phone:
    /// through Android's loader), or None where it cannot be.
    fn java_command(&self, _major: u32) -> Option<crate::servers::JavaCmd> { None }
    /// How many servers run as this app's own programs: a phone keeps the
    /// app alive (a notification) while there are any.
    fn servers_attached(&self, _count: usize) {}
    /// Amethyst, on a phone: its settings (`prefs`, `setPref`) and what its
    /// launcher has buttons for (`action`). See AmethystSettings.kt.
    fn amethyst(&self, _cmd: &str, _args: &serde_json::Value) -> Result<serde_json::Value, String> { Err("Not on this system".into()) }
    fn pin_shortcut(&self, _id: &str, _label: &str, _link: &str, _png: Option<&[u8]>) -> Result<(), String> { Err("Not on this system".into()) }
    /// A folder or file in the system's file manager / default app.
    fn open_path(&self, path: &std::path::Path) -> bool;
    /// The file manager open on the folder holding `path`, with it selected.
    /// Where the system cannot select one, the folder is opened.
    fn reveal_path(&self, path: &std::path::Path) -> bool { self.open_path(path.parent().unwrap_or(path)) }
    /// The developer tools of the main window, opened or closed. False where
    /// there are none.
    fn toggle_devtools(&self) -> bool { false }
    /// Whether the window's webview answers its own DevTools shortcuts
    /// (Ctrl+Shift+I, F12, Inspect): only with launcher dev mode and its
    /// DevTools option on.
    fn allow_devtools(&self, _on: bool) {}
    fn open_url(&self, url: &str) -> bool;
    /// Restart the whole app.
    fn relaunch(&self) {}
    /// Close the app (an installer was started that replaces it).
    fn quit(&self) {}
    /// Load another page in the main window (the welcome pages hand over to the shell).
    fn navigate(&self, _page: &str) {}
    /// Another window: one of the launcher's own pages (with the backend,
    /// handed `sticky` messages as soon as it listens for them), or someone
    /// else's web page with nothing of ours in it. Focuses it if it is open.
    fn open_window(&self, _w: &Window) -> bool { false }
    /// Back, reload, home (`url`) or external, in a window opened above.
    fn window_nav(&self, _label: &str, _action: &str, _home: &str) {}
    fn close_window(&self, _label: &str) {}
    /// The icon every window (and so the taskbar button) shows, as a PNG.
    fn set_window_icon(&self, _png: &[u8]) {}
    /// Whether this app can run a plugin's script in a sandbox of its own.
    fn plugin_scripts(&self) -> bool { false }
    /// Starts a plugin's script in its own hidden, sandboxed webview, which
    /// reaches the launcher only through Backend::plugin_message.
    fn plugin_start(&self, _id: &str) -> bool { false }
    /// Every plugin's webview, closed.
    fn plugin_stop_all(&self) {}
    /// Script run in a plugin's webview (the launcher asking for a check).
    fn plugin_eval(&self, _id: &str, _js: &str) -> bool { false }
}

/// Where a window's downloads go: `save` answers a file name with the path
/// to save it at (None refuses it), `done` hears how it went.
#[derive(Clone)]
pub struct Downloads {
    pub save: std::sync::Arc<dyn Fn(&str) -> Option<PathBuf> + Send + Sync>,
    pub done: std::sync::Arc<dyn Fn(&std::path::Path, bool) + Send + Sync>,
}

pub struct Window {
    pub label: String,
    /// A page of the launcher's ("adminpanel.html") or an https address.
    pub url: String,
    pub title: String,
    pub size: (f64, f64),
    pub min_size: (f64, f64),
    /// The launcher's own page: the shim and its own title bar.
    pub ours: bool,
    /// (channel, payload) delivered to the page's first listener for it.
    pub sticky: Vec<(String, serde_json::Value)>,
    /// Someone else's page: the hosts it may navigate within (anything else
    /// opens in the browser). Empty: anywhere.
    pub hosts: Vec<String>,
    pub downloads: Option<Downloads>,
}

pub struct NoUi;
impl Ui for NoUi {
    fn pick(&self, _: &str, _: &[Filter], _: bool, _: bool) -> Vec<PathBuf> { vec![] }
    fn save_as(&self, _: &str, _: &str, _: &[Filter]) -> Option<PathBuf> { None }
    fn open_path(&self, _: &std::path::Path) -> bool { false }
    fn open_url(&self, _: &str) -> bool { false }
}

pub fn filters(spec: &[(&str, &[&str])]) -> Vec<Filter> {
    spec.iter().map(|(n, e)| Filter { name: n.to_string(), extensions: e.iter().map(|x| x.to_string()).collect() }).collect()
}
