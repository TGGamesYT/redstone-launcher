// A Prism / MultiMC instance zip (ModFest 26's, which runs unsup) becomes an
// instance with its game, loader, name, icon and game folder -- unsup.ini
// included -- and nothing installed on unsup's behalf: its Java agent is
// what is kept, fetched once (checked against the repository's SHA-1) and
// attached at launch, so unsup installs and updates the mods itself.
import fs from "fs";
import os from "os";
import path from "path";
import crypto from "crypto";
import AdmZip from "adm-zip";
import { fileURLToPath } from "url";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const fn = (head) => { const i = main.indexOf(head); if (i < 0) throw new Error("no " + head); return main.slice(i, main.indexOf("\n}\n", i) + 2); };
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "prism-"));
// The shape of the ModFest 26 export, inside a folder of its name as Prism
// sometimes zips it.
const z = new AdmZip();
z.addFile("ModFest 26/instance.cfg", Buffer.from("[General]\nConfigVersion=1.2\niconKey=ModFest-26\nname=ModFest 26\nInstanceType=OneSix\n"));
z.addFile("ModFest 26/mmc-pack.json", Buffer.from(JSON.stringify({ formatVersion: 1, components: [{ uid: "net.minecraft", version: "26.1.2" }, { uid: "com.unascribed.unsup", cachedVersion: "1.2.0" }, { uid: "net.fabricmc.fabric-loader", version: "0.19.2" }] })));
z.addFile("ModFest 26/patches/com.unascribed.unsup.json", Buffer.from(JSON.stringify({ formatVersion: 1, name: "unsup", uid: "com.unascribed.unsup", version: "1.2.0", "+agents": [{ name: "com.unascribed:unsup:1.2.0", url: "https://repo.sleeping.town" }] })));
z.addFile("ModFest 26/.minecraft/unsup.ini", Buffer.from("version=1\nsource_format=packwiz\nsource=https://modfest.github.io/modfest-26/test/pack.toml\n[branding]\nmodpack_name=ModFest 26\n"));
z.addFile("ModFest 26/ModFest-26.png", Buffer.from("png"));
const zipPath = path.join(tmp, "ModFest-26.zip");
z.writeZip(zipPath);

let saved = [];
const dataDir = path.join(tmp, "data");
const safeInstancePath = (root, rel) => { const p = path.resolve(root, rel); return p.startsWith(path.resolve(root) + path.sep) ? p : null; };
const jar = Buffer.from("agent jar");
let fetched = 0;
const api = new Function("fs", "path", "AdmZip", "dataDir", "getUniqueFolderName", "safeInstancePath", "loadProfiles", "saveProfiles", "downloadFile", "fetch", "computeSHA1",
  [fn("function isMmcInstanceZip("), fn("function iniValues("), fn("async function importMmcZip("), fn("async function javaAgentArgs("), "return { isMmcInstanceZip, importMmcZip, javaAgentArgs };"].join("\n"))(
  fs, path, AdmZip, dataDir, (n) => n, safeInstancePath, async () => saved, (p) => { saved = p; },
  async (url, dest) => { fetched++; fs.writeFileSync(dest, jar); },
  async (url) => ({ ok: true, text: async () => crypto.createHash("sha1").update(jar).digest("hex") + "  unsup-1.2.0.jar" }),
  (f) => crypto.createHash("sha1").update(fs.readFileSync(f)).digest("hex"));

check("it is recognised as a Prism instance", api.isMmcInstanceZip(new AdmZip(zipPath)), true);
const r = await api.importMmcZip(zipPath);
const p = r.profile;
check("the game, loader and name", [r.success, p.name, p.version, p.loader, p.loaderVersion], [true, "ModFest 26", "26.1.2", "fabric", "0.19.2"]);
check("its icon", p.icon, "data:image/png;base64," + Buffer.from("png").toString("base64"));
check("unsup's agent is kept, and where the pack comes from", [p.agents, p.unsup],
  [[{ name: "com.unascribed:unsup:1.2.0", url: "https://repo.sleeping.town", from: "unsup" }], { source: "https://modfest.github.io/modfest-26/test/pack.toml", format: "packwiz" }]);
check("the game folder is copied as it is: unsup.ini, and no mods installed on its behalf",
  fs.readdirSync(path.join(dataDir, "client", "ModFest 26")), ["unsup.ini"]);
const args = await api.javaAgentArgs(p);
check("at launch the agent is attached", args, ["-javaagent:" + path.join(dataDir, "agents", "com", "unascribed", "unsup", "1.2.0", "unsup-1.2.0.jar")]);
await api.javaAgentArgs(p);
check("and fetched only once", fetched, 1);
const logs = [];
check("an agent from a repository that is not https is refused",
  await api.javaAgentArgs({ agents: [{ name: "a:b:1", url: "http://example.com" }] }, (m) => logs.push(m)), []);
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
