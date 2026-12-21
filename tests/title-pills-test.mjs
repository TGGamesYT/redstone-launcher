// Accounts and friends in the title bar, beside the running instances: the
// account in use and "N friends online" as pills, each opening a panel the
// way the instances pill does, and no accounts entry left in the sidebar.
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1600, height: 700 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  localStorage.setItem("onboardingDone", "1");
  const PL = [{ id: 1, type: "microsoft", username: "Steve", auth: { name: "Steve", uuid: "0123456789abcdef0123456789abcdef" } }, { id: 2, type: "cracked", username: "Alex" }];
  const h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  window.__sent = []; window.__updates = [];
  const on = ipc.on.bind(ipc);
  ipc.on = (c, f) => { (h[c] = h[c] || []).push(f); try { on(c, f); } catch { } };
  ipc.send = (c, a) => { window.__sent.push([c, a]); if (c === "get-players") setTimeout(() => (h["players-list"] || []).forEach(f => f({}, PL)), 20); };
  ipc.invoke = async (c, a) => {
    if (c === "get-selected-player") return 1;
    if (c === "are-crackeds-allowed") return true;
    if (c === "friends:list") return { success: true, friends: [{ profileId: "aa", name: "Notch" }, { profileId: "bb", name: "jeb_" }, { profileId: "cc", name: "Dinnerbone" }], incoming: [{ profileId: "dd", name: "Grumm" }], outgoing: [] };
    if (c === "friends:presence") return { success: true, presence: { aa: "ONLINE", bb: "PLAYING_SERVER" } };
    if (c === "friends:update") { window.__updates.push(a); return { success: true }; }
    return real(c, a);
  };
});
await p.goto(new URL("../frontend/shell.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(3000);
check("right of the running instances: friends, then the account, then the window's buttons",
  await p.$$eval("#toolbar .toolbar-buttons > *", els => els.map(e => e.id)), ["instance-processes", "friends-pill", "account-pill", "min-btn", "max-btn", "close-btn"]);
check("they say how many friends are online, and who is playing", [await p.$eval("#friends-pill .t", e => e.textContent), await p.$eval("#account-pill .t", e => e.textContent)], ["2 friends online", "Steve"]);
check("and the accounts entry is gone from the sidebar", await p.$$eval('.sidebar a[href="players.html"]', x => x.length), 0);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(300);
check("the account panel lists the accounts, the one in use marked",
  await p.$$eval("#account-pill .tp-row", rs => rs.map(r => [r.querySelector(".n").textContent, r.classList.contains("on")])), [["Steve", true], ["Alex", false]]);
check("with the ways to add one", await p.$$eval("#account-pill .tp-act span", s => s.map(x => x.textContent)),
  ["Sign in with Microsoft", "Add an offline account", "All accounts and more ways to sign in…"]);
await p.evaluate(() => [...document.querySelectorAll("#account-pill .tp-row")][1].click());
check("picking another makes it the one in use", await p.evaluate(() => window.__sent.filter(s => s[0] === "set-selected-player").map(s => s[1])), [2]);
await p.click("#friends-pill .ib-pill");
await p.waitForTimeout(500);
check("the friends panel has the tabs with their counts", await p.$$eval("#friends-pill .tp-tab", t => t.map(x => x.textContent)), ["Friends 3", "Incoming 1", "Outgoing"]);
check("friends online first, with what they are doing",
  await p.$$eval("#friends-pill .tp-row", rs => rs.map(r => [r.querySelector(".n").textContent, (r.querySelector(".s") || {}).textContent])), [["jeb_", "On a server"], ["Notch", "Online"], ["Dinnerbone", "Offline"]]);
await p.evaluate(() => document.querySelector('#friends-pill .tp-tab[data-tab="incoming"]').click());
await p.evaluate(() => [...document.querySelectorAll("#friends-pill .tp-row button")].find(b => b.textContent === "Accept").click());
await p.waitForTimeout(300);
check("a request is answered from there", await p.evaluate(() => window.__updates), [{ accountId: 1, player: "dd", type: "ADD" }]);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
