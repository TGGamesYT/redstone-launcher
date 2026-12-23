// The icon picker's layout, and what it offers for an instance that is still
// being made.
//
// - Blocks, items and mobs are a part of their own with their own scroll. As
//   the last section of the one scrolling list, a search changing how many
//   there were made everything above it grow and shrink.
// - On the creator's last page the instance does not exist yet, so the
//   picker had none of the icons an existing instance shows: not the mod or
//   pack it is made from, not what was added. They are handed in now, what
//   it is made from beside the version's own icon.
import { chromium } from "playwright";
import fs from "fs";

const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const PAGE = new URL("../frontend/instances.html", import.meta.url).href;

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
const errs = [];
p.on("pageerror", e => errs.push(e.message));
await p.goto(PAGE, { waitUntil: "load" });
await p.waitForTimeout(500);

const PIX = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==";
await p.evaluate((pix) => window.IconPicker.open({
  version: "26.3",
  projects: [
    { name: "Sodium", icon: pix, kind: "mod", from: true, modrinthId: "sod" },
    { name: "JEI", icon: pix, kind: "mod", curseId: 2 },
    { name: "Faithful 32x", icon: pix, kind: "resourcepack", modrinthId: "fa" },
    { name: "No icon", icon: null, kind: "mod" },
  ],
  onPick() {},
}), PIX);
await p.waitForTimeout(400);
const section = (sel) => p.$eval(sel, (w) => w.style.display === "none" ? null : [...w.querySelectorAll(".ip-cell")].map(c => c.title));
// Beside its version's own icon -- there is no separate "This project"
// section any more: it only ever showed the same icon a second time.
check("what it is made from is under This version", ((await section("#ipVersionWrap")) || []).filter(t => /made from/.test(t)), ["Sodium (made from)"]);
check("and there is no separate This project section", await p.$("#ipProjectWrap"), null);
check("what was added is under Mods and Resource packs, as on an instance that exists",
  [await section("#ipModsWrap"), await section("#ipPacksWrap")], [["JEI"], ["Faithful 32x"]]);

// The models part keeps its height whatever is in it.
const sizes = async () => p.evaluate(() => [
  Math.round(document.querySelector(".ip-scroll").getBoundingClientRect().height),
  Math.round(document.querySelector(".ip-models-box").getBoundingClientRect().height),
]);
const before = await sizes();
await p.evaluate(() => {
  const g = document.querySelector(".ip-models-box .mp-grid") || document.querySelector("#ipModels");
  for (let i = 0; i < 300; i++) { const c = document.createElement("div"); c.className = "ip-cell"; g.appendChild(c); }
});
await p.waitForTimeout(100);
const after = await sizes();
check("blocks, items and mobs are their own part, the same size however many there are", after, before);
check("and that part scrolls inside itself", await p.evaluate(() => {
  const g = document.querySelector(".ip-models-box .mp-grid");
  return !!g && g.scrollHeight > g.clientHeight && getComputedStyle(g).overflowY === "auto";
}), true);

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
