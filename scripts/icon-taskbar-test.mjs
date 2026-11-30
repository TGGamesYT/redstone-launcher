// Does the INSTALLED launcher's taskbar button follow the app icon while it
// runs? Windows only; run by .github/workflows/icon-test.yml on a hosted
// runner, never by the release build.
//
// Installs dist/*.exe silently, starts the installed program with a debugging
// port, sets a run of solid-colour icons through the launcher's own IPC (the
// same call the Settings page makes), and after each one photographs the
// taskbar and counts the pixels of that colour on it. A crop of the taskbar is
// printed as base64 after each step so the pictures can be looked at from the
// log alone.
//
//   PIN=1         pin the Start-menu shortcut to the taskbar first
//   QUIT=1        also quit and relaunch at the end, and look again
//   STRATEGY=...  the launcher's hidden iconLiveStrategy setting to test
import fs from "fs";
import path from "path";
import os from "os";
import { execFileSync, spawn } from "child_process";
import sharp from "sharp";
import { chromium } from "playwright-core";

const sleep = (ms) => new Promise(r => setTimeout(r, ms));
const ps = (script) => execFileSync("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", script],
  { encoding: "utf8", maxBuffer: 64 * 1024 * 1024 }).trim();
const OUT = path.resolve(process.env.OUT_DIR || "icon-test-out");
fs.mkdirSync(OUT, { recursive: true });
const say = (...a) => console.log("[icon-test]", ...a);

// ── install ──
const installer = fs.readdirSync("dist").find(f => /\.exe$/i.test(f) && !/uninstall/i.test(f));
if (!installer) throw new Error("no installer in dist/");
say("installing", installer);
execFileSync(path.join("dist", installer), ["/S"], { stdio: "inherit" });
await sleep(4000);
const candidates = [
  path.join(process.env.LOCALAPPDATA || "", "Programs", "redstone-launcher", "Redstone Launcher.exe"),
  path.join(process.env.ProgramFiles || "", "Redstone Launcher", "Redstone Launcher.exe"),
];
const exe = candidates.find(f => fs.existsSync(f));
if (!exe) throw new Error("installed exe not found in " + candidates.join(", "));
say("installed at", exe);

// Every shortcut that starts it, with its AppUserModelID and icon.
const shortcutReport = () => ps(`
$sh = New-Object -ComObject WScript.Shell
$dirs = @([Environment]::GetFolderPath('Desktop'), [Environment]::GetFolderPath('StartMenu'), [Environment]::GetFolderPath('CommonStartMenu'), "$env:APPDATA\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar")
foreach ($d in $dirs) { if (Test-Path $d) { Get-ChildItem $d -Recurse -Filter *.lnk -ErrorAction SilentlyContinue | ForEach-Object {
  $l = $sh.CreateShortcut($_.FullName)
  if ($l.TargetPath -like '*Redstone*') {
    $app = (New-Object -ComObject Shell.Application).NameSpace($_.DirectoryName).ParseName($_.Name)
    $id = $app.ExtendedProperty('System.AppUserModel.ID')
    "LNK $($_.FullName) | target=$($l.TargetPath) | icon=$($l.IconLocation) | aumid=$id"
  } } } }`);
say("shortcuts after install:\n" + shortcutReport());

