// The theme in use is marked in the theme lists, and saving with no name
// updates it -- or, for a built-in theme, makes a theme of its own.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 900 } });
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript(() => {
  const ipc = require("electron").ipcRenderer;
  const real = ipc.invoke;
  let active = "saved:t1";
  let list = [{ id: "t1", name: "Mine", theme: { baseColor: "#123456", secondaryColor: "#654321", textColor: "#ffffff", homeLayout: {}, interfaceBlur: 4 } }];
  window.__applied = 0;
  window.__saves = [];
  ipc.invoke = async (ch, a) => {
    if (ch === "get-system-ram") return 16384;
    if (ch === "theme:list") return { success: true, themes: list };
    if (ch === "theme:active") return { active };
    if (ch === "theme:setActive") { active = a.active; return { success: true }; }
    if (ch === "theme:apply") { window.__applied++; active = "saved:" + a.id; return { success: true, theme: list[0].theme }; }
    if (ch === "theme:save") {
      window.__saves.push(a);
      let t = a.id ? list.find(x => x.id === a.id) : null;
      if (!t) { t = { id: "t" + (list.length + 1), name: a.name, theme: {} }; list = [...list, t]; }
      active = "saved:" + t.id;
      return { success: true, themes: list, theme: t };
    }
    return real(ch, a);
  };
});
await p.goto(new URL("../frontend/settings.html?section=theme", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1200);
const marked = () => p.$$eval(".theme-btn.selected", bs => bs.map(x => x.dataset.themeKey));
check("the theme in use is marked", await marked(), ["saved:t1"]);
check("with no icon name written over it", await p.$eval('.theme-btn.selected', b => getComputedStyle(b, '::after').content), "none");
const look = (sel) => p.$eval(sel, b => [getComputedStyle(b).borderTopColor, getComputedStyle(b).backgroundColor, getComputedStyle(b, '::before').content]);
await p.hover('.theme-btn[data-theme-key="builtin:lapis"]');
const other = await look('.theme-btn[data-theme-key="builtin:lapis"]');
await p.hover('.theme-btn.selected');
await p.waitForTimeout(250);
const sel = await look('.theme-btn.selected');
check("hovered, the theme in use still looks different from another hovered one, and says it is in use",
  [sel[0] !== other[0], sel[1] !== other[1], sel[2]], [true, true, '"In use"']);
const incs = () => p.evaluate(() => ["background", "wallpaper", "layout", "blur"].map(k => document.getElementById("theme-inc-" + k).checked));
check("the carries switches show what the theme in use carries", await incs(), [false, false, true, true]);
await p.click('.theme-btn[data-theme-key="saved:t1"]');
await p.waitForTimeout(300);
check("picking the theme already in use does not apply it again over the changes", await p.evaluate(() => window.__applied), 0);
await p.click("#theme-save");
await p.waitForTimeout(300);
check("saving with no name updates the theme in use, keeping its name",
  [await p.evaluate(() => window.__saves.map(s => [s.id, s.name || null])), await marked()], [[["t1", null]], ["saved:t1"]]);
await p.click('.theme-btn[data-theme-key="builtin:lapis"]');
await p.waitForTimeout(300);
check("picking a built-in one marks that one instead", await marked(), ["builtin:lapis"]);
await p.click("#theme-save");
await p.waitForTimeout(300);
check("saving a built-in one with no name makes a theme of its own, named after it, and marks that",
  [await p.evaluate(() => window.__saves.slice(-1).map(s => [s.id, s.name])), await marked()], [[[null, "Lapis (mine)"]], ["saved:t2"]]);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
