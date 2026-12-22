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
    if (c === "head:get") { window.__heads = (window.__heads || 0) + 1; return { url: "data:image/gif;base64,R0lGODlhAQABAIAAAP///wAAACwAAAAAAQABAAACAkQBADs=", from: "test" }; }
    if (c === "are-crackeds-allowed") return true;
    if (c === "friends:list") return { success: true, friends: [{ profileId: "aa", name: "Notch" }, { profileId: "bb", name: "jeb_" }, { profileId: "cc", name: "Dinnerbone" }], incoming: [{ profileId: "dd", name: "Grumm" }], outgoing: [] };
    if (c === "friends:presence") return { success: true, presence: { aa: "ONLINE", bb: "PLAYING_SERVER" } };
    if (c === "friends:update") { window.__updates.push(a); return { success: true }; }
    if (c === "players:reorder") { (window.__reorders = window.__reorders || []).push(a); return { success: true }; }
    if (c === "friends:seen") return { success: true, users: {} };
    if (c === "import:accounts") return [{ username: "Herobrine", uuid: "ff", source: "Prism Launcher" }, { username: "Steve", source: "Lunar Client", already: true }];
    if (c === "import:accountsAdd") { window.__imported = (window.__imported || []).concat([JSON.parse(JSON.stringify(a))]); return { success: true }; }
    return real(c, a);
  };
});
await p.goto(new URL("../frontend/shell.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(3000);
check("right of the running instances: friends, then the account, then the window's buttons",
  await p.$$eval("#toolbar .toolbar-buttons > *", els => els.map(e => e.id)), ["instance-processes", "friends-pill", "account-pill", "min-btn", "max-btn", "close-btn"]);
check("friends say how many are online; the account is its face alone, as big as the bar allows, named in its tooltip",
  [await p.$eval("#friends-pill .t", e => e.textContent),
    await p.$eval("#account-pill .ib-pill", e => [getComputedStyle(e.querySelector(".t")).display, Math.round(e.querySelector("img.head").getBoundingClientRect().width), e.title])],
  ["2 friends online", ["none", 26, "Steve · Accounts"]]);
check("the face sits in the middle of the bar, as the other pills' icons do",
  await p.evaluate(() => {
    const mid = (e) => { const b = e.getBoundingClientRect(); return Math.round((b.top + b.bottom) / 2); };
    return [mid(document.querySelector("#account-pill img.head")), mid(document.querySelector("#friends-pill .material-icons.lead")), mid(document.querySelector("#toolbar"))];
  }), [19, 19, 19]);
check("the heads in the drop-downs are there the moment they open, not loaded after",
  await p.evaluate(() => {
    document.querySelector("#account-pill .ib-pill").click();
    const a = [...document.querySelectorAll("#account-pill .tp-row img")].map(i => !!i.getAttribute("src"));
    document.querySelector("#account-pill .ib-pill").click();
    document.querySelector("#friends-pill .ib-pill").click();
    const f = [...document.querySelectorAll("#friends-pill .tp-row img")].map(i => !!i.getAttribute("src"));
    document.querySelector("#friends-pill .ib-pill").click();
    return [a, f];
  }), [[true, true], [true, true, true]]);
check("and the accounts entry is gone from the sidebar", await p.$$eval('.sidebar a[href="players.html"]', x => x.length), 0);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(300);
check("the account panel lists the accounts, the one in use marked",
  await p.$$eval("#account-pill .tp-row", rs => rs.map(r => [r.querySelector(".n").textContent, r.classList.contains("on")])), [["Steve", true], ["Alex", false]]);
check("and one button to add one, nothing leading to a page", await p.$$eval("#account-pill .tp-act", s => s.map(x => x.textContent.trim())), ["person_addAdd account"]);
check("the accounts are in a part of their own that scrolls", await p.$eval("#account-pill .tp-scroll", e => [getComputedStyle(e).overflowY, getComputedStyle(e).maxHeight, e.querySelectorAll(".tp-row").length]), ["auto", "236px", 2]);
await p.click("#account-pill .tp-add");
await p.waitForTimeout(500);
check("Add account opens its window over the page, with every way in along the top, the accounts found here first",
  await p.evaluate(() => [document.getElementById("account-pill").classList.contains("open"), !!document.getElementById("acxAdd"),
    [...document.querySelectorAll("#acxAdd .acx-tab")].map(t => t.dataset.pane), document.querySelector("#acxAdd .acx-tab.on").dataset.pane,
    [...document.querySelectorAll("#acxAdd .acx-card")].map(c => [c.querySelector(".nm").textContent, c.querySelector(".src").textContent])]),
  [false, true, ["ms", "found", "offline"], "found", [["Herobrine", "Prism Launcher"]]]);
await p.evaluate(() => document.querySelector('#acxAdd .acx-tab[data-pane="ms"]').click());
await p.waitForTimeout(150);
await p.evaluate(() => (window.__h["qr-login-update"] || []).forEach(f => f({}, { status: "pending", qr: "data:image/gif;base64,R0lGODlhAQABAAAAACw=", verificationUri: "https://www.microsoft.com/link", link: "https://www.microsoft.com/link?otc=AB12CD34", userCode: "AB12CD34" })));
await p.waitForTimeout(150);
check("Microsoft: the QR code, where to go and the code to enter, waiting",
  await p.evaluate(() => [window.__sent.some(s => s[0] === "login-microsoft-qr"), document.getElementById("acxCode").textContent,
    document.querySelector("#acxLink span").textContent, !!document.querySelector("#acxQr img"), document.querySelector("#acxStatus .t").textContent]),
  [true, "AB12CD34", "microsoft.com/link", true, "Waiting for you to sign in…"]);
if (process.env.SP) await p.screenshot({ path: process.env.SP + "/acx-ms.png" });
await p.evaluate(() => document.querySelector('#acxAdd .acx-tab[data-pane="offline"]').click());
await p.waitForTimeout(150);
check("leaving it gives that sign-in up", await p.evaluate(() => window.__sent.some(s => s[0] === "cancel-qr-login")), true);
await p.fill("#acxOfflineName", "x!");
check("Offline: a bad name is said to be one, and cannot be added",
  [await p.$eval("#acxOfflineRule", e => e.classList.contains("bad")), await p.$eval("#acxOfflineAdd", e => e.disabled)], [true, true]);
await p.fill("#acxOfflineName", "Alex_2");
await p.click("#acxOfflineAdd");
await p.waitForTimeout(150);
check("a good one is added, and the window closes",
  [await p.evaluate(() => window.__sent.filter(s => s[0] === "create-cracked-player").map(s => s[1])), await p.$$eval("#acxAdd", x => x.length)], [["Alex_2"], 0]);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(200);
await p.click("#account-pill .tp-add");
await p.waitForTimeout(500);
await p.click("#acxAdd .acx-card");
await p.waitForTimeout(200);
check("and an account found elsewhere is added by clicking it", await p.evaluate(() => window.__imported), [{ accounts: [{ username: "Herobrine", uuid: "ff", source: "Prism Launcher" }] }]);
check("a page in the frame asking to sign in opens the same window", await p.evaluate(async () => {
  window.postMessage({ rsAccounts: "add" }, "*");
  await new Promise(r => setTimeout(r, 400));
  const on = !!document.getElementById("acxAdd");
  document.getElementById("acxCancel").click();
  return on;
}), true);
await p.click("#account-pill .ib-pill");
await p.waitForTimeout(200);
// Dragging Alex above Steve.
{
  const rows = await p.$$eval("#account-pill .tp-row", rs => rs.map(r => { const b = r.getBoundingClientRect(); return { x: b.x + b.width / 2, y: b.y + b.height / 2 }; }));
  await p.mouse.move(rows[1].x, rows[1].y);
  await p.mouse.down();
  await p.mouse.move(rows[1].x, rows[1].y - 10, { steps: 2 });
  await p.mouse.move(rows[0].x, rows[0].y - 12, { steps: 6 });
  await p.mouse.up();
  await p.waitForTimeout(200);
}
check("accounts are put in order by dragging them, and the order is kept",
  [await p.$$eval("#account-pill .tp-row .n", ns => ns.map(n => n.textContent)), await p.evaluate(() => (window.__reorders || []))],
  [["Alex", "Steve"], [{ order: ["2", "1"] }]]);
check("and the drag is not a click on the account", await p.evaluate(() => window.__sent.filter(s => s[0] === "set-selected-player").length), 0);
await p.click("#account-pill .tp-row[data-id='2'] .n");
check("picking another makes it the one in use", await p.evaluate(() => window.__sent.filter(s => s[0] === "set-selected-player").map(s => s[1])), [2]);
await p.click("#friends-pill .ib-pill");
await p.waitForTimeout(500);
check("the friends panel has the tabs with their counts", await p.$$eval("#friends-pill .tp-tab", t => t.map(x => x.textContent)), ["Friends 3", "Incoming 1", "Outgoing"]);
check("friends online first, with what they are doing",
  await p.$$eval("#friends-pill .tp-row", rs => rs.map(r => [r.querySelector(".n").textContent, (r.querySelector(".s") || {}).textContent])), [["jeb_", "On a server"], ["Notch", "Online"], ["Dinnerbone", "Offline"]]);
{
  const tab = await p.$('#friends-pill .tp-tab[data-tab="outgoing"]');
  const before = await tab.boundingBox();
  const rowsBefore = await p.$eval("#friends-pill .tp-row", r => r.getBoundingClientRect().top);
  await tab.hover();
  await p.waitForTimeout(300);
  check("hovering a tab does not make it grow or move the list under it",
    [JSON.stringify(await tab.boundingBox()) === JSON.stringify(before), await p.$eval("#friends-pill .tp-row", r => r.getBoundingClientRect().top) === rowsBefore], [true, true]);
}
await p.evaluate(() => document.querySelector('#friends-pill .tp-tab[data-tab="incoming"]').click());
await p.evaluate(() => [...document.querySelectorAll("#friends-pill .tp-row button")].find(b => b.textContent === "Accept").click());
await p.waitForTimeout(300);
check("a request is answered from there", await p.evaluate(() => window.__updates), [{ accountId: 1, player: "dd", type: "ADD" }]);
await p.mouse.click(5, 400);
await p.waitForTimeout(100);
check("a friend clicked on the home page opens their own window", await p.evaluate(async () => {
  window.postMessage({ rsFriends: "Notch" }, "*");
  await new Promise(r => setTimeout(r, 300));
  const w = document.querySelector(".acx.fd");
  return w ? [w.querySelector(".fd-name").textContent, w.querySelector(".fd-pill .t").textContent, [...w.querySelectorAll(".fd-acts button")].map(x => x.textContent)] : null;
}), ["Notch", "Online", ["Remove friend", "NameMC"]]);
if (process.env.SP) await p.screenshot({ path: process.env.SP + "/fd.png" });
await p.keyboard.press("Escape");
await p.click("#friends-pill .ib-pill");
await p.waitForTimeout(300);
await p.evaluate(() => document.querySelector('#friends-pill .tp-tab[data-tab="friends"]').click());
await p.evaluate(() => [...document.querySelectorAll("#friends-pill .tp-row")].find(r => r.querySelector(".n").textContent === "jeb_").click());
await p.waitForTimeout(300);
check("and so does a friend clicked in the drop-down", await p.evaluate(() => { const w = document.querySelector(".acx.fd"); return w && [w.querySelector(".fd-name").textContent, w.querySelector(".fd-pill .t").textContent]; }), ["jeb_", "On a server"]);
await p.evaluate(() => [...document.querySelectorAll(".acx.fd .fd-acts button")].find(x => x.textContent === "Remove friend").click());
await p.waitForTimeout(300);
await p.click(".uim-yes");
await p.waitForTimeout(400);
check("whose Remove asks, then removes them", await p.evaluate(() => window.__updates.slice(-1)), [{ accountId: 1, player: "bb", type: "REMOVE" }]);
// The title, where there is no room for it in the middle.
for (const w of [1600, 1100, 900, 740]) {
  await p.setViewportSize({ width: w, height: 700 });
  await p.waitForTimeout(250);
  const t = await p.evaluate(() => {
    const e = document.querySelector("#toolbar .drag-region");
    const b = e.getBoundingClientRect();
    const right = document.querySelector("#toolbar .toolbar-buttons > *").getBoundingClientRect().left;
    return { shown: b.width > 20 && getComputedStyle(e).opacity === "1" && getComputedStyle(e).visibility !== "hidden", clear: b.right <= right + 1, cut: e.scrollWidth > e.clientWidth + 1 };
  });
  check(`at ${w}px the title is still there, clear of the pills${w < 800 ? ", shortened" : ""}`, [t.shown, t.clear, w < 800 ? t.cut : false], [true, true, w < 800]);
}
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
