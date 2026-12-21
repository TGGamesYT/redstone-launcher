// "Make a server…" on an instance: the server creator, filled in from it --
// its version and loader, its mods less the ones that only belong on a
// player's game, its worlds and resource packs -- and on Make, what was kept
// brought across, the first world being the one the server runs.
import fs from "fs";
import os from "os";
import path from "path";
import { fileURLToPath } from "url";
import { chromium } from "playwright";
import AdmZip from "adm-zip";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const handlerBody = (name) => { const i = main.indexOf(`ipcMain.handle("${name}"`); return main.slice(main.indexOf("async (event", i), main.indexOf("\n});\n", i) + 2); };
// A top-level function, up to the closing brace at the start of a line.
const fnSrc = (name) => { const i = main.indexOf(`\nfunction ${name}(`) + 1; return main.slice(i, main.indexOf("\n}\n", i) + 2); };
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const list = (d) => { const out = []; const walk = (a, rel) => { for (const e of fs.readdirSync(a, { withFileTypes: true })) { const r = rel ? rel + "/" + e.name : e.name; e.isDirectory() ? walk(path.join(a, e.name), r) : out.push(r); } }; walk(d, ""); return out.sort(); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "i2s-"));
const inst = path.join(tmp, "instances", "5"), srvRoot = (n) => path.join(tmp, "servers", n);
const put = (rel, data = "x") => { const f = path.join(inst, rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, data); };
const jar = (rel, entries) => { const z = new AdmZip(); for (const [n, t] of Object.entries(entries)) z.addFile(n, Buffer.from(t)); fs.mkdirSync(path.dirname(path.join(inst, rel)), { recursive: true }); z.writeZip(path.join(inst, rel)); };
jar("mods/lithium.jar", { "fabric.mod.json": JSON.stringify({ id: "lithium", name: "Lithium", environment: "*" }) });
jar("mods/sodium.jar", { "fabric.mod.json": JSON.stringify({ id: "sodium", name: "Sodium", environment: "client" }) });
jar("mods/jei.jar", { "META-INF/neoforge.mods.toml": 'modLoader="javafml"\n[[mods]]\nmodId="jei"\ndisplayName="JEI"\nversion="1"\n' });
jar("mods/embeddium.jar", { "META-INF/neoforge.mods.toml": 'modLoader="javafml"\nclientSideOnly=true\n[[mods]]\nmodId="embeddium"\ndisplayName="Embeddium"\nversion="1"\n' });
put("mods/old.jar.disabled");
put("saves/Base/level.dat"); put("saves/Base/region/r.0.0.mca"); put("saves/Base/session.lock");
put("saves/Creative/level.dat");
put("saves/notaworld/readme.txt");
put("resourcepacks/Faithful.zip"); put("resourcepacks/loose.txt");
put("config/lithium.properties", "a=1"); put("options.txt");
let profiles = [{ id: 5, name: "SMP Pack", version: "1.21.4", loader: "fabric", loaderVersion: "0.16.10", icon: "data:x" }];

const readJarMeta = new Function("AdmZip", "path", "jarAuthorsToString", "fabricIconPath", `${fnSrc("readJarMeta")}\nreturn readJarMeta;`)(AdmZip, path, (a) => a || null, (i) => i || null);
const plan = await new Function("fs", "path", "loadProfiles", "instanceRoot", "readJarMeta", "return " + handlerBody("instance:serverPlan"))(
  fs, path, async () => profiles, () => inst, readJarMeta)({}, { profileId: 5 });
check("the plan: version and loader, every enabled mod with the client-only ones marked, worlds and packs",
  [plan.success, plan.version, plan.loader, plan.mods.map(m => [m.title, m.clientOnly]).sort(), plan.worlds.map(w => w.title).sort(), plan.packs.map(p => p.title)],
  [true, "1.21.4", "fabric", [["Embeddium", true], ["JEI", false], ["Lithium", false], ["Sodium", true]], ["Base", "Creative"], ["Faithful"]]);

