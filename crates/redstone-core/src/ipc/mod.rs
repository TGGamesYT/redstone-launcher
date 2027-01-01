//! The pages' channels. Every page of the Electron app talks to its backend
//! with `ipcRenderer.invoke(channel, ...args)` and `ipcRenderer.send(channel,
//! ...args)`, and listens with `ipcRenderer.on(channel)`. The Tauri app hands
//! those calls here by the same names, so the pages work unchanged.
//!
//! What is not ported yet answers `None` for invoke (the shim gives the page
//! `null` and says so once in the console) and is ignored for send.
//! `node scripts/unported.mjs --list` measures what is left.

use crate::accounts::{self, GameAuth};
use crate::events::SharedEmitter;
use crate::launch::{self, Options, Prepared, Running};
use crate::store::{default_settings, Store};
use crate::{modrinth, profiles, versions, Paths};
use anyhow::{anyhow, bail, Result};
use base64::Engine;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

pub mod fsbrowse;
pub mod local_files;
pub mod shell;
pub mod home;
pub mod instance;
pub mod app;
pub mod skins;
pub mod modpacks;
pub mod imports;
pub mod extras;
pub mod themes;
pub mod servers;
pub mod relay;
pub mod server_more;
pub mod eventserver;
pub mod desktop;
pub mod dev;
pub mod remod;
pub mod cloud;
pub mod icons;
pub mod models;
pub mod appicon;
pub mod packs;
pub mod older;
pub mod gamelife;
pub mod widgets;

/// On a phone the game is not started here: the files are made ready, then
/// this takes over (Amethyst, through the Android side of the app).
pub trait GameHandoff: Send + Sync {
    fn launch(&self, profile: &Value, prepared: &Prepared, auth: &GameAuth) -> Result<()>;
}

pub struct Backend {
    pub paths: Paths,
    pub store: Store,
    pub emit: SharedEmitter,
    pub running: Arc<Running>,
    pub life: gamelife::State,
    /// Itself, for work a plain `&self` method hands off.
    me: std::sync::Weak<Backend>,
    pub handoff: Option<Arc<dyn GameHandoff>>,
    pub ui: Arc<dyn crate::ui::Ui>,
    pub mobile: bool,
    pub runs: crate::runs::Runs,
    /// One servers.dat write at a time (a status ping can add an icon while the page edits the list).
    pub servers_lock: tokio::sync::Mutex<()>,
    pub activities: crate::activity::Activities,
    /// Files picked in this session's dialogs: the only ones the pages may
    /// then ask to have read or copied.
    pub picked: parking_lot::Mutex<std::collections::HashSet<std::path::PathBuf>>,
    /// A page the shell should open next (shell:pending).
    pub pending_nav: parking_lot::Mutex<Option<String>>,
    pub allow_cracked: AtomicBool,
    pub presence: crate::discord::Presence,
    /// What the pages last asked Discord to show; a running game comes first.
    pub ui_activity: Mutex<(String, String)>,
    pub plugins: crate::plugins::Plugins,
    pub heads: Arc<crate::heads::Heads>,
    pub skins: skins::State,
    pub gender: crate::gender::Gender,
    pub modpacks: modpacks::State,
    pub manual: Arc<crate::curse_manual::Manual>,
    /// The LAN port a running instance's world was opened on.
    pub lan: Mutex<HashMap<String, u16>>,
    pub servers: Arc<crate::servers::Servers>,
    pub relay: relay::State,
    pub events: eventserver::State,
    pub dev: dev::State,
    pub remod: remod::State,
    pub cloud: cloud::State,
    pub icons: icons::State,
    pub models: models::State,
    pub appicon: appicon::State,
    pub packs: packs::State,
    launching: Mutex<HashMap<String, Value>>,
    qr: Mutex<Option<Arc<AtomicBool>>>,
}

pub(crate) fn arg(a: &[Value], i: usize) -> Value { a.get(i).cloned().unwrap_or(Value::Null) }
pub fn s(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => String::new(), v => v.to_string() } }

impl Backend {
    pub fn new(paths: Paths, emit: SharedEmitter, handoff: Option<Arc<dyn GameHandoff>>, mobile: bool) -> Arc<Self> {
        Self::with_ui(paths, emit, handoff, Arc::new(crate::ui::NoUi), mobile)
    }

    pub fn with_ui(paths: Paths, emit: SharedEmitter, handoff: Option<Arc<dyn GameHandoff>>, ui: Arc<dyn crate::ui::Ui>, mobile: bool) -> Arc<Self> {
        let store = Store::new(paths.config());
        let presence = crate::discord::Presence::start(|m| eprintln!("{m}"));
        presence.set_enabled(store.get("discordPresence").and_then(|v| v.as_bool()).unwrap_or(true));
        let plugins = crate::plugins::Plugins::new(paths.data.join("plugins"));
        plugins.load(&store.get("pluginsDisabled").and_then(|v| serde_json::from_value::<Vec<String>>(v).ok()).unwrap_or_default());
        let heads = crate::heads::Heads::new(&paths.data, emit.clone());
        let b = Arc::new_cyclic(|me| Self { me: me.clone(), presence, plugins, heads, skins: Default::default(), gender: crate::gender::Gender::new(&paths.data), modpacks: Default::default(), manual: crate::curse_manual::Manual::new(paths.clone(), emit.clone()), lan: Default::default(), servers: crate::servers::Servers::new(&paths.data, emit.clone()), relay: Default::default(), events: Default::default(), dev: Default::default(), remod: Default::default(), cloud: Default::default(), icons: Default::default(), models: Default::default(), appicon: Default::default(), packs: Default::default(), ui_activity: Mutex::new(("In launcher".into(), "Idle".into())), paths, store, emit, running: Arc::new(Running::default()), life: Default::default(), handoff, ui, mobile, runs: Default::default(), servers_lock: Default::default(), activities: Default::default(), picked: Default::default(), pending_nav: Default::default(), allow_cracked: AtomicBool::new(false),
            launching: Mutex::new(HashMap::new()), qr: Mutex::new(None) });
        if b.mobile {
            let ui = b.ui.clone();
            b.servers.set_runner(Arc::new(move |dir, args, major, ram| ui.run_java(dir, args, major, ram)));
            let ui = b.ui.clone();
            b.servers.set_java_cmd(Arc::new(move |major| ui.java_command(major)));
            let ui = b.ui.clone();
            b.servers.set_on_children(Arc::new(move |n| ui.servers_attached(n)));
        }
        b
    }

