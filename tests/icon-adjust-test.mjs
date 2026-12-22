// The icon editor, round 112.
//
// - A rendered block can be lit three ways: Bright (every face at full
//   brightness), Game (the game's own shading), Dramatic (the sides fall
//   away). And it can stand on the ground with a shadow: Cast, a real one
//   from a light in the 3D render, or Soft, a round patch painted under it.
// - The cropper can put a colour under the icon, and the corner rounding
//   rounds that colour too; with one, the picture can be made smaller than
//   the square.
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

// Over http: three.js is a module the renderer imports, and a file:// page
// in this browser cannot import one.
const FE = new URL("../frontend/", import.meta.url).pathname;
const TYPES = { ".js": "text/javascript", ".mjs": "text/javascript", ".html": "text/html", ".css": "text/css", ".png": "image/png", ".json": "application/json" };
const server = http.createServer((q, r) => {
  const f = path.join(FE, decodeURIComponent(q.url.split("?")[0]));
  if (!f.startsWith(FE) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { "content-type": TYPES[path.extname(f)] || "application/octet-stream" });
  fs.createReadStream(f).pipe(r);
}).listen(0);
const PORT = server.address().port;

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium",
  args: ["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const p = await b.newPage({ viewport: { width: 1280, height: 900 } });
await p.addInitScript(STUB);
await p.addInitScript(() => { try { localStorage.removeItem("iconRenderLight"); } catch { } });
const errs = [];
p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(() => {
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  ipc.invoke = async (c, a) => {
    if (c === "icon:versionIcon") return { kind: "model", name: "test_cube", modelKind: "block", draw: window.__desc };
    if (c === "model:describe") return window.__desc;
    if (c === "model:states") return [];
    return real(c, a);
  };
});
await p.goto(`http://127.0.0.1:${PORT}/instances.html`, { waitUntil: "load" });
await p.waitForTimeout(500);
await p.evaluate(() => {
  const c = document.createElement("canvas"); c.width = c.height = 16;
  const x = c.getContext("2d"); x.fillStyle = "#b0b0b0"; x.fillRect(0, 0, 16, 16);
  const face = { texture: "#all", uv: [0, 0, 16, 16] };
  window.__desc = { kind: "elements", textures: { all: { url: c.toDataURL() } },
    elements: [{ from: [0, 0, 0], to: [16, 16, 16], faces: { north: face, south: face, east: face, west: face, up: face, down: face } }] };
  // A flat item: a 16x16 sword-ish diagonal.
  const s = document.createElement("canvas"); s.width = s.height = 16;
  const sx = s.getContext("2d"); sx.fillStyle = "#d0d0ff"; for (let i = 2; i < 14; i++) sx.fillRect(i, 15 - i, 2, 2);
  window.__item = { kind: "layers", layers: ["l0"], textures: { l0: { url: s.toDataURL() } } };
  const real = window.BlockRender.render;
  window.__renders = [];
  window.BlockRender.render = (d, o) => { window.__renders.push(o); return real(d, o); };
});

// Reads the adjust preview: box of solid pixels, box of everything, and
// how many semi-transparent dark (shadow) pixels there are.
const measure = () => p.evaluate(async () => {
  await new Promise(r => setTimeout(r, 900));
  const im = document.getElementById("ipAdjImg");
  await (im.decode ? im.decode().catch(() => { }) : null);
  const W = im.naturalWidth, H = im.naturalHeight;
  const c = document.createElement("canvas"); c.width = W; c.height = H;
  const x = c.getContext("2d"); x.drawImage(im, 0, 0);
  const d = x.getImageData(0, 0, W, H).data;
  const box = (ok) => { let a = W, b = H, e = -1, f = -1; for (let y = 0; y < H; y++) for (let xx = 0; xx < W; xx++) { const i = (y * W + xx) * 4; if (!ok(d, i)) continue; a = Math.min(a, xx); e = Math.max(e, xx); b = Math.min(b, y); f = Math.max(f, y); } return e < 0 ? null : { cx: (a + e + 1) / 2 / W, cy: (b + f + 1) / 2 / H }; };
  let shadow = 0;
  for (let i = 0; i < d.length; i += 4) if (d[i + 3] > 20 && d[i + 3] < 235 && d[i] < 40 && d[i + 1] < 40) shadow++;
  return { solid: box((d, i) => d[i + 3] >= 240), shadow };
});
const near = (a, b, tol) => Math.abs(a - b) <= tol;

// 1. Light defaults to halfway up, in front, on the left.
await p.evaluate(() => { try { localStorage.removeItem("iconRenderLight"); } catch { } window.IconPicker.__adjust({ desc: window.__desc, item: { id: "test:cube", kind: "block_test" } }, (u) => { window.__adjusted = u; }); });
await p.waitForTimeout(600);
check("the light starts halfway up, in front, on the left", await p.evaluate(() => document.getElementById("ipAdjLightLabel").textContent), "Halfway up, in front, left");

// 2. Kept in the middle with a cast shadow, and not when switched off.
await p.evaluate(() => { const s = document.getElementById("ipAdjShadow"); s.value = "70"; s.dispatchEvent(new Event("input")); });
let m = await measure();
check("with a cast shadow and Keep it in the middle on, the render's middle is the picture's", [m.shadow > 50, near(m.solid.cx, 0.5, 0.02), near(m.solid.cy, 0.5, 0.02)], [true, true, true]);
await p.evaluate(() => { const c = document.getElementById("ipAdjCentre"); c.checked = false; c.dispatchEvent(new Event("change")); });
m = await measure();
check("switched off, the shadow pushes it off the middle, as before", Math.hypot(m.solid.cx - 0.5, m.solid.cy - 0.5) > 0.04, true);
await p.evaluate(() => { const c = document.getElementById("ipAdjCentre"); c.checked = true; c.dispatchEvent(new Event("change")); });

// 3. Dragging the picture turns it -- the near side follows the mouse --
//    and it comes to rest on the 45s, with the framing held while it moves.
await p.waitForTimeout(800);
const st = await p.evaluate(() => { const r = document.getElementById("ipAdjStage").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await p.evaluate(() => { window.__halves = []; const real = window.BlockRender.render; window.BlockRender.render = (d, o) => real(d, o).then(u => { if (o.hold) window.__halves.push(window.BlockRender.frame().half); return u; }); });
await p.mouse.move(st.x, st.y); await p.mouse.down();
await p.mouse.move(st.x + 40, st.y, { steps: 4 });     // 20 degrees
check("dragging right turns it the way the mouse went (the angle goes down)", await p.evaluate(() => +document.getElementById("ipAdjYaw").value), -20);
await p.mouse.move(st.x + 86, st.y + 2, { steps: 4 });  // 43 degrees, 1 of tilt
check("near 45 it snaps to 45, and a hair of tilt to 0", await p.evaluate(() => [+document.getElementById("ipAdjYaw").value, +document.getElementById("ipAdjPitch").value]), [-45, 0]);
await p.mouse.move(st.x + 86, st.y + 60, { steps: 6 });
check("dragging down tilts it (the top towards you)", await p.evaluate(() => +document.getElementById("ipAdjPitch").value), -30);
await p.waitForTimeout(1500);
await p.mouse.up();
const halves = await p.evaluate(() => window.__halves);
check("while it is being dragged the framing never shrinks, so it does not breathe", [halves.length > 1, halves.every((h, i) => i === 0 || h >= halves[i - 1] - 1e-9)], [true, true]);
check("the number boxes show the angles", await p.evaluate(() => [document.getElementById("ipAdjYawNum").value, document.getElementById("ipAdjPitchNum").value]), ["-45", "-30"]);
await p.evaluate(() => { const n = document.getElementById("ipAdjYawNum"); n.value = "43"; n.dispatchEvent(new Event("change")); });
check("a typed angle is taken exactly, not snapped", await p.evaluate(() => +document.getElementById("ipAdjYaw").value), 43);
check("the sliders have no tick list under them", await p.evaluate(() => [document.getElementById("ipAdjYaw").getAttribute("list"), document.getElementById("ipAdjPitch").getAttribute("list")]), [null, null]);

// 4. A burst of slider steps is not a burst of renders, and the last one wins.
await p.waitForTimeout(1500);
const burst = await p.evaluate(async () => {
  window.__renders.length = 0;
  const yaw = document.getElementById("ipAdjYaw");
  // Back to back, the way slider events pile up while a render is going.
  for (let i = 1; i <= 12; i++) { yaw.value = String(i * 6 + 1); yaw.dispatchEvent(new Event("input")); }
  yaw.dispatchEvent(new Event("change"));
  await new Promise(r => setTimeout(r, 3000));
  const last = window.__renders[window.__renders.length - 1];
  return { n: window.__renders.length, lastYaw: last.rotY, lastQuick: last.quick, roughFirst: window.__renders[0].quick };
});
check("twelve quick steps draw twice (the first, then where it stopped), not twelve", burst.n, 2);
check("roughly while moving, in full for where it stopped", [burst.roughFirst, burst.lastYaw, burst.lastQuick], [true, 73, false]);
await p.evaluate(() => document.getElementById("ipAdjCancel").click());
await p.waitForTimeout(400);

// 5. A flat item casts a shadow too.
await p.evaluate(() => window.IconPicker.__adjust({ desc: window.__item, item: { id: "test:sword", kind: "item" } }, () => { }));
await p.waitForTimeout(400);
await p.evaluate(() => { const b = document.querySelector('#ipAdjShadowKind [data-kind="cast"]'); b.click(); const s = document.getElementById("ipAdjShadow"); s.value = "70"; s.dispatchEvent(new Event("input")); });
m = await measure();
check("a flat item has a cast shadow (a pane's), and the sun is offered for it", [m.shadow > 30, await p.evaluate(() => !document.getElementById("ipAdjLightWrap").classList.contains("off"))], [true, true]);
await p.evaluate(() => document.getElementById("ipAdjCancel").click());
await p.waitForTimeout(400);

// 6. Framing: zooming out with nothing behind it, and the middles to snap to.
await p.evaluate(() => {
  // A solid square in the upper left, a faint shadow down to the right.
  const c = document.createElement("canvas"); c.width = c.height = 256;
  const x = c.getContext("2d");
  x.fillStyle = "rgba(0,0,0,0.5)"; x.fillRect(60, 60, 140, 140);
  x.fillStyle = "#c33"; x.fillRect(20, 20, 100, 100);
  window.IconPicker.__crop(c.toDataURL(), (u) => { window.__cropped = u; });
});
await p.waitForTimeout(600);
check("a picture with nothing behind it can still be zoomed out", await p.evaluate(() => +document.getElementById("ipCropZoom").min <= 30), true);
const stage = await p.evaluate(() => { const r = document.getElementById("ipCropStage").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2, k: 256 / r.width }; });
// The solid square's middle is (70,70); dragging the picture by (58,58)
// canvas pixels would put it at the square's middle. Stop 4 short.
const drag = async (dx, dy) => {
  await p.mouse.move(stage.x, stage.y); await p.mouse.down();
  await p.mouse.move(stage.x + dx / stage.k, stage.y + dy / stage.k, { steps: 5 });
  await p.mouse.up();
};
await drag(54, 54);
const centreOf = () => p.evaluate(() => {
  const cv = document.getElementById("ipCropCv"); const d = cv.getContext("2d").getImageData(0, 0, 256, 256).data;
  let a = 256, b = 256, e = -1, f = -1;
  for (let y = 0; y < 256; y++) for (let x = 0; x < 256; x++) { const i = (y * 256 + x) * 4; if (d[i + 3] > 240 && d[i] > 150) { a = Math.min(a, x); e = Math.max(e, x); b = Math.min(b, y); f = Math.max(f, y); } }
  return [(a + e + 1) / 2, (b + f + 1) / 2];
});
check("dragged near it, the render's own middle snaps to the square's", await centreOf(), [128, 128]);
await p.evaluate(() => document.getElementById("ipCropCancel").click());
await p.waitForTimeout(400);

// 7. This version's icon goes through Adjust, like any other render.
await p.evaluate(() => window.IconPicker.open({ version: "1.21", onPick: () => { } }));
await p.waitForTimeout(2500);
await p.evaluate(() => { const c = [...document.querySelectorAll("#ipVersion .ip-cell")].find(x => /1\.21 icon/.test(x.title)); c && c.click(); });
await p.waitForTimeout(1200);
check("clicking This version's icon opens Adjust", await p.evaluate(() => !!document.querySelector(".ip-adjust")), true);

check("no page errors", errs, []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
