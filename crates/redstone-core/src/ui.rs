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
    /// A folder or file in the system's file manager / default app.
    fn open_path(&self, path: &std::path::Path) -> bool;
    fn open_url(&self, url: &str) -> bool;
    /// Restart the whole app.
    fn relaunch(&self) {}
    /// Close the app (an installer was started that replaces it).
    fn quit(&self) {}
    /// Load another page in the main window (the welcome pages hand over to the shell).
    fn navigate(&self, _page: &str) {}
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
