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
const page = async (url, project) => {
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
  await p.evaluate((project) => (window.__h["profiles-list"] || []).forEach(f => f({}, [
    { id: "a", name: "Alpha", version: "1.21.4", loader: "fabric", ...(project ? { project } : {}) },
    { id: "b", name: "Beta", version: "1.21.4", loader: "fabric" },
    { id: "c", name: "Gamma", version: "1.20.1", loader: "forge" },
  ])), project || null);
  await p.waitForTimeout(800);
  return { p, errs };
};
const FE = new URL("../frontend/instances.html", import.meta.url).href;

// ── instances ──
let { p, errs } = await page(FE);
// Top to bottom: a group's box as "[name]" then the cards inside it (unless folded).
const rows = () => p.$$eval("#profiles-list > li", ls => ls.flatMap(l => {
  if (l.classList.contains("gp-box")) return ["[" + l.querySelector(".gp-head .nm").textContent + "]", ...(l.classList.contains("folded") ? [] : [...l.querySelectorAll("ul.gp-inner > li")].filter(c => c.style.display !== "none").map(c => c.querySelector(".profile-name")?.textContent))];
  if (l.style.display === "none") return [];
  if (l.classList.contains("gp-hidden-note")) return ["(" + l.textContent + ")"];
  return [l.querySelector(".profile-name")?.textContent];
}));
check("the instance list, as it was", await rows(), ["Alpha", "Beta", "Gamma"]);
check("a Group button beside the search", await p.$eval("#search-sort .gp-select-btn", e => e.textContent.trim()), "checklistGroup");
await p.click("#search-sort .gp-select-btn");
await p.click("#profiles-list li[data-key=a]");
await p.click("#profiles-list li[data-key=c]");
const look = await p.evaluate(() => { const st = (k) => { const c = document.querySelector(`#profiles-list li[data-key=${k}]`); return [getComputedStyle(c, "::after").content, String(Math.round(Number(getComputedStyle(c).opacity) * 10) / 10)]; }; return [st("a"), st("b")]; });
check("a picked card shows a tick in its corner; an unpicked one an empty circle, dimmed", look, [['"check"', "1"], ['""', "0.7"]]);
check("picking does not open them; two are picked", [await p.evaluate(() => location.search), await p.$$eval("li.gp-picked", l => l.length)], ["", 2]);
// Done makes the group, named for you, the name ready to type over.
await p.click(".gp-actions [data-a=done]");
await p.waitForTimeout(400);
check("Done makes the group at once, named Group 1, its name ready to type over", await p.evaluate(() => { const nm = document.querySelector("#profiles-list .gp-head .nm"); return [nm.textContent, nm.isContentEditable, document.activeElement === nm]; }), ["Group 1", true, true]);
await p.keyboard.type("Survival");
await p.keyboard.press("Enter");
await p.waitForTimeout(200);
check("a new group holds them, at the top", await rows(), ["[Survival]", "Alpha", "Gamma", "Beta"]);
// Clicking the name renames it, and does not fold it: a click there used to
// fold the group, so a double-click's first click dropped it before the
// rename could start.
await p.click("#profiles-list .gp-head .nm");
await p.waitForTimeout(400);
check("clicking a group's name starts renaming it, and leaves it open", [await p.evaluate(() => document.querySelector("#profiles-list .gp-head .nm").isContentEditable), await rows()], [true, ["[Survival]", "Alpha", "Gamma", "Beta"]]);
await p.keyboard.press("Escape");
await p.waitForTimeout(100);
await p.evaluate(() => document.getElementById("profiles-list").classList.add("grid-mode"));
await p.waitForTimeout(100);
const frame = await p.evaluate(() => { const box = document.querySelector("#profiles-list > li.gp-box"); const list = document.getElementById("profiles-list"); const r = box.getBoundingClientRect(), lr = list.getBoundingClientRect(); return { full: r.width > lr.width * 0.9, tiles: getComputedStyle(box.querySelector("ul.gp-inner")).display, inside: [...box.querySelectorAll("ul.gp-inner > li")].map(c => c.dataset.key) }; });
check("in grid view the group is a frame across the list, its tiles in a grid inside it", frame, { full: true, tiles: "grid", inside: ["a", "c"] });
await p.screenshot({ path: "/tmp/claude-0/grp-grid.png" });
// The box's height over the fold, each frame: it is done changing when the
// animation is (220 ms), with no strip left to vanish after it.
const foldGrid = await p.evaluate(async () => {
  const box = () => document.querySelector("#profiles-list > li.gp-box");
  const hs = [];
  const t0 = performance.now();
  document.querySelector("#profiles-list .gp-head .chev").click();
  while (performance.now() - t0 < 900) { hs.push([performance.now() - t0, box().getBoundingClientRect().height]); await new Promise(r => requestAnimationFrame(r)); }
  // The last change of size: an ease comes to rest in small steps; a strip
  // left over and vanishing at the end is one big step.
  let lastStep = 0; for (let i = 1; i < hs.length; i++) { const d = hs[i - 1][1] - hs[i][1]; if (Math.abs(d) > 0.5) lastStep = d; }
  return { lastStep: Math.round(lastStep) };
});
check("folding in grid view, it comes to rest smoothly: no strip left to drop out at the end", foldGrid.lastStep <= 6, true);
check("folded in grid view, its tiles go and the frame shrinks to its header", await p.evaluate(() => {
  const box = document.querySelector("#profiles-list > li.gp-box");
  return [getComputedStyle(box.querySelector("ul.gp-inner")).display, box.getBoundingClientRect().height < box.querySelector(".gp-head").getBoundingClientRect().height + 8];
}), ["none", true]);
// Opening: the first frames grow from the folded size, not from a strip
// that appeared at once.
const openGrid = await p.evaluate(async () => {
  const box = () => document.querySelector("#profiles-list > li.gp-box");
  const h0 = box().getBoundingClientRect().height;
  document.querySelector("#profiles-list .gp-head .chev").click();
  await new Promise(r => requestAnimationFrame(r));
  const h1 = box().getBoundingClientRect().height;
  await new Promise(r => setTimeout(r, 500));
  return { jump: Math.round(h1 - h0), end: Math.round(box().getBoundingClientRect().height - h0) };
});
check("opening in grid view, no empty strip appears on the click: it grows from the header", [openGrid.jump <= 4, openGrid.end > 50], [true, true]);
await p.evaluate(() => document.getElementById("profiles-list").classList.remove("grid-mode"));
check("and is kept", await p.evaluate(() => window.__set.listGroups.instances.map(g => [g.name, g.members])), [["Survival", ["a", "c"]]]);
// Folding: the card under the group rises as it shuts, and only rises. It
// used to drop back down once the animation ended and rise again -- a hop.
const tops = await p.evaluate(async () => {
  const beta = () => document.querySelector("#profiles-list li[data-key=b]").getBoundingClientRect().top;
  const out = [];
  document.querySelector("#profiles-list .gp-head .chev").click();
  const t0 = performance.now();
  while (performance.now() - t0 < 900) { out.push(beta()); await new Promise(r => requestAnimationFrame(r)); }
  return out;
});
let rose = 0; for (let i = 1; i < tops.length; i++) rose = Math.max(rose, tops[i] - tops[i - 1]);
check("folding, the card under it only moves up: no hop at the end", [tops.at(-1) < tops[0] - 20, rose <= 1], [true, true]);
check("clicking its header folds it", await rows(), ["[Survival]", "Beta"]);
// Clicked over and over: each click turns it round from where it has got
// to. It used to start a fold or an unfold of its own every time, several
// fighting over the group, the cards everywhere.
const spam = await p.evaluate(async () => {
  const beta = () => document.querySelector("#profiles-list li[data-key=b]").getBoundingClientRect().top;
  const chev = () => document.querySelector("#profiles-list .gp-head .chev");
  const foldedTop = beta();
  // Where Beta sits with the group open: open it, measure, fold it back.
  chev().click(); await new Promise(r => setTimeout(r, 700));
  const openTop = beta();
  chev().click(); await new Promise(r => setTimeout(r, 700));
  const tops = [];
  let on = true;
  (async () => { while (on) { tops.push(beta()); await new Promise(r => requestAnimationFrame(r)); } })();
  for (let i = 0; i < 6; i++) { chev().click(); await new Promise(r => setTimeout(r, 45)); }
  await new Promise(r => setTimeout(r, 1200));
  on = false;
  const box = document.querySelector("#profiles-list > li.gp-box");
  // How it moved: how often it changed direction, and its biggest single
  // step. Turned round by each click it changes direction at most once a
  // click, and only ever by an animation's steps. Fighting animations made it
  // zig-zag more than that, snapping back towards open each time one began.
  const steps = tops.slice(1).map((t, i) => t - tops[i]).filter(d => Math.abs(d) > 0.5);
  let turns = 0; for (let i = 1; i < steps.length; i++) if (Math.sign(steps[i]) !== Math.sign(steps[i - 1])) turns++;
  const range = openTop - foldedTop;
  return {
    turns, biggest: Math.round(Math.max(...steps.map(Math.abs)) / range * 100),
    inRange: tops.every(t => t >= foldedTop - 2 && t <= openTop + 2),
    folded: box.classList.contains("folded"),
    settled: Math.abs(beta() - foldedTop) <= 1,
    running: document.getAnimations().filter(a => a.playState === "running").length,
  };
});
check("clicked six times quickly, the card under it stays between open and shut the whole time", spam.inRange, true);
check("turning round once per click at most, never snapping (no step over 40% of the way)", [spam.turns <= 6, spam.biggest <= 40], [true, true]);
check("and it comes to rest as six clicks leave it: folded, settled, nothing still moving", [spam.folded, spam.settled, spam.running], [true, true, 0]);
await p.click("#profiles-list .gp-head .chev");
await p.click("#profiles-list .gp-head [data-a=hide]");
await p.waitForTimeout(200);
check("hidden, it and its instances go, and a bar at the top names it", await rows(), ["(Hidden groups:visibilitySurvival (2))", "Beta"]);
await p.click("#profiles-list > li.gp-hidden-note button");
await p.waitForTimeout(200);
check("its chip brings it back", (await rows())[0], "[Survival]");
await p.click("#profiles-list .gp-head [data-a=ungroup]");
await p.waitForTimeout(200);
check("ungrouped, the instances stay", (await rows()).filter(r => !/^[\[(]/.test(r)).sort(), ["Alpha", "Beta", "Gamma"]);
check("no page errors (instances)", errs, []);
await p.close();

// ── an instance's mods ──
({ p, errs } = await page(FE + "?i=a&tab=mods", { root: "/home/me/mymod", modId: "mymod" }));
await p.waitForTimeout(1200);
const mods = () => p.$$eval(".profile-list > li", ls => ls.flatMap(l => {
  if (l.classList.contains("gp-box")) return ["[" + l.querySelector(".gp-head .nm").textContent + " " + l.querySelector(".gp-head .n").textContent + "]", ...[...l.querySelectorAll("ul.gp-inner > li")].map(c => c.dataset.name)];
  return l.style.display === "none" ? [] : [l.dataset.name];
}));
check("the Mods tab lists them, and the instance's own project", (await mods()).length, 5);
check("the project's own card can be grouped too: it has a key like the rest", await p.evaluate(() => document.querySelector(".profile-list > li:first-child").dataset.key), "project:mymod");
check("with Select in its search bar", await p.$$eval(".lf-bar .gp-select-btn", b => b.length), 1);
await p.click(".lf-bar .gp-select-btn");
for (const k of ["sodium.jar", "lithium.jar", "iris.jar"]) await p.click(`.profile-list li[data-key="${k}"]`);
await p.click('.profile-list li[data-key="project:mymod"]');
await p.click(".gp-actions [data-a=done]");
await p.waitForTimeout(400);
await p.keyboard.type("Performance");
await p.keyboard.press("Enter");
await p.waitForTimeout(400);
check("a group of mods with the project in it, saying how many are on (the project always is)", (await mods())[0], "[Performance 4 · 3 on]");
check("kept by the file without .disabled, and the project by its own key", await p.evaluate(() => window.__set.listGroups["content:a:mods"][0].members), ["sodium.jar", "lithium.jar", "iris.jar", "project:mymod"]);
await p.click(".profile-list .gp-head [data-a=sw]");
await p.waitForTimeout(1200);
check("its switch turns the off one on (not all on yet)", await p.evaluate(() => window.__toggled), [["iris.jar.disabled", true]]);
check("and the header says so after the list is drawn again", (await mods())[0], "[Performance 4 · 4 on]");
await p.click(".profile-list .gp-head [data-a=sw]");
await p.waitForTimeout(1200);
check("all on: the switch turns the whole group off, by each file's own name", await p.evaluate(() => window.__toggled.slice(1).map(t => t.join(":")).sort()), ["iris.jar.disabled:false", "lithium.jar:false", "sodium.jar:false"]);
await p.screenshot({ path: "/tmp/claude-0/groups.png" });
check("no page errors (mods)", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
