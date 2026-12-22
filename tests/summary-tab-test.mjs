// The Summary tabs. A server's is a host's panel -- status, its players
// (online, operators, whitelist, bans) and what each carries, its world and
// settings; an instance's is what is in it, its play time, its space and its
// setup. Read from real files here: a server folder with player data, a
// level.dat, ops and a whitelist.
import fs from "fs";
import os from "os";
import path from "path";
import { fileURLToPath, pathToFileURL } from "url";
import nbt from "prismarine-nbt";
import { chromium } from "playwright";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "summary-"));
const srv = path.join(tmp, "servers", "Lobby");
const put = (rel, data) => { const f = path.join(srv, rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, data); };
const STEVE = "11111111-2222-3333-4444-555555555555", ALEX = "aaaaaaaa-bbbb-cccc-dddd-eeeeeeeeeeee";
put("serverinfo.json", JSON.stringify({ name: "Lobby", version: "1.21.4", type: "paper", launchArgs: "-Xmx4G" }));
put("server.properties", "motd=Hello there\nmax-players=10\nwhite-list=true\nlevel-name=world\ndifficulty=hard\ngamemode=survival\nserver-port=25570\n");
put("usercache.json", JSON.stringify([{ name: "Steve", uuid: STEVE }, { name: "Alex", uuid: ALEX }]));
put("ops.json", JSON.stringify([{ uuid: STEVE, name: "Steve", level: 4 }]));
put("whitelist.json", JSON.stringify([{ uuid: STEVE, name: "Steve" }, { uuid: ALEX, name: "Alex" }]));
put("banned-players.json", JSON.stringify([{ uuid: ALEX, name: "Alex", reason: "x" }]));
put("logs/latest.log", "[10:00:00] [Server thread/INFO]: Steve joined the game\n[10:05:00] [Server thread/INFO]: Alex joined the game\n[10:06:00] [Server thread/INFO]: Alex left the game\n");
put("plugins/EssentialsX.jar", "x");
put("world/stats/" + STEVE + ".json", JSON.stringify({ stats: { "minecraft:custom": { "minecraft:play_time": 72000, "minecraft:deaths": 3 } } }));
const T = nbt;
const item = (slot, id, count, extra) => ({ Slot: T.byte(slot), id: T.string(id), count: T.int(count), ...(extra || {}) });
put("world/playerdata/" + STEVE + ".dat", nbt.writeUncompressed({ type: "compound", name: "", value: {
  Health: T.float(15), foodLevel: T.int(18), XpLevel: T.int(30), XpP: T.float(0.5), playerGameType: T.int(0),
  Dimension: T.string("minecraft:the_nether"), Pos: T.list(T.double([100.4, 64, -20.6])), SelectedItemSlot: T.int(2),
  Inventory: T.list(T.comp([
    { Slot: T.byte(0), id: T.string("minecraft:diamond_sword"), count: T.int(1), components: T.comp({ "minecraft:enchantments": T.comp({ levels: T.comp({ "minecraft:sharpness": T.int(5) }) }) }) },
    { Slot: T.byte(9), id: T.string("minecraft:cobblestone"), count: T.int(64) },
    { Slot: T.byte(103), id: T.string("minecraft:diamond_helmet"), count: T.int(1) },
  ])),
  EnderItems: T.list(T.comp([{ Slot: T.byte(4), id: T.string("minecraft:elytra"), count: T.int(1) }])),
} }));
put("world/level.dat", nbt.writeUncompressed({ type: "compound", name: "", value: { Data: T.comp({
  LevelName: T.string("Lobby World"), Time: T.long([0, 2400000]), Difficulty: T.byte(3), GameType: T.int(0),
  Version: T.comp({ Name: T.string("1.21.4") }), WorldGenSettings: T.comp({ seed: T.long([0, 12345]) }),
  SpawnX: T.int(0), SpawnY: T.int(70), SpawnZ: T.int(0),
}) } }));

// The handlers, with what they lean on.
const block = main.slice(main.indexOf("// ── Summary tabs"), main.indexOf("// A server, zipped:"));
const handlers = {};
const fnSrc = (name) => { const i = main.indexOf(`\nfunction ${name}(`) + 1; return main.slice(i, main.indexOf("\n}\n", i) + 2); };
new Function("fs", "path", "nbt", "ipcMain", "loadProfiles", "instanceRoot", "serverRoot", "serverManager", "loadPlaytime", "pathToFileURL", "packDir",
  fnSrc("nbtLongToNumber") + "\n" + block)(
  fs, path, nbt, { handle: (c, f) => { handlers[c] = f; } }, async () => [], () => tmp, (n) => path.join(tmp, "servers", n),
  { runtimeOf: () => ({ running: true, pid: process.pid, startedAt: Date.now() - 3600000 }) }, () => ({}), pathToFileURL, (n) => path.join(tmp, "servers", n, "resourcepacks"));

