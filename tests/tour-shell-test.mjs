// The tour runs in the shell, over its sidebar -- a page in the shell's frame
// has no sidebar of its own on screen, so a tour run there had nothing to
// point at and every step was a card in the middle. The page hands it over
// and is told how it ended.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1200, height: 760 } });
await p.addInitScript(STUB);
await p.addInitScript(() => { localStorage.setItem("onboardingDone", "1"); });
await p.goto(new URL("../frontend/shell.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(6000);   // the shell settles on its first page
const f = p.frames().find(x => /index\.html/.test(x.url()));
await f.evaluate(() => { localStorage.removeItem("onboardingDone"); window.Onboarding.openTour(() => { window.__ended = true; }); });
await p.waitForTimeout(600);
await f.evaluate(() => document.querySelector(".ob-welcome-go").click());
await p.waitForTimeout(1200);
check("the tour is drawn in the shell, not in the page", [await p.$$eval(".ob-pop", x => x.length), await f.$$eval(".ob-pop", x => x.length)], [1, 0]);
const over = (sel) => p.evaluate((sel) => {
  const s = document.querySelector(".ob-spot").getBoundingClientRect();
  const t = document.querySelector(sel).getBoundingClientRect();
  const cx = t.left + t.width / 2, cy = t.top + t.height / 2;
  return !document.querySelector(".ob-spot").classList.contains("none") && cx > s.left && cx < s.right && cy > s.top && cy < s.bottom && s.width < 90;
}, sel);
await p.waitForTimeout(600);
check("and its first step lights up the Home button", await over('.sidebar a[href="index.html"]'), true);
await p.evaluate(() => document.querySelector(".ob-next").click());
await p.waitForTimeout(800);
check("Next moves it to Instances", [await p.$eval(".ob-pop h3", e => e.textContent), await over('.sidebar a[href="instances.html"]')], ["Instances", true]);
await p.evaluate(() => document.querySelector(".ob-skip").click());
await p.waitForTimeout(600);
check("skipping takes it away", await p.$$eval(".ob-pop, .ob-spot, .ob-shade", x => x.length), 0);
check("and the page hears that it ended, and that it has been seen",
  await f.evaluate(() => [!!window.__ended, localStorage.getItem("onboardingDone")]), [true, "1"]);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
