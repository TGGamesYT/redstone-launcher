// The icon editor's lighting and backdrop.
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
await p.goto(`http://127.0.0.1:${PORT}/instances.html`, { waitUntil: "load" });
await p.waitForTimeout(500);

// A plain grey cube.
await p.evaluate(() => {
  const c = document.createElement("canvas"); c.width = c.height = 16;
  const x = c.getContext("2d"); x.fillStyle = "#b0b0b0"; x.fillRect(0, 0, 16, 16);
  const url = c.toDataURL();
  const face = { texture: "#all", uv: [0, 0, 16, 16] };
  window.__desc = { kind: "elements", textures: { all: { url } },
    elements: [{ from: [0, 0, 0], to: [16, 16, 16], faces: { north: face, south: face, east: face, west: face, up: face, down: face } }] };
  window.IconPicker.__adjust({ desc: window.__desc, item: { id: "test:cube", kind: "block_test" } }, (u) => { window.__adjusted = u; });
});

// What is in the render: the distinct brightnesses of its faces, the
// bottom of the cube and what is under it.
const look = () => p.evaluate(async () => {
  await new Promise(r => setTimeout(r, 700));
  const im = document.getElementById("ipAdjImg");
  await (im.decode ? im.decode().catch(() => { }) : null);
  const c = document.createElement("canvas"); c.width = im.naturalWidth; c.height = im.naturalHeight;
  const x = c.getContext("2d"); x.drawImage(im, 0, 0);
  const d = x.getImageData(0, 0, c.width, c.height).data;
  const levels = new Map();
  let solidBottom = -1, shadowPx = 0;
  for (let y = 0; y < c.height; y++) for (let xx = 0; xx < c.width; xx++) {
    const i = (y * c.width + xx) * 4;
    if (d[i + 3] > 250) {
      const g = Math.round(d[i] / 8) * 8;
      levels.set(g, (levels.get(g) || 0) + 1);
      if (y > solidBottom) solidBottom = y;
    }
  }
  for (let y = 0; y < c.height; y++) for (let xx = 0; xx < c.width; xx++) {
    const i = (y * c.width + xx) * 4;
    if (y > solidBottom && d[i + 3] > 10 && d[i] < 30 && d[i + 1] < 30 && d[i + 2] < 30) shadowPx++;
  }
  // The faces, not the edge pixels: levels covering at least 3% of it.
  const total = [...levels.values()].reduce((a, n) => a + n, 0);
  const faces = [...levels.entries()].filter(([, n]) => n > total * 0.03).map(([g]) => g).sort((a, b) => b - a);
  return { faces, bottom: solidBottom / c.height, shadowPx, size: c.height };
});
const press = (light) => p.evaluate((l) => document.querySelector(`#ipAdjLight button[data-light="${l}"]`).click(), light);

const game = await look();
check("it opens on the game's lighting, with no shadow",
  [await p.$eval("#ipAdjLight .on", e => e.dataset.light), await p.$eval("#ipAdjShadowLabel", e => e.textContent)], ["game", "None"]);
check("which shades the cube's three faces differently", game.faces.length >= 2 && game.faces[0] - game.faces[game.faces.length - 1] >= 24, true);
await press("flat");
const flat = await look();
check("Bright: every face the same, at the texture's own colour", [flat.faces.length, Math.abs(flat.faces[0] - 0xb0) <= 8], [1, true]);
await press("strong");
const strong = await look();
check("Dramatic: the shaded faces darker than the game makes them",
  strong.faces[strong.faces.length - 1] < game.faces[game.faces.length - 1] - 16, true);
check("no shadow until one is asked for", [game.shadowPx, strong.shadowPx], [0, 0]);

// The shade a shadow leaves: dark, part see-through, and how much of it
// there is on either side of the middle.
const shade = () => p.evaluate(async () => {
  await new Promise(r => setTimeout(r, 900));
  const im = document.getElementById("ipAdjImg");
  const c = document.createElement("canvas"); c.width = im.naturalWidth; c.height = im.naturalHeight;
  const x = c.getContext("2d"); x.drawImage(im, 0, 0);
  const d = x.getImageData(0, 0, c.width, c.height).data;
  let n = 0, right = 0, edge = 0;
  for (let y = 0; y < c.height; y++) for (let xx = 0; xx < c.width; xx++) {
    const i = (y * c.width + xx) * 4;
    if (d[i + 3] > 10 && d[i + 3] < 250 && d[i] < 30 && d[i + 1] < 30 && d[i + 2] < 30) { n++; if (xx > c.width / 2) right++; }
    if ((y === c.height - 1 || xx === c.width - 1 || xx === 0) && d[i + 3] > 8) edge++;
  }
  return { n, rightShare: n ? right / n : 0, edge };
});
check("the shadow is Cast unless Soft is picked", await p.$eval("#ipAdjShadowKind .on", e => e.dataset.kind), "cast");
await p.evaluate(() => { const s = document.getElementById("ipAdjShadow"); s.value = "80"; s.dispatchEvent(new Event("input")); });
const cast = await shade();
check("Cast: a real shadow on the ground, thrown off to the side by the light, and framed in whole",
  [cast.n > 300, cast.rightShare > 0.7, cast.edge, await p.$eval("#ipAdjShadowLabel", e => e.textContent)], [true, true, 0, "80%"]);
