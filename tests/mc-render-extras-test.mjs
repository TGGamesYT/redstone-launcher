// The shadow and the name tag on a player render (frontend/mc-render-extras.js).
//
// Two things were reported and are checked here in a real WebGL render:
//
// - The tag swung left and right as the figure turned, even turning dead
//   level. It sat on the wrapper that turns, half a font pixel off-centre,
//   so that half pixel went round in a circle. The shadow did the same if
//   the figure tilted. Both are in the scene now, and neither moves.
// - The tag's text was soft. The face was drawn as type, anti-aliased, and
//   then skinview3d's FXAA ran over it. It is laid out from the game's glyph
//   bitmaps now and drawn after the anti-aliasing: on screen it is exactly
//   three colours, the page, the background and white.
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
const OUT = path.join(ROOT, "node_modules", ".cache", "mcextras-test");
fs.mkdirSync(OUT, { recursive: true });

let bad = 0;
const check = (what, got, want, note) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${note ? "  — " + note : ""}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

fs.writeFileSync(path.join(OUT, "page.html"), `<!doctype html><html><head><meta charset="utf-8">
<style>@font-face { font-family: 'Pixel'; src: url('${path.join(FE, "minecraft.ttf")}'); } body { margin: 0; background: rgb(90,122,154); }</style>
</head><body><canvas id="c"></canvas>
<script src="${path.join(FE, "skinview3d.bundle.js")}"></script>
<script src="${path.join(FE, "mc-render-extras.js")}"></script>
<script>
  const sk = document.createElement('canvas'); sk.width = 64; sk.height = 64;
  const g = sk.getContext('2d'); g.fillStyle = '#c69c6d'; g.fillRect(0, 0, 64, 64);
  window.viewer = new skinview3d.SkinViewer({ canvas: document.getElementById('c'), width: 372, height: 600, skin: sk.toDataURL() });
  window.extras = McRenderExtras.attach(viewer, { name: 'Wild illness', frame: true });
  viewer.zoom = 0.82 * extras.fit;
</script></body></html>`);

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox", "--use-gl=swiftshader", "--enable-unsafe-swiftshader"] });
const p = await b.newPage({ viewport: { width: 372, height: 600 } });
const errors = [];
p.on("pageerror", e => errors.push(e.message));
await p.goto("file://" + path.join(OUT, "page.html"));
await p.waitForTimeout(2000);

// Where the tag and the shadow are, in the world, at a few turns and tilts.
const where = await p.evaluate(() => {
  const V = viewer.camera.position.constructor;
  const out = [];
  for (const [y, x] of [[0, 0], [0.8, 0], [2.4, 0], [4, 0.1], [5.5, -0.15]]) {
    viewer.playerWrapper.rotation.set(x, y, 0);
    viewer.scene.updateMatrixWorld(true);
    extras.tagScene.updateMatrixWorld(true);
    const t = extras.tag.getWorldPosition(new V()), s = extras.shadow.getWorldPosition(new V());
    out.push([t.x, t.y, t.z, s.x, s.y, s.z].map(n => Math.round(n * 1000) / 1000));
  }
  viewer.playerWrapper.rotation.set(0, 0, 0);
  return out;
});
check("the name tag stays put however the figure turns or tilts",
  where.every(w => JSON.stringify(w.slice(0, 3)) === JSON.stringify(where[0].slice(0, 3))), true, JSON.stringify(where.map(w => w.slice(0, 3))));
check("and so does the shadow", where.every(w => JSON.stringify(w.slice(3)) === JSON.stringify(where[0].slice(3))), true);

