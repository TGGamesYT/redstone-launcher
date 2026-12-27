# Redstone Launcher 2.0: Tauri and Rust

This branch (`tauri`) moves the launcher off Electron. The app is Tauri 2; the
backend is Rust (`crates/redstone-core`), shared by the desktop app and the
phone app. The desktop window shows the same pages as before (`frontend/`),
through a shim (`src-tauri/src/electron-shim.js`) that gives them Electron's
`ipcRenderer`, answered by the Rust backend on the same channel names. The
phone shows the same pages, laid out for a phone (`frontend/phone.css`): the
sidebar becomes a bar along the bottom and the title bar a compact one.

Data stays where and how the Electron app kept it (`profiles.json`,
`players.json`, `config.json`, `client/<id>`, `assets/`), so an existing
install's instances, accounts and settings carry over.

## Layout

| Path | What |
| --- | --- |
| `crates/redstone-core` | The backend: settings, instances, accounts, game files, Java, loaders, launching, Modrinth, and the page channels (`ipc.rs`). |
| `src-tauri` | The Tauri app: the window, the channel bridge, the Android hand-off. |
| `src-tauri/gen/android` | The Android project. `AmethystPlugin.kt` hands a prepared game to Amethyst. |
| `frontend/phone.css` | The phone's layout of the same pages. |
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

An app targeting Android 10 or later cannot execute a program file from
its own storage directly; Termux runs them through `/system/bin/linker64`,
and so does the launcher: a server or a Forge/NeoForge installer runs as
`linker64 <runtime>/bin/java ...` (Amethyst's runtime for Java 17 and
later; `JavaCmd` in servers.rs, `java_command` in src-tauri/src/android.rs),
a child of the launcher with its console attached, while a notification
keeps the launcher alive (`ServerKeep` in JavaRun.kt). Java 8's launcher
cannot find its own folder that way, so Java 8 servers run on Amethyst's
Java loaded into a process of its own instead (`JavaRun.kt`, three slots, each kept alive by a notification); the
backend gets its process id and follows it like a server left running by
the desktop launcher (its log, RCON). Shortcuts, widgets, the pickers and
shulkr's window are in `HomeScreenPlugin.kt`, `Widgets.kt`, `FilesPlugin.kt`
and `SiteActivity.kt`; folders open in the phone's Files app through
Amethyst's document provider (`openPath` in `AmethystPlugin.kt`). The phone has no developer tools and no self-update.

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

`node scripts/unported.mjs` counts the Electron backend's channels that the
Rust backend answers, and `--list` names the rest, by file. A channel that is
not ported answers `null`, and the app prints `[not ported yet] <channel>`
once per channel.

Ported so far, by area:

- Settings, accounts (Microsoft device-code login, offline accounts) and
  instances: creating, editing, deleting, sorting, groups, drafts.
- Playing: game files (Mojang's versions with inheritance, libraries,
  natives, assets, Java runtimes), Fabric, Quilt, Forge and NeoForge,
  launching, logs, runs and playtime. Checked by starting vanilla 1.21.4,
  Fabric 1.21.4 and NeoForge 1.21.1 to their title screens.
- The instance pages: content (mods, packs, shaders, worlds) with toggling
  and updates, servers.dat with status pings, screenshots, logs, the file
  browser, exports (.mrpack and CurseForge zip), version-change migration.
- Modrinth search and installs; adding local files.
- The shell and home page: first-run pages, the EULA, notifications, the
  home layout and its tiles, news.
- Updates (check, download, staged install), launcher plugins' style sheets
  and their management, Discord presence.
- Heads, skins and capes: heads drawn from Mojang's textures (with the
  profile cache, request pacing and retries of the Electron launcher), the
  nine default skins from the latest client jar, the account's skins and
  capes on Mojang (upload, reset, cape), the local skin library (shared
  across accounts if set), wide/slim conversion, the friends list, the
  Starlight skin creator, the MineSkin gallery with its name and pixel
  screens, offline accounts' skins (and their resource pack at launch), the
  gender-mod easter egg. The pixel code is checked against the JavaScript's
  output byte for byte.
- Modpacks: .mrpack and CurseForge packs (install, preview by HTTP range
  requests, presets, updating to another build), the CurseForge files that
  must be downloaded by hand (the Downloads folder is watched), and imports
  from other launchers: Prism, MultiMC, CurseForge, the Modrinth App (its
  SQLite database), the vanilla launcher and Lunar Client, for instances,
  accounts and skins; Prism instance zips and their Java agents.
- Themes and fonts (saving, applying, exporting signed by the relay,
  importing checked against its pinned key, the font from the game jar).
- Servers: making them (vanilla, Paper, Purpur, Fabric, Quilt, Forge,
  NeoForge, a custom jar), running them attached or detached and adopting
  them after a restart, the console, RCON, EULA, players and setup; the
  summary (players, inventories, world), the Join tab (which instances can
  get in and building one that can, with the same verdicts as
  backend/server-join.js), mods' names and updates, copying a server or
  making one from an instance, exporting, an instance for a server listed
  on Modrinth, and event servers (a server described in a file: its
  questions, the server and content it makes, commands at each stage),
  and a .mrpack installed as a server (its server-side files only).
- The relay: sharing a server or a LAN world (with a UPnP direct route when
  the router allows it), the account's admin status and domains, the admin
  panel (its own window), suggestions, `friends:seen`, and the skin
  library's sync between computers. A server's resource packs are merged
  (deterministically, as backend/serverpack.js does) and served to players
  through the relay's HTTP tunnel, or on the LAN address when not shared.
  Checked against a fake relay speaking the same frames; the real one is
  not reachable from where this was built.