    pub fn launching_empty(&self) -> bool { self.launching.lock().is_empty() }

    /// A redstonelauncher:// link (a desktop shortcut): the page it opens.
    pub fn deep_link(&self, link: &str) -> bool {
        match crate::shortcuts::page_for(link) { Some(page) => { self.show_in_shell(&page); true } None => false }
    }

    /// Asks the shell to show a page now, or when it next asks.
    pub fn show_in_shell(&self, page: &str) {
        *self.pending_nav.lock() = Some(page.to_string());
        self.emit.emit("shell-navigate", json!(page));
    }

    pub fn settings(&self) -> Value {
        let mut m = default_settings();
        for (k, v) in self.store.all() { m.insert(k, v); }
        // Developer mode used to be one switch. It is two now -- the
        // launcher's (devtools, custom CSS) and Minecraft's (mod projects and
        // dev mods, Remod, dev logging) -- and whoever had the old one on has
        // both until they say otherwise.
        let legacy = m.get("devMode").and_then(|v| v.as_bool()).unwrap_or(false);
        for k in ["launcherDev", "mcDev"] {
            if !m.get(k).map(|v| v.is_boolean()).unwrap_or(false) { m.insert(k.into(), Value::Bool(legacy)); }
        }
        // A phone has no developer tools (no Gradle, no Java of its own to
        // build with) and updates through its store, so both are off there
        // whatever a synced settings file says.
        if self.mobile {
            for k in ["devMode", "launcherDev", "mcDev", "autoUpdates"] { m.insert(k.into(), Value::Bool(false)); }
        }
        Value::Object(m)
    }

    /// One developer option: its section ("launcherDev" or "mcDev") on, and
    /// the option itself not turned off (each is on by default once its
    /// section is).
    pub fn dev_on(&self, section: &str, option: &str) -> bool {
        let s = self.settings();
        // As the pages read it (theme-boot.js): a section never set follows
        // the old single switch, devMode.
        let on = s[section].as_bool().unwrap_or(s["devMode"].as_bool() == Some(true));
        on && s[option].as_bool() != Some(false)
    }

    /// Discord shows the newest running game, one being started, or what the
    /// pages asked for.
    pub fn game_presence(&self) {
        let list = self.running.list.lock().clone();
        let Some((id, _)) = list.last() else {
            let starting = self.launching.lock().keys().next().cloned();
            if let Some(id) = starting {
                let p = profiles::get(&self.paths, &id).unwrap_or(Value::Null);
                let name = p["name"].as_str().filter(|n| !n.is_empty()).unwrap_or(&id).to_string();
                return self.presence.set_activity("Starting Minecraft", &name);
            }
            let (d, s) = self.ui_activity.lock().clone();
            return self.presence.set_activity(&d, &s);
        };
        let p = profiles::get(&self.paths, id).unwrap_or(Value::Null);
        let details = if list.len() > 1 { format!("Playing Minecraft · {} instances", list.len()) } else { "Playing Minecraft".into() };
        let (name, version) = (p["name"].as_str().unwrap_or(""), p["version"].as_str().unwrap_or(""));
        let state = if !version.is_empty() { format!("Version {version}{}", if name.is_empty() { String::new() } else { format!(" — {name}") }) }
            else if !name.is_empty() { name.to_string() } else { "In game".into() };
        self.presence.set_activity(&details, &state);
    }

    pub fn server_root(&self, name: &str) -> std::path::PathBuf { self.paths.data.join("servers").join(name) }

    /// A line for the launcher's own log: the terminal, and the pages'
    /// developer console (devtools-log), as the Electron launcher did.
    pub fn devlog(&self, msg: impl Into<String>) {
        let m = launch::censor(&msg.into());
        eprintln!("{m}");
        self.emit.emit("devtools-log", json!(m));
    }

    fn players_updated(&self) {
        self.emit.emit("players-updated", Value::Array(accounts::load(&self.paths)));
        if let Some(me) = self.me.upgrade() { widgets::soon(&me); }
    }
    pub fn profiles_updated(self: &Arc<Self>) {
        let me = self.clone();
        tokio::spawn(async move { me.emit.emit("profiles-updated", Value::Array(profiles::sorted(&me.paths).await)); });
        widgets::soon(self);
    }
    fn select_player(&self, id: Value) {
        let _ = self.store.set("selectedPlayerId", id.clone());
        self.emit.emit("selected-player-changed", id);
        if let Some(me) = self.me.upgrade() { widgets::soon(&me); }
    }

