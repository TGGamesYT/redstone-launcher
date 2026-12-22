// A server's world and players, set up when it is made: world type (a
// superflat's layers, one biome, a mod's own), seed, structures, hardcore,
// difficulty, game mode, the server's settings, game rules for the new world
// (sent once it first says it is ready), whitelist and operators. And on a
// server that exists, its whitelist and operators changed from its Summary.
// The dev mods switch is on the Mods tab, not in the three-dot menu.
import fs from "fs";
import os from "os";
import path from "path";
import crypto from "crypto";
import { fileURLToPath } from "url";
import { chromium } from "playwright";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

// ── The main process ──
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "srvsetup-"));
const root = (n) => path.join(tmp, n);
fs.mkdirSync(root("SMP"), { recursive: true });
fs.writeFileSync(path.join(root("SMP"), "serverinfo.json"), JSON.stringify({ name: "SMP", version: "1.21.4", type: "paper" }));
fs.writeFileSync(path.join(root("SMP"), "server.properties"), "motd=SMP\nserver-port=25565\nonline-mode=false\n");
const fnSrc = (name) => { const i = main.indexOf(`\nfunction ${name}(`) + 1; return main.slice(i, main.indexOf("\n}\n", i) + 2); };
const block = main.slice(main.indexOf("// ── Setting a server up"), main.indexOf('ipcMain.handle("send-server-command"'));
const handlers = {}, sent = [];
let running = false;
const api = new Function("fs", "path", "crypto", "ipcMain", "serverRoot", "serverManager", "headUuidForName", "_headUuid",
  fnSrc("offlineUuid") + "\n" + block + "\nreturn { applyPendingGamerules };")(
  fs, path, crypto, { handle: (c, f) => { handlers[c] = f; } }, root,
  { runtimeOf: () => ({ running }), sendServerCommand: async (n, c) => { sent.push(c); } },
  async () => null, new Map());

const setup = {
  levelType: "minecraft:flat", generatorSettings: JSON.stringify({ layers: [{ block: "minecraft:bedrock", height: 1 }], biome: "minecraft:desert" }),
  seed: "12345", structures: false, difficulty: "hard", gamemode: "creative", motd: "Hello\nthere", maxPlayers: 8, onlineMode: false,
  whitelist: true, whitelisted: ["Steve", "Alex"], ops: ["Steve", "no such!"],
  gamerules: { keepInventory: true, randomTickSpeed: 10, "bad rule;stop": true },
};
const r = await handlers["server:applySetup"]({}, { name: "SMP", setup });
const props = fs.readFileSync(path.join(root("SMP"), "server.properties"), "utf8");
check("the world and the server's settings go into server.properties",
  ["level-type=minecraft:flat", "level-seed=12345", "generate-structures=false", "difficulty=hard", "gamemode=creative", "max-players=8",
    "white-list=true", "enforce-whitelist=true", "online-mode=false", "motd=Hello there", 'generator-settings={"layers":[{"block":"minecraft:bedrock","height":1}],"biome":"minecraft:desert"}']
    .map(l => props.split("\n").includes(l)), Array(11).fill(true));
const wl = JSON.parse(fs.readFileSync(path.join(root("SMP"), "whitelist.json"), "utf8"));
const ops = JSON.parse(fs.readFileSync(path.join(root("SMP"), "ops.json"), "utf8"));
check("the whitelist and operators are written, with the UUIDs an offline server gives those names",
  [wl.map(w => w.name), ops.map(o => [o.name, o.level]), wl[0].uuid], [["Steve", "Alex"], [["Steve", 4]], "5627dd98-e6be-3c21-b8a8-e92344183641"]);
check("a name that is not one is reported, not written", r.players.ops.failed, ["no such!"]);
const info = JSON.parse(fs.readFileSync(path.join(root("SMP"), "serverinfo.json"), "utf8"));
check("game rules wait for the world, and only real ones", info.pendingGamerules, { keepInventory: true, randomTickSpeed: 10 });
await api.applyPendingGamerules("SMP");
check("once the server says it is ready, they are sent, once",
  [sent, JSON.parse(fs.readFileSync(path.join(root("SMP"), "serverinfo.json"), "utf8")).pendingGamerules], [["gamerule keepInventory true", "gamerule randomTickSpeed 10"], undefined]);
check("and that is hooked to the server's own ready line", /if \(\/\\\]: Done \\\(\/\.test\(line\)\) applyPendingGamerules\(name\)/.test(main), true);
sent.length = 0;
await handlers["server:setPlayers"]({}, { name: "SMP", list: "whitelist", remove: ["Alex"], add: ["Notch"] });
check("a stopped server's whitelist is edited in place",
  JSON.parse(fs.readFileSync(path.join(root("SMP"), "whitelist.json"), "utf8")).map(w => w.name), ["Steve", "Notch"]);
