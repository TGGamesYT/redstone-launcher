//! The Tauri app: one window showing the launcher's pages, and the Rust
//! backend (crates/redstone-core) answering them. The desktop shows the same
//! pages as the Electron app did; the phone shows its own (mobile/).

use redstone_core::{ipc::Backend, Emitter, Paths};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter as _, Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "android")]
mod android;

const SHIM: &str = include_str!("electron-shim.js");

/// The backend's messages to the pages, as one Tauri event that the shim
/// hands to the page's ipcRenderer.on listeners by channel.
struct ToPages(AppHandle);
impl Emitter for ToPages {
    fn emit(&self, channel: &str, payload: Value) {
        let _ = self.0.emit("ipc", json!({ "channel": channel, "payload": payload }));
    }
}

struct State(Arc<Backend>);

#[derive(serde::Serialize)]
struct Answer { ported: bool, value: Value }

#[tauri::command]
async fn ipc_invoke(state: tauri::State<'_, State>, channel: String, args: Vec<Value>) -> Result<Answer, String> {
    match state.0.invoke(&channel, args).await {
        Ok(Some(value)) => Ok(Answer { ported: true, value }),
        Ok(None) => { note_unported(&channel); Ok(Answer { ported: false, value: Value::Null }) }
        Err(e) => Err(format!("{e:#}")),
    }
}

// Async so it runs on Tauri's Tokio runtime: what a send starts (a launch, a
// sign-in) is spawned onto it. A plain command runs on the main thread,
// where there is no runtime to spawn on.
#[tauri::command]
async fn ipc_send(state: tauri::State<'_, State>, channel: String, args: Vec<Value>) -> Result<bool, String> {
    let ok = state.0.send(&channel, args);
    if !ok { note_unported(&channel); }
    Ok(ok)
}

/// Says once, on the console, which channel a page asked for that the Rust
/// backend does not have yet: what to port next.
fn note_unported(channel: &str) {
    static SEEN: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    let mut seen = SEEN.lock().unwrap();
    if !seen.iter().any(|c| c == channel) { seen.push(channel.to_string()); eprintln!("[not ported yet] {channel}"); }
}

#[tauri::command]
fn open_external(app: AppHandle, url: String) -> Result<(), String> {
    use tauri_plugin_opener::OpenerExt;
    let r = if url.starts_with("http://") || url.starts_with("https://") || url.starts_with("mailto:") {
        app.opener().open_url(url, None::<&str>)
    } else {
        app.opener().open_path(url, None::<&str>)
    };
    r.map_err(|e| e.to_string())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    builder
        .setup(|app| {
            let handle = app.handle().clone();
            let mobile = cfg!(mobile);
            let paths = if mobile {
                Paths::at(app.path().app_data_dir()?)
            } else {
                Paths::desktop_default()
            };
            #[cfg(target_os = "android")]
            let handoff: Option<Arc<dyn redstone_core::ipc::GameHandoff>> = Some(Arc::new(android::Amethyst::register(app, paths.data.clone())?));
            #[cfg(not(target_os = "android"))]
            let handoff: Option<Arc<dyn redstone_core::ipc::GameHandoff>> = None;
            let backend = Backend::new(paths, Arc::new(ToPages(handle)), handoff, mobile);
            // Where it opens: the phone's own pages; on the desktop the
            // welcome pages until they have been gone through, as before.
            // REDSTONE_MOBILE_UI=1 shows the phone's pages in a phone-sized
            // desktop window, for working on them without a phone.
            let phone_ui = mobile || std::env::var_os("REDSTONE_MOBILE_UI").is_some();
            let first = if phone_ui { "mobile/index.html".to_string() } else {
                let done = backend.store.get("welcomeDone").and_then(|v| v.as_bool()).unwrap_or(false);
                if done { "shell.html".into() } else { "welcome.html".into() }
            };
            app.manage(State(backend));
            let mut w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(first.into()))
                .initialization_script_for_all_frames(SHIM);
            #[cfg(desktop)]
            {
                // The pages draw their own title bar, as they did in Electron.
                w = if phone_ui {
                    w.title("Redstone Launcher (phone)").inner_size(412.0, 860.0)
                } else {
                    w.title("Redstone Launcher").inner_size(1280.0, 800.0).min_inner_size(900.0, 600.0).decorations(false)
                };
            }
            w.build()?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ipc_invoke, ipc_send, open_external, window_control])
        .run(tauri::generate_context!())
        .expect("error while running Redstone Launcher");
}

/// The title bar's buttons (min-app, max-app, close-app in the Electron app).
#[tauri::command]
fn window_control(window: tauri::WebviewWindow, action: String) -> Result<(), String> {
    #[cfg(desktop)]
    {
        let r = match action.as_str() {
            "minimize" => window.minimize(),
            "maximize" => if window.is_maximized().unwrap_or(false) { window.unmaximize() } else { window.maximize() },
            "close" => window.close(),
            "drag" => window.start_dragging(),
            _ => Ok(()),
        };
        return r.map_err(|e| e.to_string());
    }
    #[allow(unreachable_code)]
    { let _ = (window, action); Ok(()) }
}
