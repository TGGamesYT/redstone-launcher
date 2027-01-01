//! Redstone Launcher's backend, in Rust.
//!
//! This is the same backend for the desktop app and the phone app. It keeps
//! everything on disk in the formats the Electron launcher used -- profiles.json,
//! players.json, config.json, an instance's folder under `client/<id>` holding
//! its own `versions` and `libraries`, the assets shared under `assets` -- so
//! the two read each other's instances and accounts.
//!
//! The UI talks to it by the same channel names the Electron pages already
//! use (see `ipc`), so the pages carry over unchanged.

pub mod crashdiag;
pub mod paths;
pub mod store;
pub mod events;
pub mod http;
pub mod profiles;
pub mod accounts;
pub mod rules;
pub mod versions;
pub mod java;
pub mod loaders;
pub mod launch;
pub mod modrinth;
pub mod nbt;
pub mod content;
pub mod ui;
pub mod discord;
pub mod heads;
pub mod gender;
pub mod offline_skin;
pub mod curse_manual;
pub mod modpacks;
pub mod remote_zip;
pub mod imports;
pub mod credits;
pub mod themes;
pub mod game_font;
pub mod system_fonts;
pub mod rcon;
pub mod servers;
pub mod relay;
pub mod upnp;
pub mod serverpack;
pub mod server_join;
pub mod event_server;
pub mod shortcuts;
pub mod devproject;
pub mod git;
pub mod remod;
pub mod model_assets;
pub mod classfile;
pub mod mc_mappings;
pub mod entity_models;
pub mod version_icons;
pub mod app_icon;
pub mod pack_tools;
pub mod quiclime;
pub mod cloud;
pub mod skin_pixels;
pub mod skinlib;
pub mod plugins;
pub mod updates;
pub mod servers_dat;
pub mod runs;
pub mod export;
pub mod curseforge;
pub mod migrate;
pub mod activity;
pub mod local;
pub mod server_packs;
pub mod ipc;

pub use events::{Emitter, NullEmitter};
pub use paths::Paths;

/// The launcher's version, from the workspace.
/// package.json's version (build.rs).
pub const VERSION: &str = env!("REDSTONE_VERSION");

/// What Microsoft's and Mojang's servers are told is calling them. The
/// Minecraft services are behind Cloudflare and refuse a request with no
/// User-Agent or a library's default one.
pub fn user_agent() -> String {
    format!("RedstoneLauncher/{} (+https://redstone-launcher.com)", VERSION)
}
