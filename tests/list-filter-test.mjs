// Search, filters and order on an instance's content tabs and a server's
// mods (frontend/list-filter.js), as the mod browser has them.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errs = [];
const P = { id: "i", name: "Inst", version: "1.21.4", loader: "fabric", created: 1, lastUsed: 1 };
const MODS = [
  { filename: "sodium.jar", name: "Sodium", author: "jellysquid", enabled: true, projectId: "AANobbMI", updateAvailable: true, addedAt: 300 },
  { filename: "lithium.jar.disabled", name: "Lithium", enabled: false, disabled: true, projectId: "gvQqBUqZ", addedAt: 100 },
  { filename: "jei.jar", name: "Just Enough Items", enabled: true, curseId: 238222, addedAt: 200 },
  { filename: "mine.jar", name: "My Own Mod", enabled: true, addedAt: 400 },
];
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript(({ P, MODS }) => {
  const h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); }; ipc.once = ipc.on;
  ipc.send = (c) => { if (c === "get-profiles" || c === "get-profiles-latest") setTimeout(() => (h["profiles-list"] || []).forEach(f => f({}, [P])), 10); };
  ipc.invoke = async (c, a) => {
    if (c === "get-profile-by-id") return P;
    if (c === "get-profiles-list") return [P];
    if (c === "get-instance-mods") return MODS;
    return real(c, a);
  };
}, { P, MODS });
await p.goto(new URL("../frontend/instances.html?i=i", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1500);
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Mods").click());
await p.waitForTimeout(900);
const names = () => p.$$eval("#instance-tab-content .profile-list > li", ls => ls.filter(l => l.style.display !== "none" && !l.classList.contains("lf-none")).map(l => l.dataset.name));
check("the mods tab has the search bar", await p.$$eval("#instance-tab-content .lf-bar", x => x.length), 1);
check("in name order", await names(), ["Just Enough Items", "Lithium", "My Own Mod", "Sodium"]);
check("with chips only for what the list has, and their counts",
  await p.$$eval(".lf-chip", cs => cs.map(c => c.textContent)), ["All4", "Enabled3", "Disabled1", "Updates1", "Modrinth2", "CurseForge1", "Other1"]);
await p.fill(".lf-search input", "jelly");
check("search finds by author too", await names(), ["Sodium"]);
await p.fill(".lf-search input", "");
await p.click('.lf-chip:has-text("Disabled")');
check("Disabled shows the disabled ones", await names(), ["Lithium"]);
await p.click('.lf-chip:has-text("All")');
await p.selectOption(".lf-sort", "newest");
check("Newest puts the most recently added first", await names(), ["My Own Mod", "Sodium", "Just Enough Items", "Lithium"]);
await p.fill(".lf-search input", "zzz");
check("nothing matching says so", await p.$eval(".lf-none", e => e.textContent), 'Nothing here matches "zzz".');
// Refreshing the tab redraws the list; the search stays.
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Mods").click());
await p.waitForTimeout(900);
check("and the search survives the list being drawn again", await p.$eval(".lf-search input", i => i.value), "zzz");
const sticky = await p.$eval(".lf-bar", e => getComputedStyle(e).position);
check("the bar stays at the top while the list scrolls", sticky, "sticky");
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
