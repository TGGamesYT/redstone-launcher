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

/// A plugin's script runs in a hidden webview labelled with this and its id.
const PLUGIN_PREFIX: &str = "plugin-";

/// A plugin webview may not call the app's commands: its only way out is
/// the rlplugin: scheme below.
fn refuse_plugins(label: &str) -> Result<(), String> {
    if label.starts_with(PLUGIN_PREFIX) { Err("not for plugins".into()) } else { Ok(()) }
}

/// rlplugin://localhost/...: a plugin's page, its script, and what it may ask
/// for. Which plugin is asking is the webview's label, never the address.
async fn plugin_protocol(app: &AppHandle, label: &str, req: tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    use tauri::http::{header, Response};
    let reply = |status: u16, ty: &str, body: Vec<u8>| Response::builder().status(status).header(header::CONTENT_TYPE, ty)
        .header("Content-Security-Policy", redstone_core::plugins::HOST_CSP).body(body).unwrap();
    let Some(id) = label.strip_prefix(PLUGIN_PREFIX) else { return reply(403, "text/plain", b"not a plugin".to_vec()) };
    let Some(st) = app.try_state::<State>() else { return reply(503, "text/plain", vec![]) };
    let b = st.0.clone();
    let path = req.uri().path().trim_start_matches('/').to_string();
    match (req.method().as_str(), path.as_str()) {
        ("GET", "host.html") => reply(200, "text/html; charset=utf-8", redstone_core::plugins::HOST_HTML.as_bytes().to_vec()),
        ("GET", "shim.js") => reply(200, "text/javascript; charset=utf-8", redstone_core::plugins::SHIM_JS.as_bytes().to_vec()),
        ("GET", "plugin.js") => match b.plugins.wrapped_script(id) {
            Some(code) => reply(200, "text/javascript; charset=utf-8", code.into_bytes()),
            None => reply(404, "text/plain", vec![]),
        },
        ("POST", what) => {
            let (status, v) = redstone_core::ipc::app::plugin_message(&b, id, what, req.body()).await;
            reply(status, "application/json", serde_json::to_vec(&v).unwrap_or_default())
        }
        _ => reply(404, "text/plain", vec![]),
    }
}