if (process.env.PIN === "1") {
  // Windows 11 has no "Pin to taskbar" verb for a script to use. Its
  // supported way is a taskbar layout given by policy, which Explorer
  // applies when it starts -- so the layout is written, the policy pointed
  // at it, and Explorer restarted.
  const r = ps(`
$lnk = Join-Path ([Environment]::GetFolderPath('StartMenu')) 'Programs\\Redstone Launcher.lnk'
if (-not (Test-Path $lnk)) { 'no start menu shortcut at ' + $lnk; return }
$xml = @"
<?xml version="1.0" encoding="utf-8"?>
<LayoutModificationTemplate xmlns="http://schemas.microsoft.com/Start/2014/LayoutModification" xmlns:defaultlayout="http://schemas.microsoft.com/Start/2014/FullDefaultLayout" xmlns:start="http://schemas.microsoft.com/Start/2014/StartLayout" xmlns:taskbar="http://schemas.microsoft.com/Start/2014/TaskbarLayout" Version="1">
  <CustomTaskbarLayoutCollection PinListPlacement="Replace">
    <defaultlayout:TaskbarLayout>
      <taskbar:TaskbarPinList>
        <taskbar:DesktopApp DesktopApplicationLinkPath="$lnk" />
      </taskbar:TaskbarPinList>
    </defaultlayout:TaskbarLayout>
  </CustomTaskbarLayoutCollection>
</LayoutModificationTemplate>
"@
$file = "$env:LOCALAPPDATA\\taskbar-layout.xml"
Set-Content -Path $file -Value $xml -Encoding UTF8
$key = 'HKCU:\\Software\\Policies\\Microsoft\\Windows\\Explorer'
New-Item -Path $key -Force | Out-Null
Set-ItemProperty -Path $key -Name StartLayoutFile -Value $file
Set-ItemProperty -Path $key -Name LockedStartLayout -Value 1 -Type DWord
Stop-Process -Name explorer -Force
Start-Sleep -Seconds 8
if (-not (Get-Process explorer -ErrorAction SilentlyContinue)) { Start-Process explorer.exe; Start-Sleep -Seconds 8 }
'layout policy written, explorer restarted'`);
  say("pin:", r);
  await sleep(4000);
}

// ── the screen ──
async function shot(label) {
  const file = path.join(OUT, `${label}.png`);
  ps(`Add-Type -AssemblyName System.Windows.Forms,System.Drawing
$b = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds
$bmp = New-Object Drawing.Bitmap $b.Width, $b.Height
$g = [Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($b.Location, [Drawing.Point]::Empty, $b.Size)
$bmp.Save('${file.replace(/'/g, "''")}')`);
  return file;
}
async function taskbar(file) {
  const meta = await sharp(file).metadata();
  const h = 56;
  const strip = await sharp(file).extract({ left: 0, top: meta.height - h, width: Math.min(meta.width, 900), height: h }).png().toBuffer();
  return strip;
}
async function countColour(png, [r, g, b]) {
  const { data, info } = await sharp(png).raw().toBuffer({ resolveWithObject: true });
  let n = 0;
  for (let i = 0; i < data.length; i += info.channels) {
    if (Math.abs(data[i] - r) < 40 && Math.abs(data[i + 1] - g) < 40 && Math.abs(data[i + 2] - b) < 40) n++;
  }
  return n;
}
const solid = (rgb) => sharp({ create: { width: 256, height: 256, channels: 4, background: { r: rgb[0], g: rgb[1], b: rgb[2], alpha: 1 } } }).png().toBuffer();

// ── launch ──
async function launch() {
  const child = spawn(exe, ["--remote-debugging-port=9333"], { detached: true, stdio: "ignore" });
  child.unref();
  for (let i = 0; i < 60; i++) {
    await sleep(1000);
    try {
      const browser = await chromium.connectOverCDP("http://127.0.0.1:9333");
      const page = browser.contexts().flatMap(c => c.pages())[0];
      if (page) return { browser, page };
      await browser.close();
    } catch { /* not up yet */ }
  }
  throw new Error("the launcher did not open a debugging port");
}
// What Windows knows the window as: its AppUserModelID and relaunch icon,
// read off the window's own property store.
const windowIdentity = () => { try { return ps(`
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices;
public static class WinProps {
  [StructLayout(LayoutKind.Sequential, Pack=4)] public struct PK { public Guid f; public uint p; }
  [StructLayout(LayoutKind.Sequential)] public struct PV { public ushort vt; public ushort a, b, c; public IntPtr p; public IntPtr p2; }
  [ComImport, Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
  public interface IPS { int GetCount(out uint c); int GetAt(uint i, out PK k); int GetValue(ref PK k, out PV v); int SetValue(ref PK k, ref PV v); int Commit(); }
  [DllImport("shell32.dll")] static extern int SHGetPropertyStoreForWindow(IntPtr h, ref Guid iid, [MarshalAs(UnmanagedType.Interface)] out IPS ps);
  public static string Get(IntPtr h, uint pid) {
    Guid iid = new Guid("886D8EEB-8CF2-4446-8D02-CDBA1DBDCF99"); IPS ps;
    if (SHGetPropertyStoreForWindow(h, ref iid, out ps) != 0) return "error";
    PK k = new PK(); k.f = new Guid("9F4C2855-9F79-4B39-A8D0-E1D42DE1D5F3"); k.p = pid; PV v;
    ps.GetValue(ref k, out v);
    return v.vt == 31 ? Marshal.PtrToStringUni(v.p) : "(not set)";
  }
}
'@
Get-Process | Where-Object { $_.MainWindowHandle -ne 0 -and $_.Path -like '*Redstone*' } | ForEach-Object {
  "window $($_.MainWindowTitle): aumid=$([WinProps]::Get($_.MainWindowHandle, 5)) relaunchIcon=$([WinProps]::Get($_.MainWindowHandle, 3))"
}`); } catch (e) { return "could not read: " + e.message; } };