running = true;
await handlers["server:setPlayers"]({}, { name: "SMP", list: "ops", add: ["Alex"], remove: ["Steve"] });
check("a running one is told with the game's own commands", sent, ["op Alex", "deop Steve"]);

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
  ipc.invoke = async (c, a, b2) => {
    window.__inv.push([c, a === undefined ? null : JSON.parse(JSON.stringify(a))]);
    if (c === "list-servers") return [{ name: "Lobby", version: "1.21.4", type: "paper", status: "stopped" }];
    if (c === "get-setting") return a === "devMode" ? true : null;
    if (c === "make-server") return { name: a.name };
    if (c === "server:applySetup") return { success: true, players: {} };
    if (c === "get-server-info") return { name: "Lobby", version: "1.21.4", type: "paper", status: "stopped", port: 25565 };
    if (c === "devmod:get") return { enabled: false, mods: [] };
    if (c === "server-fs:list") return { path: "", entries: [] };
    if (c === "server:summary") return { success: true, name: "Lobby", type: "paper", version: "1.21.4", running: false, port: 25565, props: { maxPlayers: 20, whitelist: false },
      world: { name: "world", exists: false }, players: [{ name: "Steve", uuid: "u", op: true, whitelisted: false, banned: false, online: false }], onlineCount: 0, content: { mods: 0, plugins: 0, resourcepacks: 0 }, size: 0 };
    if (c === "server:setPlayers") return { success: true, done: a.add || a.remove };
    return real(c, a, b2);
  };
});
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.goto(new URL("../frontend/server.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1000);
await p.evaluate(() => window.NewInstance.build(newServerOpts(), { __resume: { version: "1.21.4", loader: "paper", carry: { name: "Build" } } }));
await p.waitForTimeout(1000);
check("the last page of making a server has World & players", await p.$eval(".ni-setup b", e => e.textContent), "World & players");
await p.click(".ni-setup");
await p.waitForTimeout(300);
check("it opens on the world, with every kind there is",
  [await p.$$eval(".sx-tab", t => t.map(x => x.dataset.pane)), await p.$$eval(".sx-type b", t => t.map(x => x.textContent))],
  [["world", "rules", "players", "server"], ["Normal", "Superflat", "Large biomes", "Amplified", "Single biome", "Other"]]);
await p.click('.sx-type[data-type="minecraft:flat"]');
await p.waitForTimeout(100);
await p.evaluate(() => [...document.querySelectorAll(".sx-chip")].find(b => b.textContent === "Redstone ready").click());
await p.waitForTimeout(100);
await p.fill("#sxSeed", "777");
await p.evaluate(() => [...document.querySelectorAll(".sx-seg button")].find(b => b.textContent === "Hard").click());
check("Superflat shows its layers, from the preset picked", await p.$$eval(".sx-layers div", d => d.map(x => x.textContent)), ["Bedrock1 high", "Stone3 high", "Sandstone52 high"]);
await p.click('.sx-tab[data-pane="rules"]');
await p.evaluate(() => document.querySelector('.sx-rule[data-rule="keepInventory"] input').click());
await p.click('.sx-tab[data-pane="players"]');
await p.fill(".sx-cols .sx-sec:nth-child(2) .sx-add input", "Steve");
await p.click(".sx-cols .sx-sec:nth-child(2) .sx-add button");
await p.waitForTimeout(100);
if (process.env.SP) await p.screenshot({ path: process.env.SP + "/sx.png" });
await p.click("#sxDone");
await p.waitForTimeout(200);
check("Done says what was picked on the page", await p.$eval(".ni-setup small", e => e.textContent), "Superflat (Redstone ready) · Hard · seed 777 · 1 rule · 1 op");
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:last-child .ni-actions button")].find(x => x.textContent === "Create").click());
await p.waitForTimeout(800);
const applied = (await p.evaluate(() => window.__inv)).find(i => i[0] === "server:applySetup");
check("Create makes the server and applies it",
  applied && [applied[1].name, applied[1].setup.levelType, applied[1].setup.seed, applied[1].setup.difficulty, applied[1].setup.gamerules, applied[1].setup.ops, JSON.parse(applied[1].setup.generatorSettings).biome],
  ["Build", "minecraft:flat", "777", "hard", { keepInventory: true }, ["Steve"], "minecraft:desert"]);

// An existing server.
await p.evaluate(() => openDetail({ name: "Lobby", version: "1.21.4", type: "paper", status: "stopped" }));
await p.waitForTimeout(800);
check("dev mods are in neither the three-dot menu nor on the Plugins tab",
  await p.$$eval("#dMenu #dDevMods, #srvDevModsEnable, [data-panel='mods'] input[type=checkbox]", x => x.length), 0);
await p.click("#dEdit");
await p.waitForTimeout(800);
const devTab = await p.evaluate(() => [...document.querySelectorAll(".ni-set-tabs button, .ni-set-tabs [data-tab], .ni-set .tabstrip button")].map(b => b.textContent.trim()));
check("they are on the Developer tab of the server's settings, as an instance's are", devTab.includes("Developer"), true);
await p.evaluate(() => [...document.querySelectorAll(".ni-set-tabs button, .ni-set .tabstrip button")].find(b => b.textContent.trim() === "Developer").click());
await p.waitForTimeout(200);
check("as a Dev plugins switch", await p.evaluate(() => [...document.querySelectorAll(".ni-switch .t")].map(t => t.textContent).includes("Dev plugins")), true);
await p.evaluate(() => window.NewInstance.closeAll());
await p.keyboard.press("Escape");
await p.waitForTimeout(300);
await p.evaluate(() => selectTab("summary"));
await p.waitForTimeout(800);
await p.evaluate(() => document.querySelector("#srvSummary .sm-manage").click());
await p.waitForTimeout(500);
await p.fill(".sx-cols .sx-sec:nth-child(1) .sx-add input", "Alex");
await p.click(".sx-cols .sx-sec:nth-child(1) .sx-add button");
await p.waitForTimeout(200);
check("the Summary's Players card changes the whitelist and operators of a server that exists",
  [await p.$$eval(".sx-cols .sx-sec:nth-child(2) .sx-person span", s => s.map(x => x.textContent)), (await p.evaluate(() => window.__inv)).filter(i => i[0] === "server:setPlayers").map(i => i[1])],
  [["Steve"], [{ name: "Lobby", list: "whitelist", add: ["Alex"], remove: [] }]]);
check("no page errors", errs, []);
await b.close();
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
