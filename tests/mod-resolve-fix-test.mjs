// Fixing what the mod loader refused: the backend half (main.js, cut out and
// run against a real folder with the network faked), and the window.
import fs from "fs";
import os from "os";
import path from "path";
import { chromium } from "playwright";
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const main = fs.readFileSync(new URL("../backend/main.js", import.meta.url), "utf8");
const fnSrc = (name) => {
  const i = main.indexOf(`\nfunction ${name}(`) >= 0 ? main.indexOf(`\nfunction ${name}(`) : main.indexOf(`\nasync function ${name}(`);
  if (i < 0) throw new Error("no " + name);
  return main.slice(i, main.indexOf("\n}\n", i) + 3);
};
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rl-fix-"));
const mods = path.join(tmp, "mods"); fs.mkdirSync(mods);
fs.writeFileSync(path.join(mods, "sodium-0.9.4+mc26.4.jar"), "old");
fs.writeFileSync(path.join(mods, "optifabric.jar"), "x");
const downloads = [];
const env = {
  fs, path, URL,
  loadProfiles: async () => [{ id: 7, version: "26.3", loader: "fabric", project: { modId: "mything" } }],
  instanceRoot: () => tmp,
  readJarModInfo: (f) => ({ "sodium-0.9.4+mc26.4.jar": { id: "sodium" }, "optifabric.jar": { id: "optifabric" } })[path.basename(f)] || null,
  modrinthProjectIdForFile: async (f) => (path.basename(f).startsWith("sodium") ? "AANobbMI" : null),
  findCompatibleModVersion: async (pid, v) => (pid === "AANobbMI" && v === "26.3" ? { url: "https://cdn.modrinth.com/data/AANobbMI/versions/x/sodium-0.9.3%2Bmc26.3.jar", versionNumber: "0.9.3" }
    : pid === "P9dxRTMm" ? { url: "https://cdn.modrinth.com/data/P9/versions/y/fabric-api-1.0.jar", versionNumber: "1.0" } : null),
  getFingerprint: () => 1, getDownloadUrl: async () => null, WORKER_URL: "https://w", LAUNCHER_UA: "t",
  AbortSignal,
  fetch: async (u) => (/project\/fabric-api$/.test(u) ? { ok: true, json: async () => ({ id: "P9dxRTMm", title: "Fabric API" }) } : { ok: false, json: async () => ({}) }),
  downloadFile: async (url, dest) => { downloads.push(path.basename(dest)); fs.writeFileSync(dest, "new"); },
};
const names = ["modFileFor", "buildForFile", "curseforgeBuild", "buildForModId", "putBuild", "fixModIssue", "autoFixModIssue"];
const F = new Function(...Object.keys(env), names.map(fnSrc).join("\n") + `\nreturn { ${names.join(", ")} };`)(...Object.values(env));

