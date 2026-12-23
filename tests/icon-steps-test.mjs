// The icon editor's three steps, and editing the icon an instance has.
//
// - An earlier step is a way back: from Frame to Adjust (as it was left) or
//   to Choose, and from Adjust to Choose. There was no going back at all.
// - The instance's current icon is offered first under This version, and
//   opens on whatever made it -- the model and its render settings, the
//   framing -- which is kept when an icon is picked.
// - A flat item can be drawn solid, the way the game draws one in the hand
//   or on the ground; the shadow's edge goes from sharp to soft; and the
//   light can be typed as two angles.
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
const server = http.createServer((q, r) => {
  const f = path.join(FE, decodeURIComponent(q.url.split("?")[0]));
  if (!f.startsWith(FE) || !fs.existsSync(f) || fs.statSync(f).isDirectory()) { r.writeHead(404); return r.end(); }
  r.writeHead(200, { "content-type": { ".js": "text/javascript", ".html": "text/html", ".css": "text/css" }[path.extname(f)] || "application/octet-stream" });
  fs.createReadStream(f).pipe(r);
}).listen(0);
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium",
  args: ["--no-sandbox", "--use-gl=angle", "--use-angle=swiftshader", "--enable-unsafe-swiftshader", "--ignore-gpu-blocklist"] });
const p = await b.newPage({ viewport: { width: 1280, height: 900 } });
await p.addInitScript(STUB);
const errs = []; p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(() => {
  const c = document.createElement("canvas"); c.width = c.height = 16;
  const x = c.getContext("2d"); x.fillStyle = "#4a8"; x.fillRect(0, 0, 16, 16);
  const face = { texture: "#all", uv: [0, 0, 16, 16] };
  window.__cube = { kind: "elements", textures: { all: { url: c.toDataURL() } },
    elements: [{ from: [0, 0, 0], to: [16, 16, 16], faces: { north: face, south: face, east: face, west: face, up: face, down: face } }] };
  window.__icon = c.toDataURL();
  const ipc = require("electron").ipcRenderer; const real = ipc.invoke;
  ipc.invoke = async (ch, a) => {
    if (ch === "get-profile-by-id") return { id: 7, name: "Test", version: "26.4.1", icon: window.__icon };
    if (ch === "model:describe") { (window.__described = window.__described || []).push(a); return window.__cube; }
    if (ch === "model:states") return [];
    if (ch === "icon:projectIcons") return { icons: [] };
    return real(ch, a);
  };
});
await p.goto(`http://127.0.0.1:${server.address().port}/instances.html`, { waitUntil: "load" });
await p.waitForTimeout(600);
await p.evaluate(() => {
  const real = window.BlockRender.render;
  window.__renders = [];
  window.BlockRender.render = (d, o) => { window.__renders.push({ kind: d && d.kind, extruded: !!(d && d.extruded), o }); return real(d, o); };
});
const visible = (sel) => p.evaluate((s) => { const e = document.querySelector(s); return !!e && e.isConnected && getComputedStyle(e.closest(".modal-overlay")).display !== "none"; }, sel);