    /// `ipcRenderer.invoke`. `Ok(None)`: not a channel this backend has yet.
    pub async fn invoke(self: &Arc<Self>, channel: &str, a: Vec<Value>) -> Result<Option<Value>> {
        // Each area answers the channels it has, and None for the rest.
        // A change to the skin library is carried to the account's other
        // computers a few seconds later (the relay's skin sync).
        let skin_change = matches!(channel, "skins:add" | "skins:remove" | "skins:reorder" | "skins:rename" | "skins:setVariant" | "skins:update" | "skins:reconcileMojang" | "skins:setMojangUrl");
        macro_rules! areas { ($($m:ident),*) => { $( if let Some(v) = Box::pin($m::invoke(self, channel, &a)).await? { if skin_change { relay::schedule_skin_sync(self); } return Ok(Some(v)); } )* } }
        areas!(instance, local_files, shell, home, app, skins, modpacks, imports, extras, themes, servers, relay, server_more, eventserver, desktop, dev, remod, cloud, icons, models, appicon, packs, older);
        let p = &self.paths;
        let v = match channel {
            "app:info" => json!({ "version": crate::VERSION, "os": std::env::consts::OS, "arch": std::env::consts::ARCH, "mobile": self.mobile }),
            "get-settings" => self.settings(),
            "get-setting" => { let k = s(&arg(&a, 0)); self.settings().get(&k).cloned().unwrap_or(Value::Null) }
            "set-setting" => {
                let k = s(&arg(&a, 0));
                match a.get(1) { None | Some(Value::Null) => self.store.delete(&k)?, Some(v) => self.store.set(&k, v.clone())? }
                self.emit.emit("settings-updated", self.settings());
                if k == "discordPresence" { self.presence.set_enabled(self.settings()["discordPresence"].as_bool().unwrap_or(true)); }
                self.store.get(&k).unwrap_or(Value::Null)
            }
            "get-profile-by-id" => profiles::get(p, &s(&arg(&a, 0))).unwrap_or(Value::Null),
            // The list the home page's "Continue playing" draws, asked for and
            // answered: the same list as the get-profiles-latest event, which a
            // page could miss when its listener was not registered yet.
            "profiles:latest" => Value::Array(profiles::sort_by(profiles::load(p), "lastused-desc", &[]).await),
            "get-profiles-list" => Value::Array(profiles::sorted(p).await.iter().map(|x| json!({ "id": x["id"], "name": x["name"], "version": x["version"], "loader": x["loader"] })).collect()),
            "get-running-instances" => self.running.snapshot(),
            "get-launching-instances" => Value::Array(self.launching.lock().values().cloned().collect()),
            "stop-instance-by-pid" => json!(launch::stop(arg(&a, 0).as_u64().unwrap_or(0) as u32)),
            "cancel-launch" => { let id = s(&arg(&a, 0)["profileId"]); self.launching.lock().remove(&id); self.emit.emit("launch-progress", json!({ "profileId": id, "done": true })); json!(true) }
            "get-selected-player" => self.store.get("selectedPlayerId").unwrap_or(Value::Null),
            "get-players" => Value::Array(accounts::load(p)),
            "list-players" => Value::Array(accounts::load(p).iter().map(|x| json!({ "id": x["id"], "username": x["username"],
                "name": x.pointer("/auth/name").cloned().unwrap_or(x["username"].clone()), "type": x["type"] })).collect()),
            "players:reorder" => {
                let order: Vec<Value> = arg(&a, 0)["order"].as_array().cloned().unwrap_or_default();
                let mut list = accounts::load(p);
                list.sort_by_key(|x| order.iter().position(|o| accounts::same_id(o, &x["id"])).unwrap_or(usize::MAX));
                accounts::save(p, &list)?; self.players_updated(); json!({ "success": true })
            }
            "activity:list" => self.activities.list(),
            "versions:list" => versions::manifest().await?,
            "loaders:versions" => {
                let o = arg(&a, 0);
                let (loader, game) = (s(&o["loader"]), s(&o["version"]));
                match loader.as_str() {
                    "neoforge" => json!(crate::loaders::neoforge_builds(&game).await?),
                    _ => json!([crate::loaders::latest(&loader, &game).await?]),
                }
            }
            "modrinth:search" => {
                let o = arg(&a, 0);
                modrinth::search(&s(&o["query"]), o["type"].as_str().unwrap_or("mod"), o["version"].as_str(), o["loader"].as_str(),
                    o["offset"].as_u64().unwrap_or(0) as u32, o["limit"].as_u64().unwrap_or(20) as u32).await?
            }
            "modrinth:install" => {
                let o = arg(&a, 0);
                let prof = profiles::get(p, &s(&o["profileId"])).ok_or_else(|| anyhow!("No such instance"))?;
                let root = profiles::root_of(p, &prof);
                match modrinth::install(&root, &s(&o["projectId"]), o["type"].as_str().unwrap_or("mod"),
                    prof["version"].as_str().unwrap_or(""), prof["loader"].as_str().unwrap_or("vanilla")).await {
                    Ok(files) => { self.emit.emit("mods-changed", json!({ "type": "instance", "id": o["profileId"] })); json!({ "success": true, "files": files }) }
                    Err(e) => json!({ "success": false, "error": e.to_string() }),
                }
            }
            "instance:content" => {
                let prof = profiles::get(p, &s(&arg(&a, 0)["profileId"])).ok_or_else(|| anyhow!("No such instance"))?;
                modrinth::list_content(&profiles::root_of(p, &prof))
            }
            "mod-download" => {
                let o = arg(&a, 0);
                let server = o["server"].as_bool().unwrap_or(false);
                let id = s(&o["id"]);
                let base = if server { p.data.join("servers").join(&id) } else {
                    profiles::get(p, &id).map(|x| profiles::root_of(p, &x)).unwrap_or_else(|| p.clients().join(&id))
                };
                match modrinth::download_into(&base, o["projectType"].as_str().unwrap_or("mod"), server, &s(&o["fileUrl"]), None).await {
                    Ok(path) => {
                        let kind = o["projectType"].as_str().unwrap_or("mod");
                        let replaced = if kind == "mod" || kind == "plugin" { crate::content::replace_same_mod_id(path.parent().unwrap(), &path.file_name().unwrap().to_string_lossy()) } else { vec![] };
                        json!({ "success": true, "path": path, "replaced": replaced })
                    }
                    Err(e) => json!({ "success": false, "error": e.to_string() }),
                }
            }
            "instance:launch" => { self.clone().launch(arg(&a, 0)).await; json!({ "success": true }) }
            c if c.starts_with("client-fs:") || c.starts_with("server-fs:") => {
                let o = arg(&a, 0);
                let (kind, op) = c.split_once(':').unwrap();
                let root = if kind == "client-fs" {
                    let id = s(&o["id"]);
                    profiles::get(p, &id).map(|x| profiles::root_of(p, &x)).unwrap_or_else(|| p.clients().join(&id))
                } else { self.server_root(&s(&o["name"])) };
                match fsbrowse::dispatch(&root, op, &o) { Some(v) => v, None => return Ok(None) }
            }
            _ => return Ok(None),
        };
        Ok(Some(v))
    }

