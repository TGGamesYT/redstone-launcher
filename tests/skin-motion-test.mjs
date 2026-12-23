// The skins page: picking a skin spins the render as a flick would, the new
// skin going on as its back passes the viewer; and a small skin card let go
// of after a hover carries its turn on and springs home on the render's own
// spring, without tiny swings at the end -- its limbs reacting on the way.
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

let { p, errs } = await page("profile-manager.html");
await p.waitForTimeout(2500);
await p.evaluate(() => window.__fire("players-list", [{ id: 1, type: "microsoft", username: "Alice", auth: { name: "Alice", uuid: "aaaa" } }]));
await p.waitForTimeout(2000);
check("the skins page has its render", await p.evaluate(() => !!(window.skinViewer && window.skinViewer.playerWrapper)), true);

// ── picking a skin ──
// A real spin on the render's own physics: the camera goes once round,
// slowing as a flick does, and the skin changes with the back to the viewer.
const r = await p.evaluate(async () => {
  const v = window.skinViewer, w = v.playerWrapper;
  const real = v.loadSkin.bind(v);
  const th = () => Math.atan2(v.camera.position.x, v.camera.position.z);
  let travelled = 0, last = th(), loadedAt = null, overlay = false, rates = 0, steps = [];
  // Where the camera is at that moment, not at the watcher's last look.
  v.loadSkin = (...a) => { const t = th(); loadedAt = travelled + Math.atan2(Math.sin(t - last), Math.cos(t - last)); return real(...a); };
  let on = true;
  const watch = () => {
    if (!on) return;
    const t = th(); const d = Math.atan2(Math.sin(t - last), Math.cos(t - last)); last = t;
    travelled += d; steps.push(d);
    if (Math.abs(v._physics.rate()) > 0.5) rates++;
    if ([...document.body.children].some(c => c.tagName === "CANVAS" && c.style.position === "fixed")) overlay = true;
    requestAnimationFrame(watch);
  };
  watch();
  const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d"); x.fillStyle = "#3a6"; x.fillRect(0, 0, 64, 64);
  selectSkin({ id: "s2", base64: c.toDataURL().split(",")[1], variant: "classic", name: "Green" });
  await new Promise(res => setTimeout(res, 8000));
  on = false;
  const first = steps.slice(1, 20).filter(d => Math.abs(d) > 1e-4);
  return { travelled, loadedAt, overlay, rates, first: first.length ? Math.max(...first.map(Math.abs)) : 0,
    end: [+w.rotation.y.toFixed(3), +w.scale.x.toFixed(3), +Math.abs(th()).toFixed(2)] };
});
check("picking a skin: three whole turns round, as if flung hard", r.travelled > 18 && r.travelled < 19.8, true);
check("starting at full flick speed", r.first > 0.4, true);
// At 3 PI or within the frame after it: the change is made in the first frame
// past the back, and at that point the spin covers about 0.48 rad per 60th of
// a second -- up to 1.4 rad in one frame of this headless renderer, which runs
// at about 20fps. On a real screen it is under half a radian past.
check("the new skin goes on half way, its back to the viewer", [r.loadedAt !== null && r.loadedAt > 9.3 && r.loadedAt < 10.9, +(r.loadedAt || 0).toFixed(2)], [true, +(r.loadedAt || 0).toFixed(2)]);
check("the arms and cape are told it is spinning", r.rates > 5, true);
check("no sparkles; the figure is not turned or scaled itself and ends facing front", [r.overlay, r.end], [false, [0, 1, 0]]);