// ── the current icon, and the recipe it was made with ──
// What the picker would have saved: the same key it files recipes under.
await p.evaluate(() => {
  const str = window.__icon; let h = 0x811c9dc5;
  for (let i = 0; i < str.length; i++) { h ^= str.charCodeAt(i); h = Math.imul(h, 0x01000193); }
  const key = str.length + ":" + (h >>> 0).toString(16);
  localStorage.setItem("iconRecipes", JSON.stringify({ [key]: {
    v: 1, kind: "model", item: { id: "test:cube", kind: "block" }, state: "", overrides: false, variant: null,
    adjust: { yaw: 30, pitch: -10, size: 1, light: "strong", shadow: 60, kind: "cast", sun: { x: 0.5, y: 0 }, centre: true, blur: 60, solid: false, off: [] },
    crop: { zoom: 1.5, ox: 10, oy: -5, round: 20, backdrop: "#ffffff" }, at: 1 } }));
  window.__picked = [];
  window.IconPicker.open({ instanceId: 7, version: "26.4.1", onPick: (d) => window.__picked.push(d) });
});
await p.waitForTimeout(1200);
const cells = await p.evaluate(() => [...document.querySelectorAll("#ipVersion .ip-cell")].map(c => c.title));
check("the instance's current icon is first under This version", cells[0], "Current icon (edit it)");
check("and there is no separate This project section", await p.evaluate(() => !!document.querySelector("#ipProjectWrap")), false);
check("its pencil is on its corner, and not cut off by the cell's rounding", await p.evaluate(() => {
  const c = document.querySelector("#ipVersion .ip-cell.ip-current");
  const a = getComputedStyle(c, "::after");
  return [getComputedStyle(c).overflow, parseFloat(a.right) < 0, parseFloat(a.bottom) < 0, getComputedStyle(c.querySelector("img")).borderRadius === getComputedStyle(c).borderRadius];
}), ["visible", true, true, true]);
// A click off the dialog does not close it: there is the X for that.
// On the backdrop itself -- the sidebar sits over the left edge.
check("there is backdrop to the right of the picker", await p.evaluate(() => { const e = document.elementFromPoint(1265, 450); return !!e && e.classList.contains("modal-overlay") && !!e.querySelector(".ip-pick"); }), true);
await p.mouse.click(1265, 450);
await p.waitForTimeout(1200);              // longer than its closing fade
check("clicking off the picker does not close it", await p.evaluate(() => !!document.querySelector(".ip-pick")), true);
// The bar of section buttons: each lands its section just below the bar.
// With enough below it to scroll, as an instance with mods and packs has.
await p.evaluate(() => {
  const g = document.getElementById("ipEditions");
  for (let i = 0; i < 160; i++) { const c = document.createElement("div"); c.className = "ip-cell"; g.appendChild(c); }
});
for (const name of ["Presets", "This version", "Editions"]) {
  const gap = await p.evaluate(async (name) => {
    const bar = document.getElementById("ipJump");
    [...bar.querySelectorAll("button")].find(x => x.textContent === name).click();
    await new Promise(r => setTimeout(r, 900));
    const sec = [...document.querySelectorAll(".ipx-sec")].find(x => x.dataset.name === name);
    const scroller = document.querySelector(".ip-scroll");
    const max = scroller.scrollHeight - scroller.clientHeight;
    // A section near the end cannot be scrolled all the way up: then it is
    // only asked to be below the bar.
    return { gap: Math.round(sec.getBoundingClientRect().top - bar.getBoundingClientRect().bottom), atEnd: scroller.scrollTop >= max - 1 };
  }, name);
  check(`the ${name} button puts ${name} just below the bar of buttons, not under it`, gap.gap >= 0 && (gap.atEnd || gap.gap <= 12), true);
}
await p.evaluate(() => document.querySelector("#ipVersion .ip-cell").click());
await p.waitForTimeout(1500);
check("clicking it opens the model it was made from, in Adjust", await visible("#ipAdjYaw"), true);
check("with the settings it was made with", await p.evaluate(() => [+document.getElementById("ipAdjYaw").value, +document.getElementById("ipAdjPitch").value, +document.getElementById("ipAdjBlur").value, document.querySelector("#ipAdjLight button.on").dataset.light]), [30, -10, 60, "strong"]);
check("the sun where it was: to the right", await p.evaluate(() => document.getElementById("ipAdjSunAround").value), "90");

await p.evaluate(() => document.getElementById("ipAdjOk").click());
await p.waitForTimeout(1200);
check("Continue frames it, with the framing it had", await p.evaluate(() => [+document.getElementById("ipCropZoom").value, +document.getElementById("ipCropRound").value]), [150, 20]);
check("Adjust is a step you can go back to", await p.evaluate(() => [...document.querySelectorAll(".ip-crop .ipx-steps li.go")].map(l => l.textContent.trim())), ["checkChoose", "checkAdjust"]);

