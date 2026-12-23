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
  v.loadSkin = (...a) => { loadedAt = travelled; return real(...a); };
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
check("the new skin goes on half way, its back to the viewer", r.loadedAt !== null && r.loadedAt > 9.2 && r.loadedAt < 10.3, true);
check("the arms and cape are told it is spinning", r.rates > 5, true);
check("no sparkles; the figure is not turned or scaled itself and ends facing front", [r.overlay, r.end], [false, [0, 1, 0]]);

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
  const watch = () => { if (!on) return; samples.push([vis(), L.spin.camRate || 0, L.freeRaf ? "c" : L.easing ? "e" : "-", +(L.velTheta || 0).toFixed(4), L.v.controls.target.toArray().map(v => +v.toFixed(2)).join(",")]); requestAnimationFrame(watch); };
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
  const step = seen.slice(1).map((t, i) => Math.atan2(Math.sin(t - seen[i]), Math.cos(t - seen[i])));
  let jump = 0; for (let i = 1; i < step.length; i++) jump = Math.max(jump, Math.abs(step[i] - step[i - 1]));
  // Swings past the front that peak tiny: the end it used to fuss over.
  let tiny = 0;
  for (let i = 1; i < off.length - 1; i++) {
    const peak = Math.abs(off[i]) >= Math.abs(off[i - 1]) && Math.abs(off[i]) >= Math.abs(off[i + 1]) && Math.abs(off[i]) > 0.0005;
    if (peak && Math.abs(off[i]) < 0.05 && off.slice(i + 1).some(o => Math.sign(o) !== Math.sign(off[i]) && Math.abs(o) > 0.0005)) tiny++;
  }
  return { rotateSpeed, bigH, landFrames: samples.filter(x => Math.abs(Math.atan2(Math.sin(x[0] - home), Math.cos(x[0] - home))) > 0.004).length, coastFrames, jump, tiny, wrapper: L.v.playerWrapper.rotation.y, limbs: samples.some(([, c]) => Math.abs(c) > 0.01), end: Math.abs(off.at(-1)), path: off.map((v, i) => samples[i][2] + (+v.toFixed(3)) + "/" + samples[i][3] + "@" + samples[i][4]).slice(44, 80).join(" "), n: off.length, home, rest: (() => { L.v.resetCameraPose(); const t = cs(L.v.camera.position); return t; })() };
}, skin);
check("left after only hovering, it carries its turn on for a moment before coming home", s.coastFrames > 15, true);
check("and its arms and cape are told it is turning, on the way back too", s.limbs, true);
check("a drag turns a card as far as it turns the big render", Math.abs(s.rotateSpeed - 300 / s.bigH) < 0.02, true);
check("coming home at the big render's pace, not snapped in (over 1.5 s)", s.landFrames > 90, true);
check("the hover's turn goes on into the spring smoothly, without a lurch", s.jump < 0.05, true);
check("it settles without tiny swings at the end, facing front", [s.tiny, s.end < 0.005], [0, true]);
check("no page errors", errs.filter(e => !/WebGL|context/i.test(e)), []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
