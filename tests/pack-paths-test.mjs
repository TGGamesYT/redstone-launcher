// A downloaded modpack names the paths its files go to. Written as
// path.join(folder, entry), an entry like ../../x lands outside the instance
// ("zip slip"). Every place a pack's paths are written goes through
// safeInstancePath in main.js, which refuses anything that leaves the folder.
import fs from "fs";
import path from "path";
import os from "os";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const src = main.slice(main.indexOf("function safeInstancePath("), main.indexOf("\n}\n", main.indexOf("function safeInstancePath(")) + 3);
const safeInstancePath = new Function("path", `${src}; return safeInstancePath;`)(path);
const base = path.join(os.tmpdir(), "inst");
check("an entry inside the instance is written there", safeInstancePath(base, "mods/a.jar"), path.join(base, "mods", "a.jar"));
check("one that climbs out is refused", [safeInstancePath(base, "../evil.jar"), safeInstancePath(base, "mods/../../evil.jar"), safeInstancePath(base, "/etc/passwd".slice(0) === "/etc/passwd" ? "../../../../etc/passwd" : "")], [null, null, null]);
check("one that only looks like it is fine", safeInstancePath(base, "a..b/c.txt"), path.join(base, "a..b", "c.txt"));

// No pack-supplied path is joined onto a folder unchecked any more.
for (const raw of [
  "path.join(profileFolder, relativePath)",
  "path.join(profileFolder, fileObj.path",
  "const out = path.join(dir, rel)",
  "path.join(dir, String(f.path)",
]) check(`no unchecked ${raw}`, main.includes(raw), false);

console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
