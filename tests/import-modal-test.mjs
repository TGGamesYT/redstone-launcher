// The import window (frontend/onboarding.js, openImport): skins drawn as
// turned 3D figures (not the texture), a live one under the pointer, what is
// picked marked and counted, and it leaves the way it came in.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const skin = fs.readFileSync(new URL("../frontend/assets/skins/rick.png", import.meta.url)).toString("base64");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox", "--use-gl=swiftshader", "--enable-unsafe-swiftshader"] });
const p = await b.newPage({ viewport: { width: 1300, height: 800 } });
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript((skin) => {
  localStorage.setItem("onboardingDone", "1");
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  window.__calls = [];
  ipc.invoke = async (c, a) => {
    window.__calls.push(c);
    if (c === "get-system-ram") return 16384;
    if (c === "import:scan") return { prism: { root: "/x", instances: [{ name: "Old world", version: "1.20.1", loader: "fabric", gameDir: "/x/a" }] } };
    if (c === "import:accounts") return [{ username: "Steve", source: "lunar", accessToken: "x" }];
    if (c === "import:skins") return [{ name: "My skin", base64: skin, variant: "classic", source: "vanilla" }];
    if (c === "import:instance") { await new Promise(r => setTimeout(r, 150)); return { success: true }; }
    return real(c, a);
  };
}, skin);
await p.goto(new URL("../frontend/settings.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(800);
await p.evaluate(() => window.Onboarding.openImport(() => { window.__closed = true; }));
await p.waitForTimeout(3500);
check("it comes in animated", await p.$eval(".imp-card", e => getComputedStyle(e).animationName), "impPop");
check("a skin is the rendered figure, drawn sharp (three times its size), not the texture",
  await p.$eval(".imp-skin .sh img", i => [i.className, i.naturalWidth, i.naturalHeight]), ["", 360, 720]);
await p.hover(".imp-skin");
await p.waitForTimeout(600);
check("under the pointer it is the live figure", await p.$$eval(".imp-skin .sh canvas", c => c.length), 1);
await p.mouse.move(5, 5);
await p.waitForTimeout(200);
check("and the still again after", await p.$$eval(".imp-skin .sh canvas", c => c.length), 0);
check("everything starts picked, marked and counted",
  [await p.$$eval(".imp-row.on, .imp-skin.on", x => x.length), await p.$eval(".imp-picked", e => e.textContent)], [3, "3 selected"]);
await p.click(".imp-row:has-text('Old world')");
check("a click unpicks it, and the count follows",
  [await p.$eval(".imp-row:has-text('Old world')", e => e.classList.contains("on")), await p.$eval(".imp-picked", e => e.textContent)], [false, "2 selected"]);
await p.click(".imp-row:has-text('Old world')");
await p.click(".imp-go");
await p.waitForTimeout(80);
check("importing shows a bar filling", await p.$eval(".imp-progress", e => getComputedStyle(e).display), "block");
await p.waitForTimeout(1200);
check("and it leaves animated, then closes", await p.evaluate(() => [!!window.__closed, document.querySelectorAll(".imp-overlay").length]), [true, 0]);
check("no page errors", errs.filter(e => !/noUiSlider/.test(e)), []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
