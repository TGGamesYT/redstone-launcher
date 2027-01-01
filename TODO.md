# Launcher TODO

Everything asked for across the rounds of feedback so far, in one place. The
headings are kept even once done, so anything that turns out not to work can be
reopened against the right description.

`[x]` = shipped. `[~]` = shipped once but reported broken again. `[ ]` = not
started.

---

## 0. Round 165 (tauri branch)

Asked: give the Rust edition the Electron edition's app ID (`com.redstone-launcher.app`), so both share one taskbar identity.

### Same Windows app ID as Electron — done
`src-tauri/tauri.windows.conf.json` sets `identifier` to `com.redstone-launcher.app` for Windows builds only. It's the ID the Electron installer stamps on its shortcuts (measured with taskbar-id-test.yml). The Tauri installer stamps its shortcuts with the identifier, so pins of either edition now carry the same ID.
- Android and Mac keep `com.redstonelauncher.app`: an Android package name can't contain a hyphen, and the Android code lives under that package.
- On Windows the WebView's own storage (under %LOCALAPPDATA%\<identifier>) starts empty once. The launcher's data folder doesn't depend on it.
- The switch script still re-points old pins: the old edition's exe is deleted either way.

## 0. Round 164 (tauri branch)

Reported: in the Tauri edition an icon change opens a PowerShell window; after switching, a pinned Electron icon isn't used, a new taskbar button appears.

### Icon change opens a PowerShell window — done (tauri)
What was actually wrong: after rewriting the shortcuts, the Rust edition refreshed the shell's icon cache by running `ie4uinit` and a second PowerShell without the no-window flag the first one has. That second PowerShell is the console window. Both are hidden now.

### Pinned Electron icon not reused after a switch — done
What was actually wrong: the pin is a shortcut in the taskbar's pin folder that points at the old exe with Electron's app ID (`com.redstone-launcher.app`). After the switch it pointed at a deleted program, so the Rust edition (`com.redstonelauncher.app`) got a button of its own. The switch script now notes pins of the old exe before uninstalling, then points them at the new exe with the new edition's shortcut app ID.
Checked on a Windows runner (switch-test.yml, build=1): the pin ended up with the Rust exe, the Rust app ID and the themed icon. Not checked: the taskbar itself merging them, since a runner can't pin for real.

## 0. Round 163 (tauri branch)

Reported: clicking Switch in the Electron edition doesn't start the installer, silently or at all.

### Switch button does nothing — done
What was actually wrong: the switch script was started as a PowerShell child of the launcher, and Windows killed it as the launcher quit, before its first line.
Found on a Windows runner (`switch-test.yml` on main) with the installed 1.23.6:
- Run by hand, the script installed B2.0.2 silently, uninstalled 1.23.6 and started the Rust edition.
- Started from inside the launcher, five ways were tried and only `cmd /c start` survived.
Both editions now start it that way.

## 0. Round 162 (tauri branch)

Asked: no Microsoft Store beta at all (a package flight only takes testers by email).

### Store beta removed — done
- The flight upload job and the Rust edition's manual MSIX workflow are gone.
- The flight setup docs are gone.
- `betas.json` has no `flightId`, and the Store text now says to install from GitHub to try a beta.
- The stable Store submission is unchanged.

## 0. Round 161 (tauri branch)

Reported: after changing the cape, the home page's player render still shows the old one (maybe the skin too).

### Home page render keeps the old cape — done
What was actually wrong: the home page's player render reads the heads' remembered profile (skin, cape), kept for hours. A skin change updated it; applying or removing a cape didn't, so the old cape stayed. In Electron, a skin upload also wiped the remembered cape; in Rust, the refresh always kept the old cape. Now every cape change re-reads the account's profile (skin and active cape) and every page is told to redraw heads; an upload keeps the cape it doesn't know about.

## 0. Round 160 (tauri branch)

Reported: switching to the Rust edition left the Electron one installed, the installer asked questions, and the Rust edition's icon stayed the default. The same applies switching back.

### Switching editions: silent install, old edition uninstalled, icon — done (untested on Windows)
What was actually wrong:
- The switch ran the other edition's installer as an ordinary update: its wizard and its launch prompt, with the old edition left installed.
- A fresh install's shortcuts point at the program's built-in icon. The start-up repair only touched shortcuts whose icon file was gone, so the new edition kept the default icon until the theme next changed.
Now:
- On Windows, a switch (either way) runs `switch-edition.ps1` once the launcher quits: the installer with `/S`, then the old edition's own quiet uninstaller from its uninstall entry, the installer once more to put back the shortcuts the old uninstaller removed (both editions name them Redstone Launcher), then starts the new edition. Log: `%TEMP%\redstone-launcher-install.log`.
- At start, a shortcut that starts this program and doesn't show one of our icons yet gets the current one.
Not done: Linux and Mac switches still run the installer as before.

## 0. Round 159 (tauri branch)

Reported: Ctrl+Shift+I still opens DevTools.

### DevTools shortcut, second try — done (untested on Windows)
What was actually wrong: not confirmed; Windows can't be run here. Flipping WebView2's switch at runtime wasn't enough on its own. Now:
- the webview is created with DevTools off unless allowed (Tauri's `devtools(bool)`, what WebView2 reads when it is created);
- the runtime switch stays;
- on Windows, WebView2's AcceleratorKeyPressed swallows F12 and Ctrl+Shift+I/J/C while DevTools aren't allowed, before the browser sees them.

The Rust `dev_on` now also follows `devMode` for a section that was never set, as the pages do.

## 0. Round 158 (tauri branch)

Asked: on the tauri branch, Ctrl+Shift+I still opens DevTools with launcher dev mode off, or with its DevTools option off.

### DevTools shortcut ignores the setting — done
What was actually wrong: the app is built with Tauri's `devtools` feature, so the webview itself answers Ctrl+Shift+I, F12 and Inspect. The setting only gated our own `devtools:toggle` command. Now the webview's own DevTools switch follows `launcherDev` + `launcherDevtools`: it's set when the window opens and again on every settings save (WebView2 `SetAreDevToolsEnabled`, WebKitGTK `enable-developer-extras`, WKWebView `developerExtrasEnabled`), and open DevTools close when it turns off. Linux builds. The Windows and macOS code was checked against the same library versions in a test crate. The shortcut itself isn't tested (no way to press keys here).

## 0. Round 157 (tauri branch)

Asked: make `npm start` and `npm run app` work on the tauri branch too.

### npm start / npm run app on tauri — done
What was actually wrong: the tauri branch's package.json had only `dev`, not `start` or `app`. All three now run scripts/dev-run.mjs (tauri dev in this terminal, with the edition switch), and betas.json's dev command for the Rust channel is `npm start`, the same as stable's.

## 0. Round 156 (tauri branch)

Asked: in the tour, the Friends and Accounts steps cover their pills and don't point at them. The accounts step sits in the middle of the tour and should be at the start. The Friends step isn't needed. The 26.1 instance icon should be the item, not the block. Lunar Client import says unknown version and vanilla; don't hardcode a fallback. Lunar just uses .minecraft, so there's no need for it.

### Tour: title-bar steps — done
What was actually wrong: the card was always placed to the right of its target and then clamped onto the screen, so for a pill at the top right it landed on the pill. The "round button inside a sidebar row" lookup also ran on the pills and picked the avatar inside. Now a target with no room beside it gets the card underneath, with the arrow pointing up. The button lookup runs only for sidebar rows. Accounts is step 1, and the Friends step is gone.

### 26.1 icon — done
versions.json: `26.1` is `item/golden_dandelion`.

### Lunar Client — done
What was actually wrong: Lunar has no instances of its own. It plays out of .minecraft, so the "Lunar Client" entry was a copy of .minecraft with its version and loader guessed, which came out unknown and vanilla. The instance import is removed from both editions, and .minecraft stays importable through the Minecraft Launcher entry. Lunar's accounts file is still read, since that is real and separate.

## 0. Round 155 (tauri branch)

Asked: when run from source (either edition), switching channel in the app should switch the checkout to the right branch (only with no uncommitted changes), run npm install and start the app again. Also: why no automatic Microsoft Store upload for betas, as releases have?

### Switching a checkout's edition — done
- In a dev run, Settings → Update channel offers "Switch to <branch>" instead of a download. The sidebar never offers a download switch in a dev run.
- The app first checks that `git status` shows no uncommitted changes to tracked files, fetches the branch, and leaves `.git/redstone-switch.json`. Then it quits.
- `npm start` (main, scripts/dev-run.cjs) and `npm run dev` (tauri, the new scripts/dev-run.mjs) then check out the branch, fast-forward it, run `npm install` and start that edition's dev command, all in the same terminal (scripts/dev-switch.mjs).
- Started any other way, a helper does the same once the app has gone: in a console window of its own on Windows, or logging to `.git/redstone-switch.log` elsewhere.
- If the checkout fails, the edition that was running starts again.
- betas.json gained `stable` (branch and dev command) and a `dev` command per channel.
- A Tauri dev build now knows its channel from the checkout's branch (build.rs).

### Store flight upload — done
What was actually wrong: nothing technical. The Tauri edition was left out because the earlier request said not to auto-release it to the Store. Now each beta release also submits to the channel's package flight (tauri-build.yml `store-flight`, `msstore publish --flightId`) once `betas.json` has `store.flightId`. Only the flight's testers get it. The flight itself is made once in Partner Center.

## 0. Round 154 (tauri branch)

Asked: a beta system. betas.json defines each beta's tag prefix (the Rust/Tauri beta is "B"). The Electron edition gets a setting to see betas and switch to one; the Tauri edition knows it is that beta and can switch back to the main release. The tauri branch builds and releases every version bump like Electron does, as <prefix><version>, not marked latest, with the same file names plus the APK. Then: the Tauri edition never goes to the Microsoft Store automatically; explain how to make a Store beta, and make the Store part of the beta system.

### Update channels (both editions) — done
- `betas.json` (repo root, also read live from main) lists the channels: id, prefix, branch, name, description, and optional `store` text.
- **Settings → General → Update channel:** Stable, or a channel.
  - Within its own channel an edition updates as before.
  - Choosing another channel offers that channel's newest release as a switch ("Switch to B2.0.0"), by tag prefix; it is never staged quietly.
  - A pending update from another channel is dropped.
- Beta releases are hidden from the home page news unless that channel is chosen.
- The Tauri build learns its channel from the workflow (`REDSTONE_CHANNEL` / `REDSTONE_CHANNEL_PREFIX`); a build without them counts as Stable.
- The Rust edition's version now comes from package.json (crates/redstone-core/build.rs; tauri.conf.json points at it too).

### Tauri release (tauri-build.yml) — done
- The check job takes the prefix of this branch's entry in betas.json.
- When `B<version>` isn't released yet, it builds and releases it as a prerelease with `make_latest: false`. Files: Redstone-Launcher.exe / .AppImage / .deb / .dmg (one universal Mac build) / .apk.
- A branch that betas.json doesn't list is built but never released.

### Keeping stable workflows off beta tags — done
What was actually wrong: build.yml, snap-release.yml and auto-blog.yml also run on `release: published`, and flatpak-release.yml's tag filter `*.*.*` matches `B2.0.0`. Publishing a beta by hand would have built Electron, uploaded its files onto the beta release and submitted it to the Store. Each of them now skips tags that don't start with a digit or `v`.

### Microsoft Store — done
- No automatic Store submission for the Tauri edition. The tauri branch's msix.yml builds the Tauri MSIX by hand and has no submit option.
- build-msix.mjs gained `--from` and `--exe`.
- The Rust edition now detects a Store copy: it keeps its data in the package's LocalState folder, as Electron's Store copy does, and never updates itself.
- In a Store copy, the Update channel setting only explains how to get each channel (betas.json `store.how` / `store.leave`).
- The steps to set up a package flight are in docs/microsoft-store.md, "The Rust beta in the Store".

## 0. Round 153 (tauri branch)

### A Vanilla Tweaks pack added as an ordinary pack is the instance's VT pack

Asked: is an existing VT pack detected and editable? It was not: the tool only
knew the zip it built itself (redstone-vanillatweaks.zip, remembered in
generated-packs.json). Every zip vanillatweaks.net builds carries a
"Selected Packs.txt" (the version, then one pack name per line), so one in the
instance's folder is now taken as its Vanilla Tweaks pack. Each name is mapped
back to its top category through VT's own category list. The pack opens in the
editor with those picks, and is rebuilt in place under its own file name, so
it keeps its position in the game's pack order.

### Pack tools: an on/off switch each, building by themselves, and an edit button

The Generate and Remove buttons are gone; each tool has a switch.
- On builds the pack, and any change to a tool's settings rebuilds it.
- Off switches the pack off in the game and stops rebuilding it. The file and
  settings stay.
- Before a launch, Vanilla Tweaks is rebuilt when the instance moves to
  another Minecraft line, and the GUI colour pack when the version changes
  (it is made from that version's textures).
- Every pack a tool made, or took over, gets an edit button in the list that
  opens its tool. Remod's edit button is not shown on those, since the tool
  would build over its changes.

## 0. Round 152 (tauri branch)

### Developer mode split into Launcher and Minecraft, each with its own options

One switch (devMode) did everything. Now two sections: **Launcher** (DevTools,
Custom CSS, Run the tour again) and **Minecraft** (Mod projects and dev mods,
Remod, Dev logging). An option's switch shows, and counts, only while its
section is on. An unset section follows the old devMode, so nobody loses what
they had. The phone forces both sections off. Tauri got DevTools (F12 or
Ctrl+Shift+I, the `devtools` feature); Electron's F12 now reads the Launcher
section.

### Dev logging: why the game crashed, including the rare 0xC0000005 on big packs

The common "crash code starting with 3" is 3221225477 = 0xC0000005
(STATUS_ACCESS_VIOLATION): native code crashed, which leaves no Minecraft
report. With Dev logging on, the launch adds:
- `-XX:ErrorFile` into crash-reports/, where the crash window looks;
- a small Java agent (tools/devlog-agent, bundled as devlog-agent.jar) that
  writes logs/redstone-dev/<launch>/timeline.log (what the main thread is
  running, memory, GC stalls, low memory, uncaught errors) and, every second,
  last-moments.txt (every thread's stack).

The crash window states only what those files, Java's hs_err and Windows' own
error record say: the module named as where it crashed, a logged
OutOfMemoryError, and what the main thread was running. An exit code gets
only its documented name (STATUS_ACCESS_VIOLATION, SIGKILL). It never guesses
a cause from a number: the first version did ("almost always a graphics
driver", "usually the OOM killer"), and those sentences are gone.
crashdiag.rs and crashdiag.js hold the same logic.

### The crash window moved to the shell

It was drawn by the instances page: in Electron it never showed (the crash
event reached only the shell), and in Tauri it showed only while that page was
open. It is now crash-window.js in the shell, on every page, with Last moments
and Full log views. Linux and macOS exits by signal now read as 128 + signal,
so a killed game is reported; the Stop button (SIGTERM) still is not.

### Run the tour again from the first setup screen, and the fade into the launcher

"Run the tour again" moved into Launcher developer mode, next to a switch that
starts from the welcome (EULA and account) instead, then the tour. Finishing
the welcome cut straight to the launcher: the shell now fades in from the
welcome's colour.

## 0. Round 151 (tauri branch)

- [x] **Stopping the game left the mod toggles locked.** The instance page asks once, when it draws a tab, whether
  the game is running, and nothing told it when that changed: Electron sent "running instances changed" only to the
  shell, not the page in it, and the page had no listener in either edition. Now every start and stop is announced to
  every page (Electron: from where the running list is saved, so no path is missed), and the mods / packs / shaders,
  worlds and servers tabs redraw when their instance's game starts or stops, so the toggles, delete and play unlock
  (and lock again on the next launch). Checked: toggle and delete locked while running, unlocked on stop, locked
  again on start; the same for the worlds' play button.

## 0. Round 150 (tauri branch)

- [x] **Show-in-folder button on what an instance holds.** Mods, resource packs, shader packs, worlds and screenshots
  in the instance details, and a server's mods/plugins and resource packs, have a folder button that opens the file
  manager on the folder with that item selected (new `content:reveal` channel: Electron `shell.showItemInFolder`,
  Tauri the opener plugin's `reveal_item_in_dir`, schematics now use it too). The path is checked to stay inside the
  instance or server folder and to exist. Checked: the buttons are on each card; a world resolves, `../` and a
  missing file are refused.
- [x] **Each item says its file (or folder) name.** A quiet line under the details, with a file or folder icon, cut
  with an ellipsis when long. The screenshots tab is now a grid of tiles (picture, file name, folder button on hover)
  instead of one stretched row per picture.
- [x] **Proper layout CSS instead of 38px/70px everywhere.** The bar sizes are defined once (`--bar-top`,
  `--bar-left`, `--bar-bottom` in server.css, `--content-inset` for "the content area") and inside the shell's frame
  they are zero, because the frame itself is the content area: it is sized and placed from those variables and has
  the rounded corner. Every overlay, dialog and modal (about 40 places across 15 files) uses the variables instead of
  its own copy of the numbers, so a bar size changes in one place. On the phone the frame now stops at the bottom bar
  from the same rule rather than a separate override. Side effect: page titles are no longer jammed against the top
  edge (their margin used to collapse into the body's 38px). Checked: every shell page and a dialog photographed
  before/after, desktop and phone; the frame is 48px down and stops at the bottom bar on the phone.

## 0. Round 149 (tauri branch)

- [x] **The settings page's background was its own colour, not the page's.** Its panel was painted with the second
  theme colour at 70% (brighter than anything else in the launcher) and an inner shadow, covering the theme's
  background that every other page shows. It is see-through now, with only its outline. Checked against the
  instances page: the same background shows through both.
- [x] **Dark smudges around the settings tabs, gone on hover.** The launcher's blanket button style gives every button
  a drop shadow; a tab has no background of its own, so it showed as darkening around each one, and only the hover
  rule turned it off. Tabs in a strip have no shadow at rest now (server.css, so every strip, not only settings).
  Checked: box-shadow none on the settings tabs and on the instance page's tabs.

- [x] **Clicking a left-bar button while hovering it: the loading screen hid its name.** The hover label reaches past
  the bar's edge into the content area, and the loading screen (the shell's at 9000, a page's own at 10000) is drawn
  above the bar (8000) there. While the pointer is on the bar it now sits above both, so the label of what was just
  clicked stays; the bar itself was never covered, so nothing else changes. Every button on the bar, not only the
  instances. Checked: with the loading screen up, the hovered instance's label shows over it.

## 0. Round 148 (tauri branch)

- [x] **Paint editor: changing the size showed nothing; a white scroll bar under the fill tool's options.** The brush
  only showed under the pointer, and while the size slider is being dragged the pointer is on the slider. Now any
  change of size (the slider, [ and ], the pixel cells, the hardness) shows the brush in the middle of the view at the
  new size, with its size under it, for a moment -- as Paint does. The options bar had the browser's own scroll bar
  for the tools with more options than fit (the fill tool's); it scrolls without one now (the wheel works on it), and
  the edge with more beyond it fades out. Checked: dragging the size slider showed a 4 px round brush and "4px" in
  the middle; the fill tool's bar has no scroll bar and its right edge fades.

## 0. Round 147 (tauri branch)

- [x] **The argument builder's top went under the title bar.** Its overlay covered the whole window and centred the
  card in it, but the launcher's bars are drawn over the page, so a tall card's top was under the title bar -- the
  same thing the paint editor had. It now covers only the space between the bars (--bar-top / --bar-left /
  --bar-bottom, as the other dialogs do). The instance chooser and the "needs an account" prompt were made the same
  way and are fixed with it. Checked: the overlay starts at 38 px down and 70 px across, below the title bar.

## 0. Round 146 (tauri branch)

- [~] **"It seems to reload the page mid-load" (second launch video).** Looked at frame by frame (20 per second around
  each change, and the change between every pair of frames measured): the window opens, is near-black for 0.45 s,
  the loading screen comes up and runs without restarting for about 3 s, and the page fades in whole. No second load
  of the page shows in it. What does look like two loads: the near-black window (the colour picked last round, the
  first theme colour darkened to 22%) and then the themed loading screen in a clearly different colour. The window
  now opens in the pages' own dark background, --very-dark (the second colour at the theme's brightness, 30% with
  black), so it should run straight into the loading screen. Also: a hold asked for while a page is still loading no
  longer puts the page's own loading screen up under the shell's (it only counts, and passes on its text).
  Then found, going through every frame of the loading animation (60 a second): at 3.38 s it jumps back to its first
  position -- a fresh copy of the shell, so the window really was reloaded. `tauri dev` serves dist-ui itself and
  reloads the window when files in it change, and scripts/tauri-ui.mjs deleted and recopied the whole folder on
  every start; the change notices arrived after the window had opened. (The first video shows it too: the sidebar
  drawn again as empty circles at 2.2 s.) The script now writes only files that differ, so a start with nothing
  changed writes nothing. Only `tauri dev` could do this; a built launcher has no such server.

## 0. Round 145 (tauri branch)

- [x] **The launch video: white window, bars over nothing, the loading screen, then an empty page for over a second.**
  Frame by frame (0.1 s apart): the window was white for half a second, then the bars were drawn over an empty window,
  then the loading screen came up, and when it went the page under it was still empty for about 1.3 s before the whole
  home page appeared at once; the title-bar pills said "Sign in" and "No friends online" until the account arrived.
  What was wrong: the page tells the shell it is ready 400 ms after it loads unless something holds it, and the home
  page's own hold was asked for before sidebar.js (which owns the holds) had loaded, so it was never counted -- on a
  busy start the page said "ready" before it had drawn anything. Now:
  - a hold asked for before sidebar.js loads is kept and taken over when it does, so the home page holds the loading
    screen from its first line until its segments are drawn;
  - the shell's loading screen is on in the markup, so the bars never show over an empty window;
  - the window opens in the theme's colour (darkened), not white;
  - the account pill, its face and the friends count show what they said last time until the answers arrive (names
    and ids only are kept, nothing that signs in), and the running pill starts as "No running instances".
  Checked with every backend call slowed to 0.9 s: before, "ready" at 0.54 s with the page empty until 1.1 s; after,
  "ready" at 3.6 s with everything drawn, and nothing changing after it shows. Not checked in the real window: the
  white-flash fix (the window colour) needs the app itself.

## 0. Round 144 (tauri branch)

- [x] **Things on the home page still arrived after the launcher had opened.** Measured with the backend and the network
  slowed to a real machine's pace. The loading screen went at about 0.6 s and after it came: the instance icons (drawn
  as the redstone ore and swapped for the real ones), the skin, the Mojang news list and, a second or two later, its
  pictures. Now:
  - the loading screen stays until every home segment has drawn and its pictures are in (at most 2.5 s, so a slow
    connection only means late pictures, as before);
  - the icon each instance was given last time is remembered across starts and drawn at once, and checked behind it;
  - the news (and the other feeds) and their pictures are kept on disk: a start shows the last copy straight away and
    fetches a new one behind it;
  - "Continue playing" asks for its list instead of only waiting for an event: on Tauri the answer could go past
    before the page was listening, and it said "No instances yet" with three instances in the sidebar (seen on a
    second start in the same window).
  Checked: first start, the shell shows the page once icons, news pictures and skin are all in; second start, no icon
  changes at all after it shows, and the list is right.

## 0. Round 143 (tauri branch)

- [x] **No preview of the brush under the pointer, as Paint has.** There was only a thin outline, easy to miss. Now the
  pixels a click would colour are shown filled in the colour it would put down -- the round pencil's real shape on
  its cells, the soft brush as a circle, the eraser shown clear -- mirrored with the painting, and the system pointer
  is hidden over the picture once the brush is big enough to point with. Checked by hovering: a round 5 shows its
  cross-shaped 5x5 in red, and its mirror on the other side.

## 0. Round 142 (tauri branch)

- [x] **After the new paint editor, Edit on an icon did nothing.** Not the editor: an icon saved before (and shown from
  its file) is another origin to these pages, so the frame drew it onto a canvas that could no longer be read back,
  and Edit -- like Use this -- quietly gave up. The editor's first test pictures were built-in ones, which is why
  it opened then. Pictures of the launcher's own that the page cannot read are now fetched as data through the
  backend before they are framed (file addresses with a cache-buster on the end included), and Edit or Use this
  says what went wrong instead of doing nothing. Checked with a saved icon served from another origin: before, Edit
  did nothing; after, the editor opened on it.
  The message then showed the real case: "Tainted canvases may not be exported" on a picture from the INTERNET (the
  wiki's banners and panoramas, a mod's icon or gallery), which the page may show but not read. Those are now
  downloaded by the backend and handed over as data too (the launcher's own files are checked first, because on
  Windows their addresses start with http as well). Checked with a picture from another server that sends no
  permission to read it: the editor opens on it.

## 0. Round 141 (tauri branch)

- [x] **A skin card let go of over another card snapped back as if never turned.** Dragging a skin card on the skins
  page and letting go over another one: the card hovered last needs a viewer, and when all four were busy it took the
  one with the "least turn left" -- measured on the model's own rotation only. A drag turns the camera, not the model
  (and leaving a card moves the model's turn onto the camera too), so every viewer scored nothing and the first in
  the list lost, which was often the card just dragged: it dropped straight back to its still picture. The measure now
  counts the camera's way from the front and its speed, so the viewer taken is the one nearest home. Checked with the
  pool full: before, the dragged card lost its viewer the moment the button was let go; after, another card's was taken
  and the dragged one eased home.
- [x] **The Screenshots tab showed broken pictures.** The page put the file's path straight into the picture, which a
  browser page in this edition cannot load (the Electron one can). The screenshot list now carries a URL for each file,
  the same as the instance summary's banner. Checked: the tab's picture loads at its full 1280 px.
- [x] **The paint editor, again: it was not up to the skin editor and it went off the top.** Rewritten. What was wrong:
  pencil and eraser only drew squares; the colour picker stayed the colour picker; there were no layers, no
  selection, no texture or soft brush; and the window was centred on the whole window, under the launcher's own title
  bar, instead of on the space between the bars as the other dialogs are. Now:
  - Tools: pencil (round or square, on 1/2/4/8/16-pixel cells), soft brush (size, hardness, pen pressure), spray,
    texture (the skin editor's noisy brush), shade (lighten; Shift darkens), eraser (hard or soft), fill (tolerance,
    connected or everywhere, this layer or all; with colour, texture or clear), gradient (straight or round, to the
    second colour or to clear), line / rectangle / ellipse (outline, filled, or both in the two colours; crisp or
    smooth; Shift for square, circle and 45°; Ctrl from the centre), text (font, size, bold, crisp), select (rectangle,
    ellipse, freehand, magic wand; Shift adds, Alt takes away) and move.
  - The colour picker goes back to the tool it was picked for; Alt picks from any tool and stays on it. Right button
    paints with the second colour; X swaps them.
  - Selection: painting stays inside it; drag it to move it, scale it by its corners and sides (Shift keeps its shape),
    nudge with the arrows, flip, turn, copy, cut, paste (pictures copied or dropped from outside too), delete, fill.
  - Layers: add, duplicate, hide, rename, opacity, reorder, merge down; undo covers them.
  - Picture: flip, turn, colours (hue, saturation, brightness, contrast, tint, invert, previewed live), outline (width,
    round or square, outside or inside), add an image.
  - Colours: two colours, typed hex, opacity, palette, used last (remembered), and the colours in the picture.
  - Mirror left/right and up/down for every painting tool; pixel grid; zoom and pan by wheel, Space, middle button,
    buttons or two fingers; the picture keeps fitting the window until it is zoomed by hand; the tool bar stays one
    line so the picture never moves under the pointer when the tool changes; closing with changes asks first.
  Checked in the page: every tool above by its pixels (round pencil corners empty, picker back on the brush, fill,
  select and move, copy and paste, layers and hiding, both-colour ellipse, mirror, gradient ends, text, invert,
  a 2 px outline, 8 px cells), the window between the bars at 1280x800, 1000x640, 820x560 and on a phone, and the whole
  crop > Edit > Use this flow giving back the edited icon.

## 0. Round 140 (tauri branch)

- [x] **The argument picker on each instance's (and server's) own Java arguments.** The picker moved out of the Settings
  page into its own script (arg-picker.js), so any argument box can have one: an instance's settings (Java tab), a
  server's, and the older forms of both, as well as Settings > Game. It opens over the dialog it is in and writes into
  that box. Checked: in an instance's settings, adding -Xss2M put it in the instance's arguments.
- [x] **Draw on an icon: a paint editor at the end of making one.** "Frame the icon", the last step, has an Edit button
  that opens the framed icon in a paint editor: pencil (hard pixels, on a grid of 1, 2, 4, 8 or 16-pixel cells for pixel
  art), brush, eraser, fill (with how close a colour has to be), colour picker (or Alt-click), line, rectangle and
  ellipse (outlined or filled; Shift for squares, circles and 45° lines); colour, opacity, the dye palette and the
  colours used last; undo and redo; flip and clear; zoom with the wheel, move with Space or the middle button, a pixel
  grid when zoomed in; keys for each tool. What it gives back is the icon. Checked through the real flow: a stroke
  drawn in the editor is in the icon that comes out.
- [x] **Discord said "Idle" with a game running.** A game started by another launcher (the Electron one, or another copy
  of this one) while this one was open was never picked up: the record of running games was read once, at start,
  and this launcher then wrote its own list over it, erasing the other's game. It is read every few seconds now, so
  such a game counts (on Discord, in the running list and for play time). While a game is being got ready Discord
  says "Starting Minecraft" instead of the page's status. Checked with a stand-in Discord: a game written down by
  "another launcher" showed as playing three seconds later and went back to Idle when it ended.
- [x] **Build warnings, and the icon log on every start.** The unused import gamelife.rs warned about is gone. The
  shortcut icons were looked at (a PowerShell run over every shortcut) and logged after every icon change even when
  none of them start this copy of the launcher (a development build); that is remembered now, PowerShell is not run
  again for the same shortcuts, and the log only says something when a shortcut was changed or something failed.

## 0. Round 139 (tauri branch)

- [x] **Clicking through themes was slow and got laggy and messy.** Measured: 2.4 to 3.7 seconds per click, of which
  2.6 s was drawing the launcher's icon for the theme, which a click waited for (the rest, ~15 ms). The theme is now
  saved in one write (it was a read and rewrite of the whole settings file per field) and shown everywhere at once;
  its icon is drawn just after, and only for the last of several themes clicked through (a newer click drops an
  older drawing). Measured again: 8 to 41 ms per click, and after six in a row the icon was drawn once, for the last.
- [x] **The launcher's icon stayed the default one.** The icon drawn from the theme was written to app-icon.png and put
  on the window only when the theme changed; every start opened with the built-in icon. The window now gets it as it
  opens, and it is drawn at start when it never has been.
- [x] **The Discord status did not change in time.** Discord takes five status updates in twenty seconds and turns the
  rest away; those were counted as sent, so a status changed a few times in a row stayed on the wrong one until it
  changed again, and the ones waiting went one by one. Now only the newest is sent, at the pace Discord allows, and
  one turned away is sent again a few seconds later. Tested with a stand-in Discord that turns the first one away:
  only the newest arrived.
- [x] **"Setting up NeoForge" froze the launcher.** Measured on Linux through a whole NeoForge set-up, the launcher
  stayed answering (198 ms at worst) and drawing (72 ms between frames at worst), so the freeze is the machine being
  too busy rather than the launcher waiting: the installer's processors run on every core. The installer now runs
  below normal priority (and, on Windows, without a console window of its own), and the launcher's own heavy parts
  of a launch (checking thousands of files against their hashes, unpacking natives) moved off the threads that answer
  the pages. Not checked on Windows.

## 0. Round 138 (tauri branch)

- [x] **When each argument was added and removed, from the wiki too.** Read from the page's History table: the first
  "Added" and the last "Removed" for each argument, under its release and snapshot (1.20 (23w14a), 1.8.1-pre1,
  26.2 snapshot 1), including the 1.6.1 applet parameters that became arguments (--server, --port and the rest); any
  other change to an argument (--quickPlaySingleplayer without a world, 1.21.6) is shown under it. The launcher's
  copy only fills in where the page says nothing (--jfrProfile, --tweakClass).
- [x] **The argument pickers read the wiki itself.** They had a copy of the wiki's list written into the launcher.
  Now the backend fetches the page through the wiki's API (kept a day, the last copy used when the wiki cannot be
  reached), and the pickers show its tables as they are: every argument, the wiki's own description, and the
  versions of the removed ones, credited with the page's revision. The launcher's copy fills in what the tables do
  not say (the choices a value has, when a current argument was added, which ones the launcher sets itself) and is
  the whole list when the wiki cannot be read at all, which the picker says. Checked against the live page (44 game
  and 11 Java arguments) and with the wiki made unreachable.
- [x] **A picker for game arguments, with what each one does.** "Add an argument…" under Settings > Game's game
  arguments lists every argument the game accepts, searchable, each with what it does and which versions have it;
  a pick goes into the box with its value (a number, text, or one of the choices) and can be changed or removed
  there. The list is the game's own, read from its start-up code in 1.8.9, 1.12.2, 1.16.5, 1.19.4, 1.20.1, 1.20.4,
  1.21.4 and 26.4.1 (40 arguments; --server/--port went after 1.19, --graphicsBackend opengl/vulkan came in 26.x);
  the ones the launcher sets itself (account, folders, version) are shown but cannot be added. Every version ignores
  an argument it does not know (checked in the code: it says "Completely ignored arguments").
  Then taken from the Minecraft Wiki's "Java Edition client command line arguments" page instead, which a search had
  missed (it had been called undocumented): its versions (exact snapshots, and when each was removed), its corrections
  (--checkGlErrors and --dataPackDir do nothing, the proxy's port is 8080 unless given, --quickPlaySingleplayer needs
  no world since 1.21.6), the two the sampled versions missed (--renderDebugLabels, --tweakClass), and its Java
  arguments, which get the same picker under the Java arguments box. Descriptions in our words, crediting the page
  (CC BY-NC-SA 3.0) with a link.
- [x] **"Continue playing" left a hole in the middle.** Its cards are a fixed width and were spread apart to fill the
  row, so two that fitted sat at the edges with the gap between them. They now start from the left.
- [x] **Phone: the home page.** Down the screen, each segment as tall as what is in it: the desktop's grid heights left
  screens of empty space around the greeting and the clock. The cards share the row evenly there.
- [x] **Phone: the memory slider was too small.** A thicker track with round handles a thumb can hold, the width of
  the screen; settings sections give up the desktop's wide inner margins on a phone.
- [x] **The Game tab where it is on the phone.** It is second, after General, on the desktop and the phone alike
  (it was last on the desktop in the build before).

## 0. Round 137 (tauri branch)

- [x] **Phone: the bottom bar's tabs were different sizes.** Home to Servers are a link around their circle, Skins and
  Settings a circle around their link (shell.html); the rule that spread the places out stretched the outer element,
  which made those two ovals. Every place is now the same 44px circle, evenly spaced. Also on the phone: the settings
  tabs and undo/redo stay on one row (it wrapped), the memory sliders span the screen (a desktop margin squeezed
  them), and the version line no longer covers the end of a settings section.
- [x] **Phone: laid out like Amethyst's own launcher, with every feature.** The home page has Amethyst's buttons
  (edit the controls, run a .jar, share the game's log, the game folder, the game's settings) above its segments, and
  at the bottom the instance to play (chosen from a sheet, remembered) with an edit button and a big Play button; the
  rest of the launcher stays one tap away in the bottom bar.
- [x] **Amethyst's settings on the phone: the renderer, the controls and the rest.** Settings has a Game tab. On the
  phone it carries Amethyst's own settings, read from Amethyst's settings screens as they are (video, renderer,
  controls, gyroscope, gamepad, miscellaneous, experimental: switches, choices, sliders with the defaults Amethyst
  works out), saved where Amethyst reads them, so a new option in Amethyst turns up without a change here. Above
  them the renderer (Automatic, or any Amethyst can use on this phone; given to the game at launch) and the control
  layout, with buttons to edit the controls (Amethyst's editor) and import a layout.
- [x] **The Game tab on the desktop too, with the window size, and the launch arguments moved there.** How every
  instance is run, in one place: the memory sliders and "verify game files" (moved from Advanced), the game window's
  size and starting fullscreen (new; through the version file's own option where it has one, `--width`/`--height`
  otherwise), the Java to use (Automatic or one picked, checked to run), and Java and game arguments for every
  instance (new; an instance's own come after). The phone shows the memory and the Java arguments there; Amethyst
  has its own window and Java.
- [x] **The default theme for a moment when the launcher starts.** Pages open in the theme from a copy of the
  settings they keep themselves, and the app starts fast enough that a copy missing or not written yet (the
  webview keeps it lazily) showed the default theme until the real settings arrived. Each window now hands its pages
  the settings as they are when it opens, before any of their code runs, and the page's own copy is used only when
  it is newer (the theme changed since). Checked in a browser with the backend never answering: no copy, an old
  copy, a newer copy and no handed-over settings each open in the right colours.

## 0. Round 136 (tauri branch): the phone

"Phone can skip dev stuff and auto update, but it can have shortcuts, widgets like the home page's segments, the
folder picker, and every other feature, in a phone layout that keeps the desktop's structure."

- [x] **The desktop's pages, laid out for a phone.** The phone had pages of its own (`frontend/mobile/`) with a small
  part of the launcher in them. It now shows the desktop's pages, with `phone.css` on top: the sidebar becomes a
  bar along the bottom, the top bar is compact, dialogs fill the screen and lists go to one column. Checked at
  Pixel 7 size: home, instances and each instance tab, the mod browser (its filters fold under a button so the
  results come first), servers and each server tab, skins, settings, welcome, and the new-instance, new-server,
  server-settings and account dialogs. The developer settings and the update controls are hidden, and the backend
  keeps both off.
- [x] **File, folder and save pickers.** Android's own pickers: picked files are copied where the backend can read
  them, a folder is its real path (with access to all files), and a saved file is written to where it was saved
  once the backend is done with it.
- [x] **Shortcuts.** "Create shortcut" on an instance or a server pins one to the home screen, with its icon, opening
  the same `redstonelauncher://` link a desktop shortcut does.
- [x] **Widgets.** Continue playing, News, the player, play time and friends, from the home page's segments, kept
  up to date by the backend in the theme's colours.
- [x] **Plugins.** Plugin scripts (updaters) run in a Web Worker with no network of its own, asking the backend for
  their plugin's hosts only, as the desktop's separate webview does. (A frame could not be used: Android's webview
  gives every frame the app's commands.)
- [x] **shulkr and the admin panel.** shulkr opens in a window of its own inside the app, and what it downloads goes
  to the schematics as on the desktop; the admin panel opens as a page.
- [x] **Servers.** An app built for current Android (this one targets the newest) may not run a program file it has
  downloaded the usual way: Android 10 and later refuse it. (Termux, on Google Play too, gets round it by having
  Android's own loader, `/system/bin/linker64`, run the program.) Amethyst does not run `java` as a program: it
  loads Java into a process of its own. Servers (and Forge or NeoForge installers) now run as Termux runs programs:
  Amethyst's Java (17 and later; every one of its runtimes has a `bin/java`) started through Android's loader, as
  a real program with its console attached as on the desktop, while a notification keeps the launcher alive.
  Checked first: Java's launcher, seeing the loader as itself, finds its folder from `libjli.so` instead (OpenJDK
  17, 21 and 25 do; tried with Linux's own loader, which shows Java the same thing), and with the runtime's
  `lib/server` first in `LD_LIBRARY_PATH` it does not try to start itself again. Java 8's launcher has no such
  fallback, so a Java 8 server (Minecraft 1.16 and older), or a runtime that does not answer `java -version` this
  way, runs on Amethyst's Java loaded into a process of the app's own instead (a notification with a Stop button,
  its log followed, its commands over RCON; up to three at a time). (At first every server went that second way,
  on the wrong idea that a current app could not run a program at all.)
- [x] **"Open folder".** Opens the folder in the phone's Files app, through Amethyst's document provider (part of
  the app), the way Amethyst opens its own folders; showing a file works the same way. (It first opened the page's
  Files tab instead, on the wrong idea that other apps could not be shown the app's folders.)

- [x] **The Android build failed (manifest merge).** The app asked for the storage permissions up to Android 12/10
  while Amethyst, built in, asks for them up to Android 9 only; the two disagreed. The app's limits now win.

Not checked on a phone: none of the Android side (pickers, shortcuts, widgets, Java for servers) could be run here,
only built. The pages were checked in a desktop browser made to act as a phone, and the backend's server path with a
stand-in for Java.

## 0. Round 135 (tauri branch)

- [x] **Nothing works: the instance lists, opening an instance, the skins page stuck loading, `[TAURI] Couldn't find
  callback id` spam.** WebView2 (Windows) runs Tauri's scripts in every frame, so each page in the shell's frame had
  its own copy of Tauri's bridge, while Tauri delivers events to the top window only: the top window did not know the
  frame's listener (the warning), and the frame never heard an event, so every page waiting for one waited for ever.
  Linux's webview keeps those scripts out of frames, which is why it worked there. A frame now always uses the top
  window's bridge, and drops its listener when it goes. Reproduced and checked in Chromium with Tauri's frame
  behaviour copied from WebView2: home, instances, an instance's tabs, skins, settings, mod browser, servers.
- [x] **Settings asks "wants to use the fonts on your computer".** The page called `queryLocalFonts()`, which Electron
  answered silently. The backend now reads the installed font families from the font files.
- [x] **A game started from the Electron launcher is not seen by the Tauri one.** The Rust launcher did not keep the
  running games at all. It now keeps them under the same name the Electron one did, picks up the ones still running
  when it starts (from either launcher), follows them until they end and counts their play time. Games are also
  started in a process group of their own, so closing the launcher leaves them running.
- [x] **"Didn't you say it's all ported?" Everything the launcher did by itself, not only what the pages ask for.**
  The count of ported channels only measured what a page can ask the backend; what the Electron launcher did on
  its own, around a game and on timers, was not counted and much of it was missing. Gone through every startup step,
  timer and quit hook in `backend/main.js`, and the launch and exit paths, and ported what was not there:
  - Before a game starts: the mod or pack an instance was made from brought to its newest build ("keep updated"), a
    project instance's changed branch read again with its mods moved first, the instance's data packs copied into
    its worlds, the shared options and server list synced, `allowed_symlinks.txt` written for its links, a
    shortcut's extra arguments, and joining a server the classic way (`--server`) on versions without Quick Play.
    "Already running" and "start another copy" are told apart again, and the last-played order updates at once.
  - While and after: the loader refusing its mods offers the fixes window again (`instance-mod-issues`), a crash
    opens the crash window again (`instance-crashed`, with the crash report, the JVM's own report or the end of the
    log), a world opened from the cloud is claimed while played and given back, the instance's shared relay tunnel
    closes, and the shared options and servers are synced again.
  - By itself: instances set to follow the newest release or snapshot are moved onto it (8 s in, then every 15
    minutes, never under a running game, only forward, and only once the mod or pack it came from has a build);
    the launcher's own Java is moved onto the newest build of each (a minute in, then daily); a Windows shortcut
    whose icon file is gone is pointed at the icon again; an old head cache is cleared; an account whose sign-in
    is gone for good is said once (`account-needs-signin`).
  - The app: closing the window while a game runs keeps the launcher, unseen, until the game ends (it quit, which
    also cut the game's output off), and starting it again brings the window back; an instance's desktop shortcut
    starts the game with only the small "Starting Minecraft" card, as before; the title bar's maximise button
    follows the window; `admin <password>` opens the admin window; on quit the head cache and an icon change still
    settling are written first.
  - Changing the theme colours or the corners re-tints the launcher's icon again, and applying a saved theme draws
    its icon (window and shortcuts), which it only recorded before.
  Not ported: the window-edge accent colour on Windows (Tauri has nothing for it).
- [x] **Switching branches needs a forced checkout.** main's `package-lock.json` still said version 1.18.0, so every
  `npm install` rewrote it. Brought in line with package.json, and then, as asked, no longer tracked on either
  branch (the workflows use `npm install` instead of `npm ci`).

## 0. Round 134 (tauri branch)

- [x] **Port the Electron app to Rust and Tauri, on a new `tauri` branch, version 2.0.0.**
  Phase 1, see PORTING.md. A Rust backend (`crates/redstone-core`) answers the existing pages on the same channel
  names through a shim, so the desktop UI runs unchanged in Tauri's webview. In Rust now: settings, instances,
  accounts (Microsoft device-code sign-in, offline), game files, Java, Fabric/Quilt/Forge/NeoForge, launching and the
  log, Modrinth. Checked by starting vanilla 1.21.4, Fabric 1.21.4 and NeoForge 1.21.1 to the title screen. Two
  things found on the way: a launch from `ipcRenderer.send` crashed the app (no Tokio runtime on the main thread),
  and NeoForge refused to start until the game jar was on the class path under the loader version's name, as
  NeoForge's own `ignoreList` expects. The rest of the backend is still to port; the app prints each channel a page
  asks for that is not ported yet.
  - The backend is hand-ported, not machine-converted: there is no JS-to-Rust converter for code like this, and
    one written for it would produce Rust that emulates JavaScript and cannot be maintained (decided with the owner).
- [x] **A phone version on the same backend, with a PojavLauncher-inspired UI, running the game on Amethyst.**
  `mobile/` is the phone's UI. The Android build takes the latest Amethyst release each time
  (`scripts/fetch-amethyst.mjs`): its source built as a library, and its natives and bundled Java from the
  release APK. Amethyst runs the game in its own process, which recomputes its folders, so a small added class
  (RedstoneBridge) points it at the instance the Rust backend prepared. The APK builds; it has not been run on a
  phone yet.
- [x] **A build workflow that does not make a release.** `.github/workflows/tauri-build.yml`: desktop for three
  systems and the Android APK, uploaded as artifacts, on every push to `tauri`.
- [x] **Port everything.** All 429 channels, measured by `node scripts/unported.mjs`, including the 14 no page
  calls any more (`open-modrinth-browser` opens the site in the browser). Done since phase 1: the instance pages, the shell and home page, updates,
  plugin styles, Discord presence, heads/skins/capes/friends, modpacks and CurseForge hand downloads, imports from
  other launchers, credits, loader builds, themes and fonts, the server manager (attached and detached, RCON), and the
  relay (sharing, UPnP, server resource packs merged and hosted, suggestions, friends seen, admin, theme signing, skin
  sync), checked against a fake relay since the real one cannot be reached from the build machine; the server
  summary, Join tab, server mods, copying and making servers from instances, event servers, modpacks
  installed as servers, desktop shortcuts with their links, shulkr schematics,
  and mod development (dev mods, project instances through Gradle, git and GitHub, remod, deobfuscation), cloud sync,
  the models behind the icon picker (blocks, items, entities run from the game's bytecode, version icons, panoramas),
  the launcher's own themed icon, the resource packs it makes (totem, GUI colours, Vanilla Tweaks), and plugin
  scripts in a sandboxed webview of their own (desktop), and e4mc sharing (its QUIC helper folded into the app).
  Found on the way: the NeoForge build prefix for 26.x versions matched the wrong builds (26.1 took 26.1.2's), an
  imported account without a refresh token asked to sign in at once, a detached server was never reaped and looked
  alive for ever, and the Android build broke on a folder picker phones do not have; and the JavaScript's class reader
  gave up on every method holding a `long` constant, which is why the ghast was never in the mob list; and a snapshot
  was given the newest Vanilla Tweaks line rather than the one of the release it leads to. And `skin:add` stored a null
  hash for every skin, because the JavaScript fetched the file path as if it were a URL.

## 0. Round 133

- [x] **A server made from a modpack instance re-downloads its mods, says only "Setting the server up — Downloading N…", and opens empty.**
  Nothing re-downloaded the mods: they were already marked to be copied from the instance's folder. The "Downloading N…" was
  "Downloading NeoForge …", and behind it the NeoForge server installer, which fetches the game's and the loader's own
  libraries and then patches the game jar for minutes. That was one unchanging line. The copy afterwards was synchronous
  and held the whole app still, and the server's page only opened at the very end. Now:
  - the installer's real steps show as they happen (read off a real NeoForge 21.1.77 install's output): each library it
    fetches, then each processor;
  - the pill is titled "Setting up <name>" and lists the server and then its mods, worlds, resource packs and mod settings,
    each with a count and "Copying its mods: 37 of 412, <file>";
  - the copy is asynchronous: a 400-mod pack plus a 300-file world no longer blocks anything;
  - the server's page opens as soon as it exists, shows what is still being done under its name (with Start greyed out
    until then), and its Mods tab fills in as they land.
- [x] **The running pill keeps an instance's old name and icon after it is renamed or given a new icon.**
  The pill kept names in a cache that was never cleared, and read a row's icon once, when the row was made. Both are
  read again whenever profiles change, and when a server is edited (which now says so).

## 0. Round 132

- [x] **A modpack install's progress: nothing for the first part of it, and
  never in the title bar.** Checked by driving the page with the events the
  main process sends.
  - Unpacking and the mods showed properly on the instance's page.
  - The pack's own download showed nothing at all. The instance only exists
    once the pack is downloaded and opened. The page's "before the instance
    exists" view was drawn only on a redraw, and nothing caused one, so the
    first state never drew it; it is drawn on that first state now. The
    download also reported no amounts: downloadFile takes an onBytes
    callback now, and the download shows as MB of MB.
  - The title bar's pill never showed a pack install: it never reported
    itself as an activity. It does now, from the first second, under the
    pack's name and leading to the install's page until the instance exists,
    then under the instance's name, until it finishes or fails. A pill row's
    click follows the entry as it is now, not as it was when the row was made.

## 0. Round 131

- [x] **A CurseForge modpack ignored the name given on the last page.** The
  CurseForge importer named the instance (and its folder) from the pack's
  manifest and never read the chosen name; only the .mrpack importer did.
  It reads the name, and the icon picked there, now. The pack's own name and
  icon are kept as modpackName / modpackIcon.
- [x] **The app froze for seconds when a big modpack's install started.** The
  pack's files were unzipped and written on the main process in one loop
  with nothing in between: All the Mods 10's overrides are thousands of
  files. Every window froze until it finished. On top of that, AdmZip
  indexes the whole archive in one go when its file list is first asked for
  (370 ms at 9000 files), and that happened twice: once to tell the kind of
  pack, once to install it. Both importers now read packs through unzipper,
  which reads the index a piece at a time (openPackZip), and the writing
  yields every 25 files. curseforge-pack-test measures the longest the
  process goes without a turn: 793 ms before, about 20 now, at 9000 files.

## 0. Round 130

- [x] **A resolution failure with missing libraries offered no fix.** Fabric
  names a dependency that is installed as "of 'Fabric API' (fabric-api)",
  but one that is not installed at all only as "of fabric-api, which is
  missing!", since it has no name for it. That is the commonest case, a
  mod's library not added (here fabric-api and rinku for Virtual Camera and
  MChromium). The parser only read the quoted form, so it found nothing and
  no window was offered. Both forms are read now; installing a missing
  dependency already works from its id.

## 0. Round 129

- [x] **Clicking a group's fold quickly sent the cards all over the place.**
  A group is marked folded only once its slide ends, so each click during a
  slide started a fold or an unfold of its own over the one running. The
  cards zig-zagged, snapping back towards open each time one began. A click
  during a slide now turns that slide round from where it has got to.
  Flip.height hands back its animation to reverse, and holds both ends
  (fill both): an unfold turned round ends at its START, which `forwards`
  did not hold. The group snapped to full height for the frame the list was
  measured in, and the cards slid back from there. groups-test clicks six
  times quickly and counts the card's turns and its biggest step; the old
  code fails both.

## 0. Round 128

- [x] **Your order shifted the search bar.** Your own order has no direction,
  so the arrow was hidden; the sort box got 38px narrower and the search box
  beside it stretched into the gap, everything shifting along. The arrow
  stays now, greyed out and disabled, with a title saying to drag the cards.

## 0. Round 127

- [x] **The Sort dropdown opened onto a white list.** The select is
  transparent so it sits in the bar, and Chromium draws the open list from
  the select's own background: white, under the theme's white text. Only
  the highlighted row could be read. Every dropdown's options now have the
  theme's menu colour and text colour: in common.css, and from uimodal.js for
  the pages that do not load it. The other transparent selects (the list
  filters) had the same problem.

## 0. Round 126

- [x] **In grid view a folded group left a strip that vanished after the
  animation, and opening showed it at once on the click.** The fold animated
  the group's height and nothing else. The inner grid's own padding (10px
  over, 4px under) and the box's 6px under it stood until the group was
  marked folded. All of that space is the inner list's padding now, and
  Flip.height animates the padding with the height, border-box, both ways.
- [x] **A flat item and the same item in 3D stood in different places.** The
  3D render is framed on the model; the flat one was the whole 16x16 sprite,
  whose middle is not the item's (a sword runs along a diagonal). The flat
  one is moved so that its pixels are in the middle as well, when there is
  no shadow (the shadow paths already centre it).
- [x] **Clicking off a dialog closed it.** Every dialog has its close button
  and Cancel. A capture-phase guard in uimodal.js (and sidebar.js, for the one
  page without it) stops a mousedown or click whose target is the backdrop
  itself: a fixed, window-covering element whose class or id says modal or
  overlay. One place for all of them, instead of fifty-odd handlers written
  half a dozen ways.
- [x] **The pencil on the current icon was ugly in the middle.** Back on its
  corner. The cell no longer clips (its picture is rounded instead), so the
  rounding no longer cuts the pencil off.

## 0. Round 125

- [~] **The current icon's pencil was cut off.** It sat on the cell's corner,
  and the cell clips to its own rounding, which with a round theme is a
  circle. It is at the bottom middle, inside the cell, now.
- [x] **The section buttons in the icon picker scrolled to the wrong place.**
  The target was the section's offsetTop, which counts from the nearest
  positioned ancestor rather than the scrolling box, so the section landed
  under the bar of buttons. It is measured against the box now. The test
  pads the list so that it really scrolls; with too little to scroll, the old
  code passed.
- [x] **Light and shadow settings carried over to every later icon.** They
  were saved for the next icon (and the 3D switch for items too). Nothing is
  carried over now: each icon starts from the defaults, or, being edited,
  from exactly how it was made (its recipe).
- [x] **Turning a flat item did nothing.** The turning controls and dragging
  the picture are there for items too now; using either makes the item 3D
  first.
- [x] **Clicking a group's name folded the group instead of renaming it.** A
  click anywhere on the header folded it, so a double-click's first click
  dropped the group before the rename began. The name renames on a click;
  the rest of the header folds.
- [~] **A hop at the end of folding a group.** The shutting animation did not
  hold its end, so the group's cards sprang back to full height for the
  frames before they were taken out. The list was measured then, and the
  cards under the group slid up again from there. Flip.height holds the end
  of a shutting animation now.
- [x] **A project instance's own mod could not be grouped.** Groups key
  cards by their file, and the project's card has none (Gradle runs it; no
  jar). It is keyed by the project now. A group's switch counts it as on and
  leaves it alone.
- [x] **While picking, the last cards could be under the actions bar.** The
  bar floats over the bottom of the window, and a list ending behind it
  could not scroll its last cards clear to be picked. The list gets room
  under it while picking.

## 0. Round 124

- [x] **Items as 3D.** An item can now be drawn the way the game draws one
  in the hand or on the ground (ItemModelGenerator): the sprite as a front
  and a back a sixteenth apart, and an edge face round every opaque pixel
  that borders a transparent one, each wearing its pixel. That goes through
  the ordinary 3D path, so it turns, is lit and casts a real shadow in its
  own shape. Flat / 3D in Adjust's View, remembered for the next icon. It
  starts turned to -30, face on with its thickness showing; with no turn the
  block diagonal sees an item edge-on. Checked on the real diamond sword and
  golden apple.
- [x] **The shadow's edge, sharp to soft.** An Edge slider. On a cast shadow
  it widens the shadow map's filter and, past halfway, coarsens the map. On a
  flat item's shadow it blurs it. On the soft patch it moves where the fade
  starts. Remembered with the rest of the light.
- [x] **The light's direction as numbers.** Around (0 in front, 90 right,
  180 behind, -90 left) and Height (15 to 85 degrees) beside the sun pad,
  kept in step with it both ways.
- [~] **The instance's current icon under This version, editable.** Shown
  first, with a pencil, and not twice when it is also the version's or the
  project's icon. When an icon is picked, how it was made (the model, its
  render settings and its framing, or the picture and its framing) is kept
  in localStorage under a hash of the finished picture, the last 40. The
  current icon opens on that, in Adjust or in Frame. One with no record
  (picked before this, or made elsewhere) opens in Frame as it is. The
  dialogs editing an icon that is not saved yet hand it in (currentIcon).
- [x] **No going back through the steps.** Done steps in the bar are
  buttons now. From Frame, Adjust comes back exactly as it was left: it is
  kept hidden while framing, not closed. Choose leaves both, and the picker
  is still there underneath. Going on to Frame again starts from the
  framing it had.

## 0. Round 123

- [x] **Mobs from mods did not show up in the icon renderer.** Mob models
  were only ever read out of the client jar, by running the game's
  LayerDefinitions.createRoots, so a mod's mobs were never seen. They are
  found in the instance's mod jars now (backend/mod-entities.js), two ways:
  - GeckoLib models, on every version. GeckoLib keeps the model as a
    Bedrock .geo.json, read and turned into the game's own model tree so the
    same code draws it. GeckoLib draws a geometry as (x, 24 - y, z) of the
    game's model space with rotations unchanged. Checked against the game's
    pig, which ships in both formats, and on the real Mowzie's Mobs jar,
    rendered (bluff, umvuthana, umvuthi, sculptor, elokosa). Only geometry
    under an entity folder or wearing a textures/entity/ texture counts as a
    mob, not the masks, staffs and boulders kept beside them.
  - Models written in Java, the game's way, on 26.1 and later: a static
    method returning a LayerDefinition, run by the same interpreter as the
    game's, with the mod's classes in front of the client's. Before 26.1 a
    Fabric mod names the game's classes in intermediary and the client jar
    is obfuscated, and nothing maps between the two, so older versions get
    only the GeckoLib ones. mod-entities-test compiles such a model and runs
    it against the real 26.4.1 client.
  The texture is the file named for the mob under the mod's textures. Other
  files named for it in the same folder are offered as its skins.
- [x] **"This project" showed the same icon as "This version".** A dev
  instance's project icon and its dev mods' icons were already offered under
  "This version" (icon:projectIcons), and also in a "This project" section
  of their own. That section is gone.

## 0. Round 122

- [x] **After an account swap the new player came back at the old angle.**
  The swap spun back in to the rotation the player had when it started, and
  left the view wherever it had been turned. Now, while the player is
  shrunk to nothing, the view is put back to the front at once
  (orbitPhysics.snapHome, which also stops any spin or return under way). The
  new player comes in centred, facing forward. The home page's render now
  hands its physics to the swap the way the skins page's does
  (viewer._physics). account-switch-test turns both the player and the view
  before a switch: it got 0.9 and 1.1 back before, and 0 and 0 now.

## 0. Round 121

- [x] **Let go of, a small card floated on for a while.** Leaving a card
  coasted it on its own momentum with only friction until it had nearly
  stopped, and only then started the spring home. It now goes straight onto
  the spring, starting from the speed it had.
- [x] **…and the spring threw it back.** With the coast gone it showed: the
  pull grows with the distance, and a hovered card can be half a turn from
  the front, so it came back at up to 20 rad/s (measured 6 from where the
  test lets go). This was the "goes back too fast" of the last rounds. The
  pull now stops growing past 0.4 rad. From half a turn out it peaks near 7
  rad/s and takes about 2.4 s instead of 2.1. Inside 0.4 rad, where it swings
  and settles, the spring is unchanged.
- [x] **Hovered again while swinging back, it coasted the wrong way.**
  Hovered, the coast had only friction, so a card caught going back towards
  the front at several rad/s kept going that way for two seconds before the
  hover spin took it. A hovered card now also has a pull towards the hover
  spin's speed. It stops in about 0.4 s and eases up into the hover spin. A
  fling faster than the hover spin still bleeds off as before.

## 0. Round 120

- [x] **Hovered and left, a small card lost its turn, then went on the same
  way and only later picked up the hover spin.** The cards took the hover
  spin to be 0.1 rad/s, OrbitControls' auto-rotate. The hover spin is the
  viewer's autoRotate, which turns the model at autoRotateSpeed rad/s: 1
  rad/s, ten times that. So leaving handed the coast a tenth of the turn
  it had. Hovering again coasted on until it was down to a tenth of the
  hover speed, about two and a half seconds, then jumped to full speed. The
  rate is now right: leaving carries the real speed, and hovering again
  takes over at the speed it has and eases up. The ease up is also counted
  in time, not screen refreshes. skin-motion-test checks all three; they
  fail on the old rate.

## 0. Round 119

- [x] **The small renders still came back too fast.** Their physics ran
  once per screen refresh, but the numbers are per 60Hz frame. The big
  render counts each frame by how long it took; the cards did not. On a
  144Hz screen, a card's flick died and its spring brought it home two and a
  half times as fast as the big render's. That explains both "lighter" and
  "too fast". The cards now count frames by time, like the big render. At
  60Hz nothing changes. card-spin-test checks that a fling turns the same
  distance in a second at 144Hz as at 60Hz; it fails on per-refresh steps.
- [x] **The skin spin flipped direction if the render was already turning.**
  It always started one fixed way. It now carries on the way it is already
  going, from where that turn would have taken it anyway.
- [x] **Picking again mid-spin added turns but did not stop facing front.**
  The skin spin now steers to an exact end, a whole number of turns away.
  Each frame it takes the speed that, slowing on the flick's friction, runs
  out there, so a second pick just adds its turns to that end. Friction
  alone crawls the last few degrees for seconds, and a spring runs past and
  back. So a small constant part, like real friction has, stops it on the
  front without going past.
- [x] **Undo did not spin when it changed the skin back.** It now spins
  like a pick when a picked skin is being undone.

## 0. Round 118

- [~] **A small card came home too fast.** Round 117's landing took over 0.2
  rad out with a spring three times as stiff, which snapped the last stretch
  in. The original spring now runs untouched until it is within 0.06 rad and
  nearly still. From there the same pull continues, only damped harder (0.78
  a frame instead of 0.94), so it comes to rest without crossing the front
  again. It no longer comes home any faster.
- [~] **Small renders felt lighter than the big one.** Two differences:
  - A card's flick bled off on its own friction (0.96). It now uses the big
    render's (SPIN_DAMP, 0.975).
  - OrbitControls turns a full circle for a drag the canvas's height. On a
    300px card that is two to three times the turn the same drag gives the
    big render. A card's rotateSpeed is now scaled to the big render's
    height, so the same drag turns both the same amount.
- [x] **The arms did not react to the account swap spin.** The home page's
  and skins page's animations react to the rate they are told (setSpin),
  not to the model's rotation, and the swap told them nothing. It now
  reports its turn rate every frame. Measured in a test: the arms swing to
  0.63 rad (0.08 without the fix).
- [~] **Picking a skin was one slow spin.** It is now a full-speed fling:
  three turns, starting at the speed a flick that carries three turns
  starts at (0.48 rad a frame). The skin changes at one and a half turns,
  half a second in, with the back to the viewer. It then slows on the flick's
  friction and settles on the spring, about four and a half seconds in all.

## 0. Round 117

- [x] **The name tag and shadow stayed put while the player spun out and
  in.** Both live outside the player's group (in mc-render-extras' holder and
  tagHolder), and only the player was scaled. All three are scaled together
  now, about where the player stands.
- [~] **The account swap spin had no physics and no wind-up.** It was a fixed
  eased curve. It now winds up a quarter-second the other way, speeds up as
  it spins out (under the limbs' jump limit, so the arms and cape fly out),
  and comes back in on a spring that runs a few degrees past the front and
  settles.
- [x] **The skins page cut to its loading screen in the middle of the
  swap.** An account change always blanked the page and showed the loading
  screen while the new account's data was fetched. That happened while the
  player was spun away. The swap now redraws the page quietly.
- [~] **The sparkles and the right-and-back turn when picking a skin.**
  Removed. Picking a skin now spins the render with its own fling physics
  (orbitPhysics.spin): one turn round, slowing on a flick's friction, then
  settling at the front on its spring. The new skin goes on halfway, with
  the back to the viewer (SkinAnimations.pickSwap).
- [~] **Small renders turned too easily.** Round 116 had swapped in a
  stiffer spring and raised the coast cut-offs. Both are back to what they
  were: the big render's spring, and 0.004.
- [~] **Tiny movements when a card stabilised.** The original spring is
  barely damped and ended on a long run of tiny swings. Once a card is within
  0.2 rad of home and slow, a critically damped spring takes over from the
  speed it had. It comes to rest without crossing the front again.
- [x] **Hovered then left, a card stopped, then flicked to the front.** The
  hover spin turns the model, not the camera, and only the camera had a
  spring. The model's turn was wound back a fifth a frame once the coast had
  run out. On leaving, the model's turn is now moved onto the camera (it
  looks identical). The hover's speed and the spring then carry all of it.

## 0. Round 116

- [x] **Switching account left the home and skins pages on the old one until a
  reload.** Neither listened for the switch. Both do now: the home page's
  player render and its friends segment, and the whole skins page (skins,
  cape, what is applied), follow the account picked in the title bar.
- [x] **The switch spins.** The player on screen spins away and shrinks to
  nothing, the new account's skin is put on while it is gone, and it spins
  back in the other way round (SkinAnimations.swap).
- [x] **The friends pill jumped to its new width**, and the running-instances
  pill beside it jumped with it. The pill's width now slides from the old to
  the new.
- [~] **Picking a skin on the skins page.** The render turns a little over
  a quarter, dipping slightly in size, with a burst of four-pointed sparkles
  in the theme's colours. The new skin goes on at the middle of the turn, so
  it is wearing it as it comes back round (SkinAnimations.sparkleSwap).
- [x] **Small skin renders wiggled settling after a fling.** The spring home
  called controls.update(), whose "change" event was wired to the drag
  measurement. Each step overwrote the spring's speed with a stale jump: the
  extra swings past the front. Only a real drag is measured now. (The cards'
  own stiffer spring added here was taken out again in Round 117.)
- [~] **A card only hovered had no settling physics.** The hover's spin was
  handed on, but below a flat 0.004 cut-off, so it skipped the coast; and the
  limbs were told nothing during the settle. The cut-offs are now relative to
  the hover spin's speed, so it coasts. The arms and cape follow the turn home.

## 0. Round 115

- [x] **Groups had no animation.** Folding now slides the cards shut and open.
  Making, ungrouping, hiding and showing a group slide the cards to their new
  places (flip.js), and a group's frame fades out before it goes.
- [x] **Making a group asked for a name, and Done threw the picks away.** "New
  group" prompted for a name and made the group as soon as one was typed, and
  "Done" (which only left picking) discarded everything. Now Done makes the
  group from what is picked, named "Group 1", "Group 2"…, with the name open
  to type over right there in the header (Enter keeps it, Escape keeps the
  default). Cancel leaves picking. Renaming later is the same: double-click
  the name.
- [x] **Sorting jumped, said "Sort:" on every option, and could not be
  reordered.** Now:
  - The control is a "Sort" label, a choice (Your order, Name, Created, Last
    played, Mod loader, Game version) and an arrow for the direction.
  - A new order slides the cards into place, in the instance list and in
    the content tabs.
  - The "Edit Order" button is gone; an instance is moved by grabbing it and
    dragging, the others making way, as the account pills do. Dragging under
    any sort starts from the order showing and makes it "Your order".
  - The old Edit Order never saved anything: it read `li.dataset.id`, which
    the cards did not have, so the order it saved was empty.
- [x] **The "Snapshots" label could hide behind the sort dropdown.** Its cell
  could shrink below the switch's width. It no longer shrinks below its
  content (checked at 1280, 1000 and 820px wide).

- [x] **"Hide this group" seemed to lose the group.** The way back was a faint
  12px line under the last card, easy to miss with a real list. Hidden groups
  are now a bar at the top of the list ("Hidden groups:"), with one chip per
  group, name and count, whose eye brings that group straight back. The Hide
  button's tooltip says where it goes.

- [x] **Folding a group in grid view left its tiles there.** Only the box's
  bottom padding went. The grid view's rule for the tiles inside a group named
  the list by id, which outranked the folded rule. The folded rule now wins.

- [x] **A server could stay on "Pinging…" for good.** One that accepted the
  connection and closed it without answering fired neither `timeout` nor
  `error`, so pingMinecraft never settled. It now also settles as offline on
  `close` (the fix given with the report; tests/ping-close-test.mjs fails
  without it).

- [x] **Grouping: which instances were picked was unclear, and grid view
  showed no grouping at all.** A picked card had only a thin outline, which the
  card's own border and hover covered. In grid view a group was a small
  header pill, with its tiles laid out like every other tile. Now:
  - while picking, every card shows a round box in its corner; picked cards
    have a filled tick, a white border and a lit background, and unpicked
    cards are dimmed;
  - a group is a framed box across the whole list, its header on top and its
    cards inside it (tiles in their own grid in grid view), in list view, in
    grid view and in the content tabs.

## 0. Round 114

- [x] **CurseForge projects that do not allow downloads by other apps.** When
  CurseForge would not name a link, the install just failed ("Failed",
  "Unavailable", or a modpack quietly missing those mods). Now each such file is
  queued and a window says so: "Open its page" goes to the file's download page
  on CurseForge, and the launcher watches the Downloads folder. It takes the file
  once it has finished: no .crdownload/.part beside it, size steady, and the size
  and fingerprint CurseForge has for it. A "(1)" copy counts. "Select the
  file…" takes it from anywhere, and says so if it is not that file. Covered:
  modpack installs (carry on, the rest fetched by hand), the mod browser, the
  CurseForge project page, worlds, and what a new instance is made from or has
  added. A CurseForge modpack file itself offers its page and the Import route.
  (The page link is `<project page>/download/<fileId>`. CurseForge blocks
  automated requests, so it was not opened from here.)
- [x] **Grouping.** There was none. Now the instance list has a "Group" button
  beside its search, and each content tab (mods, packs, shaders…) has "Select"
  in its search bar. Picked cards go into a new group or an existing one (or
  out of one). A group's header folds it (click), renames it (double-click),
  hides it (with "N hidden groups · Show" to bring it back) and ungroups it. In
  a content tab the header also says how many are on, and its switch turns the
  whole group on (if any are off) or off. Groups follow the search, filters and
  order, and are kept in settings per list (`listGroups`); a mod is kept by its
  file name without `.disabled`, so switching it does not drop it out.

## 0. Round 113

- [x] **Dragging the render turned it the wrong way.** The angle went up as the
  mouse went right, which swung the near side left. It is reversed now: the near
  side follows the mouse, and dragging down brings the top towards you. Checked
  on a cube with coloured faces.
- [x] **The slider handles sat lower than before.** The tick list (`<datalist>`)
  added to Turn and Tilt drew marks under them and pushed the handles down. It
  is removed; the snapping does not need it.
- [x] **Turning jittered.** Every frame of a drag refitted the picture to its
  drawn pixels at the drag's small size, so it zoomed in and out as it turned.
  While dragging, the framing from where the drag started is now held, and only
  grows if the model needs room. The full fit comes back on release.
- [x] **Turn and Tilt as numbers.** Each has a number box beside it. A typed
  angle is taken exactly, without snapping.
- [x] **No project-mod items, blocks or icon in the icon picker.** The new
  instance settings window opened the picker without the instance, so it
  showed the game's things only. And with the game's 1.21.4-style item
  definitions present, a mod with only item models (a project before datagen,
  or an older-style mod) had all its items hidden. Items now fall back to
  models per namespace, and blocks with no blockstate show by their model.
  "This version" now also offers the dev project's icon, the dev mods' icons,
  and the icon of the mod the instance was made from. In the creator, the mod
  being started from goes there too.
- [x] **Mod resolution failures: a window to fix them.** Not a crash: Fabric
  opens its own window listing the problems, and closing it exits with 1.
  (Shipped first as a crash, which was wrong; it now never reaches the crash
  report.) The launcher reads the list off the log as the loader prints it,
  and offers its fixes while that window is still up. The loader's own list (Fabric/Quilt "More details:", NeoForge/Forge "Missing or
  unsupported mandatory dependencies") is read into problems:
  - for another Minecraft version
  - missing dependency
  - wrong dependency version
  - conflict

  Each problem gets its own buttons: use the mod's build for this version
  (Modrinth by hash, then CurseForge by fingerprint), install the dependency,
  update it, or switch a mod off. "Fix all" does the obvious thing for each;
  conflicts are left for a person to choose. "Launch again" closes the loader's
  window and starts the game again. A
  setting fixes them without asking next time. The project's own mod is never
  touched.
- [x] **A project instance's branch changing the Minecraft version left its mods
  behind.** The re-read after a launcher git action updated the version, but
  never moved the mods, and a branch switched in an editor or terminal was not
  noticed at all. The project's HEAD and gradle.properties are now watched while
  the launcher runs, and the project is read again at launch. A changed version
  or loader moves the mods to their builds for it (as changing the version by
  hand does), and a launch waits for that to finish.
- [x] **Instance settings: the name follows a version or loader change on the
  page.** The name was only updated by the save, after the fact. Picking a
  version or loader now runs the same rule (renamedForChange, through IPC), so
  "Fabric 1.21.4 Survival" reads "Forge 26.3 Survival" in the field before
  saving. A name that mentions neither is left alone.

## 0. Round 112

- [x] **Remod: the edit button could be clicked again while a big mod was
  still unpacking.** Nothing stopped it, so each click opened another. Remod.open
  now runs one at a time, and the button is disabled with a spinner until the
  editor shows.
- [x] **Making an instance from mod files: only versions they run on, their
  online builds, their icons.** The version step used to offer every version.
  Each picked file is now read for the Minecraft range it declares
  (fabric.mod.json / quilt / mods.toml / mcmod.info), plus its in-file icon. It
  is also looked up on Modrinth by sha1, or on CurseForge by fingerprint. The
  versions offered are what every mod runs on, its own file or a build of its
  project. A file that does not take the version picked is swapped for that
  project's build. The icon picker offers each file's own icon, and the
  project's too.
- [x] **The same "from files" on the Modded page.** There is now a button beside
  the search, for instances and servers.
- [x] **Icon editor: the shadow moved the render off-centre.** Renders were
  fitted to the model and its shadow together. "Keep it in the middle,
  whatever the shadow does" (on by default) now keeps the camera on the model's
  centre and sizes the square for the shadow on its furthest side. The soft
  shadow does the same.
- [x] **Cast shadow comes from halfway up, front left by default.** It was
  behind-left. A saved light still equal to the old default counts as not moved.
- [x] **"This version" icon had none of the render options.** It went straight
  to framing. When it is a model, it now opens Adjust like any render in the grid.
- [x] **Framing: zoom out with a transparent background, and more snaps.**
  Zooming out below the square was only allowed with a colour behind. It is now
  always allowed. Snapping also lands on the middle of the render itself (solid
  pixels) and of the render with its shadow (everything drawn), read off the picture.
- [x] **Flat items got no cast shadow.** Only 3D models had one. A flat item now
  stands as a pane on the ground and its silhouette is thrown along the same light.
- [x] **Turning the render by dragging it, with snaps.** Drag the picture: across
  turns it, down tilts it. The sliders and the drag rest on the sides and the 45s
  within 6°, and show the angle.
- [x] **Lag between a slider and the render.** Every step of a slider started its
  own render, each on a new WebGL context, all at once, so the picture trailed by
  however many were queued. Now one renderer is kept and renders take turns. The
  dialog draws one at a time, always the newest settings; while dragging it draws a
  smaller, rougher one, and the full one on release. Measured in the test browser: a
  burst of twelve slider steps now draws twice. (A cast shadow's GPU time is most of
  a render there, in software GL; not measured on real hardware.)

## 0. Round 111

- [x] **Friend window: cape physics and the gender model.** The shell never
  loaded cape-cloth.js, so the friend render had a stiff cape (AccountUI.loadRenderer
  now loads it). The gender model asked for the friend's own settings, which this
  computer doesn't have; it now uses the viewer's settings, like every other render.

## 0. Round 110

- [x] **The account pill's face was not centred on the bar.** Measured: its
      middle was at 18px on a 38px bar. The image sat on the text baseline
      inside its holder, leaving a 2px gap under it. The holder centres it
      now (19px, the same as the friends pill's icon).
- [x] **The Female Gender Mod easter egg.** Confirmed working from the
      "[gender]" log lines (the mod id change, female_gender_mod, was the
      fix); the logging is removed.
- [x] **"This copy of the helper cannot outlive the launcher".** The helper
      in use was built before --detached existed: no release has been built
      since the change, and a start from a checkout never rebuilt it. Release
      builds compile it fresh; `npm start` now rebuilds it when its source is
      newer than what is built, and the message says which of those applies.

---

## 0. Round 109

- [x] **No way to set up the world a server makes.** "World & players" on the
      last page of making a server (server-setup.js): World (Normal,
      Superflat with layer presets, Large biomes, Amplified, Single biome
      with its biome, or a mod's own type by id; seed; structures; hardcore;
      difficulty; game mode), Game rules (the common ones; only the changed
      ones are kept, and sent as /gamerule once the new world says it is
      ready), Players (whitelist on/off, whitelisted, operators) and Server
      (MOTD, max players, view distance, spawn protection, PvP, Nether,
      flight, online mode). Summed up in one line on the page.
- [x] **Whitelist and operators on a server that exists.** "Whitelist & ops"
      on its Summary's Players card: the game's own commands while it runs,
      the lists it reads written while it is stopped (UUIDs looked up, or
      the offline ones on an offline server).
- [x] **Dev mods were a switch in the server's three-dot menu.** First moved
      to the Mods / Plugins tab, which was wrong too: an instance has it as a
      "Dev mods" switch on the Developer tab of its settings, with only the
      Manage button on its Mods tab once it is on. A server is the same now.
- [x] **Closing, restarting or updating the launcher took a shared server
      down.** The e4mc helper was a child of the launcher on a pipe, built
      to exit when that pipe closed, and nothing remembered it -- so a new
      launcher never knew it was there. Not reproduced on Windows here; the
      design is what changed. The helper now runs on its own (--detached,
      output to a log file, from a copy outside the install folder so an
      update can replace the original), the launcher writes the share down
      and picks it back up when it starts (address shown, events heard, Stop
      works), and servers outlive the launcher by default (switched on once
      for everybody; turning it off again is kept).

---

## 0. Round 108

- [x] **The account pill showed the name.** It is the account's face alone
      now, 26px (as big as the bar allows), named in its tooltip.
- [x] **Heads in the drop-downs loaded after they were opened.** The lists
      were built on opening, and each head fetched then. They are built when
      their data arrives, each head's address is kept once known and set at
      once, and the pictures are loaded ahead -- so an opened drop-down shows
      its faces straight away.
- [x] **Hovering a friends tab made it grow and the panel wobble.** The bar's
      blanket button hover adds a 2px border; those tabs have none, so it
      grew them. Not in the drop-downs any more.
- [x] **The title vanished when short of room.** It was hidden outright
      whenever it would touch the pills -- and the left group (which
      stretches) counted as touching it. Measured from the buttons
      themselves now, and with too little room in the middle the title moves
      into the gap between the groups and shortens with "…" instead.

---

## 0. Round 107

- [x] **The cast shadow's direction could not be changed, and the faces
      ignored it.** A sun pad under the shadow: drag it round for the side
      the light comes from, out to the rim for a low sun and a long shadow.
      The same light now lights the faces: with a cast shadow on, a face is
      bright as it faces the light and darker as it turns away (Game keeps
      half the game's own shading, Dramatic is the light alone).
- [x] **The icon editor looked dated, and its three windows looked like
      three different tools.** Choose, Adjust and Frame now share one layout:
      a step bar, the picture large on the left on a checkerboard, settings
      in cards on the right that scroll on their own, and a footer with the
      buttons that never scrolls away. The picker has a bar to jump between
      its sections, with blocks, items and mobs in their own column.
- [x] **Things that took a moment to load changed the page under you.**
      The instance menu grew its Drive and share items a second after it
      opened; Settings showed "Checking…" for the Drive and then the
      admin parts of Advanced appeared and pushed the page down. Each now
      remembers the last answer (KnownState in defaults.js), is drawn from it
      at once, and redraws only if the fresh answer is different.
- [x] **Make a server from an instance.** "Make a server…" in the instance's
      menu opens the server creator's last page on "A server from …": its
      version and loader, its mods (less those that say they only belong on
      a player's game -- Fabric/Quilt "environment": "client", NeoForge
      clientSideOnly -- named as left out), its worlds and its resource packs,
      each can be left out. Made, the kept ones come across with the mods'
      config (and defaultconfigs, kubejs, scripts), the first world kept is
      the one it runs, and the packs go on the list it hands to players.
- [x] **The running pill did not show installs.** It now shows what is
      being installed beside what is running: what was picked for a new
      instance being downloaded, a new server being set up (its jar, what
      came across, each thing added), and an instance's mods being moved
      after a version change (from the migration itself). The pill says
      "N installing" with its progress bar; opened, each has its step, how
      far along, and the list of what it is working through, each marked
      done, under way, waiting or failed. Reported to the main process
      (activity:report), so it carries on across pages.
- [x] **Summary tabs.** First of each instance's and server's tabs (the
      default tab is still Logs / Console).
      - A server's is a host's panel: up or not and for how long, the address
        to copy, players on of the max, memory in use of what it may use, the
        MOTD; every player who has joined (online first, with OP, whitelist
        and ban marks, play time and deaths from the world's stats, filters
        for each); the world (name, seed to copy, age, difficulty, spawn,
        size); its settings; its content. A player opens to their health,
        food, level, game mode, where they are, and what they carry --
        armour, off hand, inventory with the held slot, ender chest, each
        item drawn from its model, enchanted ones glowing -- with kick, op,
        whitelist, ban and game mode sent as commands while it is up.
      - An instance's: what is in it (each opens its tab), mods waiting for a
        build, play time and sessions, where its disk space goes, its setup
        (loader version, memory, Java, arguments, the pack it came from),
        its latest worlds and screenshot.
- [x] **The instance Summary looked like the server dashboard.** It was the
      same cards. It is a page about the instance now: a banner (its latest
      screenshot, or the version's art) with its play time and what it is,
      what is in it shown by its own mod and pack icons, its worlds with
      their icons and a button that plays straight into one, then space and
      setup as plain lists.
- [x] **Inventory items.** They were drawn by the item renderer already;
      what showed while one was drawn was its name, which read as if there
      were no rendering. A soft placeholder now, and the name only for an
      item with no model to draw (one from a mod the game jar does not have).
- [x] **Dragging accounts into order, and a friend's own window, were lost
      with the accounts page.** Moved, not dropped: accounts drag into order
      in the account drop-down (saved as before), and clicking a friend in
      the friends drop-down or on Home opens their window -- their skin to
      turn, status, whether they use Redstone Launcher, remove / accept /
      decline / cancel / send, NameMC, UUID.
- [x] **The add-account window was the old one moved.** Rebuilt: one window
      with Microsoft (QR, the link and the code to copy, live status, or a
      browser window), On this computer (accounts in other launchers, as
      skin cards, first when there are any) and Offline (a name, its head,
      checked as you type) along the top.

---

## 0. Round 106

- [x] **Icon editor: lighting, a shadow on the ground, a colour under it.**
      The render step (instance icons, the app icon) has Lighting: Bright
      (every face at full brightness), Game (the game's shading, as before)
      or Dramatic (the sides fall away), and "Shadow on the ground": the
      render is lifted and a soft shadow laid at its foot. Remembered for
      the next icon. The cropping step has Background: none, the theme's
      colours, white, black or any colour, filling the square under the
      picture and rounded by the Corners slider; choosing one brings a
      little rounding if there was none, and lets the picture be zoomed
      smaller than the square.
- [x] **The ground shadow was a painted blob, not a real shadow.** Kept as
      "Soft", and "Cast" is added (the default): the 3D render gets a light
      above and behind the model and an invisible floor under it, so the
      shadow is cast by the model's actual shape (through a cutout's holes
      too) and the picture is framed to take it in. A flat item has no shape
      to cast, so it gets Soft.
- [x] **Servers did not have what instances have.** Compared the two:
      - New server was a plain list of three rows. It is now cards like New
        instance: Modded, Custom, Import (mods, plugins and worlds from this
        computer, or a modpack file), and Dev with developer mode on (a server
        your mod is built into, rebuilt into it as you work).
      - No drafts. A server left half-way through its creator is kept
        (separately from an instance's) and shown see-through at the top of the
        list, to carry on or throw away.
      - No copy. "Copy server…" opens the last page on the copy: rename it,
        change the version or what it runs, leave plugins or mods out. The
        worlds, configs, server.properties and EULA answer come across, but not
        the old jar or what its installer made.
      - No "From this computer" on the server's last page. It is there now:
        plugins go in plugins, mods in mods, a world is unpacked (and run, if
        the server has none yet), and a data pack goes into that world.
      - No export. "Export…" zips the server, less its logs.

---

## 0. Round 105

- [x] **The account drop-down still led to the accounts page.** It had a
      link to "all accounts and more ways to sign in", when the point was
      to be rid of the page. The page is gone. The drop-down lists every
      account in a part that scrolls, with one "Add account".
- [x] **Add account opens the accounts page's own dialog, on any page.**
      (First done as choices inside the drop-down, which was not what was
      asked.) The page's dialog now lives in the shell (add-account.js), over
      whatever page is showing: accounts signed in to other launchers first,
      then Premium (QR code and code, or Browser) or Offline. "Sign in"
      anywhere (Play with no account, joining a server, the tour) opens it;
      a friend clicked on Home opens the friends drop-down on them. Lost
      with the page: a friend's own page with their skin, and dragging
      accounts into an order.

---

## 0. Round 104

- [x] **Mods and packs from this computer.** The Import page has "Mods and
      packs from this computer", and the last page of making an instance (a
      copy too) has "From this computer…". Each file is told apart by what is
      in it and copied where it goes once the instance exists.
- [x] **The Store upload after the release.** Its own job after the GitHub
      release, taking the MSIX the Windows build uploads.
- [x] **The Female Gender Mod easter egg does not show.** Not reproduced:
      every page draws it once the main process returns settings, and the
      main process finds them end to end for an offline account with the
      current mod (5.1.1). Found and fixed on the way: the mod's id is now
      female_gender_mod. The lookup now logs each step ("[gender]" in the
      devtools log) to find where it stops.
- [x] **Accounts and friends in the title bar.** Accounts left the sidebar
      (it was a second face beside Skins). Right of the running instances:
      "N friends online" -- tabs, your status, requests, adding by name --
      and the account in use -- switch, add (Microsoft, offline), remove, or
      the full accounts page. The title steps aside when they reach it.
      Also: the shell's check of a newly framed page threw where frames
      cannot read each other's address.

---

## 0. Round 103

- [x] **The theme in use looked like the rest when hovered.** The hover rule
      came after the selected one and replaced its border and ring. It keeps
      its look on hover, with its own background and an "In use" tag.
- [x] **The sidebar's draft was a fourth instance over the three.** It takes
      one of the three places.
- [x] **Copy instance.** In an instance's three-dot menu: the new-instance
      flow's last page filled in from it -- its mods, resource packs and
      shader packs listed, each removable, more addable, the version and
      loader changeable. Everything else comes across as it is (worlds,
      configs, settings); a changed version or loader moves the mods the
      way a version change does. While testing it: the menu was added to
      the page again on every drawing of an instance and never removed.

---

## 0. Round 102

- [x] **Import as its own option when creating an instance.** An "Import"
      card beside Preset / Modded / Custom: a pack or instance file, or an
      instance from another launcher. It was two small buttons on Modded.
- [x] **Prism / MultiMC instance zips, and packs run by unsup (ModFest 26).**
      The zip is read as Prism does: instance.cfg (name, icon), mmc-pack.json
      (game, loader), patches' "+agents", and the game folder copied as it
      is. Nothing is installed on unsup's behalf: its Java agent is fetched
      from its Maven repository (checked against the repository's SHA-1) and
      attached at launch with -javaagent, so unsup installs and updates the
      mods itself at every start, as under Prism. The same for a Prism
      instance picked from another launcher. Not run end to end here (no
      game can be started in this environment). Not done: when the pack
      moves to a new Minecraft or Fabric version, unsup changes Prism's
      mmc-pack.json, which this launcher does not have, so the instance's
      version would need changing by hand.

---

## 0. Round 101

- [x] **The GUI colour pack did not look like the launcher.** It tinted every
      grey by the raw secondary colour, which the launcher never shows as
      such: its panels are the third colour and its buttons, slots and page
      are the secondary mixed with black (--menu-bg, --very-dark). Vanilla's
      greys are now mapped onto those same colours (panel grey to the panel
      colour, slot grey to the button colour, shadows to the dark page
      colour, highlights lighter), with the theme's brightness applied.
      Packs that follow the theme are rebuilt on the next launch.
      Coloured pixels are recoloured too, as in the GUI Tint tool: what keeps
      its own colour (the furnace flame) is decided by the masks alone. A
      rule that left anything colourful alone had been overriding them.

---

## 0. Round 100

- [x] **Detail tabs' search bar painted the background image.** The sticky
      bar over an instance's or server's content tabs drew the app's
      background picture again inside the framed page, out of line with the
      window. It sits on the Files tab's flat colour now.
- [ ] **Placing or breaking with a screen in hand instead of using it.** Not
      in this repository (no Java mod code here), so nothing was changed.
      (The chess board part was withdrawn.)
- [x] **"CHECK CIRCLE" over the selected theme.** A `::after` with the icon's
      name as text, drawn without the icon font; removed (the outline marks
      it).
- [x] **Clicking the theme already in use reset its edits; saving it did not
      keep what it carried.** Picking it again re-applied it over the
      changes; now it does nothing but say so. The "a saved theme also
      carries" switches show what the theme in use carries, so a nameless
      save keeps that.
- [x] **Import window: skins, checkboxes, rows, group switches.** The skins
      page's cards (still facing forward, spin, flick and spring back) moved
      into skin-cards.js and are used there; rows are the launcher's list
      rows with its own checkbox; every group (accounts, skins, each
      launcher) has an "All" switch.
- [x] **The account from the welcome screen not signed in.** Accounts brought
      in with nobody selected were added but not selected; the first one is
      the one in use now.
- [x] **Lunar listed "vivecraft-1.19.2-jrbudda-VR-b8-forge".** With no version
      folder in offline/, Lunar's entry fell back to the shared .minecraft's
      log, whose `--version` is whatever the vanilla launcher ran last. Only
      a plain version is accepted now, and Lunar's versions are read off
      offline/multiver's jars (v1_21_4-...). Not checked against a real
      Lunar install.
- [x] **Blurry Fabric icon in the new instance modal.** Pixel art scaled with
      smoothing; drawn pixelated now.
- [x] **No Schematics on the "Add to" page of a new instance.** Left out
      because there was no folder yet. Downloads wait in a drafts folder and
      move into the instance once it is made.
- [x] **A half-made instance lost on changing page.** Kept as a draft in the
      main process, shown see-through and pinned first on the instances page
      and in the sidebar, resumed where it was left; closing the creator or
      making it throws it away.
- [x] **Empty "Continue playing" was a small button.** The instances page's
      empty state now, with "carry on" for a draft.
- [x] **The tour highlighted nothing.** Since the shell, the sidebar is the
      shell's and the page's own copy is not on screen, so every step fell
      back to a centred card. The page hands the tour to the shell. Redone
      to look better too (shaped spotlight, card with a pointer, icons,
      progress, keys).
- [x] **Version change not shown until a refresh.** The new version was only
      announced after every mod had been migrated, and the settings dialog
      waited on it. Announced at once now; mods migrate in the background
      and each row on the mods tab says what is happening to it.
- [x] **Launcher GUI colour resource pack.** In Resource pack tools, after
      gui-tint-dev_7: the theme's secondary colour, its app icon as
      pack.png, its name as the description. Textures come from the
      instance's version's jar; only the texture list and masks ship.

---

## 0. Round 99

- [x] **Release without waiting for macOS; retry macOS until it gets a
      runner.** The macOS job sat in the queue with no runner and was
      cancelled after exactly 15 minutes twice in a row (runs 49382717491,
      49400090721), and the release job needed it, so 1.21.1 never went out.
      Now the release needs only Windows and Linux. A cancelled macOS build is
      handed to mac-release.yml, which builds the commit, attaches the .dmg
      to that release, and starts itself again when cancelled, 4 attempts
      in all. A macOS build that actually fails is not retried. The build
      steps are shared in .github/actions/build-mac.

---

## 0. Round 98

- [x] **Back to the MSIX without unvirtualizedResources.** The test build of it
      worked: the files are in a well reachable folder
      (%LOCALAPPDATA%\Packages\<package>\LocalState) that Explorer opens.
      The manifest asks for runFullTrust only, and a Store copy keeps its
      data there (backend/store-paths.js). The zip-slip fix stays.
- [x] Version 1.21.1, at the owner's request.

---

## 0. Round 97

- [x] **theme:apply: "TypeError: Use `delete()` to clear values".** A theme
      with no background of its own (as one exported without wallpapers is)
      made the background `undefined`, and the store refuses to write that,
      which failed the whole apply. A field with no value is cleared now;
      set-setting does the same.
- [x] **Dev mod / project details: height changing between tabs.** Each tab
      was built when first opened and the others hidden, so the window took
      each one's height. All tabs are built at once and stacked in one grid
      cell, the hidden ones invisible rather than gone, and the build log is
      always there at full height: the window is the tallest tab's height.
- [x] **"Built jars from" only changeable with a button.** It is a text field
      now: type or paste a folder, Enter, and it is checked (nothing there, or
      jars of another mod, are said so) and used; the picker is beside it.
- [x] **Closing the folder picker closed the details too.** The old Change
      folder button closed the window whatever the picker answered. Cancelling
      changes nothing now, and a change reopens the details on the new folder.
- [x] **Picked build/libs, and Build said it had no sources.** A dev mod added
      from its build/libs (or before the project was kept with it) had no
      project recorded, and the Build tab took that as nothing to build. The
      project is the Gradle build above that folder, and is worked out from
      it when the details open.
- [x] **Settings comes back on the last panel with the first tab marked.**
      Marking the first tab was the `else` of "is there a scroll position to
      restore", so a panel remembered with no scroll was shown and then the
      wrong tab marked. It runs only when there is no panel to come back to.
- [x] **The theme in use was not marked; saving needed a name.** Which theme
      is in use is kept (activeTheme: a built-in key or a saved id) and marked
      in both lists. Saving with the name left empty updates the theme in
      use, keeping its name -- or, for a built-in one, which is never
      changed, saves a new theme named after it ("Lapis (mine)").
- [x] **The uploaded "mainlayout" theme's main page is the default.** Greeting
      and clock across the top; Continue playing, the player and Latest from
      Mojang under them -- HOME_DEFAULT is that layout, as given.
- [ ] **"Continue playing" sometimes comes up smaller after reloads.** Not
      reproduced yet: 28 reloads of the home page with that layout, on its
      own and inside the shell, with the profiles and the Mojang segment
      arriving at random delays -- the segment's height, its shrink factor
      (--fit) and its cards' width came out identical every time. Needs a
      screenshot of it happening (and, with developer mode on, the segment's
      --fit and height in devtools) to find which of them it is.
- [x] **Search, filters and scrolling on the instance and server content
      tabs, as the mod browser has.** frontend/list-filter.js: a search
      (name, file, author, description), chips for what the list holds with
      their counts (Enabled, Disabled, Updates, Modrinth, CurseForge,
      Other), an order (Name, Newest, Enabled first), and a count -- on an
      instance's mods / resource packs / shader packs and a server's mods and
      resource packs. The bar stays at the top while the list scrolls, and
      the search stays when the list is redrawn. A server's resource packs
      are searched and filtered but never re-ordered: their order is the
      priority.
- [x] **The welcome had no animation and showed the bar notch, twice.** It
      loads the launcher's stylesheet, which shapes <html> and <body> for the
      two bars: the toolbar-coloured band across the top, the rounded corner
      cut out of <body>, and the wedge joining them -- two notches with no
      bars. Switched off there. Animated now: two glows of the theme's
      colours drifting behind it, each part of a step coming in a moment
      after the one above it, the logo popping in and floating, the step bars
      filling, steps sliding out left and in right, Continue pulsing when it
      becomes possible, a fade into the launcher. Reduced motion is honoured.
- [x] **Import window and tour: modern, animated; skins as real renders.** The
      skins were 3D stills, but straight on and drawn at their own size, so
      they read as the flat texture, scaled and soft. Now turned to a 3/4
      view and drawn at three times the size, the texture only a dimmed
      placeholder until then, and the live figure turning round under the
      pointer (one shared viewer). The window: glass card with a glow of the
      theme, a badge, rows and cards rising in one after another, round
      checks, picked ones marked and a "N selected" count, a bar filling as
      things come across, and leaving the way it came in. The tour: a card
      with an arrow to what it is about, gliding from step to step with the
      words coming in afresh, step dots, and a softer ring. The welcome and
      send-off cards pop their icon in. Reduced motion is honoured.

---

## 0. Round 96

- [x] **A Lunar Client account comes across with only its name, then asks to
      sign in.** Lunar's accounts.json has the Minecraft access token but
      (as far as anyone has seen) no refresh token. The import kept the
      token and then marked the account for an immediate refresh, which with
      nothing to refresh with is "sign in again". Now the token is used until
      it expires -- it says when, as a JWT -- and a refresh token is taken if
      the file has one under any name. Once Lunar's token runs out, signing
      in is unavoidable: Lunar never wrote down a way to renew it.
- [x] **Remove Sharp font entirely.** Turning Chromium's anti-aliasing off
      looked bad even on the pixel font. Gone: the toggle and its restart
      note, the start-up switches (NoFontAntialiasing, disable-lcd-text,
      subpixel positioning), the data-smoothing styles and the setting. Text
      is drawn as Chromium draws it. The name tag keeps the game's hard
      glyph bitmaps for the game's own font, and is smoothed in any other.
- [x] **A screen before the launcher: sign in, and the Minecraft EULA.**
      frontend/welcome.html is the whole window, with none of the launcher
      showing, until it has been finished once: accept the Minecraft EULA
      (kept with its date; reading the game's own files waits on it), then
      sign in -- Microsoft, a code, or the accounts found in other launchers
      -- or "Later". Then the shell, and the tour as before (which no longer
      offers a sign-in when there is an account). Someone updating who is
      already signed in only sees the EULA.
- [x] **Font option "From the game".** Minecraft's own font, read out of the
      game's files like the version icons are (the newest version on the
      computer, or the latest release read in place), and written as a
      TrueType font (backend/game-font.js): the game's font description and
      its glyph bitmaps, every lit run of pixels a square outline, advances
      by the game's rule (width + 1). Sized like the bundled pixel font so the
      pages fit the same; Chromium takes it, and "Wild illness" measures the
      game's own 53 pixels. Waits on the Minecraft EULA. The name tag uses
      the game's glyphs with it.
- [x] **shulkr in the mod browser itself, not a window.** The site is shown
      where the results go: a WebContentsView main.js lays exactly over the
      results area and keeps there as it resizes (shulkr:show / bounds /
      hide), gone on any other kind or page. Not an <iframe>: the launcher's
      frames run with Node, and a remote site must never be one of them --
      the view has its own sandboxed renderer and session. A bar above it has
      shulkr's back / home / reload, what the instance's mod reads, the
      instance downloads go into, and open-in-browser. Downloads still land
      in the instance's schematics folder.
- [x] **"Install into which instance" was a bare dropdown.** Now
      frontend/instance-chooser.js: the instances as cards (icon, name,
      loader and version, when last played), newest first, with a search,
      arrow keys and Enter, the one being installed into marked, and the
      ones that cannot take what is being looked at (a mod into vanilla) set
      apart with the reason.

---

## 0. Round 95

- [x] **Microsoft Store refused unvirtualizedResources; users need the
      instance files.** Moving a Store copy's data into its package's
      LocalState (the first answer) was reverted: users have to reach their
      instances at %APPDATA%\Redstone Launcher. What was refused was the
      blanket desktop6 switches, which turn redirection off for all of
      AppData and the registry and are documented as meant for Microsoft's
      and partners' games. The manifest now excludes only that one folder
      (flexible virtualization, Windows 10 2004+, so MinVersion is 19041);
      the rest of AppData and the registry stay virtualized. A Store copy
      writes nowhere else in AppData (no Start-menu .lnk rewriting, no
      run-time protocol registration). docs/microsoft-store.md has the full
      reconsideration text answering each of the five points.
- [x] **Downloaded modpacks could write outside the instance (zip slip).**
      Found while checking a claim for that text: .mrpack overrides and
      downloads, CurseForge overrides, and a server's .mrpack overrides and
      downloads joined the pack's own paths onto the folder unchecked, so an
      entry like ../../x was written outside it. All five go through
      safeInstancePath now, which refuses anything leaving the folder.
- [x] The CurseForge-code import wrote temp files to %APPDATA%\.yourApp (a
      template leftover); it uses the launcher's own folder.

- [x] **Setup lets you finish with no account, and Play just says "add a
      player".** Setup only asked at one point, which skipping the welcome or
      "Later" passed by, and Play only wrote "Select a player first!" on its
      own button. need-account.js backs every Play now: no account offers to
      sign in, accounts but none picked picks the first and plays. Setup ends
      by asking if no account was added, however it ended.
- [x] **An instance made from a mod asks about its dependencies.** It showed
      the popup an install into an existing instance shows; an instance made
      to run that mod now gets its required dependencies without asking.
- [x] **Version icons only drawn when a picker first asks.** Each version was
      drawn separately from its own game files -- reading each one, and
      starting a 25-40 MB download of each -- though most versions share an
      icon with the listed one before them. Now an icon is drawn once, from
      the version it comes from, and shared; and the shell draws them all in
      the background soon after start, reading the few files needed instead of
      downloading whole jars (frontend/icon-warmup.js).

---

## 0. Round 94

- [x] **Cape: spun really fast it hugs the body, then flies out as it slows.**
      The cloth ran in the figure's own frame with the forces of being turned
      added, from a turn rate read frame to frame -- and a turn over 0.35 rad
      in one frame was taken for a pooled card's jump and counted as no turn.
      A fast spin is past that, so the cape felt nothing and hung limp; as it
      slowed under the line the whole turn arrived at once and flung it out.
      Now as cloth is normally simulated (Jakobsen's Verlet cloth, position
      based dynamics, Macklin's many short steps): in a still frame, only the
      top edge held by the figure, so it is dragged round by its own inertia
      and no turn rate is needed. A real jump (a pooled render moving to
      another card) is carried across whole.
- [x] **Dev and project mods: a details modal instead of card buttons, and
      building.** The cards had folder / version / git icon buttons, and
      building was only offered by the Git window after a checkout. Clicking
      a dev mod now opens its details in tabs -- Overview (where its jars
      and sources are; change folder, remove), Build (gradle build, the
      output shown, the new jar loaded), Versions (pick a built jar, or back
      to the newest), Git (when it is a repository). The instance's own
      project opens the same with Overview, Build (a jar of it into
      build/libs) and Git.
- [x] **Adding to a not-yet-created instance: "Added" by name.** Staged
      items were matched by id or by name, so another project that shares a
      name showed "Added" though it was not, and would not be, installed. On
      one site they match by id alone now; by name only across Modrinth and
      CurseForge (the same mod on both -- and the same author, where both
      say) or where there is no id. What a mod brings with it is tied to that
      mod's id rather than its title, too.
- [x] **Shaders tab only with a shader mod or shader packs.** It was on
      every instance. Shown now when Iris, Oculus or OptiFine is installed
      or there is a shaderpacks folder; with no shader mod it warns, with a
      button that installs the one for the loader and version (Iris for
      Fabric/Quilt/NeoForge, Oculus for Forge, with what they require:
      Sodium, Embeddium). Where nothing on Modrinth fits it says so and links
      OptiFine's downloads, which is not on Modrinth or CurseForge.
- [x] **Schematics tab.** Shown when Litematica, Forgematica or Schematica is
      installed or there is a schematics folder: lists .litematic, .schem,
      .schematic and .nbt files (in subfolders too) with format and size,
      add from file, show in folder, delete; warns and offers the mod (with
      MaLiLib) the same way.
- [x] **Schematics in the mod browser, from shulkr.** A Schematic kind next
      to the others. shulkr.com has no public API, its downloads go through a
      Cloudflare Turnstile check, and its terms forbid scraping, so the
      launcher does not search it behind the scenes: it opens shulkr in a
      window of its own (sandboxed, own session, other sites open in the
      browser) and whatever is downloaded there is saved straight into the
      instance's schematics folder. The format is picked on shulkr's own
      Download button ("Choose format"); the panel says which one the
      instance's mod reads, refuses Bedrock .mcstructure, and flags a file
      the mod cannot read (Schematica takes .schematic only).
- [x] **Mod browser redesign.** The kinds first, then the search (with an
      icon and a clear button) beside the provider and target, then the
      filters as small labels over controls of one size and style with a
      chevron of their own. Added the missing filters: Environment (client /
      server) and Open source on Modrinth, and Clear. A result count over
      the list; the pages were joined with " - ", reading as a range, and are
      now buttons with an ellipsis for skipped ones. The kinds stay on one
      row in a narrow window, and the list starts right under the header.

---

## 0. Round 93

- [x] **Restart now does not come back to the right tab and scroll.** It
      reopened Settings on its first panel at the top. The page now hands its
      panel and scroll to the restart (settings.html?section=&scroll=) and
      puts them back once it has its height.
- [x] **Restart closes the terminal the launcher was started from; no logs.**
      app.relaunch() starts the new launcher on its own. npm start / npm run
      app now go through scripts/dev-run.cjs, which runs Electron attached to
      the terminal and starts it again there when it exits asking to (75).
      `electron .` straight: the new one is started attached, once the old one
      has let go of the single-instance lock. The installed app: relaunch.
- [x] **Drop the "(...)" from the font choices.** System, Custom.
- [x] **System font dropdown shows only the picked font afterwards.** It was
      a datalist, and a datalist only offers names that start like what is in
      the box, so after picking Arial it showed Arial and Arial Black. Now a
      list of its own: every font when it opens, narrowed only while typing,
      and back to all of them after a pick, Enter, Escape or leaving the box.
      It also sat under the Sharp font toggle, which took its clicks; it is
      drawn above it now.

---

## 0. Round 92

- [x] **A font file for the launcher; "Custom (system)" split into System and
      Custom.** "Custom (system)" set the font to the word "Custom", which
      names no font, so it fell back silently. System: an installed font by
      name (suggested from the installed ones where Chromium lists them).
      Custom: a .ttf/.otf/.woff/.woff2, checked and copied into
      <userData>/fonts, loaded with an @font-face on every page; the name tag
      uses it too (tests/font-choice-test.mjs).
- [x] **Sharp font without a restart.** Chromium's NoFontAntialiasing is read
      once, at start, for the whole app: given to one window alone it replaced
      Chromium's other feature settings and the page did not load at all.
      Asked, and chose: keep the restart note, with a "Restart now" button
      (app:relaunch) that restarts the launcher back onto Settings -- not
      while something is being installed or launched.

---

## 0. Round 91

- [x] **The cape can get stuck in the head at the top, where it is close to
      clipping by default.** First "fixed" by hanging it 0.85px lower, which
      put it in the wrong place -- reported, undone; it hangs where the game
      hangs it again. Instead the top three rows (the shoulders) do not
      collide with the head: they sit as close to it as the game's cape does,
      pushing them out sent them round the wrong side and they stuck, and
      gravity brings them down anyway. Below them a point that enters a box
      leaves by the side it came in from. Nothing below the shoulders is in
      the head at rest, swinging or settled (tests/cape-cloth-test.mjs).
- [x] **The name tag moves left and right again when spinning.** Its
      half-pixel offset was a world position, and these renders turn by
      orbiting the camera, so that point went round the axis (up to 2.4
      screen px either side). The offset is in the sprite's own anchor now and
      the tag sits on the axis: 0 from every side.

---

## 0. Round 90

- [x] **The cape has no collision with the head and can get stuck in it.** It
      only had a body box, and that was in the wrong frame: the animation code
      puts the cape on the body, not the player, so "the player's" box was
      never where the body was. Head (with its hat layer), body and legs are
      now boxes measured off the model each step, in the frame the cloth is
      simulated in. Flung over the head: 3.46px into it before, 0.64 now (the
      strip at the shoulders, where the pinned edge bends up past the head's
      lower corner) -- no point of the cloth stays inside.

---

## 0. Round 89

- [x] **Cape glitches at its top and bottom.** The edge strips shared the
      faces' vertices, so their texture ran from the outer picture across to
      the inner one (speckles of whatever lay between) and their shading was
      averaged with the faces'. They have their own vertices now, textured
      from the box's real edge strips. And hanging flat its inner face was
      0-0.1px off the back, which fought the body for the same pixels: a
      quarter pixel of clearance.
- [x] **Up/down drags do nothing to the cape, left/right do.** The spin code
      only knew the sideways turn. The cloth now measures the turn itself --
      the figure's orientation as the camera sees it, frame to frame -- and
      takes the whole angular velocity, so a vertical drag swings it too.
- [x] **Sharp font does nothing, like the Edges dropdown; the launcher text
      is still blurred.** Both only made the smoothing grey. Chromium's
      NoFontAntialiasing feature turns it off: measured on a Windows runner,
      0 partly lit pixels at 10-24px (12px: 734 before). Sharp font sets it
      at start.
- [x] **Java lines at every start ("Using Adoptium jdk/ga for Java 16"...).**
      The startup check for newer builds of each installed Java logged the
      lookup; only a download is logged now.

---

## 0. Round 88

- [x] **Name tag: drawn in the launcher's font -- Minecraft's as pixels when
      that is the font, otherwise the chosen one.** It reads --text-font:
      Pixel is laid out from its glyphs (the grid now found from the face
      rather than assumed), any other face is drawn as text. Sharp font on:
      hard edges (nearest, thresholded); off: smoothed.
- [x] **A "Sharp font" toggle by the font settings: the Minecraft font's
      squares come out slightly blurred.** In place of the "Edges" dropdown:
      it sets the Chromium switches (fontSmoothing) and makes what the
      launcher draws itself hard pixels. Measured on a Windows runner
      (scripts/font-raster, font-test.yml): Windows smooths this font's page
      text at every size whatever the font file does -- glyphs moved onto
      whole pixels, a no-antialiasing gasp, 1-bit bitmap strikes for 8..32px:
      all the same. Chromium takes text antialiasing on Windows from the
      system's "Smooth edges of screen fonts" only. The glyph move made
      Windows 10px worse, so the shipped font is unchanged.
- [x] **The cape should act like a cape (cloth, like Lunar's cloak), not a
      block with a weight.** cape-cloth.js: the rigid box is replaced by a
      sheet -- a 4x9 grid hanging from the shoulders, Verlet-simulated in the
      figure's frame at the spin code's turn rate: gravity, centrifugal,
      Coriolis and the turn's own acceleration, distance/shear/bend
      constraints, air drag, collision with the body. Drawn a pixel thick
      with the cape texture on both faces and the edges, so it hangs flat on
      the back, flies out in a fast spin, swings and twists after a stop, and
      settles; the figure is not "at rest" until the cloth is.

---

## 0. Round 87

- [x] **Cape feels made of nothing now.** Round 86 gave it 2.5x the lift on a
      very soft spring plus flutter. Now between that and the limb values:
      spring 24/5.9 (0.6 of critical), lift 0.019, half the twist and flutter.
- [x] **Shadow and name tag move a little when spun; tag drifts left/right
      even when the spin is perfectly level.** Both hung on the wrapper that
      turns, the tag half a font pixel off-centre, so that half pixel went
      round in a circle (and a tilt tilted the shadow). They are in the scene
      now and do not move (tests/mc-render-extras-test.mjs).
- [x] **Name tag text not sharp: the Minecraft font should be crisp pixels
      everywhere.** Drawn as type it was anti-aliased and monospaced, and
      skinview3d's FXAA then blurred it. (It is not monospaced, as first
      said here: its advances are the game's.) The tag is now laid out from the
      game's glyph bitmaps (sampled from minecraft.ttf, the game's widths)
      at one texel per font pixel, nearest-filtered, and drawn after the
      FXAA: on screen it is exactly three colours.
- [x] **Home page skin renders: no shadow/name tag option, and an old name
      label under the render that should go.** "Shadow under it" and "Name
      tag over it" options (an old "show the account name" setting carries
      over as the tag); the label is gone.
- [x] **Add-to-instance: a confirm that adds and returns to the creator;
      things already coming (the mod it was made from, the pack's mods,
      dependencies) shown as added.** The browser stages; "Add to <name>"
      puts the list on the last page and comes back, Cancel/Escape changes
      nothing. The mod it was made from, what that needs and a pack's own
      mods show as "Included"; adding a mod stages its required
      dependencies with it (and drops them with it). Modpack last pages get
      the button too; their extras are installed after the pack. Also: it
      talked to the creator by calling into the parent window, which file
      pages cannot do in the launcher -- it is messages now.
- [x] **Add-to-instance: a stray strip at the top without the background;
      datapacks cannot be added.** The browser in the frame lays out around
      the shell's title bar; a bar of mine above the frame pushed that empty
      strip into view. The frame now has the shell's geometry and the bar
      floats. Data packs are a kind everywhere install-into is: an
      instance's go in its Data packs folder and are copied into each world
      at launch (vanilla reads them per world); the data-pack build is
      picked, never the same project's jar.
- [x] **Sidebar provider icon swaps first, then spins: it should swap when it
      is edge-on (invisible) mid-spin.** The old logo turns to edge-on, the
      picture is swapped there, the new one turns in -- in the sidebar and on
      the browser's own switch (tests/provider-swap-test.mjs).
- [x] **Instance made from a mod/modpack: a toggle to keep it on that
      project's newest build for the same Minecraft version, and auto-update
      must not move to a version the project has no build for.** An instance
      now records what it was made from (the mod; for a Modrinth pack, its
      project and build). "Keep <it> up to date" on the last page and in its
      settings puts the newest build for its own version in at each start:
      a mod's jar replaced, a pack through the same file-by-file update as
      picking a .mrpack by hand, keeping anything you edited. Following the
      newest Minecraft skips such an instance until the project has a build
      for the new version (tests/origin-update-test.mjs).
- [x] **Icon picker: blocks/items/mobs in their own scrolling part; the
      icons of the project it was made from and added mods missing on a new
      instance; dev project instances show nothing of the mod.** Blocks,
      items & mobs are a fixed-height part with its own scroll. The last page
      hands the picker what the instance is made from (This project) and what
      was added (Mods / Resource packs). A project instance already read its
      sources; a "Dev mod" instance did not -- its mod is a source folder, not
      a jar, until built -- so its project's resources are model sources and
      its icon is under This project (tests/icon-picker-test.mjs).
- [ ] **Random crashes after the first launch (exit 3221225477 / 0xC0000005,
      "Requested post effect does not exist: minecraft:end_of_frame").**
      Waiting on the JVM's own crash file: 0xC0000005 is the JVM dying in
      native code, and the line quoted is only a warning. The crash window
      already shows hs_err_pid*.log (the instance folder); its "Problematic
      frame" names the library that fell over.
      Reported: no hs_err file was written at all. The JVM writes one only for
      a fault on its own threads; none means the fault was on a native
      thread it does not watch. Now: the JVM is pointed at the instance's
      crash-reports for its file (-XX:ErrorFile, folder made first), and
      when there is none after a 0xC0000005 the crash window shows Windows'
      own record (Application log, event 1000, matched by process id),
      which names the faulting module. Cause still unknown until that is
      seen.
- [x] **Edit modal uses yet another tab strip, with no animation: use the
      existing animated one.** It (and the Developer creator) use the
      launcher's .tabstrip now, its highlight sliding, and the contents fade
      in as an instance's tabs do.

---

## 0. Round 86

- [x] **Scrollbar still appears when switching instance tabs.** The detail
      pane itself scrolled: fitheight.js gives it overflow auto, and the new
      tab's 4px slide-in poked out of it for a frame. It is overflow hidden.
- [x] **Same mod installed twice (CurseForge + Modrinth).** Installing a jar
      now replaces any other jar with the same mod id; the browser treats a
      same-named project as installed; the Mods tab tags duplicates.
- [x] **Sidebar Modrinth/CurseForge icon has no change animation.** It now
      plays one whenever the provider changes.
- [x] **Install into INSTANCE only showed the tab it was opened from.** Every
      kind that fits the instance (mods, packs, shaders, worlds; mods and
      plugins on servers) is a tab in install mode.
- [x] **"Browse worlds" switched the browser to CurseForge for good.** The
      page-load toggle refresh was saving the provider (the load event was
      passed as "persist"); only a click saves it now.
- [x] **Mod browser: a "Select instance" button.** Picks an instance and
      enters the same install-into mode.
- [x] **Skins page: Minecraft's shadow and name tag under/over the render.**
      Numbers read from 26.3's client code (mc-render-extras.js lists them):
      0.5-block shadow disc at 0.5 x (1 - d^2/256) alpha, tag 2.3 blocks up at
      0.025 per pixel with a 0.25 black background. The frame is zoomed out to
      fit them.
- [x] **Skin card spin: momentum lost on re-hover; a fling stopped dead.** A
      re-hover keeps the spin it has, and any free spin hands over to the
      hover spin when it slows down to it instead of stopping.
- [x] **Cape looked like it was made of the body's material.** Its own lighter,
      less damped spring, with flutter and a twist.
- [x] **Finalize: a button opening install-into instead of the search.** It
      opens the mod browser over the page in a "collect" mode for the chosen
      version and loader: Add/Added put things on the page's list (kept through
      version/loader detours), installed once the instance or server exists.
- [x] **"More settings" is useless now.** Removed.
- [x] **Instance settings are still the old creator; modernize it with every
      option; same creator and editor for servers.** instance-settings.js:
      the creator's last page with tabs: General (icon, name, version and
      loader as chips opening the creator's pages, loader version, keep on
      newest), Java (JVM args, memory), and Shared config / Developer /
      Modpack where they apply. Servers open the same editor (kind as a chip,
      Java args, the jar for one that runs its own); the server creator got
      "Your own jar", the one thing only the old form could make.
- [x] **Launcher plugins, with docs.** backend/plugins.js, docs/plugins.md,
      two examples in docs/plugin-examples. A plugin is a folder: CSS for every
      page, and/or a script adding "updaters" (options on instances/servers,
      in their settings and on the creator's last page, run each start / at
      startup / daily / every N hours / at a time). The script runs in a
      sandboxed hidden window: no Node, its own requests all cancelled, reads
      only https from hosts its plugin.json lists, and can only return
      { version, loader, loaderVersion }, each checked, which the launcher
      carries out itself. Tested in Electron (tests/plugins-test.mjs).

---

## 0. Round 85

- [x] **Preset options: Cancel and Back did the same thing.** Every step now
      has one layout: Back (or Cancel on a first page) on the left, the rest
      on the right; a step with Back has no Cancel.
- [x] **Modded -> From another launcher -> Back went to the four cards.** Its
      Back (and Import a file's) was "reopen the chooser"; it reopens Modded.
- [x] **Button positions inconsistent; Custom's Back in the middle, "Select a
      snapshot" in Back's place.** The snapshot button took the left slot
      with its own auto margin. Same one layout as above.
- [x] **Modpack-or-mod search sorted oddly and showed one mod twice.** It
      listed every modpack before any mod; now one list by downloads. A
      project on both sites under the same name is one row (from Modrinth,
      both download counts).
- [x] **Last page: auto-update for the newest release/snapshot, and an install
      section.** Shown when the picked version is the newest; adds mods,
      resource packs and shaders for that version/loader, installed after.
- [x] **Scrollbar flashes when switching instance tabs.** Every switch cleared
      the height fitheight.js sets on the tab content.
- [x] **Blur gave the Files tab a background it lacks without blur.** It now
      has the background either way; blur only blurs it.
- [x] **Hovered tab shows the selected colour.** The blanket button hover rule
      outranked the tab strip's (the selector in its :not() counts).
- [x] **Buttons under the tabs inconsistent (Logs none, Files different).** One
      style everywhere, lighter than the page; Logs got a bar.
- [x] **Empty tabs inconsistent.** One note, same style, on every list tab.
- [ ] **Icon change reloads every desktop icon.** Left as it is, measured:
      the taskbar keeps its own copy of the launcher's icon and only the
      "associations changed" broadcast makes it re-read it (5/5, pinned and
      not). Everything narrower, on the installed build, five changes each:
      naming the changed shortcuts 0/5; + ie4uinit 0/5; renewing the old
      icon's slot in the shell's image cache 0/5 (it ran, slot 50); naming
      their folders 0/5; re-creating the Start-menu/desktop shortcuts 3/5
      unpinned, 0/5 pinned. Open if another way turns up.
- [x] **e4mc/our-address switch button moves when clicked.** It sat after
      addresses of different lengths; the slot is now as wide as the longest.
- [x] **e4mc under our name: why SRV pings in the launcher but not in game.**
      Measured (.github/workflows/e4mc-test.yml): Minecraft 26.3, after
      following an SRV record, sends the target with a trailing dot
      ("x.e4mc.link."); e4mc refuses that with "Unknown server" and accepts
      the exact name. CNAME/A send our name, unknown to e4mc. The launcher's
      ping stripped the dot, so it showed a MOTD the game never gets; it now
      pings as the game does. No DNS record can work until e4mc ignores the
      trailing dot (one line in quiclime's normalized_address).
- [x] **"Just use e4mc's address; no account or name for it until further
      notice."** e4mc shares give out e4mc's own address and make no DNS
      record. Both share dialogs skip the account and name (and the premium
      account check) when sharing goes over e4mc, and share at once when the
      port is known. The "e4mc and our names" setting is gone.
- [x] **Relay: "doesn't exist" for a name that was used; old logo.** Names made
      as DNS records were never remembered; now they are, and anything under
      a known owner's name reads "offline". Icon redrawn from the current logo.

---

## 0. Round 84

- [x] **Instance Servers tab: "cloudOn is not defined".** A stray second copy
      of the Worlds tab's cloud block had been left inside the Servers tab's
      renderer, reading variables only the Worlds tab has. Removed.
- [x] **Sharing dialog.** The domain dropdown took the subdomain box's room:
      the box now keeps a minimum width and the dropdown sizes to its text.
      The address list is a switch button beside the address, not a
      dropdown. The dialog starts on the selected account, not the first.
- [ ] **Copy uses redstonemc.net even with another domain chosen.** Not
      reproduced: both copy buttons copy the address the relay answers with,
      which is built from the chosen domain. Needs: which dialog's copy, and
      what the banner showed at the time.
- [x] **e4mc custom names (A/CNAME/SRV, the TXT record).** Read e4mc's
      server (quiclime): it routes only by its own generated names, and the
      TXT/"dialtone" records serve its own names only. A CNAME or A record
      sends the game our name, which e4mc answers "Unknown server"; SRV works
      only where the client keeps e4mc's name. Default mode is now None; the
      relay logs what public DNS answers after making a record.
- [x] **Renamed premium account kept its old name.** The refresh never
      compared the profile name it got back; it does now and saves the change.
- [x] **Dev projects.**
      - Project icon missing from the icon picker: it lives in the project's
        sources, not the mods folder; the picker has a "This project" section.
      - Enter in the clone form now clones (repository or branch box).
      - Dev instances died when the launcher quit: Gradle wrote into pipes
        the launcher owned, so quitting broke its output and it cancelled the
        build, game included. It is detached now and writes to a log file the
        launcher tails.
      - Deleting a dev instance asks: instance only, also its run folder, or
        the whole project (both to the Recycle Bin).
      - One "Dev" creator with Project | Dev mod tabs, each from this computer
        or cloned from Git. A dev mod made there is an instance on the
        project's version and loader with the mod added (built if needed).
      - Dev mods: clone from Git when adding one; a Git button on a dev mod
        whose sources are a repository (branches, fetch, pull, then rebuild).
- [x] **Fabric API shown as missing for a Fabric project instance.** The
      project run already provides it; the dependency popup is told so.
- [x] **CurseForge into an instance:** no dependency popup and no install
      from the "install into" page — now installs, with the same popup.
      CurseForge worlds are browsable and installable into an instance.
- [x] **Mod browser:** cards stay until the other source has loaded, with the
      provider icon animating; back returns to the page you were on; page
      changes animate; a pager at the bottom too; details opened from a
      creator's page install properly; opened from an instance's Mods tab,
      what is already installed shows as installed.
- [x] **New-instance creator reworked:** Preset, Modded, Custom and Dev as
      cards like the version picker. Presets are
      `frontend/assets/presets/presets.json` (Modrinth modpack slug or mrpack
      URL, icon, description, switches matched by file-name prefix, and
      optionally a switch per mod); switched-off files are left out of the
      install, and the chosen name and icon are used. Modded is the search
      with "Import a file" and "From another launcher" beside it.
      Shipped presets: Performance (Fabulously Optimized), Redstoner
      (Technically Enhanced), PvP (ukupvp).
- [x] **Taskbar icon only updates on quit.** Deferring the Start-menu and
      pinned shortcuts to quit was a workaround, not a fix. Measured on
      Windows 11 with the installed build (`.github/workflows/icon-test.yml`:
      builds the installer, installs it silently, starts the installed exe,
      five icon changes in a row, taskbar photographed after each): the
      installed launcher's button is drawn from its Start-menu / pinned
      shortcut (same app id), not the window icon, so it changed 0 of 5
      times. Rewriting every shortcut on each change, with the icon cache
      refreshed, changed it 5 of 5 times, pinned and not, and it stays right
      after quit and relaunch. A per-window relaunch icon changed nothing.
      The "rewriting live latches the button" theory did not hold.
---

## 0. Round 83

- [x] **Java, libraries and Mojang's in-place fixes must update themselves.**
      - *Java:* a runtime the launcher downloaded was kept at whatever patch
        it was fetched at, for ever. Each now records its Adoptium release; a
        minute after start and daily the launcher checks for a newer build of
        the same major version and swaps it in (unpacked beside, renamed into
        place; a runtime a running game holds is left for the next check).
        The launcher's own, kept-updated Java is now preferred over one found
        on the computer, which it cannot update; that is the fallback (and a
        Java path set in Settings still comes first).
      - *Version details and libraries:* a version's JSON was downloaded once
        and trusted for ever, so a version Mojang republished with patched
        libraries (as for Log4Shell) was never picked up. Every launch now
        compares the saved copy with the SHA-1 in Mojang's version list; if
        Mojang changed it, the new one is fetched and every file is checked
        that launch even with "Verify game files" off. Saved byte for byte
        now, so a copy the old code re-formatted is not mistaken for an update.
        The game jar is checked by SHA-1, not only size, when files are being
        checked. Offline, the saved copy is used.
      - Not done: Linux/macOS Java downloads are .tar.gz and the unpacker only
        handles .zip (pre-existing).

---

## 0. Round 82

- [x] **e4mc shares: DNS only, never re-relayed, and a choice of record to test.**
      The relay no longer forwards anybody: the forwarding branch, its map and
      the handshake rewrite are gone. A name of ours reaches an e4mc share only
      by a DNS record, and which kind is a setting (Settings -> Advanced, "e4mc
      and our names", admins): SRV, CNAME, A (e4mc's current IP), or none
      (e4mc's address). The relay clears whatever was on the name and makes
      the one asked for, and logs which. e4mc's own address is offered beside
      ours in the banner either way. Whether a mode lets players in depends on
      the name the client then puts in its handshake -- that is what this is
      for testing.

---

## 0. Round 81

- [x] **Our name for an e4mc share gives e4mc's "not found".** The SRV record
      from Round 78 was the cause: a Minecraft client that follows one puts the
      target in its handshake as DNS spells it, with the trailing dot, and
      e4mc looks names up exactly. Removed; the relay forwards (which rewrites
      the handshake to the exact name) and clears any SRV it made earlier. It
      also ignores a trailing dot on a handshake it receives.
- [x] **Show e4mc's own address too.** Shared over e4mc under our name, the
      address in both banners is a dropdown of the two; Copy copies the one
      picked.
- [x] **Verify the domain dropdown.** Checked on the real pages with a stubbed
      admin answer: two domains show it and picking one changes the address;
      one domain, or not an admin, shows none. It needs the relay to report the
      account as an admin and more than one zone.

---

## 0. Round 80

- [x] **The taskbar icon is a blank page.** The pinned shortcut pointed at an
      .ico the launcher had deleted: after rewriting the shortcuts it swept
      away every older icon of its own, including ones that shortcuts it did
      not rewrite (target not this exe) still pointed at -- though the code's
      own comment said it would not. The sweep now keeps every icon a shortcut
      still points at, a shortcut whose icon of ours is missing is pointed at
      the current one whatever it starts, and a few seconds after start the
      launcher repairs any such shortcut on its own (logged to
      `<data>/logs/icon.log`). Not tried on Windows from here.
- [x] **The relay log fills with scanners' HTTPS requests.** Web requests to
      the control port are dropped without a line; anything else unknown is
      logged once an hour per address.

---

## 0. Round 79

- [x] **The admin panel's relay settings have no box to type in.** The form
      was defined with `fields`, which the panel does not read; it uses
      `inputs` and `with` now. Secrets get a password box.
- [x] **Admins cannot pick another of the relay's domains when sharing.** Both
      share dialogs had the domain fixed. An admin now gets a dropdown of the
      domains the relay manages -- only when there is more than one -- and an
      e4mc share honours it too (the relay's alias code always used its own
      domain; it now accepts another of its zones from an admin only).

---

## 0. Round 78

- [x] **An e4mc share under our name is relayed twice.** Forwarding (Round 73)
      sends every byte through our relay and then e4mc's. With a Cloudflare
      token the relay now also makes an SRV record for the name pointing at
      e4mc's name: a Minecraft client follows it, connects straight to e4mc
      and puts e4mc's name in its handshake (a CNAME keeps the typed name,
      which is why that never worked). The forward stays as the fallback,
      for no token or a client that ignores SRV. The relay's log says which
      one a share got.
- [x] **"[control frame] oversized frame" in the relay log.** A connection
      that finished TLS and then did not speak the launcher's protocol --
      an HTTPS web request or a port scanner. Still dropped; the log now
      says who and what it sent.

---

## 0. Round 77

- [x] **A setting to skip verifying game files.** Settings -> Advanced, "Verify
      game files before launching", on by default. Off, files already on disk
      are used as they are instead of being hashed against Mojang's checksums
      (files downloaded during the launch are still checked as they arrive).
      The tooltip says it launches faster but the game might crash on a file
      that was not verified. Measured with the real launch worker on an
      installed Fabric 1.21.1 with nothing remembered: 38 s on, 2 s off.

---

## 0. Round 76

- [x] **Remove the server resource pack checksum sweep.** Before every launch
      the launcher hashed each file in the game's `downloads` folder and
      deleted any whose contents did not match its name. That was a fix for a
      problem that was never shown to exist, and it threw away packs that
      worked. Removed with its test (`tests/packcache-test.mjs`); the game's
      downloaded packs are left alone.

---

## 0. Round 75

- [x] **Remove every crash explanation that could be made up.** Not filtered
      further -- removed. Gone: the table of what each exit code "means"
      (access violation, "killed -- out of memory, most likely", and the rest),
      the four guesses read off patterns in the log (a server's resource pack,
      a pack for another version, a file with a bad hash, NeoForge's error
      window), and the "It fell over in: ..." line summarised from Java's crash
      file. Each was a plausible story rather than something the log
      established, and the server-pack one was blamed in a single-player world.
      The crash window now shows the exit code and what the game and Java
      actually wrote, in full.

---

## 0. Round 74

- [x] **e4mc sharing: "This relay has no DNS credentials", and the relay logs
      nothing.** The relay was asked, and refused before it reached the
      forwarding added in Round 73: the Cloudflare check still came first,
      though forwarding needs no DNS at all. Taken out. Every name request is
      now in the relay's log (refusals too), and the relay says at start
      whether it has a Cloudflare token and where from (a token exported in a
      shell is not one a systemd service sees). The test runs the real
      handleAlias with no token at all.
- [x] **A crash says "a server's packs are checked for that when the launcher
      merges them" when no server was involved.** The hints read "Missing
      block model" and unreadable blockstates as a server's pack. They only
      say "server" now when the log names a server pack (the game files those
      under server/); otherwise it is a mod or a resource pack of your own.

---

## 0. Round 73

- [x] **Sharing over e4mc shows e4mc's address, not the redstonemc one.** Two
      faults. Our name was a DNS CNAME to e4mc, which could only be made with
      Cloudflare credentials on the relay -- without them the launcher quietly
      showed e4mc's name -- and could never have carried a player anyway: a
      Minecraft client puts the address it typed in its handshake and e4mc
      routes by that, so a player who typed our name reached e4mc asking for a
      world it did not know. Now our name resolves to our relay like every
      other, and the relay sends those players on to e4mc with the handshake
      rewritten to e4mc's name (Forge tag kept). No DNS credentials needed.
      Only e4mc's names may be forwarded to, except by an admin, so the relay
      is not an open proxy. When it still falls back to e4mc's name, both pages
      say why. Needs the relay redeployed. `tests/relay-forward-test.mjs`.
- [~] **The taskbar icon updated on closing the first time, then not again.**
      The quit-time pass now also sends "associations changed", which makes
      Explorer drop every cached icon (ie4uinit evidently reached the
      taskbar's copy once), and has 25 s instead of 8 to finish. Every step,
      including whether the quit pass ran at all, is written to
      `<data>/logs/icon.log`. Not tried on Windows from here.

---

## 0. Round 72

- [x] **The icon's Corners slider should work with "Same as the launcher" on.**
      Always movable now; moving it turns "Same as the launcher" off.
- [x] **The icon preview is itself rounded, so the icon's corners are hard to
      judge.** The icon sits inside a larger padded frame, scaled smoothly, so
      its own corners are what you see.
- [~] **The taskbar icon still changes only the first time.** Every change sets
      the window's icon at once (which is the change that showed), then
      rewrote the shortcuts and told Explorer. The best fit for "first time
      only, per session" is that being told the Start menu or pinned shortcut
      changed makes the running button show that shortcut's cached icon from
      then on, ignoring the window's. So while running only the desktop
      shortcut is rewritten; the Start menu and pinned ones are brought up to
      date as the launcher closes. Not tried on Windows from here.
- [x] **Leaving a spinning skin card gives the same burst as catching one.**
      The kick fired on any sharp change of speed, and a card easing home as
      the pointer leaves is one. It now fires only on a catch (a grab of the
      render), within a quarter of a second of it.
- [x] **An "undefined" skin entry, again: make it impossible.** "Holds a
      picture" meant "a string over 32 characters", and
      'data:image/png;base64,' + a picture that never arrived is the text
      "data:image/png;base64,undefined" -- which passes. A skin must now be an
      actual PNG; a name or id that is the word "undefined"/"null" counts as
      missing. Checked when a skin is added, whenever the library is saved
      (whoever saves it, sync included), on load, and in every list handed to
      a page -- not only on load, which missed anything made during a session.
      `tests/skin-records-test.mjs`.

---

## 0. Round 71

- [x] **Blur settings should sync.** They went with Settings already, but the
      look travels between computers as a saved theme, and a theme did not
      carry the blur. It does now ("the blur" in what a saved theme carries, on
      by default).
- [x] **Changing themes resets the blur.** Applying a theme broadcast only the
      theme's own fields, and every page drew itself (and cached itself for the
      next page) from that as though it were all the settings -- so whatever a
      theme does not carry, the blur first, was switched off. The full settings
      are sent now.
- [x] **Blur puts a blurred band behind the instances and servers top row.**
      The search-blur rule listed the whole row (+, search, loader, filters),
      not just the search box.
- [~] **The taskbar icon changes only the first time.** Two shortcut rewrites
      could overlap, and whichever finished last deleted the .ico the
      shortcuts had just been pointed at; they run one at a time now, newest
      wins. The icon cache is refreshed after every rewrite, not only for a
      pinned shortcut, and the log says what each step did. Not tried on
      Windows from here.
- [x] **The icon needs its own corner rounding, and the launcher's at its
      roundest should be a circle.** A "Corners" slider by the icon (square to
      circle) with "Same as the launcher"; following the launcher, 25 px is
      now a circle rather than a rounded square.
- [x] **A spinning render stopped by a click holds its arms still.** A grab
      did not tell the limbs the figure had stopped: they kept the old speed
      for 120 ms and then faded. Now they are told at once, and a sudden stop
      (or start) gives the trailing parts the momentum they had, so the arms
      swing on past where they hang and come back. Jitter in a drag's readings
      does not count as a jolt.
- [x] **An admin panel entry in Advanced, above sharing.** A password field
      that opens the admin panel, for the same accounts that see the sharing
      settings. It was only reachable from the developer console.
- [x] **The sharing settings use the browser's own radio buttons.** They are
      the page's own toggles now, one to a line, still one choice at a time.

---

## 0. Round 70

- [x] **An instance made from a mod still comes without its dependencies.**
      That path (the chooser's "A modpack or a mod", in `instances.html`)
      relied on the download quietly fetching the required ones, which was
      taken out in Round 69 when the project pages got the popup -- so it lost
      them. It now offers the same popup once the mod is in.
- [x] **The first launch of a new instance sits silent after "Using Java
      version".** Not the downloads (Round 70 guessed that, wrongly). The
      natives step takes a lock file in `<instance>/natives/`, which does not
      exist yet on a fresh instance: the write failed with "no such file", the
      lock looked stale because there was no file to look at, and it went round
      for the whole two-minute wait before carrying on without it. Measured
      with the real worker: 120 s of silence on a fresh Fabric instance with
      every asset present, 0.6 s after making the folder first. The lock also
      stops waiting on any error other than "somebody holds it". (The download
      gate went from 8 to 24 at the same time, and the log now says what each
      stage checked and fetched; both are kept.)
- [x] **"From another launcher" shows two blurs while it changes.** The
      chooser's backdrop went away as the import step brought its own, so for
      the length of the fade there were two. The import step now sits on the
      chooser's backdrop.
- [x] **The old creation form still has an Import tab.** Hidden when creating
      (it is "A modpack file" in the chooser now); kept for a modpack instance's
      settings, where it holds "Update modpack".
- [x] **The Worlds tab shows only "Loading" while synced worlds load.** The
      list, the buttons and the worlds on this computer are drawn at once; what
      the Drive says is filled in when it comes.
- [x] **The taskbar icon does not change.** A launcher started from a pinned
      taskbar shortcut draws its button from that shortcut, and the taskbar keeps
      its picture in the icon cache even after the shortcut is rewritten.
      `ie4uinit -show` refreshes it when a pinned shortcut was changed, and the
      window icon is handed over at the sizes Windows draws it at. Not tried on
      Windows from here.
- [x] **A colour or gradient background makes the icon darker than it is.**
      Those colours were shifted the way a theme colour is (as a difference from
      the colour the artwork was drawn for), which put them as much darker as
      the artwork is. They are drawn as themselves now.
- [x] **The icon's corners should follow "Corner rounding".** The backing is a
      full square; the icon is now rounded by the setting (0 square, 25 the
      roundness of a system app icon), unless a framed picture set its own.
- [x] **The top of the sidebar has the toolbar's shadow on it.** The shadow
      was the toolbar's box-shadow, which ran over the sidebar; it is drawn over
      the page only.

---

## 0. Round 69

- [x] **Installing a mod from its own page offers its dependencies the same
      way as from an instance.** The instance mod browser asked; the Modrinth
      and CurseForge project pages either skipped them or installed the
      required ones silently. One popup now (`frontend/dep-prompt.js`) for all
      of them: required ticked, optional not, already-installed shown.
- [x] **Synced accounts open on a fresh computer with only Google signed in.**
      The relay's half of the key was derived from the Minecraft account, so a
      new computer had nothing to ask for it with. Now it is derived from the
      Google account: the launcher shows the relay a Google ID token (the
      `openid` scope, which grants no Drive access), the relay has Google
      confirm it was issued to this launcher and derives the half from the
      account id. Files sealed the old way still open with the Minecraft-tied
      half and are sealed again on the next sync; the manifest records which
      key a file uses so unchanged ones are found too. Needs the relay
      redeployed, and computers signed in to Google before this need to sign
      in once more to get the `openid` grant.
- [x] **The launcher's GitHub CLI starts from the computer's gh sign-in.** Read
      once with `gh auth token` from the system gh and logged into the
      launcher's own config; once only, so signing out here sticks.
- [x] **Does building without the Windows SDK break Discord presence?** No:
      discord-rpc uses Electron's own protocol registration inside Electron and
      only needs `register-scheme` outside it; presence itself is Discord's IPC
      socket.

---

## 0. Round 68

- [x] **`npm run buildWin` fails: Windows SDK 10.0.26100 not found, building
      register-scheme.** — *electron-builder recompiled native modules for
      Electron, and discord-rpc's optional register-scheme needs that SDK.
      The launcher never uses it, and sharp ships binaries that run in
      Electron as they are, so the rebuild step is switched off
      (build.npmRebuild false).*
- [x] **The app icon changes once and then never; your colour, pictures,
      presets and the launcher's own icon do not apply; the taskbar never
      changes.** — *In a build the launcher's files are inside app.asar, and
      sharp opens files with native code that cannot see into it: every icon
      built from the icon's layer files failed in a build, and only a bare
      picture (passed as bytes) worked. sharp now goes through
      backend/sharp-asar.js, which reads such paths with Electron's fs. The
      per-window taskbar relaunch icon added in Round 67 is gone (it held the
      button to one picture); a colour change redraws the icon as it is set
      instead of resetting it, and a theme that does not say the background
      shows through the icon means it does not.*
- [x] **A new instance made from a mod does not get the mod's dependencies,
      and crashes.** — *The Modrinth and CurseForge project pages downloaded
      the mod alone. Required dependencies (and theirs) now come with it, for
      that game version and loader, skipping any the folder already has under
      any file name. Into an existing instance and a server as well.*
- [x] **The skins page loads for ever until the account is switched.** —
      *Mojang's requests had no time limit, and a failed sign-in refresh
      threw to a page that was not catching it. Time limits, the refresh
      failing softly, and the page coming up with what it has.*
- [x] **Accounts page: a friends panel with no account; signing in does not
      change the friends face or the sidebar.** — *Account changes were
      answered with event.reply, which never reached the shell's sidebar. They
      go everywhere now, the accounts page follows the selected account, and
      the friends panel is hidden with no account.*
- [x] **Cloud syncing: needs a Microsoft account; a fresh launcher does not
      take what is in the Drive; skins always conflict and never sync; the
      switches flip back for a moment.** — *Skins were not counted as a
      single item, so they were filed under one name and looked for under
      another -- never found, every push refused. Fixed, with the merge
      keeping the incoming order so two computers stop swapping. The relay
      now says which Google client to use before any account is proved
      (needs the relay redeployed), so only the accounts file's key needs a
      Microsoft account. A launcher syncing nothing switches on and brings
      down everything the Drive has when it signs in. Only the newest redraw
      of the section is applied.*
- [x] **GitHub: the launcher's own gh, its own saved sign-in, used only for
      the launcher's Git, with the code and link shown.** — *A gh of the
      launcher's own is fetched when there is none; it runs with the
      launcher's own config folder, keeps the token there rather than in the
      shared keyring, and no longer runs gh auth setup-git.*
- [x] **The update download shows no progress.** — *A percentage, as it
      downloads.*
- [x] **The block chooser jitters while loading.** — *A fixed height, the
      picker scrolling inside it.*
- [x] **The mod browser's icon does not change at once between Modrinth and
      CurseForge.** — *The page redrew only its own hidden copy of the
      sidebar; the shell's is told directly and by the storage event.*
- [x] **Home: resizing into a gap above, placing a new segment, confusing
      sizes, contents that scroll, a slow skin render.** — *Resize limits come
      from the segment's current size; a new segment follows the pointer
      until clicked down; one size system (width %, height in rows, one
      inside size, seconds for times) with units shown; what does not fit is
      drawn smaller down to 55% instead of scrolling; the render follows a
      resize as it happens.*

## 0. Round 67

- [x] **Things that worked in development do not in a built launcher:
      assets/template.png and assets/rick.png not found.** — *Both were moved
      into assets/skins/ and three references were not; a development copy
      with old files still lying at the old place hid it. Pointed at the new
      place, and a test now checks every assets/ path the frontend names
      against what the repository actually has.*
- [~] **"data:image/png;base64,undefined" errors.** — *A skin preview built
      from a skin whose picture never arrived (it came with Mojang
      rate-limiting). Which caller sent it could not be told from the code;
      a preview with no picture is now refused and left out rather than
      loaded, and a cached "create" preview with no picture is not used.*
- [x] **The taskbar icon never changes in a built launcher.** — *An
      installed launcher's taskbar button is drawn from its shortcut -- the
      pinned one or the Start menu one -- and the pinned shortcut, in
      Quick Launch\User Pinned\TaskBar, was not among the ones rewritten.
      It is now (and Start menu folders too), each window also gets the icon
      as its taskbar relaunch icon, and the window starts with the icon the
      launcher last drew. Its starting icon also pointed outside the app
      (resources/frontend, which a build does not have).*
- [~] **Run from source, changing the theme or icon changed the INSTALLED
      launcher's icon, and the taskbar button updated only sometimes.** —
      *Shortcuts were picked by name alone, so a run from the source folder
      rewrote the installed launcher's pinned and Start menu shortcuts. Only
      a shortcut whose target is the running program is changed now (from
      source that is Electron, which has none). The per-window relaunch icon
      is set only in a built launcher -- from source it gave Windows a second,
      cached picture to show -- and Explorer is told to drop its cached icons
      after a shortcut changes. Not tried on Windows yet.*
- [~] **Every desktop icon reloads on a theme change, and the launcher's
      icon is not even among the ones that change.** — *Telling Explorer to
      drop its cached icons (SHCNE_ASSOCCHANGED) reloads all of them, and it
      was sent even when no shortcut had changed, as from source. Gone: only
      the shortcuts actually changed are refreshed, one at a time, and with
      none changed nothing is said. Each change already uses a newly named
      .ico, which is what gets past the cache.*

## 0. Round 66

- [~] **The home page sometimes left empty, with "Attempted to get the
      'ipcNative' object but it was missing" in the console.** — *Not
      reproduced here (four clean starts). The message means a message
      reached the page frame when it had no Electron in it, and a page that
      comes up without Node fails on its first line -- every page starts with
      require('electron') -- which is an empty page. The shell now checks each
      page as it loads and loads one without Node again (twice at most), and
      broadcasts only go to frames showing one of the launcher's own pages,
      so a frame between pages does not log it. Reopen if it still happens.*
- [x] **The Female Gender Mod easter egg is hard to see: the renders have no
      shading.** — *skinview3d lit every face almost equally (a strong
      ambient light and a faint one at the camera). Every player render now
      has the game's lighting instead -- ambient 0.4 and two lights of 0.6
      from above-front and above-behind -- so tops, fronts, sides and
      undersides differ, and the shapes stand out (viewer-light.js).*
- [x] **The shaded renders are too dark next to the unshaded ones; shaded
      but as bright.** — *The game's lights give a face turned to the viewer
      74% of full, so at skinview3d's old brightness everything was dimmed.
      The lights are scaled up until that face is as bright as before; sides
      and undersides keep the game's proportions below it. A render's average
      brightness is now within a few percent of the unshaded one.*
- [x] **A skin render held still and then let go still flings.** — *The
      speed at release was the turn between the last two pointer events,
      however long ago they were. It is now how far it turned in the last
      80ms before letting go, so a pointer that had stopped gives nothing.*
- [x] **A faster or longer drag does not spin it any faster.** — *A turn per
      pointer event is not a speed (a fast mouse sends more, smaller ones),
      and the cap was low enough that a quick flick reached it at once. The
      speed is measured over time now and the cap is a bit over twice what
      it was.*
- [x] **Changing pages does not fade the loading screen in.** — *It was made
      instant on purpose, because a page changes straight after raising it
      and that showed through a half-faded curtain. A page change through the
      sidebar now fades it in and loads the new page only once it is fully
      over the old one; a page raising it for a change of its own still gets
      it at once.*

## 0. Round 65

- [x] **Easter egg: the Female Gender Mod on the player renders.** — *When an
      instance with Wildfire's Female Gender Mod in it is running or ran in
      the last ten minutes, the renders of your account (home page, skins
      page -- its big render, the cards and their hover spin -- and the
      accounts page) wear what the mod is set to in that instance. The mod's
      file is read from the instance's config/FemaleGenderMod/<uuid>.json
      (or the older config/WildfireGender), in both shapes it has written,
      for the account's Microsoft uuid or the one the game gives an offline
      name. The drawing is a port of the mod's own: the same two 4x5x3 boxes
      cut from the same part of the skin, its offsets, tilt, cleavage,
      jacket layer and breathing, and its physics at 20 ticks a second --
      turning the figure, or dragging it round, is the body turning; the
      legs' swing is the walk; a fast arm is a swing. A still shows it at
      rest. While it is showing, Settings has a Female Gender Mod section:
      keep it on for good (from the last settings seen), turn it off for
      good, or only after playing. The skin editor is left alone: its
      render is for painting on.*
- [x] **Accounts page: picking an account does not light it up.** — *The
      selected row's colour is a gradient, which cannot be transitioned, so
      it switched on in a frame. It is drawn on a layer behind the row that
      fades in and out.*
- [x] **The selected account's face is brighter than the rest.** — *A
      brightness(1.2) filter on the selected row's picture. Gone.*
- [x] **The account's face in the sidebar and in the friends section change
      instantly.** — *A face that changes to someone else's fades across now
      (playerhead.js), and the sidebar changes its face and name in place
      rather than rebuilding the entry, so there is a face to fade from.*
- [x] **Leaving the launcher and coming back rebuilds the open instance.** —
      *Coming back after half a minute, or after the game had run, re-opened
      the instance's tab whether or not anything had changed. What its tabs
      show from disk is now summarised when the window is left and again on
      return, and only a difference rebuilds anything.*

## 0. Round 64

- [x] **Skin cards: stretched while hovered, and not filling the card when
      not.** — *The cards were widened to share out the row, but a rule still
      capped any picture in a card at the old 144px. The 3D still's holder
      took the card's full width, so the still sat narrower than it with
      space at the sides, and the hover viewer drew at the holder's size into
      a canvas capped at 144px wide but the holder's full height -- squeezed
      and stretched tall. The 3D render is exempt from the cap and fills the
      card at the model's own proportions, hovered or not.*
- [x] **A deleted mod project's instance could not be cloned again: "there
      is already something there".** — *Deleting the instance leaves the
      project folder, which is the clone. Cloning refused any folder with
      anything in it. A folder that already holds a clone of the same
      repository (https, ssh or owner/name, however it is written) is now used
      as it is, and the dialog says so before Clone is pressed; a folder
      holding something else is still refused.*
- [x] **"Somewhere else…" blends into the dialog.** — *It was link-styled
      text in the accent colour, which is the dialog's own colour. It is a
      small button now.*
- [x] **Cloud sync: settling something changed in both places shows no sign
      of the click, can be spammed, and the conflict comes back.** — *Nothing
      happened on screen until the sync after it finished, and a second
      click, or the automatic sync arriving at the same moment, ran beside
      the first: it read the Drive before the first had written to it,
      pushed against a version that was no longer the latest and reported
      the conflict again. Syncs and settling now run one at a time, the row's
      buttons are disabled with the one pressed saying what it is doing, the
      row goes once it is settled, and Sync now cannot start a second sync
      while one is going.*
- [x] **Dev mods should be on by default in a mod project's instance.** —
      *They start on for an instance made from a mod project (switching them
      off is remembered), and the setting is shown for one whether or not
      Developer mode is on.*
- [x] **Checking out another branch, or pressing Play, reloads the open
      instance's page.** — *Play writes the instance's last-played time and a
      checkout writes its new version and loader; each was broadcast as "the
      instances changed", and the instances page answered every such
      broadcast by rebuilding the open instance from nothing -- tabs, mod
      list, Git tab -- for one line of its header. When nothing but those
      changed, the line is updated where it is and the page is left alone;
      any other change still rebuilds.*
- [x] **No GitHub OAuth app; show who gh is signed in as.** — *The launcher's
      own device flow and its empty client id are gone: signing in is GitHub
      CLI's `gh auth login` only. Where it is offered, a line says who gh is
      signed in to github.com as (asked of gh each time, so a terminal login
      or logout shows), with "Use NAME" when the launcher does not have that
      sign-in yet, "Sign in with GitHub" when gh is signed out, and a note
      when gh is not installed.*

## 0. Round 63

- [x] **CinemaMod/webdisplays: no version found, read as Forge, no icon.** —
      *NeoForge 1.20.1 is a fork of Forge 47 that kept Forge's file names --
      META-INF/mods.toml, not neoforge.mods.toml -- and its dependency is
      still published as net.neoforged:forge:1.20.1-47.1.65. A mods.toml is
      NeoForge now when the build script names net.neoforged, and that
      dependency, Parchment's mapping version and the mod's own minecraft
      dependency range are all read for the version. It has no icon in the
      tree at all (logoFile is ""), so one is taken from Modrinth -- looked
      up by mod id and used only when the source repository Modrinth records
      is the one the folder was cloned from.*
- [x] **A Credits button in Settings.** — *A dialog with four sections. The
      founders, TGdoesCode and Muavees, by Minecraft uuids looked up once and
      written down, so their heads are drawn and their current names shown
      (falling back to those two). Everyone who has contributed to the
      launcher's repository and to the website's, most lines added first, as
      GitHub's own statistics count it -- bots left out, and the plain
      by-commits list if GitHub has not worked its statistics out yet. And
      everything in credits.json at the root of the launcher's repository,
      fetched from GitHub so a credit can be added without a release: each
      key is a section, a value that is a uuid (with or without dashes) is a
      Minecraft player shown with their head and current name -- the key
      being the fallback name -- and anything else is the credited name as
      written. Kept for a day; a saved GitHub token is used if there is one,
      since sixty unauthenticated requests an hour is easily used up on a
      shared network.*
- [x] **GitHub sign-in the way `gh auth login` does it.** — *The same OAuth
      device flow: a short code shown in the launcher, typed in at
      github.com/login/device. Two ways, in order. The launcher's own OAuth
      app, done directly -- offered once a client id is filled in at
      GITHUB_CLIENT_ID in backend/github-auth.js (registering one is free and
      has no secret). And GitHub CLI where it is installed: `gh auth login
      --web` runs the flow with gh's own app and `gh auth setup-git` makes the
      system Git use it, so every clone and pull works from anywhere. What is
      deliberately not done is borrowing gh's public client id for a flow of
      our own, which would have GitHub ask whether to grant "GitHub CLI"
      access to something that is not GitHub CLI. A test fails if it appears.*
- [x] **Space on the right of the skins list.** — *The columns were exactly
      one card wide, so whatever was left after the last whole card sat
      empty on the right. They share the row now, and the cards widen into
      the remainder with their picture kept centred and the same size. A
      script that sized the Add row to the old fixed columns pushed it past
      the edge once they filled the row; it is left to the grid.*
- [x] **Instances and Servers not clickable on their own page; the bars,
      the account's face, the instance shortcuts and the running list
      reloading on every page change; the loading screen restarting.** —
      *All one fault. sidebar.js runs in the shell as well as in every page,
      and two of its handlers set window.location.href -- which in the shell
      does not change the frame, it replaces the whole shell with a lone
      page. "Add an instance" from anywhere but Instances did it, and so did
      clicking a running instance in the title bar. From then on there was
      no shell, so every page change reloaded everything, for the rest of
      the session. Those go through the shell now, and the main process
      turns any navigation of the window to one of our pages into the shell
      framing it, so the next one cannot either. (Asking for the page you are
      already on was briefly made to do nothing; that was wrong, see below.)*
- [x] **The home page's and the skins page's render show white while the
      loading screen fades.** — *A viewer draws its player from the moment it
      is made, and plain white until the skin's texture has loaded. The canvas
      stays hidden until the first skin it is given is loaded and drawn, and
      the loading screen is held for it if it is still up -- only then, so a
      later redraw does not bring the loading screen back.*
- [x] **An MSIX for the Microsoft Store, built and submitted by the Windows
      workflow, with a full setup guide, and whether MSIX breaks anything.**
      — *scripts/build-msix.mjs packs dist/win-unpacked into an MSIX with
      makeappx from the Windows SDK, after the NSIS build, using the
      identity Partner Center gives out (repository variables). Microsoft's
      Store CLI then submits it, once the submission secrets are set; until
      they are, the steps are skipped. The guide is docs/microsoft-store.md.
      Three things would have broken and are dealt with: the self-updater
      (a Store copy now never updates itself -- running the NSIS installer
      from it would install a second copy), the redstonelauncher:// links
      desktop shortcuts use (a packaged app cannot register a protocol at run
      time, so it is declared in the manifest), and file-write
      virtualization (which would have hidden %APPDATA%\Redstone Launcher
      from Explorer, Java and shortcut icons; turned off, which needs the
      unvirtualizedResources capability approved at certification).*
- [x] **Clicking the button of the page you are on should reload that
      page, not do nothing.** — *It reloads it now, as the button's own page:
      a plain reload kept the address the page had moved to, so Instances
      pressed from inside an instance (instances.html?i=...) reloaded the
      instance instead of going back to the list.*

## 0. Round 62

- [x] **The Google section shows "Sign in with Google" while it is still
      checking.** — *The signed-out state was the page's default, so for the
      second or two it takes to ask Google, somebody already signed in was
      offered a sign-in button. Neither state is shown now until the answer
      is in; meanwhile it says it is checking, with the launcher's loader.*
- [x] **The picker's loader should be the launcher's own.** — *The pistons
      pushing redstone round, from loading.js, instead of a ring.*
- [x] **The picker is slow every time the launcher is reopened, for each
      version.** — *A version no instance had downloaded was read straight
      out of Mojang's jar over the network -- its directory, then each model
      and texture one ranged request at a time -- and only the newest
      release's jar was ever kept on disk, so every launcher start read it
      over the network again. The first look still reads it in place so it
      does not wait for forty megabytes, but the whole jar is fetched in the
      background, checked against Mojang's checksum, and kept; the next start
      reads it from disk. The six most recently used are kept.*
- [x] **Changing a skin does not update the player's head anywhere.** — *The
      heads are drawn from what Mojang last said the account was wearing,
      remembered for hours and, since last round, across restarts -- and a
      skin change made from this launcher never told that memory. Every way
      of changing a skin now asks the account's own profile what it is
      wearing (the session server can lag a minute behind), writes that down
      in place of the old one, and tells every window to redraw its heads.*
- [x] **A dev instance's icon picker does not have the mod project's own
      models.** — *The mod being developed is not a jar in the mods folder;
      Gradle runs it from the source tree. The picker reads the project's
      resources now -- src/main/resources, and wherever the loader's datagen
      writes, in the root and in a multi-loader project's loader folders --
      ahead of everything else. Checked on the uploaded pcmod: its two
      blocks and eight items are listed and draw.*

## 0. Round 61

- [x] **Don't use the skin mirrors.** — *Taken out again. For a player they
      have not already cached they answer with a default skin rather than an
      error, which would then be drawn and remembered as that player, and a
      launcher's worth of lookups is what gets them rate-limiting. What is
      left when Mojang will not answer is the truth rather than a copy of it:
      the skin this launcher already has on disk from the last time Mojang
      did answer, and the account's own profile asked with its own token. A
      test fails if any of the three mirror names comes back into the code.*
- [x] **The modified-pivot animation still turns about the old pivot.** —
      *Because the fix last time was in the wrong place. The pivot was only
      ever applied in playClip, by hanging the part off an extra group, and
      the skins page does not use playClip: it plays everything through the
      conductor, which evaluates a clip with evalClip and writes each part's
      pose directly. So the moved pivot did nothing where anybody could see
      it. It is part of the pose now -- turning about a point Q is turning
      about the origin and moving the origin by shift minus R times shift --
      so the conductor, its blends in and out, and playClip all get it and
      nothing is re-parented. Measured on the real viewer with idle.bored:
      the neck stays at 0,0,0 while the waist turns and the hips swing.*
- [ ] **Why is the Git tab first for mod project instances?** — *Asked, and
      answered in chat rather than changed: it was put first on purpose.
      Waiting on whether it should move.*
- [x] **The blocks, items and mobs picker shows nothing while it loads.** —
      *The first look at a version reads every block, item and mob out of
      the game's own files before anything can be listed, and during that
      the grid was an empty box -- which reads as "there is nothing here".
      The grid itself now shows a spinner while it is empty and loading, and
      after a few seconds says what it is doing and how long it has been at
      it.*
- [x] **Cloud syncing accounts makes duplicates.** — *An account's id is
      `Date.now()` on whichever computer it was added on, so the same
      Microsoft account has a different id on each computer -- and the merge
      matched accounts by id, so every synced account arrived as a second
      copy of itself. It matches by the Minecraft uuid now (an offline
      account by its name), keeps this computer's id for it, and folds
      together copies already made by earlier syncs -- moving the selected
      account and any offline skin over to the one that is kept.*
- [x] **The adjust-the-render dialog changes height as options appear.** —
      *Its sections come and go with the thing in it -- variants, block
      states, parts, a colour -- and it sized itself to them, so it grew and
      shrank as you used it. It has a set height now and only the scrolling
      part inside it changes.*

## 0. Round 60

- [x] **Mojang being down should mean a fallback, not Steve everywhere.** —
      *It answers with an HTML page titled "Service unavailable", sometimes
      with a 200, so a launcher that only asks Mojang has nothing and the
      obvious thing to draw is the default skin. Which is also exactly what
      an account with no custom skin looks like, so it says nothing is wrong
      while every premium account wears Steve.*

      *Four places to ask now, in order. What is already on this disk: the
      picture is kept forever under its texture's hash, so an old mapping
      plus a cached file IS the real skin. Then the account telling the
      launcher about itself -- api.minecraftservices.com is a different
      service on different machines from sessionserver, it is authoritative,
      and it works for exactly the accounts somebody notices going Steve.
      Then three mirrors, which are caches of Mojang and generally still
      hold what it said an hour ago. Then, and only then, a default.*

      *None of them is believed on its word. The launcher was moved off
      minotar and mc-heads once already because when they throttle they
      answer 200 with a stand-in skin, and a fallback that lies is worse
      than one that fails. So every answer must be a PNG of a skin's shape,
      and it is compared against what that mirror serves for a player who
      does not exist -- asked once per mirror and remembered, because a
      mirror's stand-in is its own file and matches neither the nine
      defaults nor the Steve and Alex in the client jar. A stand-in is still
      drawn, because it is the best picture there is, but it is never
      written down as what this player looks like and the real one is asked
      for again when Mojang comes back.*

      *Checked with Mojang made genuinely unreachable: a real player comes
      back as their own skin via minotar, and a uuid nobody has comes back
      as a default marked unsure.*
- [x] **A block's state should be one dropdown per property, not one list of
      every combination.** — *Oak stairs are forty combinations and a door
      sixty-four, offered as one list to find a row in. They are separate
      decisions -- which way it faces, which half, which shape -- so each is
      its own dropdown now, built from the combinations the block really has
      so nothing can be asked for that does not exist. Where a blockstate is
      not a full grid, changing one property lands on the state that has it
      and differs from where you were in as few other ways as possible. A
      property with only one value is not offered, and a blockstate whose
      variants are not property=value keeps the single list.*

## 0. Round 59

- [x] **`ipcNative` missing, and an empty page on the first open.** — *The
      first half is the launcher's own doing and is gone. A frame exists
      before its document does, and the main process sends every broadcast
      to every frame -- so while the first page was still loading, each
      broadcast went to an empty frame as well and the renderer printed
      "Attempted to get the 'ipcNative' object but it was missing". It is
      logged, not thrown, so no try/catch ever saw it. Frames with no
      document in them are skipped now, and the test stands up a window with
      an empty frame in it and fails if the line comes back.*

      *The empty page itself I could not reproduce, so this does not claim
      to know why it happened. What it does is notice: the shell IS the
      window -- the bars are its and everything else is the frame -- so a
      frame that fails to load is the whole launcher looking empty with
      nothing to click. If there is no page in it five seconds in, it is
      asked for again, once.*
- [x] **Every premium account's skin turned into a default.** — *The log
      said it four times: `profile 429`. That is Mojang saying "you asked too
      often", and it was being treated as an answer about the PLAYER -- so
      the launcher drew the default skin, which is also exactly what an
      account with no custom skin looks like, so nothing on screen could say
      which it was. Three things made it happen and all three are fixed.
      Every skin picture was already cached on disk by its texture hash, but
      the mapping from a player to that hash lived only in memory, so every
      start knew nothing and asked about every account at once -- it is
      written down now, and a restart begins knowing what it knew. Nothing
      stopped the same uuid being asked about twice at the same time, and
      the log shows one asked three times -- the same question in flight is
      now one request that everyone waits on, and separate players are
      spaced out instead of going off together. And a 429 keeps whatever was
      known rather than replacing it, waits a minute rather than ten, and
      if there was nothing known the account is remembered, asked about
      again once Mojang will answer, and every window told so the Steve
      turns back into the player.*
- [x] **NeoForge 26.3 logs four lines and then launches for ever.** — *The
      log ends on `[MCLC]: Parsed version from version manifest`, and that is
      precisely where it stops. mclc prints that line BEFORE parsing the
      version JSON, inside the HTTP callback, with nothing around it -- so
      when the parse throws (an empty body, a proxy's error page, a
      truncated response) the throw lands in nothing: the promise is never
      resolved and never REJECTED, and launch() waits on it until the
      launcher is closed. Reproduced against the real mclc here: after three
      seconds the promise has neither settled nor failed, and the last thing
      said is a claim that the thing which just failed had worked.*

      *So the fetch is done by the launcher instead -- with a timeout,
      checked for being JSON, checked for having the parts mclc will reach
      for -- and written where mclc looks first, so its own fragile path is
      never taken. Anything wrong throws with a reason, including the first
      line of whatever did come back. And a watchdog for the next one of
      these: everything in a launch reports as it goes, so four minutes of
      complete silence means something is waiting on something that is not
      coming, and it ends with a reason instead of saying "launching" for
      ever.*

## 0. Round 58

- [x] **A transparent app icon comes out black.** — *`removeAlpha` does not
      flatten a picture onto anything: it drops the alpha channel and leaves
      whatever RGB was under it, which in almost every PNG is 0,0,0. So a
      hole in the picture came out as black -- and opaque black, so nothing
      further down could rescue it. A fill is read as RGBA now and the two
      alphas multiply, so a hole shows through while the picture is still
      cut to the backing's shape.*
- [x] **"A picture" does not update the icon display when a picture is
      chosen.** — *The same fault as the two below: the preview is built by
      the path that failed whenever the mark is off, which for a picture is
      the default, so what the page showed was the icon from before. The
      preview and the icon that is actually written now go through one
      function, so the page cannot show an icon the launcher is not
      wearing -- they were two, and a picture with no mark over it is the
      WHOLE picture in one of them and cut to a circle in the other.*
- [x] **A theme should carry the icon configuration** — *It already saved the
      whole record -- kind, picture, whether it follows the background, the
      mark -- and the one part that did not survive was the framing. A crop
      records WHICH background it is a crop of, by the files in the stack,
      so that changing the background drops a crop of the old one; a theme
      carries its pictures as bytes and writes them out under fresh names,
      so that record never matched and the framing was thrown away by the
      very act of applying the theme it was saved in. It is re-pointed at
      where the theme's own background has just landed.*
- [x] **The crop modal's buttons are half off the bottom.** — *Measured in
      the running launcher: 757 pixels of content in a 676-pixel box, which
      put both buttons below the edge. Scrolling was the way to them in
      theory only -- the square in the middle fills most of the dialog and
      answers the wheel by zooming, so the wheel only worked over the few
      pixels of margin either side. Three things: the buttons are out of the
      scrolling part, the square may shrink instead of pushing them off, and
      every dialog is now bounded by the room it is centred in rather than
      by 85vh -- the overlay starts below the toolbar, so 85vh is taller
      than the space there is. Also the cropper was the one way in that
      never put the stylesheet on the page, so on the settings page it had
      no layout rules at all.*
- [x] **The chosen block's name does not update when a theme with a block
      background is applied.** — *The name, the tile size and the row of
      faces are written when a block is CHOSEN. A theme chooses one without
      anybody clicking, so they kept saying what the last block was, or
      "nothing chosen yet" over a wall that was plainly a block.*
- [x] **With an image background and the gem and cog turned off, the cog is
      still there.** — *Turning the mark off is done by not passing the gem's
      and the cog's files at all. Both were handed to sharp regardless, and
      sharp given `undefined` throws, so the icon was never built: the call
      failed, the old file stayed where it was, and the switch looked like it
      did nothing.*
- [x] **Same for "your colour": turning the gem and cog off does not remove
      them.** — *The same one fault, which is why it was reported twice.*
- [x] **The modified-pivot bbmodel exports still do not have the rotation
      pivot modified.** — *The export was never the problem. `idle.bored`
      carries its own pivots -- the waist at the neck instead of the hips,
      the legs at the floor instead of the hips -- and the difference from
      the baseline came out right: twelve up for the waist, twelve down for
      the legs. What went wrong was a frame later. A waist with a moved
      pivot hangs off the group that moves where it turns, so it is a
      GRANDCHILD of the skin rather than a child; `makeWaist` asked whether
      its parent was the skin, called it gone, and built a second waist --
      on every frame, because the spin layer resets the pose on every one.
      The head, body and arms were moved into each new waist in turn, while
      the first one hung off the pivot group with nothing under it. The rest
      pose is read once and still held that first one, so the clip went on
      writing sixteen keyframes of waist rotation to an orphan: the one bone
      whose pivot had been moved was the one bone that stopped moving at
      all. It asks by ancestry now.*
- [x] **A Git tab on a dev instance whose project folder is a repository.** —
      *First in the strip, not last: for somebody working on a mod, which
      branch they are on is the first thing about the instance. It shows the
      branch or the commit, what is uncommitted, how far ahead or behind,
      the recent commits and the remote; it can pull, fetch, switch branch,
      go back to a commit and change a remote's URL. What it deliberately
      cannot do is lose work -- there is no reset, no clean, no force, no
      commit and no push anywhere in the module, and the test fails the
      build if one appears. A pull is `--ff-only` for the same reason: a
      pull that cannot fast-forward wants a merge or a rebase, and both are
      decisions about somebody's work. A remote branch is checked out as a
      local one tracking it, because checking out `origin/thing` by name
      leaves a detached head that quietly loses anything committed on it.*
- [x] **Add a dev instance from a Git URL, by cloning it.** — *A second
      developer row in the creator. It takes a full address, an ssh one, or
      just `owner/name`; says where it will land before anything happens and
      lets that be changed; reports git's own progress while it runs; and
      ends in exactly the page picking a project off the disk ends in. The
      Git it uses is the one on the PATH by preference -- that is the
      person's own, with their keys, their name on their commits and their
      credential helper -- and on Windows it can fetch MinGit for itself if
      there is none, asked of git-for-windows rather than pinned to a URL
      that goes stale. On Linux and macOS it says to install one instead,
      because there is no portable build worth shipping and both have one a
      package manager away.*

      *Signing in: where the system Git has a credential helper nothing is
      needed and the launcher asks for nothing. Where it does not, it takes
      a GitHub token, kept for github.com alone and never synced -- and
      never on a command line, because argv is readable by anything on the
      machine, so it goes in the environment the way GitHub's own runner
      does it. A "Sign in with GitHub" button is the one thing here I could
      not build: the device flow needs an OAuth application registered to
      this launcher and there is not one. Register one and it is an
      afternoon's work.*
- [x] **And when any of that changes the loader or the Minecraft version, the
      launcher must notice and update what it shows.** — *Every operation
      that can move HEAD ends by reading the project again, and writes down
      what changed: the Minecraft version, the loader, the mod id and the
      run folder. The profile is saved, every window is told, and the tab
      says in words what the project has become rather than leaving somebody
      to find out at the next launch. Checked both ways in the running
      launcher on a repository whose two branches are Fabric 1.21.1 and
      NeoForge 1.20.1: clicking the branch changes the heading above the
      tabs there and then.*

      *One thing found on the way: the instance view clears its detail panel
      and then builds it with several awaits in between, and it is re-run
      from `profiles-updated`, which fires for all sorts of reasons. Two
      runs interleaving each cleared what the other was half-way through
      filling and then both appended their own -- two tab strips, two sets
      of contents. It was always possible; one more await made it happen
      every time. Each render takes a number now and stops if it is no
      longer the newest.*

## 0. Round 57

- [x] **A dev instance waited a long time without showing as launching, then
      said it was already launching.** — *The Gradle path never put anything
      in `launchWorkers`, which is the list `get-launching-instances` reads,
      so for the whole time it spent getting a JDK ready the launcher
      believed nothing was starting: the instance did not light up, and
      pressing Play again was taken as a second launch and answered with
      "This profile is already launching". A stand-in entry goes in before
      any of the slow work now, is swapped for the real child when Gradle
      spawns, and its `kill` cancels the launch rather than doing nothing.
      The wait itself is no longer silent either -- the JDK download reports
      through the same progress and log lines as everything else.*
- [x] **`'gradle.bat' is not recognized`, on a project that has a wrapper.** —
      *The project had `gradle/wrapper/gradle-wrapper.properties` and no
      `gradlew`, no `gradlew.bat` and no `gradle-wrapper.jar` -- which is
      extremely common, because several popular `.gitignore` templates drop
      all three. The launcher looked for the scripts, did not find them, and
      fell through to "gradle" on the PATH, which most people do not have.
      Four ways down now, in order: the wrapper JAR run directly (which is
      all `gradlew` itself does, and needs no shell and no batch file), the
      distribution the properties file NAMES -- downloaded to the launcher's
      own folder if it is not already there -- then the scripts, then a real
      Gradle on the PATH, checked for rather than hoped for. The new
      instance page says which of those will run it before you create it.*
- [x] **And it still gave the project Java 21 when it wanted 25.** — *Two
      separate causes. `javaForMinecraftVersion` compared "26.3" against the
      old version numbers digit by digit, so Minecraft's new numbering came
      out as 1.20-era and answered 21; there is a table for the new scheme
      now, and the version is asked of Mojang's own manifest when that is
      all the project names. And the project's own number was being looked
      for in the wrong files: only the root build script was read, so a
      multi-loader mod -- `common` plus a folder per loader, each with its
      own script -- was read at the one file that says nothing about Java.
      The subprojects are read too now (two levels, skipping `build`, `run`
      and the rest of what a build leaves lying about), a key only a
      subproject sets in `gradle.properties` is found, `JavaVersion.toVersion`
      is understood, and a number the script declares for itself and then
      uses in a way nothing here recognises counts as a last resort. Checked
      against the uploaded project and against the detection in the mod
      build workflow, which is where the subproject and
      `targetJavaVersion` cases came from.*
- [x] **A mod project's icon was not used for the instance or the mod.** —
      *`modProjectInfo` never read one. It reads the mod's own picture out of
      the project's resources now and the new instance page prefills it, so
      the instance wears the icon the mod will have once it is built.*
- [x] **Opening a dev instance's folder opened the launcher's folder.** —
      *Several places still spelled out `<data>/client/<id>` instead of
      asking where the instance's files actually are. There is one function
      that answers that, `instanceRoot`, 43 call sites were moved onto it,
      and a test now fails the build if a new one spells the path out.*
- [x] **Cloud syncing now syncs skins.** — *A switch of its own, next to the
      others. The library merges rather than replaces, so a skin only one
      computer has is kept, and a deletion is recorded as a deletion so it
      travels instead of the skin coming back on the next sync. The skins
      page redraws itself when a sync brings some in. Written down in
      PRIVACY.md, which a test now checks has a bullet for every kind that
      syncs.*
- [x] **The small skin renders teleported their arms when the pointer left.** —
      *The card eased the figure back to facing forward and swapped the still
      picture in the instant the ROTATION was home -- but the arms, legs,
      head and cape are springs hanging off that rotation, and measured in
      the running launcher the right arm was 0.87 radians, fifty degrees, out
      of place at that exact moment. The still picture is the rest pose, so
      the swap was the arms jumping there. The physics says whether it has
      settled now, on a threshold set to what is visible rather than to what
      is measurable, and the card waits for it: 1250ms rather than 2617ms,
      with a cap so nothing waits for ever.*

## 0. Round 56

- [x] **A mod project instance assumed Java 21 and a Gradle on the PATH.** —
      *Three things were wrong at once. The toolchain was only read in its
      literal form, so `JavaLanguageVersion.of(java_version)` -- which is how
      half the templates write it -- was missed and the fallback used
      instead. Nothing checked what the project's OWN Gradle can run on, and
      Gradle refuses a JDK newer than it knows, so a toolchain of 21 on a
      7.x wrapper was a build that stopped before it started. And a project
      that pins `org.gradle.java.home` had ours forced over it. All three
      now: the property is followed up, the answer is brought back to what
      the wrapper's Gradle can run, and a pinned JDK is left alone.*
- [x] **And on Windows it could not run the wrapper at all.** — *`gradlew.bat`
      is a batch file, which Node will not run without a shell -- and
      `shell: true` on Windows pastes the command and its arguments into one
      string and quotes nothing. A project under "My Mods" was a command
      cmd.exe could not find, and `--args=--username Some Name` was three
      arguments. cmd.exe is handed the file and the arguments separately
      now, which Node quotes properly.*
- [x] **A mod project's own icon is the instance's icon.** — *Every loader's
      metadata names one -- `icon` in fabric.mod.json, `logoFile` in the
      toml -- and the file is sitting in src/main/resources while the
      project is being worked on. The instance wears it from the moment it
      is made, and so does its card in the Mods tab.*
- [x] **Opening a dev instance's folder opened the launcher's.** — *Two
      "open folder" paths were still spelling `<data>/client/<id>` out for
      themselves, in the one shape a search for the first spelling does not
      find: `isClient ? 'client' : 'servers'`. The guard looks for that too
      now.*
- [x] **The block picker was a list, not a grid.** — *Its styles are the
      model picker's own and nothing had put them up: the icon picker calls
      `ensureStyle()` itself, and mounting the grid anywhere else got no
      styles at all. It puts its own up now.*
- [x] **And the thumbnails were isometric icons.** — *The picture a wall is
      made of is the one it will BE: straight on from the north, framed by
      the block. For a full cube that comes out as exactly its side texture,
      which is what the old list showed.*
- [x] **Drawn without lighting.** — *The shading table is about a block
      sitting in a world with the sun overhead. A wall of them with every
      top bright and every side at 60% reads as a pile of boxes rather than
      as the material.*
- [x] **The picker jumped in height on every refresh, and the switches sat
      above their words.** — *The grid had a maximum height rather than a
      height, so emptying it collapsed the dialog and refilling it grew it
      again. And the settings page styles checkboxes as switches, half of
      which was leaking into a plain one -- they are told to be plain
      checkboxes inside the picker.*
- [x] **The skin render resized about its own middle.** — *The rule said
      both limits were maxima and only the width was; with the height left
      at its full size, a canvas too big for its segment sat in the middle
      of a tall thin box instead of where the segment's alignment puts it.
      The drawing hugs the same edge the segment does now.*
- [x] **The app icon could not be the background alone, or a picture with the
      mark on it.** — *The section asked the wrong question: it was a choice
      between "the launcher's icon" and "a picture", with a toggle bolted on
      the side. It is two questions now -- what is behind it, and whether the
      gem and the cog are over that -- which is four icons rather than two,
      and four controls in a column rather than five in a row.*
- [x] **The bars' theme lagged behind the page.** — *The settings page paints
      itself as a colour is picked and the bars waited for the save to reach
      the main process and come back, which is a round trip and a 120ms
      settle. They are one frame up in the same process, so they are told
      directly, on the next animation frame.*
- [x] **A brightness slider for every theme.** — *It multiplies the theme's
      own colours rather than putting a filter over the window: a filter
      would dim the picture and the block wall behind the launcher too, and
      would make <html> a containing block, which the fixed bars and the
      fixed background are both built on. The text colour is left where it
      is. 0..100 with the middle meaning the theme as it was picked.*
- [x] **The automatic third colour did not follow a saved theme.** — *A theme
      carries whatever its third colour was when it was saved; while it is
      automatic it has to be worked out again from the pair that just
      arrived.*
- [x] **The icon showed a 4x4 grid of EVERY block.** — *Cutting the tile at
      the size the window draws it is right for a patch of randomly turned
      cells, which is what it was written for, and wrong for a plain tile:
      the backing is a circle a quarter of an inch wide and one block is a
      block. One block fills it unless the tile really is a patch.*
- [x] **A NeoForge 26.3 instance does not start.** — The log ends in a
      NullPointerException inside FML's own error display. *What that means
      is that NeoForge hit a fatal error before the window opened and its
      error window crashed while reporting it, so the reason never reached
      the launcher. Two things were in the way of seeing it: exit code 1 was
      treated as Minecraft's own "stop and restart" and reported nothing at
      all, and nothing read the game's own logs/latest.log, which is where
      FML had written it. Both fixed, with a note saying that
      -Dfml.earlyprogresswindow=false makes the next run print the reason in
      the console.*
      *And then the cause turned up, by reading NeoForge's own installer for
      that build rather than guessing: its version.json asks for six JVM
      arguments -- `-DlibraryDirectory=${library_directory}` among them --
      and the launch command had none of them. Without that one FML cannot
      find the libraries folder at all, which is a fatal error before the
      window opens, which is the error window crashing while reporting it.
      The loader's own JVM arguments are read out of the installer and
      passed now, with the placeholders this end can answer filled in and
      anything else left out rather than passed on with a `${...}` still in
      it. The game args, for the record, were right: NeoForge really does
      ask for `--fml.neoFormVersion 1` on 26.3.*

---

## 0. Round 55

- [x] **Undo and redo of a theme still refreshed the page.** — *The reload was
      how every control came to agree with what had been put back. The
      controls take it in place now, including the plain switches, the RAM
      sliders and the custom CSS box, which the list in `adoptSettings`
      names one by one.*
- [x] **A built-in theme should bring its background.** — *These ten are
      colours and nothing else, so what comes with one is the launcher's own
      panel. It used to leave whatever was behind the launcher exactly as it
      was, so a theme was only ever half applied. With "Match the background
      to the theme" ticked the mode is left alone, because that switch asks
      for the background to BE the theme's colours.*
- [x] **The colour and gradient options should follow the theme too.** —
      *Set to the theme's own shades as it is applied, so picking one of them
      afterwards is this theme rather than the last one's. Colours and
      background go in one save, so one step back takes the whole thing.*
- [x] **The only picture could not be removed.** — *`image` is the mirror of
      whatever is on top of the stack, and an empty list is read as a
      background saved before there were lists and rebuilt FROM that mirror,
      so removing the last one put it straight back.*
- [x] **A strip across the top behind a picture.** — *The launcher's own
      panel was under the stack, so that a fitted picture shows the launcher
      where it does not reach. The panel is the toolbar's colour across the
      top tenth of the window and the toolbar is 38 pixels tall, so the rest
      of that band came out from under the toolbar as a bright strip. The
      dark alone now, which is what every other mode shows.*
- [x] **Any block's any side, not just full blocks.** — *The list was flat
      face textures of full cubes, because a flat texture is all a cube
      needs; a stair or a fence has none, so they were not listed. Anything
      that is not a cube is drawn now, straight on from whichever of the six
      sides is picked, framed by the block rather than by the model in it so
      the pictures tile against each other.*
- [x] **Modded blocks, and resource packs.** — *The launcher's own model
      picker, with a dropdown for whose blocks to show: the game's, an
      instance's mods', or drawn with that instance's resource packs on top.*
- [x] **"Turn the tiles at random" was still a loop.** — *Four cells across,
      and a CSS background repeats -- so what you saw was a pile of four
      blocks tiled, which is what it was. Sixteen now: a thousand pixels of
      wall at the usual size, wider than the window.*
- [x] **The icon showed that pile, shrunken.** — *The whole patch was
      squeezed into 256 pixels, so every block came out a quarter of the size
      it is on the window. It is cut from the patch at the size the window
      draws it at, and tiled where the patch is smaller than the icon.*
- [x] **The blocks menu re-fetched the game's assets every so often.** —
      *The stack cache's ten-minute timeout, which is there so a pack enabled
      or a mod dropped into an instance shows up. A stack with no instance
      behind it is the version's own jar and cannot change, so it is kept --
      and indexing a jar read over the network does not happen again.*

---

## 0. Round 54

- [x] **A cloud sync applied the theme that was applied elsewhere.** — *The
      look went with the settings, so pulling from another computer repainted
      a launcher somebody was looking at without being asked -- and did it
      badly, since the settings arrive as a file written straight into the
      store: the page re-read them and the bars did not, and the desktop icon
      was left as the old theme's. The look is not a preference, it is a
      decision. Saved themes sync as themes; which one is worn is each
      computer's own. What does still arrive is announced, so every window
      takes it at once.*
- [x] **A theme with several pictures kept one.** — *`currentWallpaper()`
      read the top of the stack. It looked right until you moved to another
      theme and back: moving away prunes the copies nothing points at, so the
      pictures the theme had not carried were deleted off disk. Writing the
      test for it turned up a second fault in the same place: every copy was
      named after the millisecond it was written, which is unique when a
      person picks a picture and not at all when a theme writes a whole stack
      in a loop -- so all of them landed on one name and the theme came back
      as the same picture twice. Checked end to end in the running launcher:
      two pictures in, off to another theme, back, two pictures out.*
- [x] **The skin render disappears while the window is being resized.** —
      *skinview3d's setSize is not a cheap call: it resizes the renderer AND
      reallocates both post-processing render targets. Dragging a window's
      edge reports a new size every frame, so that was two full-size buffers
      thrown away and remade per frame. It is done once the size stops
      moving; CSS holds the canvas inside its segment meanwhile. Not
      reproducible here -- a container resizes in one jump -- so this is the
      mechanism removed rather than a fault watched to go away.*
- [x] **Undo after applying a theme only undid the secondary colour.** —
      *The undo stack is filled by save-settings going past and a theme is
      applied by the main process, so nothing went past: what landed on the
      stack was whatever the page saved while it was taking the theme on
      board. Applying a theme is one step now, the icon included.*

---

## 0. Round 53

- [x] **An instance made from a mod project.** — With developer mode on, a new
      instance can be a Gradle mod project: the project's own run folder is
      the instance's game folder, launching it runs the project's `runClient`,
      and the project shows up in the instance's mods. *Nothing here was
      broken; it did not exist. Two things had to be true for it to. The
      first is that an instance's files are somewhere else: forty-three
      places spelt `<data>/client/<id>` out for themselves, and every one of
      them would have read the wrong folder, so they all ask `instanceRoot()`
      now and a test fails the build if a forty-fourth appears. The second is
      that Gradle is the launcher for this kind of instance -- it compiles
      what has changed, works out the classpath and starts the game -- so
      there is no version to download, no loader to install and no Java of
      the game's to choose: the project says which Java it wants and that is
      the one Gradle gets. What the project says about itself (loader,
      Minecraft version, run folder, mod id, Java) is read off the files
      every mod template has, which is what fills the last page of the
      creator in. The account is handed to the game as `--username/--uuid/
      --accessToken` unless the project passes a username of its own, because
      Minecraft refuses an option given twice and would be gone before it
      drew anything. Stopping it kills the process GROUP: the game is
      Gradle's child, and signalling Gradle alone would leave the game
      running with nothing tracking it. A project whose run task will not
      take `--args`, which is how the account is handed over, says so in a
      line and is started again without it -- rather than stopping at
      Gradle's own "Unknown command-line option", which reads as the
      launcher being broken. Deleting the instance does not delete the
      folder, because that folder is somebody's project.*
- [x] **The theme of the main page content is reset by a cloud import** —
      and the left and top bars keep the old one, which is the odd part.
      *See Round 54: the look is not synced any more, and what is still
      synced is announced to every window rather than written into the store
      behind their backs.*
- [x] **The notch still blinks out, sometimes.** Reported again after
      Round 49. *It was drawn only while the SHELL was wearing a background,
      so the corner depended on the shell and the page agreeing that there
      is one -- and they do not always agree, because a page applies the
      background in its own head from what the last one cached while the
      shell applies it when the main process answers. In the gap the shell
      draws no wedge and the page's own background fills the corner. Drawn
      always now; over the launcher's own panel it is the same colour as the
      band <html> paints across the top anyway.*
- [x] **The app icon section does not update to what it is supposed to be.**
      *It set the preview from a field that does not exist: `icon:app` says
      WHICH icon is in use, not what it looks like, and one that follows the
      theme has no dataUrl on it. So every colour and background change left
      the section showing the icon from before it.*
- [x] **The desktop and taskbar icon updates before it is finished** — e.g.
      with the background showing through it. *A theme is a dozen settings
      and a picture landing one at a time, and each save re-tinted the icon a
      quarter of a second later -- so what reached the desktop was made of
      the new colours and the old background, or of a picture not yet placed.
      Nothing redraws it while an apply is in progress; the apply draws it
      once, at the end.*
- [x] **The Windows accent colour is sometimes not set** during a reload and
      theme sync. *It was set when the window is made and when a colour is
      SAVED, and applying a saved theme is neither: it writes the settings
      itself. The "sometimes" was "whenever the theme came from the list
      rather than from the pickers".*
- [x] **"Frame the picture…" only offers the top picture** of the stack.
      *The backing is the whole stack now, flattened the way the window
      paints it, and that is what the cropper is handed. A crop remembers the
      whole stack it was made of, so adding or reordering a picture drops it
      rather than leaving the icon wearing a frame of something else.*

---

## 0. Round 52

- [x] **Cloud syncing can keep itself in step.** — A toggle to sync when an
      update is detected rather than only when asked. *Added as
      `cloudAutoSync`, off by default: a five-minute check, the first one
      twenty seconds after start-up, and each instance is only mentioned once
      so a conflict does not become a notification every five minutes.*
- [x] **A clip from a rig with a moved pivot turns about that pivot.** —
      *The converter always said this was the point of taking a clip from a
      second rig, and nothing ever did it: the pivot was recorded and
      ignored, so a wave exported with the arm's pivot at the waist turned
      about the shoulder.*
- [x] **Two uploaded pictures, and the first one disappears on a page
      change.** — *`bg:pickImage` deleted every other wallpaper it found,
      which was right when there could only be one.*
- [x] **A saved theme with a picture does not set the picture properly.** —
      *The copy was put at the BOTTOM of the stack instead of the top, so
      whatever was already there covered it.*
- [x] **Applying a saved theme reloads the page to do it.** — *It called
      `location.reload()`, which in the shell is a page change, which is the
      loading screen. The settings page adopts the new settings in place
      now.*

---

## 0. Round 51

- [x] **Quick-play crashed the launcher the moment the game came up.** —
      *`launchViaWorker` read `quickPlay`, a parameter of `launchProfileCore`
      two functions away. The one line of the launch that runs only on
      success.*
- [x] **The sidebar's instance icons and the head icon stopped updating.** —
      *`webContents.send()` reaches the main frame, which since the shell
      refactor is the shell and not the page -- so the page heard everything
      and the shell heard nothing. `sendEverywhere()` walks the frames.*
- [x] **The skins page's console commands do nothing from the console.** —
      *The console is the shell's, and the skins page is a frame inside it.
      The shell mirrors the page's commands now.*
- [x] **The flip is the default, not something to ask for.** — *`--no-flip`
      turns it off; a turned rig negates X and Z, which is half a turn about
      Y. It used to negate Y and Z, which is neither.*
- [x] **The loading screen covers the change it is there to cover.** —
      *It faded IN over 0.18s, so you watched the page change through a
      half-transparent curtain.*

---

## 0. Round 50

- [x] **The admin panel re-verified the account on every tab.** — *Each
      request opened its own relay connection and did its own Mojang join.
      One session now, kept open.*
- [x] **`Attempted to get the 'ipcNative' object but it was missing`.** —
      *The news admin was an iframe with no Node in it, and the main process
      was sending IPC into it.*
- [x] **A server's detail page shows the "Servers" heading.** — *The
      instance's does not; now neither does it.*
- [x] **`CF_API_TOKEN` is Cloudflare's, not CurseForge's.** — *It was named
      `curseforgeToken` in the relay's config, which is simply wrong.*
- [x] **Per-instance cloud syncing, not everything at once.** — *"Save to
      cloud" and "Get from cloud" on an instance's menu, with a choice of
      worlds and of the files no public site knows about, and importing a
      cloud world into any instance.*

---

## 0. Round 49

- [x] **The skins page's render stopped settling back to the middle.** — *My
      doing, adding the render to the home page: a `returnAfter` that is not
      a number was made to mean "never come back", which is how the home
      page's "do not settle" is asked for -- but NOT MENTIONING it at all got
      swept into the same rule, and the skins page passes no options
      whatever. Not asking and asking for never are two different things now.*
- [x] **The notch still blinks out on a page change.** — *The shell's loading
      screen covers the content area, and the notch sits in the very corner
      of that area, so it was hidden for exactly as long as a page change
      took. It is part of the two bars, and they do not go away for a page
      change -- so it is drawn above the loading screen.*
- [x] **The accounts tab announces "Opening <player name>".** — *The loading
      screen took each page's name from the sidebar's tooltips, which was
      neat and wrong: the accounts button's tooltip is whoever is signed in.
      A page's name is a fixed thing and is written down as one.*
- [x] **Blocks, items and mobs say "No match." before anything is typed.** —
      *Only when picking an icon for the LAUNCHER. The catalogue is read out
      of a version's jar, an instance's version -- and the launcher belongs
      to no instance, so there was no version, no jar and nothing to list.
      It falls back to the newest version already on the machine, or to
      Mojang's current release.*
- [x] **A switched-off mod or pack is see-through rather than greyed.** —
      *An opacity on the card let whatever the launcher is wearing show
      straight through it, which over a picture is unreadable and over
      anything reads as the card fading out rather than as the mod being
      off. It is greyed with a filter now and stays as solid as every other
      card.*
- [x] **An instance's log is read straight off the background.** — *It had no
      background of its own at all, so the game's output sat on whatever
      picture the launcher is wearing -- which an outline around the text can
      make legible but never makes good. The same panel colour the server
      console already used, so the two consoles match.*
- [x] **A picture behind the icon is tinted like the backing.** — *Recolouring
      carries the layer's own light and shade onto the fill, which is what a
      layer being made a COLOUR wants. A block's texture, or the very picture
      the launcher is wearing, is not a colour: it has its own light and
      shade already. A texture is only cut to the shape of the layer now.*
- [x] **A cropping step for the launcher's icon when its back is a picture.**
      — Zoom, framing and rounding, the way an instance's icon is cropped.
      *The backing is a circle 256 pixels across and a wallpaper is a couple
      of thousand, so the whole of one squeezed into it is the picture seen
      from much too far away — whatever it is OF ends up a few pixels in the
      middle. "Frame the picture…" under the icon opens the same cropper an
      instance's icon gets (`IconPicker.__crop`), and what comes back is a
      finished 256-pixel square the backing wears as it is. It is remembered
      against the picture it was made from, so choosing another background
      drops it rather than leaving the icon wearing a crop of a wallpaper
      nobody has any more, and it is only offered when the backing really is
      a picture.*
- [x] **Several images stacked as the background.** — Each showing through
      where the one over it is transparent, and a fitted image showing the
      background where it does not reach. *A CSS background is already a
      list of layers, so what was missing was a list to put in it: the
      setting held one picture and `backgroundCss` built one layer. The
      setting holds `images` now, first on top, and the settings page lists
      them with their own Covered/Fitted/Stretched and buttons to move one
      forward or back. Under the whole stack goes the launcher's own panel
      rather than a flat slab, so the last fitted picture shows the launcher
      where it does not reach. A save with one `image` and no list reads as a
      list of one, so nothing made before this looks any different, and
      `image` is kept as the top of the list because that is what everything
      that cares about "the picture" — the theme's colours, the icon's
      backing — means by it.*
- [x] **The piston animation.** — A pushed-out piston draws its base as a
      whole block rather than the shorter body; its neck is the base texture
      rather than the shaft; and its head takes the front texture while it is
      moving. *Three faults, one cause: this is a view from the SIDE, where
      the only face of a piston that can be seen is `piston_side`. The wooden
      face and the inner plate are both end-on, so neither is ever visible,
      and drawing them anyway caused all three — the inner plate filled the
      four pixels the head had left with, so the body still read as a whole
      block; the arm was cut from a band ACROSS the texture instead of the
      strip along it, so it carried the body's pattern rather than the shaft;
      and the head wore the wooden face. Now drawn as the three pieces a
      piston is, all off `piston_side`: the twelve pixels that stay behind,
      a four-pixel arm, and the collar off the top of the texture. At rest
      the reach is nothing and the three reconstruct the whole texture, so
      there is no separate case for it. `tests/piston-test.mjs` reads the
      canvas back and pins the shape.*
- [x] **The piston's neck is still the base and the head next to each other,
      not a neck.** — *Two things, both in the same direction. The arm was
      the whole strip x4..8 of `piston_side` STRETCHED to whatever length it
      needed, and that strip is the head's tan collar for its first four rows
      and the body's grey for the rest — so the arm came out the colour of
      the head where it met the head and the colour of the body where it met
      the body, and there was nothing between them to read as a rod. The
      game's own arm is four across and twelve long, drawn at its own size
      and never stretched, off the SHAFT of the texture. It is now drawn one
      to one from row four down, tiled where the reach is longer than the
      twelve rows of shaft there are.*
- [x] **The neck uses the base block's grey, not what a piston's neck is
      made of.** — *Right, and it was my fix for the stretching that put it
      there. `piston_side` holds both: the top four rows are the WOOD the arm
      and the head's collar are both cut from, and the twelve below are the
      stone body. I moved the arm off the stretched whole strip and onto the
      body's rows, so it came out the colour of the block it comes out of —
      which is the same thing as not drawing an arm at all. It is the wood
      band now, columns 4 to 8 and rows 0 to 4, which is the rectangle the
      game's own piston head takes its arm from, at its own size and tiled
      along however far it reaches.*
- [x] **The arm is just the end of it looped four times, which is not what a
      piston head does.** — *No, and tiling was the wrong shape of answer
      altogether. The game's piston head is ONE object — a plate with a rod
      behind it — and extending slides the whole thing forward, so what
      changes is how much of the rod is out of the hole, not how many copies
      of it there are. The arm is one draw of columns 4 to 8 of
      `piston_side`, cut to exactly how far it has come out, one pixel per
      pixel: wood for its first four rows, which is the end the plate is on,
      and shaft behind that. Nothing has to be invented to fill any length,
      because the furthest a piston reaches is one block and the strip is one
      block long — which is why all three of the earlier answers (squash it,
      move it to the body's rows, repeat it) were solving a problem that was
      not there.*
- [x] **Check what a piston actually uses for the neck.** — *Done, against
      `block/template_piston_head` rather than from memory, and it settles
      all of it. The arm is `from [6,6,4] to [10,10,20]` — four across and
      SIXTEEN long, a whole block — with `"uv": [0,0,16,4]` on
      `piston_side`. So it is the top four ROWS of the texture, the wooden
      band the head's collar is cut from, with the uv running 0..16 across
      the texture against the arm's 16 length: the texture's X axis runs
      ALONG the arm and its four rows are the arm's thickness. A horizontal
      strip turned a quarter, not a vertical one. Every earlier attempt cut a
      vertical strip, which is why the arm kept coming out the body's grey
      (further down the texture is stone) and why four rows had to be
      squashed or repeated to reach any distance — turned the right way
      there is nothing to squash or repeat, sixteen pixels of texture for
      sixteen pixels of arm, and it has the metal bands along it because
      those are the grey squares in that row.*
- [x] **`Failed to refresh player: error.auth.minecraft.login`** — in
      Electron's log while signed in fine, with
      `[Relay] token refresh failed, trying existing token: undefined` after
      it. *Both lines are the same mistake. msmc does not throw Errors — it
      throws a plain object whose `ts` names the step that failed, with no
      message on it at all. So `err.message` was undefined, which the relay
      printed literally, and `String(err)` is `[object Object]`, so the other
      printed the raw object instead. Neither said which account it was about
      or what had gone wrong. And nothing had: `error.auth.minecraft.login`
      with `size: 0` is an empty answer from Minecraft's login, which is
      retried a moment later — it is not the signed-in account failing, and
      very often not even that account. The matching that decides whether a
      grant is dead or rate limited was looking at `err.message` too, so for
      an msmc error it was matching against nothing. There is a
      `describeAuthError` now, used by both, and the account is named.*
- [x] **The home page is still a rowed system.** — Resizing into another row
      moves that row down rather than sharing the space, and two segments
      still cannot sit side by side across what used to be two rows. The row
      is a container, which is the thing that has to go. *It has gone. A row
      was a BOX, and every remaining complaint came out of that one fact: a
      segment could not be taller than the box it was in, so dragging its
      bottom edge down made the box taller and shoved the next one down the
      page, and dragging its top edge up had nowhere to go; two segments
      beside each other were the same height whatever they said, because the
      box was as tall as the taller of them. Dividing a row up and down (`y`
      and `vh` out of twelve) only moved the problem inside the box. There is
      one grid for the whole page now and a segment is a rectangle in it: `x`
      and `w` across in hundredths, `y` and `h` down in rows of 22px. Its top
      and bottom edges are the same kind of thing as its left and right —
      each moves until it would run into something and stops, and NOTHING
      else on the page moves. No row merging, no compaction, no closing up:
      a gap is a gap because somebody left one. A drop goes where the pointer
      is at the size it already is, or trades places with what is there, or
      takes the nearest clear space; it never halves anybody. Old layouts
      come forward with each row as a band of grid rows as tall as its
      tallest segment was, so a page looks as it did.*

- [x] **The build overwrites the release's files on every commit.** — *It
      decided whether a version was already out with
      `while gh release view "$TAG" >/dev/null 2>&1`, on a step with no token
      on it. `gh` exits non-zero for "there is no such release" and equally
      for "I could not ask", so with no token it always took the second for
      the first: the loop body never ran once, the tag was always the bare
      version, and `action-gh-release` uploaded onto the release already
      there — which REPLACES its files. Every commit to main rebuilt three
      platforms and overwrote the released binaries under a version number
      that had not moved. (And had the loop worked it would have published
      `1.18.0(1)`, `1.18.0(2)`… one release per commit, which is no better —
      the absence of any such tag on the repo is how you can tell it never
      ran.) `scripts/released.mjs` asks once, reads the HTTP status, and
      treats only 200 and 404 as answers: anything else stops the run. It is
      a `check` job that everything else waits on, so "already released"
      costs ten seconds instead of three platforms' worth of build.*
- [x] **Snap releases have failed since the sidecar was added.** — *`npm run
      buildLinux` has a pre-step that builds the quiclime sidecar, which is
      Rust, and `scripts/build-sidecar.mjs` stops rather than quietly
      shipping a launcher that cannot use e4mc. The GitHub runner having Rust
      is no help: snapcraft builds in its own clean container with only what
      `snapcraft.yaml` asks for, and it asked for node and npm. It installs
      rustup now — not the archive's rustc, which on core22 is older than the
      1.75 the crate requires. The snap's version is taken from
      `package.json` too, so the two cannot drift, and the snap is gated on a
      new version like the GitHub release: it was pushing a revision to the
      stable channel on every commit as well.*

---

## 0. Round 48

- [x] **A segment cannot be resized up or down into another row.** — *Two
      rows are two separate grids, so a segment could never be made taller
      than the one it is in: dragging its bottom edge down only made its own
      row taller and pushed the next one further down the page, and dragging
      the top edge up had nowhere to go at all. Dragged past the end of its
      row into space in the next one, the two rows now become ONE row divided
      up and down -- which the layout can already describe -- with everything
      that was in each row keeping its own half and the segment being dragged
      spanning both. A row with something in the way in those columns is not
      space and is not taken in; the edge stops, and the readout says which.
      The drag carries on from there rather than ending, so the line between
      the halves can be moved in the same gesture.*
- [x] **The blue gem's lighter parts come out reddish or indigo.** — *Each
      pixel's own hue was being turned by the same amount, which sounds right
      and is not: the hue circle is not evenly divided between the colours
      anybody can name. Measured, the gem's body sits at hue 25 and its lit
      facets at 35 to 40 -- ten to fifteen degrees warmer, which in red reads
      as orange, the colour a lit red stone is. Carried round to blue, the
      body landed on 251, which is blue, and the facets on 266 to 271, which
      is indigo: the lightest parts of the gem came out a different colour
      from the rest of it. The hue is simply the one asked for now, flat, and
      the lightness and the colourfulness carry each pixel's own distance
      from the colour the layer was drawn for -- a highlight does not need a
      hue of its own to read as one. A gem turned blue now spans hue 255 to
      258 against the 256 asked for, and still has 0.42 of light across it
      and its facets' spread of colour.*
- [x] **A lighter, slightly orange part of the gem comes out as a flat dark
      blue.** — *The shifts were being measured in HSL, whose "lightness" is
      the midpoint of the largest and smallest channel -- which puts yellow
      and blue at the same L while yellow is plainly far brighter. So the
      numbers travelled and the shading did not: the gem's highlight is a
      lighter, slightly orange red, and in a blue theme it landed at the same
      L with its hue most of the way round the circle, still dark and no
      longer reading as a highlight. The recolouring is done in Oklab now, a
      space built so that equal steps look like equal steps. Measured: a gem
      turned blue keeps the artwork's range of light (0.415 against 0.400),
      where the same shift in HSL collapses it to 0.323. A colour that cannot
      be shown is brought back into range by lowering its chroma rather than
      by clipping the channels, so the hue and the lightness survive that
      too.*
- [x] **The recoloured icon is still lighter, and its colours run
      together.** — *The lightness was anchored but the hue and the
      saturation were still taken from the fill outright. The backing is
      drawn fully saturated and the base colour is 0.874, so every pixel lost
      a tenth of its colour -- and at a fixed lightness less saturation is
      nearer to grey, which reads as LIGHTER as well as flatter. The gem was
      worse: its facets differ from each other in saturation as much as in
      lightness, and one saturation between them is what made them run
      together. All three of hue, saturation and lightness are shifts from
      the colour the layer was drawn for now, applied to each pixel's own.
      Built in the launcher's own colours the result IS the artwork, pixel
      for pixel -- 11399 of 11399 backing pixels and 1245 of 1245 gem pixels,
      where before not one matched -- and the gem's spread of saturation
      comes out at the artwork's 0.136 rather than 0.004.*
- [x] **The icon's backing and gem are far too bright.** — *The recolouring
      re-centred each layer on the FILL colour's lightness: every pixel kept
      its distance from the layer's average, and the average became whatever
      the theme colour was. The backing is drawn at a lightness of 0.21 and
      the launcher's own base colour is 0.375, so painting it in the
      launcher's OWN colour came out nearly twice as light as the artwork --
      and every other theme was lifted by the same amount, which is why the
      backing and the gem always looked lit up. A fill is read as a
      DIFFERENCE from the colour the layer was drawn for now: the launcher's
      own colours reproduce the artwork exactly (0.206 against the artwork's
      0.206, where it used to be 0.369), a lighter theme lightens it by as
      much as it is lighter, a darker one darkens it. The special case that
      skipped generation for the default theme is gone -- there is one path
      for every theme now, which is also the only way a fault in it would be
      noticed.*
- [x] **Export only some of a rig's animations, and mix rigs.** — *One rig
      cannot be right for every animation: a wave wants the arm's pivot at
      the shoulder and a lean wants it at the waist, which is two models of
      the same player. `npm run anim -- --list rig.bbmodel` says what is in
      one; `npm run anim -- export rig.bbmodel wave point` takes only those
      and ADDS them to what is already there; `wave=wave_low` files it under
      another name, so the same animation can come from two rigs; `remove`
      takes one back out. Each clip records which rig it came from and how
      that rig was authored, so a set built out of several models can have
      one that mirrors Y/Z and one that does not -- the renderer reads it per
      clip now rather than once for the file.*

---

## 0. Round 47

- [x] **Two games of one instance must not get in each other's way.** —
      *Beyond the temp file: the natives folder was the one that really bit.
      A stale stamp had it thrown away and extracted again, and doing that to
      a game running out of it takes the DLLs out from under it -- and two
      launches started together both found the same stale stamp and both
      extracted into it at once. Only one launch at a time decides about that
      folder now (a lock that is taken over if whoever held it died), and a
      folder another launch is still using is left alone rather than rebuilt.
      Same for deleting the client jar when it is the wrong size. The shared
      checksum memo is merged with whatever the other launch wrote rather
      than overwritten, and written by renaming a new file over the old one
      so the other launch can never read half of it. Marks left by launches
      that have ended are swept by whoever finds them.
      tests/concurrency-test.mjs runs the launcher's own code against real
      processes: a file written in place IS caught half-written by another
      process (21958 of 32219 reads), one renamed over never is, three
      launches take the folder in turn, and a lock left by a dead one is
      taken over.*
- [x] **An npm command for the animations.** — *`npm run anim`, which reads
      `animations.bbmodel` from the repository root and writes
      `frontend/skin-clips.json`. `npm run anim -- --list` says what is in it
      without writing, and naming a file still works for a one-off.*
- [x] **"Border radius" is not just the borders.** — *It rounds the panels,
      the buttons, the cards, the modals, the corner where the two bars meet
      and the window itself, so it is "Corner rounding" now. Stored under the
      same name, so every saved theme keeps working. Its default is the
      roundest the slider goes rather than square -- square was only ever the
      default because zero is what a number defaults to -- including the
      value the stylesheets fall back to before the settings have loaded.*

---

## 0. Round 46

- [x] **Snapping on the main page, which can be turned off.** — *An edge
      dragged to a round number or level with the thing beside it was a
      percentage to watch and stop on by hand, and being one column out of
      line is invisible while dragging and very visible afterwards. An edge
      being resized, and a segment being moved, now pull to the lines worth
      landing on: the halves, thirds and quarters of the page, and every edge
      anything else in that row already has. Three columns of pull, and a
      button in the edit bar turns it off and remembers.*
- [x] **Snapping when cropping an icon, which can be turned off.** — *The
      picture pulls to the middle of the square and to each of its edges --
      ten pixels in 256 -- with a tick box under the frame. Lining a picture
      up by eye was a pixel-at-a-time job and one pixel out is visible in a
      32-pixel icon.*
- [~] **The missing assets are a race, not a failed download.** — *Taking the
      one mechanism in it that is real and checkable: `<name>.part` is the
      same path for every launch, and the assets folder is shared. Two
      instances starting at once -- or one starting while another is already
      running -- both decide the same asset needs fetching and both write to
      that one temp file, and whichever renames last puts two interleaved
      downloads into place under the hash the game trusts and never checks
      again. That is an asset that has been on the disk for a year reading as
      missing, with no download having failed and nothing in any log. Each
      download now has a temp name of its own, and a rename refused because
      something else has the file open is not a failure when what is already
      there is byte for byte what we were about to write. Whether that is THE
      cause is not claimed; it is a race that was really there.*

---

## 0. Round 45

- [x] **The loading screen.** — *Three things. It wore the theme's colours
      instead of the background the launcher is actually wearing, so it read
      as a flat panel dropped over the window rather than the launcher
      waiting; it paints the background now, with the scrim over it rather
      than instead of it. The pistons were drawn at the size of a spinner's
      ring, which is four grey smudges -- they get a hundred and forty-eight
      pixels, and the size no longer comes out wrong when the screen is
      measured while hidden, which is what the shell's one always is. And the
      animation jumped as it faded, because there were TWO loading screens:
      the shell's fading out over the page's own, which is inside a frame
      that may have a scrollbar and so is centred a few pixels off. A page in
      the shell does not draw one any more; it asks the shell to show the one
      there is.*
- [ ] **The 3221225477 crash is in the assets, not the pack merge.** — Not
      the server pack, not a jar hash, and not a failed download either: the
      files all arrive and the launch reports no trouble. Nothing further has
      been changed for it. I have guessed at this three times now and been
      wrong three times; the next attempt waits for a log of a launch that
      ends this way, with whatever the launcher printed before it.
- [x] **Two segments cannot share a line, one above the other.** — *A row was
      one line and nothing else: dropping a segment on another's top or
      bottom made a whole new row across the page. A row is divided up and
      down as well as across now -- `y` and `vh` beside `x` and `w` -- so
      dropping on the top or the bottom of a segment splits THAT segment's
      space and takes the half the pointer is on. The line between two
      stacked segments is dragged like any other edge. The one that is left
      when the other moves away takes the whole row back. It also had to stop
      being undone on the way to disk: two segments at the same x were read
      as fighting over the same columns, so the second was shoved sideways --
      they only compete when they are at the same height in the row.*
- [x] **"Where in its space", up and down, does nothing.** — *It was applied
      as the segment's place in its ROW, which does nothing unless something
      else in that row is taller -- so on a row of its own, which is where
      the player render usually is, there was nothing for it to do. The same
      setting now also places what is INSIDE the segment, which is what you
      see when the segment is as tall as its row. The render in particular
      had its box's two axes crossed: the across setting was driving
      justify-content, which on a column box is the up-and-down axis, so
      asking for it on the left put it at the top and the up-and-down setting
      had nothing left to drive.*
- [x] **A theme change does not reach the bars.** — *The settings page paints
      itself as you pick a colour and saves; nothing else was told. That did
      not matter while every page carried its own bars and the next page
      change rebuilt them -- the bars are the shell's now, and the shell is
      not the page the colour was picked on, so they kept the old theme until
      a restart. A save tells every window, and whoever is told repaints:
      the shell, the page in its frame, and any window of its own.
      (`settings-updated` already existed, for applying a saved theme, and
      nothing anywhere had ever listened for it.)*
- [x] **The icon is tinted under the launcher's own theme.** — *An icon of
      kind "theme" is always rebuilt from the flat layer fills, and the
      artwork is not flat, so rebuilding it in the default red does not give
      back the icon as it was drawn. With the default colours and nothing
      borrowed from the background there is nothing to recolour TO, so the
      drawn icon is used as it is.*
- [x] **No way back while editing the home page.** — *Every change took
      effect and was saved at once and there was no undo for any of it. The
      layout as it was is kept on a stack -- fifty deep -- and Ctrl+Z walks
      back up it, Ctrl+Shift+Z or Ctrl+Y forward again, with buttons for both
      in the edit bar since a shortcut nobody is told about is not an undo.*
- [x] **No way back while changing the theme or the settings.** — *Every
      control on the settings page takes effect and is saved the moment it is
      touched. Every one of those saves goes through one call, so that call
      is where the settings as they WERE are written down first -- only the
      keys being changed, so undoing a colour drags nothing else back with
      it, and the steps of one drag of a colour picker are one change to go
      back from rather than forty. Ctrl+Z puts them back and the page
      reloads, which is what applying a saved theme already does and the
      reason every control on it can be trusted to show what is stored. Not
      while typing in a text box, where Ctrl+Z is the box's own undo. Undo
      and redo buttons sit in the strip at the top.*
- [x] **Space below the home page that crops what is in it.** — *Forty pixels
      of the scroller was a transparent bottom border, which is room the page
      cannot draw in: a segment sized to the page ended at the top of it and
      was cut off there, with the rest reachable only by scrolling into
      blank. The room under the last row is that row's own bottom padding,
      which is inside the segment and cannot crop it.*

---

## 0. Round 44

- [x] **Resizing a segment's top edge into something grows the bottom
      instead.** — *The top edge had no limit at all. It is pinned by sitting
      the segment at the BOTTOM of its row, so a segment already as tall as
      its row has nothing above it to grow into -- and every pixel asked for
      past that made the ROW taller, which moved the bottom edge down while
      the top stayed exactly where it was. Dragging up grew the thing
      downwards. The edge now stops at the top of the row: the room there is
      is whatever the tallest OTHER segment in the row has and this one does
      not, and with nothing beside it there is none, so the edge does not
      move. The readout says so.*
- [x] **The notch between the bars belongs to the shell, and the page flashes
      black.** — *Both of them were the page's. The notch is drawn by
      `<html>`, and in the shell that is the framed page's `<html>`, so it
      went with the page: thrown away and built again every time, which is the
      blink. The shell draws it now and a framed page does not. The flash was
      the gap between the old page going and the new one painting -- a frame
      with no document in it yet has no background -- and the page's own
      loading screen could not cover it, since it does not exist until the
      page it is part of has parsed. The shell has a loading screen now: up
      the moment a change starts, down when the page says it is ready, which
      is the moment the page would have taken its own down. The two hand over
      and there is nothing to see between them.*
- [x] **A page change has no animation.** — *The loading screen fades in over
      the frame rather than appearing, stays up for at least a quarter of a
      second so a quick page does not make it blink, and says what it is
      opening -- in the sidebar's own words for that page, so there is not a
      second list of names to disagree with it. The lit marker down a button's
      leading edge is on every button now, not only the current one, so it can
      grow out of the edge as a page becomes current and shrink back as one
      stops being: with the sidebar surviving a page change, that is something
      that happens in front of you.*
- [x] **The current page's button does nothing on hover.** — *It moved the
      fill by a few per cent of one colour, and the lift every other button
      has is deliberately off for it, so it looked inert -- as though it had
      stopped being a button. It brightens, takes a ring in the text colour
      and stretches its edge bar now. Still unmistakably "you are here" rather
      than "this is where clicking goes", which is why it is not simply given
      the ordinary hover.*
- [x] **Only the icon in a sidebar button registers a click.** — *Three of
      them have the link INSIDE the `<li>` and around the icon alone, so 24
      pixels of a 50-pixel button did anything at all. A click anywhere in a
      sidebar button that holds a link now goes to that link -- in the shell,
      which is where the sidebar you can see lives, and in the instance
      shortcuts themselves for a page standing on its own.*
- [x] **The running instances, the instance list and the player icon still
      refresh on a page change.** — *The instance shortcuts. They are built
      from scratch whenever `profiles-updated` arrives -- every icon a new
      `<img>`, so every icon reloads -- and that is broadcast for all sorts of
      reasons a page load sets off, the auto-update check among them. It was
      invisible while the sidebar went away on a page change anyway. The list
      is left alone now unless something about it actually changed. (The
      running-instances pill already kept its rows across a refresh, and the
      player icon already skipped the work when the account had not changed,
      so those two were not rebuilding -- the list beside them was.)*
- [x] **Logs arrive late.** — *`webContents.send` reaches a window's MAIN
      frame and no other. That was the whole window until the launcher became
      a shell with the page in a frame beneath it, and from then on every
      broadcast the main process made stopped at the shell: a running game's
      log lines, a launch's progress, an instance crashing, a list changing --
      the page heard none of it. The log only kept moving because the page
      falls back to asking for it every two seconds when no line arrives, and
      that is the delay. Measured rather than guessed, and still measured:
      tests/ipcframes-test.mjs stands up a real window with a real frame and
      checks that a broadcast reaches the shell alone without the fix and both
      with it. A server's console was worse -- it was ASKED for, whole, once a
      second. Each line is sent as it is read now, with the poll kept as the
      first draw and as the way a server we did not start ourselves is read.*
- [x] **A server shows developer plugins without developer mode being on for
      that server.** — *The switch sat on the plugins tab and appeared
      whenever GLOBAL developer mode was on, so every server had "Dev plugins"
      on it whether or not that server had anything to do with the feature. An
      instance asks per instance, in its own settings, and nothing appears on
      its Mods tab until that instance has said yes. A server asks in its own
      menu now -- which is also where it can be asked of a server that has
      neither mods nor plugins, and so no tab to put it on -- and the tab
      carries nothing but the Manage button, once that server has said yes.*
- [~] **An instance can still crash with 3221225477.** — *The crash is
      inside native code during a resource reload and names nothing, so no
      culprit is invented for it. What the log names is the pack it was
      reading: `server/00000000/<uuid>` is the game's own name for the
      resource pack a server sent -- and that pack is one the launcher builds,
      by merging the server's list of packs into one zip. That merge had three
      ways of producing something the game cannot read, and all three show up
      as exactly this: a pack somebody zipped from its FOLDER went in one
      level down, so none of its files were where the game looks while the
      packs under it still pointed at them; anything else in the zip went in
      too; and the zip was built with the current time on every entry, so the
      same packs merged twice were two different files with two different
      SHA-1s -- and the game files what it downloads UNDER the hash the server
      gave and never checks it again. It is in backend/serverpack.js now,
      where tests/serverpack-test.mjs builds real zips for each of those and
      checks the result, including that the merge is byte-for-byte the same on
      another day. A pack built for another version of the game is flagged in
      the server's log, and the crash report says when the run was reading one.
      Whether the crash itself is gone wants a run on the owner's machine.*
- [x] **Relaunching an instance opens a second log tab.** — *A run is its own
      console so that two copies running AT THE SAME TIME can be told apart.
      One after the other is not that, and it left a row of tabs, one per
      launch, all but the last of them dead. A launch takes over the oldest
      finished console now and only ever opens a new one when something else
      is still using the one there is. What that console said before is kept,
      with the new session written under it.*
- [x] **Changing tab on the servers page is instant.** — *Going from the list
      into a server and back is a page change as far as anyone looking at it
      is concerned, and it happened with no sign that anything had happened:
      the whole middle of the window was simply something else. The instances
      page says so when it does the same thing -- the servers page was never
      given it. Same words, same loading screen.*
- [~] **Sharing from a server offers no relay choice and sets up no DNS.** —
      *The choice existed, in Settings, which is not where anybody is standing
      when they share something -- so an admin sharing a server was never
      offered it. It is in the share dialog now as well, same setting and same
      answer, shown to an admin and nobody else. The DNS half is not the
      launcher: it asks the relay to point the name, and the relay answers
      that it has no credentials to do it with, which is what that line is.
      The relay needs `CF_API_TOKEN` set (relay-server/README.md). Until it
      has one, sharing still works and hands out e4mc's own address -- which
      the banner now SAYS, instead of quietly handing over a different address
      than the one that was asked for and leaving the reason in a log.*
- [x] **No sidecar must mean the launcher's own relay.** — *"Whichever
      works" already did. Asking for e4mc outright in a copy with no helper
      built did not: it failed the share, which is a world nobody can join
      over a setting. Any setting falls back to our own relay when there is
      nothing to talk to e4mc with.*

---

## 0. Round 43

- [x] **"Where in its space" has no up and down.** — *It offered left, middle
      and right and nothing else, so a render could not be put at the bottom
      of a tall row. Every segment now has a place DOWN its row as well --
      fill it, top, middle or bottom -- beside the width and the height, since
      it is true of every type rather than of any one of them.*
- [x] **A segment's top edge cannot be resized.** — *The two are the same
      thing: until a segment could sit anywhere but the top of its row, there
      was no space above one for the top edge to move into, and I had made the
      top handles width-only for exactly that reason. Both edges change the
      height now, and the edge you are NOT dragging stays put -- which is the
      whole of what dragging an edge means. The pinning is the segment's place
      down its row, so the gesture sets it and the readout says which.*
- [x] **The player render came out tiny.** — *The height was being clamped to
      the box's measured height, and the box at that moment held one canvas
      that had not been sized yet, so it was a few pixels tall. The room is
      measured from the segment, less whatever else is in it, and a
      measurement of zero is read as "not laid out yet" rather than as "no
      room".*
- [x] **Resizing a segment taller makes the page scrollable with nothing to
      see.** — *Fifty-four pixels of it: the room above the first row and
      below the last was padding on the content, and padding inside a scroll
      container is part of what scrolls. It is a transparent border on the
      scroller now, which is outside the padding box and never scrolls, so a
      segment that fills the page fits it.*

---

## 0. Round 42

- [x] **Find marks nothing.** — *Selecting the match was not enough: a textarea
      only draws its selection while it is FOCUSED, and focus stays in the
      query box so Enter steps through the matches instead of being typed into
      the file. So nothing appeared at all. A copy of the text now sits behind
      the field with every match wrapped in a mark and the current one marked
      differently, the field goes see-through over it, and the two are kept in
      step -- same font, padding, wrapping and scroll position. Only while the
      bar is open.*
- [x] **The player render still stretches.** — *skinview3d writes the size onto
      the canvas as INLINE styles, so the stylesheet's `width:auto` never had a
      say: an inline height beats a rule, so capping the width squashed the
      width and left the height. The segment measures the room and tells the
      viewer instead -- which keeps it sharp as well, rather than scaling a
      canvas down in CSS -- and the canvas letterboxes what it draws so even
      mid-resize nothing is stretched.*
- [x] **The limbs go wild when the figure is flung.** — *The reactions are
      ADDED to the pose already on the model, which is only this frame's pose
      if something has put the rig back to a known one first. The conductor
      does; skinview3d's own animations do not, and neither does its update
      loop -- an idle writes the two parts it animates and leaves the head, the
      cape and the legs where last frame left them. So the spin was added to
      its own output over and over and a flick wound them up without bound.
      One reset per frame, and they behave exactly like the skins page's.*

---

## 0. Round 41

The newest batch, in the order it was given.

- [x] **The main page's player render has no limb physics.** — *The reactions
      live in the conductor, which only the skins page's clips go through.
      skinview3d's own animations went on the viewer raw, and standing still
      had no animation at all, so neither had them. Any of them carries them
      now.*
- [x] **Opening a server's Join tab lags the whole launcher.** — *It opened
      every mod jar of every instance -- thousands of central directories read
      and metadata parsed, in the process that answers every window. The
      verdict only compares mods when the loader fits, so the rest are not
      read; what is read is kept against the file's size and modified time.*
- [x] **A server's icon cannot be edited while it is running**, and a server
      does not take its version's icon by default. — *Editing was refused
      whatever was being changed; only swapping the jar out underneath it and
      renaming the folder it has open are refused now. And a server with no
      icon of its own gets its version's render, like an instance.*
- [x] **An event server's JSON script needs a real editor.** — *A panel per
      stage, questions and commands as cards that can be added, reordered and
      removed, the software and each piece of content as lists. The JSON is
      the other view of the same document. Built from the schema the main
      process already declares.*
- [x] **An event server should open "share over the internet" by itself**, and
      the player-join hook does not work. — *`autoShare`, beside `autoEula`
      and `autoStart`. The join hook was being handed stdout in CHUNKS rather
      than lines: a join split across two matched nothing, and two players
      joining together were one match between them.*
- [x] **`server.properties` needs a proper editor.** — *Name on the left,
      value on the right as the control it actually is. Comments, blank lines,
      order and separators all come back out as they went in.*
- [x] **No text editor has Ctrl+F.** — *One bar, every editor. The browser's
      own find does not look inside form fields, which is why there was none.*
- [x] **Browsing resource packs from a server is wrong.** — *The target's
      version was forced as a filter, which left only the packs whose authors
      had tagged that exact version. It is a filter for a mod and not for a
      pack or a shader, nothing is said about the version it was built for,
      and the "Server" tab stays hidden -- the provider toggle was re-showing
      it every time it ran.*
- [~] **It still crashes with 3221225477.** — *The crash itself is inside
      native code during a resource reload and names nothing, so no culprit is
      invented for it. What the log DID say is now acted on: the game caches a
      server's resource pack under its own SHA-1 and never checks it again, so
      a pack that arrived short is kept and loaded for ever -- which is the
      "mismatched hash" line and the blockstate flood. Those are checked
      against their own hashes before each launch and thrown away when they
      disagree, and the crash report says so rather than only showing a
      number.*
- [x] **Servers should keep running when the launcher is closed.** — *Spawned
      detached, pid written down, picked up on the next start. Its console
      comes from the log it writes itself and its commands over RCON, which
      the launcher switches on per server with a password of that server's own
      bound to the loopback. Off unless asked for.*

---

## 0. Round 40

The newest batch, in the order it was given.

### The resource pack tools
- [x] **What the totem's `pack.mcmeta` does now, and whether the pack shows up
      as an ordinary resource pack.** — *Answered rather than changed: it is
      the online tool's own file (description, `pack_format` 15, and both the
      `supported_formats` range and the `min_format`/`max_format` pair up to
      999), and the pack is written into the instance's `resourcepacks` folder,
      listed in the Resource Packs tab marked "(generated)", and switched on in
      `options.txt`. It is not hidden behind the tools.*
- [x] **Vanilla Tweaks refuses a snapshot.** — *The version was matched against
      `\d+.\d+` and anything else was turned away. A snapshot leads a release,
      so the line that covers it is worked out from Mojang's own manifest --
      the newest Vanilla Tweaks line not newer than the release it is heading
      for -- and the picker says which line it used.*
- [x] **Pinning a skin shows the sheets, not renders.** — *A 64x64 sheet is a
      scattered atlas of limbs. They are renders now, through a new
      `frontend/skinstill.js`: one offscreen viewer for any number of lists,
      renders queued through it, and skinview3d fetched only when a list of
      skins is first shown.*
- [x] **Vanilla Tweaks categories should be dropdowns.** — *A header per
      category that opens it, carrying how many of its packs are on. Closed
      categories are not in the layout at all, which is also what stops their
      previews being fetched.*

### Instances and their logs
- [x] **Two copies of one instance are one row in the status bar, and Stop
      stops both.** — *The rows were keyed by instance id, so the second copy
      had nowhere to go and the row's Stop belonged to whichever was written
      last. A row is a process now, numbered when there is more than one, and
      the instance page asks which copy to stop instead of killing the lot.
      The Logs tab's run strip also stops the copy you are reading.*
- [x] **Launching again after one ended opens another log view.** — *The
      console stayed on the run that had ended, so the live game's output went
      to a tab you had to find. It follows the live run unless an older one was
      clicked deliberately.*
- [ ] **It still crashes with 3221225477, across computers.**

### Elsewhere in the launcher
- [x] **A mod from an instance's list sometimes opens an empty page.** —
      *`formatNumber(undefined)`. The instance list only knows an id, a name
      and an icon, and the page was drawing a header out of that; it asks
      CurseForge for the rest now, and `formatNumber` no longer throws.*
- [ ] **Updating the desktop icon freezes the launcher.**
- [ ] **The admin panel is not on theme.**
- [ ] **The launcher news ignores the corner radius and shows raw Markdown.**

### The main page
- [ ] **The player render breaks when resized** — loses the render until a
      reload, doubles its animation speed, and stretches.
- [ ] **Grabbing the player render to move it rotates it.**
- [ ] **"Settle back to facing forward" does nothing, and settles when off.**
- [ ] **The segment settings are an ugly pile of options.**
- [ ] **Resizing into a neighbour should still shrink it** — just not when
      resizing away from it.
- [ ] **Changing a segment's height changes the whole row's, and resizing from
      the top resizes the bottom.**
- [ ] **Resizing upwards grows downwards.** Resizing one edge must never move
      the other.
- [ ] **The drop shade in an empty row sits under the segment instead of where
      it would land.**
- [ ] **Moving within a segment after the hold should slide, not wait again,
      and a segment should split top/bottom as well as left/right.**
- [ ] **"for the segments allow adding"** — the sentence stops there; waiting
      on the rest of it.

### Themes
- [x] **Exporting a theme fails with `relayClient.themeRelay is not a
      function`.** — *It was never in `relayClient.js`'s default export, which
      is how `main.js` reaches all of them.*
- [ ] **The applied theme is painted onto the Default theme's preview.**
- [ ] **Export should be able to include the main page layout and the
      background settings and image, chosen when saving rather than when
      exporting.**
- [ ] **Choosing a saved theme jumps back to the first settings tab.**
- [ ] **A saved theme's Delete is off-centre and there is no Export.**

### The relay
- [x] **The certificate is reloaded far too often, flooding the log.** — *The
      minute poll passed `force`, which skipped the fingerprint check as well
      as the throttle, so it rebuilt the context and logged a line every
      minute forever. Only the throttle is skipped now, and the directory
      watch settles before looking.*

### Closed by the owner
- [x] **A sign renders as a plain cube.** — *"signs dont even get drawn by
      code, they arent even full blocks they render fine so no need to do
      anything there". Nothing to do: a sign has no entity layer in the client
      jar at all, so there is no model to read.*

---

## 0. Round 39

The newest batch, in the order it was given.

### The resource pack tools
- [x] **A generated pack does not appear as an ordinary resource pack.** —
      *It was in the folder and in the launcher's list all along; the game
      was refusing it. See the `pack.mcmeta` item below — the same cause.*
- [x] **The totem pack shows no icon.** — *The tool now draws the totem it
      WOULD make the moment it opens, and redraws it when another skin is
      picked. It is not a picture of the result: it is the result, built the
      same way and not written anywhere.*
- [x] **The pack it writes uses the online tool's `pack.mcmeta`.** —
      *Exactly those values. `pack_format` was 1, which is the only key the
      game read before 1.20.2 and has to BE a format it knows, so every
      modern client filed the pack under "Incompatible"; and a ceiling of 100
      without min_format/max_format is the "missing mandatory fields" the
      game logs.*
- [x] **The Vanilla Tweaks one has no icon.** — *Their logo, and the packs
      already chosen shown as their own icons rather than only counted.*
- [x] **Picking Vanilla Tweaks packs looks like choosing a version.** — *A
      grid of cards carrying their own preview of each pack, animated where
      they say it is animated, with the pack's icon in the corner. Each
      picture is fetched only once its card comes into view: hundreds of
      packs at a few hundred kilobytes each. Their warnings are kept, and two
      packs they call incompatible are marked once both are on — marked, not
      refused.*

### Added mid-round
- [x] **A server can run a jar you choose.** — *"A jar of my own" in the Type
      list: the file is copied in as the server jar and nothing else about
      running it changes. Editing a server and handing over another jar
      replaces it.*
- [x] **The loader tiles wrap now.** — *Four across at most; anything past
      that goes onto another line, still filling the page. Six slivers is what
      happened as soon as a server's plugin kinds were offered.*
- [x] **The Vanilla Tweaks wording no longer implies they endorse it.** —
      *It says the packs come from their site, built by it, and that the
      launcher is not affiliated with them.*
- [x] **Install from a file, for every kind of content.** — *In every
      instance content tab and on a server, filtered to .jar for mods and
      plugins and .zip for the packs. Never written over something already
      there — a jar of the same name is usually a different build. A pack
      added to a server joins its merge order, and a data pack goes under the
      world where the game looks.*
- [x] **Dev mods for servers, including dev plugins.** — *A Paper-like
      server's dev jars go to its plugins folder, and a `plugin.yml` is enough
      to know what one is. A plugin server also has a content tab at all now:
      it had none, so there was no way to see what was installed.*

### The main page
- [x] **Adding or changing a segment no longer redraws the rest.** — *Saving
      was also sending the change back to the window that made it, so every
      resize rebuilt the page twice over. And a rebuild now MOVES the
      segments that have not changed rather than drawing them again — their
      clocks keep running and their rows of projects are not fetched afresh.*
- [x] **Segments treat their own edges the same way now.** — *The contents
      stay inside, the render included; the handles sit outside the part that
      clips, which is why they used to disappear.*
- [x] **The friends segment's tiles setting does something.** — *It drew a
      list whichever was chosen. Tiles are a face, a name and whether they
      are on; clicking one opens them, which it also did not do.*
- [x] **A segment can be dropped into empty space.** — *Rows are real, so
      empty space in one is somewhere to land.*
- [x] **A big segment dropped into a small space shrinks to fit.**
- [x] **Dragging a left edge moves the left edge.** — *An edge stops where
      its neighbour is and nowhere else: nothing is pushed and nothing is
      taken, so the space between two segments is simply a space.*
- [x] **Dropping onto a segment shares that segment's space**, half each,
      the side you are on deciding which half.
- [x] **The page has the same margin on both sides.** — *<body> insets it
      twenty pixels on the left and nothing on the right, and the scroller
      added twelve more on that side again.*
- [x] **The player render moves like the skins page's.** — *The same
      physics out of the same file: let go of mid-turn it keeps going and
      slows, and the figure leans and its arms swing with it. A toggle for
      settling back to facing forward when left alone, and how long to wait.
      "Doing" offers the skins page's own idle animations, which idle and
      every so often do something.*
- [x] **Done takes the handles off, listeners and all.**
- [x] **The inside size reaches the player render and the news.**
- [x] **The time played segment drew itself twice.** — *Redrawing one
      emptied its node, and an async segment still waiting on a fetch carried
      on and appended underneath the new contents. The node is replaced now.
      Its number follows the inside size too.*
- [x] **Changing anything keeps the scroll position.**
- [x] **Dropping onto the right-hand one of a split row shares that row.**
- [x] **The right edge is shared between rows.** — *Each row is its own
      hundred columns, so the last segment on one can be pulled out to the
      page's edge without anything else being dragged along.*
- [x] **The inside size no longer jumps.** — *A minmax(150px, 1fr) track
      grew the cards until another column fitted and then snapped them
      smaller. A fixed track means the size is the setting and nothing else.*
- [x] **Shrinking a row moves the next one up, not into it.** — *Rows were
      a consequence of the widths, so changing one re-flowed the wrapping.*

### The mod browser
- [x] **A Modrinth creator's page named the server type
      `MINECRAFT_JAVA_SERVER`.** — *No entry for that kind, so it fell
      through to Modrinth's own identifier. It also handed that identifier to
      the browser, which calls it "server".*

### The tab strips
- [x] **Hovering a tab lit it up.** — *The rule said only `opacity`, which
      left the page's blanket `button:hover` to paint the background, the
      border and the shadow underneath. Each is turned off by name.*

### Settings
- [x] **"Take the theme from the picture" and "from the block" now agree.** —
      *They were two separate settings. It is one preference shown in both
      panels, and switching between a picture and a block takes the theme
      from the new one.*
- [x] **Changing the background fades.** — *A background-image cannot be
      transitioned, so the one leaving is held on a layer of its own and
      faded out over the one arriving.*

### Making an instance
- [x] **NeoForge is back for the 26.x versions.** — *It numbers builds after
      the Minecraft version, and the mapping insisted on a leading "1." — so
      every 26.x version resolved to nothing and NeoForge stopped being
      offered after 1.21.11, the last of the old numbering.*
- [x] **One modal no longer fades out before the next comes up.** — *The
      step leaving was removed first, leaving a blurred empty screen for the
      whole of the incoming animation. They cross over now.*
- [x] **"More settings" left the blur behind.** — *closeAll took the card
      away and not the backdrop. So did making an instance.*

### The app's icon
- [x] **The icon was recoloured wrongly.** — *It worked on the finished logo
      and told the layers apart by colour, which is a guess. It is built from
      the three shipped layers now, and the cog comes out byte for byte as it
      was drawn whatever the theme.*
- [x] **"Show the background through it" does what it says.** — *It was
      painting the block INTO the cog instead of behind the icon, which is
      how the cog went green and stayed green. The backing now becomes the
      block, picture or gradient behind the launcher, with the icon over it.*
- [x] **The icon is built from its pieces.** — *Backing from the base colour
      (or the theme's gradient), gem from the second colour, cog untouched.
      Recolouring keeps each pixel's own light and shade, so a grey, white or
      black theme works as well as a red one. It is also rebuilt when the
      second colour or the background changes, not only the base colour.*

### Everywhere else
- [x] **"Scroll the wall with the page" does something now.** — *It could
      not have: the background is on <html>, whose background is the canvas's,
      and the canvas never scrolls here. It is painted on the containers that
      really do scroll, with `local`.*
- [x] **The example event server failed after "Ready to make the server".** —
      *PaperMC switched their old API off; it answers every request with
      `{"ok":false,"error":"sunset"}`, so asking for a version's builds gave
      an object with no builds in it. Moved to their new service.*
- [x] **Making a server is not making an instance.** — *A server is asked
      what KIND of server, and offered Paper, Purpur and Folia alongside the
      loaders; which loaders have a build for a version no longer takes those
      away with it. Its search looks for plugins on both sites, and whatever
      it started from is installed into the server once it exists.*
- [x] **Going through the creator now makes the server.** — *It reopened the
      old form filled in, which is not what Create says it does.*
- [x] **Making an instance left the blur behind too.** — *Same cause as
      "More settings": closeAll did not take the backdrop.*
- [x] **Installing a resource pack no longer demands the exact version.** —
      *They are textures; one built for an older version loads and works.
      Shaders too. The card says which version it was built for.*
- [x] **`genPacks is not defined`.** — *It is built inside the tab builder
      and the card function lives outside that scope, so reaching for it was
      a ReferenceError that took the whole content tab down. It is passed in.*
- [x] **The `incorrect data check` flood.** — *Downloads were written
      straight to their destination, so a dropped connection left a truncated
      file there looking finished — and a truncated zip gives exactly that,
      for every texture in it, forever. They go to a .part, are checked
      against the promised length, and are moved into place only when whole.
      Neither the response nor the file had an error listener either, so a
      reset mid-download was an uncaught exception in the main process.*
      *Whether the 3221225477 crash itself is gone wants a run with the
      corrupt packs re-downloaded; the hs_err log beside the game will name
      the library if it is not.*
- [x] **The graphics-driver line is gone.** — *It was a guess. The hs_err log
      names the library that actually fell over when there is one.*
- [x] **"Run again" put both copies' logs in one window.** — *A launch is a
      run of its own now, with its own lines and start time, and a strip above
      the log picks between them. Shown only when there is more than one.*
- [x] **Tidied the moved files.** — *`frontend/old/` was referenced by
      nothing. The loose icons are gone too, and everything that pointed at
      them — the build included — points at `frontend/assets/icon/`.*

---

## 0. Round 38

Corrections to Rounds 35–37, in the order given. Worked before Round 37
because most of these are things the last few rounds broke or left half done.

### The tab strips
- [x] **The settings tabs only half took the strip.** — *Its handler never
      marked the selected button at all, so the strip had nothing to put a
      highlight on.*
- [x] **That one should fill the width.** — *It switches the whole page
      rather than labelling a panel, so unlike the others it spans the width
      and shares it out between its tabs.*
- [x] **The selected one is not highlighted** there. — *Covered by the
      first: nothing was ever marked.*
- [x] **Take the hover colour off the tabs.** — *The only thing a tab's
      background says now is which one you are on.*

### The app icon
- [x] **The taskbar icon does not update straight away.** — *Setting the
      window icon, which IS the taskbar button, was queued behind writing an
      .ico and running PowerShell for the desktop shortcut. It happens first
      now and the shortcut follows.*
- [x] **Updating the desktop icon reloads every icon on the desktop.** —
      *It sent SHCNE_ASSOCCHANGED, which means "file associations have
      changed" — the shell answers that by throwing away its icon cache and
      rebuilding the lot. It names the one shortcut now (SHCNE_UPDATEITEM).*
- [x] **Changing the custom colours re-tints on every keystroke.** — *A
      colour picker reports every step of a drag, and each one was a full
      re-tint, an .ico and a PowerShell run — dozens a second. Only the colour
      it comes to rest on is drawn, and the preview waits too.*
- [x] **"Match the theme" is a toggle now.** — *Pressed once, it left the
      theme on the old block's colours as soon as you chose another. While the
      toggle is on they are re-taken whenever the block or picture changes.*
- [x] **The launcher's icon offers what an instance's offers.** — *The same
      picker: the bundled blocks, a rendered item, block or mob, a block's
      face, or a picture of your own. It was a file dialog and nothing else.*
- [x] **A toggle to merge the theme's block into the icon's uncoloured
      parts.** — *The re-tint turns what is RED in the icon and leaves the
      greys alone, because a grey has no hue to turn. This fills those greys
      with the block the background is made of, keeping each pixel's own light
      and shade so it still reads as an icon rather than a flat sticker. Redone
      when the block or the colour changes, and kept across switching to a
      picture of your own and back.*

### The home page
- [x] **Nothing can change how big the contents of a segment are.** — *Every
      segment has a content size now, as a percentage, and everything inside
      is sized from it.*
- [x] **The dashed outline is the theme colour.** — *It was the base colour
      at 70%, which on a red theme over a red panel is almost invisible. It is
      white, over a slight darkening, and does not depend on the theme.*
- [x] **And it is cut off at the corners.** — *It followed the segment's
      border radius while being offset outside it, which snipped the dashes.
      It is its own rectangle now.*
- [x] **The resize handles sometimes do not appear.** — *They hung outside
      the segment, and a segment with a set height has to clip its contents —
      so it clipped the handles away with them. They sit just inside now, and
      the contents scroll rather than the segment clipping.*
- [x] **Editing makes the page scroll sideways.** — *The outline was offset
      six pixels outside each segment, which pushed the right-hand column past
      the edge of the page.*
- [x] **Making one segment wider does not make its neighbour narrower.** —
      *It takes the room from whoever shares the row, largest first, so the row
      still adds up and nobody is pushed off it.*
- [x] **Nor does changing its height change an aligned neighbour's.** — *It
      does now: a row of different heights is not a row.*
- [x] **Width and height snap while dragging.** — *The page was twelve
      columns, so every drag jumped a twelfth of it. Widths are percentages
      now. They are laid out as a wrapping row rather than a grid, because a
      hundred-column grid would multiply its gap by ninety-nine and make the
      page several thousand pixels wide — the gutter is each segment's own
      padding instead.*
- [x] **A segment too small for its contents does not shrink them.** — *The
      content size above does that by hand, and a segment with a set height
      scrolls its contents rather than clipping them off.*
- [x] **The player render still has no physics.** — *skinview3d has none of
      its own: let go and it stops dead. It carries the speed you were turning
      it at, bleeds it off over about a second, and swings the arms and legs
      with that speed.*
- [x] **The friends segment cannot be tiles, and clicking does nothing.** —
      *Both: tiles are a choice, and a friend opens on the players page.*
- [x] **The move, settings and remove buttons are too small.** — *Holding
      the segment anywhere moves it, so the move button is gone and the other
      two are twice the size.*
- [x] **Holding over another segment can only place it beside.** — *Four
      answers now, from where over it the pointer is: near the left edge goes
      before, near the right edge after, over the lower part below on a row of
      its own, over the middle beside it sharing the row. Each is drawn before
      you let go — a line down the side it will go to, or the word "beside".*
- [x] **Editing, adding or changing one segment redraws them all.** — *Only
      what changed is drawn again: a resize touches nothing but the numbers, a
      settings change redraws that one segment, and entering edit mode only
      puts the handles on.*
- [x] **Clicking edit loses the scroll position.** — *It redrew the page;
      now it does not.*
- [x] **The Mojang patch-note link is wrong.** — *It was built as
      `minecraft-java-edition-<version>` for everything, which is right for a
      release and wrong for a snapshot. Built from the version rather than the
      feed's id, too, since that is a readable slug for the newest few entries
      and a sha256 for everything older.*
- [x] **The patch notes cannot be shown as a grid.** — *Both Mojang feeds
      take the same list-or-tiles choice as everything else.*
- [x] **A toggle for whether a tiled block background scrolls.** — *Added;
      it chooses between a wall that stays put behind the page and one that
      travels with it.*

### Elsewhere
- [x] **The skins page's player render is cut off as it turns.** — *The
      canvas was half the height it was tall, which fits a player facing
      forward and nothing more: turned 45 degrees one is about an eighth wider
      than face-on, and there was no room for it.*
- [x] **The "Edges" setting does nothing.** — *`-webkit-font-smoothing` is a
      macOS property; Chromium ignores it on Windows and Linux entirely, which
      is where the font looked soft. The levers that work there are Chromium's
      own switches, which have to be set before the app starts — so it takes a
      restart, and the setting says so.*
- [ ] **Make the launcher one page.** The sidebars and toolbar stay put and
      only the content changes, so moving between pages does not reload
      everything — with the sidebar highlight sliding, as the tabs do.
      *Held over to the next round at the owner's request.*

---

## 0. Round 37

### Joining a server
- [x] **A Join button on a server.** — *Beside the start and restart buttons
      in the list, because playing on a server is a different thing from
      running it and was not worth a tab's depth. It opens that server on the
      Join tab, and the tab is in the address, so Back comes back to it — the
      page was dropping the tab out of its own links.*
- [x] **That tab lists the instances that could join it**, or makes one. —
      *Every instance, in two lists: the ones that can get in, and the ones
      that would not, each with the reason named. "Incompatible" on its own
      says nothing about what to do next.*
- [x] **Only compatible instances are offered.** — *Worked out in
      `backend/server-join.js`, against what actually stops a join. A version
      gap is bridged by ViaVersion on the server for a newer client and
      ViaBackwards for an older one — which way round it is matters, and the
      launcher says which end is doing the work — or by ViaFabricPlus and the
      like in the instance. A modded server wants its loader (Quilt reads
      Fabric mods, so that one crosses; Forge and NeoForge do not), its
      version, and its mods, matched on the mod id out of the jar rather than
      the file name, since the same mod is named differently in every pack. A
      mod that says it is server-only is not asked of the client.*
- [x] **With a "join anyway" on every instance** regardless. — *All of this is
      read off file names and jar metadata, which can be wrong, so the
      launcher does not get the last word on what you may try. Where the
      reason is a fixable one — the server has mods you have not got — there
      is also a button that copies them across, off the server itself rather
      than downloading them again, which could land on a different build than
      the server runs.*
- [x] **An instance made for a modded server gets that loader, that version
      and exactly those mods.** — *Its loader build too, so it is pinned to
      what the mods were run against. Joining also starts the server if it is
      stopped and waits for it to say it is ready, rather than firing the game
      at a port nothing is listening on yet.*

### Event servers
- [x] **A described server that sets itself up.** — *All of it, in
      `backend/event-server.js`, which documents the corrected format in full.
      The shape given was not valid JSON — it used arrays where it meant
      objects and repeated keys, which an object cannot carry — so repeated
      things are lists of objects and conditions are a `when` field.*
- [x] **Running one asks each question in a modal.** — *One at a time, since
      a question can depend on an earlier answer; a version question offers
      the real version list rather than a blank box. Then it builds the
      server, saying what it is doing as it goes, and carries on through the
      stages — waiting for the server's own "Done" line rather than guessing
      at a delay, and watching for players joining.*
- [x] **And something to write them in.** — *The stages, question types,
      loaders and content kinds are offered as chips that drop into the file
      where the cursor is, each saying what it means and where it ends up, and
      the file is checked against the real parser as it is typed — it cannot
      be saved while it is wrong. A new one starts from a working example.*

---

## 0. Round 36

In the order it was given.

### The home page
- [x] **A segment's size is not editable.** — *The page is a twelve-column
      grid now and every segment carries its own span and an optional height.
      Both are in its settings, and both are on the segment itself as a handle
      in each corner — all four change the width, the bottom two the height as
      well, and the width snaps to the columns because that is what the layout
      is made of.*
- [x] **At the smallest window size the segments are cropped off the right.**
      — *A grid item's default minimum width is the width of its contents, so
      a row of cards refused to narrow and overflowed instead of fitting. With
      `min-width: 0` it lays out properly, and the spans collapse as the window
      shrinks: anything narrow becomes half width, then everything goes full.
      Checked at five widths down to 640px for overhang and sideways scroll.*
- [x] **No list-or-grid choice.** — *Continue playing is a list or tiles; a
      project row is a sideways row, tiles that wrap, or a list.*
- [x] **The title text is not a segment.** — *It was an `<h1>` in index.html
      with its own script, which made it the one thing on the home page nobody
      could move, reword or remove. It is a Greeting segment now, with its own
      wording, size and alignment; left blank it still picks one of the ten at
      random, as it did.*
- [x] **The first segment's buttons have their tops cut off.** — *They sat at
      `top: -10px`, outside the segment, so for the first row that was above
      the top of the scroller. They are inside it now.*
- [x] **Only the vertical order can be changed.** — *Covered by the grid
      above: anything can sit beside anything, and holding a dragged segment
      over another for half a second is the gesture that puts it there —
      splitting that row between the two rather than merely placing it next in
      the list and still a row each.*
- [x] **The segment picker is ugly.** — *It was a wall of icons each with a
      paragraph beside it. Tiles now — icon and name — with the explanation
      shown once for whichever one you are pointing at, and a box to narrow
      them down.*
- [x] **The snapshots segment should be the changelogs.** — *It listed bare
      version IDs out of the manifest, which says what came out and when and
      nothing about what is in it. It is Mojang's own patch notes now, with
      their pictures, opening on the article.*
- [x] **And a Minecraft news segment.** — *From their news feed, the same one
      the official launcher draws its front page from, filterable by category.
      Both feeds are fetched once an hour rather than on every visit.*
- [x] **The friends API is pinged every time the home page opens.** — *There
      was nothing between the page and Mojang at all: both the list and the
      presence report went out on every open. An answer is kept for a minute
      (thirty seconds for presence, which changes more), and a 429 now puts
      that endpoint to sleep for exactly as long as Mojang's `Retry-After`
      asks, serving the last good list meanwhile rather than a red message.
      Refresh and any change to your own status still go straight out — an
      "appear offline" answered out of a cache would not appear offline — and
      adding or removing somebody drops what is held.*
- [x] **The player segment wants settings.** — *What it is doing (standing,
      idling, walking, running, flying), whether it can be turned by dragging,
      whether it turns on its own, how tall, where in its space, and whether
      the name shows.*
- [x] **The mods/modpacks segment lost its "featured" ordering.** — *Back,
      and the default. Plain "most followed" is the same handful for months;
      random digs up abandoned things with four downloads. So a pool of sixty
      well-liked ones, the very top few skipped, shuffled with the day as the
      seed: the same selection all day, a different one tomorrow, always drawn
      from things that are actually popular.*
- [x] **The icons are different sizes.** — *`object-fit: cover` cropped
      non-square art so the icons read as different sizes. A fixed square box
      with the picture fitted inside it means every one matches.*
- [x] **The edit button should be the icon alone, at the bottom right.** —
      *It was "✎ Edit page" at the bottom left.*
- [x] **Replace the up/down buttons with dragging.** — *All three: the arrows
      are gone and a grip starts the drag, holding over another segment for
      half a second drops it beside that one instead of before it, and there is
      a handle in each corner. Only the grip starts a drag, so selecting text
      or pressing a button inside a segment still works.*
- [x] **"Continue playing" wants a choice of play button or info.** — *Play
      button, details, both or neither. The play button launches rather than
      merely opening the instance.*
- [x] **Discover's featured items, the same.** — *And the button does
      something now: it looks for an instance already made from that project
      and opens it, and where there is none it goes to the project with the
      install flow ready. Packs record which project they came from as they are
      installed, so the match is exact rather than by name — older instances,
      which have only the name, are still matched on that.*

### The mod browser
- [x] **Clicking a creator should open their profile.** — *A third kind of
      page in the browser, beside the search and a project: the avatar, name,
      handle and bio, how many projects they have, every download added up,
      when they joined, and their projects most-used first with a tab per kind
      they actually make. Reachable from the author on a project page and from
      the author in the search results, where the name is its own link so it
      does not open the project behind it.*
- [x] **A project's gallery images.** — *They were a column of `max-width:
      100%` pictures, so each came out whatever size its own file happened to
      be and none used the width that was there. A grid of tiles now, all one
      size whatever shape the picture is, filling the width available; and
      clicking one opens it full size with zoom (wheel, buttons or keys),
      dragging when it is bigger than the window, the rest of the gallery on
      the arrow keys, and Escape to close.*
- [x] **Installing should be able to make a new instance.** — *The only
      choice was an existing instance, so a mod needing a version or loader you
      had no instance for could not be installed from that page at all: the
      list simply came up empty. "Make a new instance for this" is offered
      first, and the version and loader steps are told what the project
      actually supports, so neither can offer a combination it cannot run on.
      The mod goes in as soon as the instance is saved, and it opens on it.*

### Everywhere
- [x] **Rework every tab strip to Modrinth's shape.** — *Each page had grown
      its own, all of them a row of separate buttons with the selected one
      filled in. One `.tabstrip` now: a single joined background, rounded at
      its ends, with the highlight a single element behind the buttons rather
      than a background on one of them — which is what lets it SLIDE from tab
      to tab instead of blinking out and in. tabstrip.js measures the selected
      tab and the CSS transition does the rest; a strip built later, or one
      whose tab is changed by script rather than by a click, is picked up the
      same way. Applied to the instance tabs, the add-instance modal, the mod
      browser's types, both project pages, the creator page, the server page
      and the settings switcher.*
- [x] **Highlight the current page in the left sidebar.** — *There was no way
      to tell which page you were on: every button looked the same. The link
      that points at the page we are already on is marked — sidebar.js has
      always worked that out, for in-page navigation. Not the hover look, which
      has to keep meaning "this is what clicking does": a filled button with a
      bar down its leading edge, and it does not lift.*
- [x] **The version text in Settings sits outside the panel.** — *It was
      pinned to the WINDOW's bottom-right, which is past the panel's right edge
      and out in the margin. Pinned to the panel now.*
- [x] **Sticky headers show the app background straight through.** — *A sticky
      strip has to be opaque or the rows scroll past behind it, and it was
      painted in the panel's own dark shade — a solid block over whatever the
      user chose as a background. It paints that background instead, lined up
      with the window's own (`background-attachment: fixed`), so the strip is a
      window through to the wallpaper rather than a lid over the cards. With no
      custom background there is nothing to see through to, so it falls back to
      the panel shade. The corner radius is gone: it was there to sit against a
      rounded panel, and a strip showing the background through it is not a
      panel edge. All three of them — the skins and capes headers, Add New
      Player, and the mod browser's install sections.*

### Instances
- [x] **Cancelling at the version step quits instance creation.** — *The
      comment above it said "Cancel on a step means not this one, which is the
      same as Back" and the line under it called `close`. ✕ and clicking away
      still mean the whole thing.*
- [x] **The line under the instance name is unreadable.** — *Loader, version
      and two full timestamps all ran together on one line, so the loader and
      version — which is what that line is for — could not be picked out of it.
      The line under the name is now what the instance IS and how long it has
      been played; the dates sit below it, quieter.*
- [x] **Servers tab: re-pinging blanks the MOTDs.** — *Every render set the
      line to "Pinging…" and only filled it back in when the ping came home, so
      returning to the app flashed the whole list. What each server last said
      is kept and drawn straight away, and the new answer replaces it in place
      — which nobody sees unless it actually changed. A ping that fails leaves
      what is on screen rather than replacing it with the address.*
- [x] **Servers and Worlds tabs: the play buttons are not disabled.** —
      *Joining a server and playing a world are both launches of the instance,
      so they are no more available than any other action there while the game
      is running. The Worlds tab did not even ask whether it was running.*
- [x] **A modpack whose name has a `:` in it fails to install.** — *An
      instance's folder was named with whatever the thing was called, and
      Windows cannot have a colon in a path at all. Names are made safe at the
      one place folders are created: the characters Windows forbids, trailing
      dots and spaces (which it drops silently, so the folder you make and the
      folder you look for stop matching), the device names, and a length cap.
      What the instance is CALLED keeps its colon — only the folder changes.*
- [x] **A Forge mod with only one compatible version still opens the version
      picker.** — *A question with one possible answer is not a question. Both
      that step and the loader step are skipped when the mod has already
      settled them, and Back skips them again on the way out — otherwise it
      would land on a page with one option, or bounce forward and appear to do
      nothing.*

---

## 0. Round 35

Corrections to Round 34, in the order they were given — plus the launch crash
that came in while they were being worked through, which goes first because
nothing else can be looked at until the app starts.

### Found while testing, not reported
- [x] **The launcher could crash outright during a download.** — *On any
      failure the download destroys the part-file it is writing to. A write
      already handed to the filesystem then comes back as
      `ERR_STREAM_DESTROYED` and is emitted as an `error` event — and with
      nothing listening, node turns that into an uncaught exception, which in
      the main process is the launcher simply gone, mid-download. The
      listeners around `drain` and `end` did not cover it, because a connection
      that drops mid-transfer reaches the handler with neither attached. So
      every ordinary bad connection was a chance of this, on top of the
      truncated file it was already causing. Found because the download suite
      kept "flaking" about one run in eight, which is what an intermittent
      uncaught exception looks like from the outside; it is now reproduced
      three times a run and checked for. The same pass stopped that loop
      leaking a dead listener per chunk.*

### The app would not start at all
- [x] **`ReferenceError: Cannot access 'dataDir' before initialization`.**
      Round 34's playtime counter put `const playtimePath = path.join(dataDir,
      "playtime.json")` at line 394, four hundred lines above `const dataDir`.
      A `const` read before its own declaration does not come out undefined —
      it throws, at import time, before a window exists, so the launcher died
      on the splash. — *`playtimePath` is a function now, worked out when it
      is asked for. Guarded by a new suite that parses each backend file and
      flags any top-level initializer naming a binding declared below it,
      because the order of ten thousand lines of declarations is not something
      to hold in your head.*

- [x] **The "follow the theme" button is still there, and the icon does not
      follow on its own.** — *The button is gone. Following the theme is not a
      choice to make, it is simply what the launcher's own icon does, so the
      only thing left to decide is whether a picture of your own is being used
      instead — and the second button now exists only to undo that, and is
      hidden until there is something to undo.*
- [x] **A block background cannot be changed once one is set.** — *One
      identifier. `model:blockTile` resolved the newest version into `v` and
      then asked `blockFaces` for `version` — the raw argument, which the
      window never sends. So every tile request read assets for `undefined`,
      came back "no assets for this version yet", and the pick was dropped.
      Its sibling `model:blockFace` had it right, which is why the face row
      filled in while the tile behind it never arrived. A pick is also only
      kept now if the tile really came back, so a block that cannot be read
      leaves the one in use alone instead of putting the new name against the
      old picture.*
- [x] **Nor can the picture, once an image background is set.** — *Every
      chosen file was copied in as `wallpaper<ext>`, so a second picture handed
      the window the identical `file://` URL — and a URL that has not changed
      is served out of the renderer's cache, so the old picture stayed on
      screen. Each one gets a name of its own now, and the older copies are
      swept away only after the new one is safely in place (deleting first is
      also how Windows could fail the copy outright, the old file still being
      open).*
- [x] **Suggestions still unreachable after the certificate was renewed.** —
      *Not the launcher: the relay. It read the certificate once at startup and
      built one secure context for the life of the process, so certbot renewing
      changed nothing — it carried on presenting the expired chain, and every
      launcher kept refusing it however many times you renewed and restarted.
      Only restarting the relay would have fixed it, which is not something a
      renewal does. It watches and polls the files now and rebuilds the context
      when they change, keeping the one in use if it catches a half-written
      file mid-renewal, and logs the expiry date it is serving. **The relay
      needs restarting once for this to take effect.** The message in the app
      no longer explains the situation to whoever runs the server; it says
      suggestions are unavailable and offers Try again.*
- [x] **Most text on the background has no outline.** — *The rule named its
      selectors by hand — `h1`–`h5` and anything tagged `.on-background` — so
      it covered almost nothing: labels, values, button captions, the home
      page's segment text. "Is there a panel behind me" is a question about
      every ancestor's computed background and cannot be asked in CSS at all,
      so it is measured instead: `frontend/outline.js` walks up from each run
      of text until it finds something that actually paints, and marks the text
      that reaches `<html>` without finding one. A tint you can see through
      does not count as cover. Nothing has to be tagged, and text added later
      is picked up by an observer.*
- [x] **Some settings text sits out the tab-change animation.** — *`transform`
      does nothing at all to a non-replaced inline element, so the inline
      children faded in without moving while the panel around them rose. They
      are promoted to `inline-block` for the 160ms the animation runs; each has
      a `<br>` either side of it so the layout is identical, and anything that
      sets its own display — the flex toggles — is left alone.*
- [x] **`background: colour` shades the sidebar's top-right** differently from
      `background: theme`. — *`--sidebar-bg` ran its gradient along
      `--gradient-angle`, which is the BACKGROUND's angle and has nothing to do
      with the sidebar. Without a custom background a separate rule overrode it
      with a fixed 180°; with one, the saved angle applied and tilted the
      shading across the corner. The sidebar runs straight down now whatever
      the background is, and the stale variable is gone.*
- [x] **The image background wants the "from theme" button too.** — *Added,
      as the block panel's one: it takes the theme's base and secondary from
      the picture's middling-dark and middling-bright. `model:blockColors`
      takes a file as well as a data URL now, and shrinks a photograph first —
      the answer does not need four million pixels, and shrinking averages away
      sensor noise and JPEG blocking.*
- [x] **The app-icon preview in Settings does not update with the theme**, and
      the desktop icon is not immediate. — *The preview: the preset-theme path
      set every colour and saved them and never told the preview; only the
      hand-picked colour path did. Both go through one `themeColorsChanged()`
      now, which also fixes the outline below. The desktop icon: both shells
      cache an icon against the file it came from, and the icon was rewritten
      to the same `app.ico` / `app.png` every time, so the old picture stayed
      until the cache happened to be rebuilt. Each write gets a name that has
      never been seen before, the older ones are swept afterwards, and Explorer
      is told the association changed rather than left to notice.*
- [x] **The instance-creation modal loses its scroll position**, and the
      backdrop blur drops out between steps. — *The blur was on each step, and
      each step replaces the one before it, so it left with the step going out
      and came back with the one arriving — the page behind visibly snapped
      sharp and then blurred again, both going forward and coming back. It is
      its own element now, kept for as long as any step is open, with only the
      card inside changing. The scroll position of each list is remembered and
      restored after the rows have been laid out.*
- [x] **The text outline must follow the text colour** as it is changed. —
      *The settings page sets `--text-color` itself rather than going through
      `applyTheme`, and left `--text-outline` where it was, so light text could
      keep a light edge. Both paths now go through `themeColorsChanged()`,
      which works the edge out from the text colour's luminance — the same sum
      `applyTheme` uses.*
- [x] **A font-smoothing setting on the Styles tab.** — *The launcher's font
      is drawn from square pixels and the browser's antialiasing smears every
      edge of it into a grey halo, which is what made it look soft. "Edges" on
      the Styles tab: Sharp (no smoothing, the default), Smooth, or whatever
      the system does. Applied before the first paint so text is never drawn
      smoothed and then redrawn sharp, and it travels with a saved theme.*

---

## 0. Round 34

A large batch. Ordered roughly as it was given, but worked through by how much
it hurts: the crashes first, then the things that are actively broken, then
the new features.

### A. Crashes and launching
- [x] **`3221225477` STILL, across computers, and now `3221226356` too.**
      Round 28 found one real cause (unverified library jars) and fixed it;
      it is still happening, so there is at least one more. — *Found it, and
      it is the same bug one level down: mclc's `downloadAsync` pipes the
      response straight into the file's final name and resolves on the write
      stream's `finish`, so a transfer cut halfway leaves a truncated file
      sitting where everything afterwards takes it for complete. Its own
      error handler resolves without deleting it. For assets that is fatal
      every launch, because `getAssets` checks the hash BEFORE downloading
      and never again after — so a truncated `.ogg` goes to OpenAL and a
      truncated `.png` to stb_image, which is a read off the end of a native
      buffer: an access violation (`0xC0000005`) outside the heap, heap
      corruption (`0xC0000374`) inside it. Both reported codes, from native
      code, with no Java stack trace, and it travels between computers
      because the assets folder is what gets copied. The download is now
      replaced wholesale: bytes go to a `.part` file, the SHA-1 is checked as
      it streams whenever the name is the hash (which is every asset), four
      tries with backoff, and only a verified file is renamed into place. A
      failure leaves nothing, which every caller already handles. Also gates
      concurrency at 8 — mclc asked for all 4000 assets at once and leaned on
      `request`'s 2-socket pool, which `fetch` does not have.*
- [x] **The download progress bar jumps about.** Each individual asset's
      progress is being mixed into the total, so the bar goes back and forth
      and only shows the real total for a moment as each file finishes. Either
      fix it or put the per-file progress on a second bar underneath. —
      *Both were being written to the same bar, last one wins: `progress`
      counts tasks done out of a total, `download-status` reports one file's
      bytes. 30%, then one `.ogg`'s 34%, then 30% again. While a counted task
      is running the bar is the counter and nothing else, and the file being
      fetched only names itself in the label; per-file bytes drive the bar
      only when there is no counter, which is the one-big-file case where
      they are what you want. The counter can no longer go backwards either.*
- [x] **Resource-pack syncing uses symlinks, which Minecraft refuses.**
      `Found forbidden symlinks: ...resourcepacks\epicmc->...Downloads\epicmc`
      — *The launcher makes no symlinks; this was one made by hand, and since
      1.20 the game validates every link under the game directory against
      `allowed_symlinks.txt` and skips what is not listed. Each instance's
      links are now found at launch and their targets written as `[prefix]`
      rules. Two details decide whether it works: the rule matches where the
      link POINTS, not where it sits, and the target must be the resolved
      path. Narrow rules rather than the blanket `[regex].+` the internet
      suggests, which would let the game follow a link anywhere on the disk.
      Anything the user wrote in the file themselves is kept, and a link that
      cannot be resolved is left out rather than written half-formed — a file
      the game cannot parse disables every symlink.*
- [x] **An auto-updating instance's version cannot be changed** — it is set
      back instantly. — *Three separate things, and "instantly" was the third.
      (1) The sweep only ever moves forward, so it landed back on the latest
      within 15 minutes; picking a version by hand is the clearer of two
      contradictory instructions, so it now wins and version-following is
      switched off, unless the pick IS what it would have followed to anyway.
      (2) `edit-profile` took a SORTED copy of every profile, held it across
      an await, and saved the whole array back — the edit dialog sends that
      and then changes the version, and since the message carries no version
      field its snapshot still held the old one, so whichever finished last
      won. That is the instant revert. Both paths now read the raw file at the
      moment of writing. (3) Saving that sorted copy also wrote whatever sort
      was on display over the user's own instance order.*
- [x] **A loader is offered for versions it has no build for.** It only fails
      at launch. Offer only loaders that actually have a build for the chosen
      version, and where NO loader does, skip the loader step entirely and go
      straight to finalize. — *New `loader:supported`, which asks Fabric's and
      Quilt's metadata and Forge's and NeoForge's maven, cached per version.
      The creation flow skips the loader page outright when only vanilla can
      run the version (and Back from the last page then goes to the version
      page, not forward again). The edit dialog greys the others out and says
      "no build for 1.12.2" rather than having them vanish, hides the whole
      section when only vanilla is left, and drops a selected loader that has
      no build. A loader whose check could not be reached is still offered:
      hiding Fabric over a timed-out request would be worse than the bug.*

Also found and fixed while in there: an instance named after its version was
only renamed on the `edit-profile` path, which never carries a version, so
"my 1.21 instance" kept saying 1.21 on every other route into a version
change — the version dropdown included.

### B. Dev mods
- [x] **Adding a dev mod does not show it in the mods list** until Refresh is
      pressed. — *`devmod:add` fired the jar copy off without waiting, so it
      returned before the jar was in the folder and the list reloaded just too
      early to see it. It is awaited now, and the main process says
      `mods-changed` afterwards, which the page redraws on.*
- [x] **A proper "add dev mod" modal**: the dev mods already added and still
      valid, with the project/path picker at the top. — *The picker is at the
      top; under it every dev mod registered anywhere that is still a valid
      mod, with its newest build, which instances already use it, and one
      click to add. The ones already in this instance are marked and not
      clickable, and a folder that has gone is not offered. It used to open
      the folder dialog immediately with none of this in sight.*
- [x] **Accept a project ROOT** (containing `build/`), the `build` folder, or
      `build/libs` as it does now. — *Any of the three, and the project root
      is recorded separately because that is what a rebuild runs in. A
      subproject's `build/libs` resolves to the top-level project, where the
      wrapper is. A plain folder of jars still works as before.*
- [x] **Rebuild a mod from the launcher**, with gradle/gradlew from the project
      root, the project's required Java version but the launcher's own
      download of it, and the failure shown when it fails. — *`gradlew build
      -x test` in the project root, on the Java the build script asks for
      (toolchain, `JavaVersion.VERSION_*`, `sourceCompatibility`, `release`,
      or failing all of those the Minecraft version in `gradle.properties`),
      taken from the launcher's own downloads — as a JDK, since Gradle needs
      javac and the download preferred a JRE, which has none. Output streams
      into the dialog as it goes and stays on screen when it fails. Falls back
      to `gradle` on the PATH where there is no wrapper, and chmods a wrapper
      that came out of git without its executable bit.*

### C. Remod
- [x] **Edit what the mod declares it NEEDS** too: dependencies,
      incompatibilities, version requirements. — *Every manifest states this
      differently — Fabric has five objects keyed by mod id, Forge a
      `[[dependencies.<modid>]]` table apiece, a plugin.yml three lists — so
      they are read into one shape (`id`, `kind`, `versions`) and written back
      into whichever the archive speaks. Five kinds: requires, optional,
      recommends, breaks with, conflicts with, and only the ones a format can
      actually state are offered. Where it cannot say exactly what was asked
      (Forge has only mandatory true/false, mcmod.info only "required", a
      plugin.yml has nowhere for a version) the nearest thing is written and
      the dialog says so rather than dropping it quietly. Forge's and
      NeoForge's `loaderVersion` is editable as its own field, and the Minecraft
      range is simply a dependency row. The TOML is still edited in place, so
      the author's comments and ordering survive everywhere except inside the
      dependency tables, which are rewritten.*

### D. Themes and the background
- [x] **Replace the gradient settings with a Background section** — *Five
      modes, one setting, each keeping its own details so switching to a
      picture and back does not lose the gradient you had. The gradient was a
      toggle writing three top-level settings; the mode is the choice now.
      Every page's `<head>` had its own copy of the boot script that paints
      the background before anything renders, and they had drifted — some
      checked the wrong setting, some set the class on `<html>` only and some
      on `<body>` too, which is how a page could open with no background over
      a transparent body: a white window until the next navigation. One
      `theme-boot.js` now, and one `backgroundCss()` in sidebar.js that the
      settings page previews through, so what is previewed is what is
      painted. The notch between the bars is drawn back for all five modes,
      not only for a gradient.*
- [x] **A picture, with stretched / fitted / covered** — *Covered by default.
      The file is copied into the launcher's own folder, so a background does
      not vanish when the picture is moved out of Downloads.*
- [x] **A block's face, tiled, with a size slider, pixel-sharp** — *Flat face
      textures rather than rendered cubes: a wall of dirt, not a wall of
      little dirt cubes in perspective. Only full blocks are offered, which is
      a real test rather than a guess — some element of the model runs the
      whole 0–16 cube — so a slab, a fence or a flower is left out. "Some
      element", not "one": a grass block is the cube plus a second cube
      carrying its tinted side overlay, and demanding a single element threw
      away every block drawn that way. The side texture is preferred over the
      top, so a wall of grass is the grassy side. `image-rendering: pixelated`
      on the background keeps a 16-pixel texture sharp at any tile size.*
- [x] **Fix the predefined theme sync** so it matches what the background
      actually is — *There was a table of two BRIGHT colours per theme, which
      is why syncing quartz gave a near-white gradient over a dark panel:
      those are a theme's accent colours, not its background. It is derived
      from the theme's own secondary colour now — the panel is
      `color-mix(secondary 30%, black)`, so the synced gradient is that mix a
      little lighter to a little darker. It works for themes nobody wrote a
      table entry for, including one mixed by hand, and it follows a
      hand-picked colour and not just the presets.*
- [x] **Save a custom theme under a name**, listed with the built-in ones. —
      *A theme is every setting that decides how the launcher looks: the
      colours, the font, the corner radius, the whole Background section and
      the app icon. Saved ones appear under the built-in list, apply on a
      click and can be forgotten again. Importing or applying one reloads the
      page, so every field, the Background section and the icon all agree
      rather than half the page still showing the old theme.*
- [x] **Set the app's icon.** — *The shipped icon's red is the launcher's own
      theme colour, so it follows the base colour: every pixel whose hue is
      within 35° of the icon's red and has some saturation is turned the same
      distance around to the theme's hue, keeping its own lightness — so all
      38 shades of shading survive and the 235,136 grey pixels and the
      outline are left exactly as they are. A picture can be used instead,
      and whichever is in use is saved with the theme.*
- [x] **Export and import a theme** (background settings included), carrying
      the original author — a premium account — fused into the data so it
      cannot be edited to say somebody else. — *Anybody can edit a JSON file,
      so a name written in one is worth nothing; it had to be impossible both
      to put your own name on someone else's theme and to keep their name on
      something you changed. The relay signs it, because it is the only party
      that knows who anybody is — the connection has already proved its
      Minecraft account with Mojang's hasJoined, so the author is taken from
      the CONNECTION and never from the request (asking it to sign as
      somebody else is simply ignored). An Ed25519 signature covers the
      author and the theme's hash together, which is the fusing: change
      either and it stops verifying, and a new hash needs a new signature,
      which only the relay can make. Its public key is fetched over the same
      verified TLS as everything else and then remembered, so a theme can be
      checked again offline. A theme that cannot be signed still exports —
      it just says it does not know who made it, rather than claiming
      somebody — and one whose author does not check out is imported with
      "author unverified" rather than being trusted.*

### E. Settings
- [x] **Drop the long inline descriptions.** A short description on hover
      instead, and the dev-mode toggle loses its "(...)" part. — *Each group
      carried a paragraph above it explaining several settings at once, so
      the page was a wall of text to read through to find the one switch you
      came for. The explanation belongs to the switch: a `data-tip`, a faint
      `?` on the label, and a tooltip positioned by script so it is never
      clipped by a scrolling section and flips above a setting near the
      bottom of the window. The dev-mode toggle's bracketed sentence became
      its tooltip.*
- [x] **Custom CSS**, when developer mode is on, able to rearrange elements. —
      *A textarea in the Developer section, saved as you type, applied to
      every page from the end of `<body>` so it beats the page's own styles.
      Only applied while developer mode is on — a page that will not render
      because of a typo somebody forgot about is much harder to explain
      otherwise. (The panel's own `display` had to be set to `block` rather
      than `''`: the stylesheet hides it by default, so clearing the inline
      style fell back to that and it could never be shown.)*

### F. Accounts
- [x] **A dragged account should follow the pointer**, not sit still until the
      row it would displace is reached. — *It stayed in the list's flow, so it
      only ever moved when the DOM reordered: a jump of one row's height at a
      time, never under the cursor dragging it. Its transform is set on every
      pointer move now — measured against where the row would rest with its
      own transform off, so following does not feed back into the
      measurement, and recomputed after each reorder so it does not jump when
      its slot moves under it. No transition on transform while dragging, or
      it would trail behind the pointer; letting go turns one back on so it
      slides into its slot.*
- [x] **An info button on incoming and outgoing requests' players**, as the
      friends list has. — *Deciding whether to accept somebody is exactly when
      you want to see who they are, and a request's row was the one place in
      the list with no way to look.*

### G. The admin window
- [x] **A Users panel**: everyone with a record of using the launcher and when
      they last did, shown the way the friend-info modal shows a player. —
      *The `seen` record the friends list already reads, shown whole: name,
      first and last seen in words, banded so the filter can narrow it to
      today / this week / this month, marked where an account is an admin or
      timed out, with how many other accounts have connected from somewhere it
      has and which relay addresses are its. The detail pane shows the player
      as a render you can turn — a new `player` block in the admin window,
      using the same bundle as the accounts page, falling back to the head
      when the skin cannot be fetched.*
- [x] **A Relay panel**: recent relay usage — who, when, and whether it is
      still up. Everything the server knows. — *Every address ever registered:
      the live ones from the connection table with their owner, how many are
      playing through them, the port they point at and whether they are
      hosting a pack; the rest from the file that outlives a restart, with
      when each was last used. An address can be disconnected (everybody
      playing through it is let go rather than left on a stream with no route)
      or forgotten. The registration now records its owner, since the
      connection was the only thing that knew it — a state file from before
      that holds a bare timestamp and still reads, ownerless.*

Both are relay-side only: the admin window draws whatever panels the relay
declares, which is what that was built for.

### H. The main page, editable
- [x] **An edit button, bottom left** — *Marks every segment out, gives each
      one move/settings/remove controls, and offers Add a segment and Start
      over. There is no fixed layout left in the page: it draws whatever the
      saved layout says, and until somebody edits it the layout is null, which
      means "what the launcher has always shown" — so an existing install
      opens on the page it opened on before.*
- [x] **Segments**, all of them, each customisable — *recent instances, your
      player as a render you can turn, the Java friends list (online first,
      optionally online only), projects from Modrinth or CurseForge with the
      type, order (including at random), count, search, version, loader and
      categories all settable, launcher news from the launcher's own releases,
      snapshot news from the version manifest, a clock (any time zone, 12 or
      24 hour, seconds, date, size), countdowns, playtime, and a picture, gif
      or video. The main process declares the types and their options, and the
      editor's controls are built from that list — so a new segment type is
      described once there and drawn once in `home.js`, and the editor picks
      it up without being told about it. A segment that fails to draw says so
      in its own box rather than taking the page with it; a clock with a
      nonsense time zone and a countdown with no date both say what is wrong
      instead of showing NaN; and every timer and 3D viewer a segment owns is
      disposed of when the page redraws, so nothing is left ticking into an
      element that has gone.*
- [x] **Playtime has to be tracked** per instance first, and shown on the
      instance's own page as well. — *Counted from the tracker that already
      knows when a game starts and stops, so nothing new is watched. All three
      exits count it: stopped from the launcher, killed by pid, and — the
      usual one — quit from inside the game, which the poller notices. A
      session under ten seconds is a failed launch rather than time played,
      and one over a fortnight is a lost start time rather than a fortnight at
      the keyboard; neither is counted. Shown in the instance's header and as
      a home-page segment, with a per-instance breakdown.*

### I. Resource-pack tools
- [x] **A Tools button on an instance's Resourcepacks tab** — *Both
      generators live behind it. A pack either of them makes is marked in the
      list the way a dev mod is, because it is the same kind of thing: not
      something you installed, but something the launcher keeps up to date.*
- [x] **A totem resource-pack generator**, 1:1 with the site's tool, updating
      to the right skin at launch, or pinned to a chosen skin. — *Ported as it
      stands: every draw in its original order at its original coordinates,
      since the totem is a hand-made arrangement of a skin's pixels and moving
      any one of them changes it. The original runs on a 2D canvas, which
      composites source-over; there is no canvas in the backend, so the same
      compositing is done on raw pixels — which is what makes a part-
      transparent hat work. "1:1" is checked rather than claimed: the test
      lifts the original's own `test()` into a real canvas and compares the
      two pixel for pixel on five skins, including a 64×32 one (the other
      branch of every `height > 32`), one where every pixel is unique (so a
      single wrong coordinate would show) and one with a half-transparent hat
      (so replacing instead of blending would show). All five match exactly.
      A pack set to follow the account is rebuilt before every launch, so
      changing your skin changes your totem; one pinned to a skin from the
      library is built once and left alone.*
- [x] **Vanilla Tweaks**, the whole generator, with a customise button. —
      *Their own API: the categories as JSON, then a POST naming the packs
      wanted, which answers with a link to a zip they build on the spot.
      Nothing is scraped and nothing is reimplemented, so a pack added on
      their side turns up without a launcher release. Customise lists their
      categories as they group them, searchable, and a pack from a
      sub-category is posted under its top category's name — which is what
      their own site does. The version is the instance's, cut to the minor one
      they publish for.*

### J. Onboarding
- [x] **It still tells you to click the tab.** — *Each step put up an "Open
      Instances" prompt and armed that tab's click, which with a Next button
      sitting beside it was two instructions for one step. The sidebar is on
      every page, so the ring lands on the right row wherever you are and
      there was never anything to click for. Next moves the tour on; the
      handoff that keeps the tour alive when you navigate of your own accord
      is kept, because clicking a tab or a pinned instance still has to leave
      it standing.*
- [x] **On the instances page, the "my instances" highlight lands in the
      middle of the page** instead of on the same thing it highlights
      elsewhere. — *A typo, and only on that one page: `instances.html` called
      the sidebar's middle list `menu medium` where all eleven other pages
      call it `menu middle`. The step's selector found nothing, and a step
      whose target is missing dims everything and centres the popup — which is
      exactly what was being seen. Renamed, along with the one script that
      had matched the typo.*

## 0. Round 33

- [x] **The import chooser's player render is not a proper one, and stretched.**
      *A player render is about twice as tall as it is wide, the same as the
      ones on the skins page; this one was in a 110x150 box, which is the
      wrong shape for a figure. The canvas is no longer given a size in CSS
      either — skinview3d owns its own dimensions, and forcing one on it from
      a stylesheet is the other way to stretch a render. Same zoom as the
      rest, and turned slightly off square the way a character is posed for a
      portrait.*
- [x] **Reordering should look like the card is being picked up.**
      *It lifts: scaled, shadowed and tinted, with a little bounce the moment
      it is taken hold of, and the rows it displaces slide out of its way from
      where they were rather than appearing in their new places.*
- [x] **The QR code still changes the dialog's height.**
      *The width was settled last round; the premium half now keeps the room
      the code needs whether it is showing or not, so the dialog is the same
      size before, during and after. Measured at every stage: 340x595
      throughout.*

## 0. Round 32

- [x] **"What it installs" is a bare list of file names**, where it should be
      a proper list with the mods' and packs' icons.
      *A Modrinth pack's every download is a CDN path carrying the project's
      own id, so one bulk request turns the file names into titles and icons —
      no lookup per mod, and no hashes to resolve. A pack whose names cannot
      be fetched still lists what it installs, by file name. An instance made
      for a single mod shows that mod with its own picture.*
- [x] **"Add New Player" should offer accounts already signed in elsewhere**
      on this computer first, as cards with skin renders, and only fall
      through to the sign-in dialog when there is nothing to offer.
      *Somebody who has used another launcher is already signed in there and
      the refresh token is on disk, so making them scan a QR code to get back
      an account the launcher could see all along is work for nothing.
      Accounts this launcher already has are left out — offering one of those
      would be offering nothing — so with none to offer, or only ones already
      here, it opens the ordinary dialog exactly as before.*
- [x] **The sign-in dialog jumps wider when the QR code appears**, and "use a
      browser window instead" is an ugly link.
      *It is wide enough for the code from the start, and using a browser is a
      button beside Cancel, because it is a thing you do rather than a
      footnote.*
- [x] **Holding an account in the list should let it be dragged up or down.**
      *Half a second, so an ordinary click still selects and a scroll still
      scrolls — moving before the hold is up is taken as a scroll and never
      picks the row up. The order is saved by account id rather than by
      position, so a list a render behind what is on disk cannot drop an
      account it did not know about.*
- [x] **The friend-details render allows zooming.**
      *The skins page's render already refused it; this one had been left out.
      It is a picture of somebody to turn around, not something to scroll
      into.*

## 0. Round 31

- [x] **wide -> slim -> wide does not give back the original pixels**, and the
      conversion should only happen if the arm parts that get stretched were
      modified.
      *Narrowing an arm THROWS A COLUMN AWAY — that is what making it narrower
      is — so widening cannot invent it again: it repeats an edge, and what
      comes back is not what went in. The arms are remembered as they were in
      each model now, and going back to a model you have already been in puts
      those pixels back rather than converting. Converting is for when the
      arms were actually worked on in the other model, where there is
      something new to carry across — which is exactly the rule asked for.
      Only the four arm boxes are remembered and compared, so painting
      anywhere else neither blocks the restore nor gets undone by it.*
- [x] **The colour-shift dialog should take typed numbers**, not only sliders.
      *A number box beside each slider, each driving the other. A shift is
      often a round figure somebody already has in mind, and finding 30
      degrees of hue by dragging is a nuisance.*
- [x] **The loading bar should show under the "X instances" pill too** — the
      bar only, not the text.
      *Two pixels under the pill, so the toolbar's height does not change when
      it appears. The furthest along of whatever is starting, since that is
      the one about to finish, and an indeterminate sweep when there is no
      figure to show. What each one is doing stays in the pop-down.*
- [x] **Version icons are re-rendered every time the launcher opens.**
      *The drawing WAS kept — the second ask takes a millisecond where the
      first takes seven seconds — but the answer was the picture itself, sent
      back as base64, so every list of instances shipped its icons across
      between the processes and decoded them again on every page. The answer
      is a file: URL now: the window reads the PNG straight off disk and keeps
      it in its own cache. Which version resolved to which URL is remembered
      for the session as well, so a page revisit does not even ask.*

- [x] **Installing a modpack from the browser should still open the finalize
      page**, and that page should put the name and the running sections at
      the top of their column with what it will install below them.
      *Both browser routes — the project page's picker and the search page's
      own version list — went straight to the download. They end on the same
      last page the launcher's own flow does now, through one shared helper
      rather than a third copy of the wiring.
      What it installs is read WITHOUT downloading the pack: the mod list is
      an index a few kilobytes into a file that is often hundreds of
      megabytes, and the launcher already reads a zip over HTTP by ranges for
      a version's jar. Two kilobytes of an eight-megabyte pack, measured. A
      CurseForge pack lists ids rather than names, so that one says how many
      files it will fetch instead of naming them.
      Found while building it: that ranged reader could take the whole process
      down. It pushes into a stream the consumer may abandon the moment it has
      what it wants, and the aborted fetch then emitted an `error` with
      nothing listening.*

## 0. Round 30

- [x] **The pick-colour tool does not work on the 3D render** in the skin
      editor.
      *The ray hits the second layer first, and on most skins the jacket is
      fully transparent over the body — so the pick read a texel with no
      colour in it and gave up without saying anything. The eyedropper now
      carries on through anything see-through to the surface actually showing,
      which is the colour you were pointing at. Painting still takes the
      nearest hit: drawing on the jacket is drawing on the jacket.*
- [x] **The "update all" modal resizes when a changelog opens.** With one item
      in it, opening the dropdown makes the modal taller and everything moves.
      *Its height is settled before anything opens and does not change after —
      worked out from the number of rows, so one mod does not get a dialog
      full of nothing either.*
- [x] **The new version is red on red** in the "old -> new" line, which is hard
      to read.
      *It was `--accent`, which on this dialog's own background is red on red.
      The new version is told apart by weight and brightness instead of by a
      colour, so it reads on any theme, and the old one is dimmed.*
- [x] **The changelog dropdown should animate** open and closed rather than
      appearing instantly.
      *A grid row from `0fr` to `1fr`, which collapses and expands smoothly
      without anything having to measure the content first.*
- [x] **A toggle next to each mod** so it can be left out of "update all".
      *A tick per row, all on to begin with. The button says how many it would
      do and goes dead at none, and the dialog hands back the mods still
      ticked rather than a yes or no, so the caller updates what came back.*
- [x] **Some mods take 5-10 seconds to open in Remod**, and freeze the app
      while they do.
      *AdmZip is synchronous, and that unpacking was happening on the main
      process's one thread, so every window in the launcher was frozen for the
      whole of it. Unpacking and packing both run in a utilityProcess now, the
      same way a launch and the default-skin extraction already do.*
- [x] **Dev mods are caught up on every app start and every launch**, even
      when none of the jars has changed.
      *The catch-up copied the jar again whatever had happened — which meant
      first waiting for the file to settle, up to six seconds a mod, for
      nothing. It notes which build it copied and skips when that build is
      unchanged and still in the instance. Comparing the two FILES cannot
      answer this: a copy has the same size by definition, and its timestamp
      is the moment it was made, which for a small jar can be the same
      millisecond the build was written — so a rebuild would read as already
      in place.*
- [x] **The running-instances pop-down has no animation.**
      *It fades and lifts into place now, and the caret turns with it.*
- [x] **The progress bar shows beside the status pill as well**, where it
      belongs only under the instance's name in the pop-down.
      *A second bar, fed by the same events, sat to the left of the pill. It
      said what the pop-down already says, and because it grew and shrank with
      its own text it kept changing the pill's width — which moves the
      pop-down anchored to it. Gone; the pop-down is the one place progress is
      shown.*
- [x] **A row's hover is instant and far too strong a colour.**
      *It was `--menu-hover-bg`, the sidebar's hover, which is far too much
      for a row this small. A light wash, eased in.*
- [x] **The progress bar makes the pop-down change width** as it goes, so it
      shifts left and right.
      *Two causes: the pill moving (above), and the panel sizing itself to its
      content, so "Checking assets" growing into "Downloading files — 5.0 MB
      of 20.0 MB" moved the whole thing. The panel has a fixed width now and
      the status line truncates.*
- [x] **Clicking "N instances" does not open the pop-down while installing.**
      *Every progress frame rebuilt the pill's contents, so the element under
      the cursor was replaced between mousedown and click and the click never
      landed — exactly when you most wanted it. The pill and the rows are
      built once now and only their text changes.
      Found with it: a row outlives its action now, so the guard that stops a
      double click had to be let go of afterwards, or Stop and Cancel worked
      once per row and never again.*
- [x] **A "Run again" item in an instance's three-dot menu**, which launches it
      whether or not it is already running.
      *Minecraft is happy to run twice over one game directory — that is what
      a second launcher window does — so the "already running" guard is there
      to catch accidents, and asking for this deliberately steps past it. The
      double-click guard is not stepped past: that one is never deliberate.*
- [x] **An instance named `<LOADER> <VERSION>` should be renamed** when its
      version or its loader is changed.
      *Not only a name that is ONLY that. "my 1.21 instance" becomes "my 1.19
      instance" and "vaniLLA instance" becomes "fabrIC instance": whichever of
      the two changed is swapped out wherever it appears, written the way it
      was written — the usual spelling stays usual, all-lower and all-upper
      carry across whole, and anything else is traced letter by letter. A name
      with neither in it is left exactly as it is, because then it is not
      about either, and so is one being typed in the same edit. The version is
      matched bounded, or the "1.21" of an instance on 1.21 would rewrite the
      middle of "1.21.9" in its own name.*
- [x] **Changing the theme turns the global gradient on** by itself.
      *"Predefined Theme Sync" means a theme brings its own gradient COLOURS.
      It was also deciding whether you had a gradient at all: switching one on
      for anybody with the sync ticked, and switching one OFF — one they had
      built themselves — for everybody else. Whether the gradient is on is the
      gradient toggle's business and nothing else's, and turning the sync off
      no longer throws the gradient away with it.*
- [x] **Turning the gradient off leaves the background white** until the page
      is reloaded or you navigate away.
      *Turning it off set `--app-gradient` to none but left the
      `gradient-enabled` class on, so `<html>` had the class and no gradient
      and `<body>` was see-through over it — a white window. The class comes
      off with it now, and the CSS is keyed off ONE element instead of a class
      on `<html>` and a matching one on `<body>` that every piece of code
      touching the gradient had to keep in step. (The settings page's own head
      script only ever set the one on `<html>`, and it also refused to draw
      the gradient at all unless the theme-sync setting was on, which is a
      different setting entirely.)*
- [x] **With the gradient on, the notch where the top and left bars meet
      vanishes.**
      *With no gradient the notch is free: `<html>` paints its top tenth in
      the toolbar's colour, and the bit of that showing through the rounded
      corner `<body>` cuts out of itself is what joins the two bars. Turn the
      gradient on and `<html>` paints the gradient instead, so the corner
      fills with gradient. It is drawn back as just that wedge — a circle
      centred on the inside of the corner, transparent within the radius and
      the toolbar's colour outside it — so the gradient still shows
      everywhere `<body>` is see-through.*

## 0. Round 29

Sent while Round 28's section D was being built.

- [x] **The accounts page says "No friends" while the friends are loading.**
      *An empty list and a list that has not arrived look identical from the
      outside, and the panel reported the second as the first: switching
      account emptied the lists and painted "No friends yet. Add someone by
      their username above." for as long as the round trip took. It says
      "Loading friends…" now — and the matching line on the incoming and
      outgoing tabs — until there is an answer to report.*

- [x] **"Update all" should ask first.** A modal listing the mods that would be
      updated, each one's changelog shown when it is clicked.
      *It used to start downloading the moment it was clicked, so the only way
      to find out what had changed was to go through the mods one at a time
      afterwards. It now lists what would be replaced and what each one is
      going from and to, and opens that version's changelog when the row is
      clicked — fetched for the row opened and nothing else, since the update
      check already knows which published version it found. On instances and
      on servers, both of which get their updates from the same place.*
- [x] **An instance getting ready to launch should show in the status bar**
      top-right, on every page, the same way a running one does — downloading
      or checking counts as running for this.
      *It only ever listed instances whose game process already existed, so the
      minutes a big modpack spends checking assets and downloading libraries
      showed as "No running instances". Anything starting counts now, with
      what it is doing on it — and the main process keeps the newest progress
      frame per instance, because a renderer only hears the frames sent while
      it exists and every page change is a new renderer, so the bar used to
      have nothing to say until the next frame happened along.*
- [x] **That status bar's menu should be a proper pop-down**, not the dropdown
      that only appears when more than one instance is running: each entry says
      what the instance is doing, and clicking it opens that instance.
      *A native `<select>` cannot show an icon, cannot show two lines, and
      opens as an OS menu that looks like nothing else in the launcher. It is
      a panel of the launcher's own now, for one instance or for six: a row
      each with the instance's icon, its name, what it is doing ("Checking
      assets — 1200 / 4000", "Running") and a thread of a progress bar under
      it. The row opens that instance; its button stops it, or cancels the
      launch when the game is not up yet. Progress frames land as they
      happen, so the line keeps up instead of being up to three seconds
      stale.
      Two things it had to get past: the toolbar styles every `<button>`
      inside it as a 36x36 window control at a specificity nothing here can
      beat, so the pill and the row buttons are divs; and
      `#instance-processes` is `overflow:hidden` so a long name truncates
      rather than shoving the window controls along, which clipped the panel
      to the height of the toolbar until it was made `position:fixed`.*
- [x] **The custom-setup finalize page scrolls.** Its content is slightly
      taller than the room it has, so it becomes scrollable for a few pixels.
      *3 to 27 pixels, measured in a real browser at the usual window sizes.
      The icon frame is a square meant to be capped by the height left in its
      column, and the rule that capped it — a percentage against a column of
      automatic height — resolves to nothing at all, so it was only ever sized
      by width. A square bounded on both axes is one constraint more than CSS
      can express, so its side is measured now: the smaller of the room across
      the column and the room left down it. Nothing scrolls at any size, and
      the frame is square at all of them, which it was not before either.*
- [x] **Cancel in finalize's "more settings" goes back to the first modal** of
      the creation flow rather than back to finalize.
      *"More settings" is a detour off the last page, the same as changing the
      version or the loader, and cancelling a detour was dropping you at the
      very first modal with the whole flow to walk again. It comes back to the
      last page now — and comes back to it as it was, because the name and the
      icon are carried through all three detours rather than the page being
      rebuilt from what the flow started with.*

## 0. Round 28

Asked for in one batch, with "write a todo and do everything".

### A. The icon renderer, finishing Round 27
- [x] **A slime's eyes still draw over everything.**
      *The body and the gel are painted on ONE sheet -- the body out of the
      opaque part, the gel out of the part at two thirds alpha -- so asking
      the sheet as a whole made the eyes translucent too, and a translucent
      surface writes no depth. Which part of the sheet a face is unwrapped
      onto is what decides it now.*
- [x] **Below 1.17 there are no entities at all** — use the oldest version
      whose models DO resolve and draw those shapes.
      *`createRoots` belongs to the model-layer system, which arrived in 1.17;
      before it every model was built in its own class's constructor and there
      is no catalogue to walk. 1.16 and older borrow 1.17.1's shapes and wear
      their own version's textures, so 1.12 has its old cow, its old villager
      and its old zombie.*
- [x] **Changing the render variant empties the variant list** and the dropdown
      disappears — picking anything but the default on the player loses it.
      *Twice over. Asking for a named texture answered with that texture and no
      list of the others, so there was nothing to rebuild from; and the list
      belongs to the THING, not to the variant of it you are looking at -- a
      cold cow is its own layer and its own list is just itself. The list is
      built once and kept, and only replaced by a longer one.*
- [x] **Let the player model and the player head wear any skin**, chosen the
      way the editor's "copy faces from a skin" picker chooses one.
      *Every skin in the library is a variant of the player, the slim player
      and the player head, handed over as the picture itself rather than as a
      path into the jar.*
- [x] **Modded renders are still backwards.** Picking another facing does not
      fix it; turning it 180° by hand does.
      *Because there was no other facing to pick: a mod's block is usually one
      variant and one model, and a front authored on the model's north face
      then points away with no state that would bring it round. The turn is
      applied directly now where there is no facing to do it with. Only where
      exactly one side is painted unlike the other three, so a crafting table,
      which has a front AND a back, is left alone.*
- [x] **Toggling a source switch scrolls the model list back to the top** and
      does not put you back, even when the count is unchanged.
      *A reload starts at the first page again, so getting back means loading
      back: it fetches as many pages as were showing before and then returns
      to where you were.*

### B. The skin pages
- [x] **The big skin render and the friend-details one are too slidy** when
      flung — nothing like the small card renders.
      *The decay had gone too far the other way answering "a flick dies too
      fast". It halves in about half a second now and is done inside two and a
      half: a flick that carries, rather than one that is stopped dead or one
      that never stops.*
- [x] **Slim and wide do not convert.** Changing which one a skin is leaves the
      pixels where they were.
      *The two models are not the same picture with a different label on it: a
      slim arm is three pixels across where a wide one is four, so the arm's
      faces sit at different places in the texture and the front and back
      faces are a column narrower. Setting the label and leaving the pixels
      alone left the arms unwrapped from the wrong parts of the image.
      WHICH column an arm loses was not guessed. Mojang ship the same nine
      characters in both models, drawn by their own artists, so the answer is
      in the client jar: scoring both possibilities for every face across all
      nine says the right arm's front keeps columns 1,2,3 and the left arm's
      keeps 0,1,2 — each arm narrows on the side facing the body — and the
      back faces mirror the front ones. Against their slim art the conversion
      matches 93% of the texels a slim arm reads, where leaving the pixels
      where they are matches 83%; the two characters that prefer the old way
      are the two Mojang made by truncating the wide art rather than
      converting it, so their "slim" arm reads different pixels than any
      remap would.
      Round trips are exact: a slim skin through the wide model and back is
      the same skin, byte for byte, because widening puts back a copy of the
      column narrowing took. Nothing outside the four arm boxes is touched,
      and a 64x32 skin — which has no slim form — is left alone.*
- [x] **Saving a skin from the editor as slim does not save it as slim.**
      *Picking a model in the editor only moved the face rectangles it paints
      through; the pixels stayed laid out for the old one, so what was saved
      was a wide image wearing a slim label. It converts now, and converts
      every LAYER rather than the flattened image — converting only the
      flattened one would leave the stack holding the old arms and the next
      compose() would put them straight back. The change is undoable, and the
      undo step carries the model with it so the label and the pixels cannot
      come apart.*
- [x] **Changing an APPLIED skin's model is not noticed** — it needs applying
      again, or undoing.
      *Changing the model converts the pixels, so the skin on Mojang's servers
      is no longer this one. The page decides what is applied by pixel hash,
      so the card simply stopped matching and nothing said so. Converting the
      applied skin now offers it for applying — the figure on the left shows
      the converted skin, Apply and Undo appear, and a line says what
      happened — instead of leaving the library and the account quietly
      disagreeing.*

### C. Launching
- [x] **The Cancel/Stop button goes back to Play** when you leave the instance
      page or reload it, until the game actually starts.
      *The button's state lived in the page, so a reload started from nothing
      and the launch it belonged to was invisible. The main process is asked
      which instances are starting up, so the page draws the button from what
      is actually happening rather than from what it remembers.*
- [x] **Every launch re-downloads all the resources.**
      *It never downloaded them -- it HASHED them, which looks the same from
      the outside and takes about as long. The library's asset check reads and
      SHA-1s every object in the index on every launch: four thousand files
      and most of a gigabyte, with the progress bar sitting on a step labelled
      "assets" throughout. Nothing in its options turns that off, so the check
      itself now remembers: a file whose size and modified time are what they
      were when its hash was last verified is taken as still verified, and
      anything that has moved at all is hashed properly. The steps say
      "Checking assets" and "Checking libraries" too, because that is what
      they are.*
- [x] **A crash shows only the exit code**, not what went wrong. Even the
      vanilla launcher shows the details.
      *A JVM that dies on a bad memory access writes no Minecraft crash report
      and prints no Java stack trace -- there is no Java left to print one --
      so all that ever reached the dialog was a number. It now says what the
      number means, and it reads Java's OWN crash file (`hs_err_pid*.log`,
      which the game leaves behind and nothing was looking at), down to the
      end of the header, with the "problematic frame" -- the library that
      actually fell over -- pulled out and put at the top.*
- [x] **`3221225477` crashes, very frequently**, and only with this launcher.
      *A real bug, and it is the launcher's. The library downloader verifies a
      jar like this:*

      if (!this.checkSum(library.downloads.artifact.sha1, file)) await get(lib)

      *`checkSum` is async, so the test is `!Promise`, which is never true: no
      library jar has ever been verified. And the downloader resolves when its
      write stream finishes without ever comparing what arrived against
      Content-Length, so a transfer cut halfway through leaves a truncated jar
      that only has to pass `fs.existsSync` -- forever.
      From 1.19 on the LWJGL natives ARE library jars: lwjgl.dll and glfw.dll
      are unpacked out of them at startup. A truncated jar is a truncated DLL,
      and a truncated DLL is an access violation (0xC0000005 = 3221225477) the
      moment the game touches OpenGL, on every launch, with no crash report.
      Every library is checked against its published hash now and the wrong
      ones are replaced, which costs one full read and a stat per launch after
      that thanks to the memo above.
      Two more of the same kind, found with it: below 1.19 the natives are
      unpacked once and the test for "again?" is whether the folder is empty,
      so an extraction interrupted halfway was never redone -- there is a
      stamp now, written last, naming the zips the folder was built from. And
      the client jar was downloaded without being checked and re-downloaded
      only if it had vanished altogether; one that is not the length Mojang
      published is now fetched again.*

### D. Mods
- [x] **Disabling a dev mod does not disable it** — it picks the new one up and
      puts it back in the enabled slot.
      *A mod is disabled by renaming its jar with a `.disabled` suffix, and the
      dev swap deleted whatever copy of the mod it found and wrote the enabled
      name back — so switching a dev mod off lasted until the next build,
      refresh or launch, whichever came first. The build going in keeps the
      state of the one coming out, and picking a specific build is not taken
      as switching the mod back on. A disabled jar's mod id was never read
      either: the lookup stripped `.disabled` off the path first and asked
      about a file that does not exist.*
- [x] **Remod.** With developer mode on, an Edit button on a mod jar or a
      resource pack: its declared name, description, version and icon (and a
      pack's description and icon), the file's name, and an "Edit assets"
      button that unpacks it into the in-launcher file browser. Save re-zips it
      in the SAME structure so it still works.
      *None of that is launcher metadata — it is declared inside the archive,
      in whichever manifest the loader reads — so the file is unpacked into a
      workspace, that manifest is edited, and the workspace is packed back up.
      Six manifests: `fabric.mod.json`, `quilt.mod.json`, Forge's and
      NeoForge's `mods.toml`, the old `mcmod.info`, a plugin's `plugin.yml`
      and a pack's `pack.mcmeta`. Each one is offered exactly the fields it
      actually holds, so a resource pack is asked for a description and a
      picture and not for a version no pack format reads. The TOML ones are
      edited as text rather than parsed and re-emitted — a mods.toml is
      hand-written, with comments and an order its author chose — and the edit
      is confined to the first `[[mods]]` block, because `version` means
      something else in a `[[dependencies]]` one.
      "Edit assets" is the launcher's own file browser, pointed at the
      unpacked copy, so editing a JSON in a tree or adding and deleting files
      works on a mod's insides with no new code. Nothing touches the installed
      file until Save; closing the dialog throws the workspace away.
      Packing back up reproduces the archive: every path relative to the root,
      forward slashes, no wrapper folder, and a folder entry wherever the
      original had one — which an unpacked folder cannot tell you, so the list
      is carried across from the unpack. The new zip is written beside its
      destination and moved into place, so a failure halfway through leaves
      the installed mod alone. Verified on the real test mod and test pack:
      every entry comes back byte-identical bar the manifest that was edited,
      and the mod still indexes and flattens exactly as it did.
      Renaming is there too, and it keeps the `.disabled` suffix out of it —
      that suffix is how the launcher stores "switched off", not part of the
      name — and a renamed resource pack is renamed in `options.txt` with it,
      or it would have switched itself off.*

## 0. Round 27

- [x] **Vanilla / modded / resource-pack switches** over the block, item and
      entity list. Vanilla on by default; modded shows what the instance's mods
      add; resource packs off by default, and on means the models are drawn
      with the instance's enabled packs and mods on top.
      *The index remembers which source every entry was found in, so the first
      two are a filter. The third changes the stack itself: with it off the jar
      goes FIRST, so the packs and mods are still there for anything vanilla
      does not have and nothing vanilla has gets replaced. Thumbnails are keyed
      by the version, the instance and that switch now, so one drawn with a
      pack on is not served back for a different instance.*
- [x] **An instance made from a mod or modpack does not offer the pack's own
      icon** the way it offers a mod's or a resource pack's.
      *Installing a pack now records the pack's icon apart from the instance's,
      so it is still there after the instance's has been changed, and the
      picker offers it under "This version". An instance installed before this
      falls back to the icon it was given, which for a pack is the pack's.*
- [x] **Modded blocks render backwards.**
      *The turn that brings a block's front round to the camera was "prefer the
      state called facing=south", which is right only because vanilla authors a
      front on the model's NORTH face. A mod that authored its front on the
      south face and turned it in the blockstate instead got turned away again.
      Which side is the front is now read off the model -- the one painted
      unlike the other three -- and the state picked is whichever turn lands it
      on south. Every vanilla block comes out exactly as before.*
- [x] **A wither rose, potted or not, renders as the wither.**
      *A cross is two upright planes with no thickness, so by VOLUME it was
      nothing, which is the test for "this model is only a placeholder, look
      for the entity the game draws it with" -- and the rose's own words cover
      the layer called `wither`. Measured by surface area instead, a bell's
      fitting is 2% of a block where a wither rose is 60%.*

- [x] **No entity renders at all on 1.20.1 or 1.19.4** (and none below 1.17).
      *One bad layer took the whole catalogue with it: a ModelLayerLocation
      whose name the interpreter could not work out threw out of `String()`,
      and that exception escaped the lot. A location with no name it can read
      is dropped now, and 1.20.1, 1.19.4 and 1.17.1 all read their catalogues —
      163, 163 and 154 layers where they had none.
      Below 1.17 there is nothing to read: the model layer system is what
      `createRoots` belongs to, and before it every model was built in its own
      class's constructor. That is a separate job.*
- [x] **A fix to the renderer does not show, because the picture is cached.**
      *Both caches -- a version's icon and the picker's thumbnails -- are keyed
      by WHAT was drawn, never by how. They carry a generation number now, which
      goes up whenever the drawing changes, and the stale files are swept the
      first time either is used.*
- [x] **A slime's back shows through its front.**
      *A mob is drawn both-sided, because a cutout box is routinely painted on
      one side only. A cutout is opaque, though, so it never showed what was
      behind it -- where a see-through one does, and the far side of the
      slime's gel, writing no depth, landed on top of the face in front of it.
      A see-through surface is drawn front-side only, which is what the game
      does with it too.*

- [x] **The adjust dialog's buttons scroll away.** They belong at the bottom,
      outside the scrolling part, the way the heading already is.
      *The dialog is a column now: heading, a scrolling middle, buttons.*
- [x] **The shulker bullet wears the shulker's texture** — and, found with it,
      forty-odd layers that had no texture at all.
      *Every `_baby` layer: only a handful of mobs have a baby texture of their
      own, and insisting on a name with "baby" in it left thirty of them with
      nothing, which in the picker is an entry that errors when you click it. A
      baby wears its grown-up's skin where it has none of its own.
      A size or a place on the end or the front of a name is not part of what
      the thing is, so `armor_stand_small` and `wall_banner` find the armour
      stand's wood and the banner's base. The folder and the file together
      name a thing even where neither does alone, which is a tropical fish
      (`fish/tropical_a.png`) and a player (`player/wide/steve.png`). A word
      that is what distinguishes ANOTHER layer is that layer's, so the plain
      player stops taking the slim one's folder and a llama stops wearing the
      trader llama's blanket. And three -- a giant, a shulker's bullet, the
      spin attack -- plus a nameless player head have textures with nothing to
      do with their names, which the game hardcodes too.*

## 0. Round 26

- [x] **A pack with only `panorama_overlay.png` is not offered.** The overlay
      alone is still a picture of that pack's title screen.
      *It is offered now, as the flat picture it is — there is no cube behind
      it to look around, so it goes straight to the cropper, and it is labelled
      "title screen" rather than "panorama".*
- [x] **`entity models: carried on past length of JOpaque(…​.clone)`**, on
      `EquipmentSlot`, `Direction` and `Direction$Axis`.
      *`X.values()` compiles to `$VALUES.clone()`, and `$VALUES` is filled in by
      the enum's `<clinit>`, which builds every constant through a constructor
      the interpreter does not model. So the field stayed opaque, taking its
      length gave the "length of a non-array" that lenient mode reads as zero,
      and every loop over `Direction.values()` ran no times at all. Nothing
      needs running: an enum has exactly one static field of its own type per
      constant, so the count is in the class's own field table. Both versions
      now read their whole layer catalogue with nothing waved through.*
- [x] **`Failed to parse servers.dat: PartialReadError`**, with fifteen frames
      of stack, three times over.
      *The file is empty. A zero-byte buffer comes out of the NBT reader as
      "Read error for undefined : undefined" from inside the protocol compiler,
      with no mention of which file it was. The smallest real servers.dat is
      nineteen bytes — a compound holding an empty list — so anything shorter is
      a file that was never finished, and is read as no servers at all. A
      genuinely corrupt one is still reported, once per file and in one line.*
- [x] **A skins-page entry called "undefined" that cannot be deleted.**
      *A record with no picture in it, merged in from the relay or left by an
      older version. Nothing checked that what came back was a skin, and having
      no id either, nothing could be done with it — renaming, applying and
      deleting all look it up by id and found nothing. The library drops
      anything with no picture, on the way in and on the way through the merge,
      and fills in an id and a name for an old entry that lacks them. The file
      is written back once, so the next sync carries the tidy list.*

## 0. Round 25

- [x] **The two-block plants' lower halves look wrong**, and so does short
      grass next to the others' tops — render a cross normally and stop
      messing with it.
      *The messing was the model's own 45°. A cross is two upright planes
      turned a quarter of a right angle so a plant reads from wherever you
      happen to be standing in the world; this view is not wherever you happen
      to be standing, it looks down the same diagonal every time, and that turn
      put one plane exactly across the screen and the other exactly edge-on.
      So a flower was ONE plane seen flat, 41% wider than the block from the
      `rescale` that comes with the turn and 82% of its height from the
      projection: a poppy as a red disc on a stick, short grass as a wide low
      mat. The pair is drawn unturned now, meeting the camera at equal angles,
      and the poppy is half as wide as it is tall. Only the pair, and only that
      angle: a brewing stand's bottles and a hanging sign's board keep theirs.*

- [x] **Found while working: a bed, a decorated pot and a dragon head render
      as plain cubes.** They are blocks the game draws itself, and the assets
      hold nothing but a particle texture for them.
      *None of their layers is named for the block — a bed is `bed_head` and
      `bed_foot`, a pot is `decorated_pot_base` and `decorated_pot_sides`, a
      dragon head is `dragon_skull` — so the lookup, which wanted a layer made
      of the block's own words, found nothing. A layer made of those words plus
      one naming a PIECE of a thing counts now.
      A bed is drawn as both halves, stood up and laid end to end the way the
      game does it, in any of its sixteen colours. A pot is its base and its
      walls together: the base reaches a few sixteenths above the block, and
      insisting a block entity fit inside 0..16 in every direction had it read
      as a mob and turned upside down. What actually tells the two apart is
      that a mob is built around its pivot and always has boxes at negative
      coordinates, where a block is built from its own corner and never does.*
- [x] **Found while working: a rail's default state is a piece of track
      standing on end.** *Its `shape` has no "straight" among its values and
      nothing else matched one either, so the file's first state won — which is
      an ascending rail, seen edge-on and all but invisible. A flat one is the
      plain state now.*
- [ ] **Found while working: a sign renders as a plain cube.** Unlike the bed
      and the pot there is nothing to draw it with — the version's layer list
      has no sign in it at all, so there is no model to find.

## 0. Round 24

Sent while Round 23 was still being worked through.

- [x] **`entity models: createRoots stopped early — length of a non-array`**,
      logged on several versions. The interpreter gives up part way through the
      layer catalogue, so whatever comes after the bail is simply missing.
      *It was an enum's `values()` — which compiles to `$VALUES.clone()` — on
      `Direction`, `Direction$Axis` and `EquipmentSlot`. The interpreter does
      not model that call, so in lenient mode it is an opaque value, and taking
      its length stopped everything. Array operations on an opaque now give an
      empty array, which is the same bargain lenient mode already makes
      everywhere else, and what it waved through is logged once at the end
      instead of silently.*
- [x] **The pistons move linearly**, where the game's ease in and out.
      *Each one fires now: the travel happens over the first half of its window,
      fastest as it leaves, and then it stands there extended for a quarter of
      a second before coming back. Its retract still coincides exactly with the
      next one's push.*
- [x] **An older instance with no icon of its own shows redstone ore.** It
      should show its version's own render — and so should the latest snapshot.
      *An instance with nothing stored now draws its version's icon on demand,
      in the lists, the sidebar, the home page and the settings preview. And a
      snapshot is no longer a dead end: it takes the icon of the version it is
      on the way to — the first release out after it, or, when it is ahead of
      every release, whatever the icon list names as coming.*
- [x] **Cropping a picture that is not square still will not move off the
      sides**, and still has odd edges.
      *The limit was "however much of it hangs over the edge", so a wide
      picture could slide along but its ends could never be brought inside the
      square. It can now go right out past the edges, stopped only by having to
      leave a tenth of the square covered. The odd edges were the drawn
      rectangle landing on half pixels, which makes the canvas blend the
      outermost row with what is behind it; it is snapped to whole pixels.*
- [x] **The creeper's charge texture is in the wrong place.**
      *It is the charge layer, which a creeper only wears after a lightning
      strike. It is a switch now, off to begin with.*
- [x] **A chicken's legs are still only drawn from one side.**
      *The game draws mobs with backface culling off, because their boxes are
      routinely painted on one side only — a chicken's leg is a 3x5x3 box with
      one one-pixel column of art on one face and nothing on the other three.
      Mobs are drawn both-sided now; blocks keep culling, which is what stops
      glass and leaves showing the inside of their own far faces.*
- [x] **Whatever the copper chest is rendering as, it is badly wrong.** *It was a decorated pot in pieces: its sides layer is called
      `decorated_pot_sides` and its texture `decorated_pot_side.png`, and the
      plural matched nothing, so the pot had no walls.*

## 0. Round 23

Asked for in one batch, with "do everything else before the icon renderer
stuff" — so the list is in two halves and the first half is done first.

### A. Everything that is not the renderer
- [x] **The loading animation fires one piston at a time.** The next should
      start as the one before it comes back, not after.
      *The push and the pull back are each a quarter of the cycle, so the next
      piston leaves as this one starts coming home: 98% of frames now have two
      moving.*
- [x] **A modal's blur covers the corner where the top and left bars meet** —
      the friend details one, again.
      *Every dimming layer stops at the chrome now, and a sweep of the frontend
      fails the test if a new one does not. The two that live on every page —
      `uiConfirm`/`uiAlert` and the notification popup — follow each bar that is
      actually there, since the splash has neither and the admin windows have no
      sidebar.*
- [x] **The loader cards are too small**: the five of them should fill the
      page, and the last page leaves too much of it empty.
      *The loaders get a column each, full height, with the art scaled to
      match. The last page is a composition down the middle: the icon as big
      as the page allows, the name and the chips beside it.*
- [x] **Clicking the version or the loader on the last page** should be a
      re-pick of that one thing that comes straight back, not a restart of
      the sequence.
      *Both chips are detours now and say "Change" on them; Back is still the
      step before, which is the loaders rather than the versions.*
- [x] **The latest-snapshot icon** should be the newest version named in the
      JSON *unless that version has been released* — and the plain snapshot
      mark when there is nothing newer named.
- [x] **"Use this" in the adjust dialog** should say it goes on to the
      cropping. *It says "Continue to cropping".*

### B. The renderer
- [x] **Block entities are upside down** (chests, bells).
      *A mob is built around its pivot with +Y pointing down and the game turns
      it over to draw it; a chest and a bell are built the way a block model is,
      +Y up inside the 0..16 cube, and get no such turn. Which kind a layer is
      can be read off the model, because the two spaces do not overlap. They
      also stop being spun to face the camera — their front already is one,
      which is why the chest showed its back.*
- [x] **The breeze's wind should be see-through, not left out** — let a part
      be transparent instead.
      *A texture with part-way alpha is now drawn blended and without writing
      depth, and the cutout ones say they are opaque so they go in the pass
      before it. With everything in the blended pass the wind and the breeze
      raced — they share a centre, so nothing decided the order — and whichever
      went first cut the other away.*
- [x] **A part of the breeze's body is a snippet of texture that is not it.**
      *One mesh is registered as several layers with a texture each, and every
      registration carries every box. A box whose unwrap runs off the layer's
      own texture belongs to another layer of the same mesh — that is where the
      slabs of grey came from. Only dropped when another layer does have room
      for it, because a model that merely overflows its own texture (the
      decorated pot's top and bottom) must keep its boxes.*
- [x] **Variants that are not variants.** The ender dragon has an "ender" one
      wearing the ender chest's texture; the armadillo has "scute"; the dragon
      skull has two wrong "skull" ones; the evoker has "fangs"; the llama has
      "trader" (an overlay) and "spit" (its own entity); the iron golem has
      the iron armour and tools; the happy ghast has the ghast; a banner has
      five "brown" ones and wears a bed's texture.
      *Past the best match, a texture is disqualified if it is in another
      folder, if its name is part of this one's rather than an addition to it,
      or if a differently-shaped layer of its own is named for it.*
- [x] **Tell an overlay from a variant by rendering it**: an overlay is mostly
      transparent where a variant is not.
      *By measuring it: a skin covers roughly what the first one covers, an
      overlay a fraction of it.*
- [x] **Cracked iron golem, drowned armour and the like should be toggles
      over the mob**, not entries of their own — and armour it never wears
      should not be there at all.
      *Overlays are parts now, laid over the same boxes and switched off to
      begin with. The armour it never wears was in another folder, so it is
      gone. A creeper's charge arrives as a layer rather than a texture, and
      the words that mean "only sometimes" are listed deliberately.*
- [x] **Block states that change the texture do nothing** — the anvil's
      facing, the creaking heart, the icicle, the bell's block form.
      *The state was listed, the choice was passed in, and nothing ever looked
      at it: a bare id like `minecraft:anvil` was being handed its ITEM's model
      before the blockstate was even consulted, and almost every block is also
      an item. A bare id is a block now; an item is listed with `item/` in its
      id and still reads its own definition.*
- [x] **A bell has three entries** (item, block, block entity); an item model
      that is the same as its block's should not be a second entry, and the
      one that is kept is the one with the states.
      *Anything sharing a block's name is dropped and the block is kept — it is
      the one you can turn, set and adjust.*
- [x] **An item model that is a block, or more than one picture, should still
      be adjustable** — and turning and tilting a flat item does nothing, so
      the dialog should not offer it.
      *Turn and tilt are hidden for a flat item. (A multi-picture item was
      already adjustable through its variants.)*
- [x] **Tilt does not go all the way round**, and it tilts from the original
      angle rather than the current one.
      *The slider is ±180, and a tilt is about the screen's horizontal applied
      last, so a turned model leans back instead of going sideways. The model's
      own x rotation stays Minecraft's.*
- [x] **Chest variants do nothing**, and a double chest should be drawn as
      both halves.
      *A chest is listed as a BLOCK, because that is what it is, and a block's
      variant was only ever read as an item's — so the choice was made, passed
      in and dropped. It reaches the block entity now, and ender, trapped,
      christmas and the four coppers all work.
      `normal_left` and `normal_right` were two more of those variants, which
      drew half a chest with its lock in the corner. They are not a chest each:
      they are the two halves of one double chest, fifteen wide apiece, and the
      pair is now one entry that draws it whole.*
- [x] **All the armour trims render as the plain item.**
      *A trim's picture is not in the jar. `..._gold_trim` asks for
      `trims/items/chestplate_trim_gold`, and all the jar holds is the grey
      mask and a row of eight colours per material; the game stitches them at
      load time, and now so does this. Where the palettes live moved in 26.1 —
      an atlas file used to declare them and now the folder speaks for itself —
      so both are read.*
- [x] **Every clock variant is also its own search result.**
      *From 1.21.4 an item is a definition file and the models beside it are
      the pictures it chooses between. The definitions are the catalogue now;
      "clock" finds one thing instead of 65, "chestplate" seven instead of 84,
      and the faces and trims are still there as variants.*
- [x] **Bush, fern and large fern have no tint**, and the tint should be
      changeable in the render settings. Leather armour too, in its colours.
      *They had no tint because they had no block: a bare name was handed its
      ITEM's model, which is a flat sprite with nothing tinted on it. Leather
      armour is dyed rather than tinted — the colour is in the item's
      definition, one per layer, and was going unread. Both are now a colour
      in the adjust dialog, with the sixteen dyes beside it for the things
      that are dyed, and an off switch.
      Which blocks are tinted at all is read better too: the median pixel
      rather than the average one, because jungle leaves have a few bright
      pixels and averaged out MORE colourful than pale oak leaves, which are
      not tinted at all. Pale oak leaves stay grey, cherry stays pink.*
- [x] **A face pointing at the camera should be fully lit**, which settles the
      lighting generally.
      *Whichever is brighter wins, the shade table or how squarely the face
      meets the camera — so nothing changes at the standing angle and a face
      lifts as it comes round.*
- [x] **A cross model's rotation settings do nothing.**
      *Because it was not a cross model. `short_grass` is a bare name, and a
      bare name was handed its ITEM's model — a flat sprite, which has nothing
      to turn. It is the block now, and the slider turns it.*
- [x] **Parts that only render from one side** — the axolotl's tail, a
      chicken's legs, some fish tails. *All one cause: mobs are drawn with
      culling off in the game, and were not here.*
- [x] **A variant that is also its own entry** can differ from it — the cold
      chicken has no beak; the warm cow has no horns.
      *Those variants carry the layer they belong to, and picking one brings
      its model.*
- [x] **Minecart variants have no block in them** and are not offered as
      variants.
      *The block in a cart is not in the model: the game draws the entity's own
      block state inside it. The name says which — strip `_minecart` — and it
      goes in at the game's three quarters size, turned a quarter and standing
      on the cart's floor. The seven of them are one mesh and one texture, so
      they are each other's variants now, which needed the variant list to be
      keyed by name rather than by texture.*
- [x] **The bogged's parts all use one texture.**
      *The word on the layer and the word on the file are not always the same
      one: `bogged/outer` is drawn with `bogged_overlay.png`. Where the two
      mean the same thing either will do, so the clothes find their own
      picture instead of falling back to the body's. Same for the stray, the
      drowned and the wither.*
- [x] **The wither's armour layer is in the wrong place** — the right texture,
      mapped onto its head.
      *It is not a skin. A charged creeper's crackle and the wither's shield
      are the game's "energy swirl": the sheet is scrolled across the mob and
      ADDED to what is behind it, and it is not unwrapped to the model at all —
      wither_armor.png is a scatter of little skull faces over the whole
      square. Drawn as a skin it painted one on the wither's head; added, it
      lights the mob up and leaves it recognisable. The game has the same two
      and no more, and nothing in the assets separates them from an ordinary
      overlay, so they are named here too.*
- [x] **A cross model on the second block of a two-block block is turned 45°**,
      and a two-block block with no upper half draws something there anyway.
      *Same cause as above for the turn: tall grass, large ferns and the tall
      flowers were all being drawn from their item sprite. The something in the
      air was a pitcher crop: its top half is a model with NO geometry until
      the plant is tall enough, and a model without geometry falls back to a
      cube of its particle texture, so a seedling had a block of soil floating
      over it. An upper half that is nothing in the game is nothing here.*
- [x] **The dried ghast's default rotation is wrong**, which matters because it
      is a version's default icon.
      *It had no rotation at all, and no textures of its own either: the icon
      list names it `block/dried_ghast`, which looks like a model and is one —
      but that model is only the template its blockstate fills in, with every
      texture still a `#north`. A path under block/ is now read as the block
      where a blockstate goes by that name, so the ghast faces the viewer, the
      observer and the bee nest show their fronts, and the pieces that are only
      ever part of something else stay the models they are.*

## 0. Round 22

### A. Modals and the new-instance flow
- [x] **Every modal should animate in and out**, not appear and vanish.
- [x] **"Set it up myself" is too small for what it is.** The version and loader
      pages should fill the window rather than sitting in a small box in the
      middle, with bigger cards.
- [x] **Drop Cancel and Continue from those pages.** Cancel does what the ✕
      already does, and clicking a version (or a snapshot) should go straight on.
- [x] **After the version and loader, open a finalize page**, not the old
      create-instance modal. A mod and a modpack end on the same page.

### B. Block and entity rendering
- [x] **Some things cannot be found at all** in the icon picker's search —
      ender dragon, cushions, pigs, cows. Their textures are not named after
      them; every texture under entity/ is scored against the name now.
- [x] **An armadillo showed curled up and standing at the same time.** — *It
      is modelled both ways, and nothing in the assets says which the game
      draws when — the renderer decides it in Java. The rolled-up `cube` is
      off to begin with now, and still switchable back on. The names are
      checked against a real client so they cannot quietly stop matching.*
      Guessing which parts are alternatives broke far more than it fixed, so
      every part is drawn and each one is a switch in the adjust dialog.
      Doing it properly means reading `setupAnim` out of the model class.
- [x] **An elder guardian's side has a hole in it**, the way the ender dragon did.
- [x] **An evoker's hands were both together and held out at once.** — *Same
      cause: every illager carries its arms twice, crossed and held out for
      casting. The held-out pair is off to begin with. Evoker, illusioner,
      pillager and vindicator all had it.* Same as
      the armadillo: a switch rather than a guess, for now.
- [x] **A baby drowned has the same missing layer the drowned had.**
- [x] **A block with block states cannot be shown in a different state.**
      Pick one in the adjust dialog.
- [x] **Tinting must be detected, not listed by hand.** Some tall and short grass
      variants, water and jungle leaves still come out grey. A `tintindex` is
      the whole test now, and the colour is read out of the game's own
      colormaps in the jar.
- [x] **Cross models on a wall are lit wrongly and turned 45°.** The models
      say which direction to shade from; that was being ignored.
- [x] **The bell comes out wrong**, with parts missing or cropped off.
- [x] **One entity is split into several** — breeze, breeze/eyes, breeze/wind.
      Parts are drawn with the mob and are switches, not entries of their own.
- [x] **Two-block blocks do not render as one** (beds, doors).
- [x] **Trimmed armour shows as the untrimmed armour.** Every trim is a
      variant in the adjust dialog, with the plain one as the default.
- [x] **Item variants should be offered** the way a mod's pictures are — every
      clock, every compass and so on.
- [x] **Chests, ender chests and copper chests render as plain cubes.**
- [x] **Mob heads render as plain cubes** rather than the head model.
- [x] **The red mushroom block renders as nothing** — it is six separate
      faces in a multipart blockstate, and only the first was drawn.
- [x] **Mushroom cross models are lit wrongly, and so is the cross model
      inside a flower pot** — fix the lighting itself rather than the cases.
- [x] **Some entities get the wrong texture**, and an outer layer is often
      rendered as its own thing with the texture all over the place. Each
      layer resolves its own, and the others are offered as variants.

### C. The icon picker
- [x] **The title stays above the scrolling area, and Custom image / Cancel stay
      below it.**
- [x] **The cropper will not let you move the image once it is zoomed out.**
- [x] **Searching "ice ball" does not find `ice_ball`.**
- [x] **A render resolution slider and a render angle slider** in the cropper
      — in an adjust step before it, along with the part switches.
- [x] **An icon out of a mod file can still come out blurred.** The cropper
      was interpolating on the way up to 256.
- [x] **A big modpack's icons should appear as they are rendered**, not all at
      once after a "Loading…".
- [x] **Scrolling to the end loads more.**

### D. Elsewhere
- [x] **Changing what a page is showing has no loading transition** — the
      instance detail to the instance list is instant where a page change is not.
- [x] **The render in a friend's details has no physics** and never returns to
      facing forward.
      *The skins page's camera physics is in `skin-animations.js` now, so both
      renders share one copy — and one copy of the springs with it. Two things
      came out of it: a drag that left the narrow canvas killed the loop, so a
      flick never carried; and the springs stepped per frame, so they ran at
      the speed of the display — three times too fast at 144Hz and slow enough
      on a struggling machine to read as never coming back. A frame counts for
      how long it took now.*
- [x] **The admin password file should hold the hash, not the password.**
- [x] **Switching instance leaves the old instance's modals open.**
- [x] **The skins page's "Loading your skins & capes" should be the ordinary
      page-change loading**, saying what it is waiting for.
- [x] **With one skin saved, Add skin does not take the rest of the row.**
- [x] **A modpack picked in "from a mod or modpack" does not get the confirm
      page** that a mod gets.
- [x] **Some versions have no panorama** — `1.12.2 asset index has 0/6 faces
      downloaded`, `no panorama_0`.
      *Before 1.13 the title screen was not an asset at all, it was in the jar,
      so an index with no `panorama_0` in it is an old version rather than a
      failure and the jar is where to look. It was being read out of the wrong
      jar, though: below 1.14 the TEXTURE stack reads from the 1.13 jar first,
      for the blocks and items 1.13 renamed, so every old version was handed
      1.13's underwater title screen. The version's own files are read now, and
      1.8 and 1.12 get the beach they ought to.*
- [x] **An instance made from a mod or modpack still has no way back to its
      version's default icon** — that icon is missing from "This version".
      *The section is drawn from the version the caller names, and the places
      that open the picker for one of those instances do not always name one.
      Where the caller is silent and there is an instance, the instance is
      asked, so its version's own icon, banner and panorama are all there.*

## 0. Round 21

Everything asked for across this round, **in the order it was asked**, which is
the order it is being built in.

### A. The block/item renderer, as reported from the test sheet
- [x] **Some models render turned half a turn** from the angle they should be
      seen at — dried ghast and bee nest definitely; stairs face the right way.
- [x] **A transparent render shows what is behind it.** By default nothing
      should be visible through a face.
- [x] **Cherry leaves are already pink and must not be tinted**, the same as
      orange poplar leaves.

### B. Entities
- [x] **An entity renderer**: read/simulate the entity renderer classes and,
      with the entity texture, render entities too.
- [x] **Cross-modelled blocks render dark** — `shade` is an element property,
      not a face one.
- [x] **26.x ships deobfuscated**, so no mapping file is needed there.

### C. After the rendering work
- [x] **Panorama overlays are missed.** A version's panorama — and a modded one
      — can have still images laid over it in game; those are not being drawn.
- [x] **New-instance modals: cancel/back closes everything** instead of going
      back to the modal it came from.
- [x] **The icon picker takes a while to fill in** every time it is opened.
- [x] **Censor the access token, the xuid and the like in the logs** as `****`.
- [x] **An imported modpack should show the modpack's icon.**

### D. The friends panel
- [x] **The status dropdown is MY OWN status** — the one reported through the
      API — not a filter over the list.
- [x] **"Search or add by username"**: the box searches the list it is over; the
      Add button (or Enter) does not add straight away — it opens the player's
      details first.
- [x] **A player details modal**: on the left their skin as a player render,
      the same as the skins page's main render, with their cape and no random
      animations. On the right, the same head/name/status line the list shows,
      and under it a remove-friend button, a NameMC button (their uuid's page),
      and a label saying whether they have used Redstone Launcher before and on
      what day — detected on the server.
- [x] **The list's remove button becomes an info button** that opens that page.

### E. Suggestions
- [x] **A Suggestions tab in settings**, with a form icon, the blurb about not
      needing sketchy websites for things a launcher should include, an input
      section and a submit button.
- [x] **A confirm modal** on submit, and a premium account is required — the
      server verifies it.
- [x] **`viewSuggestions("password")` in devtools** for admins, against a
      password the server holds in a file that is not in git.
      (`viewAdmin("password")` too — suggestions are one panel of several.)
- [x] **An admin page** listing suggestions like the accounts page: the
      submitter's name, their face, the title; clicking one shows the body.
      It holds no layout of its own: it asks the relay what panels exist and
      draws them, so a second panel is a change to the relay alone.
- [x] **Admin actions**: time out the submitter (and every account of theirs)
      from submitting for a set period; accept or deny with a reason.
- [x] **A submitter sees their own suggestions and their status.**

### F. Icons for a project
- [x] **Mods, resource packs and the rest should offer their Modrinth or
      CurseForge icon and banner, and their gallery images** — clicking the icon
      first shows a choice between the in-file icon, the site icon, the banner
      and the gallery, and only then the cropper.
- [x] **Creating an instance from a mod or modpack only shows Modrinth results.**
      Both sites are searched now, and a CurseForge pack or mod installs the
      same way. A CurseForge pack cannot be set up as a *server* — that means
      reading its manifest and working out which mods are client-only, which
      the launcher only knows how to do for a .mrpack — so that one option is
      greyed out with the reason on it.
- [x] **The + button can open more than one new-instance modal.**

### G. The new-instance flow
- [x] **Keep the per-version banners.** Kept on disk, and the snapshot shape
      of the wiki's path (`25w31a.jpg`) is tried as well as the release one.
- [x] **"Set it up myself" starts with a version picker**: a card per version
      with the wiki banner behind it and the rendered version icon above the
      name.
- [x] **A "latest snapshot" card**: the icon of the newest version named in the
      JSON even if it is not out yet, over the newest snapshot's banner
      (`.../26.4-snapshot-2.jpg`, `.../26.3-pre1.jpg`, `.../26.3-rc1.jpg`).
- [x] **A "select snapshot" button** bottom-left, beside Continue bottom-right
      and outside the scrolling area, opening the same modal listing every
      snapshot with no icons or banners.
- [x] **Continue goes to the same kind of page for loaders**, their icons being
      the loaders' icons and the backgrounds their logos' edge pixels stretched.

### H. The skin editor
- [x] **The colour picker takes no hex** and forgets the colours just used.
      A hex box beside the swatch, and a Recent row kept across sessions.
- [x] **The fill tool has no tolerance** for nearly-equal colours.
- [x] **Delete does nothing to a selected area.** Delete, and Ctrl+A, Escape.
- [x] **No copy or paste of a selection.** Copy, Cut and Paste, on the
      selection bar and on Ctrl+C / Ctrl+X / Ctrl+V.
- [x] **Moving a selection leaves the original behind** until the button is
      released; the original should be shown in place while it moves.

### I. Cloud skins
- [x] **A cloud-synced skin cannot be deleted at all.** Deletions are recorded
      and travel with the library, so one stays deleted — here and on the
      account's other computers. The image itself stays on Mojang's servers,
      because texture ids are permanent, and the dialog says so.
- [x] **Editing a cloud-saved skin saves a new one** instead of changing it.
      The merge matches on the skin's id as well as its pixels, so an edit is
      still the same skin; the image it was before is retired with it.

### J. The loading indicator
- [x] **Replace every page's spinner** with a 4×4 grid of blocks that loops
      round: `#RP# / P##R / R##P / #PR#`, where `#` is empty, `R` is a redstone
      block and `P` a piston facing the redstone block beside it. The top piston
      extends — swapped for the headless piston with its head sliding along
      ahead of the redstone block — giving `RHP# / P##R / R##P / #PR#`, then the
      next one fires while the first retracts, round and round. Real textures.

### K. The skin renders
- [x] **Not every skin render has the physics** — the skin editor's does not.
      *The three in the editor that are only looked at — the image import, the
      merge preview and the creator — have it now. The paintable one is
      deliberately left out: springing back to the front while you are drawing
      on the back of a head is not help, and a flick carrying on under the
      brush is worse.*
- [x] **Stabilising a fling eats its momentum.** It should keep spinning and be
      levelled separately.
      *They were already separate — a flick with no lift in it runs down at
      exactly the same rate as one that gets levelled — so what was wrong was
      how long a flick lasts at all: it halved every 0.4s and was standing
      still inside two and a half seconds, which is about as long as the
      levelling takes, so the two read as one thing. A flick is still turning
      at 1.7 rad/s two seconds later now, and still going when the spring takes
      it home.*
- [x] **A random animation must not start while the render is being moved.**
      Only after it has been left alone in the default position for a while, and
      then at random intervals; playing one by hand from devtools resets the
      timer.
      *Being dragged was the whole test, which let a gesture start on a figure
      still spinning from a flick, halfway home, or turned to its back and sat
      on. The physics now says when it last came to rest facing forward with
      nobody on it, and a gesture wants six seconds of that. One played by hand
      from devtools starts the wait again.*

---

## 0. Round 20

### Heads
- [x] **Store one 8×8 head texture, not a cache per size.** Right now a 38×38,
      a 34×34, a 32×32, a 24×24 and so on get written for the same player. Build
      the 8×8 face+hat composite once and let the page draw it at whatever size,
      unsmoothed — the texture itself never changes size.

### Pixel art
- [x] **Low-resolution icons should render sharp everywhere**, not just player
      heads: mod icons, resource-pack icons, and the same image when it has been
      set as an instance's icon.

### The icon picker
- [x] **The panorama drags the wrong way** — grabbing and pulling turns it in
      the opposite direction (or by the wrong amount).
- [x] **A server added after the picker was opened doesn't appear.** Pick an
      icon, add and ping a server, and that server's icon still isn't offered.
- [x] **Allow zooming out in the cropper** when part of the image is outside the
      crop area.
- [x] **Hold right-click on an icon to preview it larger**, so you can tell what
      it is.

### Version-based default icons
Unparked — *"Do the icons and the block / item model rendering aswell. Maybe get
the jar when getting it anyway for the default skins."* The full spec is in
§Round 20 Appendix below; this is the work list.

- [x] **Keep the client jar that the default-skins build already downloads**,
      instead of throwing it away, so the icon renderer has one to read.
- [x] **A ranged zip reader**, so a version whose jar is not on disk costs a few
      hundred kilobytes of range requests rather than a 40 MB download.
- [x] **Resolve a version to an icon**: fetch `versions.json`, order the entries,
      apply the carry-forward rule, the half-year staleness guard, the snapshot
      rule and the too-old-release rule.
- [x] **Flatten a model out of the jar**: walk the `parent` chain, merge
      `textures` and `elements`, resolve `#refs`, and read the texture PNGs —
      from the 1.13 jar when the version is below 1.14.
- [x] **Render it**: an isometric cube for a block (top lit, right shaded),
      the flat texture for an item.
- [x] **Bundle the three fallback icons** (release, snapshot, old launcher)
      rather than hot-linking the wiki.
- [x] **A new instance with no icon gets its version's icon.**
- [x] **The icon picker offers it too.**

### A blocks-and-items section in the icon picker
Asked for once the renderer existed anyway: *"expand it to its own section at the
icons too (list all the models and add a search bar. And also support different
block states etc) And support per instance modded / resourcepacked item/block
models aswell."*

- [x] **An asset layer that stacks sources the way the game does**: enabled
      resource packs first (in their own order), then mods, then the client jar,
      so a pack or mod that replaces a model wins.
- [x] **Index every model** in those sources — `models/block/*.json` and
      `models/item/*.json`, across namespaces, not just `minecraft`.
- [x] **A searchable grid** of them in the picker, rendered lazily: a jar holds
      thousands of models and they cannot all be rendered up front.
- [x] **Block states**: read `blockstates/*.json` so a block with variants
      (axis, half, facing, age…) can be picked in the state you want, with the
      variant's own `x`/`y` rotation and `uvlock` applied.
- [x] **Arbitrary models, not just cubes** — the renderer has to draw whatever
      `elements` the model declares, with per-face textures, UVs and rotations.

---

## Round 20 Appendix — version-based default instance icons

A manually created instance currently gets the generic launcher icon. Instead
its default should say which version it is.

**Where the mapping comes from.** `versions.json` at the root of this
repository, fetched at runtime so the list can be updated without shipping a
launcher build. It maps a version to a model path, with the kind in the prefix:

```json
{ "26.2": "block/sulfur", "1.21.11": "item/diamond_nautilus_armor", … }
```

Entries currently run from `1.3.1` up to `26.4`.

**Resolution rules.**
- A version listed in the JSON applies to **every later version** until another
  entry takes over. So if the JSON names `1.21.9` but not `1.21.10`, then
  `1.21.10` uses `1.21.9`'s icon.
- **Staleness guard:** if the newest applicable entry was released more than
  roughly half a year before the version being resolved, fall back to the plain
  release icon rather than showing something that is clearly from an older era.
- **Snapshots** get the snapshot icon, not a per-version block.
- **Old releases** (older than the first JSON entry) get the old launcher icon.

**Rendering the icon.** Produce an isometric render in the style of the wiki's
block renders (see <https://minecraft.wiki/w/Help:Isometric_renders>, e.g.
<https://minecraft.wiki/images/Sulfur_JE1_BE1.png>): a cube drawn in isometric
projection with the top face lit, the left face at base brightness, and the
right face shaded.
- **Blocks:** load the block model from the jar and render it — which means
  honouring custom models and walking `parent` chains, not assuming every block
  is a full cube with one texture on all six faces.
- **Items:** render the item texture / item model flat, with no isometric cube.
- **Texture source:** take textures from the version's own jar, except **below
  1.14**, where the 1.13 jar supplies the textures while the models still come
  from the version itself.

**Picker integration.** The resolved version icon should also be selectable from
the icon picker, like the panorama and server icons are.

---

## Round 19

- [x] **A pack's own panorama.** If an instance has resource packs or mods that
      replace the title-screen panorama, offer that one in the icon picker too.
- [x] **Re-hovering the same card still cuts the ease short.** Unhover then
      hover the same skin again and it snaps instead of carrying on.
- [x] **The cards should come back the same way the big render does** rather
      than with their own ease.
- [x] **The big render sometimes fails to settle facing forward**, ending up
      slightly turned.

---

## 0. Round 18

### Instances
- [x] **Grid view rows overlap.** Cards in the second row and below are cut off
      — the rows aren't given enough height.
- [x] **Play and folder should sit side by side** on a card, not stacked.
- [x] **Some places still show the old remote default icon**, e.g. the icon
      section in an instance's settings.

### Refreshing
- [x] **Rebuild in the background and swap in one go.** A refresh currently
      fades out, comes back empty, and then fills in — most visibly when
      tabbing away and back. Instance list, server list and both detail views.

### The player render
- [x] **Panorama icons aren't rendered as panoramas** and can't be spun.
- [x] **Hovering a second card cuts the first one's ease-out short** instead of
      letting it finish.
- [x] **Keep the figure vertically centred when spinning fast** — it should
      pull its own pitch back toward level rather than drifting up or down.
- [x] **The small card renders need the same treatment**: the spin physics, the
      arms going out, and the pitch stabilising — spinning freely first and
      only then settling.

---

## 0. Round 17

- [x] **The whole launcher freezes the first time skins load.** Building the
      default-skin set unzips a ~25 MB client jar with AdmZip, which is
      synchronous — on the main process that stops every window. Move it to a
      worker thread, and stop re-reading/re-parsing the cache file on every
      single head.
- [x] **The hat layer comes out the wrong size.** sharp applies `composite`
      AFTER `resize` whatever order you call them in, so the 8×8 overlay was
      pasted at native size into the corner of the resized face.
- [x] **Adding a friend empties the box and nothing appears in Outgoing.**
      The input is cleared whether or not it worked, and there is no visible
      sign of the request landing.
- [x] The head beside the username box should be the selected account's until
      you type something.

---

## 0. Round 16

- [x] **Import from Lunar Client.** Its accounts live in
      `.lunarclient/settings/game/accounts.json` (the same shape the Minecraft
      launcher uses), and the Minecraft versions it has downloaded are the
      folders under `.lunarclient/offline/`. Lunar keeps no local skin library,
      so there is nothing to import there.
- [x] **Build player heads ourselves** instead of pointing an `<img>` at
      minotar / mc-heads. Those answer a rate limit with HTTP 200 and a default
      Steve, so the lists quietly filled with the wrong faces. Composite the
      face at (8,8) with the hat layer at (40,8) from the skin Mojang is
      actually serving, and cache by texture hash.
- [x] Offline accounts get their calculated default out of the full modern set
      (Ari, Efe, Kai, Makena, Noor, Sunny, Zuri as well as Steve and Alex), by
      the same rule the skins page uses — not just one of the legacy two.
- [x] An offline account that has a skin in this launcher shows THAT skin's
      face everywhere a head appears, and the heads redraw when it changes.
- [x] Build the default skins once at startup rather than warming them lazily.
- [x] Offline accounts get the same skins page as premium ones — same library,
      same reset, same apply and undo — minus capes, cloud saving and syncing,
      none of which they can have.

---

## 0. Round 15

### The player render
- [x] **The cape sits inside the head while idling.** Fine during clips, wrong
      in the idle — so the reparenting onto the body is landing the cape at the
      wrong local offset somewhere the idle path goes through.
- [x] **The spin physics is far too forceful**, and the arms fly OUTWARD when
      they should be trailing: spinning one way should drag the hands the other
      way, like actually spinning on the spot. Cut the outward component right
      down and let the trail lead.
- [x] **Hovering a card preview starts in the wrong pose**, then slides back —
      the first frames read a huge turn rate, so the arms jump out and settle.

### Importing
- [x] Show imported skins as the skins page shows them: proper cards.

### Players page
- [x] The page still ends short, and now only re-fits when an account is added.
      Resizing or arriving on the page should re-fit it.
- [x] Offline accounts try to refresh and then report "sign-in expired" — they
      have nothing to refresh.
- [x] A strip above the sticky "Add New Player" bar still shows the rows
      scrolling behind it.

### Friends panel
- [x] A player head beside "Add by username", updating as the name is typed.
- [x] Adding a friend reloads the whole panel.
- [x] The username field should be the same height as the Add button.
- [x] A status filter dropdown after the "Friends" title.

---

## 0. Round 14 — player render feel, and the skins grid

- [x] **Clamp the skin render's vertical rotation.** The card previews (NOT the
      3D skin editor) can currently be spun right over the top and under the
      bottom. Limit the pitch to just past "you can see the top / bottom
      clearly" and no further. — 55° either side of level, on the big render
      and the card previews; the editor's viewer is untouched.
- [x] **Physics while spinning.** Rotating the model should throw the limbs
      around a little: arms trailing the rotation, the cape caught by the
      spinning air, the head lagging too.
- [x] **Parent the cape to the body** in the animation system, so a body
      stretch stretches the cape with it and a body move takes it along, rather
      than the cape being animated as a sibling.
- [x] **"Add skin" is wider than the grid.** It spans the full row while the
      skin cards stop short of it — it should end where they end.

---

## 0. Round 13

- [x] Panorama: download it from Mojang when it isn't on disk, and look in
      every instance's version folders, not just one named after the version
- [x] Modrinth App accounts and skins came back empty — app.db is in WAL mode,
      so copying app.db alone snapshots a database with no rows (and no schema)
      in it at all. Copy the `-wal`/`-shm` sidecars.
- [x] Find the Modrinth App by its database, not by a profiles folder that
      `settings.custom_dir` may have moved
- [x] Read saved skins from `custom_minecraft_skin_textures` (PNG blobs) and
      from the Minecraft launcher's `launcher_custom_skins.json` — no launcher
      keeps them as loose PNG files
- [x] Show accounts/skins that are already here rather than hiding them, so
      "none found" means none found
- [x] Skins page: put pixel-similar skins next to each other by default, so
      variations of the same skin group together

---

## 0. Round 12

### Importing (stop guessing — read the actual source)
- [x] Modrinth App: find out how it REALLY stores profiles instead of guessing
      at the schema. Version and loader are still wrong much of the time
- [x] No launcher's instance icons come through at all

### Friends
- [x] Use the launcher's existing player-head rendering, not the sample's
- [x] The panel's names/icons are tiny next to the account rows
- [x] Switching accounts must mark the previous one offline
- [x] Switching to an offline account only blanks the list — changing tabs
      brings the old account's data back
- [x] The list reorders a moment after presence arrives

### Players page
- [x] "Add New Player" is sticky but sits OVER the scroll area — rows show
      through above and below it, with the shadow of the row behind

### Settings
- [x] Import skins / import accounts can't be started from anywhere
- [x] The font dropdown still spans the full width
- [x] The colour cards have no titles
- [x] A refresh that needs a fresh sign-in is swallowed — surface it

### Layout
- [x] Pages are still cut off; it only corrects itself after visiting Settings
      or resizing, so the fit isn't being applied everywhere on load

### Icons
- [x] Panorama is still grey and NOTHING is logged, in either console

### Skins
- [x] When "Add skin" is alone on its row it should take the whole row

---

## 0. Round 11

### Importing
- [x] Modrinth App: version is found now, but the loader still comes back
      "vanilla" for an obvious modpack

### Onboarding
- [x] The "Your instances" step points at the wrong place on the instances page

### Icons
- [x] The version panorama is still fully grey
- [x] Round corners should be a SLIDER (square → slightly rounded → circle),
      not an on/off toggle

### Skins page
- [x] Applying a skin still blanks the skin renders for a moment
- [x] Leaving the skins page flashes the main render white for under a second

### Settings
- [x] Drop the description under the "share skins between accounts" toggle —
      only sections get descriptions
- [x] Pooled skins must never be cloud-saved against the wrong account
- [x] Theme tab: the colour pickers and hex inputs span the full page width;
      they should be cards side by side
- [x] The version line at the bottom clips off-screen — sometimes only its top
      2-3 pixel rows show

### Layout
- [x] Scroll areas still leave a gap at the bottom on home, instances, the mod
      browser, servers, skins and players

### Instances
- [x] A mod's "change version" button appears late
- [x] Tabbing out of the launcher and back reloads the instance detail
- [x] The mod icon changes depending on whether change-version has loaded —
      the platform it came from is already known, so cache it instead of
      re-checking every time
- [x] Grid view: cards overlap and aren't centred in their cells

### Players page
- [x] "Add new player" should stick to the top, like the headings on the skins page
- [x] A friends panel down the right using Minecraft's friends API: list with
      presence, tabs for friends / incoming / outgoing, and a badge on incoming

---

## 0. Round 10

### Instance creation
- [x] The sidebar "+" opens the OLD creator from any page other than Instances
- [x] Starting an instance from a mod must limit the version AND loader lists to
      what that mod actually supports
- [x] "Import from another launcher" opened from the creation chooser should pick
      ONE instance, not mass-import like the Settings/tour one

### Importing
- [x] Rebuild the import UI to look like the mod/modpack search — icons, rows,
      the same styling
- [x] Modrinth App: "doesn't record the Minecraft version" DISABLES the row
      entirely. Find where the version really lives instead of giving up
- [x] Vanilla launcher versions are ids, not versions:
      `fabric-loader-0.16.14-1.20.1`, `1.12.2-forge-14.23.5.2860`,
      `1.19.2-forge-43.1.1`, `vivecraft-1.19.2-jrbudda-VR-2-b8`. Parse the real
      MC version + loader out of them, and carry the version jar across so the
      imported instance can actually launch
- [x] Vanilla snapshot installations are not listed at all
- [x] Unnamed installations show a 32-char hash as their name
- [x] Player profiles / accounts still can't be imported in practice — check the
      path end to end
- [x] Import skins too, after the account (Modrinth, vanilla and others keep them)

### Onboarding
- [x] First launch: a welcome panel ("Welcome to Redstone Launcher…") before the
      tour, and before it when started from Settings too
- [x] After the welcome: offer account import; if no accounts were found in any
      launcher, show the sign-in from the Accounts page instead
- [x] Clicking the highlighted item must NOT auto-advance the tour
- [x] "Skip this" should read "Next"
- [x] The import modal's blur covers the corner where the top bar meets the
      sidebar — same for the tour-end modal

### Mod browser / project pages
- [x] Opening a project page from an instance doesn't load downloads, followers,
      creator or summary
- [x] Project title is too big (see screenshot)

### Icons
- [x] The version panorama icon source just shows grey

### Skin animations
- [x] `--flip` is the right way round — regenerate with it
- [x] After a devtools-played animation the hand idle never resumes
- [x] Returning to idle snaps. It should ease the hands to the point in the idle
      where they are closest to the body, then carry on from there
- [x] Only start a random animation when the idle has the hands closest to the
      body, ease into the clip's first pose, then play it

---

## 0. Round 9

- [x] **The Blockbench animations were badly broken** — positions applied as
      absolute instead of rest-relative, so the figure sat low and collapsed
      into itself; every clip looped forever instead of playing once.
- [x] Reloading skins/capes looked like a full page reload, and the button kept
      spinning after the work had finished
- [x] Reset skin / reset cape cards removed from the lists (the headings have
      buttons now)
- [x] Onboarding: "click this" text was red on red, and read as filler
- [x] Onboarding: two tours could start at once
- [x] Onboarding: clicking a pinned instance opened it and killed the tour
- [x] Onboarding: ended on Settings with no send-off; now finishes and goes home
- [x] Icon picker: everything goes through the cropper, so nothing is stretched
- [x] Icon picker: mod/pack cells previewed the CurseForge banner but picked the
      jar icon
- [x] Icon picker: dragging worked but nothing said so; wheel zoom added
- [x] Mod icons no longer flash a wrong image before the real one loads
- [x] Resourcepacks tab always shown — every instance can take a resource pack

**Answered, not a bug:** the cloud badge means "this skin is on *Mojang's*
servers", not "synced between your computers". There is no account system or
server-side storage in this launcher — the skin library is a local
`skinlibrary.json`, and `relay-server` is a Minecraft TCP relay with no API.
Syncing libraries across machines would need a backend that does not exist yet.

---

## 1. Regressions — shipped before, reported still broken

- [x] **Modpack instances don't get the modpack icon.** Reported three times.
      Both `icon = data:image/png;base64,...` sites in `backend/main.js` were
      patched; the icon still never lands on the instance. Needs tracing from
      `mrpack()` through profile save, not another blind patch.
- [x] **Grid view is a single full-width column,** not a grid. Screenshot shows
      stacked rows at 100% width.
- [x] **Scroll areas still cut off mid-page.** `fitheight.js` replaced the
      `calc(100vh - N)` heights but the panes are still wrong.
- [x] **Crash modal shows the whole log** instead of the crash report.
      `reportInstanceCrash` sends `report` and `tail`; the modal is rendering the
      tail even when a report exists.
- [x] **Mod browser persists the active type tab.** Query restore now works, but
      the tab should only be restored when arriving via back-navigation
      (`performance.getEntriesByType('navigation')[0].type === 'back_forward'`),
      never on a fresh visit.
- [x] **Onboarding tour dies when a sidebar tab is clicked.** It should survive
      the navigation, carry over to the new page, and on each tab both *prompt*
      the click and *explain* what the tab is.
- [x] **Onboarding highlight is smaller for the Skins and Settings tabs.** Their
      selectors (`a[href="profile-manager.html"]`, `a[href="settings.html"]`)
      match an `<a>` that wraps only the `<i>`; every other row's `<a>` wraps the
      whole `<li>`. Highlight the `<li>` instead.
- [x] **Settings shows the app version as `...`** in dev mode, even though the
      logs report 1.17.0.
- [x] **Server merge doesn't group same-IP entries.** Servers that share an IP
      but differ in name should render as `NAME A / NAME B / NAME C`, with the IP
      under the name line and the instances that have it listed below that.
- [x] **Opening a modpack instance from the instances list just reloads.**
      Opening the same instance from the sidebar works.
- [x] **Modrinth App instances are not found by the importer.**
- [x] **Skins-page bounce-back is too fast and too short.** Wait 3–4 s before
      returning (currently 2.2 s) and return more slowly.

## 2. New work

### Instances & servers
- [x] Replace every remaining Electron `confirm`/`alert` with a launcher modal.
      Start with the instance-delete confirm; `pmConfirm` already exists in
      `profile-manager.html` and should be promoted to a shared helper.
- [x] **Actually delete instance files on delete.** Deleting an instance and then
      importing one with the same name surfaces the deleted instance's logs, so
      the directory is surviving.
- [x] **Instance/server creation type selector**, styled like the sync instance
      picker, offering: custom setup (the current creator, stripped down), mod or
      modpack, upload a modpack, import an instance.
- [x] **Mod-or-modpack search** in that same style — mostly modpacks but mods
      too, sorted by downloads. Choosing a *mod* gives the new instance that
      mod's icon and name and opens the custom setup pre-filled to the mod's
      latest supported version.
- [x] **Play button becomes "Cancel" while launching** and cancels the launch
      when clicked, before it turns into "Stop".
- [x] **Stop instance tabs from refreshing while modpack mods download** — with
      the Mods tab open it lags badly.
- [x] **Auto-select the newest version** in the modpack install picker.
- [x] **Import player refresh/access tokens** from other launchers, alongside the
      instance import.

### Skins & capes
- [x] **Cape selection is over-cached.** Applying a cape still shows the old one
      as selected; after a reload the list is right but the 3D render is still
      wrong; it survives an app restart.
- [x] **Skin upload can stamp apply/undo onto the actually-selected skin.**
- [x] **Skin upload sometimes forgets to set the skin back,** and triggers an
      annoying full reload.
- [x] **Cloud icon should show the skin's location on Mojang's servers** once it
      has been uploaded.
- [x] **Add a skin from its Mojang texture URL / id.**
- [x] **Edit-skin menu shows the Mojang texture id** when uploaded, and lets you
      set it when not — verifying the texture actually matches and warning that
      setting it will override.
- [x] **Don't reload capes on every skins-page open** (rate limiting makes them
      vanish). Add reload buttons next to the "Capes" and "Your Skins" title rows.
- [x] **Reset buttons next to those reload buttons** — skins resets to the default
      skin, capes removes the cape. Both are removed from their lists but stay
      applyable/undoable exactly as now.

### Animations tooling
- [x] **`bbmodelconvert.js` at the repo root**, separate from the launcher: run it
      with a path to a `.bbmodel` and it converts every animation in the file into
      the random skins-page animations, saved where the Electron app can read them.
- [x] **Devtools commands `playerRenderAnimList()` and
      `playerRenderAnimPlay("animationname")`.**

## 3. Investigations — diagnose before changing anything

- [x] **NeoForge installs the wrong version.** Create+ crashes on launch here but
      runs in other launchers. The launch line carries
      `--fml.neoForgeVersion 21.1.1` while the pack's mods require `[21.1.169,)`,
      ending in
      `NoClassDefFoundError: net/neoforged/fml/loading/moddiscovery/ModFileParser$MixinConfig`.
      So the pack's `loaderVersion` isn't reaching the installer — find where it's
      dropped.
- [x] **CurseForge mod downloads return 500** and show "unavailable", even though
      the Cloudflare Worker is up. The worker only 500s from its outer `catch` or
      the "Unable to fetch download URL" branch, so identify the failing request
      before touching the worker.

---

## 4. Done in the previous rounds

Kept for the record so nothing gets re-reported as missing.

- [x] Top toolbar draggable across the whole bar, not just the title text
- [x] Mod browser restores the search query when navigating back
- [x] Play button not clickable while an install is running
- [x] Modpack install reuses the existing progress UI instead of its own bar
- [x] "Update all" on the instance and server mod tabs
- [x] Modpack install offers instance *or* server
- [x] Install button opens the versions tab with a version/target modal
- [x] Browsed skins detect slim vs wide (MineSkin's list response has no variant
      field; read off the pixel column at `x=55`, `y=20..32`)
- [x] Cloud button pinned top-right, above the drag layer, with a real modal
- [x] Cloud badge no longer renders over everything (`isolation: isolate`)
- [x] Bounciness and momentum on the player render's return-to-centre
- [x] Drag-reorder works away from the extreme page edge
- [x] Unmoderated-API warning on the skin browser
- [x] Screenshots thumbnailed via `sharp` instead of rendering full-size
- [x] Crop / circle-mask on a selected screenshot, defaulting on for opaque squares
- [x] Version banner section (`minecraft.wiki/images/<version>_banner.png|jpg`,
      png preferred, nothing shown if neither exists) plus the seven edition icons
- [x] Version panorama, facing forward, with a stitched crop view
- [x] Server-list merge mode across instances
- [x] Crash modal on unexpected instance exit
- [x] Queued cloud uploads that respect the rate limit
- [x] Import modal for Modrinth / CurseForge / MultiMC / Prism / vanilla
- [x] First-launch onboarding tour of the sidebar, both re-runnable from Settings
- [x] Slim/wide toggle on the skins-page rename dialog
- [x] Auth refresh consolidated behind one throttle (the 429 storm)
- [x] Config sync stops severing `servers.dat` hard links on every sync
