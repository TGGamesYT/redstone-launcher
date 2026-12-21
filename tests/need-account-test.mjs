// Playing without an account (frontend/need-account.js).
//
// Setting up could finish without an account, and then Play only said
// "Select a player first!" on its own button. Now: with no account, Play
// offers to sign in; with accounts but none picked, it picks the first and
// plays; and setup ends by asking, if no account was added.
import { chromium } from "playwright";
import fs from "fs";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errs = [];
const P = { id: "inst", name: "Inst", version: "1.21.4", loader: "fabric", icon: null, created: 1, lastUsed: 1 };
const open = async (page, players, { seen = true } = {}) => {
  const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
  p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript(STUB);
  await p.addInitScript(({ P, players, seen }) => {
    if (seen) localStorage.setItem("onboardingDone", "1");
    const handlers = {};
    const ipc = require("electron").ipcRenderer;
    const real = ipc.invoke;
    window.__sent = [];
    let selected = null;
    ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
    ipc.once = ipc.on;
    ipc.send = (ch, a) => {
      window.__sent.push([ch, a]);
      if (ch === "set-selected-player") selected = a;
      if (ch === "get-profiles" || ch === "get-profiles-latest") setTimeout(() => (handlers["profiles-list"] || []).forEach(f => f({}, [P])), 10);
    };
    ipc.invoke = async (ch, a) => {
      if (ch === "get-profile-by-id") return P;
      if (ch === "get-profiles-list") return [P];
      if (ch === "list-players") return players;
      if (ch === "get-selected-player") return selected;
      if (ch === "get-running-instances" || ch === "get-launching-instances") return [];
      return real(ch, a);
    };
  }, { P, players, seen });
  await p.goto(new URL(`../frontend/${page}`, import.meta.url).href, { waitUntil: "load" });
  await p.waitForTimeout(1500);
  return p;
};
const launches = (p) => p.evaluate(() => window.__sent.filter(s => s[0] === "launch-profile").map(s => s[1].playerId));

// No account at all.
let p = await open("instances.html?i=inst", []);
await p.click(".detail-play-btn");
await p.waitForTimeout(300);
check("Play with no account offers to sign in, and launches nothing",
  [await p.$eval(".na-overlay h2", e => e.textContent).catch(() => null), await p.$$eval(".na-actions button", bs => bs.map(x => x.textContent)).catch(() => []), await launches(p)],
  ["Add an account to play", ["Later", "Sign in"], []]);
await p.evaluate(() => { window.openAccounts = (add) => { window.__opened = add; }; });
await p.click(".na-go");
await p.waitForTimeout(300);
check("Sign in opens the accounts drop-down on the ways to add one", await p.evaluate(() => window.__opened), true);
await p.close();

// Accounts, none picked.
p = await open("instances.html?i=inst", [{ id: "acc1", username: "Steve" }, { id: "acc2", username: "Alex" }]);
await p.click(".detail-play-btn");
await p.waitForTimeout(300);
check("with accounts but none picked, the first is picked and it plays",
  [await p.evaluate(() => window.__sent.filter(s => s[0] === "set-selected-player").map(s => s[1])), await launches(p), await p.$$eval(".na-overlay", x => x.length)],
  [["acc1"], ["acc1"], 0]);
await p.close();

// Setup skipped, with no account: asked at the end.
p = await open("index.html", [], { seen: false });
await p.waitForTimeout(800);
const skip = await p.$(".ob-welcome-skip");
check("first run shows the welcome", !!skip, true);
if (skip) await skip.click();
await p.waitForTimeout(400);
check("skipping setup with no account still asks for one", await p.$eval(".na-overlay h2", e => e.textContent).catch(() => null), "One more thing: an account");
await p.close();

p = await open("index.html", [{ id: "acc1", username: "Steve" }], { seen: false });
await p.waitForTimeout(800);
await p.click(".ob-welcome-skip").catch(() => { });
await p.waitForTimeout(400);
check("but not when there is one", await p.$$eval(".na-overlay", x => x.length), 0);
await p.close();

check("no page errors", errs.filter(e => !/filebrowser/.test(e)), []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