const s = await handlers["server:summary"]({}, { name: "Lobby" });
check("the server: up, its address, players on of the max, memory allowed", [s.success, s.running, s.port, s.onlineCount, s.props.maxPlayers, s.memoryMax], [true, true, 25570, 1, 10, 4294967296]);
check("everybody who has joined, who is on, operators, whitelist and bans",
  s.players.map(p => [p.name, p.online, p.op, p.whitelisted, p.banned]), [["Steve", true, true, true, false], ["Alex", false, false, true, true]]);
check("with their play time and deaths from the world's stats", [s.players[0].playTicks, s.players[0].deaths], [72000, 3]);
check("the world: its name, seed, age and difficulty", [s.world.levelName, s.world.seed, Math.floor(s.world.ticks / 24000), s.world.difficulty], ["Lobby World", "12345", 100, 3]);
check("and what it has", s.content, { mods: 0, plugins: 1, resourcepacks: 0 });

const pl = await handlers["server:player"]({}, { name: "Lobby", uuid: STEVE });
check("one player: health, food, level, where",
  [pl.success, pl.health, pl.food, pl.xpLevel, pl.dimension, pl.pos], [true, 15, 18, 30, "the_nether", [100.4, 64, -20.6]]);
check("and what they carry: hotbar, inventory, armour, ender chest, enchanted marked",
  [pl.main[0], pl.main[9], pl.armor.head && pl.armor.head.id, pl.ender[4] && pl.ender[4].id, pl.selected],
  [{ id: "minecraft:diamond_sword", count: 1, label: null, enchanted: true }, { id: "minecraft:cobblestone", count: 64, label: null, enchanted: false }, "minecraft:diamond_helmet", "minecraft:elytra", 2]);
check("a name that is not a uuid is not read", (await handlers["server:player"]({}, { name: "Lobby", uuid: "../../x" })).success, false);

