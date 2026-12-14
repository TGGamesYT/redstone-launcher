// The welcome before the launcher (frontend/welcome.html): the Minecraft EULA,
// then an account, before any of the launcher is shown. main.js loads it as
// the whole window until welcome:done.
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
const open = async ({ players = [], found = [] } = {}) => {
  const p = await b.newPage({ viewport: { width: 1300, height: 800 } });
  p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript(STUB);
  await p.addInitScript(({ players, found }) => {
    const handlers = {};
    const ipc = require("electron").ipcRenderer;
    window.__calls = []; window.__sent = [];
    window.__emit = (ch, m) => (handlers[ch] || []).forEach(f => f({}, m));
    ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
    ipc.send = (ch, a) => window.__sent.push(ch);
    ipc.invoke = async (ch, a) => {
      window.__calls.push(ch);
      if (ch === "list-players") return players;
      if (ch === "import:accounts") return found;
      if (ch === "import:accountsAdd") return { success: true, added: a.accounts.length };
      return { success: true };
    };
  }, { players, found });
  await p.goto(new URL("../frontend/welcome.html", import.meta.url).href, { waitUntil: "load" });
  await p.waitForTimeout(400);
  return p;
};
// The welcome fades out before it hands over, so this waits for the word.
const handedOver = (p) => p.waitForFunction(() => window.__sent.includes("welcome:done"), null, { timeout: 3000 }).then(() => true).catch(() => false);
const visible = (p) => p.evaluate(() => [...document.querySelectorAll("section")].filter(s => !s.hidden).map(s => s.id));

let p = await open();
check("it opens on the EULA, and nothing of the launcher is there", [await visible(p), await p.$$eval(".sidebar, #toolbar, iframe", x => x.length)], [["step-eula"], 0]);
check("nor the corner where the launcher's two bars meet: no band, no rounded cut-out, no wedge",
  await p.evaluate(() => [getComputedStyle(document.documentElement).backgroundImage, getComputedStyle(document.body).borderTopLeftRadius, getComputedStyle(document.body).marginLeft, getComputedStyle(document.documentElement, "::before").display]),
  ["none", "0px", "0px", "none"]);
check("and it comes in animated", await p.$eval("#step-eula .wl-logo", e => getComputedStyle(e).animationName.includes("wlPop")), true);
check("Continue waits for the EULA to be accepted", await p.$eval("#eula-go", b => b.disabled), true);
await p.check("#eula-ok");
await p.click("#eula-go");
await p.waitForTimeout(700);
check("accepting it is recorded, and then it asks for an account", [await p.evaluate(() => window.__calls.includes("eula:accept")), await visible(p)], [true, ["step-account"]]);
await p.click("#ms-go");
check("Sign in with Microsoft starts the sign-in", await p.evaluate(() => window.__sent.includes("login-microsoft")), true);
await p.evaluate(() => __emit("players-updated", [{ id: 1, username: "Steve" }]));
await p.waitForTimeout(700);
check("once signed in, on into the launcher", await handedOver(p), true);
await p.close();

p = await open({ found: [{ username: "Alex", source: "lunar", accessToken: "x" }, { username: "Off", source: "vanilla", offline: true }] });
await p.check("#eula-ok"); await p.click("#eula-go");
await p.waitForTimeout(700);
check("accounts signed in elsewhere are offered (not offline ones)", await p.$$eval("#found .n", n => n.map(x => x.firstChild.textContent)), ["Alex"]);
await p.click("#use-found");
await p.waitForTimeout(300);
check("and using them goes on into the launcher", [await p.evaluate(() => window.__calls.includes("import:accountsAdd")), await handedOver(p)], [true, true]);
await p.close();

p = await open({ players: [{ id: 1, username: "Steve" }] });
await p.check("#eula-ok"); await p.click("#eula-go");
await p.waitForTimeout(300);
check("someone already signed in only accepts the EULA", await handedOver(p), true);
await p.close();

p = await open();
await p.check("#eula-ok"); await p.click("#eula-go"); await p.waitForTimeout(700);
await p.click("#later");
check("Later goes on without an account (Play asks then)", await handedOver(p), true);
await p.close();

const main = fs.readFileSync(new URL("../backend/main.js", import.meta.url), "utf8");
check("the window is the welcome until it is done", /loadFile\(settings\.get\('welcomeDone', false\) \? 'frontend\/shell\.html' : 'frontend\/welcome\.html'\)/.test(main), true);
check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