// The renders turn by orbiting the camera, too. The tag's half-pixel offset
// belongs to its own camera-facing frame: placed in the world it went round
// the axis as the camera did, and the tag swung left and right. On screen its
// anchor must be on the figure's axis from every side.
const orbit = await p.evaluate(() => {
  const V = viewer.camera.position.constructor;
  const r = viewer.camera.position.length();
  const out = [];
  for (const a of [0, 0.7, 1.6, 2.9, 4.4]) {
    viewer.camera.position.set(r * Math.sin(a), 0, r * Math.cos(a));
    viewer.camera.lookAt(0, 0, 0);
    viewer.camera.updateMatrixWorld(true);
    extras.tagScene.updateMatrixWorld(true);
    const t = extras.tag.getWorldPosition(new V());
    const axis = new V(0, t.y, 0).project(viewer.camera), at = t.clone().project(viewer.camera);
    out.push(Math.round((at.x - axis.x) * 372 / 2 * 100) / 100);
  }
  return out;
});
check("orbiting the camera, the tag's anchor stays on the figure's axis (screen px off it)", orbit, [0, 0, 0, 0, 0]);

// The game's widths: "W" is 5 wide, "i" and "l" narrower, a space 4.
check("the tag is as wide as the game makes it", await p.evaluate(() => extras.tag.material.map.image.width - 1),
  // W6 i2 l3 d6 space4 i2 l3 l3 n6 e6 s6 s6
  53, "W i l d, a space, i l l n e s s: the game's own advances");

// Hard pixels on screen.
await p.waitForTimeout(300);
const shot = await p.screenshot({ clip: await p.evaluate(() => {
  // The tag's box on screen.
  const V = viewer.camera.position.constructor;
  viewer.camera.updateMatrixWorld(true);
  const t = extras.tag.getWorldPosition(new V()).project(viewer.camera);
  const x = (t.x + 1) / 2 * 372, y = (1 - t.y) / 2 * 600;
  return { x: Math.round(x - 140), y: Math.round(y - 35), width: 280, height: 60 };
}) });
fs.writeFileSync(path.join(OUT, "tag.png"), shot);
const shades = await p.evaluate(async (d) => {
  const img = new Image(); img.src = "data:image/png;base64," + d; await img.decode();
  const c = document.createElement("canvas"); c.width = img.width; c.height = img.height;
  const g = c.getContext("2d"); g.drawImage(img, 0, 0);
  const px = g.getImageData(0, 0, c.width, c.height).data;
  const s = new Set();
  for (let i = 0; i < px.length; i += 4) s.add(`${px[i]},${px[i + 1]},${px[i + 2]}`);
  return s.size;
}, shot.toString("base64"));
check("on screen the tag is three colours: page, background, white -- no soft edges", shades, 3);

// In another font: the launcher's face, drawn as text; "Sharp font" off
// smooths it, on makes every edge hard.
const faceTag = await p.evaluate(async () => {
  document.documentElement.style.setProperty("--text-font", "Arial");
  localStorage.setItem("launcherTheme", JSON.stringify({ sharpFont: false }));
  extras.setName("Wild illness");
  await new Promise(r => setTimeout(r, 300));
  const soft = { w: extras.tag.material.map.image.width, filter: extras.tag.material.map.magFilter };
  localStorage.setItem("launcherTheme", JSON.stringify({ sharpFont: true }));
  extras.setName("Wild illness");
  await new Promise(r => setTimeout(r, 300));
  const img = extras.tag.material.map.image;
  const d = img.getContext("2d").getImageData(0, 0, img.width, img.height).data;
  const alphas = new Set();
  for (let i = 3; i < d.length; i += 4) alphas.add(d[i]);
  return { soft, sharpFilter: extras.tag.material.map.magFilter, sharpAlphas: [...alphas].sort((a, b) => a - b) };
});
check("in another font the tag is that face, drawn as text and smoothed with Sharp font off",
  [faceTag.soft.w > 100, faceTag.soft.filter], [true, 1006]);
check("and with Sharp font on, hard: nearest filtering and only two alphas (background, text)",
  [faceTag.sharpFilter, faceTag.sharpAlphas], [1003, [64, 255]]);

check("no page errors", errors, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
