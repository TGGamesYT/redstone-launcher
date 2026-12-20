// What the Lunar Client entry of the importer says it is: the versions
// Lunar can run, read off its own folders -- never what the vanilla
// launcher ran last, out of the .minecraft the two share.
import fs from "fs";
import os from "os";
import path from "path";
import zlib from "zlib";
import { fileURLToPath } from "url";
import { compareVersions } from "../backend/loader-versions.js";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const fn = (head) => { const i = main.indexOf(head); if (i < 0) throw new Error("no " + head); return main.slice(i, main.indexOf("\n}\n", i) + 2); };
const code = [fn("function lunarVersions("), fn("function sniffInstanceVersion("), fn("function lunarInstances("),
  "return { lunarVersions, lunarInstances };"].join("\n");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "lunar-"));
const lunar = path.join(tmp, ".lunarclient"), mc = path.join(tmp, ".minecraft");
fs.mkdirSync(path.join(lunar, "offline", "multiver"), { recursive: true });
fs.mkdirSync(path.join(mc, "logs"), { recursive: true });
// The vanilla launcher last ran a Vivecraft profile.
fs.writeFileSync(path.join(mc, "logs", "latest.log"), "[main] args: --version, vivecraft-1.19.2-jrbudda-VR-b8-forge, --gameDir\n");
const api = new Function("fs", "path", "zlib", "loaderCompareVersions", "lunarRoot", "lunarGameDirs", "lunarProfileNames", code)(
  fs, path, zlib, compareVersions, () => lunar, () => [mc], () => []);

check("with nothing Lunar can run, the vanilla launcher's version is not offered",
  api.lunarInstances().map(i => [i.name, i.version || null, !!i.versionUnknown]), [["Lunar Client", null, true]]);
for (const f of ["v1_21_4-0.1.0-SNAPSHOT-all.jar", "v1_8-0.1.0-SNAPSHOT-all.jar", "lunar-lang.jar"]) fs.writeFileSync(path.join(lunar, "offline", "multiver", f), "");
check("the versions are read off multiver's jars", api.lunarVersions(lunar), ["1.8", "1.21.4"]);
check("one entry each", api.lunarInstances().map(i => i.name), ["Lunar Client 1.8", "Lunar Client 1.21.4"]);
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
