// The mod browser's install-into-an-instance mode, and what it remembers.
//
// - Opened to install into an instance, every kind the instance can take is a
//   tab (it used to be only the one it was opened from), and switching tab
//   switches what installs, with that kind's filters.
// - A page opened on CurseForge for one thing (an instance's "Browse worlds")
//   must not leave the browser on CurseForge afterwards: only clicking the
//   switch is a choice to remember. The window's load event used to call the
//   redraw with itself as the "remember" argument.
import { chromium } from "playwright";
import fs from "fs";

const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const PAGE = new URL("../frontend/modrinth.html", import.meta.url).href;
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  window.fetch = async () => ({ ok: true, json: async () => ({ hits: [], total_hits: 0, data: [] }) });
  if (!sessionStorage.getItem("seeded")) { localStorage.setItem("modProvider", "modrinth"); sessionStorage.setItem("seeded", "1"); }
});
const errs = [];
p.on("pageerror", e => errs.push(e.message));
const visible = () => p.$$eval("#typeTabs .tab", ts => ts.filter(t => getComputedStyle(t).display !== "none").map(t => t.dataset.type + (t.classList.contains("active") ? "*" : "")));

await p.goto(PAGE + "?install=1&type=resourcepack&instanceId=x&loader=fabric&version=1.21.4&name=Test", { waitUntil: "load" });
await p.waitForTimeout(700);
check("installing into an instance offers every kind it takes (Modrinth)", await visible(), ["mod", "resourcepack*", "shader"]);
check("a resource pack is not held to the instance's version", await p.$eval("h1", h => h.textContent), "Install into Test");
await p.click('#typeTabs .tab[data-type="mod"]');
await p.waitForTimeout(300);
check("switching to Mods installs mods, held to the instance's version and loader",
  [await p.$eval("h1", h => h.textContent), await p.$eval("#loaderFilter", s => s.value)],
  ["Install into Test (fabric 1.21.4)", "fabric"]);
await p.click("#apiToggle");
await p.waitForTimeout(300);
check("on CurseForge, worlds too", await visible(), ["mod*", "resourcepack", "shader", "world"]);
check("and clicking the switch is remembered", await p.evaluate(() => localStorage.getItem("modProvider")), "curseforge");
check("the button names the instance being installed into", await p.$eval("#pickTarget .target-name", e => e.textContent), "Test");

await p.evaluate(() => localStorage.setItem("modProvider", "modrinth"));
await p.goto(PAGE + "?install=1&type=world&instanceId=x&loader=fabric&version=1.21.4&name=Test&provider=curseforge", { waitUntil: "load" });
await p.waitForTimeout(700);
check("Browse worlds opens on CurseForge, on the World tab",
  [await p.$eval("#apiSelector", s => s.value), (await visible()).find(t => t.endsWith("*"))], ["curseforge", "world*"]);
check("without leaving the browser on CurseForge afterwards", await p.evaluate(() => localStorage.getItem("modProvider")), "modrinth");

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
