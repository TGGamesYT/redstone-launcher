/**
 * The skin cards of the skins page, for anywhere else that lists skins the
 * same way (the import window, first of all): a still render facing forward,
 * and under the pointer the body itself, spinning, draggable, carrying a
 * flick and springing back to face forward when let go.
 *
 *   const holder = SkinCards.preview(src, model, w, h);   // the card's picture
 *   card.appendChild(holder);
 *   SkinCards.wireSpin(card, holder);                     // hovering it spins it
 *
 * Needs skinview3d and skin-animations.js on the page first. It used to live
 * inside profile-manager.html, which is why every other list of skins had a
 * look of its own.
 */
(function () {
  if (window.SkinCards) return;
  const style = document.createElement("style");
  style.textContent = `
    .hover-spin { position: absolute; inset: 0; display: flex; align-items: center; justify-content: center; }
    .hover-spin canvas { width: 100% !important; height: 100% !important; }`;
  (document.head || document.documentElement).appendChild(style);
  // ── 3D skin preview. ONE persistent skinview3d object per card: it is the
  // only thing shown (there is no separate 2D image), it sits still facing
  // forward by default, spins while hovered, and eases back to facing forward
  // when the pointer leaves. Rendering is paused while still, so idle cards
  // cost nothing.
  // A browser only allows ~16 live WebGL contexts. Giving every card its own
  // SkinViewer blew straight past that (the browse grid alone wants ~36), and
  // the browser then silently kills the OLDEST contexts — which is why the big
  // render behind a modal, and half the browse cards, turned blank.
  //
  // So: ONE offscreen renderer draws a still frame for each card into an <img>,
  // and ONE live viewer is moved into whichever card is hovered. Two contexts
  // total, no matter how many skins are on screen. The behaviour is unchanged:
  // still and facing forward by default, spins while hovered, eases back on leave.
  const spinTarget = (v) => (v && (v.playerWrapper || v.playerObject)) || null;

  // ── How far up and down the previews may be tilted ──────────────────────
  // OrbitControls lets the polar angle run the whole 0..PI, so these renders
  // could be dragged right over the top of the head and under the feet, out
  // to looking at the model from directly above or below — a view with no
  // information in it that then has to be dragged back. 55 degrees either
  // side of level is past the point where the top of the head and the soles
  // of the boots are plainly visible, and stops there.
  //
  // This is for the PREVIEWS only. The skin editor's viewer is a modelling
  // tool, where being able to look straight down at the top of the head is
  // the whole point, and it is deliberately left alone.
  const PITCH_LIMIT = 55 * Math.PI / 180;
  const MIN_POLAR = Math.PI / 2 - PITCH_LIMIT;
  const MAX_POLAR = Math.PI / 2 + PITCH_LIMIT;

  function limitPitch(v) {
    try {
      v.controls.minPolarAngle = MIN_POLAR;
      v.controls.maxPolarAngle = MAX_POLAR;
    } catch { /* no controls on this viewer */ }
  }

  // ── Settling back to the front, and staying level ───────────────────────
  // One definition of these, in skin-animations.js beside the camera physics
  // built from them, so a skin let go of moves the same way whichever render
  // it was in -- the big one, a card, or the friend details on the players
  // page. What each is for is documented there.
  //
  // Nothing here renders at all without skinview3d, and neither does that
  // file, so if the 3D is working these are here; the fallback only keeps a
  // missing one from throwing on the way past.
  const SPRING = (window.SkinAnimations && window.SkinAnimations.spring) || {};
  const { HOME_SPRING, HOME_DAMP, LEVEL_DAMP, SPIN_DAMP, levelPull, camSpherical, camFromSpherical } = SPRING;

  function killViewer(v) {
    // dispose() alone does NOT release the WebGL context — that leaks a context
    // per recreation until the browser starts dropping them.
    try { v.dispose(); } catch { }
    try { v.renderer.forceContextLoss(); } catch { }
  }

  // ── Offscreen still renderer ────────────────────────────────────────────
  let _still = null;
  function ensureStill() {
    if (_still !== null) return _still;
    try {
      const canvas = document.createElement("canvas");
      const v = new skinview3d.SkinViewer({ canvas, width: 150, height: 300, preserveDrawingBuffer: true });
      v.zoom = 0.9; v.autoRotate = false; v.renderPaused = true;
      // The Female Gender Mod easter egg, at rest, in every still.
      if (window.GenderRender) window.GenderRender.attachStill(v);
      _still = { v, canvas };
    } catch { _still = false; }
    return _still;
  }
  // The still is drawn into an <img> that a card then scales to its own size,
  // so rendering at the nominal 150x300 left it soft on any card bigger than
  // that -- and softer still on a HiDPI screen. Render a multiple of it.
  const STILL_SCALE = Math.min(4, Math.max(2, Math.ceil((window.devicePixelRatio || 1) * 1.5)));
  // Renders are serialised through one viewer, so queue them.
  let _stillQueue = Promise.resolve();
  // Rendered stills, keyed by exactly what produced them. Re-rendering the
  // whole list is cheap for the DOM but NOT for these: each one is a WebGL
  // render queued behind all the others, so a rebuilt list showed a column of
  // blank cards filling in one at a time. The texture is content-addressed by
  // its own data, so a cache hit is always correct.
  const _stillCache = new Map();
  const STILL_CACHE_MAX = 300;
  // What the gender easter egg is showing is part of what a still is of.
  const genderSig = () => { try { const g = _still && _still.v && _still.v.__gender; return (g && g.sig) || ""; } catch { return ""; } };
  const stillKey = (src, model, w, h) => `${w}x${h}|${model || "default"}|${genderSig()}|${src}`;

  function renderStill(src, model, w, h) {
    const key = stillKey(src, model, w, h);
    const cached = _stillCache.get(key);
    if (cached) return Promise.resolve(cached);
    const run = async () => {
      const s = ensureStill(); if (!s) return null;
      try {
        if (s.v.__gender) await s.v.__gender.ready;
        s.v.setSize(w * STILL_SCALE, h * STILL_SCALE);
        await s.v.loadSkin(src, { model: model === "slim" ? "slim" : "default" });
        spinTarget(s.v).rotation.y = 0;
        s.v.render();
        const url = s.canvas.toDataURL();
        if (url && key === stillKey(src, model, w, h)) {
          // Bound it: a long browsing session would otherwise hold every skin
          // it has ever previewed.
          if (_stillCache.size >= STILL_CACHE_MAX) {
            _stillCache.delete(_stillCache.keys().next().value);
          }
          _stillCache.set(key, url);
        }
        return url;
      } catch { return null; }
    };
    _stillQueue = _stillQueue.then(run, run);
    return _stillQueue;
  }

  // ── A tiny pool of live viewers, mounted into hovered cards ─────────────
  // TWO of them, not one: with a single viewer, hovering a second card had to
  // rip it away from the first, which snapped that card straight back to
  // forward-facing. More than one viewer lets the card you just left finish
  // easing round while the new one starts spinning.
  //
  // Four, not two. Taking a viewer away from a card that is still easing back
  // cuts that ease dead — the card jumps to its still frame mid-swing — and
  // with two viewers that happened on the third card of any quick sweep
  // across the grid. Four means a sweep has to get five cards ahead of the
  // eases before anything is interrupted, and it is still only five WebGL
  // contexts in total (these plus the offscreen still renderer), well under
  // the ~16 a browser allows.
  const LIVE_POOL_SIZE = 4;
  const _livePool = [];
  let _liveBroken = false;
  function makeLive() {
    const host = document.createElement("div");
    host.className = "hover-spin";
    const canvas = document.createElement("canvas");
    canvas.style.display = "block";
    host.appendChild(canvas);
    const v = new skinview3d.SkinViewer({ canvas, width: 150, height: 300 });
    if (window.GenderRender) window.GenderRender.attach(v);
    v.zoom = 0.9; v.autoRotate = false;
    try { v.controls.enableZoom = false; } catch { }   // wheel scrolls the page
    limitPitch(v);
    // These cards spin the model itself, so the limbs can take their reaction
    // to the spin straight off it: arms thrown outward, the cape caught by
    // the air, the head coming round last. No clips here, just the rest pose
    // and the physics on top of it.
    //
    // Dragging a card orbits the CAMERA rather than turning the model, and
    // from the figure's point of view those are the same thing — so the
    // camera's own turn rate is handed to the physics as well. Without it the
    // arms reacted to the slow auto-spin and did nothing at all while a card
    // was being dragged, which is exactly when there is most to react to.
    const spin = { camRate: 0 };
    try {
      const SA = window.SkinAnimations;
      if (SA && SA.spinOnly) v.animation = SA.spinOnly(() => spin.camRate);
    } catch { /* a card that doesn't react is only duller, not broken */ }
    // Dragging a card orbits the CAMERA (skinview3d uses OrbitControls); only
    // the auto-spin turns the model. Resetting the model's rotation alone
    // therefore never put a dragged card back where it started -- the camera
    // stayed wherever it was left. Remember the real starting pose so it can
    // be restored exactly.
    let home = null;
    try {
      v.resetCameraPose();
      const p = v.camera.position;
      home = { dist: p.length(), ...camSpherical(p), target: v.controls.target.clone() };
    } catch { }
    return { v, host, home, spin, raf: null, easing: false, owner: null, seq: 0,
             velTheta: 0, velPhi: 0, lastTheta: null, lastPhi: null, freeRaf: null };
  }

  // Put the camera back exactly where makeLive() left it.
  function snapCameraHome(L) {
    try {
      L.v.resetCameraPose();
      if (L.home) L.v.controls.target.copy(L.home.target);
      L.v.controls.update();
    } catch { }
  }
  // The viewer to use for a new hover: a free one, else the one that's already
  // easing out (it's the least missed).
  function takeLive() {
    if (_liveBroken) return null;
    try {
      const free = _livePool.find(L => !L.owner);
      if (free) return free;
      if (_livePool.length < LIVE_POOL_SIZE) { const L = makeLive(); _livePool.push(L); return L; }
      // Every one is busy, so an ease has to be cut short. Take the one with
      // the LEAST left to do, so the jump it causes is the smallest one
      // available rather than whichever happened to be found first.
      // A viewer only coasting after a release counts as abandoned too — but
      // only if its card has actually let go of it. A hovered card coasts
      // after a drag as well, and that one is still in use.
      const abandoned = (L) => L.freeRaf && (!L.owner || L.owner._live !== L);
      const easing = _livePool.filter(L => L.easing || abandoned(L));
      if (easing.length) {
        // How far it still is from the front. Counting only the model's own
        // rotation measured nothing: a drag turns the CAMERA, and leaving a
        // card moves the model's turn onto the camera too, so every easing
        // viewer scored 0 and the first in the pool lost -- often the card
        // just dragged and carried onto this one, which then snapped back to
        // its picture as if it had never been turned.
        const left = (L) => {
          const norm = (a) => Math.abs(Math.atan2(Math.sin(a), Math.cos(a)));
          let d = 0;
          try { const r = spinTarget(L.v).rotation; d += norm(r.x) + norm(r.y) + norm(r.z); } catch { }
          try {
            if (L.home) {
              const c = camSpherical(L.v.camera.position);
              d += norm(L.home.theta - c.theta) + Math.abs(L.home.phi - c.phi);
            }
          } catch { }
          return d + Math.abs(L.velTheta || 0) * 10 + Math.abs(L.velPhi || 0) * 10;
        };
        return easing.reduce((a, b) => (left(a) <= left(b) ? a : b));
      }
      return _livePool[0];
    } catch { _liveBroken = true; return null; }
  }

  // Take a viewer out of whichever card has it and give that card its still
  // frame back. The still is HIDDEN while the live canvas is mounted -- the
  // canvas is transparent around the model, so leaving the flat image
  // underneath showed both at once.
  function detachLive(L) {
    if (L.raf) { cancelAnimationFrame(L.raf); L.raf = null; }
    if (L.freeRaf) { cancelAnimationFrame(L.freeRaf); L.freeRaf = null; }
    L.easing = false;
    L.velTheta = L.velPhi = 0; L.lastTheta = L.lastPhi = null;
    if (L.spin) L.spin.camRate = 0;
    // These viewers are pooled. Without this the spin physics carries the
    // last card's angle and sprung-out limbs into the next one, which is
    // what made a freshly hovered card start in the wrong pose and slide.
    try { if (L.v.animation && L.v.animation.resetSpin) L.v.animation.resetSpin(); } catch { }
    if (L.host.parentNode) L.host.parentNode.removeChild(L.host);
    if (L.owner) {
      if (L.owner._still) L.owner._still.style.visibility = "";
      // Without this, a card whose viewer got taken by a third hover kept a
      // stale _live pointer and could never be hovered again.
      if (L.owner._live === L) L.owner._live = null;
    }
    L.owner = null;
  }

  // Ease back to the exact pose the card started in: BOTH the model's own
  // rotation (what the auto-spin turns) and the camera orbit (what dragging
  // moves). Either one left alone means the card settles somewhere other than
  // where it began.
  // ── A card's own spin, before it comes home ──────────────────────────────
  // Dragging a card and letting go used to stop dead and ease straight back.
  // Now it keeps turning on what the drag gave it, bleeding off and pulling
  // its own pitch level as it goes — the same as the big render — and only
  // then does it ease home.
  // The big render's friction: a card's own (0.96) bled a flick off in two
  // thirds of the time, which is what made a card feel lighter than it.
  const CARD_SPIN_DAMP = Number.isFinite(SPIN_DAMP) ? SPIN_DAMP : 0.975;
  // Coming home a card uses the big render's spring (HOME_SPRING, HOME_DAMP)
  // as it is -- its swings and its pace are the weight. Only the very end is
  // different: that spring finishes with a run of tiny swings either side of
  // the front. Once it is within LAND_ZONE of home and slower than LAND_SPEED,
  // the same spring carries on but damped hard enough (LAND_DAMP) not to cross
  // the front again -- it just comes to rest. The pull is not made any
  // stronger there: a stiffer one (tried in Round 117) snapped the last bit in.
  const LAND_ZONE = 0.06, LAND_SPEED = 0.01;
  const PULL_REACH = 0.4;      // rad; see easeHome
  const HOVER_DRIVE = 0.06;    // per frame; see cardFreeSpin
  const LAND_DAMP = 0.78;
  const CARD_MAX_VEL = 0.8;     // see MAX_VEL in skin-animations.js
  const CARD_FPS = 60;

  function sampleCardDrag(L) {
    try {
      const cur = camSpherical(L.v.camera.position);
      if (L.lastTheta !== null) {
        const n = (a) => Math.atan2(Math.sin(a), Math.cos(a));
        L.velTheta = n(cur.theta - L.lastTheta);
        L.velPhi = cur.phi - L.lastPhi;
        // Orbiting the camera one way looks like the figure spinning the
        // other, which is what its arms should react to.
        L.spin.camRate = -L.velTheta * CARD_FPS;
      }
      L.lastTheta = cur.theta; L.lastPhi = cur.phi;
      if (L.flick) L.flick.add(cur.theta, cur.phi);
    } catch { }
  }

  // Carry the flick, level the pitch, then hand over to easeHome.
  // The hover spin's own speed, per 60Hz frame. The hover spin is the
  // VIEWER's autoRotate, which turns the model by autoRotateSpeed radians a
  // second -- 1 rad/s here -- not OrbitControls' (2*PI/60 rad/s), which this
  // used to be taken from: a tenth of the real speed. Leaving a card handed
  // its coast a tenth of the turn it had, and hovering one again coasted
  // until it was down to a tenth of the hover speed and then jumped back up
  // to the full one. Turning the model that way looks like theta going DOWN.
  const AUTO_RATE = 1 / CARD_FPS;

  // Back to the ordinary hover spin, starting at `from` (a fraction of its
  // normal speed) and easing up to it -- so a coast that has slowed down
  // carries straight on into it instead of jumping to full speed or stopping.
  function resumeHoverSpin(L, from = 0) {
    if (!L || !L.owner || L.owner._live !== L) return;
    if (L.rampRaf) cancelAnimationFrame(L.rampRaf);
    let speed = Math.max(0, Math.min(1, from));
    try { L.v.autoRotate = true; L.v.autoRotateSpeed = speed; } catch { }
    L._stepAt = 0;
    const ramp = () => {
      L.rampRaf = null;
      if (!L.owner || L.owner._live !== L || L.freeRaf) return;
      speed = Math.min(1, speed + 0.03 * cardFrames(L));   // per 60Hz frame, as everything here
      try { L.v.autoRotateSpeed = speed; L.spin.camRate = AUTO_RATE * speed * CARD_FPS; } catch { }
      if (speed < 1) L.rampRaf = requestAnimationFrame(ramp);
    };
    if (speed < 1) L.rampRaf = requestAnimationFrame(ramp);
  }

  // How many 60Hz frames the last one was worth. The springs and the friction
  // here are per 60Hz frame, as the big render's are, but they were applied
  // once per screen refresh: on a 144Hz screen a card slowed down and came
  // home two and a half times as fast as the big render does, which is what
  // "lighter" and "goes back too fast" were. The big render counts a frame
  // by how long it took (orbitPhysics' frames()); so do the cards now.
  // `L._stepAt` is cleared whenever a loop starts, so a pause between two
  // loops does not land as one huge step.
  const nowMs = () => (typeof performance !== 'undefined' ? performance.now() : Date.now());
  function cardFrames(L) {
    const t = nowMs();
    const k = L._stepAt ? Math.max(0.2, Math.min(3, (t - L._stepAt) / (1000 / 60))) : 1;
    L._stepAt = t;
    return k;
  }

  // `handoff`: still hovered, so once the coast is down to the hover spin's
  // own speed (in its direction) it simply becomes the hover spin.
  function cardFreeSpin(L, holder, done, opts = {}) {
    const stop = () => { if (L.freeRaf) { cancelAnimationFrame(L.freeRaf); L.freeRaf = null; } };
    stop();
    if (L.rampRaf) { cancelAnimationFrame(L.rampRaf); L.rampRaf = null; }
    try { L.v.autoRotate = false; } catch { }
    L._stepAt = 0;
    const step = () => {
      L.freeRaf = null;
      if (L.owner !== holder) return;            // the card lost its viewer
      try {
        const k = cardFrames(L);
        const cam = L.v.camera;
        const r = cam.position.length() || 1;
        const cur = camSpherical(cam.position);
        const home = L.home ? L.home.phi : Math.PI / 2;
        L.velTheta *= Math.pow(CARD_SPIN_DAMP, k);
        // Hovered, the hover spin is driving it: a pull toward that speed on
        // top of the friction. With friction alone, a card hovered again
        // while it swung back towards the front coasted on that way for a
        // couple of seconds before the hover spin got it. A fling faster than
        // the hover spin still bleeds off as before; this only matters when
        // it is slower or going the other way.
        if (opts.handoff) L.velTheta += (-AUTO_RATE - L.velTheta) * HOVER_DRIVE * k;
        if (opts.handoff && L.velTheta <= 0 && -L.velTheta <= AUTO_RATE) {
          const from = -L.velTheta / AUTO_RATE;
          L.velTheta = 0;
          L.spin.camRate = AUTO_RATE * from * CARD_FPS;
          done(from);
          return;
        }
        L.velPhi += (home - cur.phi) * levelPull(L.velTheta) * k;
        L.velPhi *= Math.pow(LEVEL_DAMP, k);
        L.velTheta = Math.max(-CARD_MAX_VEL, Math.min(CARD_MAX_VEL, L.velTheta));
        L.velPhi = Math.max(-CARD_MAX_VEL, Math.min(CARD_MAX_VEL, L.velPhi));
        const nextPhi = Math.max(MIN_POLAR, Math.min(MAX_POLAR, cur.phi + L.velPhi * k));
        if (nextPhi !== cur.phi + L.velPhi * k) L.velPhi = 0;
        camFromSpherical(cam.position, cur.theta + L.velTheta * k, nextPhi, r);
        L.v.controls.update();
        L.spin.camRate = -L.velTheta * CARD_FPS;

        const offP = Math.abs(home - cur.phi);
        // Handing over to the hover spin, a turn still going its way runs on
        // until it is down to that speed; stopping it first, below the
        // usual threshold, made it hand over from a standstill.
        const handingOver = opts.handoff && L.velTheta < 0;
        if (!handingOver && Math.abs(L.velTheta) + Math.abs(L.velPhi) < 0.004 && offP < 0.02) {
          L.spin.camRate = 0;
          done();
          return;
        }
      } catch { L.spin.camRate = 0; done(); return; }
      L.freeRaf = requestAnimationFrame(step);
    };
    // Nothing to carry: go straight home.
    if (Math.abs(L.velTheta) < 0.004 && Math.abs(L.velPhi) < 0.004) { done(); return; }
    L.freeRaf = requestAnimationFrame(step);
  }

  // Have the limbs finished reacting?
  //
  // The arms, the cape and the head are springs hanging off the model's
  // rotation, so they are still moving for a moment after the rotation
  // itself is home. Swapping the card back to its still picture then is
  // what made the arms teleport: the still is the rest pose, and they were
  // mid-swing. The animation knows, so it is asked.
  const limbsAtRest = (L) => {
    try {
      const a = L.v.animation;
      return !a || typeof a.atRest !== 'function' || a.atRest();
    } catch { return true; }
  };

  function easeHome(L, holder) {
    const norm = (a) => Math.atan2(Math.sin(a), Math.cos(a));   // to [-PI, PI]
    L.easing = true;
    L.landing = false;
    // Waiting for the limbs cannot be allowed to hold a viewer for ever:
    // there are four of them and a card that never settles would take one
    // out of the pool.
    const waitUntil = Date.now() + 2500;
    if (L.freeRaf) { cancelAnimationFrame(L.freeRaf); L.freeRaf = null; }
    L.spin.camRate = 0;
    const finish = () => {
      try {
        const r = spinTarget(L.v).rotation; r.x = 0; r.y = 0; r.z = 0;
      } catch { }
      snapCameraHome(L);
      try { L.v.render(); L.v.renderPaused = true; } catch { }
      detachLive(L);
    };
    L._stepAt = 0;
    const step = () => {
      if (!L.easing || L.owner !== holder) return;
      let settled = true;
      const k = cardFrames(L);

      // The spin applied to the model itself.
      let r = null;
      try { r = spinTarget(L.v).rotation; } catch { }
      if (!r) { finish(); return; }
      const x = norm(r.x), y = norm(r.y), z = norm(r.z);
      if (Math.abs(x) > 0.02 || Math.abs(y) > 0.02 || Math.abs(z) > 0.02) {
        const f = Math.pow(0.8, k);
        r.x = x * f; r.y = y * f; r.z = z * f;
        settled = false;
      } else { r.x = 0; r.y = 0; r.z = 0; }

      // The camera orbit the pointer dragged, sprung back the same way the
      // big render does — pulled proportionally to how far out it is and
      // damped rather than critically damped, so it runs past centre and
      // settles with a couple of diminishing swings. A flat fraction per
      // frame (what this used to do) crawls in at the same lifeless rate
      // whatever it is coming back from.
      if (L.home) {
        try {
          const cam = L.v.camera, tgt = L.v.controls.target;
          const cur = camSpherical(cam.position);
          const dT = norm(L.home.theta - cur.theta);
          const dP = L.home.phi - cur.phi;
          if (!L.landing && Math.abs(dT) + Math.abs(dP) < LAND_ZONE
              && Math.abs(L.velTheta) + Math.abs(L.velPhi) < LAND_SPEED) L.landing = true;
          const K = HOME_SPRING, D = L.landing ? LAND_DAMP : HOME_DAMP;
          // The pull stops growing past PULL_REACH. A hovered card can be
          // half a turn from the front when it is let go of, and a pull that
          // keeps growing with the distance threw it back at up to 20 rad/s
          // -- "goes back too fast". Capped, it comes back at a third of that;
          // inside PULL_REACH, which is where it swings and settles, the
          // spring is exactly what it was.
          const pullT = Math.max(-PULL_REACH, Math.min(PULL_REACH, dT));
          L.velTheta = (L.velTheta + pullT * K * k) * Math.pow(D, k);
          L.velPhi = (L.velPhi + dP * K * k) * Math.pow(D, k);
          // The arms and the cape react to the turn home too -- they were
          // told nothing here, so a card coming back did it with its limbs
          // hanging still.
          L.spin.camRate = -L.velTheta * CARD_FPS;
          const speed = Math.abs(L.velTheta) + Math.abs(L.velPhi);
          if (speed > 0.002 || Math.abs(dT) > 0.004 || Math.abs(dP) > 0.004) {
            camFromSpherical(cam.position, cur.theta + L.velTheta * k, cur.phi + L.velPhi * k, L.home.dist);
            settled = false;
          } else {
            camFromSpherical(cam.position, L.home.theta, L.home.phi, L.home.dist);
            L.velTheta = L.velPhi = 0;
            L.spin.camRate = 0;
          }
          if (tgt.distanceTo(L.home.target) > 0.01) { tgt.lerp(L.home.target, 1 - Math.pow(0.75, k)); settled = false; }
          L.v.controls.update();
        } catch { }
      }

      // The rotation and the camera are home; the arms may not be.
      if (settled && !limbsAtRest(L) && Date.now() < waitUntil) settled = false;

      if (settled) { finish(); return; }
      L.raf = requestAnimationFrame(step);
    };
    L.raf = requestAnimationFrame(step);
  }

  // A card preview: an <img> holding a still 3D frame, with the size baked in.
  // `holder._ready` resolves false when the texture couldn't be rendered at all
  // (MineSkin hands out plenty of URLs that now 404), so a caller can drop the
  // card instead of showing a broken-image box.
  // A picture address with no picture in it -- "data:image/png;base64," and
  // then undefined, from a skin whose image never arrived. Loading one only
  // logs ERR_INVALID_URL and leaves a blank card.
  const noPicture = (src) => !src || /base64,(undefined|null)?$/.test(String(src));

  function skin3dPreview(src, model, w, h) {
    w = w || 150; h = h || 300;
    const holder = document.createElement("div");
    holder.className = "skin-still";
    holder.style.cssText = `position:relative; width:100%; aspect-ratio:${w}/${h};`;
    if (noPicture(src)) {
      // Said so the caller can drop the card, the same as a skin that will
      // not render.
      holder._dead = true;
      holder._ready = Promise.resolve(false);
      return holder;
    }
    const img = document.createElement("img");
    img.className = "card-image";
    img.style.cssText = "width:100%; height:100%; display:block; object-fit:contain;";
    holder.appendChild(img);
    holder._spin = { src, model, w, h };
    holder._still = img;
    // Straight out of the cache when we have it, so a rebuilt list appears
    // already drawn instead of filling in card by card.
    const ready = _stillCache.get(stillKey(src, model, w, h));
    if (ready) img.src = ready;
    holder._ready = renderStill(src, model, w, h).then(url => {
      if (url) { img.src = url; return true; }
      // No WebGL at all on this machine: fall back to the flat texture rather
      // than deciding every skin is broken.
      if (ensureStill() === false) { img.style.imageRendering = "pixelated"; img.src = src; return true; }
      holder._dead = true;
      return false;
    });
    return holder;
  }

  // The gender easter egg came on, went off or changed: every still on the
  // page is redrawn in place. The cache is keyed by it, so nothing old is
  // reused; nothing else about the list has to be rebuilt.
  try {
    require("electron").ipcRenderer.on("gender-changed", () => {
      setTimeout(() => {
        for (const holder of document.querySelectorAll(".skin-still")) {
          const info = holder._spin, img = holder._still;
          if (!info || !img) continue;
          renderStill(info.src, info.model, info.w, info.h).then(url => { if (url && holder.isConnected) img.src = url; });
        }
      }, 300);   // after the still viewer has fetched the new settings
    });
  } catch { /* stays as drawn */ }

  // Hover wiring: spin while hovered, ease back to front on leave, then hand the
  // card back its still image.
  function wireSpin(hoverEl, holder) {
    const info = holder && holder._spin; if (!info || !hoverEl) return;

    // Rotating is a drag, and a drag must not also count as the click that
    // selects the card. Swallow the click when the pointer actually moved.
    let downX = 0, downY = 0, dragged = false;
    hoverEl.addEventListener("pointerdown", (e) => { downX = e.clientX; downY = e.clientY; dragged = false; });
    hoverEl.addEventListener("pointermove", (e) => {
      if (!e.buttons) return;
      if (Math.abs(e.clientX - downX) > 4 || Math.abs(e.clientY - downY) > 4) dragged = true;
    });
    // Wrapping rather than listening: a listener added here would run AFTER
    // the onclick createCard already assigned, which is too late to stop it.
    const cardClick = hoverEl.onclick;
    hoverEl.onclick = function (e) {
      if (dragged) { dragged = false; return; }
      if (cardClick) return cardClick.call(this, e);
    };

    // Match the render to how big the card actually is, and to the screen's
    // pixel density -- a fixed 150x300 buffer stretched over a bigger card is
    // the blurriness that shows up worst in the add-by-username preview.
    const liveSize = () => {
      const r = holder.getBoundingClientRect();
      const dpr = Math.min(3, window.devicePixelRatio || 1);
      return {
        w: Math.max(64, Math.round((r.width || info.w) * dpr)),
        h: Math.max(64, Math.round((r.height || info.h) * dpr)),
      };
    };

    hoverEl.addEventListener("mouseenter", () => {
      if (holder._dead) return;            // nothing rendered for this one

      // A viewer may still be settling on THIS card — carrying a flick, or
      // easing back. Reusing it avoids pointing two viewers at one card,
      // which used to end with the first one finishing its ease and
      // un-hiding the still while the second was still spinning (the flat
      // image reappearing behind the spin). The `easing` test alone missed
      // the free-spin phase, so re-hovering during it built a second viewer
      // from scratch at the home pose — the snap. The viewer is already
      // here and already has the right skin: take it back, leave the model
      // where it is, and let the auto-rotate pick up from that angle.
      const easing = _livePool.find(P => P.owner === holder && (P.easing || P.freeRaf));
      if (easing) {
        if (easing.raf) { cancelAnimationFrame(easing.raf); easing.raf = null; }
        if (easing.freeRaf) { cancelAnimationFrame(easing.freeRaf); easing.freeRaf = null; }
        easing.easing = false;
        // The turn it still has is kept: it was thrown away here, so a card
        // spun hard enough to leave the pointer behind and then hovered
        // again started over at the ordinary hover speed. It coasts on from
        // where it is and becomes the hover spin when it has slowed to it.
        easing.lastTheta = easing.lastPhi = null;
        holder._live = easing;
        try { easing.v.renderPaused = false; } catch { }
        if (holder._still) holder._still.style.visibility = "hidden";
        cardFreeSpin(easing, holder, (from) => resumeHoverSpin(easing, from || 0), { handoff: true });
        return;
      }
      if (holder._live) return;            // already ours
      // Belt and braces: nothing else may still be pointed at this card.
      for (const P of _livePool) if (P.owner === holder) detachLive(P);

      const L = takeLive(); if (!L) return;
      detachLive(L);
      L.owner = holder; holder._live = L;
      const token = ++L.seq;               // a later hover invalidates this one
      try {
        const sz = liveSize();
        L.v.setSize(sz.w, sz.h);
        // Mount only once the texture is in. Showing the canvas first meant a
        // frame or two of an empty scene -- the white flash.
        L.v.renderPaused = true;
        Promise.resolve(L.v.loadSkin(info.src, { model: info.model === "slim" ? "slim" : "default" })).then(() => {
          if (L.seq !== token || L.owner !== holder) return;   // pointer moved on
          try {
            const r = spinTarget(L.v).rotation; r.x = 0; r.y = 0; r.z = 0;
            snapCameraHome(L);          // a previous drag must not carry over
            L.v.renderPaused = false;
            L.v.autoRotate = true; L.v.autoRotateSpeed = 1.0;
          } catch { }
          holder.appendChild(L.host);
          // The same turn for the same drag as the big render. OrbitControls
          // turns a full circle for a drag the canvas's height, so on a card a
          // third of the size the same hand movement threw it round three times
          // as far -- the other half of it feeling light.
          try {
            const big = window.skinViewer && window.skinViewer.canvas && window.skinViewer.canvas.clientHeight;
            const ref = big && big > 200 ? big : 640;
            const h = holder.getBoundingClientRect().height || 300;
            L.v.controls.rotateSpeed = Math.max(0.2, Math.min(1, h / ref));
          } catch { }
          if (holder._still) holder._still.style.visibility = "hidden";
          // Measure the drag so the arms react to it and the release has
          // something to carry. Wired once per viewer.
          if (!L._dragWired) {
            L._dragWired = true;
            try {
              L.v.controls.addEventListener("start", () => {
                L.dragging = true;
                if (L.freeRaf) { cancelAnimationFrame(L.freeRaf); L.freeRaf = null; }
                L.easing = false;
                L.velTheta = L.velPhi = 0; L.lastTheta = L.lastPhi = null;
                try { L.v.autoRotate = false; } catch { }
                // The release speed is measured over time; see flickTracker.
                if (!L.flick && window.SkinAnimations && window.SkinAnimations.flickTracker) L.flick = window.SkinAnimations.flickTracker();
                if (L.flick) { L.flick.reset(); try { const c = camSpherical(L.v.camera.position); L.flick.add(c.theta, c.phi); } catch { } }
              });
              // Only a drag is measured. The coast and the spring home move the
              // camera too and call controls.update(), which says "change" as
              // well -- and measuring those overwrote the spring's own speed
              // with a stale jump each time: the extra swings past the front
              // a card made coming home. That was the wiggle.
              L.v.controls.addEventListener("change", () => { if (L.owner && L.dragging) sampleCardDrag(L); });
              L.v.controls.addEventListener("end", () => {
                L.dragging = false;
                // Held still and let go is no flick; a fast drag is a fast one.
                if (L.flick) { const o = L.flick.release(); L.velTheta = o.theta; L.velPhi = o.phi; }
                // Still hovered: spin on from the flick and level out, but
                // stay where it is rather than going home.
                // When it has slowed down, it goes back to spinning as a
                // hovered card does -- it used to just stop.
                if (L.owner && L.owner._live === L) cardFreeSpin(L, L.owner, (from) => resumeHoverSpin(L, from || 0), { handoff: true });
              });
            } catch { }
          }
        }).catch(() => { if (L.owner === holder) detachLive(L); });
      } catch { }
    });
    hoverEl.addEventListener("mouseleave", () => {
      const L = holder._live; if (!L || L.owner !== holder) return;
      holder._live = null;
      if (L.rampRaf) { cancelAnimationFrame(L.rampRaf); L.rampRaf = null; }
      try { L.v.autoRotate = false; } catch { }
      // The hover spin turns the model itself, not the camera, and the way
      // home only had a spring for the camera: the model's own turn was just
      // wound back a fifth a frame, so a card let go of mid-spin stood still
      // while the coast ran out and then flicked to the front. Its turn is
      // moved onto the camera here -- the model turned one way looks exactly
      // like the camera gone round the other -- so the coast and the spring
      // carry all of it, with the speed the hover spin had.
      try {
        const r = spinTarget(L.v).rotation;
        if (Math.abs(r.y) > 1e-4) {
          const cam = L.v.camera, rad = cam.position.length() || 1;
          const cur = camSpherical(cam.position);
          camFromSpherical(cam.position, cur.theta - r.y, cur.phi, rad);
          r.y = 0;
          L.v.controls.update();
        }
      } catch { }
      if (!L.freeRaf && Math.abs(L.velTheta || 0) < AUTO_RATE) L.velTheta = -AUTO_RATE * Math.max(0, Math.min(1, L.v.autoRotateSpeed || 0));
      // Straight onto the spring home, with the speed it had. It used to
      // coast first -- turning on, slowly bleeding off -- and only then come
      // home, which read as floating on for a while after the pointer left.
      // The spring carries the speed itself: it runs on a little the way it
      // was going, swings back and settles. easeHome stops any coast.
      easeHome(L, holder);
    });
  }

  window.SkinCards = { preview: skin3dPreview, wireSpin, limitPitch, renderStill };
})();
