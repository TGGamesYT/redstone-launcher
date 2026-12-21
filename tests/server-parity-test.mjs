// Servers do what instances do:
//
// - "Copy server…": the original's worlds, configs and settings come across,
//   less its jar and what its installer made, and in mods and plugins only
//   what was kept on the last page.
// - Files from this computer go where a server keeps them: mods, plugins, a
//   world (run, when the server has none yet), a data pack into that world.
// - New server starts from cards like a new instance, with Import, and Dev
//   with developer mode on.
// - A server left half-way through its creator is kept as a draft, shown at
//   the top of the list.
// - The menu has Copy server… and Export….
import fs from "fs";
import os from "os";
import path from "path";
import { fileURLToPath } from "url";
import { chromium } from "playwright";
import AdmZip from "adm-zip";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const handlerBody = (name) => {
  const i = main.indexOf(`ipcMain.handle("${name}"`);
  return main.slice(main.indexOf("async (event", i), main.indexOf("\n});\n", i) + 2);
};
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const list = (d) => { const out = []; const walk = (a, rel) => { for (const e of fs.readdirSync(a, { withFileTypes: true })) { const r = rel ? rel + "/" + e.name : e.name; e.isDirectory() ? walk(path.join(a, e.name), r) : out.push(r); } }; walk(d, ""); return out.sort(); };

// ── Copy ──
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "srvcopy-"));
const root = (n) => path.join(tmp, n);
const put = (srv, rel, txt = "x") => { const f = path.join(root(srv), rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, txt); };
put("Lobby", "serverinfo.json", JSON.stringify({ name: "Lobby", version: "1.21.4", type: "paper", launchArgs: "-Xmx4G", pluginSettings: { a: 1 } }));
["server.jar", "eula.txt", "server.properties", "plugins/EssentialsX.jar", "plugins/LuckPerms.jar", "plugins/LuckPerms/config.yml",
  "world/level.dat", "world/session.lock", "logs/latest.log", "libraries/x.jar", "cache/mojang.jar", "ops.json"].forEach(r => put("Lobby", r));
put("Lobby (copy)", "serverinfo.json", JSON.stringify({ name: "Lobby (copy)", version: "1.21.4", type: "paper", launchArgs: "" }));
put("Lobby (copy)", "server.jar", "new");
const sent = [];
const copyFrom = new Function("fs", "path", "serverRoot", "sendEverywhere", "return " + handlerBody("server:copyFrom"))(fs, path, root, (c, m) => sent.push([c, m]));
const r = await copyFrom({}, { from: "Lobby", to: "Lobby (copy)", keep: ["plugins/LuckPerms.jar"] });
check("it copies", [r.success, r.moved], [true, false]);
check("worlds, configs and settings; not the jar, its libraries, the logs or the lock; only the kept plugin",
  list(root("Lobby (copy)")),
  ["cache/mojang.jar", "eula.txt", "ops.json", "plugins/LuckPerms.jar", "plugins/LuckPerms/config.yml", "server.jar", "server.properties", "serverinfo.json", "world/level.dat"].filter(f => f !== "cache/mojang.jar"));
check("and the new server's own jar is left alone", fs.readFileSync(path.join(root("Lobby (copy)"), "server.jar"), "utf8"), "new");
const info = JSON.parse(fs.readFileSync(path.join(root("Lobby (copy)"), "serverinfo.json"), "utf8"));
check("its launch arguments and plugin settings come with it, under the new name", [info.name, info.launchArgs, info.pluginSettings, info.copiedFrom], ["Lobby (copy)", "-Xmx4G", { a: 1 }, "Lobby"]);
put("Other", "serverinfo.json", JSON.stringify({ name: "Other", version: "1.21.5", type: "paper" }));
check("a copy to another version says so", (await copyFrom({}, { from: "Lobby", to: "Other", keep: [] })).moved, true);

