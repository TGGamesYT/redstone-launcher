// The running-instances pill also shows what is being installed: what was
// picked for a new instance or server being downloaded, an instance's mods
// being moved to a new version. Opened, it says what each one is doing and
// lists what it is working through.
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

// ── The main process: a migration turned into an activity ──
{
  const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
  const code = main.slice(main.indexOf("const activities = new Map();"), main.indexOf('ipcMain.handle("serverDraft:get"'));
  const sent = [];
  const api = new Function("sendEverywhere", "ipcMain", code + "\nreturn { noteMigrate, reportActivity, activities };")(
    (c, m) => sent.push([c, JSON.parse(JSON.stringify(m))]), { on() { }, handle() { } });
  api.noteMigrate({ profileId: 7, version: "1.21.5", start: true });
  api.noteMigrate({ profileId: 7, version: "1.21.5", file: "sodium.jar", state: "checking", n: 1, total: 2 });
  api.noteMigrate({ profileId: 7, version: "1.21.5", file: "sodium.jar", state: "updated", n: 1, total: 2 });
  api.noteMigrate({ profileId: 7, version: "1.21.5", file: "lithium.jar", state: "downloading", n: 2, total: 2 });
  const last = sent[sent.length - 1][1][0];
  check("a version change is an activity: whose, what, how far, and each mod with how it went",
    [last.kind, last.id, last.title, last.label, last.current, last.total, last.items],
    ["instance", "7", "Moving its mods to 1.21.5", "Downloading lithium.jar", 2, 2, [{ title: "sodium.jar", state: "done" }, { title: "lithium.jar", state: "now" }]]);
  api.noteMigrate({ profileId: 7, version: "1.21.5", done: true });
  check("and it goes when the migration is done", sent[sent.length - 1][1], []);
}

// ── The pill ──
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1600, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  localStorage.setItem("onboardingDone", "1");
  const h = window.__h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  const on = ipc.on.bind(ipc);
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); try { on(c, f); } catch { } };
  ipc.invoke = async (c, a) => {
    if (c === "activity:list") return [{ key: "add:3", kind: "instance", id: "3", title: "Adding what you picked", label: "Sodium", current: 0, total: 3,
      items: [{ title: "Sodium", state: "now" }, { title: "Lithium", state: "waiting" }, { title: "Iris", state: "waiting" }] }];
    if (c === "get-profile-by-id") return window.__prof || { id: 3, name: "Fresh Pack", version: "1.21.4" };
    if (c === "get-server-info") return { name: a, version: "1.21.4" };
    if (c === "get-running-instances" || c === "get-launching-instances") return [];
    return real(c, a);
  };
});
await p.goto(new URL("../frontend/shell.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(2000);
const pill = () => p.$eval("#instance-processes .ib-pill .t", e => e.textContent);
check("an instance having things added shows in the pill, busy, with a progress bar",
  [await pill(), await p.$eval("#instance-processes .ib-dot", e => e.classList.contains("busy")), await p.$eval("#instance-processes .ib-progress", e => e.classList.contains("on"))],
  ["Fresh Pack", true, true]);
await p.click("#instance-processes .ib-pill");
await p.waitForTimeout(300);
const row = () => p.$eval("#instance-processes .ib-row.act", r => [r.querySelector(".n").textContent, r.querySelector(".s").textContent,
  [...r.querySelectorAll(".ib-items li")].map(li => [li.textContent.replace(/^(autorenew|check|schedule|close|remove)/, ""), li.className]), !!r.querySelector(".ib-act")]);
check("opened: what it is doing, how far, and the list with the one under way",
  await row(), ["Fresh Pack", "Adding what you picked (1 of 3) — Sodium", [["Sodium", "now"], ["Lithium", "waiting"], ["Iris", "waiting"]], false]);

// Renamed and given a new icon while it is in the list: both used to stay as
// they were when its row was made.
{
  const icon = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
  await p.evaluate((icon) => {
    window.__prof = { id: 3, name: "Renamed Pack", version: "1.21.4", icon };
    (window.__h["profiles-updated"] || []).forEach(f => f({}, [window.__prof]));
  }, icon);
  await p.waitForTimeout(400);
  check("renamed, with a new icon: the pill and its row follow",
    [await pill(), await p.$eval("#instance-processes .ib-row.act .n", n => n.textContent), await p.$eval("#instance-processes .ib-row.act img", (i, icon) => i.src === icon, icon)],
    ["Renamed Pack", "Renamed Pack", true]);
  await p.evaluate(() => { window.__prof = null; (window.__h["profiles-updated"] || []).forEach(f => f({}, [{ id: 3, name: "Fresh Pack" }])); });
  await p.waitForTimeout(300);
}

// Progress, then a server being set up alongside it.
await p.evaluate(() => (window.__h.activity || []).forEach(f => f({}, [
  { key: "add:3", kind: "instance", id: "3", title: "Adding what you picked", label: "Lithium", current: 1, total: 3,
    items: [{ title: "Sodium", state: "done" }, { title: "Lithium", state: "now" }, { title: "Iris", state: "waiting" }] },
  { key: "add:server:Lobby", kind: "server", id: "Lobby", title: "Setting the server up", label: "Downloading Paper 1.21.4", current: 0, total: 1,
    items: [{ title: "The server itself", state: "now" }] },
])));
await p.waitForTimeout(300);
check("it keeps up as things finish", (await row())[2], [["Sodium", "done"], ["Lithium", "now"], ["Iris", "waiting"]]);
check("and a server being set up is there too, by its name", [await pill(), await p.$$eval("#instance-processes .ib-row.act .n", ns => ns.map(n => n.textContent))],
  ["2 installing", ["Fresh Pack", "Lobby"]]);
await p.evaluate(() => (window.__h.activity || []).forEach(f => f({}, [])));
await p.waitForTimeout(300);
check("when they are done, the pill goes back to what is running", [await pill(), await p.$$eval("#instance-processes .ib-row.act", r => r.length)], ["No running instances", 0]);

await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
