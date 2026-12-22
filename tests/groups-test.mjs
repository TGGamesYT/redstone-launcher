// Groups: instances in the list, and an instance's mods in its Mods tab.
// Picked together into a group; a group folds, hides, ungroups; a group of
// mods switches on and off as one.
import { chromium } from "playwright";
import fs from "fs";
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const page = async (url) => {
  const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
  await p.addInitScript(STUB);
  const errs = []; p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript(() => {
    const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
    window.__h = {}; window.__set = {}; window.__toggled = [];
    window.__mods = [
      { filename: "sodium.jar", name: "Sodium", enabled: true },
      { filename: "lithium.jar", name: "Lithium", enabled: true },
      { filename: "iris.jar.disabled", name: "Iris", enabled: false, disabled: true },
      { filename: "jei.jar", name: "JEI", enabled: true },
    ];
    const keep = (ch, fn) => { (window.__h[ch] = window.__h[ch] || []).push(fn); };
    ipc.on = keep; ipc.once = keep;
    ipc.invoke = async (c, a, v) => {
      if (c === "get-setting" && a === "listGroups") return window.__set.listGroups || null;
      if (c === "set-setting" && a === "listGroups") { window.__set.listGroups = JSON.parse(JSON.stringify(v)); return true; }
      if (c === "get-instance-mods") return window.__mods;
      if (c === "set-mod-enabled") { window.__toggled.push([a.filename, a.enabled]); const m = window.__mods.find(x => x.filename === a.filename); if (m) { m.enabled = a.enabled; m.disabled = !a.enabled; } return { success: true }; }
      return real(c, a, v);
    };
    window.uiPrompt = async () => window.__name || "Perf";
  });
  await p.goto(url, { waitUntil: "load" });
  await p.waitForTimeout(500);
  // The page's own dialogs (uimodal.js) replace it at load; answered here instead.
  await p.evaluate(() => { window.uiPrompt = async () => window.__name || "Perf"; });
  await p.evaluate(() => (window.__h["profiles-list"] || []).forEach(f => f({}, [
    { id: "a", name: "Alpha", version: "1.21.4", loader: "fabric" },
    { id: "b", name: "Beta", version: "1.21.4", loader: "fabric" },
    { id: "c", name: "Gamma", version: "1.20.1", loader: "forge" },
  ])));
  await p.waitForTimeout(800);
  return { p, errs };
};
const FE = new URL("../frontend/instances.html", import.meta.url).href;

// ── instances ──
let { p, errs } = await page(FE);
const rows = () => p.$$eval("#profiles-list > li", ls => ls.filter(l => l.style.display !== "none").map(l => l.classList.contains("gp-head") ? "[" + l.querySelector(".nm").textContent + "]" : l.classList.contains("gp-hidden-note") ? "(" + l.textContent + ")" : l.querySelector(".profile-name")?.textContent));
check("the instance list, as it was", await rows(), ["Alpha", "Beta", "Gamma"]);
check("a Group button beside the search", await p.$eval("#search-sort .gp-select-btn", e => e.textContent.trim()), "checklistGroup");
await p.click("#search-sort .gp-select-btn");
await p.click("#profiles-list > li[data-key=a]");
await p.click("#profiles-list > li[data-key=c]");
check("picking does not open them; two are picked", [await p.evaluate(() => location.search), await p.$$eval("li.gp-picked", l => l.length)], ["", 2]);
await p.evaluate(() => { window.__name = "Survival"; });
await p.click(".gp-actions [data-a=new]");
await p.waitForTimeout(300);
check("a new group holds them, at the top", await rows(), ["[Survival]", "Alpha", "Gamma", "Beta"]);
check("and is kept", await p.evaluate(() => window.__set.listGroups.instances.map(g => [g.name, g.members])), [["Survival", ["a", "c"]]]);
await p.click("#profiles-list > li.gp-head");
await p.waitForTimeout(200);
check("clicking its header folds it", await rows(), ["[Survival]", "Beta"]);
await p.click("#profiles-list > li.gp-head");
await p.click("#profiles-list > li.gp-head [data-a=hide]");
await p.waitForTimeout(200);
check("hidden, it and its instances go, with a way back", await rows(), ["Beta", "(1 hidden group · Show)"]);
await p.click("#profiles-list > li.gp-hidden-note");
await p.waitForTimeout(200);
check("shown again on asking", (await rows())[0], "[Survival]");
await p.click("#profiles-list > li.gp-head [data-a=ungroup]");
await p.waitForTimeout(200);
check("ungrouped, the instances stay", (await rows()).filter(r => !/^[\[(]/.test(r)).sort(), ["Alpha", "Beta", "Gamma"]);
check("no page errors (instances)", errs, []);
await p.close();

// ── an instance's mods ──
({ p, errs } = await page(FE + "?i=a&tab=mods"));
await p.waitForTimeout(1200);
const mods = () => p.$$eval(".profile-list > li", ls => ls.filter(l => l.style.display !== "none").map(l => l.classList.contains("gp-head") ? "[" + l.querySelector(".nm").textContent + " " + l.querySelector(".n").textContent + "]" : l.dataset.name));
check("the Mods tab lists them", (await mods()).slice().sort(), ["Iris", "JEI", "Lithium", "Sodium"]);
check("with Select in its search bar", await p.$$eval(".lf-bar .gp-select-btn", b => b.length), 1);
await p.click(".lf-bar .gp-select-btn");
for (const k of ["sodium.jar", "lithium.jar", "iris.jar"]) await p.click(`.profile-list > li[data-key="${k}"]`);
await p.evaluate(() => { window.__name = "Performance"; });
await p.click(".gp-actions [data-a=new]");
await p.waitForTimeout(400);
check("a group of mods, saying how many are on", (await mods())[0], "[Performance 3 · 2 on]");
check("kept by the file without .disabled", await p.evaluate(() => window.__set.listGroups["content:a:mods"][0].members), ["sodium.jar", "lithium.jar", "iris.jar"]);
await p.click(".profile-list > li.gp-head [data-a=sw]");
await p.waitForTimeout(1200);
check("its switch turns the off one on (not all on yet)", await p.evaluate(() => window.__toggled), [["iris.jar.disabled", true]]);
check("and the header says so after the list is drawn again", (await mods())[0], "[Performance 3 · 3 on]");
await p.click(".profile-list > li.gp-head [data-a=sw]");
await p.waitForTimeout(1200);
check("all on: the switch turns the whole group off, by each file's own name", await p.evaluate(() => window.__toggled.slice(1).map(t => t.join(":")).sort()), ["iris.jar.disabled:false", "lithium.jar:false", "sodium.jar:false"]);
await p.screenshot({ path: "/tmp/claude-0/groups.png" });
check("no page errors (mods)", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
