// Cross-platform desktop-shortcut creation for Redstone Launcher.
// Shortcuts invoke the app's deep-link protocol (redstonelauncher://…); the main
// process navigates to the right page and performs the action. Windows uses a
// .url internet shortcut, Linux a .desktop file, macOS a tiny .app bundle. Icons
// are embedded by wrapping the PNG into .ico / .icns (both formats can hold a
// raw PNG), so no native image library is needed.
import fs from "fs";
import path from "path";
import os from "os";
import { app } from "electron";
import { execFile } from "child_process";
import { promisify } from "util";

// Everything this module runs outside the process is slow -- starting
// PowerShell alone is the better part of a second -- and the main process is
// the one that answers every window. Run it, wait for it, but never BLOCK on
// it: execFileSync froze the whole launcher while the desktop icon was being
// rewritten, for as long as a shortcut took each, and there could be three.
const run = promisify(execFile);

// --- PNG → .ico (single image; ICO may embed a PNG payload directly) ---
function pngDimensions(png) {
  // IHDR width/height are big-endian uint32 at offsets 16 and 20.
  try { return { w: png.readUInt32BE(16), h: png.readUInt32BE(20) }; } catch { return { w: 256, h: 256 }; }
}
function pngToIco(png) {
  const { w, h } = pngDimensions(png);
  const header = Buffer.alloc(6);
  header.writeUInt16LE(0, 0);        // reserved
  header.writeUInt16LE(1, 2);        // type: icon
  header.writeUInt16LE(1, 4);        // image count
  const entry = Buffer.alloc(16);
  entry.writeUInt8(w >= 256 ? 0 : w, 0);
  entry.writeUInt8(h >= 256 ? 0 : h, 1);
  entry.writeUInt8(0, 2);            // colors in palette
  entry.writeUInt8(0, 3);            // reserved
  entry.writeUInt16LE(1, 4);         // color planes
  entry.writeUInt16LE(32, 6);        // bits per pixel
  entry.writeUInt32LE(png.length, 8);
  entry.writeUInt32LE(6 + 16, 12);   // offset to image data
  return Buffer.concat([header, entry, png]);
}
// --- PNG → .icns (embed as an 'ic08' 256px PNG entry) ---
function pngToIcns(png) {
  const type = Buffer.from("ic08", "ascii"); // 256×256 PNG
  const entryLen = 8 + png.length;
  const entryHdr = Buffer.alloc(8);
  type.copy(entryHdr, 0);
  entryHdr.writeUInt32BE(entryLen, 4);
  const body = Buffer.concat([entryHdr, png]);
  const magic = Buffer.from("icns", "ascii");
  const fileHdr = Buffer.alloc(8);
  magic.copy(fileHdr, 0);
  fileHdr.writeUInt32BE(8 + body.length, 4);
  return Buffer.concat([fileHdr, body]);
}

