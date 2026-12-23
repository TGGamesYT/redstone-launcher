// The instance list's sort control, its animation, and dragging instances
// into your own order; and the Snapshots switch staying in view.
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
    window.__h = {}; window.__set = {}; window.__toggled = []; window.__sorts = [];
    window.__P = [{ id: "a", name: "Alpha", version: "1.21.4", loader: "fabric" }, { id: "b", name: "Beta", version: "1.21.4", loader: "fabric" }, { id: "c", name: "Gamma", version: "1.20.1", loader: "forge" }];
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
      if (c === "get-sort-mode") return "created-desc";
      if (c === "sort-instances") {
        window.__sorts.push(JSON.parse(JSON.stringify(a)));
        const P = window.__P.slice();
        if (a.mode === "custom" && a.order) P.sort((x, y) => a.order.indexOf(x.id) - a.order.indexOf(y.id));
        else if (a.mode === "name-asc") P.sort((x, y) => x.name.localeCompare(y.name));
        else if (a.mode === "name-desc") P.sort((x, y) => y.name.localeCompare(x.name));
        return P;
      }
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

const { p, errs } = await page(FE);
await p.evaluate(() => document.getElementById("profiles-list").classList.remove("grid-mode"));
const names = () => p.$$eval("#profiles-list li.profile-item[data-key]", ls => ls.map(l => l.querySelector(".profile-name").textContent));
check("the sort control: a label, the choice, no 'Sort:' in every line, and the direction as an arrow",
  await p.evaluate(() => [document.querySelector(".sort-ctl .sort-lbl").textContent.trim(), [...document.querySelectorAll("#sortKey option")].map(o => o.textContent), document.getElementById("sortKey").value, document.querySelector("#sortDir i").textContent]),
  ["sortSort", ["Your order", "Name", "Created", "Last played", "Mod loader", "Game version"], "created", "arrow_downward"]);
await p.selectOption("#sortKey", "name");
await p.waitForTimeout(60);
check("choosing Name sorts by name, A to Z", [await p.evaluate(() => window.__sorts.at(-1).mode), await p.evaluate(() => document.querySelector("#sortDir i").textContent)], ["name-asc", "arrow_upward"]);
await p.waitForTimeout(400);
check("in that order", await names(), ["Alpha", "Beta", "Gamma"]);
await p.click("#sortDir");
await p.waitForTimeout(60);
check("the arrow turns it round, and the cards slide rather than jump", [await p.evaluate(() => window.__sorts.at(-1).mode), await p.evaluate(() => document.getAnimations().filter(a => a.effect && a.effect.target && a.effect.target.matches && a.effect.target.matches("li[data-key]")).length > 0)], ["name-desc", true]);
await p.waitForTimeout(400);
check("Z to A", await names(), ["Gamma", "Beta", "Alpha"]);
// Your order has no direction: the arrow stays, greyed out, and nothing in
// the bar moves -- hiding it stretched the search box into the gap.
const barBoxes = () => p.evaluate(() => ["#search-sort .sort-ctl", "#searchInput", "#sortDir"].map(sel => {
  const e = document.querySelector(sel); if (!e) return null; const r = e.getBoundingClientRect();
  return [Math.round(r.left), Math.round(r.width)];
}));
const beforeBar = await barBoxes();
await p.selectOption("#sortKey", "custom");
await p.waitForTimeout(300);
check("choosing Your order moves nothing in the bar: the search box and the sort box keep their place and size",
  await barBoxes(), beforeBar);
check("and the arrow stays, greyed out and disabled", await p.evaluate(() => { const b = document.getElementById("sortDir"); return [getComputedStyle(b).display !== "none", b.disabled]; }), [true, true]);
await p.selectOption("#sortKey", "name");
await p.click("#sortDir");
await p.waitForTimeout(300);

// Drag Alpha (last) to the top, past Gamma.
const box = async (k) => p.$eval(`#profiles-list li[data-key=${k}]`, l => { const r = l.getBoundingClientRect(); return { x: r.left + 60, y: r.top + r.height / 2, h: r.height }; });
const from = await box("a"), to = await box("c");
await p.mouse.move(from.x, from.y); await p.mouse.down();
await p.mouse.move(from.x, from.y - 20, { steps: 3 });
await p.mouse.move(to.x, to.y - to.h * 0.3, { steps: 10 });
check("dragging, it is carried and the others make way", [await p.evaluate(() => document.querySelector("li[data-key=a]").classList.contains("rl-dragging")), await names()], [true, ["Alpha", "Gamma", "Beta"]]);
await p.mouse.up();
await p.waitForTimeout(300);
check("let go, it stays there, and that becomes your order", [await p.evaluate(() => window.__sorts.at(-1)), await p.evaluate(() => document.getElementById("sortKey").value)], [{ mode: "custom", order: ["a", "c", "b"] }, "custom"]);
check("and the drag did not open the instance", await p.evaluate(() => location.search), "");

// The Snapshots switch beside the version filter, in full, at any width.
for (const w of [1280, 1000, 820]) {
  await p.setViewportSize({ width: w, height: 800 });
  await p.waitForTimeout(150);
  const o = await p.evaluate(() => {
    const t = document.querySelector("#search-sort .rl-toggle").getBoundingClientRect();
    const sc = document.querySelector("#search-sort .sort-ctl").getBoundingClientRect();
    const g = document.querySelector("#search-sort .gp-select-btn").getBoundingClientRect();
    const hit = (a, b) => a.left < b.right && b.left < a.right && a.top < b.bottom && b.top < a.bottom;
    const lab = document.querySelector("#search-sort .rl-toggle");
    return { clear: !hit(t, sc) && !hit(t, g), whole: lab.scrollWidth <= lab.clientWidth + 1 };
  });
  check(`at ${w}px the Snapshots label is whole and nothing sits on it`, o, { clear: true, whole: true });
}
await p.setViewportSize({ width: 1280, height: 800 });
await p.screenshot({ path: "/tmp/claude-0/sortbar.png", clip: { x: 70, y: 40, width: 1210, height: 160 } });
// The Sort dropdown's open list: the select is transparent to sit in the bar,
// and its list came out white with the theme's white text on it.
check("the Sort dropdown's list is readable: its own background, not white under white text", await p.evaluate(() => {
  const o = getComputedStyle(document.getElementById("sortKey").options[0]);
  const white = (c) => /^rgb\(255, 255, 255\)$/.test(c) || /^color\(srgb 1 1 1\)$/.test(c);
  return [white(o.backgroundColor), o.backgroundColor === o.color, o.backgroundColor === "rgba(0, 0, 0, 0)"];
}), [false, false, false]);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
