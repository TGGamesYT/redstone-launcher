// Switching accounts from the title bar: the home page's player render and
// friends follow it without a reload, the render spinning the old player
// away and the new one in; and the friends pill's width slides rather than
// jumping the running-instances pill along.
import { chromium } from "playwright";
import fs from "fs";
import http from "http";
import path from "path";
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const FE = new URL("../frontend/", import.meta.url).pathname;
const TYPES = { ".js": "text/javascript", ".mjs": "text/javascript", ".html": "text/html", ".css": "text/css", ".png": "image/png", ".json": "application/json", ".woff2": "font/woff2" };
const server = http.createServer((q, r) => {
  const f = path.join(FE, decodeURIComponent(q.url.split("?")[0]));
  if (!f.startsWith(FE) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { "content-type": TYPES[path.extname(f)] || "application/octet-stream" });
  fs.createReadStream(f).pipe(r);
}).listen(0);
const PORT = server.address().port;
const skin = fs.readFileSync(path.join(FE, "assets/skins/template.png")).toString("base64");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium",
  args: ["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const page = async (file) => {
  const p = await b.newPage({ viewport: { width: 1280, height: 860 } });
  await p.addInitScript(STUB);
  const errs = []; p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript((skin) => {
    const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
    window.__h = {}; window.__acc = 1; window.__skinAsked = [];
    const keep = (ch, fn) => { (window.__h[ch] = window.__h[ch] || []).push(fn); };
    ipc.on = keep; ipc.once = keep;
    ipc.removeListener = (ch, fn) => { window.__h[ch] = (window.__h[ch] || []).filter(f => f !== fn); };
    const ACC = { 1: { id: 1, uuid: "aaaa", name: "Alice" }, 2: { id: 2, uuid: "bbbb", name: "Bob" } };
    ipc.invoke = async (c, a) => {
      if (c === "home:layout") return { columns: 100, types: [], layout: [
        { id: "p1", type: "player", x: 0, y: 0, w: 40, h: 420, nameTag: true, animation: "idle" },
        { id: "f1", type: "friends", x: 40, y: 0, w: 60, h: 300 } ] };
      if (c === "get-selected-player") return window.__acc;
      if (c === "pack:skinChoices") return { account: ACC[window.__acc] };
      if (c === "head:skin") { window.__skinAsked.push(a.uuid); return { base64: skin, slim: false }; }
      if (c === "friends:list") return { success: true, friends: a.accountId === 1 ? [{ profileId: "f1", name: "AliceFriend" }] : [{ profileId: "f2", name: "BobFriend" }, { profileId: "f3", name: "BobFriend2" }] };
      if (c === "friends:presence") return { success: true, presence: a.accountId === 1 ? {} : { f2: "ONLINE", f3: "ONLINE" } };
      if (c === "friends:requests") return { success: true, incoming: [], outgoing: [] };
      return real(c, a);
    };
    window.__fire = (ch, ...args) => (window.__h[ch] || []).forEach(f => f({}, ...args));
  }, skin);
  await p.goto(`http://127.0.0.1:${PORT}/${file}`, { waitUntil: "load" });
  return { p, errs };
};

