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
  const h = window.__h = {}; const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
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
    if (c === "import:accounts") return [{ username: "Herobrine", uuid: "ff", source: "Prism Launcher" }, { username: "Steve", source: "Lunar Client", already: true }];
    if (c === "import:accountsAdd") { window.__imported = (window.__imported || []).concat([JSON.parse(JSON.stringify(a))]); return { success: true }; }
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
check("and one button to add one, nothing leading to a page", await p.$$eval("#account-pill .tp-act", s => s.map(x => x.textContent.trim())), ["person_addAdd account"]);
check("the accounts are in a part of their own that scrolls", await p.$eval("#account-pill .tp-scroll", e => [getComputedStyle(e).overflowY, getComputedStyle(e).maxHeight, e.querySelectorAll(".tp-row").length]), ["auto", "236px", 2]);
await p.click("#account-pill .tp-add");
await p.waitForTimeout(400);
check("Add account opens the accounts page's dialog over the page, offering the account found in another launcher first",
  await p.evaluate(() => [document.getElementById("account-pill").classList.contains("open"), document.getElementById("importPlayerModal").classList.contains("show"),
    [...document.querySelectorAll("#importPlayerList .ip-card")].map(c => [c.querySelector(".ip-name").textContent, c.querySelector(".ip-from").textContent])]),
  [false, true, [["Herobrine", "Prism Launcher"]]]);
await p.click("#importPlayerOther");
await p.waitForTimeout(300);
await p.evaluate(() => (window.__h["qr-login-update"] || []).forEach(f => f({}, { status: "pending", qr: "data:image/gif;base64,R0lGODlhAQABAAAAACw=", verificationUri: "https://microsoft.com/link", link: "https://microsoft.com/link?otc=AB12CD34", userCode: "AB12CD34" })));
await p.waitForTimeout(100);
check("Use another account: the sign-in, with the code to enter and the offline choice",
  await p.evaluate(() => [document.getElementById("playerModal").classList.contains("show"), window.__sent.some(s => s[0] === "login-microsoft-qr"),
    document.getElementById("qrCode").textContent, document.getElementById("qrLink").textContent, getComputedStyle(document.getElementById("offlineOption")).display !== "none"]),
  [true, true, "AB12CD34", "https://microsoft.com/link", true]);
await p.click("#offlineOption");
await p.fill("#crackedNameInput", "Alex_2");
await p.click("#submitPlayerBtn");
await p.waitForTimeout(100);
check("an offline account is added from it, the code sign-in given up",
  await p.evaluate(() => [window.__sent.filter(s => s[0] === "create-cracked-player").map(s => s[1]), window.__sent.some(s => s[0] === "cancel-qr-login"), document.getElementById("playerModal").classList.contains("show")]),
  [["Alex_2"], true, false]);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(200);
await p.click("#account-pill .tp-add");
await p.waitForTimeout(400);
await p.click("#importPlayerList .ip-card");
await p.waitForTimeout(200);
check("and an account found elsewhere is added by clicking it", await p.evaluate(() => window.__imported), [{ accounts: [{ username: "Herobrine", uuid: "ff", source: "Prism Launcher" }] }]);
check("a page in the frame asking to sign in opens the same dialog", await p.evaluate(async () => {
  window.postMessage({ rsAccounts: "add" }, "*");
  await new Promise(r => setTimeout(r, 300));
  const on = document.getElementById("importPlayerModal").classList.contains("show");
  document.getElementById("importPlayerCancel").click();
  return on;
}), true);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(200);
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
await p.mouse.click(5, 400);
await p.waitForTimeout(100);
check("a friend clicked on the home page opens the friends drop-down on them", await p.evaluate(async () => {
  window.postMessage({ rsFriends: "Notch" }, "*");
  await new Promise(r => setTimeout(r, 150));
  return [document.getElementById("friends-pill").classList.contains("open"), [...document.querySelectorAll("#friends-pill .tp-row .n")].map(n => n.textContent)];
}), [true, ["Notch"]]);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
