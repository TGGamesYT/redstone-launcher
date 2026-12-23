// A skin card's spin keeps what it has.
//
// Two things were wrong. Spinning a card hard enough that the pointer left it,
// then hovering it again, threw the spin away and started the ordinary hover
// spin from scratch. And a fling made while still hovering coasted to a stop
// and stayed stopped, instead of going back to the hover spin. The real
// cardFreeSpin and resumeHoverSpin are cut out of skin-cards.js (with
// the springs they use, from skin-animations.js) and run against a stand-in
// viewer, frame by frame.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const page = fs.readFileSync(path.join(ROOT, "frontend", "skin-cards.js"), "utf8");
const anim = fs.readFileSync(path.join(ROOT, "frontend", "skin-animations.js"), "utf8");
const fn = (src, head) => { const i = src.indexOf(head); if (i < 0) throw new Error("no " + head); return src.slice(i, src.indexOf("\n    }\n", i) + 6); };
const fnA = (src, head) => { const i = src.indexOf(head); if (i < 0) throw new Error("no " + head); return src.slice(i, src.indexOf("\n  }\n", i) + 4); };
const line = (src, head) => { const i = src.indexOf(head); if (i < 0) throw new Error("no " + head); return src.slice(i, src.indexOf("\n", i)); };

// Frames are run by hand: requestAnimationFrame queues, step() runs one.
let queue = [];
const raf = (f) => { queue.push(f); return queue.length; };
// A clock that moves 1/60 s per frame run, as a 60Hz screen would.
let clock = 0, hz = 60;
const fakePerf = { now: () => clock };
const step = () => { clock += 1000 / hz; const q = queue; queue = []; q.forEach(f => f()); };

const code = [
  line(anim, "const LEVEL_PULL ="), line(anim, "const LEVEL_FULL ="), line(anim, "const LEVEL_DAMP ="), line(anim, "const SPIN_DAMP ="),
  line(anim, "const levelPull ="), fnA(anim, "function camSpherical("), fnA(anim, "function camFromSpherical("),
  line(page, "const PITCH_LIMIT ="), line(page, "const MIN_POLAR ="), line(page, "const MAX_POLAR ="),
  line(page, "const CARD_SPIN_DAMP ="), line(page, "const HOVER_DRIVE ="), line(page, "const CARD_MAX_VEL ="), line(page, "const CARD_FPS ="),
  line(page, "const AUTO_RATE ="), line(page, "const nowMs ="), fnA(page, "function cardFrames("),
  fnA(page, "function resumeHoverSpin("), fnA(page, "function cardFreeSpin("),
  "return { cardFreeSpin, resumeHoverSpin, AUTO_RATE, camSpherical };",
].join("\n");
const api = new Function("requestAnimationFrame", "cancelAnimationFrame", "performance", code)(raf, () => {}, fakePerf);

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

function card() {
  const pos = { x: 0, y: 0, z: 60, length() { return Math.hypot(this.x, this.y, this.z); }, set(x, y, z) { this.x = x; this.y = y; this.z = z; } };
  const holder = {};
  const L = { v: { camera: { position: pos }, controls: { update() {} }, autoRotate: false, autoRotateSpeed: 0 },
    spin: { camRate: 0 }, home: { phi: Math.PI / 2 }, velTheta: 0, velPhi: 0, owner: holder };
  holder._live = L;
  return { L, holder };
}
const run = (n) => { for (let i = 0; i < n; i++) step(); };

// ── flung while hovered, the ordinary way round ──
{
  const { L, holder } = card();
  L.velTheta = -0.3;                 // a hard flick in the hover spin's direction
  api.cardFreeSpin(L, holder, (from) => api.resumeHoverSpin(L, from || 0), { handoff: true });
  run(5);
  check("a fling coasts first, not straight back to the hover spin", [L.v.autoRotate, L.velTheta < -0.1], [false, true]);
  let frames = 0;
  while (!L.v.autoRotate && frames < 600) { step(); frames++; }
  check("and when it has slowed to the hover spin's speed, it IS the hover spin", L.v.autoRotate, true);
  check("taken over at about the speed it had, not from a stop", L.v.autoRotateSpeed > 0.8, true);
  run(120);
  check("which then carries on at the normal speed", L.v.autoRotateSpeed, 1);
}

// ── flung the other way ──
{
  const { L, holder } = card();
  L.velTheta = 0.3;
  api.cardFreeSpin(L, holder, (from) => api.resumeHoverSpin(L, from || 0), { handoff: true });
  let frames = 0;
  while (!L.v.autoRotate && frames < 900) { step(); frames++; }
  check("flung against it, it slows to a stop first and then spins as normal again",
    [L.v.autoRotate, L.v.autoRotateSpeed < 0.1], [true, true]);
  run(120);
  check("easing up to the normal speed rather than jumping to it", L.v.autoRotateSpeed, 1);
}

// ── spun off the card, then hovered again while it coasts ──
{
  const { L, holder } = card();
  holder._live = null;               // the pointer has left
  L.velTheta = -0.4;
  let homed = false;
  api.cardFreeSpin(L, holder, () => { homed = true; });
  run(10);
  const coasting = L.velTheta;
  // Hovered again: the page's mouseenter takes the viewer back and coasts on.
  holder._live = L;
  api.cardFreeSpin(L, holder, (from) => api.resumeHoverSpin(L, from || 0), { handoff: true });
  step();
  check("coming back to a card that is still turning keeps its turn", Math.abs(L.velTheta) > Math.abs(coasting) * 0.9, true);
  check("and it is not reset to the hover spin", L.v.autoRotate, false);
  check("nor sent home", homed, false);
  let frames = 0;
  while (!L.v.autoRotate && frames < 600) { step(); frames++; }
  check("it becomes the hover spin once it has slowed down to it", L.v.autoRotate, true);
}

// ── the page wires it that way ──
check("re-hover no longer throws the turn away", /easing\.velTheta = easing\.velPhi = 0/.test(page), false);
check("a fling while hovered hands back to the hover spin", /cardFreeSpin\(L, L\.owner, \(\) => \{ \}\)/.test(page), false);


// ── the same on any screen ──
// The coast is per 60Hz frame; run once per refresh, a 144Hz screen bled a
// flick off two and a half times as fast as the big render does.
{
  const coast = (rate) => {
    hz = rate;
    const { L, holder } = card();
    L.velTheta = 0.3;
    api.cardFreeSpin(L, holder, () => { });
    const start = api.camSpherical(L.v.camera.position).theta;
    let turned = 0, last = start;
    for (let i = 0; i < rate; i++) {           // one second
      step();
      const t = api.camSpherical(L.v.camera.position).theta;
      turned += Math.atan2(Math.sin(t - last), Math.cos(t - last)); last = t;
    }
    hz = 60;
    return turned;
  };
  const a = coast(60), b = coast(144);
  check("a fling turns as far in a second at 144Hz as at 60Hz", Math.abs(a - b) / a < 0.05, true);
}

console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