if (process.env.PIN === "1") {
  // The pin is only real if the button is there before the launcher is.
  const pre = await taskbar(await shot("pinned-before-launch"));
  console.log("[icon-test] CROP pinned-before-launch " + pre.toString("base64"));
}
let { browser, page } = await launch();
await sleep(6000);
say("window up:", await page.title());
const STRATEGY = process.env.STRATEGY || "desktop";
await page.evaluate((v) => window.require("electron").ipcRenderer.invoke("set-setting", "iconLiveStrategy", v), STRATEGY);
say("strategy:", STRATEGY);
say("before any change:", windowIdentity());
const base = await taskbar(await shot("00-start"));
console.log("[icon-test] CROP 00-start " + base.toString("base64"));

const COLOURS = [
  ["cyan", [0, 200, 255]],
  ["lime", [60, 230, 60]],
  ["magenta", [230, 40, 230]],
  ["yellow", [250, 220, 0]],
  ["cyan-again", [0, 200, 255]],
];
const results = [];
for (const [name, rgb] of COLOURS) {
  const dataUrl = "data:image/png;base64," + (await solid(rgb)).toString("base64");
  const r = await page.evaluate((d) => window.require("electron").ipcRenderer.invoke("icon:setApp", { icon: { kind: "image", dataUrl: d } }), dataUrl);
  // Long enough for the shortcut rewrite the launcher does after a change.
  await sleep(Number(process.env.WAIT_MS || 12000));
  const crop = await taskbar(await shot(`step-${name}`));
  const hits = await countColour(crop, rgb);
  // The previous colour, if any, still on the taskbar is the bug.
  const prev = results.length ? COLOURS[results.length - 1][1] : null;
  const stale = prev && results.length && COLOURS[results.length - 1][0] !== name ? await countColour(crop, prev) : 0;
  results.push({ name, ok: !!(r && r.success), hits, stale });
  say(`set ${name}: ipc=${r && r.success} pixels of it on the taskbar=${hits} pixels of the previous=${stale}`);
  console.log(`[icon-test] CROP ${name} ` + crop.toString("base64"));
}

say("after the changes:", windowIdentity());
say("shortcuts after the changes:\n" + shortcutReport());
try {
  const log = path.join(process.env.APPDATA || "", "redstone-launcher", "logs", "icon.log");
  say("icon.log:\n" + (fs.existsSync(log) ? fs.readFileSync(log, "utf8").split("\n").slice(-40).join("\n") : "(none at " + log + ")"));
} catch (e) { say("icon.log unreadable", e.message); }

if (process.env.QUIT === "1") {
  await page.evaluate(() => window.require("electron").ipcRenderer.send("close-app")).catch(() => {});
  await browser.close().catch(() => {});
  await sleep(30000);
  const off = await taskbar(await shot("after-quit"));
  console.log("[icon-test] CROP after-quit " + off.toString("base64"));
  ({ browser, page } = await launch());
  await sleep(8000);
  const again = await taskbar(await shot("relaunched"));
  const last = COLOURS[COLOURS.length - 1][1];
  say(`relaunched: pixels of the last colour on the taskbar=${await countColour(again, last)}`);
  console.log("[icon-test] CROP relaunched " + again.toString("base64"));
}

await browser.close().catch(() => {});
const followed = results.filter(r => r.hits > 40).length;
say(`SUMMARY [${STRATEGY}${process.env.PIN === "1" ? ", pinned" : ""}]: the taskbar showed the new colour after ${followed} of ${results.length} changes`);
say("RESULTS " + JSON.stringify(results));
