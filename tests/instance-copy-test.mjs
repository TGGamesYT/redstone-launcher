// "Copy instance…": the original's files come across -- worlds, configs,
// options -- less the shared caches and less the mods, resource packs and
// shader packs left out on the page; what the page does not set comes from
// the original; a changed version moves the mods over.
import fs from "fs";
import os from "os";
import path from "path";
import { fileURLToPath } from "url";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const i = main.indexOf('ipcMain.handle("instance:copyFrom"');
const body = main.slice(main.indexOf("async (event", i), main.indexOf("\n});\n", i) + 2);
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "copy-"));
const root = (id) => path.join(tmp, id);
const put = (rel, txt = "x") => { const f = path.join(root("orig"), rel); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, txt); };
["mods/sodium.jar", "mods/lithium.jar", "mods/sub/inner.txt", "resourcepacks/pack.zip", "shaderpacks/bsl.zip", "config/sodium.json", "saves/World/level.dat", "options.txt", "logs/latest.log", "versions/1.21.4/1.21.4.jar"].forEach(r => put(r));
fs.mkdirSync(root("copy"), { recursive: true });
let profiles = [
  { id: "orig", name: "Orig", version: "1.21.4", loader: "fabric", loaderVersion: "0.16.10", ramMax: 6144, launchArgs: "-Dx=1" },
  { id: "copy", name: "Orig (copy)", version: "1.21.4", loader: "fabric", loaderVersion: "" },
];
const sent = [];
let migrated = null;
const handler = new Function("fs", "path", "loadProfiles", "saveProfiles", "broadcastProfiles", "instanceRoot", "sendEverywhere", "migrateContentToVersion", "return " + body)(
  fs, path, async () => JSON.parse(JSON.stringify(profiles)), (p) => { profiles = p; }, () => {}, root, (c, m) => sent.push([c, m]),
  async (id, v, l) => { migrated = [id, v, l]; return {}; });

const list = (d) => { const out = []; const walk = (a, rel) => { for (const e of fs.readdirSync(a, { withFileTypes: true })) { const r = rel ? rel + "/" + e.name : e.name; e.isDirectory() ? walk(path.join(a, e.name), r) : out.push(r); } }; walk(d, ""); return out.sort(); };
const r = await handler({}, { fromId: "orig", toId: "copy", keep: ["mods/sodium.jar", "resourcepacks/pack.zip"] });
check("it copies", [r.success, r.migrating], [true, false]);
check("everything but the caches, and in the listed folders only what was kept", list(root("copy")),
  ["config/sodium.json", "mods/sodium.jar", "mods/sub/inner.txt", "options.txt", "resourcepacks/pack.zip", "saves/World/level.dat"]);
const c = profiles.find(p => p.id === "copy");
check("what the page does not set comes from the original", [c.ramMax, c.launchArgs, c.loaderVersion, c.copiedFrom], [6144, "-Dx=1", "0.16.10", "orig"]);
check("nothing to move with the version unchanged", migrated, null);

fs.rmSync(root("copy"), { recursive: true }); fs.mkdirSync(root("copy"));
profiles[1] = { id: "copy", name: "Orig (copy)", version: "1.21.5", loader: "fabric", loaderVersion: "" };
const r2 = await handler({}, { fromId: "orig", toId: "copy", keep: ["mods/sodium.jar"] });
await new Promise(res => setTimeout(res, 20));
check("a changed version moves the mods to it", [r2.migrating, migrated], [true, ["copy", "1.21.5", "fabric"]]);
check("and not the original's loader build", profiles.find(p => p.id === "copy").loaderVersion, "");
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