    /// `ipcRenderer.send`: fire and forget; answers come back as events.
    /// Returns whether the channel is one this backend has.
    pub fn send(self: &Arc<Self>, channel: &str, a: Vec<Value>) -> bool {
        if instance::send(self, channel, &a) || shell::send(self, channel, &a) || app::send(self, channel, &a) || relay::send(self, channel, &a) || desktop::send(self, channel, &a) || older::send(self, channel, &a) { return true; }
        let me = self.clone();
        let latest = channel == "get-profiles-latest";
        let p = &self.paths;
        match channel {
            "get-profiles" | "get-profiles-latest" => {
                tokio::spawn(async move {
                    let list = if latest { profiles::sort_by(profiles::load(&me.paths), "lastused-desc", &[]).await } else { profiles::sorted(&me.paths).await };
                    me.emit.emit("profiles-list", Value::Array(list));
                });
            }
            "create-profile" => match profiles::create(p, &arg(&a, 0)) {
                Ok(np) => { self.profiles_updated(); self.emit.emit("profile-created", np); }
                Err(e) => self.emit.emit("create-profile-error", json!(e.to_string())),
            },
            "edit-profile" => match profiles::edit(p, &arg(&a, 0)) {
                Ok(_) => self.profiles_updated(),
                Err(e) => self.emit.emit("edit-profile-error", json!(e.to_string())),
            },
            "delete-profile" => match profiles::delete(p, &arg(&a, 0)) {
                Ok(()) => self.profiles_updated(),
                Err(e) => self.emit.emit("delete-profile-error", json!(e.to_string())),
            },
            "set-selected-player" => self.select_player(arg(&a, 0)),
            "delete-player" | "remove-player" => {
                let x = arg(&a, 0);
                let id = if x.is_object() { x["id"].clone() } else { x };
                if let Ok(rest) = accounts::remove(p, &id) {
                    if let Some(first) = rest.first() { self.select_player(first["id"].clone()); }
                    self.players_updated();
                }
            }
            "create-cracked-player" if !(accounts::load(p).iter().any(|x| x["type"] == "microsoft") || self.allow_cracked.load(Ordering::SeqCst)) => {
                self.emit.emit("login-error", json!("Sign in with a Microsoft account before adding an offline one."));
            }
            "create-cracked-player" => match accounts::add_offline(p, &s(&arg(&a, 0))) {
                Ok(np) => { self.select_player(np["id"].clone()); self.players_updated(); }
                Err(e) => self.emit.emit("login-error", json!(e.to_string())),
            },
            "get-players" => self.emit.emit("players-list", Value::Array(accounts::load(p))),
            "activity:report" => self.activities.report(&arg(&a, 0), &self.emit),
            "login-microsoft-qr" | "login-microsoft" => { tokio::spawn(async move { me.qr_login().await }); }
            "cancel-qr-login" => { if let Some(f) = self.qr.lock().take() { f.store(true, Ordering::SeqCst); } }
            "launch-profile" => { let o = arg(&a, 0); tokio::spawn(async move { me.launch(o).await }); }
            _ => return false,
        }
        true
    }

