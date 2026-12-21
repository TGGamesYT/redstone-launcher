// A new instance left half-way through its creator is kept: pinned first in
// the instances list and the sidebar, see-through, opened again where it was
// left -- and thrown away when the creator is closed, or the instance made.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const ctx = await b.newContext({ viewport: { width: 1280, height: 800 } });
const errs = [];
const P = [1, 2, 3].map(n => ({ id: "a" + n, name: n === 1 ? "Old one" : "Other " + n, version: "1.20.1", loader: "fabric", created: n, lastUsed: 10 - n }));
// The main process's copy of the draft, kept across page loads.
let stored = null;
await ctx.exposeFunction("__draftSet", (d) => { stored = d; });
await ctx.exposeFunction("__draftGet", () => stored);
await ctx.addInitScript(STUB);
await ctx.addInitScript((P) => {
  const h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); }; ipc.once = ipc.on;
  ipc.send = (c) => { if (c === "get-profiles" || c === "get-profiles-latest") setTimeout(() => (h["profiles-list"] || []).forEach(f => f({}, P)), 10); };
  ipc.invoke = async (c, a) => {
    if (c === "get-profiles-list") return P;
    if (c === "instanceDraft:get") return await window.__draftGet();
    if (c === "instanceDraft:set") { await window.__draftSet(a); (h["instance-draft"] || []).forEach(f => f({}, a)); return { success: true }; }
    if (c === "icon:pickerVersions") return { releases: ["1.21.4", "1.20.1"], snapshots: [], latest: { release: "1.21.4" }, next: null };
    return real(c, a);
  };
}, P);
const page = await ctx.newPage();
page.on("pageerror", e => errs.push(e.message));
const url = new URL("../frontend/instances.html", import.meta.url).href;
await page.goto(url, { waitUntil: "load" });
await page.waitForTimeout(1500);
check("no draft, no ghost", await page.$$eval(".draft-ghost", x => x.length), 0);
// Custom: the version step.
await page.evaluate(() => window.NewInstance.choose({ target: "instance" }));
await page.waitForTimeout(800);
// (Clicked in the page: the loading overlay stays over everything in a test.)
const tap = (sel, text) => page.evaluate(([sel, text]) => [...document.querySelectorAll(sel)].find(e => !text || e.textContent.includes(text)).click(), [sel, text]);
await tap(".ni-tile", "Custom");
await page.waitForTimeout(1200);
check("the version step saves a draft", stored && stored.at, {});
// Going to another page...
await page.goto(url, { waitUntil: "load" });
await page.waitForTimeout(1500);
check("and on coming back it is first in the list, see-through",
  await page.$$eval("#profiles-list > li", ls => ls.map(l => [l.classList.contains("draft-ghost"), l.querySelector(".profile-name").textContent, Number(getComputedStyle(l).opacity) < 1])),
  [[true, "New instance", true], [false, "Old one", false], [false, "Other 2", false], [false, "Other 3", false]]);
check("and in the sidebar, as one of its three places rather than a fourth",
  await page.$$eval("#instances li:not(#sidebar-add-instance)", ls => ls.filter(l => l.querySelector("a")).map(l => l.classList.contains("draft-ghost"))), [true, false, false]);
// The last page, as if a version and a loader had been picked.
stored = { target: "instance", prefill: {}, at: { version: "1.21.4", loader: "fabric", carry: { name: "Half made", icon: null, extras: [] } } };
await page.goto(url, { waitUntil: "load" });
await page.waitForTimeout(1500);
check("named as it was typed", await page.$eval(".draft-ghost .profile-name", e => e.textContent), "Half made");
await tap(".draft-ghost");
await page.waitForTimeout(1500);
check("clicking it opens the creator where it was left, as it was",
  await page.evaluate(() => [document.querySelector(".ni-card h2")?.textContent, document.querySelector(".ni-fin input")?.value]), ["Ready to make it", "Half made"]);
await tap(".ni-overlay:last-of-type .ni-x");
await page.waitForTimeout(600);
check("closing the creator throws it away", stored, null);
check("and the ghost goes with it", await page.$$eval(".draft-ghost", x => x.length), 0);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
