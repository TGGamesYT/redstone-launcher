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
//   PIN=1   pin the Start-menu shortcut to the taskbar first
//   QUIT=1  also quit and relaunch at the end, and look again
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
  // Pinning has no API any more; the verb is what Explorer itself used.
  const r = ps(`
$lnk = Get-ChildItem ([Environment]::GetFolderPath('StartMenu')) -Recurse -Filter 'Redstone Launcher.lnk' | Select-Object -First 1
if (-not $lnk) { 'no start menu shortcut'; return }
$item = (New-Object -ComObject Shell.Application).NameSpace($lnk.DirectoryName).ParseName($lnk.Name)
$verbs = $item.Verbs() | ForEach-Object { $_.Name.Replace('&','') }
"verbs: " + ($verbs -join ', ')
$pin = $item.Verbs() | Where-Object { $_.Name.Replace('&','') -match 'Pin to taskbar' }
if ($pin) { $pin.DoIt(); 'pinned by verb' } else {
  $dest = "$env:APPDATA\\Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar"
  New-Item -ItemType Directory -Force $dest | Out-Null
  Copy-Item $lnk.FullName $dest -Force
  'copied into User Pinned (no verb)'
}`);
  say("pin:", r);
  await sleep(3000);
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
let { browser, page } = await launch();
await sleep(6000);
say("window up:", await page.title());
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
say(`SUMMARY: the taskbar showed the new colour after ${followed} of ${results.length} changes`);
say("RESULTS " + JSON.stringify(results));