/// File dialogs and opening things, for the backend (redstone_core::ui).
struct TauriUi(AppHandle);
impl redstone_core::ui::Ui for TauriUi {
    fn pick(&self, title: &str, filters: &[redstone_core::ui::Filter], multiple: bool, folders: bool) -> Vec<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut d = self.0.dialog().file().set_title(title);
        for f in filters { let ext: Vec<&str> = f.extensions.iter().map(|s| s.as_str()).collect(); d = d.add_filter(&f.name, &ext); }
        let out: Vec<tauri_plugin_dialog::FilePath> = match (folders, multiple) {
            // Phones have no folder picker here.
            #[cfg(desktop)]
            (true, true) => d.blocking_pick_folders().unwrap_or_default(),
            #[cfg(desktop)]
            (true, false) => d.blocking_pick_folder().into_iter().collect(),
            #[cfg(mobile)]
            (true, _) => vec![],
            (false, true) => d.blocking_pick_files().unwrap_or_default(),
            (false, false) => d.blocking_pick_file().into_iter().collect(),
        };
        out.into_iter().filter_map(|p| p.into_path().ok()).collect()
    }
    fn save_as(&self, title: &str, default_name: &str, filters: &[redstone_core::ui::Filter]) -> Option<std::path::PathBuf> {
        use tauri_plugin_dialog::DialogExt;
        let mut d = self.0.dialog().file().set_title(title).set_file_name(default_name);
        for f in filters { let ext: Vec<&str> = f.extensions.iter().map(|s| s.as_str()).collect(); d = d.add_filter(&f.name, &ext); }
        d.blocking_save_file().and_then(|p| p.into_path().ok())
    }
    fn open_path(&self, path: &std::path::Path) -> bool {
        use tauri_plugin_opener::OpenerExt;
        self.0.opener().open_path(path.to_string_lossy(), None::<&str>).is_ok()
    }
    fn open_url(&self, url: &str) -> bool {
        use tauri_plugin_opener::OpenerExt;
        self.0.opener().open_url(url, None::<&str>).is_ok()
    }
    fn relaunch(&self) { self.0.restart(); }
    fn quit(&self) { self.0.exit(0); }
    fn open_window(&self, spec: &redstone_core::ui::Window) -> bool {
        #[cfg(desktop)]
        {
            if let Some(w) = self.0.get_webview_window(&spec.label) {
                let _ = w.unminimize();
                return w.set_focus().is_ok();
            }
            let url = if spec.ours { WebviewUrl::App(spec.url.clone().into()) } else {
                match spec.url.parse() { Ok(u) => WebviewUrl::External(u), Err(_) => return false }
            };
            let mut w = WebviewWindowBuilder::new(&self.0, &spec.label, url)
                .title(&spec.title).inner_size(spec.size.0, spec.size.1).min_inner_size(spec.min_size.0, spec.min_size.1);
            if !spec.hosts.is_empty() {
                // Someone else's site stays on its own hosts; links off it
                // open in the browser.
                let (hosts, app) = (spec.hosts.clone(), self.0.clone());
                w = w.on_navigation(move |u| {
                    let h = u.host_str().unwrap_or("").to_lowercase();
                    let ok = hosts.iter().any(|x| h == *x || h.ends_with(&format!(".{x}")));
                    if !ok && (u.scheme() == "https" || u.scheme() == "http") {
                        use tauri_plugin_opener::OpenerExt;
                        let _ = app.opener().open_url(u.as_str(), None::<&str>);
                    }
                    ok
                });
            }
            if let Some(dl) = spec.downloads.clone() {
                w = w.on_download(move |_w, ev| match ev {
                    tauri::webview::DownloadEvent::Requested { url, destination } => {
                        let name = destination.file_name().map(|f| f.to_string_lossy().into_owned()).filter(|n| !n.is_empty())
                            .or_else(|| url.path_segments().and_then(|mut s| s.next_back().map(String::from))).unwrap_or_default();
                        match (dl.save)(&name) { Some(dest) => { *destination = dest; true } None => false }
                    }
                    tauri::webview::DownloadEvent::Finished { path, success, .. } => {
                        if let Some(p) = path { (dl.done)(&p, success); }
                        true
                    }
                    _ => true,
                });
            }
            if spec.ours {
                let sticky: serde_json::Map<String, Value> = spec.sticky.iter().cloned().collect();
                w = w.decorations(false)
                    .initialization_script_for_all_frames(&format!("window.__ipcSticky = {};", Value::Object(sticky)))
                    .initialization_script_for_all_frames(SHIM);
            }
            return w.build().is_ok();
        }
        #[allow(unreachable_code)]
        { let _ = spec; false }
    }
    fn window_nav(&self, label: &str, action: &str, home: &str) {
        let Some(w) = self.0.get_webview_window(label) else { return };
        match action {
            "back" => { let _ = w.eval("history.back()"); }
            "reload" => { let _ = w.eval("location.reload()"); }
            "home" => { if let Ok(u) = home.parse() { let _ = w.navigate(u); } }
            "external" => {
                use tauri_plugin_opener::OpenerExt;
                let u = w.url().map(|u| u.to_string()).unwrap_or_else(|_| home.to_string());
                let _ = self.0.opener().open_url(u, None::<&str>);
            }
            _ => {}
        }
    }
    fn close_window(&self, label: &str) {
        if let Some(w) = self.0.get_webview_window(label) { let _ = w.close(); }
    }
    fn plugin_scripts(&self) -> bool { cfg!(desktop) }
    fn plugin_start(&self, id: &str) -> bool {
        #[cfg(desktop)]
        {
            let label = format!("{PLUGIN_PREFIX}{id}");
            if let Some(w) = self.0.get_webview_window(&label) { let _ = w.close(); }
            let Ok(url) = "rlplugin://localhost/host.html".parse() else { return false };
            let w = WebviewWindowBuilder::new(&self.0, &label, WebviewUrl::CustomProtocol(url))
                .title("plugin").visible(false).inner_size(200.0, 200.0)
                // Only its own page: it goes nowhere else, and opens nothing.
                .on_navigation(|u| u.scheme() == "rlplugin" || u.host_str() == Some("rlplugin.localhost"))
                .on_new_window(|_, _| tauri::webview::NewWindowResponse::Deny);
            return w.build().is_ok();
        }
        #[allow(unreachable_code)]
        { let _ = id; false }
    }
    fn plugin_stop_all(&self) {
        for (label, w) in self.0.webview_windows() { if label.starts_with(PLUGIN_PREFIX) { let _ = w.destroy(); } }
    }
    fn plugin_eval(&self, id: &str, js: &str) -> bool {
        self.0.get_webview_window(&format!("{PLUGIN_PREFIX}{id}")).map(|w| w.eval(js).is_ok()).unwrap_or(false)
    }
    fn set_window_icon(&self, png: &[u8]) {
        #[cfg(desktop)]
        if let Ok(img) = tauri::image::Image::from_bytes(png) {
            for w in self.0.webview_windows().values() { let _ = w.set_icon(img.clone()); }
        }
        #[cfg(not(desktop))]
        let _ = png;
    }
    fn navigate(&self, page: &str) {
        if let Some(w) = self.0.get_webview_window("main") {
            if let Ok(u) = w.url().and_then(|u| u.join(page).map_err(|e| tauri::Error::Anyhow(e.into()))) { let _ = w.navigate(u); }
        }
    }
}

