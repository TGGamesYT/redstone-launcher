// CurseForge files whose authors switched off downloads by other apps: queued,
// watched for in Downloads, put in place once finished and checked.
import fs from "fs";
import os from "os";
import path from "path";
import { getFingerprint } from "../backend/cf-fingerprint.js";
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const main = fs.readFileSync(new URL("../backend/main.js", import.meta.url), "utf8");
const section = main.slice(main.indexOf("const manualCurse = new Map();"), main.indexOf('ipcMain.handle("curse-manual:list"'));
const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rl-cm-"));
const downloads = path.join(tmp, "Downloads"); fs.mkdirSync(downloads);
const inst = path.join(tmp, "inst"); fs.mkdirSync(inst);
const real = Buffer.from("the real jar bytes, as CurseForge has them\n".repeat(50));
fs.writeFileSync(path.join(tmp, "probe.jar"), real);
const fp = getFingerprint(path.join(tmp, "probe.jar"));
const sent = [];
const env = {
  fs, path, AbortSignal,
  app: { getPath: () => downloads },
  WORKER_URL: "https://w",
  fetch: async () => ({ ok: true, json: async () => ({ data: [{ id: 99, fileName: "coolmod-1.0.jar", fileLength: real.length, fileFingerprint: fp }] }) }),
  getModInfo: async () => ({ name: "Cool Mod", links: { websiteUrl: "https://www.curseforge.com/minecraft/mc-mods/coolmod" } }),
  getFingerprint, escapeRe: (t) => String(t).replace(/[.*+?^${}()|[\]\\]/g, "\\$&"),
  sendEverywhere: (ch, x) => sent.push([ch, JSON.parse(JSON.stringify(x))]),
  instanceRoot: () => inst, dataDir: tmp, getTypeFolder: (t) => (t === "mod" ? "mods" : t + "s"),
  replaceSameModId: () => [], loadPackCfg: () => ({ order: [] }), savePackCfg: () => { }, importWorldInto: () => ({ success: true }),
};
const F = new Function(...Object.keys(env), section + "\nreturn { queueManualCurse, manualCurseList, isTheCurseFile };")(...Object.values(env));
const tick = (n) => new Promise(r => setTimeout(r, 1500 * n + 200));

const key = await F.queueManualCurse({ projectID: 1, fileID: 99, dest: { server: false, id: 5, projectType: "mod" }, where: "My pack" });
const l0 = F.manualCurseList()[0];
check("queued with what CurseForge says about it, and its own download page", [l0.title, l0.fileName, l0.page, l0.state],
  ["Cool Mod", "coolmod-1.0.jar", "https://www.curseforge.com/minecraft/mc-mods/coolmod/download/99", "waiting"]);
check("every window is told", sent.some(([ch]) => ch === "curse-manual"), true);

// The browser is still writing it.
fs.writeFileSync(path.join(downloads, "coolmod-1.0.jar.crdownload"), real.slice(0, 100));
fs.writeFileSync(path.join(downloads, "coolmod-1.0.jar"), real.slice(0, 100));
await tick(2);
check("not taken while the browser is still downloading it", fs.existsSync(path.join(inst, "mods", "coolmod-1.0.jar")), false);
// A different file with the same name: not it.
fs.rmSync(path.join(downloads, "coolmod-1.0.jar.crdownload"));
fs.writeFileSync(path.join(downloads, "coolmod-1.0.jar"), Buffer.alloc(real.length, 7));
await tick(2);
check("a file of that name that is not CurseForge's is not taken", fs.existsSync(path.join(inst, "mods", "coolmod-1.0.jar")), false);
// The real one, as a second copy "(1)".
fs.writeFileSync(path.join(downloads, "coolmod-1.0 (1).jar"), real);
await tick(2);
check("the real one, finished, is put in place under its own name", fs.existsSync(path.join(inst, "mods", "coolmod-1.0.jar")) && fs.readFileSync(path.join(inst, "mods", "coolmod-1.0.jar")).equals(real), true);
check("and marked done", F.manualCurseList()[0].state, "done");
check("and the instance's lists are told", sent.some(([ch, x]) => ch === "mods-changed" && x.id === 5), true);
fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
