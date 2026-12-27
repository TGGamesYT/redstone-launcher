//! The phone: the Rust backend makes the instance's files ready, as on the
//! desktop, and then the game is handed to Amethyst (the continuation of
//! PojavLauncher), which is built into the app. Amethyst brings the Java
//! that runs on Android, the OpenGL renderers, and the touch controls; its
//! game screen is started in this same app, pointed at our instance.
//!
//! The Kotlin side is AmethystPlugin.kt in the Android project.

use redstone_core::accounts::GameAuth;
use redstone_core::ipc::GameHandoff;
use redstone_core::launch::Prepared;
use serde_json::{json, Value};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Wry};

pub struct Handle(pub PluginHandle<Wry>);

pub fn init() -> TauriPlugin<Wry> {
    Builder::new("amethyst")
        .setup(|app, api| {
            let h = api.register_android_plugin("com.redstonelauncher.app", "AmethystPlugin")?;
            app.manage(Handle(h));
            Ok(())
        })
        .build()
}

/// The phone's pickers (FilesPlugin.kt): files copied in, folders as their
/// real paths, and saving through a file of the app's own.
pub struct Files(pub PluginHandle<Wry>, pub std::sync::Mutex<std::collections::HashMap<std::path::PathBuf, String>>);

pub fn files_init() -> TauriPlugin<Wry> {
    Builder::new("files")
        .setup(|app, api| {
            let h = api.register_android_plugin("com.redstonelauncher.app", "FilesPlugin")?;
            app.manage(Files(h, Default::default()));
            Ok(())
        })
        .build()
}