    async fn qr_login(self: Arc<Self>) {
        let flag = Arc::new(AtomicBool::new(false));
        if let Some(old) = self.qr.lock().replace(flag.clone()) { old.store(true, Ordering::SeqCst); }
        let reply = |v: Value| self.emit.emit("qr-login-update", v);
        let run = async {
            let dc = accounts::device_code_start().await?;
            let link = dc.link();
            reply(json!({ "status": "pending", "qr": qr_data_url(&link), "userCode": dc.user_code, "verificationUri": dc.verification_uri, "link": link }));
            let (token, refresh) = accounts::device_code_poll(&dc, || flag.load(Ordering::SeqCst)).await?;
            let auth = accounts::complete_live_login(&token, None).await?;
            let name = auth["name"].as_str().unwrap_or("").to_string();
            let id = accounts::store_login(&self.paths, auth, refresh)?;
            Ok::<_, anyhow::Error>((id, name))
        };
        match run.await {
            Ok((id, name)) => { self.select_player(id); reply(json!({ "status": "success", "username": name })); self.players_updated(); }
            Err(e) if flag.load(Ordering::SeqCst) || e.to_string() == "__aborted__" => reply(json!({ "status": "cancelled" })),
            Err(e) => reply(json!({ "status": "error", "error": e.to_string() })),
        }
    }

    fn log(&self, id: &str, msg: impl Into<String>) { self.log_run(id, None, &msg.into()); }

    /// A line of an instance's log: kept (with its run), and sent to the page.
    pub fn log_run(&self, id: &str, run: Option<&str>, msg: &str) {
        let msg = launch::censor(msg);
        for l in msg.lines() {
            self.runs.line(id, run, l);
            if let Some(me) = self.me.upgrade() { gamelife::watch_mod_issues(&me, id, l); }
            if let Some(port) = extras::lan_port(l) {
                self.lan.lock().insert(id.to_string(), port);
                self.emit.emit("instance-lan-detected", json!({ "profileId": id, "port": port }));
            }
        }
        self.emit.emit("launcher-log", json!({ "profileId": id, "run": run, "msg": msg }));
    }

    /// `launch-profile`: `{ profileId, playerId?, quickPlay?, quickplaybool?, quickplayip? }`.
    pub async fn launch(self: Arc<Self>, o: Value) { let _ = self.launch_now(o).await; }

    /// The same, saying how it went: Ok once the game has started.
    pub async fn launch_now(self: Arc<Self>, o: Value) -> std::result::Result<(), String> {
        let id = s(&o["profileId"]);
        let r = self.clone().launch_inner(&id, &o).await;
        // Started, failed or cancelled: Discord no longer says "Starting".
        if r.is_err() { self.launching.lock().remove(&id); }
        self.game_presence();
        if let Err(e) = r {
            self.log(&id, format!("[ERROR] {e:#}"));
            self.emit.emit("launch-progress", json!({ "profileId": id, "done": true, "error": e.to_string() }));
            self.emit.emit("launch-error", json!({ "profileId": id, "error": e.to_string() }));
            return Err(e.to_string());
        }
        Ok(())
    }

