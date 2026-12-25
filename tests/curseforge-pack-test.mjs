// Installing a CurseForge modpack.
//
// - The name chosen on the creator's last page is the instance's name. The
//   CurseForge importer never read it -- only the .mrpack one did -- so the
//   instance always came out under the pack's own name.
// - The pack's files are written on the main process, which every window's
//   events go through. All the Mods 10 has thousands of them in its
//   overrides, written in one go with nothing in between, and the whole app
//   froze until it was done.
//
// The importer is run out of main.js as it is, with what it calls stubbed.
import fs from "fs";
import os from "os";
import path from "path";
import AdmZip from "adm-zip";
import unzipper from "unzipper";
import crypto from "crypto";
import { fileURLToPath } from "url";
const ROOT = path.join(path.dirname(fileURLToPath(import.meta.url)), "..");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const src = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const fn = (head) => {
  const i = src.indexOf(head);
  if (i < 0) return "";
  return src.slice(i, src.indexOf("\n}\n", i) + 2);
};

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "rl-cfpack-"));
// A CurseForge pack: its manifest and a big overrides folder.
const zip = new AdmZip();
zip.addFile("manifest.json", Buffer.from(JSON.stringify({
  name: "All the Mods 10", minecraft: { version: "1.21.1", modLoaders: [{ id: "neoforge-21.1.1", primary: true }] }, files: [],
})));
zip.addFile("icon.png", Buffer.from("CFICON"));
const N = 9000;
for (let i = 0; i < N; i++) zip.addFile(`overrides/config/mod${i}/settings.toml`, Buffer.from(`value = ${i}\n`.repeat(40)));
const packPath = path.join(tmp, "atm10.zip");
zip.writeZip(packPath);

let profiles = [];
const line = (head) => { const i = src.indexOf(head); return src.slice(i, src.indexOf(";\n", i) + 2); };
const code = [fn("function yieldEvery("), line("const PACK_NAMED = "), fn("async function openPackZip("), fn("async function packImporter("),
  fn("async function packIcon("), fn("async function curseforgeImport("), fn("async function mrpack("), fn("function mrpackRelPath(")].join("\n")
  + "\nreturn { curseforgeImport, mrpack, packImporter };";
const api = new Function("unzipper", "fs", "path", "crypto", "dataDir", "getUniqueFolderName", "loaderFromCurseId",
  "loadProfiles", "saveProfiles", "safeInstancePath", "getModInfo", "getDownloadUrl", "queueManualCurse", "downloadFile", "devtoolsLog",
  "loaderFromMrpackDeps", "sha1OfBuffer", "writeModpackMeta", "computeSHA1", "modrinthPackIconByName", code)(
  unzipper, fs, path, crypto, tmp,
  (n) => String(n).replace(/[^\w ]/g, "").trim() || "pack",
  () => ({ loader: "neoforge", loaderVersion: "21.1.1" }),
  async () => profiles.map(p => ({ ...p })),
  (list) => { profiles = list.map(p => ({ ...p })); },
  (root, rel) => { const full = path.resolve(root, rel); return full.startsWith(path.resolve(root)) ? full : null; },
  async () => ({}), async () => null, async () => { }, async () => { }, () => { },
  () => ({ loader: "fabric", loaderVersion: "0.16.0" }),
  (b) => crypto.createHash("sha1").update(b).digest("hex"), () => { }, async () => null, async () => null);
const { curseforgeImport, mrpack, packImporter } = api;

// How long the process went without a turn for anything else, while it worked.
let last = performance.now(), worst = 0;
const tick = setInterval(() => { const now = performance.now(); worst = Math.max(worst, now - last); last = now; }, 5);
const res = await curseforgeImport(packPath, () => { }, { name: "My ATM", icon: "data:image/png;base64,MINE" });
// The stretch since the last tick counts too: held up the whole time, the
// timer never fires at all.
worst = Math.max(worst, performance.now() - last);
clearInterval(tick);