// ── already turning, and picked again mid-spin ──
const box = await p.evaluate(() => { const r = window.skinViewer.canvas.getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
const flingAndPick = async (dx) => {
  // A drag whose release lands late in this slow renderer reads as held
  // still and let go -- no flick. That is the flick tracker being right, not
  // what is tested here, so the drag is repeated until the render is turning.
  for (let tries = 0; tries < 4; tries++) {
    await p.mouse.move(box.x, box.y); await p.mouse.down();
    for (let i = 1; i <= 6; i++) { await p.mouse.move(box.x + dx * i / 6, box.y); await p.waitForTimeout(16); }
    await p.mouse.up();
    const moving = await p.evaluate(async () => {
      const v = window.skinViewer, th = () => Math.atan2(v.camera.position.x, v.camera.position.z);
      const a = th(); await new Promise(r => requestAnimationFrame(r)); await new Promise(r => requestAnimationFrame(r));
      return Math.abs(Math.atan2(Math.sin(th() - a), Math.cos(th() - a))) > 0.01;
    });
    if (moving) break;
  }
  return p.evaluate(async () => {
    const v = window.skinViewer;
    const th = () => Math.atan2(v.camera.position.x, v.camera.position.z);
    let last = th(), before = 0;
    for (let i = 0; i < 4; i++) { await new Promise(r => requestAnimationFrame(r)); const t = th(); before += Math.atan2(Math.sin(t - last), Math.cos(t - last)); last = t; }
    const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d");
    const pick = (col) => { x.fillStyle = col; x.fillRect(0, 0, 64, 64); selectSkin({ id: col, base64: c.toDataURL().split(",")[1], variant: "classic", name: col }); };
    pick("#a33");
    let travelled = 0, back = 0, flips = 0, prev = 0;
    const watch = async (ms) => { const end = performance.now() + ms; while (performance.now() < end) {
      await new Promise(r => requestAnimationFrame(r)); const t = th(); const d = Math.atan2(Math.sin(t - last), Math.cos(t - last)); last = t; travelled += d;
      if (Math.abs(d) > 0.01 && prev && Math.sign(d) !== Math.sign(prev)) flips++; if (Math.abs(d) > 0.01) prev = d; } };
    await watch(700);
    pick("#33a");                                 // again, mid-spin
    await watch(11000);
    return { before, travelled, flips, end: Math.abs(th()), fast: flips };
  });
};
for (const dx of [-160, 160]) {
  const q = await flingAndPick(dx);
  const dir = Math.sign(q.before);
  check(`flung ${dx < 0 ? "one" : "the other"} way, the skin spin carries on that way`, [dir !== 0, Math.sign(q.travelled) === dir, q.flips], [true, true, 0]);
  check("picked twice, the spins add up and it stops exactly facing the front", [Math.abs(q.travelled) > 6 * Math.PI, q.end < 0.01], [true, true]);
}

// ── undo ──
const u = await p.evaluate(async () => {
  // The test account's applied skin has no picture; give it one.
  activeState.base64 = activeState.base64 || window.skinViewer.canvas.toDataURL().split(",")[1];
  let spun = 0; const real = window.SkinAnimations.pickSwap;
  window.SkinAnimations.pickSwap = (...a) => { spun++; return real(...a); };
  document.getElementById('undoSkinBtn').click();
  await new Promise(r => setTimeout(r, 200));
  return spun;
});
check("undoing a picked skin spins too", u, 1);

// ── a small card ──
const s = await p.evaluate(async (skin) => {
  const box = document.createElement("div"); box.style.cssText = "position:fixed; left:20px; top:20px; width:150px; height:300px; z-index:9999;";
  document.body.appendChild(box);
  const holder = window.SkinCards.preview("data:image/png;base64," + skin, "default", 150, 300);
  box.appendChild(holder);
  await holder._ready;
  window.SkinCards.wireSpin(box, holder);
  box.dispatchEvent(new MouseEvent("mouseenter"));
  await new Promise(res => setTimeout(res, 1600));             // hovered: it spins
  const L = holder._live; if (!L) return { err: "no live viewer" };
  const rotateSpeed = L.v.controls.rotateSpeed;
  const bigH = window.skinViewer.canvas.clientHeight;
  const cs = (q) => Math.atan2(q.x, q.z);
  const home = L.home ? L.home.theta : 0;
  const samples = [];
  let on = true;
  const vis = () => cs(L.v.camera.position) - L.v.playerWrapper.rotation.y;
  const before = vis();
  const watch = () => { if (!on) return; samples.push([vis(), L.spin.camRate || 0, performance.now(), L.freeRaf ? "c" : L.easing ? "e" : "-", +(L.velTheta || 0).toFixed(4), L.v.controls.target.toArray().map(v => +v.toFixed(2)).join(",")]); requestAnimationFrame(watch); };
  box.dispatchEvent(new MouseEvent("mouseleave"));
  watch();
  await new Promise(res => setTimeout(res, 9000));
  on = false;
  const off = samples.map(([t]) => Math.atan2(Math.sin(t - home), Math.cos(t - home)));
  // Coasting: still turning the hover's way for a while after it is left.
  const coastFrames = (() => { let n = 0; for (let i = 1; i < 25 && i < off.length; i++) if (Math.abs(off[i] - off[i - 1]) > 1e-5) n++; return n; })();
  // Crossings of home on the way back: each is a swing past it.
  // What is seen must not lurch: the hover's turn handed to the camera, or a
  // stop and then a flick to the front, shows as a sudden change in the
  // per-frame step. The spring's own pull is a few hundredths at most.
  const seen = [before, ...samples.map(x => x[0])];
  // Per 60Hz frame, from how long each frame actually took: this renderer
  // runs well under 60fps, and the motion is timed, not counted in frames.
  const times = [samples[0][2] - 1000 / 60, ...samples.map(x => x[2])];
  const step = seen.slice(1).map((t, i) => Math.atan2(Math.sin(t - seen[i]), Math.cos(t - seen[i])) / Math.max(0.2, (times[i + 1] - times[i]) / (1000 / 60)));
  // ...and the change in it per 60Hz frame too.
  const kOf = (i) => Math.max(0.2, (times[i + 1] - times[i]) / (1000 / 60));
  // The first sample is taken as the pointer leaves, not on a frame.
  let jump = 0; for (let i = 2; i < step.length; i++) jump = Math.max(jump, Math.abs(step[i] - step[i - 1]) / kOf(i));
  // Swings past the front that peak tiny: the end it used to fuss over.
  let tiny = 0;
  for (let i = 1; i < off.length - 1; i++) {
    const peak = Math.abs(off[i]) >= Math.abs(off[i - 1]) && Math.abs(off[i]) >= Math.abs(off[i + 1]) && Math.abs(off[i]) > 0.0005;
    if (peak && Math.abs(off[i]) < 0.05 && off.slice(i + 1).some(o => Math.sign(o) !== Math.sign(off[i]) && Math.abs(o) > 0.0005)) tiny++;
  }
  return { rotateSpeed, bigH, landMs: (() => { const off2 = samples.filter(x => Math.abs(Math.atan2(Math.sin(x[0] - home), Math.cos(x[0] - home))) > 0.004); return off2.length ? off2.at(-1)[2] - samples[0][2] : 0; })(), coastFrames, jump, tiny, wrapper: L.v.playerWrapper.rotation.y, limbs: samples.some(([, c]) => Math.abs(c) > 0.01), end: Math.abs(off.at(-1)), path: off.map((v, i) => samples[i][3] + (+v.toFixed(3)) + "/" + samples[i][4] + "@" + samples[i][5]).slice(44, 80).join(" "), n: off.length, home, rest: (() => { L.v.resetCameraPose(); const t = cs(L.v.camera.position); return t; })() };
}, skin);
check("left after only hovering, it carries its turn on for a moment before coming home", s.coastFrames > 15, true);
check("and its arms and cape are told it is turning, on the way back too", s.limbs, true);
check("a drag turns a card as far as it turns the big render", Math.abs(s.rotateSpeed - 300 / s.bigH) < 0.02, true);
check("coming home at the big render's pace, not snapped in (over 1.5 s)", s.landMs > 1500, true);
check("the hover's turn goes on into the spring smoothly, without a lurch", s.jump < 0.05, true);
check("it settles without tiny swings at the end, facing front", [s.tiny, s.end < 0.005], [0, true]);

// ── hovered, left, hovered again ──
// The hover spin turns the model at 1 rad/s. Its speed was taken to be a
// tenth of that: leaving a card dropped the turn to a tenth, and hovering it
// again coasted on until it was that slow and then jumped to full speed.
const rh = await p.evaluate(async (skin) => {
  const box = document.createElement("div"); box.style.cssText = "position:fixed; left:200px; top:20px; width:150px; height:300px; z-index:9999;";
  document.body.appendChild(box);
  const holder = window.SkinCards.preview("data:image/png;base64," + skin, "default", 150, 300);
  box.appendChild(holder); await holder._ready;
  window.SkinCards.wireSpin(box, holder);
  box.dispatchEvent(new MouseEvent("mouseenter"));
  await new Promise(r => setTimeout(r, 1600));
  const L = holder._live;
  const vis = () => Math.atan2(L.v.camera.position.x, L.v.camera.position.z) - L.v.playerWrapper.rotation.y;
  const rows = []; let last = vis(), lastT = performance.now(), on = true, phase = "hover";
  const watch = () => { if (!on) return; const v = vis(), t = performance.now();
    rows.push({ phase, rate: Math.atan2(Math.sin(v - last), Math.cos(v - last)) / ((t - lastT) / 1000), t, hov: !!L.v.autoRotate });
    last = v; lastT = t; requestAnimationFrame(watch); };
  await new Promise(r => requestAnimationFrame(r)); last = vis(); lastT = performance.now(); watch();
  await new Promise(r => setTimeout(r, 400));
  phase = "left"; box.dispatchEvent(new MouseEvent("mouseleave"));
  await new Promise(r => setTimeout(r, 500));
  phase = "again"; const t0 = performance.now(); box.dispatchEvent(new MouseEvent("mouseenter"));
  await new Promise(r => setTimeout(r, 2500));
  on = false;
  const avg = (a) => a.reduce((x, y) => x + y, 0) / a.length;
  const hoverRate = avg(rows.filter(r => r.phase === "hover").slice(2).map(r => r.rate));
  const leftPeak = Math.max(...rows.filter(r => r.phase === "left").slice(1).map(r => Math.abs(r.rate)));
  const again = rows.filter(r => r.phase === "again");
  const takeover = again.find(r => r.hov);
  // How long the hover spin takes to get it up to (nearly) full speed: it
  // eases up over about half a second rather than jumping there. Timed, not
  // compared frame to frame: this renderer's frames are too uneven for that.
  const ti = again.indexOf(takeover);
  const full = again.slice(Math.max(0, ti)).find(r => Math.abs(r.rate) > 0.85 * Math.abs(hoverRate));
  const easeMs = takeover && full ? full.t - takeover.t : null;
  return { hoverRate, leftPeak, takeoverMs: takeover ? takeover.t - t0 : null, easeMs };
}, skin);
check("the hover spin turns it at about 1 rad/s", Math.abs(Math.abs(rh.hoverRate) - 1) < 0.15, true);
// Let go, it goes straight back to the front -- no floating on -- and at a
// pace, not thrown: the spring's pull is capped far out (PULL_REACH), where
// it used to reach 20 rad/s from half a turn away.
check("left, it heads back at a pace, not thrown (under 8 rad/s)", rh.leftPeak < 8, true);
// Caught swinging back at several rad/s, it has to be stopped first: half a
// second, where it used to coast on that way for two and a half.
check("hovered again, the hover spin takes it back within half a second, no long coast first", rh.takeoverMs !== null && rh.takeoverMs < 600, true);
check("and its speed eases up to the hover spin, without a jump (over 200 ms)", rh.easeMs !== null && rh.easeMs > 200, true);
check("no page errors", errs.filter(e => !/WebGL|context/i.test(e)), []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
