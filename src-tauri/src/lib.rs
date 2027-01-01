//! The Tauri app: one window showing the launcher's pages, and the Rust
//! backend (crates/redstone-core) answering them. The desktop shows the same
//! pages as the Electron app did; the phone shows the same pages laid out for
//! a phone (frontend/phone.css).

use redstone_core::{ipc::Backend, Emitter, Paths};
use serde_json::{json, Value};
use std::sync::Arc;
use tauri::{AppHandle, Emitter as _, Manager, WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "android")]
mod android;

const SHIM: &str = include_str!("electron-shim.js");

/// The Electron launcher's `admin <password>` start, kept as it was.
#[cfg(desktop)]
const ADMIN_PASSWORD: &str = "redstone2026@admin";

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
        #[cfg(target_os = "android")]
        if let Some(f) = self.0.try_state::<android::Files>() { let _ = (title, filters); return f.pick(multiple, folders); }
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
        #[cfg(target_os = "android")]
        if let Some(f) = self.0.try_state::<android::Files>() { let _ = (title, filters); return f.save_as(default_name); }
        use tauri_plugin_dialog::DialogExt;
        let mut d = self.0.dialog().file().set_title(title).set_file_name(default_name);
        for f in filters { let ext: Vec<&str> = f.extensions.iter().map(|s| s.as_str()).collect(); d = d.add_filter(&f.name, &ext); }
        d.blocking_save_file().and_then(|p| p.into_path().ok())
    }
    fn open_site(&self, url: &str, title: &str, hosts: &[String], dir: Option<&std::path::Path>, keep: Option<&str>) -> Option<(Vec<std::path::PathBuf>, Vec<String>)> {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Home>() { return h.site(url, title, hosts, dir, keep); }
        let _ = (url, title, hosts, dir, keep);
        None
    }
    fn widgets_changed(&self, dir: &std::path::Path) {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Home>() { h.widgets(dir); }
        let _ = dir;
    }
    fn run_java(&self, dir: &std::path::Path, args: &[String], major: u32, ram_mb: u64) -> Result<u32, String> {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Handle>() { return h.run_java(dir, args, major, ram_mb); }
        let _ = (dir, args, major, ram_mb);
        Err("Not on this system".into())
    }
    fn java_command(&self, major: u32) -> Option<redstone_core::servers::JavaCmd> {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Handle>() {
            let home = self.0.path().app_data_dir().ok()?;
            let tmp = self.0.path().app_cache_dir().ok()?.join("java-tmp");
            return h.java_command(major, &home, &tmp);
        }
        let _ = major;
        None
    }
    fn amethyst(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Handle>() { return h.amethyst(cmd, args); }
        let _ = (cmd, args);
        Err("Not on this system".into())
    }
    fn servers_attached(&self, count: usize) {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Handle>() { h.servers_attached(count); }
        let _ = count;
    }
    fn pin_shortcut(&self, id: &str, label: &str, link: &str, png: Option<&[u8]>) -> Result<(), String> {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Home>() { return h.pin(id, label, link, png); }
        let _ = (id, label, link, png);
        Err("Not on this system".into())
    }
    fn finish_save(&self, path: &std::path::Path) -> Result<(), String> {
        #[cfg(target_os = "android")]
        if let Some(f) = self.0.try_state::<android::Files>() { return f.finish(path); }
        let _ = path;
        Ok(())
    }
    fn open_path(&self, path: &std::path::Path) -> bool {
        #[cfg(target_os = "android")]
        if let Some(h) = self.0.try_state::<android::Handle>() { return h.open_path(path); }
        use tauri_plugin_opener::OpenerExt;
        self.0.opener().open_path(path.to_string_lossy(), None::<&str>).is_ok()
    }
    fn reveal_path(&self, path: &std::path::Path) -> bool {
        #[cfg(desktop)]
        {
            use tauri_plugin_opener::OpenerExt;
            if self.0.opener().reveal_item_in_dir(path).is_ok() { return true; }
        }
        self.open_path(path.parent().unwrap_or(path))
    }
    fn allow_devtools(&self, on: bool) {
        #[cfg(desktop)]
        {
            use tauri::Manager;
            if let Some(w) = self.0.get_webview_window("main") { set_devtools(&w, on); }
        }
    }
    fn toggle_devtools(&self) -> bool {
        #[cfg(desktop)]
        {
            use tauri::Manager;
            if let Some(w) = self.0.get_webview_window("main") {
                if w.is_devtools_open() { w.close_devtools(); } else { w.open_devtools(); }
                return true;
            }
        }
        false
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
                    .initialization_script_for_all_frames(&boot_script(&self.0));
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

/// The launcher's window, showing `page` (also made again when the launcher
/// is started while it runs with its window closed and a game still going).
/// What each page is started with: the Electron shim, and the settings as
/// they are now, so a page opens in the user's theme straight away
/// (theme-boot.js). Its own cache, written by a page as the theme changes, is
/// used instead when it is newer -- this copy is as old as the window.
fn boot_script(app: &AppHandle) -> String {
    let settings = app.try_state::<State>().map(|s| s.0.settings()).unwrap_or(Value::Null);
    let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0);
    format!("window.__launcherBoot = {};\n{SHIM}", json!({ "settings": settings, "at": at }))
}

