// The System font picker in Settings. It was a datalist, and a datalist only
// ever offers the names that start like what is in the box: once a font was
// picked, opening it again showed that one font alone. Opened, it shows every
// font now; typing narrows it; picking, Enter, Escape or leaving the box
// puts the whole list back for the next time.
import { chromium } from "playwright";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const FONTS = ["Arial", "Arial Black", "Arial Narrow", "Calibri", "Consolas", "Segoe UI"];
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1100, height: 800 } });
const errors = [];
p.on("pageerror", e => errors.push(e.message));
await p.addInitScript((fonts) => {
  const SETTINGS = { baseColor: "#b30c0c", secondaryColor: "#ff4d4d", thirdColor: "#d92d2d", textColor: "#ffffff",
    font: "System", systemFont: "Arial", borderRadius: 0, autoThird: true,
    ramInstancesMin: 2048, ramInstancesMax: 4096, ramServersMin: 2048, ramServersMax: 4096 };
  const answer = (c) => c === "get-system-ram" ? 16384 : /settings/i.test(c) && !/save|set|update/i.test(c) ? SETTINGS
    : /^(get-|list-|.*:list$|.*-list$)/.test(c) || /runs|instances|servers|profiles|accounts|skins|friends|packs|mods|items|entries|themes|running|unread/i.test(c) ? [] : { success: true };
  const ipcRenderer = { invoke: async (c) => answer(c), send() {}, on() {}, once() {}, off() {}, removeAllListeners() {}, removeListener() {}, sendSync: () => SETTINGS };
  const electron = { ipcRenderer, shell: {}, clipboard: {}, app: { getPath: () => "/tmp", getVersion: () => "0" } };
  globalThis.require = (w) => w === "electron" ? electron : w === "path" ? { join: (...a) => a.join("/"), basename: (x) => String(x).split("/").pop(), dirname: (x) => x, extname: () => "" } : w === "fs" ? { existsSync: () => false, readFileSync: () => "", readdirSync: () => [] } : w === "os" ? { homedir: () => "/h", platform: () => "linux", totalmem: () => 8e9 } : {};
  globalThis.module = { exports: {} };
  globalThis.process = { platform: "linux", versions: {}, env: {}, cwd: () => "/" };
  window.queryLocalFonts = async () => fonts.map(family => ({ family }));
}, FONTS);
await p.goto("file://" + path.join(FE, "settings.html") + "?section=theme");
await p.waitForTimeout(800);
await p.evaluate(() => { const r = document.getElementById("font-system-row"); r.style.display = ""; r.scrollIntoView(); });
const shown = () => p.evaluate(() => { const l = document.getElementById("font-system-list"); return l.hidden ? [] : [...l.children].map(d => d.textContent); });
const box = p.locator("#font-system-name");

await box.click();
check("with Arial picked, opening it shows every font", await shown(), FONTS);
await box.fill("ar");
check("typing narrows it", await shown(), ["Arial", "Arial Black", "Arial Narrow"]);
await p.locator("#font-system-list div", { hasText: "Arial Black" }).click();
check("picking one puts the name in the box and closes it", [await box.inputValue(), await shown()], ["Arial Black", []]);
await box.click();
check("opened again: every font, not just the Arial ones", await shown(), FONTS);
await box.press("Escape");
await box.click();
await box.fill("Con");
await box.press("Enter");
check("Enter takes what was typed", await box.inputValue(), "Con");
await box.click();
check("and the next time it opens, every font again", await shown(), FONTS);
await box.press("ArrowDown");
await box.press("Enter");
check("arrows and Enter pick from the list", await box.inputValue(), "Arial");
await box.fill("x");
await box.evaluate(e => e.blur());
await box.click();
check("left with something typed, it opens with every font", await shown(), FONTS);
check("no page errors", errors, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
