// Mods and packs from this computer for an instance being made: each file
// told apart by what is in it, copied where its kind goes (a world unpacked
// into saves), and nothing copied that was not picked in the dialog.
import fs from "fs";
import os from "os";
import path from "path";
import AdmZip from "adm-zip";
import { fileURLToPath } from "url";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const a = main.indexOf("const localPicked = new Set();");
const b = main.indexOf('// "Copy instance…": the new instance has been made from the original');
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "local-"));
const zip = (name, entries) => { const z = new AdmZip(); for (const [n, d] of Object.entries(entries)) z.addFile(n, Buffer.from(d)); const f = path.join(tmp, name); z.writeZip(f); return f; };
const files = {
  mod: zip("sodium.jar", { "fabric.mod.json": JSON.stringify({ id: "sodium" }) }),
  rp: zip("Faithful.zip", { "pack.mcmeta": "{}", "assets/minecraft/x.png": "x" }),
  dp: zip("Tweaks.zip", { "pack.mcmeta": "{}", "data/x/y.json": "{}" }),
  sh: zip("BSL.zip", { "shaders/final.fsh": "x" }),
  world: zip("My World.zip", { "My World/level.dat": "lvl", "My World/region/r.0.0.mca": "r" }),
  junk: zip("notes.zip", { "readme.txt": "hi" }),
};
const handlers = {};
let pick = [];
const instances = path.join(tmp, "inst");
const api = new Function("fs", "path", "AdmZip", "ipcMain", "dialog", "BrowserWindow", "readJarModInfo", "instanceRoot", "contentPath", "safeInstancePath", "sendEverywhere",
  main.slice(a, b) + "\nreturn { localKindOf };")(
  fs, path, AdmZip, { handle: (c, f) => { handlers[c] = f; } },
  { showOpenDialog: async () => ({ canceled: false, filePaths: pick }) }, { fromWebContents: () => null },
  () => ({ id: "sodium", loaders: ["fabric", "quilt"] }), (id) => path.join(instances, id),
  (type, id, tab, name) => path.join(instances, id, tab, name),
  (root, rel) => { const p = path.resolve(root, rel); return p.startsWith(path.resolve(root) + path.sep) ? p : null; }, () => {});

check("each is told apart by what is in it",
  Object.fromEntries(Object.entries(files).map(([k, f]) => [k, (api.localKindOf(f) || {}).type || null])),
  { mod: "mod", rp: "resourcepack", dp: "datapack", sh: "shader", world: "world", junk: null });
pick = Object.values(files);
const r = await handlers["files:pickLocal"]({ sender: null });
check("the picker returns what it recognised, and names what it did not", [r.files.map(f => f.type), r.unknown], [["mod", "resourcepack", "datapack", "shader", "world"], ["notes.zip"]]);
const add = await handlers["instance:addLocalFiles"]({}, { profileId: "new", files: [...r.files.map(f => ({ path: f.path })), { path: "/etc/passwd" }] });
const list = (d) => { const out = []; const walk = (x, rel) => { for (const e of fs.readdirSync(x, { withFileTypes: true })) { const p = rel ? rel + "/" + e.name : e.name; e.isDirectory() ? walk(path.join(x, e.name), p) : out.push(p); } }; walk(d, ""); return out.sort(); };
check("each goes where its kind goes, the world unpacked into saves", list(path.join(instances, "new")),
  ["datapacks/Tweaks.zip", "mods/sodium.jar", "resourcepacks/Faithful.zip", "saves/My World/level.dat", "saves/My World/region/r.0.0.mca", "shaderpacks/BSL.zip"]);
check("and a path that was not picked here is refused", add.failed, ["passwd (not a file picked here)"]);
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