await p.evaluate(() => document.querySelector('#ipAdjShadowKind button[data-kind="soft"]').click());
const shad = await look();
check("Soft: a round patch under it, with the cube lifted to stand on it",
  [shad.shadowPx > 200, shad.bottom < game.bottom - 0.04], [true, true]);
// Not carried over to the next icon: each starts from the defaults (or, made
// again, from how it was made -- icon-steps-test.mjs).
check("and the choice is not saved for every later icon", await p.evaluate(() => localStorage.getItem("iconRenderLight")), null);
check("the sun only matters to a cast shadow", await p.$eval("#ipAdjLightWrap", e => e.classList.contains("off")), true);

// ── Where the light comes from ──
await p.evaluate(() => document.querySelector('#ipAdjShadowKind button[data-kind="cast"]').click());
await press("game");
const drag = async (fx, fy) => {
  const r = await p.$eval("#ipAdjLightPad", e => { const b2 = e.getBoundingClientRect(); return { x: b2.x, y: b2.y, w: b2.width, h: b2.height }; });
  await p.mouse.move(r.x + r.w / 2, r.y + r.h / 2);
  await p.mouse.down();
  await p.mouse.move(r.x + r.w * fx, r.y + r.h * fy, { steps: 4 });
  await p.mouse.up();
};
check("with a cast shadow the sun can be moved", await p.$eval("#ipAdjLightWrap", e => e.classList.contains("off")), false);
await drag(0.1, 0.5);           // low, on the left
const left = await shade();
const leftFaces = await look();
check("a low sun on the left throws the shadow out to the right, and says where it is",
  [left.rightShare > 0.65, await p.$eval("#ipAdjLightLabel", e => e.textContent)], [true, "Low, left"]);
await drag(0.9, 0.5);           // low, on the right
const right = await shade();
const rightFaces = await look();
check("moved to the right, the shadow goes to the left", right.rightShare < 0.35, true);
check("and the faces are lit by it: the side that faced the light goes dark when it moves across",
  JSON.stringify(leftFaces.faces) !== JSON.stringify(rightFaces.faces), true);
await p.click("#ipAdjCancel");
await p.waitForTimeout(300);
await p.evaluate(() => window.IconPicker.__adjust({ desc: window.__desc, item: { id: "test:cube", kind: "block_test" } }, () => { }));
await p.waitForTimeout(500);
check("the next icon starts from the defaults again: game light, no shadow, the sun halfway up in front on the left",
  await p.evaluate(() => [document.querySelector("#ipAdjLight .on").dataset.light, document.getElementById("ipAdjShadow").value, document.getElementById("ipAdjLightLabel").textContent]),
  ["game", "0", "Halfway up, in front, left"]);
await p.click("#ipAdjCancel");
await p.waitForTimeout(300);

// ── The cropper's background ──
await p.evaluate(() => {
  const c = document.createElement("canvas"); c.width = c.height = 64;
  const x = c.getContext("2d"); x.fillStyle = "#00ff00"; x.fillRect(16, 16, 32, 32);
  window.IconPicker.__crop(c.toDataURL(), (u) => { window.__cropped = u; });
});
await p.waitForTimeout(400);
const px = (pts) => p.evaluate((pts) => {
  const cv = document.getElementById("ipCropCv");
  const x = cv.getContext("2d");
  return pts.map(([a, b2]) => [...x.getImageData(a, b2, 1, 1).data]);
}, pts);
check("a cut-out picture starts with no background, square",
  [await px([[128, 4]]), await p.$eval("#ipCropRoundLabel", e => e.textContent), await p.$eval("#ipCropBack button.on", e => e.title)],
  [[[0, 0, 0, 0]], "Square", "None"]);
await p.evaluate(() => [...document.querySelectorAll("#ipCropBack button")].find(b => b.title === "White").click());
await p.waitForTimeout(100);
const [edge, corner] = await px([[128, 4], [1, 1]]);
check("a colour fills the square under it, and brings some rounding, which rounds the colour",
  [edge, corner[3], await p.$eval("#ipCropRoundLabel", e => e.textContent)], [[255, 255, 255, 255], 0, "22%"]);
check("with a colour, the picture can be made smaller than the square", await p.$eval("#ipCropZoom", e => e.min), "30");
await p.evaluate(() => { const r = document.getElementById("ipCropRound"); r.value = "50"; r.dispatchEvent(new Event("input")); });
const [edge2, corner2, side] = await px([[128, 4], [20, 20], [2, 128]]);
check("a circle rounds the colour into a circle", [edge2[3], corner2[3], side[3]], [255, 0, 255]);
await p.evaluate(() => [...document.querySelectorAll("#ipCropBack button")].find(b => b.title === "None").click());
check("None takes the colour away again", await px([[128, 4]]), [[0, 0, 0, 0]]);
await p.evaluate(() => [...document.querySelectorAll("#ipCropBack button")].find(b => b.title === "Black").click());
await p.click("#ipCropOk");
await p.waitForTimeout(300);
check("what comes out has the colour in it", await p.evaluate(async () => {
  const im = new Image(); im.src = window.__cropped; await im.decode();
  const c = document.createElement("canvas"); c.width = c.height = 256; const x = c.getContext("2d"); x.drawImage(im, 0, 0);
  return [...x.getImageData(128, 4, 1, 1).data];
}), [0, 0, 0, 255]);

check("nothing thrown", errs, []);
await b.close();
server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