// Back to Adjust: as it was left.
await p.evaluate(() => [...document.querySelectorAll(".ip-crop .ipx-steps li.go")][1].click());
await p.waitForTimeout(800);
check("going back from Frame to Adjust brings Adjust back as it was left", [await visible("#ipAdjYaw"), await p.evaluate(() => +document.getElementById("ipAdjYaw").value), await p.evaluate(() => !!document.querySelector(".ip-crop"))], [true, 30, false]);
await p.evaluate(() => { const n = document.getElementById("ipAdjYawNum"); n.value = "45"; n.dispatchEvent(new Event("change")); });
await p.waitForTimeout(800);
await p.evaluate(() => document.getElementById("ipAdjOk").click());
await p.waitForTimeout(1200);
check("and on to Frame again, framed where it was", await p.evaluate(() => +document.getElementById("ipCropZoom").value), 150);
await p.evaluate(() => document.getElementById("ipCropOk").click());
await p.waitForTimeout(800);
const saved = await p.evaluate(() => {
  const d = window.__picked[0]; if (!d) return null;
  let h = 0x811c9dc5; for (let i = 0; i < d.length; i++) { h ^= d.charCodeAt(i); h = Math.imul(h, 0x01000193); }
  const r = JSON.parse(localStorage.getItem("iconRecipes"))[d.length + ":" + (h >>> 0).toString(16)];
  return r ? [r.kind, r.item.id, r.adjust.yaw, r.adjust.blur, r.crop.zoom] : null;
});
check("using it picks it, and keeps how it was made for next time", saved, ["model", "test:cube", 45, 60, 1.5]);
check("nothing of the editor is left open", await p.evaluate(() => document.querySelectorAll(".ip-adjust, .ip-crop, .ip-pick").length), 0);

// ── back to Choose ──
await p.evaluate(() => window.IconPicker.open({ instanceId: 7, version: "26.4.1", onPick: () => { } }));
await p.waitForTimeout(1000);
await p.evaluate(() => document.querySelector("#ipVersion .ip-cell").click());
await p.waitForTimeout(1500);
await p.evaluate(() => document.querySelector(".ip-adjust .ipx-steps li.go").click());
await p.waitForTimeout(600);
check("from Adjust, Choose goes back to the picker", await p.evaluate(() => [!!document.querySelector(".ip-adjust"), !!document.querySelector(".ip-pick")]), [false, true]);
await p.evaluate(() => document.querySelector("#ipVersion .ip-cell").click());
await p.waitForTimeout(1500);
await p.evaluate(() => document.getElementById("ipAdjOk").click());
await p.waitForTimeout(1000);
await p.evaluate(() => document.querySelector(".ip-crop .ipx-steps li.go").click());
await p.waitForTimeout(600);
check("from Frame, Choose goes back to the picker, closing Adjust too", await p.evaluate(() => [!!document.querySelector(".ip-crop"), !!document.querySelector(".ip-adjust"), !!document.querySelector(".ip-pick")]), [false, false, true]);
await p.evaluate(() => document.getElementById("ipCancel").click());
await p.waitForTimeout(500);

// ── a flat item, solid ──
await p.evaluate(() => {
  const c = document.createElement("canvas"); c.width = c.height = 16;
  const x = c.getContext("2d"); x.fillStyle = "#d0d0ff"; for (let i = 2; i < 14; i++) x.fillRect(i, 15 - i, 2, 2);
  window.__renders.length = 0;
  window.IconPicker.__adjust({ desc: { kind: "layers", layers: ["l0"], textures: { l0: { url: c.toDataURL() } } }, item: { id: "test:item/sword", kind: "item" } }, () => { });
});
await p.waitForTimeout(1200);
check("an item offers Flat and 3D, flat to begin with", await p.evaluate(() => [getComputedStyle(document.getElementById("ipAdjDepth")).display !== "none", document.querySelector("#ipAdjDepth button.on").dataset.depth]), [true, "flat"]);
// Turning it -- here by dragging the picture -- is what makes it solid.
const stage = await p.evaluate(() => { const r = document.getElementById("ipAdjStage").getBoundingClientRect(); return { x: r.left + r.width / 2, y: r.top + r.height / 2 }; });
await p.evaluate(() => { window.__renders.length = 0; });
await p.mouse.move(stage.x, stage.y); await p.mouse.down(); await p.mouse.move(stage.x + 30, stage.y, { steps: 3 }); await p.mouse.up();
await p.waitForTimeout(1500);
const solid = await p.evaluate(() => window.__renders.at(-1));
check("dragging to turn a flat item makes it 3D, solid as the game draws it in the hand, and turns it",
  [solid.kind, solid.extruded, await p.evaluate(() => document.querySelector("#ipAdjDepth button.on").dataset.depth), await p.evaluate(() => +document.getElementById("ipAdjYaw").value)], ["elements", true, "3d", -15]);
