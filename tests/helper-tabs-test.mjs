// The Shaders and Schematics tabs of an instance (backend/helper-mods.js).
//
// A Shaders tab was on every instance, though only an instance with Iris,
// Oculus or OptiFine can load a shader pack. It is shown now when one of
// those is installed or there is a shaderpacks folder; with the folder and no
// mod, the tab warns and offers the mod for the instance's loader. The
// Schematics tab is the same for Litematica / Forgematica / Schematica and
// the schematics folder.
import { chromium } from "playwright";
import fs from "fs";
import os from "os";
import path from "path";
import * as hm from "../backend/helper-mods.js";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

// ── what an instance folder has ──
const root = fs.mkdtempSync(path.join(os.tmpdir(), "helper-mods-"));
const mods = path.join(root, "mods");
fs.mkdirSync(mods);
check("nothing installed, no folders: neither tab", hm.features(root), { shaderMod: null, schematicMod: null, shaderpacks: false, schematics: false });
fs.mkdirSync(path.join(root, "shaderpacks"));
fs.writeFileSync(path.join(mods, "iris-fabric-1.8.0+mc1.21.4.jar"), "");
fs.writeFileSync(path.join(mods, "litematica-fabric-1.21.4-0.21.0.jar.disabled"), "");
fs.writeFileSync(path.join(mods, "irisshaders-addon.jar"), "");   // not Iris
const f = hm.features(root);
check("Iris found by its jar; a disabled Litematica is not installed; the folders as they are",
  [f.shaderMod && f.shaderMod.id, f.schematicMod, f.shaderpacks, f.schematics], ["iris", null, true, false]);
check("OptiFine and Oculus are shader mods too",
  ["OptiFine_1.20.1_HD_U_I6.jar", "preview_OptiFine_1.21.4_HD_U_J3_pre1.jar", "oculus-mc1.20.1-1.8.0.jar"].map(n => !!hm.SHADER_MODS.find(m => m.re.test(n))), [true, true, true]);

// ── which mod is offered ──
check("shader mods by loader", ["fabric", "quilt", "neoforge", "forge", "vanilla"].map(l => hm.candidates("shader", l)),
  [["iris"], ["iris"], ["iris", "oculus"], ["oculus"], []]);
check("schematic mods by loader", ["fabric", "neoforge", "forge", "vanilla"].map(l => hm.candidates("schematic", l)),
  [["litematica"], ["forgematica"], ["litematica", "forgematica", "schematica"], []]);
check("a Quilt instance takes Fabric builds", hm.loadersFor("quilt"), ["quilt", "fabric"]);

// ── the schematics listed, and nothing outside the folder reachable ──
fs.mkdirSync(path.join(root, "schematics", "houses"), { recursive: true });
fs.writeFileSync(path.join(root, "schematics", "tower.litematic"), "x");
fs.writeFileSync(path.join(root, "schematics", "houses", "hut.schem"), "xy");
fs.writeFileSync(path.join(root, "schematics", "notes.txt"), "");
check("schematics, in their folders, and nothing else",
  hm.listSchematics(root).map(x => [x.rel, x.format, x.folder]), [["houses/hut.schem", "schem", "houses"], ["tower.litematic", "litematic", ""]]);
check("a path out of the folder is refused", [hm.schematicPath(root, "../mods/x.jar"), hm.schematicPath(root, ""), !!hm.schematicPath(root, "houses/hut.schem")], [null, null, true]);
fs.rmSync(root, { recursive: true, force: true });

// ── the instance page ──
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errs = [];
const open = async (features, loader = "fabric") => {
  const P = { id: "test", name: "Test", version: "1.21.4", loader, icon: null, created: 1, lastUsed: 1 };
  const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
  p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript(STUB);
  await p.addInitScript(({ P, features }) => {
    const handlers = {};
    const ipc = require("electron").ipcRenderer;
    const realInvoke = ipc.invoke;
    window.__calls = [];
    ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
    ipc.once = ipc.on;
    ipc.send = (ch) => { if (ch === "get-profiles" || ch === "get-profiles-latest") setTimeout(() => (handlers["profiles-list"] || []).forEach(f => f({}, [P])), 10); };
    ipc.invoke = async (ch, a) => {
      window.__calls.push(ch);
      if (ch === "get-profile-by-id") return P;
      if (ch === "get-profiles-list") return [P];
      if (ch === "instance:features") return features;
      if (ch === "instance:installHelperMod") { features.shaderMod = { id: "iris", name: "Iris" }; return { success: true, installed: ["iris", "Sodium"] }; }
      if (ch === "get-instance-mods") return a.tab === "shaderpacks" ? [{ filename: "BSL.zip", name: "BSL", enabled: true }] : [];
      if (ch === "schematics:list") return { success: true, items: [{ name: "tower.litematic", rel: "tower.litematic", folder: "", size: 2048, format: "litematic" }] };
      return realInvoke(ch, a);
    };
  }, { P, features });
  await p.goto(new URL("../frontend/instances.html?i=test", import.meta.url).href, { waitUntil: "load" });
  await p.waitForTimeout(1800);
  return p;
};
const tabsOf = (p) => p.$$eval(".instance-tab-btn", bs => bs.map(x => x.textContent));
const none = { shaderMod: null, schematicMod: null, shaderpacks: false, schematics: false };

let p = await open({ ...none });
check("no shader mod, no folders: no Shaders tab, no Schematics tab",
  (await tabsOf(p)).filter(t => /Shader|Schematic/.test(t)), []);
await p.close();

p = await open({ ...none, shaderpacks: true });
check("a shaderpacks folder alone shows the Shaders tab", (await tabsOf(p)).filter(t => /Shader|Schematic/.test(t)), ["Shaderpacks"]);
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Shaderpacks").click());
await p.waitForTimeout(800);
check("and warns that no shader mod is installed, offering Iris for a Fabric instance",
  await p.$eval(".tab-warning", w => [/No shader mod/.test(w.textContent), [...w.querySelectorAll("button")].map(x => x.textContent.trim())]),
  [true, ["download Install Iris"]]);
await p.click(".tab-warning button");
await p.waitForTimeout(800);
check("installing it asks the launcher, and the warning goes once it is in",
  [await p.evaluate(() => window.__calls.includes("instance:installHelperMod")), await p.$$eval(".tab-warning", w => w.length)], [true, 0]);
await p.close();

p = await open({ ...none, shaderMod: { id: "iris", name: "Iris" } });
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Shaderpacks").click());
await p.waitForTimeout(800);
check("with Iris installed the tab is there and does not warn", await p.$$eval(".tab-warning", w => w.length), 0);
await p.close();

p = await open({ ...none, schematics: true }, "vanilla");
check("a schematics folder shows the Schematics tab", (await tabsOf(p)).filter(t => /Schematic/.test(t)), ["Schematics"]);
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Schematics").click());
await p.waitForTimeout(800);
check("it lists the schematics, with their format and size",
  await p.$$eval(".schematic-item", li => li.map(x => [x.querySelector(".profile-name").textContent, x.querySelector(".profile-details").textContent])),
  [["tower", "Litematica · 2.0 KB"]]);
check("and on a vanilla instance says a mod loader is needed first, with no install button",
  await p.$eval(".tab-warning", w => [/vanilla/.test(w.textContent), w.querySelectorAll("button").length]), [true, 0]);
check("its buttons: install, add files, open folder, refresh",
  await p.$$eval(".tab-action-bar button", bs => bs.map(x => x.textContent.replace(/^(upload_file|refresh) /, "").trim())),
  ["Install Schematics", "Add schematic files", "Open Schematics Folder", "Refresh"]);
await p.close();

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