    /// A desktop shortcut's instance link, started without the launcher's
    /// window (the Electron launcher's cold start from a shortcut): what the
    /// splash shows, and the launch to make. Err: why it cannot.
    pub fn instance_link(&self, link: &str) -> std::result::Result<(Value, Value), String> {
        let u = url::Url::parse(link).map_err(|e| e.to_string())?;
        if u.host_str() != Some("instance") { return Err("Not an instance link".into()); }
        let get = |k: &str| u.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned()).unwrap_or_default();
        let profile = profiles::get(&self.paths, &get("id")).ok_or("Profile not found")?;
        let players = accounts::load(&self.paths);
        let mut player = Value::String(get("account"));
        if get("account").is_empty() || !players.iter().any(|p| accounts::same_id(&p["id"], &player)) {
            player = self.store.get("selectedPlayerId").unwrap_or(Value::Null);
        }
        if player.is_null() { return Err("No account selected".into()); }
        let loader = profile["loader"].as_str().filter(|l| *l != "vanilla").unwrap_or("");
        let label = [loader, profile["version"].as_str().unwrap_or("")].iter().filter(|x| !x.is_empty()).cloned().collect::<Vec<_>>().join(" ");
        let info = json!({ "name": profile["name"].as_str().unwrap_or("Minecraft"),
            "version": label,
            "icon": profile["icon"], "theme": self.settings() });
        let mut args = json!({ "profileId": profile["id"], "playerId": player });
        match get("mode").as_str() {
            "world" if !get("world").is_empty() => { args["quickPlay"] = json!({ "type": "singleplayer", "identifier": get("world") }); }
            "server" if !get("server").is_empty() => {
                let modern = crate::migrate::version_at_least(profile["version"].as_str().unwrap_or(""), "1.20");
                args["quickPlay"] = json!({ "type": if modern { "multiplayer" } else { "legacy" }, "identifier": get("server") });
            }
            _ => {}
        }
        if !get("args").is_empty() { args["shortcutArgs"] = json!(get("args")); }
        Ok((info, args))
    }

    async fn launch_inner(self: Arc<Self>, id: &str, o: &Value) -> Result<()> {
        let p = &self.paths;
        if profiles::get(p, id).is_none() { bail!("No such instance"); }
        if self.launching.lock().contains_key(id) { self.log(id, "[WARN] This profile is already launching. Please wait."); return Ok(()); }
        let running = self.running.list.lock().iter().any(|(i, _)| i == id);
        if running && o["again"] != true { self.log(id, "[WARN] This profile is already running. Please close it first."); return Ok(()); }
        self.launching.lock().insert(id.to_string(), json!({ "id": id, "label": "Getting ready" }));
        self.game_presence();
        gamelife::launch_begins(&self, id);
        if running { self.log(id, "[INFO] Starting another copy of this instance."); }
        // The mod or pack it was made from, on its newest build for this version.
        {
            let me = self.clone();
            let idc = id.to_string();
            let log = move |m: String| me.log(&idc, m);
            match gamelife::update_source_project(&self, id, &log).await {
                Ok(Some(_)) => self.profiles_updated(),
                Ok(None) => {}
                Err(e) => self.log(id, format!("[WARN] Could not update what it was made from: {e}")),
            }
        }
        // A project instance whose branch moved while nobody was watching:
        // its version and loader read again, its mods moved before it starts.
        if profiles::get(p, id).map(|x| x.pointer("/project/root").is_some()).unwrap_or(false) {
            let r = dev::after_project_changed(&self, id, true).await;
            if let Some(ch) = r["changed"].as_array().filter(|c| !c.is_empty()) {
                let said: Vec<String> = ch.iter().map(|c| format!("{} {} -> {}", s(&c["what"]), c["from"].as_str().unwrap_or("?"), s(&c["to"]))).collect();
                self.log(id, format!("[INFO] The project changed: {}", said.join(", ")));
                if !r["report"].is_null() {
                    self.log(id, format!("[INFO] Mods moved: {} updated, {} set aside (no build yet).", r["report"]["updated"].as_array().map(|a| a.len()).unwrap_or(0), r["report"]["deferred"].as_array().map(|a| a.len()).unwrap_or(0)));
                }
            }
        }
        let root_now = profiles::get(p, id).map(|x| profiles::root_of(p, &x)).unwrap_or_default();
        // The instance's data packs into every world it has.
        gamelife::spread_datapacks(&root_now);
        // A plugin's "each time it starts" updaters, before anything is read.
        app::run_plugins(&self, "launch", Some(("instance", id))).await;
        let profile = profiles::get(p, id).ok_or_else(|| anyhow!("No such instance"))?;
        let pid_v = if o["playerId"].is_null() { self.store.get("selectedPlayerId").unwrap_or(Value::Null) } else { o["playerId"].clone() };
        let player = accounts::load(p).into_iter().find(|x| accounts::same_id(&x["id"], &pid_v))
            .or_else(|| accounts::load(p).into_iter().next())
            .ok_or_else(|| anyhow!("Add an account first"))?;
        let player = if player["type"] == "microsoft" {
            match accounts::refresh(p, &player["id"], false).await {
                Ok(x) => x,
                Err(e) => { self.log(id, format!("[ERROR] Failed to refresh the Microsoft sign-in: {e}")); player }
            }
        } else { player };
        let auth = accounts::game_auth(&player);
        // Dev mods brought up to their newest build, and a dev instance
        // started through its own project's Gradle.
        dev::sync(&self, "instance", id).await;
        packs::refresh(&self, id).await;
        // Options and servers shared between instances, picked up again (the
        // last session detached servers.dat by saving it).
        let _ = crate::servers_dat::apply(p, &self.store);
        // The links this instance has, which the game (1.20+) skips otherwise.
        let links = gamelife::write_allowed_symlinks(&profiles::root_of(p, &profile));
        if !links.is_empty() { self.log(id, format!("[INFO] Allowing {} symlink target{}: {}", links.len(), if links.len() == 1 { "" } else { "s" }, links.join(", "))); }
        // Played now: a last-used sort (and the sidebar's three) moves it up.
        profiles::touch(p, id);
        self.profiles_updated();
        if profile.pointer("/project/root").and_then(|v| v.as_str()).is_some() {
            let run = self.runs.begin(id);
            return dev::launch_gradle(&self, id, &profile, &auth, &run).await;
        }
        let settings = self.settings();
        let num = |v: &Value| v.as_u64().or_else(|| v.as_str().and_then(|x| x.parse().ok()));
        let quick = if o["quickPlay"]["type"].is_string() && !o["quickPlay"]["identifier"].is_null() { Some(o["quickPlay"].clone()) }
            else if o["quickplaybool"].as_bool() == Some(true) { Some(json!({ "type": "legacy", "identifier": o["quickplayip"] })) } else { None };
        let world = quick.as_ref().filter(|q| q["type"] == "singleplayer").map(|q| s(&q["identifier"])).unwrap_or_default();
        let opts = Options {
            ram_min_mb: num(&profile["ramMin"]).or(num(&settings["ramInstancesMin"])).unwrap_or(2048),
            ram_max_mb: num(&profile["ramMax"]).or(num(&settings["ramInstancesMax"])).unwrap_or(4096),
            custom_java: settings["customJavaPath"].as_str().filter(|c| !c.is_empty()).map(String::from),
            verify: settings["verifyGameFiles"].as_bool() != Some(false),
            quick_play: quick,
            extra_jvm: {
                // Java agents an imported Prism instance brought with it come
                // first, then Settings > Game's arguments for every instance,
                // then the instance's own (later ones win).
                let me = self.clone();
                let me2 = self.clone();
                let mut v = crate::imports::java_agent_args(&p.data, &profile, move |l| me.log(id, l)).await;
                v.extend(settings["jvmArgs"].as_str().unwrap_or("").split_whitespace().map(String::from));
                v.extend(profile["launchArgs"].as_str().unwrap_or("").split_whitespace().map(String::from));
                // Dev logging: Java's crash file where the crash window looks,
                // and the agent that keeps a record of the game's last moments.
                if self.dev_on("mcDev", "mcDevLogging") { v.extend(gamelife::devlog_args(p, &profiles::root_of(p, &profile), &|l| me2.log(id, l))); }
                // Extra arguments a desktop shortcut carries for this launch.
                v.extend(o["shortcutArgs"].as_str().unwrap_or("").split_whitespace().map(String::from));
                v
            },
            extra_game: settings["gameArgs"].as_str().unwrap_or("").split_whitespace().map(String::from).collect(),
            window: match (num(&settings["gameWidth"]), num(&settings["gameHeight"])) {
                (Some(w), Some(h)) if w > 0 && h > 0 => Some((w as u32, h as u32)),
                _ => None,
            },
            fullscreen: settings["gameFullscreen"].as_bool() == Some(true),
            files_only: self.handoff.is_some(),
        };
        let run = self.runs.begin(id);
        let to_run: crate::events::SharedEmitter = Arc::new(RunEmitter { b: self.clone(), id: id.to_string(), run: run.clone() });
        let prepared = launch::prepare(p, &profile, &auth, &opts, &to_run).await?;
        // An offline account's own skin goes in as a resource pack, written now
        // that the client jar is here to say which format and layout it wants.
        if player["type"] == "cracked" {
            let root = profiles::root_of(p, &profile);
            let version = profile["version"].as_str().unwrap_or("");
            match self.heads.cracked()[s(&player["id"])]["base64"].as_str() {
                Some(b64) => {
                    self.log_run(id, Some(&run), "[skin] Applying the offline account skin...");
                    if let Err(e) = crate::offline_skin::apply(&root, version, b64) { self.log_run(id, Some(&run), &format!("[WARN] Couldn't apply the offline skin: {e}")); }
                }
                None => crate::offline_skin::remove(&root),
            }
        }
        if !self.launching.lock().contains_key(id) { self.log(id, "[Redstone] Cancelled"); return Ok(()); }
        self.launching.lock().remove(id);
        self.log(id, format!("[Redstone] Starting {} as {}", prepared.version_id, auth.name));
        match &self.handoff {
            Some(h) => { h.launch(&profile, &prepared, &auth)?; self.emit.emit("launch-progress", json!({ "profileId": id, "done": true })); }
            None => {
                let (me, pid_s, run2, name) = (self.clone(), id.to_string(), run.clone(), s(&profile["name"]));
                let pid = launch::spawn(prepared, id.to_string(), self.running.clone(), to_run, Box::new(move |pid, code, ms| {
                    me.runs.ended(&pid_s, &run2);
                    me.game_presence();
                    if me.lan.lock().remove(&pid_s).is_some() { me.emit.emit("instance-lan-closed", json!({ "profileId": pid_s })); }
                    crate::runs::add_playtime(&me.paths, &pid_s, ms);
                    me.log_run(&pid_s, Some(&run2), &format!("[INFO] Instance \"{pid_s}\" exited with code {}", code.map(|c| c.to_string()).unwrap_or("?".into())));
                    tokio::spawn(async move { gamelife::after_exit(&me, &pid_s, &name, pid, code).await; });
                })).await?;
                self.runs.started(id, &run, pid);
                gamelife::claim_world(&self, id, pid, &world);
                self.log_run(id, Some(&run), &format!("[INFO] Launched Minecraft instance \"{id}\" (PID {pid})"));
                self.game_presence();
            }
        }
        Ok(())
    }
}