// ── The pages ──
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const SP = process.env.SP;
{
  const p = await b.newPage({ viewport: { width: 1400, height: 900 } });
  await p.addInitScript(STUB);
  await p.addInitScript(({ s, pl }) => {
    window.__cmds = [];
    const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
    ipc.invoke = async (c, a, b2) => {
      if (c === "list-servers") return [{ name: "Lobby", version: "1.21.4", type: "paper", status: "running" }];
      if (c === "get-server-info") return { name: "Lobby", version: "1.21.4", type: "paper", status: "running", port: 25570 };
      if (c === "server:summary") return s;
      if (c === "server:player") return pl;
      if (c === "server-fs:list") return { path: "", entries: [] };
      if (c === "send-server-command") { window.__cmds.push(b2); return { success: true }; }
      return real(c, a, b2);
    };
  }, { s, pl });
  const errs = []; p.on("pageerror", e => errs.push(e.message));
  await p.goto(new URL("../frontend/server.html?srv=Lobby&tab=summary", import.meta.url).href, { waitUntil: "load" });
  await p.waitForTimeout(1500);
  check("the server's Summary tab is the first tab, and draws its cards",
    [await p.$eval(".srv-tabs .srv-tab", e => e.textContent), await p.$$eval("#srvSummary .sm-card > h3", hs => hs.map(h => h.textContent.trim()))],
    ["Summary", ["dnsStatus", "groupsPlayersEveryone 2Online 1Operators 1Whitelist 2Banned 1Whitelist & ops", "publicWorld", "settingsSettings", "extensionContent"]]);
  if (SP) await p.screenshot({ path: SP + "/sum-server.png" });
  await p.evaluate(() => document.querySelector("#srvSummary .sm-row").click());
  await p.waitForTimeout(800);
  check("a player opens with their stats and inventory",
    [await p.$eval(".smp-modal h2", e => e.textContent), await p.$$eval(".smp-modal .smp-grid .smp-cell", c => c.length), await p.$eval(".smp-modal .smp-hotbar .sel", e => e.title)],
    ["SteveOP", 63, ""]);
  check("the enchanted sword is marked, the stack has its count",
    await p.evaluate(() => [...document.querySelectorAll(".smp-modal .smp-cell")].filter(c => c.title).map(c => [c.title, c.classList.contains("ench")]).slice(0, 4)),
    [["diamond helmet", false], ["cobblestone ×64", false], ["diamond sword", true], ["elytra", false]]);
  if (SP) await p.screenshot({ path: SP + "/sum-player.png" });
  await p.evaluate(() => [...document.querySelectorAll(".smp-modal .smp-actions button")].find(x => x.textContent === "Take op").click());
  await p.waitForTimeout(200);
  check("and what a host does is sent as a command", await p.evaluate(() => window.__cmds), ["deop Steve"]);
  check("no page errors", errs, []);
  await p.close();
}
{
  const p = await b.newPage({ viewport: { width: 1400, height: 900 } });
  await p.addInitScript(STUB);
  await p.addInitScript(() => {
    const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
    ipc.invoke = async (c, a) => {
      if (c === "instance:summary") return { success: true,
        content: { mods: 42, modsOff: 3, waiting: 2, resourcepacks: 4, shaderpacks: 1, worlds: 5, screenshots: 12, schematics: 0 },
        size: 3.2 * 1073741824, sizePartial: false, parts: { mods: 600 * 1048576, saves: 2 * 1073741824, resourcepacks: 300 * 1048576, shaderpacks: 0, screenshots: 80 * 1048576, config: 2 * 1048576, logs: 9 * 1048576 },
        worlds: [{ folder: "Base", name: "My Base", last: Date.now() - 7200000, mode: 0, icon: null }, { folder: "C", name: "Creative Test", last: Date.now() - 9e7, mode: 1, icon: null }], latestShot: null,
        play: { total: 36 * 3600000, sessions: 18, last: Date.now() - 86400000 },
        setup: { loader: "fabric", loaderVersion: "0.16.10", version: "1.21.4", ramMin: 2048, ramMax: 8192, launchArgs: "", javaPath: null, modpack: "Fabulously Optimized", keepUpdated: true, agents: 0, unsup: false } };
      if (c === "get-instance-mods") {
        const dot = (col) => { const cv = document.createElement("canvas"); cv.width = cv.height = 16; const x = cv.getContext("2d"); x.fillStyle = col; x.fillRect(0, 0, 16, 16); return cv.toDataURL(); };
        return a.tab === "mods" ? [{ icon: dot("#4a8") }, { icon: dot("#a48") }, { icon: dot("#48a") }] : [{ icon: dot("#da3") }];
      }
      if (c === "get-selected-player") return 1;
      return real(c, a);
    };
    window.__launched = [];
    const ipc2 = require("electron").ipcRenderer; const send = ipc2.send.bind(ipc2);
    ipc2.send = (c, a) => { if (c === "launch-profile") window.__launched.push(a); try { send(c, a); } catch { } };
  });
  await p.goto(new URL("../frontend/instances.html", import.meta.url).href, { waitUntil: "load" });
  await p.waitForTimeout(500);
  const out = await p.evaluate(async () => {
    const host = document.createElement("div"); host.style.cssText = "position:fixed;left:90px;top:120px;width:1080px;bottom:0;overflow:auto;background:var(--very-dark);z-index:9999;padding:16px;"; document.body.appendChild(host);
    window.__host = host;
    await window.Summary.instance(host, { id: 1, name: "FO", loader: "fabric", version: "1.21.4" }, { goTab: (t) => { window.__went = t; } });
    await new Promise(r => setTimeout(r, 300));
    return [host.querySelector(".si-hero .big").textContent, [...host.querySelectorAll(".si-hero .tag")].map(t => t.textContent),
      [...host.querySelectorAll(".si-tile .txt")].map(t => t.textContent), host.querySelectorAll(".si-tile .stack img").length,
      [...host.querySelectorAll(".si-sec h4")].map(h => h.textContent), !!host.querySelector(".sm-card")];
  });
  check("an instance's Summary is a page about it, not a server's dashboard: a banner with its play time, what is in it by its icons, worlds to jump into, then space and setup",
    out, ["1d 12h played", ["sports_esportsFabric 0.16.10 · 1.21.4", "inventory_2From Fabulously Optimized · kept up to date"],
      ["42mods3 switched off", "4resource packs", "1shader pack", "5worlds", "12screenshots"], 4,
      ["What's in it", "Jump back in", "Space", "How it is set up"], false]);
  await p.evaluate(() => window.__host.querySelector(".si-world .si-play").click());
  await p.waitForTimeout(200);
  check("a world's play button starts the game straight into it", await p.evaluate(() => window.__launched), [{ profileId: 1, playerId: 1, quickPlay: { type: "singleplayer", identifier: "Base" } }]);
  if (SP) await p.screenshot({ path: SP + "/sum-inst.png" });
  const inst = fs.readFileSync(new URL("../frontend/instances.html", import.meta.url), "utf8");
  check("and it is the first of an instance's tabs", /const tabs = \["Summary", "Logs"/.test(inst), true);
  await p.close();
}
await b.close();
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
