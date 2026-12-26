# Redstone Launcher 2.0: Tauri and Rust

This branch (`tauri`) moves the launcher off Electron. The app is Tauri 2; the
backend is Rust (`crates/redstone-core`), shared by the desktop app and the
phone app. The desktop window shows the same pages as before (`frontend/`),
through a shim (`src-tauri/src/electron-shim.js`) that gives them Electron's
`ipcRenderer`, answered by the Rust backend on the same channel names. The
phone has its own pages (`mobile/`) on the same backend.

Data stays where and how the Electron app kept it (`profiles.json`,
`players.json`, `config.json`, `client/<id>`, `assets/`), so an existing
install's instances, accounts and settings carry over.

## Layout

| Path | What |
| --- | --- |
| `crates/redstone-core` | The backend: settings, instances, accounts, game files, Java, loaders, launching, Modrinth, and the page channels (`ipc.rs`). |
| `src-tauri` | The Tauri app: the window, the channel bridge, the Android hand-off. |
| `src-tauri/gen/android` | The Android project. `AmethystPlugin.kt` hands a prepared game to Amethyst. |
| `mobile/` | The phone's pages. |
| `android/amethyst-bridge` | The one class added to Amethyst so its game process uses our instance's folders. |
| `scripts/fetch-amethyst.mjs` | Puts the latest Amethyst release into the Android build. |
| `backend/` | The Electron backend, kept as the reference for what is still to port. Not built. |

## The phone and Amethyst

On a phone the Rust backend prepares the instance (version files, libraries,
assets, loader) exactly as on the desktop. Then the game is handed to
[Amethyst](https://github.com/AngelAuraMC/Amethyst-Android), the
continuation of PojavLauncher (LGPL-3.0), built into the app. Amethyst runs
it: its Java for Android, its renderers and its touch controls.

`scripts/fetch-amethyst.mjs` takes Amethyst's latest release every time it
runs. It builds the release's source as a library module (`:amethyst`), and
takes from the release's APK the parts Amethyst's own CI builds separately:
its launcher natives and its bundled Java.

## Building

Desktop needs Node (build time only), Rust from https://rustup.rs and,
on Windows, the Visual Studio C++ build tools ("Desktop development with
C++") plus WebView2, which Windows 10/11 already has. Linux also needs
the WebKitGTK packages listed in the Tauri prerequisites.

After switching to this branch from `main`, install again: `node_modules`
is not touched by `git checkout`, so it still holds the Electron packages
and not the Tauri CLI, and `npx tauri` then fails with "could not
determine executable to run".

    npm install
    npx tauri dev        # or: npx tauri build

The first `tauri dev` compiles every Rust crate and takes a few minutes;
later runs only rebuild what changed.
`REDSTONE_MOBILE_UI=1 npx tauri dev` shows the phone's pages in a
phone-sized window.

Android needs the Android SDK, NDK 27 and CMake 3.22.1
(`ANDROID_HOME`, `NDK_HOME`):

    node scripts/fetch-amethyst.mjs
    npx tauri android build --apk --debug --target aarch64

CI: `.github/workflows/tauri-build.yml` builds all of it on every push to
`tauri` and uploads the results as artifacts. It never makes a release.

## What is ported

| Done in Rust | Channels |
| --- | --- |
| Settings | `get-settings`, `get-setting`, `set-setting` |
| Instances | `get-profiles`, `get-profiles-latest`, `get-profile-by-id`, `get-profiles-list`, `create-profile`, `edit-profile`, `delete-profile` |
| Accounts | `get-players`, `list-players`, `get-selected-player`, `set-selected-player`, `create-cracked-player`, `delete-player`, `players:reorder`, `login-microsoft-qr` / `login-microsoft` (device code), `cancel-qr-login` |
| Playing | `launch-profile`, `get-running-instances`, `get-launching-instances`, `stop-instance-by-pid`, `cancel-launch`; events `launch-progress`, `launcher-log`, `running-instances-changed` |
| Content | `mod-download`, `modrinth:search`, `modrinth:install`, `instance:content` |
| Game files | Mojang's version files with inheritance, libraries and natives (both styles), assets (including legacy and resources), Java (Mojang's runtimes, Temurin, the system's), Fabric, Quilt, Forge and NeoForge |

Checked by starting vanilla 1.21.4, Fabric 1.21.4 and NeoForge 1.21.1 to their
title screens, the latter two from the app's Play button.

## Not ported yet

Everything else the Electron backend did. Pages that use it get `null`, and
the app prints `[not ported yet] <channel>` once per channel, which is the
running list of what to port next. By area, roughly in order:

1. The rest of the instance pages: content listing and toggling, worlds,
   servers list, screenshots, logs on disk, groups, sorting, icons, drafts,
   instance settings, copying, exporting.
2. Modpacks: `.mrpack` and CurseForge packs, install and update; CurseForge
   browsing and downloads.
3. Servers: making, running, consoles, the relay and sharing, plugins.
4. Skins and capes, the skin editor, friends.
5. Cloud sync, Git, launcher plugins, themes and fonts, Discord presence,
   desktop shortcuts, updates and notifications.
6. Mod development (dev instances and Gradle), resource-pack tools, icon and
   model rendering.