- e4mc: the QUIC helper (sidecar/quiclime) is a module of the core now.
  On the desktop a share runs in a copy of the app started with
  `--quiclime`, detached, so a world stays shared while the launcher is
  closed, restarted or updated, and is picked up again when it starts; the
  phone runs it inside the app. "auto" means e4mc again. Checked with the
  sidecar's own loopback test (a quiclime relay of its own, with its own
  certificate) run against the app in helper mode; e4mc's real relays are
  not reachable from the build machine.
- Desktop shortcuts and their redstonelauncher:// links (one copy of the
  app at a time: a second start hands its link to the first), schematics
  from shulkr.com in a window of their own whose downloads go into the
  instance, and the schematics list. The window's downloads are not
  checked against the real site from here.
- Mod development: a mod project read without running Gradle (loader,
  version, run folder, mod id, icon, the Java it wants), an instance that is
  a project and launches through its own Gradle's run task, dev mods swapped
  in for each new build, building either, the project's git repository
  (fetch, fast-forward pull, checkout, remotes, cloning) and signing in to
  GitHub through GitHub CLI, Yarn names for crash logs, and remod (editing
  an installed mod's or pack's manifest, icon and requirements; the TOML
  edits are byte for byte the JavaScript's). Checked by cloning Fabric's
  example mod and running its Gradle wrapper on Java 25 up to dependency
  resolution, which Maven Central refused from the build machine (429).
- Cloud sync through the person's Google Drive: signing in (PKCE), the
  kinds kept in step, instances and worlds, world locks, syncing every five
  minutes. The accounts file's encryption opens what the Electron launcher
  sealed and the other way round (checked with Node), and the merges and
  instance packs give the same results as cloud-items.js and cloud-pack.js.
  Not checked against Drive itself, which needs a Google account.
- Block, item and entity models for the icon picker: the instance's packs,
  mods and dev projects stacked over the client jar (from an instance, the
  kept copy, or read over HTTP a file at a time), the catalogue, blocks
  through their states (turned to face the viewer, two-block blocks,
  multipart), item definitions with every variant, armour-trim textures
  built from their palettes, block faces to tile behind the launcher, a
  version's own icon and title-screen panorama, and entity models, which
  are run out of the game's own bytecode by a small interpreter (Mojang's
  mappings before 26.1) plus GeckoLib and Java models from mods. Checked
  against the JavaScript on 26.4.1, 1.21.4, 1.20.1 and 1.12.2: the same
  answers for 44 requests and every one of 271 (26.4.1) and 172 (1.21.1)
  entity layers. One difference on purpose: the ghast. The JavaScript's
  class reader fails on any method with a `long` constant, so the ghast
  never appeared there; here it does, with its tentacle lengths from the
  game's own seeded random.

- The launcher's own icon, themed: built from its three layers (backing,
  gem, cog) recoloured in Oklab against the colours they were drawn for,
  with the background's colour, gradient, block or framed picture as the
  backing, the mark on or off, and rounded corners; put on the windows at
  once and on the app's shortcuts (Windows .lnk through PowerShell, Linux
  .desktop entries) once a colour has settled. Checked against the
  JavaScript's sharp output for six themes: the same picture to within a
  few antialiased edge pixels.

- The resource packs the launcher makes: the totem wearing the account's
  skin (or a pinned one), the game's GUI in the theme's palette out of the
  version's own jar (with the GUI Tint masks), and Vanilla Tweaks packs
  through their API; the ones that follow the account or the theme are
  made again before a launch. The totems (six skins, one of them 64x32),
  all 544 recoloured GUI textures for two palettes and the previews are
  pixel for pixel the JavaScript's; Vanilla Tweaks checked live. A
  snapshot now gets the Vanilla Tweaks line of the release it leads to:
  the Electron launcher tried the newest line first.

- Plugin scripts (updaters) on the desktop: each runs in a hidden webview
  of its own, served from an rlplugin: scheme with a content security
  policy that lets it reach nothing but that scheme. Which plugin is
  asking is the webview's label, so a plugin can only fetch from the hosts
  its own plugin.json lists, and the app's commands refuse plugin
  webviews. Decisions are checked and carried out as before, on the same
  schedules. Checked in the running app with a plugin that tried to get
  out (a direct fetch, the app's own commands, another host: all refused)
  and an updater that moved an instance to the newest release at startup.
  On the phone a plugin's script runs in a Web Worker instead, with fetch
  and the rest taken away; it asks the backend, which only reaches the
  hosts that plugin lists.

- The fourteen channels no page calls any more (crates/redstone-core/src/ipc/older.rs
  and the skins area): the one-format pack imports and CurseForge share codes, the
  old server.properties editor, `download-file`, `get-instance-tab-file-info`,
  `get-player`, `set-player-skin`, `mc:applySkin` and the first skin and cape list.
  Two differences: `open-modrinth-browser` opens modrinth.com in the browser, since
  the app's window does not load other sites, and `skin:add` hashes the file itself
  (the JavaScript fetched the path as a URL, which always failed and stored null).

All 429 channels are ported. A channel count does not cover what the Electron
launcher did without being asked -- around a game and on its own timers -- so
those were gone through separately (crates/redstone-core/src/ipc/gamelife.rs,
`startup` and `before_exit` in ipc/mod.rs, and the app's run loop in
src-tauri/src/lib.rs). The one thing not ported is the window-edge accent
colour on Windows.