/// Work started once the window is up: the update for next time, and the
/// default skins (from the latest client jar) for heads.
pub fn startup(b: Arc<Backend>) {
    // An account whose sign-in is gone for good is said once, everywhere.
    {
        let w = Arc::downgrade(&b);
        let told = Mutex::new(std::collections::HashSet::<String>::new());
        let _ = accounts::ON_REAUTH.set(Box::new(move |p: &Value| {
            let Some(b) = w.upgrade() else { return };
            if !told.lock().insert(p["id"].to_string()) { return; }
            let name = p["username"].as_str().or(p["auth"]["name"].as_str()).unwrap_or("An account").to_string();
            b.emit.emit("account-needs-signin", json!({ "id": p["id"], "name": name }));
            b.players_updated();
        }));
    }
    crate::version_icons::configure(b.paths.data.clone());
    app::start_plugins(&b);
    relay::adopt_e4mc_shares(&b);
    servers::startup(&b);
    desktop::refresh_shortcut_icons(&b);
    if !b.mobile { appicon::draw_if_missing(&b); }
    dev::startup(&b);
    remod::startup(&b);
    cloud::startup(&b);
    tokio::spawn(app::stage_update(b.clone()));
    if !b.mobile {
        tokio::spawn(follow_running(b.clone()));
        // The launcher's own Java onto the newest build of each: a minute in,
        // then daily.
        let me = b.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(60)).await;
            loop {
                if me.settings()["autoDownloadJava"] != false { crate::java::update_all(&me.paths.runtimes(), |l| me.devlog(l)).await; }
                tokio::time::sleep(std::time::Duration::from_secs(24 * 3600)).await;
            }
        });
        // A shortcut whose icon is gone, pointed at the icon again (Windows).
        let me = b.clone();
        tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_secs(5)).await; appicon::repair_broken_shortcuts(&me).await; });
    }
    // Instances that follow the newest release (or snapshot) kept on it while
    // the launcher is open: eight seconds in, then every fifteen minutes.
    {
        let me = b.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(8)).await;
            loop {
                gamelife::auto_update_tracked(&me).await;
                tokio::time::sleep(std::time::Duration::from_secs(15 * 60)).await;
            }
        });
    }
    gamelife::prune_sized_heads(&b.paths.data);
    widgets::start(&b);
    let h = b.heads.clone();
    tokio::spawn(async move { if let Err(e) = h.build_defaults().await { eprintln!("default skins: {e:#}"); } });
    // The gender-mod easter egg looks at what is running every few seconds.
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_secs(4)).await;
        loop {
            skins::gender_tick(&b);
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
    });
}