const p = profiles[0] || {};
check("it installs", [res.success, profiles.length], [true, 1]);
check("the instance has the name chosen for it, not the pack's", p.name, "My ATM");
check("and its folder is named for it too", p.id, "My ATM");
check("the pack's own name is still kept, as the pack it came from", p.modpackName, "All the Mods 10");
check("the icon chosen for it is its icon; the pack's is kept for the picker", [p.icon, p.modpackIcon], ["data:image/png;base64,MINE", "data:image/png;base64," + Buffer.from("CFICON").toString("base64")]);
check("the app is never held up for long while its files are written (no gap over 250 ms)", worst < 250, true);
console.log(`       (longest gap: ${Math.round(worst)} ms)`);
check(`all ${N} files of its overrides are written`, fs.existsSync(path.join(tmp, "client", "My ATM", "config")) ? fs.readdirSync(path.join(tmp, "client", "My ATM", "config")).length : 0, N);

check("it is told from a .mrpack by what is in it", (await packImporter(packPath)) === curseforgeImport, true);

// Without a chosen name, the pack's.
profiles = [];
await curseforgeImport(packPath, () => { }, {});
check("left unnamed, it is the pack's name", profiles[0] && profiles[0].name, "All the Mods 10");

// A .mrpack, through the same reading: its name chosen, its overrides written.
const mr = new AdmZip();
mr.addFile("modrinth.index.json", Buffer.from(JSON.stringify({ name: "Fabulously Optimized", dependencies: { minecraft: "1.21.4", "fabric-loader": "0.16.0" }, files: [] })));
for (let i = 0; i < 300; i++) mr.addFile(`overrides/config/c${i}.json`, Buffer.from("{}"));
mr.addFile("icon.png", Buffer.from("PNGDATA"));
const mrPath = path.join(tmp, "fo.mrpack");
mr.writeZip(mrPath);
profiles = [];
check("a .mrpack is told apart too", (await packImporter(mrPath)) === mrpack, true);
const mres = await mrpack(mrPath, () => { }, { name: "My FO" });
check("a .mrpack installs under its chosen name, its overrides written, its icon read from inside it",
  [mres.success, profiles[0] && profiles[0].name, fs.readdirSync(path.join(tmp, "client", "My FO", "config")).length, profiles[0] && profiles[0].icon],
  [true, "My FO", 300, "data:image/png;base64," + Buffer.from("PNGDATA").toString("base64")]);

// ── how the install reports itself ──
// runModpackInstall as it is, with the download and the importer faked: what
// the title bar's pill is told (reportActivity), from the first second.
{
  const acts = [];
  const install = new Function("app", "path", "downloadFile", "packImporter", "mpSend", "broadcastProgress", "reportActivity",
    "broadcastProfilesNow", "installExtras", "devtoolsLog", "modpackInstalls", "setTimeout", "fs", "profilesPath", "saveProfiles",
    [line("const MP_PHASE_LABELS = "), src.slice(src.indexOf("const MP_PHASE_LABELS = "), src.indexOf("};", src.indexOf("const MP_PHASE_LABELS = ")) + 3),
      fn("async function runModpackInstall(")].slice(1).join("\n") + "\nreturn runModpackInstall;")(
    { getPath: () => tmp }, path,
    async (url, dest, onBytes) => { for (const got of [0, 25, 50, 100]) { onBytes && onBytes(got * 1000, 100000); await new Promise(r => setTimeout(r, 250)); } },
    async () => async (file, onProgress, hooks) => {
      const profile = { id: "My ATM", name: "My ATM", version: "1.21.1" };
      hooks.onCreated(profile);
      hooks.onExtract(10, 20);
      onProgress(3, 450, "mod 3/450");
      return { success: true, profile };
    },
    () => { }, () => { }, (a) => acts.push({ ...a }), async () => { }, async () => [], () => { }, new Map(), () => { }, fs, "", () => { });
  await install({ ticket: "t1", url: "x", name: "All the Mods 10", rename: "My ATM" });
  const download = acts.filter(a => a.label === "Downloading the modpack" && a.bytes && a.total > 0);
  check("the pill is told about the install from its first moment, before the instance exists",
    [acts[0] && acts[0].key, acts[0] && acts[0].id, acts[0] && acts[0].link], ["mp:t1", "", "instances.html?installing=t1"]);
  check("with how much of the pack has come down, in bytes", download.length > 0 && download.at(-1).current <= download.at(-1).total, true);
  check("then the instance, by name, with its mods counted", acts.some(a => a.id === "My ATM" && a.label === "Downloading mods" && a.total === 450 && !a.link), true);
  check("and it is cleared when the install ends", acts.at(-1).done, true);
}

fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
