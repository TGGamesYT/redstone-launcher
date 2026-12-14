// Choosing an instance to install into (frontend/instance-chooser.js), from
// the mod browser's target button. It was a <select> of names.
import { chromium } from "playwright";
import fs from "fs";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const now = Date.parse("2026-01-15T12:00:00Z");
const PROFILES = [
  { id: "a", name: "Survival", version: "1.21.4", loader: "fabric", lastUsed: now - 3600e3 },
  { id: "b", name: "Vanilla world", version: "1.21.4", loader: "vanilla", lastUsed: now - 60e3 },
  { id: "c", name: "Create pack", version: "1.20.1", loader: "forge", lastUsed: now - 5 * 86400e3 },
  { id: "s", name: "A server", isServer: true },
];
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
const errs = [];
p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript((P) => {
  localStorage.setItem("modProvider", "modrinth");
  const handlers = {};
  const ipc = require("electron").ipcRenderer;
  ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
  ipc.send = (ch) => { if (ch === "get-profiles") setTimeout(() => (handlers["profiles-list"] || []).forEach(f => f({}, P)), 10); };
  window.fetch = async () => ({ ok: true, json: async () => ({ hits: [], total_hits: 0, data: [] }) });
}, PROFILES);
await p.goto(new URL("../frontend/modrinth.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1200);
await p.click("#pickTarget");
await p.waitForTimeout(300);
const rows = () => p.$$eval(".ich-row", rs => rs.map(r => [r.querySelector(".ich-name").textContent, r.querySelector(".ich-meta").textContent, r.classList.contains("cannot")]));
const got = await rows();
check("instances as cards with icon, loader and version, and when last played -- newest first, no servers",
  got.map(r => r[0]), ["Survival", "Create pack", "Vanilla world"]);
check("each card says its loader, version and when it was played", got[0][1].startsWith("Fabric 1.21.4") && /Played/.test(got[0][1]), true);
check("looking at mods, vanilla is set apart and says why", [got[2][2], /no mod loader/.test(got[2][1])], [true, true]);
check("every card has an icon", await p.$$eval(".ich-row img", is => is.every(i => !!i.getAttribute("src"))), true);
await p.screenshot({ path: new URL("../node_modules/.cache/instance-chooser.png", import.meta.url).pathname });
await p.fill(".ich-search input", "create");
check("a search narrows them", (await rows()).map(r => r[0]), ["Create pack"]);
await p.fill(".ich-search input", "");
await p.keyboard.press("ArrowDown");
await p.keyboard.press("Enter");
await p.waitForTimeout(400);
check("arrows and Enter choose, and the page becomes that instance's install page",
  await p.evaluate(() => { const u = new URL(location.href); return [u.searchParams.get("install"), u.searchParams.get("instanceId")]; }), ["1", "c"]);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