#[derive(serde::Serialize)]
struct Answer { ported: bool, value: Value }

#[tauri::command]
async fn ipc_invoke(webview: tauri::Webview, state: tauri::State<'_, State>, channel: String, args: Vec<Value>) -> Result<Answer, String> {
    refuse_plugins(webview.label())?;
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
async fn ipc_send(webview: tauri::Webview, state: tauri::State<'_, State>, channel: String, args: Vec<Value>) -> Result<bool, String> {
    refuse_plugins(webview.label())?;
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
fn open_external(webview: tauri::Webview, app: AppHandle, url: String) -> Result<(), String> {
    refuse_plugins(webview.label())?;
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
    let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init()).plugin(tauri_plugin_dialog::init());
    // One copy at a time: a second start (a desktop shortcut's link, or the
    // launcher opened again) is handed to the one already running.
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
        if let Some(link) = argv.iter().find(|a| a.starts_with("redstonelauncher://")) {
            if let Some(st) = app.try_state::<State>() { st.0.deep_link(link); }
        }
        if let Some(w) = app.get_webview_window("main") { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); }
    })).plugin(tauri_plugin_deep_link::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init());
    builder
        .register_asynchronous_uri_scheme_protocol("rlplugin", |ctx, req, responder| {
            let (app, label) = (ctx.app_handle().clone(), ctx.webview_label().to_string());
            tauri::async_runtime::spawn(async move { responder.respond(plugin_protocol(&app, &label, req).await); });
        })
        .setup(|app| {
            let handle = app.handle().clone();
            // Files on disk (icons, screenshots) reach the pages through
            // Tauri's asset protocol, which has a different address on
            // Windows and Android.
            redstone_core::paths::set_file_url_base(if cfg!(any(windows, target_os = "android")) { "http://asset.localhost/" } else { "asset://localhost/" });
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
            let backend = Backend::with_ui(paths, Arc::new(ToPages(handle.clone())), handoff, Arc::new(TauriUi(handle)), mobile);
            // An update downloaded on an earlier run is installed before the
            // window opens, and the newest one is downloaded for next time.
            if !mobile && redstone_core::ipc::app::apply_staged_update(&backend) {
                app.handle().exit(0);
                return Ok(());
            }
            {
                let b = backend.clone();
                tauri::async_runtime::spawn(async move { redstone_core::ipc::startup(b) });
            }
            // Where it opens: the phone's own pages; on the desktop the
            // welcome pages until they have been gone through, as before.
            // REDSTONE_MOBILE_UI=1 shows the phone's pages in a phone-sized
            // desktop window, for working on them without a phone.
            let phone_ui = mobile || std::env::var_os("REDSTONE_MOBILE_UI").is_some();
            let first = if phone_ui { "mobile/index.html".to_string() } else {
                let done = backend.store.get("welcomeDone").and_then(|v| v.as_bool()).unwrap_or(false);
                if done { "shell.html".into() } else { "welcome.html".into() }
            };
            // Restarted from a page that asked to come back to it (app:relaunch).
            if let Some(back) = backend.store.get("reopenPage").and_then(|v| v.as_str().map(String::from)) {
                let _ = backend.store.delete("reopenPage");
                *backend.pending_nav.lock() = Some(back);
            }
            // Started from a desktop shortcut: the page its link names.
            if let Some(link) = std::env::args().find(|a| a.starts_with("redstonelauncher://")) {
                if let Some(page) = redstone_core::shortcuts::page_for(&link) { *backend.pending_nav.lock() = Some(page); }
            }
            #[cfg(desktop)]
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // Installed copies register the scheme when installed; one
                // run from a folder (or in development) registers itself.
                #[cfg(any(windows, target_os = "linux"))]
                { let _ = app.deep_link().register_all(); }
                let b = backend.clone();
                app.deep_link().on_open_url(move |ev| { for u in ev.urls() { b.deep_link(u.as_str()); } });
            }
            app.manage(State(backend));
            #[allow(unused_mut)]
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
    refuse_plugins(window.label())?;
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