// ── the home page ──
let { p, errs } = await page("index.html");
await p.waitForTimeout(3500);
check("the home page shows Alice's friends", await p.evaluate(() => document.querySelector(".hs-friends-body")?.textContent.trim()), "AliceFriend");
// Watch the spin: the swap's scale over time, sampled each frame.
await p.evaluate(() => {
  const SA = window.SkinAnimations; const real = SA.swap;
  window.__scales = []; window.__changedAtScale = null;
  SA.swap = (v, change, o) => {
    const w = v.playerWrapper; let on = true;
    const ex = v._mcExtras || {};
    window.__extras = [!!ex.holder, !!ex.tagHolder];
    const arm = v.playerObject.skin.leftArm;
    window.__arm0 = Math.abs(arm.rotation.z); window.__arm = 0;
    const tick = () => { if (!on) return; window.__arm = Math.max(window.__arm, Math.abs(arm.rotation.z), Math.abs(arm.rotation.x)); window.__scales.push([w.scale.x, w.rotation.y, ex.holder ? ex.holder.scale.x : null, ex.tagHolder ? ex.tagHolder.scale.x : null]); requestAnimationFrame(tick); }; tick();
    return real(v, async () => { window.__changedAtScale = w.scale.x; await change(); }, o).finally(() => { on = false; window.__final = [w.scale.x, w.rotation.y]; });
  };
});
await p.evaluate(() => { window.__acc = 2; window.__fire("selected-player-changed", 2); });
await p.waitForTimeout(2500);
const sc = await p.evaluate(() => ({ min: Math.min(...window.__scales.map(s => s[0])), at: window.__changedAtScale, fin: window.__final, spun: window.__scales.some(s => Math.abs(s[1]) > 1) }));
check("switching to Bob: the player spins and shrinks away, is swapped while gone, and comes back at full size", [sc.min < 0.05, sc.at !== null && sc.at < 0.05, sc.fin, sc.spun], [true, true, [1, 0], true]);
const ex = await p.evaluate(() => {
  const S = window.__scales;
  const follow = S.every(([w, , h, t]) => (h === null || Math.abs(h - w) < 1e-6) && (t === null || Math.abs(t - w) < 1e-6));
  // The wind-up: it turns back the other way first, at full size.
  const firstOut = S.findIndex(x => x[1] > 0.05);
  const windup = S.slice(0, firstOut < 0 ? S.length : firstOut).some(x => x[1] < -0.3 && x[0] > 0.99);
  // In: it swings round to the front and a little past, not straight on.
  const back = S.findIndex(x => x[0] < 0.05) + 1;
  const after = S.slice(back).map(x => x[1]);
  return { has: window.__extras, follow, windup, past: after.some(y => y < -0.02) };
});
check("its arms fly out with the spin", await p.evaluate(() => [window.__arm0 < 0.2, window.__arm > 0.5]), [true, true]);
check("its shadow and name tag shrink and grow with it", [ex.has, ex.follow], [[true, true], true]);
check("it winds up the other way first, and springs round to the front on the way back in", [ex.windup, ex.past], [true, true]);
check("with Bob's skin asked for", await p.evaluate(() => window.__skinAsked.at(-1)), "bbbb");
check("and Bob's friends, without a reload", await p.evaluate(() => [...document.querySelectorAll(".hs-friends-body .t")].map(t => t.textContent)), ["BobFriend", "BobFriend2"]);
// Turned away when the switch starts -- the player itself and the view --
// the new one still comes in centred, facing the front.
await p.evaluate(() => {
  const SA = window.SkinAnimations; const real = SA.swap;
  SA.swap = (v, change, o) => {
    v.playerWrapper.rotation.y = 0.9;
    const r = v.camera.position.length();
    v.camera.position.set(Math.sin(1.1) * r, 0, Math.cos(1.1) * r); v.controls.update();
    return real(v, change, o).finally(() => { window.__centred = [+v.playerWrapper.rotation.y.toFixed(3), +Math.atan2(v.camera.position.x, v.camera.position.z).toFixed(3)]; });
  };
});
await p.evaluate(() => { window.__acc = 1; window.__fire("selected-player-changed", 1); });
await p.waitForTimeout(2500);
check("turned away when it starts, the new player still comes in centred, facing front", await p.evaluate(() => window.__centred), [0, 0]);
check("no page errors (home)", errs.filter(e => !/WebGL|context/i.test(e)), []);
await p.close();

// ── the skins page ──
({ p, errs } = await page("profile-manager.html"));
await p.waitForTimeout(1500);
await p.evaluate(() => window.__fire("players-list", [{ id: 1, type: "microsoft", username: "Alice", auth: { name: "Alice", uuid: "aaaa" } }, { id: 2, type: "microsoft", username: "Bob", auth: { name: "Bob", uuid: "bbbb" } }]));
await p.waitForTimeout(1500);
await p.evaluate(() => {
  window.__swaps = 0; window.__asked = []; window.__loading = [];
  if (window.pageLoading) { const h = window.pageLoading.hold; window.pageLoading.hold = (...a) => { window.__loading.push(a[0]); return h.apply(window.pageLoading, a); }; }
  const SA = window.SkinAnimations; const real = SA.swap;
  SA.swap = (v, change, o) => { window.__swaps++; return real(v, change, o); };
  const ipc = require("electron").ipcRenderer; const inv = ipc.invoke;
  ipc.invoke = async (c, a) => { if (c === "get-selected-player") window.__asked.push(window.__acc); return inv(c, a); };
});
await p.evaluate(() => { window.__acc = 2; window.__fire("selected-player-changed", 2); });
await p.waitForTimeout(2000);
check("the skins page follows the switch too: the render spins, and the page is drawn again for Bob", await p.evaluate(() => [window.__swaps, window.__asked.includes(2)]), [1, true]);
check("without the loading screen cutting across the spin", await p.evaluate(() => [window.__loading, getComputedStyle(document.getElementById('pm-loading')).display]), [[], "none"]);
await p.close();

// ── the friends pill ──
({ p, errs } = await page("shell.html"));
await p.waitForTimeout(1500);
const pillW = () => p.evaluate(() => document.querySelector("#friends-pill .ib-pill").getBoundingClientRect().width);
const before = await pillW();
await p.evaluate(() => { window.__acc = 2; window.__fire("selected-player-changed", 2); });
const samples = [];
for (let i = 0; i < 12; i++) { samples.push(await pillW()); await p.waitForTimeout(30); }
await p.waitForTimeout(400);
const after = await pillW();
const text = await p.evaluate(() => document.querySelector("#friends-pill .t").textContent);
check("the friends pill says Bob's count", text, "2 friends online");
check("and its width slides there over several frames, not in one jump", [after !== before, new Set(samples.map(Math.round)).size > 2], [true, true]);
check("no page errors (shell)", errs, []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
