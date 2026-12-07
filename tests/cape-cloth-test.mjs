// The cape as cloth (frontend/cape-cloth.js), in a real WebGL render.
//
//   - It hangs where the game hangs it, its top edge right under the head.
//   - The top three rows (the shoulders) do not collide with the head: they
//     sit as close to it as the game's cape does, pushing them out sent them
//     round the wrong side of the head and they stuck there, and gravity
//     brings them back down anyway. Everything below them does collide:
//     flung up and over the head, sideways and up and down, none of it goes
//     into the head, and nothing is left there once it settles.
//   - A spin throws it out behind; an up-and-down orbit swings it too (the
//     turn is measured from the camera, not only the sideways spin rate).
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
const OUT = path.join(ROOT, "node_modules", ".cache", "cape-cloth-test");
fs.mkdirSync(OUT, { recursive: true });

let bad = 0;
const check = (what, ok, note) => {
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${note ? "  — " + note : ""}`);
};

fs.writeFileSync(path.join(OUT, "page.html"), `<!doctype html><html><head><meta charset="utf-8"><style>body{margin:0}</style></head><body><canvas id="c"></canvas>
<script src="${path.join(FE, "skinview3d.bundle.js")}"></script>
<script src="${path.join(FE, "skin-animations.js")}"></script>
<script src="${path.join(FE, "cape-cloth.js")}"></script>
<script>
  const sk = document.createElement('canvas'); sk.width = 64; sk.height = 64;
  const g = sk.getContext('2d'); g.fillStyle = '#c69c6d'; g.fillRect(0, 0, 64, 64);
  const cp = document.createElement('canvas'); cp.width = 64; cp.height = 32;
  const c = cp.getContext('2d'); c.fillStyle = '#aa2222'; c.fillRect(0, 0, 64, 32);
  window.viewer = new skinview3d.SkinViewer({ canvas: document.getElementById('c'), width: 400, height: 500, skin: sk.toDataURL(), cape: cp.toDataURL() });
  viewer.animation = SkinAnimations.withSpin(null);
</script></body></html>`);

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox", "--use-gl=swiftshader", "--enable-unsafe-swiftshader"] });
const p = await b.newPage({ viewport: { width: 400, height: 500 } });
const errors = [];
p.on("pageerror", e => errors.push(e.message));
await p.goto("file://" + path.join(OUT, "page.html"));
await p.waitForTimeout(1500);

// How far into the head the deepest point of the drawn cape is, in pixels,
// in the head's own coordinates (where it is the box +-4).
const inHead = () => p.evaluate(() => {
  const head = viewer.playerObject.skin.head.innerLayer, c = viewer.playerObject.cape._cloth.mesh;
  viewer.scene.updateMatrixWorld(true);
  const M = head.matrixWorld.constructor, V = viewer.camera.position.constructor;
  const toHead = new M().copy(head.matrixWorld).invert();
  const pos = c.geometry.getAttribute('position'); const v = new V(); let worst = 0;
  for (let i = 0; i < pos.count; i++) {
    // The shoulder rows hang within 4px of where the top edge is pinned
    // (the group's x axis): those are allowed to touch the head.
    const gy = pos.getY(i), gz = pos.getZ(i) - 0.75;
    if (Math.hypot(gy, gz) < 4.6) continue;
    v.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(c.matrixWorld).applyMatrix4(toHead);
    worst = Math.max(worst, Math.min(4 - Math.abs(v.x), 4 - Math.abs(v.y), 4 - Math.abs(v.z)));
  }
  return +worst.toFixed(2);
});
// How far the bottom of the cape is behind the back, in the body's frame.
const behind = () => p.evaluate(() => {
  const cape = viewer.playerObject.cape, c = cape._cloth.mesh, pos = c.geometry.getAttribute('position');
  const V = viewer.camera.position.constructor, v = new V(); let lo = null;
  for (let i = 0; i < pos.count; i++) { v.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(c.matrix).applyMatrix4(cape.matrix); if (!lo || v.y < lo.y) lo = v.clone(); }
  return -lo.z;
});

check("it is cloth: the box is hidden and a sheet drawn instead",
  await p.evaluate(() => !!viewer.playerObject.cape._cloth && !viewer.playerObject.cape.cape.visible));
check("it hangs where the game hangs it: the top edge on the shoulder line",
  await p.evaluate(() => { const pos = viewer.playerObject.cape._cloth.mesh.geometry.getAttribute('position'); let top = -Infinity; for (let i = 0; i < pos.count; i++) top = Math.max(top, pos.getY(i)); return top > -0.2 && top < 0.6; }));
check("at rest, nothing below the shoulders is inside the head", (await inHead()) === 0, `${await inHead()}px`);
const rest = await behind();

// Flung up and over the head, every way at once.
await p.evaluate(() => {
  const r = viewer.camera.position.length(); let t = 0;
  window.__swing = setInterval(() => {
    t += 1 / 60;
    const phi = Math.PI / 2 - 1.3 * Math.sin(t * 9);
    viewer.camera.position.set(0, r * Math.cos(phi), -r * Math.sin(phi));
    viewer.playerWrapper.rotation.y = 0.8 * Math.sin(t * 5);
    viewer.controls.update();
  }, 1000 / 60);
});
let deepest = 0, furthest = rest;
for (let i = 0; i < 25; i++) {
  await p.waitForTimeout(60);
  deepest = Math.max(deepest, await inHead());
  furthest = Math.max(furthest, await behind());
}
await p.evaluate(() => clearInterval(window.__swing));
check("flung up and over the head, nothing below the shoulders goes into the head", deepest === 0, `${deepest}px deep at worst`);
check("an up-and-down orbit swings it away from the back", furthest > rest + 4, `${rest.toFixed(1)}px behind at rest, ${furthest.toFixed(1)}px at most`);
await p.waitForTimeout(2000);
check("and once it has settled, nothing is left inside the head", (await inHead()) === 0, `${await inHead()}px`);

// A fast spin throws it out behind.
await p.evaluate(() => { window.__spin = setInterval(() => { viewer.playerWrapper.rotation.y += 6 / 60; SkinAnimations.setSpin(6); }, 1000 / 60); });
await p.waitForTimeout(1000);
const spun = await behind();
await p.evaluate(() => clearInterval(window.__spin));
check("a fast spin throws it out behind", spun > rest + 8, `${spun.toFixed(1)}px behind`);
await p.waitForTimeout(2500);
check("and it comes to rest afterwards", await p.evaluate(() => viewer.playerObject.cape._cloth.rested));

check("no page errors", errors.length === 0, errors.join("; "));
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
