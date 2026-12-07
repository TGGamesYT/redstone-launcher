// An instance made from a mod or a modpack, and that project's builds.
//
// Two things hang off "does it have a build for this version":
//   - "Keep it up to date" puts its newest build for the instance's own
//     Minecraft version in at each start;
//   - following the newest Minecraft waits until it has a build for the new
//     version, instead of moving on and leaving the instance without the
//     very thing it was made for.
// Both ask originBuildFor, which is sliced out of main.js and run against
// answers shaped like Modrinth's and CurseForge's.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const src = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const a = src.indexOf("function originOf(p) {");
const b = src.indexOf("// Keep the mod or pack an instance was made from");
if (a < 0 || b < 0) { console.log("FAIL could not find originOf/originBuildFor in main.js"); process.exit(1); }
const code = src.slice(a, b);

const calls = [];
const MR = {
  // A mod with builds for 1.21.4 (fabric) only.
  "sod": [{ id: "v2", game_versions: ["1.21.4"], loaders: ["fabric"], files: [{ primary: true, filename: "sodium-0.6.jar", url: "https://cdn/sodium-0.6.jar" }] }],
  // A pack with a build for 1.21.4.
  "fo": [{ id: "p9", game_versions: ["1.21.4"], loaders: ["fabric"], files: [{ primary: true, filename: "fo-9.mrpack", url: "https://cdn/fo-9.mrpack" }] }],
};
const fetch = async (u) => {
  u = decodeURIComponent(String(u));
  calls.push(u);
  const m = /api\.modrinth\.com\/v2\/project\/([^/]+)\/version\?game_versions=\["([^"]+)"\](?:&loaders=\["([^"]+)"\])?/.exec(u);
  if (m) {
    const [, id, gv, loader] = m;
    const vs = (MR[id] || []).filter(v => v.game_versions.includes(gv) && (!loader || v.loaders.includes(loader)));
    return { ok: true, json: async () => vs };
  }
  if (u.includes("curseforge.tgdoescode.workers.dev/files?projectID=238222")) {
    return { ok: true, json: async () => ({ data: [
      { id: 11, fileName: "jei-old.jar", gameVersions: ["1.21.4", "Fabric"], fileDate: "2025-01-01" },
      { id: 12, fileName: "jei-new.jar", gameVersions: ["1.21.4", "Fabric"], fileDate: "2025-06-01" },
      { id: 13, fileName: "jei-forge.jar", gameVersions: ["1.21.4", "Forge"], fileDate: "2025-07-01" },
    ] }) };
  }
  return { ok: false, json: async () => ({}) };
};
const { originOf, originBuildFor } = new Function("fetch", code + "\nreturn { originOf, originBuildFor };")(fetch);

check("a mod-made instance's origin is the mod",
  originOf({ fromProject: { source: "modrinth", id: "sod", title: "Sodium" } }), { kind: "mod", source: "modrinth", id: "sod", title: "Sodium" });
check("a Modrinth pack instance's origin is the pack",
  originOf({ modpack: true, projectId: "fo", projectProvider: "modrinth", modpackName: "FO" }), { kind: "pack", source: "modrinth", id: "fo", title: "FO" });
check("an ordinary instance has none", originOf({ name: "x" }), null);

const mod = { kind: "mod", source: "modrinth", id: "sod" };
check("its build for the version and loader it is on",
  await originBuildFor(mod, "1.21.4", "fabric"), { id: "v2", url: "https://cdn/sodium-0.6.jar", fileName: "sodium-0.6.jar" });
check("no build for a newer version yet: following the newest has to wait",
  await originBuildFor(mod, "1.21.5", "fabric"), null);
check("nor for another loader", await originBuildFor(mod, "1.21.4", "forge"), null);
check("a pack's build is its .mrpack",
  (await originBuildFor({ kind: "pack", source: "modrinth", id: "fo" }, "1.21.4", "fabric")).fileName, "fo-9.mrpack");
check("on CurseForge, the newest file for the version and loader",
  (await originBuildFor({ kind: "mod", source: "curseforge", id: "238222" }, "1.21.4", "fabric")).fileName, "jei-new.jar");

// And the sweep that follows the newest Minecraft asks it before moving.
const sweep = src.slice(src.indexOf("async function autoUpdateTrackedInstances() {"));
const guarded = /const origin = originOf\(p\);[\s\S]{0,400}originBuildFor\(origin, target, p\.loader\)[\s\S]{0,300}continue;[\s\S]{0,200}p\.version = target;/.test(sweep.slice(0, 6000));
check("following the newest Minecraft skips an instance whose mod or pack has no build for it yet", guarded, true);

console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
