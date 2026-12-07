// The same mod from Modrinth and from CurseForge is one mod.
//
// Installing it from one site after the other left two jars in the mods
// folder -- different file names, maybe different versions, the same mod id
// -- which crashes the game. The jar installed last replaces any other with
// its mod id. The real replaceSameModId and readJarModInfo, cut out of
// backend/main.js, run against real jars in a temporary folder.
import fs from "fs";
import os from "os";
import path from "path";
import { createRequire } from "module";
import { fileURLToPath } from "url";

const require = createRequire(import.meta.url);
const AdmZip = require("adm-zip");
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const src = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const cut = (head) => { const i = src.indexOf(head); return src.slice(i, src.indexOf("\n}\n", i) + 3); };
const replaceSameModId = new Function("fs", "path", "AdmZip",
  [cut("function readJarModInfo("), cut("function replaceSameModId(")].join("\n") + "\nreturn replaceSameModId;")(fs, path, AdmZip);

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "samemod-"));
const jar = (name, files) => { const z = new AdmZip(); for (const [n, c] of Object.entries(files)) z.addFile(n, Buffer.from(c)); z.writeZip(path.join(dir, name)); };
const fabric = (id) => ({ "fabric.mod.json": JSON.stringify({ id, version: "1" }) });

jar("sodium-fabric-0.6.jar", fabric("sodium"));                         // from Modrinth
jar("sodium-0.5-cf.jar.disabled", fabric("sodium"));                    // an older one, disabled
jar("sodium-dev.jar", fabric("sodium"));                                // a dev mod's swap jar
jar("lithium.jar", fabric("lithium"));                                  // another mod
jar("forge-mod.jar", { "META-INF/mods.toml": 'modId="sodium"' });       // same id, other loader's file
jar("Sodium-CurseForge-0.6.1.jar", fabric("sodium"));                   // the one just installed

const removed = replaceSameModId(dir, "Sodium-CurseForge-0.6.1.jar").sort();
check("every other jar with the same mod id goes, disabled ones too", removed,
  ["forge-mod.jar", "sodium-0.5-cf.jar.disabled", "sodium-fabric-0.6.jar"]);
check("what is left: the new one, the dev mod's jar and the other mod",
  fs.readdirSync(dir).sort(), ["Sodium-CurseForge-0.6.1.jar", "lithium.jar", "sodium-dev.jar"]);
check("a jar with no readable mod id replaces nothing", (jar("plain.jar", { "a.txt": "x" }), replaceSameModId(dir, "plain.jar")), []);

fs.rmSync(dir, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
