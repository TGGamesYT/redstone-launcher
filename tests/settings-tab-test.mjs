// Settings opens on the panel it was left on -- and that panel's tab is the
// one marked. It showed the panel and marked the first tab.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
const URL_ = new URL("../frontend/settings.html", import.meta.url).href;
await p.goto(URL_, { waitUntil: "load" });
await p.waitForTimeout(800);
await p.click('.section-switcher button[data-section="theme"]');
await p.waitForTimeout(200);
await p.goto(new URL("../frontend/index.html", import.meta.url).href, { waitUntil: "load" });
await p.goto(URL_, { waitUntil: "load" });
await p.waitForTimeout(800);
const st = await p.evaluate(() => ({
  shown: [...document.querySelectorAll(".section")].filter(s => s.style.display === "block").map(s => s.id),
  marked: [...document.querySelectorAll(".section-switcher button.active")].map(b => b.dataset.section),
}));
check("back in Settings: the panel it was left on, and that tab marked", [st.shown, st.marked], [["theme"], ["theme"]]);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
