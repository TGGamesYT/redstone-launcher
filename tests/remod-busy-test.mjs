// Remod: a slow archive must not open once per click.
import { chromium } from "playwright";
import path from "path";
import { fileURLToPath } from "url";
const here = path.dirname(fileURLToPath(import.meta.url));
let fail = 0;
const ok = (c, m) => { console.log((c ? "ok   " : "FAIL ") + m); if (!c) fail++; };
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium" });
const p = await b.newPage();
p.on("pageerror", e => console.log("page error:", e.message));
await p.addInitScript(() => {
  window.__calls = 0;
  window.require = () => ({ ipcRenderer: {
    invoke: (c) => { if (c === "remod:open") { window.__calls++; return new Promise(r => setTimeout(() => r({ error: "x" }), 400)); } return Promise.resolve(null); },
    on() {}, send() {},
  } });
  window.uiAlert = async () => {};
});
await p.goto("data:text/html," + encodeURIComponent(`<button id="ed"><i class="material-icons">edit</i></button>`));
await p.addScriptTag({ path: path.join(here, "../frontend/remod.js") });
await p.evaluate(() => { const ed = document.getElementById("ed"); ed.onclick = () => window.Remod.open({ type: "instance", id: 1, tab: "mods", filename: "big.jar", button: ed }); });
await p.evaluate(() => { const ed = document.getElementById("ed"); ed.click(); ed.click(); window.Remod.open({ filename: "big.jar" }); });
const busy = await p.evaluate(() => { const ed = document.getElementById("ed"); return { dis: ed.disabled, spin: !!ed.querySelector(".rm-spin") }; });
ok(busy.dis && busy.spin, "the button is disabled and spinning while the archive opens");
await p.waitForTimeout(700);
ok(await p.evaluate(() => window.__calls) === 1, "three clicks opened it once");
const after = await p.evaluate(() => { const ed = document.getElementById("ed"); return { dis: ed.disabled, html: ed.innerHTML }; });
ok(!after.dis && after.html.includes("edit"), "the button is back once it has opened");
await p.evaluate(() => document.getElementById("ed").click());
await p.waitForTimeout(600);
ok(await p.evaluate(() => window.__calls) === 2, "it can be opened again afterwards");
await b.close();
console.log(fail ? `\n${fail} failed` : "\nall pass");
process.exit(fail ? 1 : 0);
