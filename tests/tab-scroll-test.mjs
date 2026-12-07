// Switching tabs on an instance must not flash a scrollbar anywhere.
//
// It did, twice over: switching cleared the height fitheight.js gives the tab
// contents, and -- what was still left after that -- fitheight.js sets
// overflow-y:auto on what it sizes, so #instance-detail itself could scroll,
// and the tab contents' 4px slide-in scrolled it for a few frames. This opens
// the real page with one instance, switches through every tab and watches
// every animation frame for any element showing a vertical scrollbar that is
// not there once the tab has settled.
//
// Scrollbars are hidden in headless Chromium by default (--hide-scrollbars),
// which hid this bug from every check; they are turned back on here.
import { chromium } from "playwright";
import fs from "fs";
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
// keep animations running here: drop the "hold" freezer
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const PROFILE = { id: "test", name: "Test", version: "1.21.4", loader: "fabric", icon: null, created: 1, lastUsed: 1 };
const EXTRA = `
(() => {
  const P = ${JSON.stringify(PROFILE)};
  const handlers = {};
  const ipc = require("electron").ipcRenderer;
  const realInvoke = ipc.invoke;
  ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
  ipc.once = ipc.on;
  ipc.send = (ch) => {
    if (ch === "get-profiles" || ch === "get-profiles-latest") setTimeout(() => (handlers["profiles-list"] || []).forEach(f => f({}, [P])), 10);
  };
  ipc.invoke = async (ch, a) => {
    if (ch === "get-profile-by-id") return P;
    if (ch === "get-profiles-list") return [P];
    if (ch === "get-instance-mods") return Array.from({ length: 40 }, (_, i) => ({ filename: "mod" + i + ".jar", name: "Mod " + i, enabled: true }));
    if (ch === "get-instance-worlds") return Array.from({ length: 30 }, (_, i) => ({ name: "World " + i, folder: "w" + i }));
    if (ch === "get-instance-screenshots") return [];
    if (ch === "get-instance-servers") return [];
    return realInvoke(ch, a);
  };
})();`;
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"], ignoreDefaultArgs: ["--hide-scrollbars"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(EXTRA);
const errs = []; p.on("pageerror", e => errs.push(e.stack));
await p.goto(new URL("../frontend/instances.html?i=test", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(2500);
const tabs = await p.$$eval(".instance-tab-btn", bs => bs.map(b => b.textContent));
console.log("tabs:", tabs.join(", "));
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}`)); };
check("the instance opens with its tabs", tabs.length > 5, true);
await p.evaluate(() => {
  window.__bars = new Map();
  const tick = () => {
    for (const el of document.querySelectorAll("*")) {
      const cs = getComputedStyle(el);
      if (!/(auto|scroll)/.test(cs.overflowY) && el !== document.scrollingElement) continue;
      if (el.scrollHeight > el.clientHeight + 1 && el.offsetWidth - el.clientWidth > 0) {
        const k = (el.id ? "#" + el.id : el.tagName.toLowerCase()) + "." + [...el.classList].join(".");
        window.__bars.set(k, (window.__bars.get(k) || 0) + 1);
      }
    }
    requestAnimationFrame(tick);
  };
  requestAnimationFrame(tick);
});
for (const t of tabs) {
  await p.evaluate(() => window.__bars.clear());
  await p.evaluate((name) => [...document.querySelectorAll(".instance-tab-btn")].find(b => b.textContent === name).click(), t);
  await p.waitForTimeout(700);
  const during = Object.fromEntries(await p.evaluate(() => [...window.__bars]));
  await p.evaluate(() => window.__bars.clear());
  await p.waitForTimeout(600);
  const after = Object.fromEntries(await p.evaluate(() => [...window.__bars]));
  check(`switching to ${t} flashes no scrollbar`, Object.keys(during).filter(k => !(k in after)), []);
}
check("no page errors but the stub's file listing", errs.filter(e => !/filebrowser/.test(e)), []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
