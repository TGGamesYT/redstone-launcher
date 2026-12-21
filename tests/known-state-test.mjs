// What takes a while to find out -- a signed-in Google Drive, a relay admin
// -- is drawn from the last answer straight away, and redrawn only if the
// fresh answer is different. The instance menu grew items a second after it
// opened, and the Drive and admin parts of Settings appeared late, pushing
// the page about.
import { chromium } from "playwright";
import fs from "fs";

const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const open = async (known, answers) => {
  const p = await b.newPage({ viewport: { width: 1280, height: 900 } });
  await p.addInitScript(STUB);
  await p.addInitScript(({ known, answers }) => {
    for (const [k, v] of Object.entries(known)) localStorage.setItem("known:" + k, JSON.stringify(v));
    const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
    // Each slow thing answers after 1.5 seconds, like the real round trips.
    ipc.invoke = async (c, a) => {
      if (c === "get-system-ram") return 16384;
      if (c in answers) { await new Promise(r => setTimeout(r, 1500)); return answers[c]; }
      return real(c, a);
    };
  }, { known, answers });
  p.on("pageerror", e => console.log("PAGEERR", e.message));
  await p.goto(new URL("../frontend/settings.html", import.meta.url).href, { waitUntil: "load" });
  return p;
};
const shown = (p, id) => p.evaluate((id) => { const e = document.getElementById(id); return !!e && getComputedStyle(e).display !== "none"; }, id);

// Signed in last time, and still: there from the start, no "checking".
let p = await open({ cloudStatus: { ok: true, signedIn: true, email: "me@example.com", kinds: {}, items: [] }, relayAdmin: true },
  { "cloud:status": { ok: true, signedIn: true, email: "me@example.com", kinds: {}, items: [] },
    "relay:accounts": [{ id: "a" }], "relay:adminInfo": { isAdmin: true }, "relay:backend": { setting: "auto", inUse: "own", e4mcAvailable: true } });
await p.waitForTimeout(300);
check("the Drive is shown signed in at once, from last time",
  [await shown(p, "cloud-signed-in"), await shown(p, "cloud-signed-out"), await p.$eval("#cloud-who", e => e.textContent)],
  [true, false, "Signed in as me@example.com"]);
check("and the admin parts are there at once", [await shown(p, "relay-backend-wrap"), await shown(p, "admin-open-wrap")], [true, true]);
await p.waitForTimeout(3500);
check("the same answer coming back changes nothing", [await shown(p, "cloud-signed-in"), await shown(p, "relay-backend-wrap")], [true, true]);
await p.close();

// Signed out since: it is put right when the answer comes.
p = await open({ cloudStatus: { ok: true, signedIn: true, email: "me@example.com", kinds: {}, items: [] }, relayAdmin: true },
  { "cloud:status": { ok: true, signedIn: false }, "relay:accounts": [] });
await p.waitForTimeout(300);
check("before the answer, last time's", await shown(p, "cloud-signed-in"), true);
await p.waitForTimeout(3500);
check("after it, what is true now", [await shown(p, "cloud-signed-in"), await shown(p, "cloud-signed-out"), await shown(p, "relay-backend-wrap"), await shown(p, "admin-open-wrap")],
  [false, true, false, false]);
check("and that is remembered for next time", await p.evaluate(() => [JSON.parse(localStorage.getItem("known:cloudSignedIn")), JSON.parse(localStorage.getItem("known:relayAdmin"))]), [false, false]);
await p.close();

// The instance menu draws from the same memory.
const inst = fs.readFileSync(new URL("../frontend/instances.html", import.meta.url), "utf8");
check("the instance menu's share and cloud items come from the remembered answers",
  [/KnownState\.follow\('relayAdmin'/.test(inst), /KnownState\.follow\('cloudSignedIn'/.test(inst)], [true, true]);

await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
