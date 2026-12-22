// A mod project's items and blocks in the icon picker, beside a game whose
// items are 1.21.4-style definitions. The game having definitions hid every
// item a mod had only models for -- which is a project before its datagen
// has been run, or a mod written the older way.
import fs from "fs";
import os from "os";
import path from "path";
import AdmZip from "adm-zip";
import { fileURLToPath } from "url";
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rl-projlist-"));
const put = (rel, text) => { const f = path.join(tmp, ...rel.split("/")); fs.mkdirSync(path.dirname(f), { recursive: true }); fs.writeFileSync(f, text); };
// The game: one block, one item, both the new way.
const jar = new AdmZip();
jar.addFile("assets/minecraft/blockstates/stone.json", Buffer.from('{"variants":{"":{"model":"minecraft:block/stone"}}}'));
jar.addFile("assets/minecraft/models/block/stone.json", Buffer.from('{"parent":"block/cube_all"}'));
jar.addFile("assets/minecraft/items/stick.json", Buffer.from('{"model":{"type":"model","model":"minecraft:item/stick"}}'));
jar.addFile("assets/minecraft/models/item/stick.json", Buffer.from('{"parent":"item/generated"}'));
const jarPath = path.join(tmp, "client.jar"); jar.writeZip(jarPath);
// The project: models only, no item definitions, no blockstates.
put("proj/build.gradle", "");
put("proj/src/main/resources/assets/mymod/models/item/gadget.json", '{"parent":"item/generated"}');
put("proj/src/main/resources/assets/mymod/models/block/thing.json", '{"parent":"block/cube_all"}');
fs.mkdirSync(path.join(tmp, "inst", "mods"), { recursive: true });

const IM = await import(path.join(ROOT, "backend", "icon-models.js"));
IM.configure({
  dataDir: path.join(tmp, "data"), log: () => { },
  findClientJar: () => jarPath, instanceRoot: () => path.join(tmp, "inst"),
  enabledResourcePacks: () => [], projectOf: () => ({ root: path.join(tmp, "proj"), modId: "mymod" }),
  devModRoots: () => [], downloadedVersions: () => ["1.21.4"],
});
const r = await IM.listModels({ profileId: 1, version: "1.21.4", kinds: ["block", "item"], limit: 100 });
const ids = (r.items || []).map(i => i.id).sort();
check("the game's own block and item are there", [ids.includes("minecraft:stone"), ids.includes("minecraft:item/stick")], [true, true]);
check("the project's item, from its model alone, is there too", ids.includes("mymod:item/gadget"), true);
check("and its block, from its model, though it has no blockstate yet", ids.includes("mymod:block/thing"), true);
const vanillaOff = await IM.listModels({ profileId: 1, version: "1.21.4", kinds: ["block", "item"], vanilla: false, limit: 100 });
check("asked for modded only, it is the project's two", (vanillaOff.items || []).map(i => i.id).sort(), ["mymod:block/thing", "mymod:item/gadget"]);
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