/// The launcher is closing: what was waiting to be written, written.
pub async fn before_exit(b: &Arc<Backend>) {
    b.heads.save_now();
    appicon::finish_owed(b).await;
    let _ = b.store.set("runningInstances", b.running.snapshot());
}

/// The running games are written down (as the Electron launcher did, under
/// the same name), so a launcher opened while a game is still running --
/// this one restarted, or after the Electron one -- shows it as running and
/// counts its play time. Ones started elsewhere are watched until they end.
async fn follow_running(b: Arc<Backend>) {
    const KEY: &str = "runningInstances";
    let mut adopted: Vec<u32> = vec![];
    let mut written = Value::Null;
    loop {
        // Games another launcher wrote down -- the Electron one, or another
        // copy of this one -- picked up whenever they appear, not only at
        // start: one started while this launcher was open went uncounted
        // (and Discord said "Idle" over it), and writing our list back
        // erased it from the record.
        let mut changed = false;
        for e in b.store.get(KEY).and_then(|v| v.as_array().cloned()).unwrap_or_default() {
            let (Some(id), Some(pid)) = (e["id"].as_str().map(String::from).or_else(|| e["id"].as_i64().map(|n| n.to_string())), e["pid"].as_u64().map(|p| p as u32)) else { continue };
            if pid == 0 || b.running.list.lock().iter().any(|(_, p)| *p == pid) || !crate::servers::alive(pid) { continue; }
            if let Some(t) = e["startTime"].as_i64() { b.running.started.lock().insert(pid, t); }
            b.running.list.lock().push((id, pid));
            adopted.push(pid);
            changed = true;
        }
        for pid in adopted.clone() {
            if crate::servers::alive(pid) { continue; }
            adopted.retain(|p| *p != pid);
            let gone = { let mut l = b.running.list.lock(); let i = l.iter().position(|(_, p)| *p == pid); i.map(|i| l.remove(i)) };
            let since = b.running.started.lock().remove(&pid);
            if let (Some((id, _)), Some(t)) = (&gone, since) { crate::runs::add_playtime(&b.paths, id, profiles::now_ms() - t); }
            changed = true;
        }
        if changed { b.emit.emit("running-instances-changed", b.running.snapshot()); b.game_presence(); }
        let now = b.running.snapshot();
        if now != written {
            let _ = b.store.set(KEY, now.clone());
            written = now;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

/// A launch's messages: its log lines go into its run as they are sent.
struct RunEmitter { b: Arc<Backend>, id: String, run: String }
impl crate::events::Emitter for RunEmitter {
    fn emit(&self, c: &str, p: Value) {
        if c == "launcher-log" { self.b.log_run(&self.id, Some(&self.run), p["msg"].as_str().unwrap_or("")); } else { self.b.emit.emit(c, p); }
    }
}

/// A QR code for a link, as an image the page can show.
pub fn qr_data_url(link: &str) -> String {
    match qrcode::QrCode::new(link.as_bytes()) {
        Ok(code) => {
            let svg = code.render::<qrcode::render::svg::Color>().min_dimensions(240, 240).quiet_zone(true).build();
            format!("data:image/svg+xml;base64,{}", base64::engine::general_purpose::STANDARD.encode(svg))
        }
        Err(_) => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::events::Recorder;
    #[tokio::test]
    async fn pages_get_what_they_asked_for() {
        let d = tempfile::tempdir().unwrap();
        let rec = Arc::new(Recorder::default());
        let b = Backend::new(Paths::at(d.path()), rec.clone(), None, false);
        assert!(b.send("create-profile", vec![json!({ "name": "Test", "version": "1.21.4" })]));
        let made = rec.0.lock().iter().find(|(c, _)| c == "profile-created").map(|(_, v)| v.clone()).unwrap();
        assert_eq!(made["id"], "Test");
        assert_eq!(b.invoke("get-profile-by-id", vec![json!("Test")]).await.unwrap().unwrap()["version"], "1.21.4");
        b.invoke("set-setting", vec![json!("baseColor"), json!("#123456")]).await.unwrap();
        assert_eq!(b.invoke("get-settings", vec![]).await.unwrap().unwrap()["baseColor"], "#123456");
        assert!(b.invoke("some:channel-never-ported", vec![]).await.unwrap().is_none());
        // Refused without a Microsoft account (as before), allowed with the test switch.
        b.send("create-cracked-player", vec![json!("Alex")]);
        assert_eq!(b.invoke("list-players", vec![]).await.unwrap().unwrap(), json!([]));
        b.allow_cracked.store(true, Ordering::SeqCst);
        b.send("create-cracked-player", vec![json!("Alex")]);
        assert_eq!(b.invoke("list-players", vec![]).await.unwrap().unwrap()[0]["name"], "Alex");
        assert!(qr_data_url("https://example.com").starts_with("data:image/svg+xml;base64,"));
    }
}

/// The app runs `invoke` on a multi-threaded runtime, so its future must be
/// Send: a lock held across an await fails to compile here, in the core,
/// rather than only in the app.
#[allow(dead_code)]
fn invoke_is_send(b: Arc<Backend>) {
    fn send<T: Send>(_: T) {}
    send(async move { b.invoke("", vec![]).await });
}
