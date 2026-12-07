// The cape as cloth.
//
// skinview3d's cape is one rigid box, so every attempt to make it move was
// one box being rotated with springs of one stiffness or another: too stiff
// and it moved like part of the body, too soft and it moved like nothing.
// Neither is a cape. This replaces what is drawn with a sheet -- a grid of
// points hanging from the shoulders -- simulated the way a cloak in a game
// client is:
//
//   - Verlet integration, each point remembering where it was.
//   - Gravity, and the forces of being turned: the simulation runs in the
//     figure's own frame, which spins at the rate the spin code already
//     works out (the figure turning, or the camera orbiting it -- the same
//     thing from the cape's point of view). Turning flings the cloth outward
//     (centrifugal), drags it behind (Coriolis), and starting or stopping a
//     turn swings it (the turn's own acceleration).
//   - Distance constraints along and across the sheet keep its size; shear
//     ones keep it from collapsing sideways; bend ones, a step apart, give it
//     the stiffness of a heavy cloth rather than a hanky.
//   - Air drag, and collision with the body so it cannot swing through the
//     back or the legs.
//
// What is drawn is the sheet with the cape texture on both faces and around
// its edges, a pixel thick, so it folds, bends and twists as one piece of
// cloth rather than turning as a block.
//
//   CapeCloth.ensure(capeGroup)      makes it, the first time (idempotent)
//   cloth.step(omega, dt)            omega: the figure's turn rate, rad/s
//   cloth.rested                     nothing visibly moving
(function () {
  if (window.CapeCloth) return;

  const NX = 4, NY = 9;              // points across, points down
  const W = 10, H = 16, THICK = 1;   // the cape's size in model pixels
  const SUB = 1 / 120;               // simulation step
  const MAX_SUBSTEPS = 10;
  const ITER = 8;                    // constraint passes per step
  const GRAVITY = 260;               // model px / s^2
  const DRAG = 0.985;                // velocity kept per step
  const BEND = 0.35;                 // how hard it resists folding (0..1)
  // The body, in the figure's own frame (model px): the torso and the legs
  // under it, a box the cloth may not enter.
  const BODY = { x: 4.6, zFront: 2.6, zBack: -2.6, yTop: 8.6, yBottom: -16 };

  function ensure(group) {
    if (!group || group._cloth) return group && group._cloth;
    const box = group.cape;                       // skinview3d's mesh
    if (!box || !box.geometry || !box.material) return null;
    const Mesh = box.constructor;
    const BufferGeometry = Object.getPrototypeOf(box.geometry.constructor);
    const Attr = box.geometry.getAttribute('position').constructor;
    const V3 = group.position.constructor;
    const M4 = group.matrix.constructor;

    // ── the texture's layout, read off the box rather than assumed ──
    // A face of the box maps its two in-plane coordinates linearly onto the
    // texture; fitted from its own vertices, for the outer (+z) and inner
    // (-z) face, in the box's own coordinates.
    const fit = (zSign) => {
      const pos = box.geometry.getAttribute('position'), uv = box.geometry.getAttribute('uv');
      const pts = [];
      for (let i = 0; i < pos.count; i++) {
        if (Math.sign(pos.getZ(i)) !== zSign || Math.abs(Math.abs(pos.getZ(i)) - THICK / 2) > 1e-3) continue;
        // Only the face's own corners: a corner is shared by three faces.
        pts.push([pos.getX(i), pos.getY(i), uv.getX(i), uv.getY(i)]);
      }
      // Two corners that differ in x and in y are enough for an axis-aligned
      // rectangle; the box's faces are exactly that.
      const a = pts.find(p => p[0] < 0 && p[1] > 0), b = pts.find(p => p[0] > 0 && p[1] < 0);
      if (!a || !b) return null;
      const ux = (b[2] - a[2]) / (b[0] - a[0]), u0 = a[2] - ux * a[0];
      const vy = (b[3] - a[3]) / (b[1] - a[1]), v0 = a[3] - vy * a[1];
      return (x, y) => [u0 + ux * x, v0 + vy * y];
    };
    const uvOuter = fit(1), uvInner = fit(-1);
    if (!uvOuter || !uvInner) return null;

    // ── the grid ──
    // Grid point (i, j): i across from -W/2 to W/2, j down from the top. In
    // the cape group's coordinates it hangs at (x, -y, THICK/2): the box sits
    // at (0, -8, 0.5) with its top edge on the group's origin.
    const n = NX * NY;
    const P = new Float32Array(n * 3), Q = new Float32Array(n * 3);   // now, before
    const restLocal = [];
    for (let j = 0; j < NY; j++) {
      for (let i = 0; i < NX; i++) {
        restLocal.push([-W / 2 + (W * i) / (NX - 1), -(H * j) / (NY - 1), THICK / 2]);
      }
    }
    const idx = (i, j) => j * NX + i;
    // Constraints: [a, b, length, stiffness].
    const cons = [];
    const add = (a, b, k) => {
      const ra = restLocal[a], rb = restLocal[b];
      cons.push([a, b, Math.hypot(ra[0] - rb[0], ra[1] - rb[1]), k]);
    };
    for (let j = 0; j < NY; j++) {
      for (let i = 0; i < NX; i++) {
        if (i + 1 < NX) add(idx(i, j), idx(i + 1, j), 1);
        if (j + 1 < NY) add(idx(i, j), idx(i, j + 1), 1);
        if (i + 1 < NX && j + 1 < NY) { add(idx(i, j), idx(i + 1, j + 1), 0.8); add(idx(i + 1, j), idx(i, j + 1), 0.8); }
        if (j + 2 < NY) add(idx(i, j), idx(i, j + 2), BEND);
        if (i + 2 < NX) add(idx(i, j), idx(i + 2, j), BEND * 2);
      }
    }

    // Group coordinates <-> the figure's frame (the group's parent).
    const toFig = new M4(), toGroup = new M4();
    const v = new V3();
    const refreshMatrices = () => {
      group.updateMatrix();
      toFig.copy(group.matrix);
      toGroup.copy(group.matrix).invert();
    };
    const pinTop = () => {
      for (let i = 0; i < NX; i++) {
        const r = restLocal[idx(i, 0)];
        v.set(r[0], r[1], r[2]).applyMatrix4(toFig);
        const k = idx(i, 0) * 3;
        P[k] = Q[k] = v.x; P[k + 1] = Q[k + 1] = v.y; P[k + 2] = Q[k + 2] = v.z;
      }
    };
    refreshMatrices();
    for (let a = 0; a < n; a++) {
      const r = restLocal[a];
      v.set(r[0], r[1], r[2]).applyMatrix4(toFig);
      P[a * 3] = Q[a * 3] = v.x; P[a * 3 + 1] = Q[a * 3 + 1] = v.y; P[a * 3 + 2] = Q[a * 3 + 2] = v.z;
    }

    // ── the drawn sheet ──
    // Outer face, inner face, and the four edges joining them.
    const verts = [];       // [grid point, side (+1 outer, -1 inner)]
    const uvs = [];
    const tris = [];
    const pushV = (a, side, uv) => { verts.push([a, side]); uvs.push(uv[0], uv[1]); return verts.length - 1; };
    const face = (side, map) => {
      const base = verts.length;
      for (let j = 0; j < NY; j++) {
        for (let i = 0; i < NX; i++) {
          const r = restLocal[idx(i, j)];
          // The box's own coordinates: y from +8 at the top to -8.
          pushV(idx(i, j), side, map(r[0], r[1] + H / 2));
        }
      }
      for (let j = 0; j + 1 < NY; j++) {
        for (let i = 0; i + 1 < NX; i++) {
          const a = base + idx(i, j), b = base + idx(i + 1, j), c = base + idx(i, j + 1), d = base + idx(i + 1, j + 1);
          tris.push(a, c, b, b, c, d);
        }
      }
      return base;
    };
    const outer = face(1, uvOuter);
    const inner = face(-1, uvInner);
    // Edges: each pair of neighbouring points along the border, outer to inner.
    const edge = (list) => {
      for (let k = 0; k + 1 < list.length; k++) {
        const a = list[k], b = list[k + 1];
        tris.push(outer + a, inner + a, outer + b, outer + b, inner + a, inner + b);
      }
    };
    const col = (i) => Array.from({ length: NY }, (_, j) => idx(i, j));
    const row = (j) => Array.from({ length: NX }, (_, i) => idx(i, j));
    edge(col(0)); edge(col(NX - 1)); edge(row(0)); edge(row(NY - 1));

    const geo = new BufferGeometry();
    const posAttr = new Attr(new Float32Array(verts.length * 3), 3);
    geo.setAttribute('position', posAttr);
    geo.setAttribute('uv', new Attr(new Float32Array(uvs), 2));
    geo.setIndex(tris);
    const mesh = new Mesh(geo, box.material);     // the cape's own material: its texture follows
    mesh.name = 'capeCloth';
    mesh.frustumCulled = false;
    group.add(mesh);
    box.visible = false;

    // Each grid point's normal, from its neighbours; outward is the side the
    // sheet's outer face is on.
    const N = new Float32Array(n * 3);
    const normals = () => {
      for (let j = 0; j < NY; j++) {
        for (let i = 0; i < NX; i++) {
          const a = idx(i, j);
          const l = idx(Math.max(0, i - 1), j), r = idx(Math.min(NX - 1, i + 1), j);
          const u = idx(i, Math.max(0, j - 1)), d = idx(i, Math.min(NY - 1, j + 1));
          const ax = P[r * 3] - P[l * 3], ay = P[r * 3 + 1] - P[l * 3 + 1], az = P[r * 3 + 2] - P[l * 3 + 2];
          const bx = P[u * 3] - P[d * 3], by = P[u * 3 + 1] - P[d * 3 + 1], bz = P[u * 3 + 2] - P[d * 3 + 2];
          // across x up: with the group turned to face backwards this points
          // away from the figure, which is the outer face.
          let nx = ay * bz - az * by, ny = az * bx - ax * bz, nz = ax * by - ay * bx;
          const len = Math.hypot(nx, ny, nz) || 1;
          N[a * 3] = nx / len; N[a * 3 + 1] = ny / len; N[a * 3 + 2] = nz / len;
        }
      }
    };
    // Which way round "outward" is, fixed once from the rest pose: the outer
    // face's normal points away from the body (-z in the figure's frame).
    normals();
    const flip = N[idx(1, 1) * 3 + 2] > 0 ? -1 : 1;

    const writeMesh = () => {
      normals();
      for (let k = 0; k < verts.length; k++) {
        const [a, side] = verts[k];
        const o = side * flip * THICK / 2;
        v.set(P[a * 3] + N[a * 3] * o, P[a * 3 + 1] + N[a * 3 + 1] * o, P[a * 3 + 2] + N[a * 3 + 2] * o).applyMatrix4(toGroup);
        posAttr.setXYZ(k, v.x, v.y, v.z);
      }
      posAttr.needsUpdate = true;
      geo.computeVertexNormals();
      geo.computeBoundingSphere();
    };

    // ── the simulation ──
    const gDir = new V3(), gTmp = new V3(), inv = new M4();
    let lastW = 0, speed = 0;
    const collide = (a) => {
      const k = a * 3;
      const x = P[k], y = P[k + 1], z = P[k + 2];
      if (y > BODY.yTop || y < BODY.yBottom || Math.abs(x) > BODY.x || z > BODY.zFront || z < BODY.zBack) return;
      // Out through the nearest face of the body.
      const dBack = z - BODY.zBack, dFront = BODY.zFront - z, dSide = BODY.x - Math.abs(x);
      const m = Math.min(dBack, dFront, dSide);
      if (m === dBack) P[k + 2] = BODY.zBack;
      else if (m === dFront) P[k + 2] = BODY.zFront;
      else P[k] = Math.sign(x || 1) * BODY.x;
    };
    function substep(w, alpha, h) {
      const h2 = h * h;
      speed = 0;
      for (let a = NX; a < n; a++) {          // the top row is pinned
        const k = a * 3;
        const x = P[k], y = P[k + 1], z = P[k + 2];
        const vx = (x - Q[k]) / h, vz = (z - Q[k + 2]) / h;
        // The figure's frame turns at w about its own y. Centrifugal pushes
        // out from the axis, Coriolis turns motion sideways, and the turn
        // speeding up or slowing down drags the cloth the other way.
        const ax = gDir.x * GRAVITY + w * w * x - 2 * w * vz - alpha * z;
        const ay = gDir.y * GRAVITY;
        const az = gDir.z * GRAVITY + w * w * z + 2 * w * vx + alpha * x;
        const nx = x + (x - Q[k]) * DRAG + ax * h2;
        const ny = y + (y - Q[k + 1]) * DRAG + ay * h2;
        const nz = z + (z - Q[k + 2]) * DRAG + az * h2;
        Q[k] = x; Q[k + 1] = y; Q[k + 2] = z;
        P[k] = nx; P[k + 1] = ny; P[k + 2] = nz;
      }
      pinTop();
      for (let it = 0; it < ITER; it++) {
        for (const [a, b, len, kk] of cons) {
          const ka = a * 3, kb = b * 3;
          const dx = P[kb] - P[ka], dy = P[kb + 1] - P[ka + 1], dz = P[kb + 2] - P[ka + 2];
          const d = Math.hypot(dx, dy, dz) || 1e-6;
          // Bend constraints only stop it folding up; they never pull it
          // straighter than it hangs.
          if (kk < 1 && kk !== 0.8 && d >= len) continue;
          const diff = ((d - len) / d) * kk;
          const pa = a < NX ? 0 : (b < NX ? 1 : 0.5), pb = b < NX ? 0 : (a < NX ? 1 : 0.5);
          P[ka] += dx * diff * pa; P[ka + 1] += dy * diff * pa; P[ka + 2] += dz * diff * pa;
          P[kb] -= dx * diff * pb; P[kb + 1] -= dy * diff * pb; P[kb + 2] -= dz * diff * pb;
        }
        for (let a = NX; a < n; a++) collide(a);
      }
      for (let a = NX; a < n; a++) {
        const k = a * 3;
        speed = Math.max(speed, Math.hypot(P[k] - Q[k], P[k + 1] - Q[k + 1], P[k + 2] - Q[k + 2]) / h);
      }
    }

    const cloth = {
      mesh,
      rested: true,
      step(omega, dt) {
        const w = Number.isFinite(omega) ? omega : 0;
        dt = Math.min(Math.max(dt || 0, 0), 0.1);
        refreshMatrices();
        // Down, in the figure's frame (it can lean: flying lays it flat).
        const parent = group.parent;
        if (parent) {
          parent.updateMatrixWorld(true);
          gTmp.set(0, -1, 0);
          gDir.copy(gTmp).transformDirection(inv.copy(parent.matrixWorld).invert());
        } else gDir.set(0, -1, 0);
        const alpha = dt > 0 ? Math.max(-80, Math.min(80, (w - lastW) / dt)) : 0;
        lastW = w;
        const steps = Math.min(MAX_SUBSTEPS, Math.max(1, Math.round(dt / SUB)));
        const h = dt > 0 ? dt / steps : SUB;
        for (let s = 0; s < steps; s++) substep(w, alpha, h);
        writeMesh();
        cloth.rested = speed < 2.5 && Math.abs(w) < 0.05;
      },
      // Straight to hanging still, as after a long rest.
      settle() {
        for (let s = 0; s < 360; s++) { refreshMatrices(); gDir.set(0, -1, 0); substep(0, 0, SUB); }
        writeMesh();
        cloth.rested = true;
      },
    };
    group._cloth = cloth;
    cloth.settle();
    return cloth;
  }

  window.CapeCloth = { ensure };
})();