const sodium = { kind: "wrong-game", modId: "sodium", modName: "Sodium", modVersion: "0.9.4+mc26.4", depId: "minecraft", depName: "Minecraft", need: "any 26.4.x version", present: "26.3" };
let r = await F.autoFixModIssue(7, sodium);
check("Sodium for 26.4 in a 26.3 instance is swapped for its 26.3 build", [r.success, fs.readdirSync(mods).sort()], [true, ["optifabric.jar", "sodium-0.9.3+mc26.3.jar"]]);
r = await F.autoFixModIssue(7, { kind: "missing", modId: "iris", modName: "Iris", depId: "fabric-api", depName: "Fabric API", need: "any version" });
check("a missing dependency is installed from Modrinth", [r.success, fs.existsSync(path.join(mods, "fabric-api-1.0.jar"))], [true, true]);
r = await F.autoFixModIssue(7, { kind: "conflict", modId: "iris", modName: "Iris", depId: "optifabric", depName: "OptiFabric" });
check("a conflict is left for a person to choose", [r.success, !!r.choice], [false, true]);
r = await F.fixModIssue(7, { kind: "conflict", modId: "iris", depId: "optifabric", depName: "OptiFabric" }, "disable", "dep");
check("and switching one off renames it .disabled", [r.success, fs.existsSync(path.join(mods, "optifabric.jar.disabled"))], [true, true]);
r = await F.fixModIssue(7, { kind: "wrong-game", modId: "mything", modName: "My Thing" }, "replace", "mod");
check("the project's own mod is not touched, and it says why", [r.success, /project's own mod/.test(r.said)], [false, true]);
fs.rmSync(tmp, { recursive: true, force: true });

// Where a project's HEAD is, so a branch changed outside the launcher is seen.
{
  const headFileOf = new Function("fs", "path", fnSrc("headFileOf") + "\nreturn headFileOf;")(fs, path);
  const t = fs.mkdtempSync(path.join(os.tmpdir(), "rl-head-"));
  fs.mkdirSync(path.join(t, "repo", ".git"), { recursive: true });
  fs.mkdirSync(path.join(t, "repo", "fabric"), { recursive: true });
  fs.mkdirSync(path.join(t, "wt"), { recursive: true });
  fs.mkdirSync(path.join(t, "repo", ".git", "worktrees", "wt"), { recursive: true });
  fs.writeFileSync(path.join(t, "wt", ".git"), "gitdir: " + path.join(t, "repo", ".git", "worktrees", "wt") + "\n");
  check("a project in a repository's sub-folder finds the repository's HEAD", headFileOf(path.join(t, "repo", "fabric")), path.join(t, "repo", ".git", "HEAD"));
  check("and a worktree finds its own", headFileOf(path.join(t, "wt")), path.join(t, "repo", ".git", "worktrees", "wt", "HEAD"));
  check("the project's own re-read moves its mods when the version or loader changed", /const migrating = moved \? migrateModsNow\(profileId, p\.version/.test(main) && /await afterProjectChanged\(profileId\);[\s\S]{0,400}await r\.migrating/.test(main), true);
  fs.rmSync(t, { recursive: true, force: true });
}

// Not a crash. Fabric shows its own window and exiting it is exit code 1:
// the problems are offered from the log while that window is up, once, and
// the exit afterwards is not reported as a crash.
{
  const lines = [];
  const sent = [];
  const instanceLogs = new Map([[7, lines]]);
  const { default: modResolution } = await import("../backend/mod-resolution.js");
  const W = new Function("modResolution", "instanceLogs", "loadProfiles", "sendEverywhere",
    main.slice(main.indexOf("const _modIssuesSeen = new Map();"), main.indexOf("// \"Launch again\" from that window")) + "\nreturn watchModIssues;")(
    modResolution, instanceLogs, async () => [{ id: 7, name: "Dev" }], (ch, x) => sent.push([ch, x]));
  const say = (t) => { lines.push(t); W(7, t); };
  say("[main/WARN] (FabricLoader/Resolution) Mod resolution failed");
  say("More details:");
  say("\t - Mod 'Sodium' (sodium) 0.9.4+mc26.4 requires any 26.4.x version of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!");
  say("[main/WARN] (FabricLoader/Resolution) Mod resolution failed");
  await new Promise(r => setTimeout(r, 1500));
  check("while the loader's window is up, its problems are sent once", sent.map(([ch, x]) => [ch, x.profileId, x.name, x.modIssues.map(i => i.modId)]),
    [["instance-mod-issues", "7", "Dev", ["sodium"]]]);
  const crash = main.slice(main.indexOf("async function reportInstanceCrash("), main.indexOf("function onInstanceExited("));
  check("and the exit after it is not reported as a crash", [/if \(modResolution\.failed\(tail\.join\("\\n"\)\)\) return;/.test(crash), /modIssues/.test(crash)], [true, false]);
}

// The window.
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
await p.addInitScript(STUB);
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(() => {
  window.__inv = []; window.__sent = [];
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke; const send = ipc.send;
  ipc.invoke = async (c, a, v) => {
    if (c === "instance:relaunch") { window.__relaunch = a; return { success: true }; }
    if (c === "mods:fixIssue") { window.__inv.push(a); return { success: true, said: "Sodium: replaced with sodium-0.9.3+mc26.3.jar from Modrinth." }; }
    if (c === "get-profile-by-id") return { id: 7, version: "26.3" };
    if (c === "get-setting" && a === "autoFixMods") return false;
    return real(c, a, v);
  };
  ipc.send = (c, a) => { window.__sent.push([c, a]); return send && send.call(ipc, c, a); };
});
await p.goto(new URL("../frontend/instances.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(800);
await p.evaluate((issue) => window.ModResolve.open({ profileId: "7", name: "Dev 26.3", modIssues: [issue], tail: [] }, { onShowLog: () => { window.__log = 1; } }), sodium);
await p.waitForTimeout(300);
check("the window says what is wrong, in words", await p.evaluate(() => document.querySelector(".mrv-what").textContent),
  "Sodium 0.9.4+mc26.4 is made for Minecraft 26.4.x; this instance is 26.3.");
check("and offers the build for this version, or switching it off", await p.evaluate(() => [...document.querySelectorAll(".mrv-acts button")].map(b => b.textContent)),
  ["Use its build for 26.3", "Switch it off"]);
check("Launch again waits for a fix", await p.evaluate(() => document.getElementById("mrvAgain").disabled), true);
await p.screenshot({ path: "/tmp/claude-0/mrv.png" });
await p.click(".mrv-acts button");
await p.waitForTimeout(300);
check("the fix is asked of the launcher for that mod", await p.evaluate(() => window.__inv.map(a => [a.action, a.target, a.issue.modId])), [["replace", "mod", "sodium"]]);
check("and the row says what was done", await p.evaluate(() => [document.querySelector(".mrv-said").textContent, document.getElementById("mrvAgain").disabled]),
  ["Sodium: replaced with sodium-0.9.3+mc26.3.jar from Modrinth.", false]);
await p.click("#mrvAgain");
check("Launch again closes the loader's window and starts it again", await p.evaluate(() => window.__relaunch), { profileId: "7" });
check("no page errors", errs.filter(e => !/populateSelect|filter/.test(e)), []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