/// What the window shows before a page has painted: the pages' own dark
/// background, --very-dark (server.css) -- the second colour, at the theme's
/// brightness, mixed 30% with black. Darker than that read as a black window
/// and then a different one when the page arrived.
#[cfg(desktop)]
fn theme_dark(settings: &Value) -> Option<tauri::window::Color> {
    let h = settings["secondaryColor"].as_str().unwrap_or("#2f6f5a").trim_start_matches('#');
    let h = if h.len() == 3 { h.chars().flat_map(|c| [c, c]).collect::<String>() } else { h.to_string() };
    if h.len() != 6 { return None; }
    let by = settings["themeBrightness"].as_f64().map(|n| 0.5 + n.clamp(0.0, 100.0) / 100.0).unwrap_or(1.0);
    let v = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|x| ((x as f64 * by).min(255.0) * 0.3).round() as u8);
    Some(tauri::window::Color(v(0)?, v(2)?, v(4)?, 255))
}

/// Turns the webview's own DevTools on or off, in the webview itself: its
/// shortcuts and its Inspect menu go with it.
#[cfg(desktop)]
static DEVTOOLS_ALLOWED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(desktop)]
fn set_devtools(w: &tauri::WebviewWindow, on: bool) {
    DEVTOOLS_ALLOWED.store(on, std::sync::atomic::Ordering::SeqCst);
    if !on && w.is_devtools_open() { w.close_devtools(); }
    let _ = w.with_webview(move |pv| {
        #[cfg(windows)]
        unsafe {
            if let Ok(core) = pv.controller().CoreWebView2() {
                if let Ok(s) = core.Settings() { let _ = s.SetAreDevToolsEnabled(on); }
            }
        }
        #[cfg(target_os = "linux")]
        {
            use webkit2gtk::{SettingsExt, WebViewExt};
            if let Some(s) = pv.inner().settings() { s.set_enable_developer_extras(on); }
        }
        #[cfg(target_os = "macos")]
        unsafe {
            use objc2::{msg_send, runtime::AnyObject};
            let wv = &*(pv.inner() as *mut AnyObject);
            let cfg: *mut AnyObject = msg_send![wv, configuration];
            let prefs: *mut AnyObject = msg_send![&*cfg, preferences];
            let val = objc2_foundation::NSNumber::new_bool(on);
            let key = objc2_foundation::NSString::from_str("developerExtrasEnabled");
            let _: () = msg_send![&*prefs, setValue: &*val, forKey: &*key];
        }
    });
}

/// WebView2 opens DevTools on F12 and Ctrl+Shift+I/J/C by itself, before a
/// page sees the keys. While DevTools are not allowed those keys are taken
/// here, ahead of it, whatever its own setting says.
#[cfg(all(desktop, windows))]
fn block_devtools_keys(w: &tauri::WebviewWindow) {
    let _ = w.with_webview(|pv| unsafe {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
        let handler = webview2_com::AcceleratorKeyPressedEventHandler::create(Box::new(|_s, args| {
            if DEVTOOLS_ALLOWED.load(std::sync::atomic::Ordering::SeqCst) { return Ok(()); }
            let Some(args) = args else { return Ok(()) };
            let mut kind = COREWEBVIEW2_KEY_EVENT_KIND::default();
            args.KeyEventKind(&mut kind)?;
            if kind != COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN && kind != COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN { return Ok(()); }
            let mut vk = 0u32;
            args.VirtualKey(&mut vk)?;
            let down = |k: u16| (GetKeyState(k as i32) as u16 & 0x8000) != 0;
            let (ctrl, shift) = (down(VK_CONTROL.0), down(VK_SHIFT.0));
            // F12; Ctrl+Shift+I (DevTools), J (console), C (inspect element).
            if vk == 0x7B || (ctrl && shift && matches!(vk, 0x49 | 0x4A | 0x43)) { args.SetHandled(true)?; }
            Ok(())
        }));
        let mut token = 0i64;
        let _ = pv.controller().add_AcceleratorKeyPressed(&handler, &mut token);
    });
}

