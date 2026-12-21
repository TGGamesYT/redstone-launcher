// "Copy instance…" in an instance's menu opens the new-instance flow's last
// page filled in from it: its name, version and loader, and its mods listed,
// each of which can be left out. Making it copies what is still listed.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript(() => {
  const P = { id: "i", name: "Inst", version: "1.21.4", loader: "fabric", created: 1, lastUsed: 1 };
  const h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  window.__emit = (c, d) => (h[c] || []).forEach(f => f({}, d));
  window.__sent = []; window.__copy = null;
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); }; ipc.once = ipc.on;
  ipc.send = (c, a) => {
    window.__sent.push([c, a]);
    if (c === "get-profiles" || c === "get-profiles-latest") setTimeout(() => window.__emit("profiles-list", [P]), 10);
    if (c === "create-profile") setTimeout(() => window.__emit("profile-created", { ...a, id: "new" }), 10);
  };
  ipc.invoke = async (c, a) => {
    if (c === "get-profile-by-id") return P;
    if (c === "get-profiles-list") return [P];
    if (c === "get-instance-mods") return a.tab === "mods" ? [{ filename: "sodium.jar", name: "Sodium" }, { filename: "lithium.jar", name: "Lithium" }] : a.tab === "resourcepacks" ? [{ filename: "faithful.zip", name: "Faithful" }] : [];
    if (c === "instance:copyFrom") { window.__copy = a; return { success: true, migrating: false }; }
    if (c === "files:pickLocal") return { files: [{ path: "/home/me/Downloads/iris.jar", name: "iris.jar", title: "iris", type: "mod", loaders: ["fabric"] }, { path: "/home/me/My World.zip", name: "My World.zip", title: "My World", type: "world" }], unknown: [] };
    if (c === "instance:addLocalFiles") { window.__local = a; return { success: true, added: ["iris.jar", "My World.zip"], failed: [] }; }
    if (c === "icon:pickerVersions") return { releases: ["1.21.4"], snapshots: [], latest: { release: "1.21.4" } };
    return real(c, a);
  };
});
await p.goto(new URL("../frontend/instances.html?i=i", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1500);
check("the menu has Copy instance", await p.$$eval('.menu-item[data-action="copy"]', x => x.map(e => e.textContent)), ["Copy instance…"]);
await p.evaluate(() => document.querySelector('.menu-item[data-action="copy"]').click());
await p.waitForTimeout(1500);
check("it opens the last page, filled in from the instance",
  await p.evaluate(() => [document.querySelector(".ni-overlay:last-of-type h2").textContent, document.querySelector(".ni-fin input").value]), ["A copy of Inst", "Inst (copy)"]);
const listed = () => p.$$eval(".ni-overlay:last-of-type .ni-fin li .t", ls => ls.map(l => l.textContent));
check("with its mods and packs listed", await listed(), ["Sodium", "Lithium", "Faithful"]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-of-type .ni-fin li")].find(l => l.textContent.includes("Lithium")).querySelector(".ni-x-small").click());
check("one can be left out", await listed(), ["Sodium", "Faithful"]);
await p.evaluate(() => document.querySelector(".ni-overlay:last-of-type .ni-addlocal").click());
await p.waitForTimeout(400);
check("files from this computer are added to the list", await listed(), ["Sodium", "Faithful", "iris", "My World"]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-of-type .ni-actions button")].find(b => b.textContent === "Make the copy").click());
await p.waitForTimeout(1500);
const made = await p.evaluate(() => window.__sent.find(s => s[0] === "create-profile"));
check("making it makes a new instance on the same version and loader", made && [made[1].name, made[1].version, made[1].loader], ["Inst (copy)", "1.21.4", "fabric"]);
check("and copies the original's files, less what was left out", await p.evaluate(() => window.__copy), { fromId: "i", toId: "new", keep: ["mods/sodium.jar", "resourcepacks/faithful.zip"] });
check("and they are copied in once it is made, not downloaded",
  await p.evaluate(() => window.__local), { profileId: "new", files: [{ path: "/home/me/Downloads/iris.jar", type: "mod" }, { path: "/home/me/My World.zip", type: "world" }] });
check("nothing it copies is downloaded instead", await p.evaluate(() => window.__sent.filter(s => s[0] === "mod-download").length), 0);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