impl Files {
    pub fn pick(&self, multiple: bool, folder: bool) -> Vec<std::path::PathBuf> {
        match self.0.run_mobile_plugin::<Value>("pick", json!({ "multiple": multiple, "folder": folder })) {
            Ok(v) => v["paths"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).map(std::path::PathBuf::from).collect(),
            Err(e) => { eprintln!("[files] {e}"); vec![] }
        }
    }
    pub fn save_as(&self, name: &str) -> Option<std::path::PathBuf> {
        let v = self.0.run_mobile_plugin::<Value>("save", json!({ "name": name })).ok()?;
        let (path, uri) = (v["path"].as_str()?.to_string(), v["uri"].as_str()?.to_string());
        let path = std::path::PathBuf::from(path);
        self.1.lock().unwrap().insert(path.clone(), uri);
        Some(path)
    }
    pub fn finish(&self, path: &std::path::Path) -> Result<(), String> {
        let Some(uri) = self.1.lock().unwrap().remove(path) else { return Ok(()) };
        self.0.run_mobile_plugin::<Value>("finish", json!({ "path": path, "uri": uri })).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// Runtimes already tried as programs (by folder): whether `java -version` ran.
static TRIED: std::sync::Mutex<Option<std::collections::HashMap<std::path::PathBuf, bool>>> = std::sync::Mutex::new(None);

impl Handle {
    /// Java of a major version as a program of its own: Amethyst's runtime for
    /// it, run by Android's loader, as Termux runs its programs (one the app
    /// downloaded cannot be started directly). Java 8's launcher cannot find
    /// its own folder that way, so 17 and later only; and only once the
    /// runtime has answered `java -version` like that.
    pub fn java_command(&self, major: u32, home_dir: &std::path::Path, tmp: &std::path::Path) -> Option<redstone_core::servers::JavaCmd> {
        let v = self.0.run_mobile_plugin::<Value>("javaHome", json!({ "major": major })).map_err(|e| eprintln!("[java] {e}")).ok()?;
        if v["version"].as_u64().unwrap_or(0) < 9 { return None; }
        let home = std::path::PathBuf::from(v["home"].as_str()?);
        let java = home.join("bin/java");
        if !java.is_file() { return None; }
        let loader = ["/system/bin/linker64", "/system/bin/linker"].into_iter().map(std::path::PathBuf::from).find(|p| p.exists())?;
        let _ = std::fs::create_dir_all(tmp);
        let cmd = redstone_core::servers::JavaCmd {
            program: loader,
            pre: vec![java.to_string_lossy().into_owned(), format!("-Djava.io.tmpdir={}", tmp.display())],
            // Its own lib/server first: Java's launcher then does not start
            // itself again (which, under the loader, would not work).
            env: vec![
                ("LD_LIBRARY_PATH".into(), format!("{0}/lib/server:{0}/lib", home.display())),
                ("JAVA_HOME".into(), home.to_string_lossy().into_owned()),
                ("HOME".into(), home_dir.to_string_lossy().into_owned()),
                ("TMPDIR".into(), tmp.to_string_lossy().into_owned()),
            ],
        };
        let known = TRIED.lock().unwrap().get_or_insert_with(Default::default).get(&home).copied();
        let works = known.unwrap_or_else(|| {
            let out = std::process::Command::new(&cmd.program).args(&cmd.pre).arg("-version")
                .envs(cmd.env.iter().map(|(k, v)| (k, v))).output();
            let ok = match &out {
                Ok(o) => o.status.success() && String::from_utf8_lossy(&o.stderr).contains("version"),
                Err(_) => false,
            };
            if !ok { eprintln!("[java] {} does not run through the loader: {:?}", java.display(), out.map(|o| String::from_utf8_lossy(&o.stderr).into_owned())); }
            TRIED.lock().unwrap().get_or_insert_with(Default::default).insert(home.clone(), ok);
            ok
        });
        works.then_some(cmd)
    }

    /// Amethyst's settings and buttons (AmethystPlugin.kt: prefs, setPref, action).
    pub fn amethyst(&self, cmd: &str, args: &Value) -> Result<Value, String> {
        if !matches!(cmd, "prefs" | "setPref" | "action") { return Err(format!("unknown {cmd}")); }
        self.0.run_mobile_plugin::<Value>(cmd, args.clone()).map_err(|e| e.to_string())
    }

    /// Servers running as the app's own programs: kept alive by a notification while there are any.
    pub fn servers_attached(&self, count: usize) {
        if let Err(e) = self.0.run_mobile_plugin::<Value>("keepServers", json!({ "count": count })) { eprintln!("[servers] {e}"); }
    }

    /// A folder (or file) opened in the phone's Files app, through Amethyst's document provider.
    pub fn open_path(&self, path: &std::path::Path) -> bool {
        self.0.run_mobile_plugin::<Value>("openPath", json!({ "path": path })).map_err(|e| eprintln!("[open] {e}")).is_ok()
    }
    /// `java <args>` in `dir`, run by Amethyst's Java in a process of its own
    /// (JavaRun.kt): a server, or a Forge/NeoForge installer. Its process id.
    pub fn run_java(&self, dir: &std::path::Path, args: &[String], major: u32, ram_mb: u64) -> Result<u32, String> {
        let title = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let v = self.0.run_mobile_plugin::<Value>("runJava", json!({ "dir": dir, "args": args, "major": major, "ram": ram_mb, "title": title })).map_err(|e| e.to_string())?;
        v["pid"].as_u64().map(|p| p as u32).ok_or_else(|| "Java did not start".to_string())
    }
}

/// The home screen (HomeScreenPlugin.kt): pinned shortcuts, and the widgets.
pub struct Home(pub PluginHandle<Wry>, pub std::path::PathBuf);

pub fn home_init() -> TauriPlugin<Wry> {
    Builder::new("homescreen")
        .setup(|app, api| {
            let h = api.register_android_plugin("com.redstonelauncher.app", "HomeScreenPlugin")?;
            let cache = app.path().app_cache_dir().unwrap_or_else(|_| std::env::temp_dir());
            app.manage(Home(h, cache));
            Ok(())
        })
        .build()
}

impl Home {
    pub fn pin(&self, id: &str, label: &str, link: &str, png: Option<&[u8]>) -> Result<(), String> {
        // The icon goes over as a file the plugin reads.
        let icon = png.and_then(|p| {
            let f = self.1.join(format!("shortcut-{}.png", id.bytes().fold(0u64, |h, c| h.wrapping_mul(31).wrapping_add(c as u64))));
            std::fs::create_dir_all(&self.1).ok()?;
            std::fs::write(&f, p).ok().map(|_| f)
        });
        self.0.run_mobile_plugin::<Value>("pin", json!({ "id": id, "label": label, "link": link, "icon": icon }))
            .map(|_| ()).map_err(|e| e.to_string())
    }
    pub fn site(&self, url: &str, title: &str, hosts: &[String], dir: Option<&std::path::Path>, keep: Option<&str>) -> Option<(Vec<std::path::PathBuf>, Vec<String>)> {
        let v = self.0.run_mobile_plugin::<Value>("site", json!({ "url": url, "title": title, "hosts": hosts, "dir": dir, "keep": keep })).ok()?;
        let list = |k: &str| v[k].as_array().into_iter().flatten().filter_map(|x| x.as_str()).map(String::from).collect::<Vec<_>>();
        Some((list("saved").into_iter().map(std::path::PathBuf::from).collect(), list("failed")))
    }
    pub fn widgets(&self, dir: &std::path::Path) {
        if let Err(e) = self.0.run_mobile_plugin::<Value>("widgets", json!({ "dir": dir })) { eprintln!("[widgets] {e}"); }
    }
}

pub struct Amethyst {
    handle: PluginHandle<Wry>,
    data: std::path::PathBuf,
}

impl Amethyst {
    pub fn register(app: &tauri::App, data: std::path::PathBuf) -> anyhow::Result<Self> {
        let h = app.state::<Handle>();
        Ok(Self { handle: h.0.clone(), data })
    }
}

/// "0123abcd..." -> "0123abcd-...", the form Amethyst's accounts keep.
fn dashed(u: &str) -> String {
    if u.len() != 32 || u.contains('-') { return u.to_string(); }
    format!("{}-{}-{}-{}-{}", &u[0..8], &u[8..12], &u[12..16], &u[16..20], &u[20..])
}

impl GameHandoff for Amethyst {
    fn launch(&self, profile: &Value, prepared: &Prepared, auth: &GameAuth) -> anyhow::Result<()> {
        let rel = prepared.game_dir.strip_prefix(&self.data).map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| prepared.game_dir.to_string_lossy().into_owned());
        let ram = profile["ramMax"].as_u64().or_else(|| profile["ramMax"].as_str().and_then(|s| s.parse().ok()));
        let payload = json!({
            "name": profile["name"],
            "versionId": prepared.version_id,
            "dataDir": self.data,
            "gameDir": prepared.game_dir,
            "gameDirRel": rel,
            "assetsDir": self.data.join("assets"),
            "javaArgs": profile["launchArgs"].as_str().unwrap_or(""),
            "ramMb": ram.unwrap_or(0),
            "account": {
                "username": auth.name,
                "uuid": dashed(&auth.uuid),
                "accessToken": auth.access_token,
                "xuid": auth.xuid,
                "microsoft": auth.user_type == "msa",
            },
        });
        self.handle.run_mobile_plugin::<Value>("launch", payload).map_err(|e| anyhow::anyhow!("Amethyst could not start the game: {e}"))?;
        Ok(())
    }
}