fn main_window(app: &AppHandle, page: &str, phone_ui: bool) -> tauri::Result<tauri::WebviewWindow> {
    let mut w = WebviewWindowBuilder::new(app, "main", WebviewUrl::App(page.into()));
    // A phone shows the desktop's pages laid out for a phone (frontend/phone.css).
    if phone_ui { w = w.initialization_script_for_all_frames("window.__redstonePhone = true;"); }
    w = w.initialization_script_for_all_frames(&boot_script(app));
    #[cfg(desktop)]
    {
        // The pages draw their own title bar, as they did in Electron.
        w = if phone_ui {
            w.title("Redstone Launcher (phone)").inner_size(412.0, 860.0)
        } else {
            w.title("Redstone Launcher").inner_size(1280.0, 800.0).min_inner_size(900.0, 600.0).decorations(false)
        };
        // Not white: the window is on screen a moment before the page has
        // painted anything, and that moment was a white flash. The theme's
        // own colour, darkened the way the loading screen is.
        if let Some(c) = app.try_state::<State>().and_then(|s| theme_dark(&s.0.settings())) { w = w.background_color(c); }
    }
    // Made with DevTools off unless allowed: what WebView2 reads when it is
    // created. Switched afterwards by set_devtools.
    #[cfg(desktop)]
    { w = w.devtools(app.try_state::<State>().map(|st| st.0.dev_on("launcherDev", "launcherDevtools")).unwrap_or(false)); }
    let w = w.build()?;
    #[cfg(all(desktop, windows))]
    block_devtools_keys(&w);
    // The app is built with DevTools, so the webview answers Ctrl+Shift+I,
    // F12 and Inspect by itself unless told not to: only with launcher dev
    // mode and its DevTools option on (and again whenever settings change).
    #[cfg(desktop)]
    if let Some(st) = app.try_state::<State>() { set_devtools(&w, st.0.dev_on("launcherDev", "launcherDevtools")); }
    // The launcher's own icon (drawn from the theme, app-icon.png) from the
    // start: the window opened with the built-in one and kept it until the
    // theme next changed.
    #[cfg(desktop)]
    if let Some(st) = app.try_state::<State>() {
        if let Some(img) = std::fs::read(st.0.paths.data.join("app-icon.png")).ok().and_then(|b| tauri::image::Image::from_bytes(&b).ok()) {
            let _ = w.set_icon(img);
        }
    }
    // The title bar's maximise button shows which way it goes.
    #[cfg(desktop)]
    {
        let (me, was) = (w.clone(), std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
        let app = app.clone();
        w.on_window_event(move |e| {
            if let tauri::WindowEvent::Resized(_) = e {
                let now = me.is_maximized().unwrap_or(false);
                if was.swap(now, std::sync::atomic::Ordering::SeqCst) != now {
                    let _ = app.emit("ipc", json!({ "channel": if now { "window-maximized" } else { "window-unmaximized" }, "payload": null }));
                }
            }
        });
    }
    Ok(w)
}

/// A shortcut's instance link started with no launcher running: the game is
/// started without the launcher's window, with a small card on screen while
/// it gets ready (as the Electron launcher did). The launcher then stays out
/// of sight until the game ends.
#[cfg(desktop)]
fn headless_launch(app: &AppHandle, b: Arc<Backend>, link: &str) {
    let (info, args) = match b.instance_link(link) {
        Ok(x) => x,
        Err(e) => { eprintln!("[shortcut] {e}"); (json!({ "name": "Minecraft" }), Value::Null) }
    };
    let error = if args.is_null() { Some("This shortcut's instance or account is gone.".to_string()) } else { None };
    let mut sticky = json!({ "splash-init": info });
    // Known before the card is up: handed over with it, or it would be said
    // before the card is listening.
    if let Some(e) = &error { sticky["splash-error"] = json!(e); }
    let splash = WebviewWindowBuilder::new(app, "splash", WebviewUrl::App("launch-splash.html".into()))
        .title("Starting Minecraft").inner_size(400.0, 150.0).resizable(false).decorations(false).transparent(true)
        .always_on_top(true).center()
        .initialization_script_for_all_frames(&format!("window.__ipcSticky = {sticky};"))
        .initialization_script_for_all_frames(&boot_script(app))
        .build();
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let r = match &error { Some(e) => Err(e.clone()), None => b.clone().launch_now(args).await };
        let wait = match &r {
            Err(e) => { if error.is_none() { let _ = app.emit("ipc", json!({ "channel": "splash-error", "payload": e })); } 6000 }
            Ok(()) => 3500,
        };
        tokio::time::sleep(std::time::Duration::from_millis(wait)).await;
        if let Ok(w) = &splash { let _ = w.close(); }
        if r.is_err() { app.exit(0); }
    });
}