await p.evaluate(() => document.querySelector('#ipAdjDepth button[data-depth="flat"]').click());
await p.evaluate(() => { const n = document.getElementById("ipAdjPitchNum"); n.value = "20"; n.dispatchEvent(new Event("change")); });
await p.waitForTimeout(800);
check("and so does typing a tilt into it", await p.evaluate(() => document.querySelector("#ipAdjDepth button.on").dataset.depth), "3d");
// Flat and solid, the item stands in the same place: the middle of the picture.
const middle = () => p.evaluate(async () => {
  await new Promise(r => setTimeout(r, 1200));
  const im = document.getElementById("ipAdjImg");
  await (im.decode ? im.decode().catch(() => { }) : null);
  const c = document.createElement("canvas"); c.width = im.naturalWidth; c.height = im.naturalHeight;
  const x = c.getContext("2d"); x.drawImage(im, 0, 0);
  const d = x.getImageData(0, 0, c.width, c.height).data;
  let a = c.width, b = c.height, e = -1, f = -1;
  for (let y = 0; y < c.height; y++) for (let xx = 0; xx < c.width; xx++) if (d[(y * c.width + xx) * 4 + 3] > 200) { a = Math.min(a, xx); e = Math.max(e, xx); b = Math.min(b, y); f = Math.max(f, y); }
  return [+((a + e + 1) / 2 / c.width).toFixed(2), +((b + f + 1) / 2 / c.height).toFixed(2)];
});
await p.evaluate(() => { const n = document.getElementById("ipAdjPitchNum"); n.value = "0"; n.dispatchEvent(new Event("change")); });
const solidMid = await middle();
await p.evaluate(() => document.querySelector('#ipAdjDepth button[data-depth="flat"]').click());
const flatMid = await middle();
check("flat or 3D, the item sits in the middle of the picture, so switching does not move it",
  [Math.abs(flatMid[0] - 0.5) <= 0.03, Math.abs(flatMid[1] - 0.5) <= 0.03, Math.abs(solidMid[0] - 0.5) <= 0.03, Math.abs(solidMid[1] - 0.5) <= 0.03], [true, true, true, true]);
const thick = await p.evaluate(async () => {
  const c = document.createElement("canvas"); c.width = c.height = 16;
  const x = c.getContext("2d"); x.fillStyle = "#fff"; x.fillRect(4, 4, 2, 1);
  const d = await window.BlockRender.extrude({ kind: "layers", layers: ["a"], textures: { a: { url: c.toDataURL() } } });
  const edges = d.elements.slice(1);
  return { front: d.elements[0].to[2] - d.elements[0].from[2], faces: edges.map(e => Object.keys(e.faces).sort().join(",")) };
});
check("a sixteenth thick, with an edge round every pixel that borders nothing", [thick.front, thick.faces], [1, ["down,up,west", "down,east,up"]]);

// ── the shadow's edge and the light as numbers ──
await p.evaluate(() => { const s = document.getElementById("ipAdjShadow"); s.value = "60"; s.dispatchEvent(new Event("input")); });
await p.evaluate(() => { window.__renders.length = 0; const s = document.getElementById("ipAdjBlur"); s.value = "0"; s.dispatchEvent(new Event("input")); s.dispatchEvent(new Event("change")); });
await p.waitForTimeout(1200);
check("the shadow's edge can be made sharp", [await p.evaluate(() => window.__renders.at(-1).o.shadowBlur), await p.evaluate(() => document.getElementById("ipAdjBlurLabel").textContent)], [0, "Sharp"]);
await p.evaluate(() => {
  const a = document.getElementById("ipAdjSunAround"), h = document.getElementById("ipAdjSunHeight");
  a.value = "180"; h.value = "30"; a.dispatchEvent(new Event("change"));
});
await p.waitForTimeout(600);
check("the light typed as 180 round and 30 high is low and behind", await p.evaluate(() => document.getElementById("ipAdjLightLabel").textContent), "Low, behind");
check("and the sun on the pad moved there", await p.evaluate(() => { const d = document.querySelector("#ipAdjLightPad .dot"); return [d.style.left, parseFloat(d.style.top) < 20]; }), ["50%", true]);
check("no page errors", errs, []);
await b.close(); server.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