function iconsDir() {
  const d = path.join(app.getPath("userData"), "shortcut-icons");
  fs.mkdirSync(d, { recursive: true });
  return d;
}
function safeName(s) { return String(s || "shortcut").replace(/[<>:"/\\|?*\x00-\x1f]+/g, " ").trim() || "shortcut"; }

function buildDeepLink({ kind, id, name, action }) {
  const p = new URLSearchParams();
  if (kind === "server") { p.set("name", name || id); }
  else { p.set("id", id); if (action) for (const [k, v] of Object.entries(action)) if (v != null && v !== "") p.set(k, String(v)); }
  return `redstonelauncher://${kind}?${p.toString()}`;
}

// pngBuffer: optional Buffer with the chosen icon (PNG).
// Returns { path, iconPath } — iconPath is the on-disk icon file (so it can be
// rewritten later for auto-updating icons), or null when no icon was set.
export function createShortcut({ kind, id, name, action, pngBuffer }) {
  const label = safeName(name || id);
  const url = buildDeepLink({ kind, id, name, action });
  const desktop = app.getPath("desktop");
  fs.mkdirSync(desktop, { recursive: true });

  if (process.platform === "win32") {
    let iconLine = "", iconPath = null;
    if (pngBuffer) {
      iconPath = path.join(iconsDir(), `${label}.ico`);
      fs.writeFileSync(iconPath, pngToIco(pngBuffer));
      iconLine = `IconFile=${iconPath}\nIconIndex=0\n`;
    }
    const file = path.join(desktop, `${label}.url`);
    fs.writeFileSync(file, `[InternetShortcut]\nURL=${url}\n${iconLine}`);
    return { path: file, iconPath };
  }

  if (process.platform === "darwin") {
    // Minimal .app bundle whose executable opens the deep link.
    const appDir = path.join(desktop, `${label}.app`);
    const macos = path.join(appDir, "Contents", "MacOS");
    const res = path.join(appDir, "Contents", "Resources");
    fs.mkdirSync(macos, { recursive: true });
    fs.mkdirSync(res, { recursive: true });
    const hasIcon = !!pngBuffer;
    let iconPath = null;
    if (hasIcon) { iconPath = path.join(res, "icon.icns"); fs.writeFileSync(iconPath, pngToIcns(pngBuffer)); }
    fs.writeFileSync(path.join(appDir, "Contents", "Info.plist"),
      `<?xml version="1.0" encoding="UTF-8"?>\n<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">\n<plist version="1.0"><dict>\n<key>CFBundleName</key><string>${label}</string>\n<key>CFBundleExecutable</key><string>run</string>\n<key>CFBundlePackageType</key><string>APPL</string>\n${hasIcon ? "<key>CFBundleIconFile</key><string>icon</string>\n" : ""}</dict></plist>\n`);
    const run = path.join(macos, "run");
    fs.writeFileSync(run, `#!/bin/bash\nopen "${url}"\n`);
    fs.chmodSync(run, 0o755);
    return { path: appDir, iconPath };
  }

  // Linux .desktop
  let iconPath = null;
  if (pngBuffer) { iconPath = path.join(iconsDir(), `${label}.png`); fs.writeFileSync(iconPath, pngBuffer); }
  const exec = `"${process.execPath}" "${url}"`;
  const file = path.join(desktop, `${label}.desktop`);
  fs.writeFileSync(file,
    `[Desktop Entry]\nType=Application\nName=${label}\nExec=${exec}\n${iconPath ? `Icon=${iconPath}\n` : ""}Terminal=false\nCategories=Game;\n`);
  try { fs.chmodSync(file, 0o755); } catch { /* ignore */ }
  // Mark trusted (GNOME) so it's clickable without the "allow launching" prompt.
  return { path: file, iconPath };
}

// Rewrite an existing shortcut icon file in place with a new PNG, re-encoding to
// whatever format the icon path expects (.ico / .icns / .png). Used to keep a
// shortcut's icon in sync with its source (e.g. an instance server's icon).
export function rewriteIcon(iconPath, pngBuffer) {
  if (!iconPath || !pngBuffer) return false;
  try {
    const ext = path.extname(iconPath).toLowerCase();
    if (ext === ".ico") fs.writeFileSync(iconPath, pngToIco(pngBuffer));
    else if (ext === ".icns") fs.writeFileSync(iconPath, pngToIcns(pngBuffer));
    else fs.writeFileSync(iconPath, pngBuffer);
    return true;
  } catch { return false; }
}

// ── The launcher's own icon, outside the launcher ───────────────────────────
//
// Setting a window's icon changes it in the taskbar while the app is running
// and nowhere else, which is why the icon on the desktop stayed red. The
// desktop entry has to be told separately, and each platform keeps it
// somewhere different:
//
//   Windows — the installer leaves a .lnk, whose icon lives inside the
//     shortcut file. A .lnk is a COM object, so it is rewritten through the
//     Windows Script Host, the way any installer would.
//   Linux — a .desktop file with an `Icon=` line, rewritten in place.
//   macOS — the icon belongs to the .app bundle and is signed with it;
//     nothing here touches that, and it is reported as untouched rather than
//     silently doing nothing.
//
// Returns the files it managed to change, so the launcher can say what
// happened instead of claiming more than it did.
// A name of its own for each version of the icon.
//
// Both shells cache an icon against the file it came from, so rewriting the
// same `app.ico` or `app.png` left the old picture on the desktop until the
// cache happened to be rebuilt -- which is why a change of theme was not
// visible out there until a reboot. A path that has never been seen before
// cannot have a cached icon, so each write gets a fresh name and the ones
// before it are cleared away afterwards.
function freshIconPath(dir, ext) {
  return path.join(dir, `app-${Date.now().toString(36)}${ext}`);
}
function sweepOldIcons(dir, ext, keep, stillUsed = null) {
  let names = [];
  try { names = fs.readdirSync(dir); } catch { return; }
  // Exactly the names freshIconPath makes, plus the single fixed name used
  // before it. An instance's own shortcut icon is `<label>.png` and must not
  // be caught by this, however the instance happens to be called.
  const mine = new RegExp(`^app(-[0-9a-z]+)?\\${ext}$`);
  for (const n of names) {
    if (!mine.test(n)) continue;
    const full = path.join(dir, n);
    if (full === keep) continue;
    // A shortcut still points at it -- one this run did not change. Deleting
    // it is the blank-page icon on the taskbar.
    if (stillUsed && stillUsed.has(path.resolve(full).toLowerCase())) continue;
    // Still referenced by a shortcut that was not ours to change: leaving a
    // few stale files behind is better than blanking somebody's icon.
    try { fs.unlinkSync(full); } catch { /* it will go next time */ }
  }
}

// Tell Explorer that THESE shortcuts changed, so it re-reads them rather than
// redrawing from its cache whenever it happens to get round to it.
//
// This used to send SHCNE_ASSOCCHANGED, which says "file associations have
// changed" -- and the shell answers that by throwing away its icon cache and
// rebuilding every icon on the desktop. Watching the whole desktop flicker
// because the launcher re-tinted its own icon is not a fair trade.
//
// SHCNE_UPDATEITEM names one file, so only that shortcut is redrawn.
function nudgeScript(links) {
  const paths = (links || []).filter(Boolean);
  if (!paths.length) return "";
  const q = (v) => String(v).replace(/'/g, "''");
  return "$sig='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode)]public static extern void SHChangeNotify("
    + "int wEventId,uint uFlags,string dwItem1,IntPtr dwItem2);';"
    + "$t=Add-Type -MemberDefinition $sig -Name Sh -Namespace W -PassThru;"
    // 0x00002000 = SHCNE_UPDATEITEM, 0x0005 = SHCNF_PATHW
    + paths.map(p2 => `$t::SHChangeNotify(0x00002000,0x0005,'${q(p2)}',[IntPtr]::Zero);`).join("");
    // Not SHCNE_ASSOCCHANGED: that makes Explorer reload every icon it has,
    // which flashed the whole desktop on every theme change.
}

// The same, for whichever of the shortcuts the script actually changed:
// they are collected in $u as it goes. Nothing changed, nothing is said --
// a run from source changes none of them and has no reason to disturb the
// desktop at all.
function nudgeChangedScript() {
  return "if($u.Count -gt 0){"
    + "$sig='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode)]public static extern void SHChangeNotify("
    + "int wEventId,uint uFlags,string dwItem1,IntPtr dwItem2);';"
    + "$t=Add-Type -MemberDefinition $sig -Name Sh -Namespace W -PassThru;"
    + "foreach($p in $u){$t::SHChangeNotify(0x00002000,0x0005,$p,[IntPtr]::Zero)}}";
}

// Only the pictures the shortcuts USED to show are thrown out of the shell's
// shared icon cache -- Shell_GetCachedImageIndex finds where each one sits,
// and SHUpdateImage says that slot changed -- so what shows the launcher's
// old icon redraws and nothing else does. ("Associations changed" reloads
// every icon on screen.) $o holds each changed shortcut's previous
// IconLocation, "path,index".
function updateOldImagesScript() {
  return "if($o.Count -gt 0){"
    + "$sig='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode,EntryPoint=\"Shell_GetCachedImageIndexW\")]public static extern int Idx(string p,int i,uint f);"
    + "[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode,EntryPoint=\"SHUpdateImageW\")]public static extern void Upd(string p,int i,uint f,int img);';"
    + "$t=Add-Type -MemberDefinition $sig -Name ShImg -Namespace W -PassThru;"
    + "foreach($l in ($o | Select-Object -Unique)){ if(-not $l){continue}; $k=$l.LastIndexOf(',');"
    + "$p=$(if($k -gt 0){$l.Substring(0,$k)}else{$l}); $n=$(if($k -gt 0){[int]$l.Substring($k+1)}else{0});"
    + "$x=$t::Idx($p,$n,0); if($x -ge 0){$t::Upd($p,$n,0,$x); Write-Output ('IMG ' + $l + ' -> ' + $x)} else {Write-Output ('IMG ' + $l + ' not cached')} }}";
}

// The folders the changed shortcuts are in, named to the shell as changed:
// the Start menu's, the desktop and the pinned folder, nothing else.
function updateDirsScript() {
  return "if($u.Count -gt 0){"
    + "$sigD='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode)]public static extern void SHChangeNotify(int e,uint f,string a,IntPtr b);';"
    + "$td=Add-Type -MemberDefinition $sigD -Name ShDir -Namespace W -PassThru;"
    + "foreach($d in ($u | ForEach-Object { Split-Path $_ } | Select-Object -Unique)){ $td::SHChangeNotify(0x00001000,0x0005,$d,[IntPtr]::Zero); Write-Output ('IMG dir ' + $d) }}";
}
// Each changed shortcut -- never the pinned one, whose deletion would unpin
// it -- taken away and put back, so the shell sees a new item rather than an
// edited one.
function recreateLinksScript() {
  return "if($u.Count -gt 0){"
    + "$sigR='[DllImport(\"shell32.dll\",CharSet=CharSet.Unicode)]public static extern void SHChangeNotify(int e,uint f,string a,IntPtr b);';"
    + "$tr=Add-Type -MemberDefinition $sigR -Name ShRe -Namespace W -PassThru;"
    + "foreach($p in $u){ if($p -like '*User Pinned*'){continue}; $b=[IO.File]::ReadAllBytes($p); Remove-Item -LiteralPath $p -Force;"
    + "$tr::SHChangeNotify(0x00000004,0x0005,$p,[IntPtr]::Zero); [IO.File]::WriteAllBytes($p,$b);"
    + "$tr::SHChangeNotify(0x00000002,0x0005,$p,[IntPtr]::Zero); Write-Output ('IMG recreated ' + $p) }}";
}

// The app's icon as a new .ico, for a window's taskbar button. The previous
// ones are swept, but only those of this kind, so a shortcut's .ico that is
// still being pointed at is left alone.
let _lastWindowIco = null;
export function writeFreshAppIco(pngBuffer) {
  if (!pngBuffer) return null;
  const dir = path.join(iconsDir(), "window");
  try { fs.mkdirSync(dir, { recursive: true }); } catch { /* written below or not at all */ }
  const ico = freshIconPath(dir, ".ico");
  fs.writeFileSync(ico, pngToIco(pngBuffer));
  if (_lastWindowIco !== ico) sweepOldIcons(dir, ".ico", ico);
  _lastWindowIco = ico;
  return ico;
}

// `scope`:
//   "all"      every shortcut that starts this program (the default). This is
//              what runs on every icon change: the installed launcher's
//              taskbar button is drawn from its Start menu / pinned shortcut,
//              and rewriting them while it runs was measured on Windows 11 to
//              update the button every time (.github/workflows/icon-test.yml).
//   "desktop"  only the desktop's.
export async function setAppShortcutIcon(pngBuffer, { appName = "Redstone Launcher", exec, scope = "all", onlyBroken = false, refresh = "assoc" } = {}) {
  if (!pngBuffer) return { updated: [], skipped: ["no icon given"] };
  const updated = [], skipped = [];
  const refs = new Set();          // every icon a shortcut points at, lower-cased
  const seen = [];                 // every shortcut looked at, for the log
  const refreshedImages = [];      // "image" refresh: which cached icons were renewed
  const dir = iconsDir();
  const desktop = (() => { try { return app.getPath("desktop"); } catch { return null; } })();
  const home = os.homedir();

  try {
    if (process.platform === "win32") {
      const ico = freshIconPath(dir, ".ico");
      fs.writeFileSync(ico, pngToIco(pngBuffer));
      // Wherever an installer puts them: the desktop, and the Start menu for
      // this user and for everybody.
      const startMenus = [
        path.join(home, "AppData", "Roaming", "Microsoft", "Windows", "Start Menu", "Programs"),
        path.join(process.env.ProgramData || "C:\\ProgramData", "Microsoft", "Windows", "Start Menu", "Programs"),
      ];
      const onlyDesktop = scope === "desktop";
      const places = onlyDesktop ? [desktop].filter(Boolean) : [
        desktop,
        ...startMenus,
        // A shortcut pinned to the taskbar is its own .lnk, here, and it is
        // what draws the taskbar button of an installed launcher. Leaving it
        // out is why the button never changed.
        path.join(home, "AppData", "Roaming", "Microsoft", "Internet Explorer", "Quick Launch", "User Pinned", "TaskBar"),
        path.join(home, "AppData", "Roaming", "Microsoft", "Internet Explorer", "Quick Launch", "User Pinned", "StartMenu"),
      ].filter(Boolean);
      // An installer may also put its shortcut in a folder of its own in the
      // Start menu.
      for (const sm of (onlyDesktop ? [] : startMenus)) {
        let subs = [];
        try { subs = fs.readdirSync(sm, { withFileTypes: true }); } catch { continue; }
        for (const d of subs) {
          if (d.isDirectory() && d.name.toLowerCase().includes(appName.toLowerCase().split(" ")[0])) places.push(path.join(sm, d.name));
        }
      }
      const links = [];
      for (const place of places) {
        let names = [];
        try { names = fs.readdirSync(place); } catch { continue; }
        for (const n of names) {
          if (!/\.lnk$/i.test(n)) continue;
          if (!n.toLowerCase().includes(appName.toLowerCase().split(" ")[0])) continue;
          links.push(path.join(place, n));
        }
      }
      if (!links.length) skipped.push("no shortcut found to change");
      if (links.length) {
        // Every shortcut and the shell notification in ONE invocation. It used
        // to be one PowerShell per shortcut plus another to nudge the shell --
        // four process starts to re-tint one icon, each of them blocking.
        //
        // Quoted so that a path with spaces or an apostrophe in the user's
        // name survives; doubling a single quote is how PowerShell escapes one
        // inside a single-quoted string.
        const q = (v) => String(v).replace(/'/g, "''");
        // Only a shortcut that starts THIS program. Picked by name alone, a
        // launcher run from its source folder -- which is Electron, with no
        // shortcuts of its own -- rewrote the installed launcher's pinned and
        // Start menu shortcuts, while its own taskbar button stayed as it was.
        const target = q(exec || process.execPath);
        // Ours to change: a shortcut that starts this program -- or one whose
        // icon is one of OURS that is no longer there, whatever it starts,
        // because a missing icon is the blank page on the taskbar and the
        // launcher is what deleted it. With `onlyBroken`, only the latter
        // kind (and one of this program's own whose icon is missing).
        //
        // Every shortcut's icon is reported back (REF), changed or not, so the
        // tidy-up below never deletes a file a shortcut still points at.
        const mine = q(dir);
        const ps = "$sh=New-Object -ComObject WScript.Shell;$u=@();$o=@();"
          + links.map(lnk => `try{$s=$sh.CreateShortcut('${q(lnk)}');`
            + `$i=($s.IconLocation -split ',')[0];`
            + `$gone=($i -and $i.ToLower().StartsWith('${mine}'.ToLower()) -and -not (Test-Path -LiteralPath $i));`
            + `$ours=([IO.Path]::GetFullPath($s.TargetPath) -ieq [IO.Path]::GetFullPath('${target}'));`
            + (onlyBroken ? `$do=$gone;` : `$do=($ours -or $gone);`)
            + `if($do){$o+=$s.IconLocation;$s.IconLocation='${q(ico)},0';$s.Save();$u+='${q(lnk)}';$i='${q(ico)}';Write-Output ('OK ' + '${q(lnk)}')}`
            + `else{Write-Output ('SKIP ' + '${q(lnk)}')}`
            + `if($i){Write-Output ('REF ' + $i)}`
            // What each one IS, for the log: which program it starts, which
            // icon it shows and whether that file exists.
            + `Write-Output ('SEEN ' + '${q(lnk)}' + '|' + $s.TargetPath + '|' + $s.IconLocation + '|' + $(if($i){Test-Path -LiteralPath $i}else{'no icon set'}))`
            + `}catch{Write-Output ('FAIL ' + '${q(lnk)}' + ': ' + $_.Exception.Message)};`).join("")
          + nudgeChangedScript()
          + (["image", "dir", "recreate"].includes(refresh) ? updateOldImagesScript() : "")
          + (refresh === "recreate" ? recreateLinksScript() : "")
          + (["dir", "recreate"].includes(refresh) ? updateDirsScript() : "");
        try {
          const { stdout } = await run("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", ps],
            { windowsHide: true, timeout: 30000 });
          for (const line of String(stdout || "").split(/\r?\n/)) {
            const t = line.trim();
            const fail = /^FAIL (.*?): (.*)$/.exec(t);
            if (fail) { skipped.push(`${path.basename(fail[1])}: ${fail[2]}`); continue; }
            if (t.startsWith("REF ")) { refs.add(path.resolve(t.slice(4)).toLowerCase()); continue; }
            if (t.startsWith("SEEN ")) {
              const [lnk, tgt, iconLoc, exists] = t.slice(5).split("|");
              seen.push({ link: lnk, target: tgt || "", icon: iconLoc || "", iconExists: exists });
              continue;
            }
            if (t.startsWith("IMG ")) { refreshedImages.push(t.slice(4)); continue; }
            if (t.startsWith("OK ")) updated.push(t.slice(3));
            // Repairing, a shortcut left alone is simply one that was fine.
            else if (t.startsWith("SKIP ") && !onlyBroken) skipped.push(`${path.basename(t.slice(5))}: starts another copy of the launcher`);
          }
        } catch (e) {
          skipped.push(String(e && e.message || e));
        }
      }
      // Nothing needed it: the fresh .ico written above is not kept.
      if (!updated.length) { try { fs.unlinkSync(ico); } catch { /* never mind */ } }
      // Only once every shortcut points at the new one: a desktop-only pass
      // leaves the Start menu's pointing at an older .ico, and sweeping that
      // away would blank it.
      if (updated.length && !onlyDesktop) sweepOldIcons(dir, ".ico", ico, refs);
      // The taskbar button is drawn from a shortcut -- the pinned one, or
      // while it runs the Start menu one that carries the same app id -- and
      // the taskbar keeps the picture it read in the shell's icon cache,
      // which naming the shortcut as changed does not reach. `ie4uinit
      // -show` is Windows' own way of having that cache refreshed in place.
      // Every time a shortcut changed, and waited for, so the next change
      // cannot start while this one is still going.
      let refreshed = null;
      // `refresh`: "item" -- only the changed shortcuts are named to the shell
      // (done above, always); "ie4" -- and ie4uinit; "assoc" -- and the
      // associations-changed broadcast, which reloads every icon on screen.
      if (updated.length && !onlyDesktop && !["item", "image", "dir", "recreate"].includes(refresh)) {
        const ie4 = path.join(process.env.SystemRoot || "C:\\Windows", "System32", "ie4uinit.exe");
        try { await run(ie4, ["-show"], { windowsHide: true, timeout: 15000 }); refreshed = "ie4uinit ok"; }
        catch (e) { refreshed = "ie4uinit failed: " + (e && e.message || e); }
        // And the heavy one: the taskbar keeps its own copy of the pinned
        // shortcut's picture, and "associations changed" is what makes
        // Explorer read it again. It also redraws the desktop's icons.
        const assoc = "$sig='[DllImport(\"shell32.dll\")]public static extern void SHChangeNotify(int e,uint f,IntPtr a,IntPtr b);';"
          + "$t=Add-Type -MemberDefinition $sig -Name ShA -Namespace W -PassThru;"
          + "$t::SHChangeNotify(0x08000000,0x0000,[IntPtr]::Zero,[IntPtr]::Zero)";
        if (refresh === "assoc") try {
          await run("powershell.exe", ["-NoProfile", "-NonInteractive", "-Command", assoc], { windowsHide: true, timeout: 15000 });
          refreshed += ", associations-changed sent";
        } catch (e) { refreshed += ", associations-changed failed: " + (e && e.message || e); }
      }
      if (["image", "dir", "recreate"].includes(refresh) && updated.length) refreshed = "old icons renewed: " + (refreshedImages.join("; ") || "none");
      return { updated, skipped, icon: ico, refreshed, seen, places: links.length ? null : places };
    }

    if (process.platform === "darwin") {
      return { updated: [], skipped: ["a macOS app's icon belongs to its signed bundle"] };
    }

    // Linux: the .desktop entries, wherever they are.
    const png = freshIconPath(dir, ".png");
    fs.writeFileSync(png, pngBuffer);
    const places = [desktop, path.join(home, ".local", "share", "applications")].filter(Boolean);
    const want = appName.toLowerCase().split(" ")[0];
    let found = 0;
    for (const place of places) {
      let names = [];
      try { names = fs.readdirSync(place); } catch { continue; }
      for (const n of names) {
        if (!/\.desktop$/i.test(n)) continue;
        const full = path.join(place, n);
        let text = "";
        try { text = fs.readFileSync(full, "utf8"); } catch { continue; }
        // Ours, not every shortcut on the desktop: either the file is named
        // after the app or its Exec points at this very binary.
        const mine = n.toLowerCase().includes(want)
          || (exec && text.includes(exec))
          || text.includes(process.execPath);
        if (!mine) continue;
        found++;
        const next = /^Icon=.*$/m.test(text)
          ? text.replace(/^Icon=.*$/m, `Icon=${png}`)
          : text.replace(/^\[Desktop Entry\]\s*$/m, `[Desktop Entry]\nIcon=${png}`);
        try { fs.writeFileSync(full, next); updated.push(full); }
        catch (e) { skipped.push(`${n}: ${e.message}`); }
      }
    }
    if (!found) skipped.push("no desktop entry found to change");
    if (updated.length) sweepOldIcons(dir, ".png", png);
    return { updated, skipped, icon: png };
  } catch (e) {
    return { updated, skipped: [...skipped, String(e && e.message || e)] };
  }
}

export default { createShortcut, rewriteIcon, setAppShortcutIcon, writeFreshAppIco };