// ── Files from this computer ──
const picks = fs.mkdtempSync(path.join(os.tmpdir(), "srvpick-"));
const jar = (name, entries) => { const z = new AdmZip(); for (const [n, t] of Object.entries(entries)) z.addFile(n, Buffer.from(t)); const f = path.join(picks, name); z.writeZip(f); return f; };
const plugin = jar("Chunky.jar", { "plugin.yml": "name: Chunky\nmain: x.Y\n" });
const mod = jar("lithium.jar", { "fabric.mod.json": JSON.stringify({ id: "lithium" }) });
const worldZip = jar("Skyblock.zip", { "Skyblock/level.dat": "lvl", "Skyblock/region/r.0.0.mca": "r" });
const dp = jar("tweaks.zip", { "pack.mcmeta": "{}", "data/x/function/a.mcfunction": "say hi" });
const rp = jar("faithful.zip", { "pack.mcmeta": "{}", "assets/minecraft/x.png": "p" });
const localPicked = new Set([plugin, mod, worldZip, dp, rp].map(f => path.resolve(f)));
// The helpers the handler uses, from main.js itself.
const fnSrc = (name) => { const i = main.indexOf(`function ${name}(`); let d = 0, j = main.indexOf("{", i); for (; j < main.length; j++) { if (main[j] === "{") d++; else if (main[j] === "}" && --d === 0) break; } return main.slice(i, j + 1); };
const helpers = new Function("fs", "path", "AdmZip", `${fnSrc("readJarModInfo")}\n${fnSrc("localKindOf")}\n${fnSrc("safeInstancePath")}\nreturn { localKindOf, safeInstancePath };`)(fs, path, AdmZip);
check("a plugin jar is told from a mod", [helpers.localKindOf(plugin).type, helpers.localKindOf(mod).type], ["plugin", "mod"]);
put("Fresh", "serverinfo.json", "{}");
put("Fresh", "server.properties", "motd=Fresh\nserver-port=25565\n");
const contentPath = (type, id, tab, filename) => { const dir = path.join(root(id), tab); const full = path.join(dir, filename); return path.dirname(full) === dir ? full : null; };
const addLocal = new Function("fs", "path", "AdmZip", "serverRoot", "localPicked", "localKindOf", "contentPath", "safeInstancePath", "sendEverywhere", "return " + handlerBody("server:addLocalFiles"))(
  fs, path, AdmZip, root, localPicked, helpers.localKindOf, contentPath, helpers.safeInstancePath, () => { });
const a = await addLocal({}, { name: "Fresh", files: [plugin, mod, worldZip, dp, rp].map(p => ({ path: p })) });
check("plugins, mods, the world and its data pack go where a server keeps them; a resource pack does not",
  [a.added, a.failed.map(f => f.split(" (")[0]), list(root("Fresh")).filter(f => f !== "serverinfo.json" && f !== "server.properties")],
  [["Chunky.jar", "lithium.jar", "Skyblock.zip", "tweaks.zip"], ["faithful.zip"],
    ["Skyblock/datapacks/tweaks.zip", "Skyblock/level.dat", "Skyblock/region/r.0.0.mca", "mods/lithium.jar", "plugins/Chunky.jar"]]);
check("and a server with no world of its own runs the one brought in", /^level-name=Skyblock$/m.test(fs.readFileSync(path.join(root("Fresh"), "server.properties"), "utf8")), true);

