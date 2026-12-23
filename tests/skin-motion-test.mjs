// The skins page: picking a skin gives the render a short turn with
// sparkles, the new skin on by the time it comes back round; and a small skin
// card settles home with a little overshoot, not a wiggle -- also when it was
// only hovered, with its limbs reacting on the way back.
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
const r = await p.evaluate(async () => {
  const v = window.skinViewer, w = v.playerWrapper;
  const real = v.loadSkin.bind(v);
  let loadedAt = null, maxTurn = 0, minScale = 1, overlay = false;
  v.loadSkin = (...a) => { loadedAt = w.rotation.y; return real(...a); };
  let on = true;
  const watch = () => { if (!on) return; maxTurn = Math.max(maxTurn, Math.abs(w.rotation.y)); minScale = Math.min(minScale, w.scale.x); if ([...document.body.children].some(c => c.tagName === "CANVAS" && c.style.position === "fixed")) overlay = true; requestAnimationFrame(watch); };
  watch();
  const c = document.createElement("canvas"); c.width = c.height = 64; const x = c.getContext("2d"); x.fillStyle = "#3a6"; x.fillRect(0, 0, 64, 64);
  selectSkin({ id: "s2", base64: c.toDataURL().split(",")[1], variant: "classic", name: "Green" });
  await new Promise(res => setTimeout(res, 1300));
  on = false;
  return { loadedAt, maxTurn, minScale, overlay, end: [w.rotation.y, w.scale.x], overlayGone: ![...document.body.children].some(c => c.tagName === "CANVAS" && c.style.position === "fixed") };
});
check("picking a skin: a short turn (not a full spin) with a dip in size", [r.maxTurn > 1 && r.maxTurn < 2.5, r.minScale < 0.97 && r.minScale > 0.85], [true, true]);
check("the new skin goes on in the middle of the turn, turned away", r.loadedAt !== null && Math.abs(r.loadedAt) > 1, true);
check("with sparkles over it, gone afterwards, and the render back as it was", [r.overlay, r.overlayGone, r.end], [true, true, [0, 1]]);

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
  const cs = (q) => Math.atan2(q.x, q.z);
  const home = L.home ? L.home.theta : 0;
  const samples = [];
  let on = true;
  const watch = () => { if (!on) return; samples.push([cs(L.v.camera.position), L.spin.camRate || 0, L.freeRaf ? "c" : L.easing ? "e" : "-", +(L.velTheta || 0).toFixed(4), L.v.controls.target.toArray().map(v => +v.toFixed(2)).join(",")]); requestAnimationFrame(watch); };
  box.dispatchEvent(new MouseEvent("mouseleave"));
  watch();
  await new Promise(res => setTimeout(res, 4000));
  on = false;
  const off = samples.map(([t]) => Math.atan2(Math.sin(t - home), Math.cos(t - home)));
  // Coasting: still turning the hover's way for a while after it is left.
  const coastFrames = (() => { let n = 0; for (let i = 1; i < 25 && i < off.length; i++) if (Math.abs(off[i] - off[i - 1]) > 1e-5) n++; return n; })();
  // Crossings of home on the way back: each is a swing past it.
  let crossings = 0; for (let i = 1; i < off.length; i++) if (Math.sign(off[i]) !== Math.sign(off[i - 1]) && Math.abs(off[i]) > 0.003) crossings++;
  return { coastFrames, crossings, limbs: samples.some(([, c]) => Math.abs(c) > 0.01), end: Math.abs(off.at(-1)), path: off.map((v, i) => samples[i][2] + (+v.toFixed(3)) + "/" + samples[i][3] + "@" + samples[i][4]).slice(44, 80).join(" "), n: off.length, home, rest: (() => { L.v.resetCameraPose(); const t = cs(L.v.camera.position); return t; })() };
}, skin);
check("left after only hovering, it carries its turn on for a moment before coming home", s.coastFrames > 15, true);
check("and its arms and cape are told it is turning, on the way back too", s.limbs, true);
check("it settles with at most one swing past the front, not a wiggle", [s.crossings <= 1, s.end < 0.01], [true, true]);
check("no page errors", errs.filter(e => !/WebGL|context/i.test(e)), []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
