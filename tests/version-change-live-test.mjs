// Changing an open instance's version shows at once: the header says the new
// version as soon as it is saved, and each mod row says what is happening to
// it while the mods are carried over -- not nothing until a refresh.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errs = [];
const P = { id: "i", name: "My pack", version: "1.21.1", loader: "fabric", created: 1, lastUsed: 1 };
const MODS = [
  { filename: "sodium.jar", name: "Sodium", enabled: true, projectId: "AANobbMI", addedAt: 1 },
  { filename: "lithium.jar", name: "Lithium", enabled: true, projectId: "gvQqBUqZ", addedAt: 2 },
];
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript(({ P, MODS }) => {
  const h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  window.__emit = (c, d) => (h[c] || []).forEach(f => f({}, d));
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); }; ipc.once = ipc.on;
  ipc.send = (c) => { if (c === "get-profiles" || c === "get-profiles-latest") setTimeout(() => window.__emit("profiles-list", [P]), 10); };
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
// Saved: the main process says so before it starts on the mods.
await p.evaluate((P) => window.__emit("profiles-updated", [{ ...P, version: "1.21.4" }]), P);
await p.waitForTimeout(300);
check("the header says the new version straight away", await p.$eval("#instanceLoaderVersion", e => e.textContent), "fabric 1.21.4");
const tags = () => p.$$eval("#instance-tab-content .profile-list > li", ls => ls.map(l => [l.dataset.file, (l.querySelector(".migrate-tag") || {}).dataset?.state || null]));
await p.evaluate(() => window.__emit("instance-migrate", { profileId: "i", version: "1.21.4", start: true }));
check("every mod is marked as waiting its turn", await tags(), [["lithium.jar", "queued"], ["sodium.jar", "queued"]]);
await p.evaluate(() => window.__emit("instance-migrate", { profileId: "i", version: "1.21.4", tab: "mods", file: "sodium.jar", state: "checking" }));
await p.evaluate(() => window.__emit("instance-migrate", { profileId: "i", version: "1.21.4", tab: "mods", file: "lithium.jar", state: "deferred" }));
check("and each says what is happening to it as it happens", await tags(), [["lithium.jar", "deferred"], ["sodium.jar", "checking"]]);
check("in words", await p.$eval('li[data-file="lithium.jar"] .migrate-tag', e => e.textContent), "hourglass_topNo 1.21.4 build yet — set aside until there is");
await p.evaluate(() => window.__emit("instance-migrate", { profileId: "i", version: "1.21.4", tab: "mods", file: "sodium.jar", state: "updated", to: "sodium-new.jar" }));
check("an updated one says so", await tags(), [["lithium.jar", "deferred"], ["sodium.jar", "updated"]]);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