// ── The page ──
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1400, height: 900 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  window.__inv = [];
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  const h = window.__h = {}; const on = ipc.on.bind(ipc);
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); try { on(c, f); } catch { } };
  let draft = { target: "server", prefill: {}, at: { version: "1.21.4", loader: "paper", carry: { name: "Survival SMP" } }, savedAt: 1 };
  ipc.invoke = async (c, a) => {
    window.__inv.push([c, a === undefined ? null : JSON.parse(JSON.stringify(a))]);
    if (c === "list-servers") return [{ name: "Lobby", version: "1.21.4", type: "paper", status: "stopped", icon: "" }];
    if (c === "get-setting") return a === "devMode" ? true : null;
    if (c === "serverDraft:get") return draft;
    if (c === "serverDraft:set") { draft = a; (h["server-draft"] || []).forEach(f => f({}, a)); return { success: true }; }
    if (c === "get-server-info") return { name: "Lobby", version: "1.21.4", type: "paper", icon: "", port: 25565 };
    if (c === "server-fs:list") return a.path === "plugins" ? { path: "plugins", entries: [{ name: "LuckPerms.jar", isDir: false }, { name: "LuckPerms", isDir: true }, { name: "Chunky.jar", isDir: false }] } : { path: a.path, entries: [] };
    if (c === "server-mods:info") return a.dir === "plugins" ? { "LuckPerms.jar": { name: "LuckPerms" } } : {};
    if (c === "make-server") return { name: a.name };
    if (c === "server:copyFrom") return { success: true, moved: false };
    return real(c, a);
  };
});
await p.goto(new URL("../frontend/server.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1200);
check("a server left half-way is at the top of the list, see-through",
  await p.$$eval("#serversList > li", ls => ls.map(l => [l.classList.contains("draft-ghost"), l.querySelector(".profile-name").textContent])), [[true, "Survival SMP"], [false, "Lobby"]]);
await p.click("#addServerBtn");
await p.waitForTimeout(800);
check("New server is cards, like New instance, with Dev in developer mode",
  await p.$$eval(".ni-overlay:last-child .ni-tile", ts => ts.map(t => t.querySelector(".n").textContent.trim())), ["Modded", "Custom", "Import", "Dev"]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-child .ni-tile")][2].click());
await p.waitForTimeout(600);
check("Import offers files from this computer and a modpack file",
  await p.$$eval(".ni-overlay:last-child .ni-list > *", rs => rs.map(r => (r.querySelector(".ni-row-title, .t, b, h4") || r).textContent.trim()).filter(Boolean).map(t => t.split("\n")[0])),
  ["Mods, plugins and worlds from this computer", "A modpack file"]);
await p.evaluate(() => window.NewInstance.closeAll());
await p.waitForTimeout(300);
await p.evaluate(() => document.querySelector("#serversList > li.draft-ghost button[title='Throw this draft away']").click());
await p.waitForTimeout(300);
check("its ✕ throws the draft away", [await p.evaluate(() => window.__inv.filter(i => i[0] === "serverDraft:set").map(i => i[1])), await p.$$eval("#serversList > li.draft-ghost", l => l.length)], [[null], 0]);

check("the menu has Copy server… and Export…", await p.$$eval("#dMenu .menu-item", ms => ms.map(m => m.textContent.trim()).filter(t => /Copy|Export/.test(t))), ["Copy server…", "Export…"]);
await p.evaluate(() => copyServer({ name: "Lobby", version: "1.21.4", type: "paper" }));
await p.waitForTimeout(1200);
check("Copy server opens the last page of making one, on the copy",
  [await p.$eval(".ni-overlay:last-child h2", e => e.textContent), await p.$eval(".ni-overlay:last-child .ni-make, .ni-overlay:last-child .ni-actions button:last-child", e => e.textContent)],
  ["A copy of Lobby", "Make the copy"]);
check("with its plugins listed to keep or leave out, and a way to add files from this computer",
  [await p.evaluate(() => { const t = document.querySelector(".ni-overlay:last-child").textContent; return ["LuckPerms", "Chunky.jar"].every(n => t.includes(n)); }), await p.$$eval(".ni-overlay:last-child .ni-addlocal", x => x.length)], [true, 1]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-child .ni-actions button")].find(b => b.textContent === "Make the copy").click());
await p.waitForTimeout(800);
const inv = await p.evaluate(() => window.__inv);
check("Make the copy makes the server and copies the original into it, the plugins kept",
  [(inv.find(i => i[0] === "make-server") || [])[1] && inv.find(i => i[0] === "make-server")[1].name, (inv.find(i => i[0] === "server:copyFrom") || [])[1]],
  ["Lobby (copy)", { from: "Lobby", to: "Lobby (copy)", keep: ["plugins/LuckPerms.jar", "plugins/Chunky.jar"] }]);

await b.close();
fs.rmSync(tmp, { recursive: true, force: true });
fs.rmSync(picks, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