// Bringing it across.
fs.mkdirSync(srvRoot("SMP"), { recursive: true });
fs.writeFileSync(path.join(srvRoot("SMP"), "serverinfo.json"), JSON.stringify({ name: "SMP", version: "1.21.4", type: "fabric" }));
fs.writeFileSync(path.join(srvRoot("SMP"), "server.properties"), "motd=SMP\nserver-port=25565\n");
const packCfg = {};
const fromInst = new Function("fs", "path", "loadProfiles", "instanceRoot", "serverRoot", "loadPackCfg", "savePackCfg", "packDir", "sendEverywhere", "return " + handlerBody("server:fromInstance"))(
  fs, path, async () => profiles, () => inst, srvRoot, (n) => packCfg[n] || { order: [], disabled: [] }, (n, c) => { packCfg[n] = c; }, (n) => path.join(srvRoot(n), "resourcepacks"), () => { });
const r = await fromInst({}, { fromId: 5, to: "SMP", keep: ["mods/lithium.jar", "mods/jei.jar", "saves/Base", "resourcepacks/Faithful.zip", "../escape", "mods/../../x"] });
check("it brings across what was kept, and runs the first world", [r.success, r.world, r.done], [true, "Base", ["lithium.jar", "jei.jar", "Base", "Faithful.zip"]]);
check("mods, the world (without its lock), the pack and the mod settings; not the player's own options",
  list(srvRoot("SMP")),
  ["Base/level.dat", "Base/region/r.0.0.mca", "config/lithium.properties", "mods/jei.jar", "mods/lithium.jar", "resourcepacks/Faithful.zip", "server.properties", "serverinfo.json"]);
check("the server runs that world, and hands out the pack", [/^level-name=Base$/m.test(fs.readFileSync(path.join(srvRoot("SMP"), "server.properties"), "utf8")), packCfg.SMP.order], [true, ["Faithful.zip"]]);

// ── The page ──
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1400, height: 900 } });
await p.addInitScript(STUB);
p.on("pageerror", e => console.log("PAGEERR", e.message));
await p.addInitScript((plan) => {
  window.__inv = [];
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  ipc.invoke = async (c, a) => {
    window.__inv.push([c, a === undefined ? null : JSON.parse(JSON.stringify(a))]);
    if (c === "list-servers") return [];
    if (c === "instance:serverPlan") return plan;
    if (c === "make-server") return { name: a.name };
    if (c === "server:fromInstance") return { success: true, world: "Base", done: [] };
    return real(c, a);
  };
}, plan);
await p.goto(new URL("../frontend/server.html?fromInstance=5", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1500);
const text = await p.evaluate(() => document.querySelector(".ni-overlay:last-child").textContent);
check("the Server Manager opens on the last page of a server made from it",
  [await p.$eval(".ni-overlay:last-child h2", e => e.textContent), /Left out, as they only belong on a player's game: (Sodium, Embeddium|Embeddium, Sodium)/.test(text)],
  ["A server from SMP Pack", true]);
check("listing its server-side mods, worlds and packs, not the client-only mods",
  [["Lithium", "JEI", "Base", "Creative", "Faithful"].every(t => text.includes(t)), /Sodium[^,.]*(Remove|✕)/.test(text)], [true, false]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-child .ni-actions button")].find(x => x.textContent === "Make the server").click());
await p.waitForTimeout(800);
const inv = await p.evaluate(() => window.__inv);
const made = (inv.find(i => i[0] === "make-server") || [])[1] || {};
check("Make the server makes it on the instance's version and loader", [made.name, made.version, made.type], ["SMP Pack server", "1.21.4", "fabric"]);
check("and brings across what was kept", (((inv.find(i => i[0] === "server:fromInstance") || [])[1] || {}).keep || []).slice().sort(),
  ["mods/jei.jar", "mods/lithium.jar", "resourcepacks/Faithful.zip", "saves/Base", "saves/Creative"]);
check("the address no longer asks again on a reload", await p.evaluate(() => location.search), "");

// The menu entry.
const instHtml = fs.readFileSync(new URL("../frontend/instances.html", import.meta.url), "utf8");
check("the instance menu has Make a server…, going to the Server Manager",
  [/data-action="make-server">Make a server…</.test(instHtml), /server\.html\?fromInstance=/.test(instHtml)], [true, true]);

await b.close();
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
