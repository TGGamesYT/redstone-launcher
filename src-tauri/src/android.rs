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