/// With no window of the launcher's left: quit once no game is running.
/// (Closing the window while a game runs keeps the launcher, unseen, for
/// the game's log, Discord and play time, as the Electron launcher did.)
fn quit_when_idle(app: &AppHandle) {
    static WATCHING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if WATCHING.swap(true, std::sync::atomic::Ordering::SeqCst) { return; }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(2)).await;
            let windows = app.webview_windows().keys().any(|l| !l.starts_with(PLUGIN_PREFIX));
            let games = app.try_state::<State>().map(|s| !s.0.running.list.lock().is_empty()).unwrap_or(false);
            if windows { WATCHING.store(false, std::sync::atomic::Ordering::SeqCst); return; }
            if !games { app.exit(0); return; }
        }
    });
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
        match app.get_webview_window("main") {
            Some(w) => { let _ = w.unminimize(); let _ = w.show(); let _ = w.set_focus(); }
            // Its window was closed while a game ran: opened again.
            None => { let _ = main_window(app, "shell.html", false); }
        }
    }));
    let builder = builder.plugin(tauri_plugin_deep_link::init());
    #[cfg(target_os = "android")]
    let builder = builder.plugin(android::init()).plugin(android::files_init()).plugin(android::home_init());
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
            // Where it opens: the welcome pages until they have been gone
            // through, then the launcher -- on a phone too, laid out for one.
            // REDSTONE_MOBILE_UI=1 shows the phone's layout in a phone-sized
            // desktop window, for working on it without a phone.
            let phone_ui = mobile || std::env::var_os("REDSTONE_MOBILE_UI").is_some();
            let done = backend.store.get("welcomeDone").and_then(|v| v.as_bool()).unwrap_or(false);
            let first = if done { "shell.html".to_string() } else { "welcome.html".to_string() };
            // Restarted from a page that asked to come back to it (app:relaunch).
            if let Some(back) = backend.store.get("reopenPage").and_then(|v| v.as_str().map(String::from)) {
                let _ = backend.store.delete("reopenPage");
                *backend.pending_nav.lock() = Some(back);
            }
            // Started from a desktop shortcut: the page its link names.
            if let Some(link) = std::env::args().find(|a| a.starts_with("redstonelauncher://")) {
                if let Some(page) = redstone_core::shortcuts::page_for(&link) { *backend.pending_nav.lock() = Some(page); }
            }
            {
                use tauri_plugin_deep_link::DeepLinkExt;
                // Installed copies register the scheme when installed; one
                // run from a folder (or in development) registers itself.
                #[cfg(any(windows, target_os = "linux"))]
                { let _ = app.deep_link().register_all(); }
                let b = backend.clone();
                app.deep_link().on_open_url(move |ev| { for u in ev.urls() { b.deep_link(u.as_str()); } });
                // A phone opened by a home-screen shortcut or widget: the link
                // it was opened with.
                #[cfg(mobile)]
                if let Ok(Some(urls)) = app.deep_link().get_current() {
                    if let Some(page) = urls.first().and_then(|u| redstone_core::shortcuts::page_for(u.as_str())) { *backend.pending_nav.lock() = Some(page); }
                }
            }
            app.manage(State(backend.clone()));
            #[cfg(desktop)]
            {
                // `admin <password>`: only the admin window, as before.
                let args: Vec<String> = std::env::args().collect();
                if let Some(i) = args.iter().position(|a| a == "admin") {
                    if args.get(i + 1).map(String::as_str) != Some(ADMIN_PASSWORD) { eprintln!("Invalid admin password"); std::process::exit(1); }
                    WebviewWindowBuilder::new(app, "admin", WebviewUrl::App("admin.html".into()))
                        .title("Redstone admin").inner_size(1100.0, 760.0).decorations(false)
                        .initialization_script_for_all_frames(&boot_script(app.handle())).build()?;
                    return Ok(());
                }
                // Started from an instance's desktop shortcut: the game, no window.
                if let Some(link) = args.iter().find(|a| a.starts_with("redstonelauncher://instance")) {
                    *backend.pending_nav.lock() = None;
                    headless_launch(app.handle(), backend, link);
                    return Ok(());
                }
            }
            main_window(app.handle(), &first, phone_ui)?;
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![ipc_invoke, ipc_send, open_external, window_control])
        .build(tauri::generate_context!())
        .expect("error while running Redstone Launcher")
        .run(|app, ev| match ev {
            // The last window closed (not a quit asked for): kept while a game runs.
            tauri::RunEvent::ExitRequested { code: None, api, .. } => {
                let games = app.try_state::<State>().map(|s| !s.0.running.list.lock().is_empty()).unwrap_or(false);
                if games { api.prevent_exit(); quit_when_idle(app); }
            }
            // Going: what was waiting to be written, written.
            tauri::RunEvent::Exit => {
                if let Some(st) = app.try_state::<State>() {
                    let b = st.0.clone();
                    tauri::async_runtime::block_on(async move { redstone_core::ipc::before_exit(&b).await });
                }
            }
            _ => {}
        });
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
