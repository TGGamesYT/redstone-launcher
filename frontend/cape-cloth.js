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
  // How far the cloth's surface is kept off the model: a quarter of a pixel.
  // Closer, the two surfaces fought over the same pixels and the cape
  // flickered where it lay flat on the back.
  const CLEAR = 0.25;
  // The top edge hangs this far below the shoulder line. At the line itself
  // the cape's top corner, a pixel thick and tilted, stood a seventh of a
  // pixel inside the head even at rest, and anything near the top that moved
  // was in it; below the head and its clearance the whole head is clear.
  const DROP = 0.85;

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
    // Any face of the box: its texture coordinates as a linear function of the
    // box coordinates (x, y, z), fitted to that face's own corners. The edges
    // of the sheet use the box's edge faces -- the one-pixel strips of the
    // texture around the cape -- rather than smearing across from one big face
    // to the other, which sampled whatever lay between them.
    const fitFace = (axis, sign) => {
      const pos = box.geometry.getAttribute('position'), uv = box.geometry.getAttribute('uv');
      const half = { x: W / 2, y: H / 2, z: THICK / 2 }[axis];
      const get = { x: (i) => pos.getX(i), y: (i) => pos.getY(i), z: (i) => pos.getZ(i) }[axis];
      const others = ['x', 'y', 'z'].filter(a => a !== axis);
      const at = (i) => others.map(a => ({ x: pos.getX(i), y: pos.getY(i), z: pos.getZ(i) })[a]);
      // The box shares no vertex between faces (each face has its own four),
      // so the face is the four vertices on that plane with this face's UVs:
      // taken in groups of four, as BoxGeometry writes them.
      for (let f = 0; f < pos.count; f += 4) {
        let on = true;
        for (let k = 0; k < 4; k++) if (Math.abs(get(f + k) - sign * half) > 1e-3) { on = false; break; }
        if (!on) continue;
        const pts = [0, 1, 2, 3].map(k => [...at(f + k), uv.getX(f + k), uv.getY(f + k)]);
        // u and v each linear in the two in-plane coordinates.
        const solve = (col) => {
          const [a, b, c] = pts;
          const det = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
          if (Math.abs(det) < 1e-9) return null;
          const k1 = ((b[col] - a[col]) * (c[1] - a[1]) - (c[col] - a[col]) * (b[1] - a[1])) / det;
          const k2 = ((c[col] - a[col]) * (b[0] - a[0]) - (b[col] - a[col]) * (c[0] - a[0])) / det;
          return (p, q) => a[col] + k1 * (p - a[0]) + k2 * (q - a[1]);
        };
        const fu = solve(2), fv = solve(3);
        if (!fu || !fv) continue;
        return (x, y, z) => {
          const c = { x, y, z };
          const [p, q] = others.map(o => c[o]);
          return [fu(p, q), fv(p, q)];
        };
      }
      return null;
    };
    const uvTop = fitFace('y', 1), uvBottom = fitFace('y', -1);
    const uvLeft = fitFace('x', -1), uvRight = fitFace('x', 1);

    // ── the grid ──
    // Grid point (i, j): i across from -W/2 to W/2, j down from the top. In
    // the cape group's coordinates it hangs at (x, -y, THICK/2): the box sits
    // at (0, -8, 0.5) with its top edge on the group's origin.
    const n = NX * NY;
    const P = new Float32Array(n * 3), Q = new Float32Array(n * 3);   // now, before
    const restLocal = [];
    for (let j = 0; j < NY; j++) {
      for (let i = 0; i < NX; i++) {
        restLocal.push([-W / 2 + (W * i) / (NX - 1), -DROP - (H * j) / (NY - 1), THICK / 2 + CLEAR]);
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
          pushV(idx(i, j), side, map(r[0], r[1] + DROP + H / 2));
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
    // Edges: a strip of their own vertices along each border, outer side to
    // inner side, textured from the box's own edge face. Their own, so the
    // faces' normals are not averaged into the edges either.
    const edge = (list, map) => {
      if (!map) return;
      const base = verts.length;
      for (const a of list) {
        const r = restLocal[a];
        const bx = r[0], by = r[1] + DROP + H / 2;
        // Just inside the edge face, so a texel of the strip is sampled
        // rather than the border between it and the next one.
        pushV(a, 1, map(bx * 0.999, by * 0.999 + 0, THICK / 2 * 0.98));
        pushV(a, -1, map(bx * 0.999, by * 0.999 + 0, -THICK / 2 * 0.98));
      }
      for (let k = 0; k + 1 < list.length; k++) {
        const o0 = base + 2 * k, i0 = o0 + 1, o1 = base + 2 * (k + 1), i1 = o1 + 1;
        tris.push(o0, i0, o1, o1, i0, i1);
      }
    };
    const col = (i) => Array.from({ length: NY }, (_, j) => idx(i, j));
    const row = (j) => Array.from({ length: NX }, (_, i) => idx(i, j));
    edge(col(0), uvLeft); edge(col(NX - 1), uvRight); edge(row(0), uvTop); edge(row(NY - 1), uvBottom);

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
    let lastWv = [0, 0, 0], speed = 0;
    // The figure's orientation as the camera sees it, last frame and now. The
    // camera is in skinview3d's scene; the figure is the cape's parent.
    const Quat = group.quaternion.constructor;
    const qPrev = new Quat(), qNow = new Quat(), qd = new Quat(), mTmp = new M4();
    let havePrev = false;
    const findCamera = () => {
      let o = group;
      while (o.parent) o = o.parent;
      let cam = null;
      o.traverse((c) => { if (!cam && c.isCamera) cam = c; });
      return cam;
    };
    let camera = null;
    // A turn bigger than this in one frame is a jump, not a turn: pooled
    // renders show one card's last angle and the next one's first back to
    // back (the spin code ignores those the same way).
    const JUMP = 0.35;
    function measureTurn(dt) {
      if (!camera) camera = findCamera();
      const fig = group.parent;
      if (!camera || !fig || !(dt > 0)) return [0, 0, 0];
      camera.updateMatrixWorld(true);
      mTmp.multiplyMatrices(camera.matrixWorldInverse, fig.matrixWorld);
      qNow.setFromRotationMatrix(mTmp);
      if (!havePrev) { qPrev.copy(qNow); havePrev = true; return [0, 0, 0]; }
      // The change, in the figure's own frame: prev^-1 * now.
      qd.copy(qPrev).invert().multiply(qNow);
      qPrev.copy(qNow);
      if (qd.w < 0) { qd.x = -qd.x; qd.y = -qd.y; qd.z = -qd.z; qd.w = -qd.w; }
      const angle = 2 * Math.acos(Math.min(1, qd.w));
      if (angle < 1e-6 || angle > JUMP) return [0, 0, 0];
      const sin = Math.sqrt(1 - qd.w * qd.w) || 1;
      const k = angle / sin / dt;
      return [qd.x * k, qd.y * k, qd.z * k];
    }
    // ── what it cannot go through ──
    // Boxes around the head, the body and the legs, measured off the model
    // each step in the figure's frame -- the head turns and bobs -- and made
    // larger by the cloth's half thickness and its clearance, since what is
    // kept outside them is the middle of the sheet. The head is measured with
    // its hat layer, which stands out from it; the body and legs without their
    // jacket layers, as before, or the cape would stand off the back. Arms
    // are left out: they swing through where the cape hangs and would snag it.
    const PAD = THICK / 2 + CLEAR;
    const boxes = [];
    const bMin = new V3(), bMax = new V3(), bv = new V3(), rel = new M4(), figInv = new M4();
    const measureBoxes = () => {
      boxes.length = 0;
      // The cloth is simulated in its parent's frame -- which the animation
      // code makes the body, not the player -- so the boxes are measured in
      // that frame. The model is found by walking up to whatever holds `skin`.
      const frame = group.parent;
      let player = frame;
      while (player && !player.skin) player = player.parent;
      const skin = player && player.skin;
      if (!frame || !skin) return;
      player.updateMatrixWorld(true);
      figInv.copy(frame.matrixWorld).invert();
      const boxOf = (parts, outer) => {
        bMin.set(Infinity, Infinity, Infinity); bMax.set(-Infinity, -Infinity, -Infinity);
        for (const part of parts) {
          if (!part) continue;
          for (const layer of [part.innerLayer, outer ? part.outerLayer : null]) {
            if (!layer || !layer.geometry) continue;
            rel.multiplyMatrices(figInv, layer.matrixWorld);
            const pos = layer.geometry.getAttribute('position');
            for (let i = 0; i < pos.count; i++) {
              bv.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(rel);
              bMin.min(bv); bMax.max(bv);
            }
          }
        }
        if (bMin.x > bMax.x) return;
        boxes.push([bMin.x - PAD, bMin.y - PAD, bMin.z - PAD, bMax.x + PAD, bMax.y + PAD, bMax.z + PAD]);
      };
      boxOf([skin.head], true);
      // The head's box stops just above the cape's pinned top edge. Padded
      // like the rest it reached down past the shoulders, so the cape began
      // half inside it, and anything near the top that moved at all was in.
      if (boxes.length) {
        let pinTopY = -Infinity;
        for (let i = 0; i < NX; i++) pinTopY = Math.max(pinTopY, P[idx(i, 0) * 3 + 1]);
        boxes[0][1] = Math.max(boxes[0][1], pinTopY + 0.05);
      }
      boxOf([skin.body], false);
      boxOf([skin.leftLeg, skin.rightLeg], false);
    };
    // Out of a box through the face it came in by: where it was before this
    // step says which side it was on. Through the NEAREST face instead, a
    // point that had crept into the head from below near its back corner
    // could be put out behind the head -- or above it -- and the cloth then
    // hung through the head from there. Nearest face only for a point that
    // was already inside.
    const collide = (a) => {
      const k = a * 3;
      for (const [x0, y0, z0, x1, y1, z1] of boxes) {
        const x = P[k], y = P[k + 1], z = P[k + 2];
        if (x <= x0 || x >= x1 || y <= y0 || y >= y1 || z <= z0 || z >= z1) continue;
        const px = Q[k], py = Q[k + 1], pz = Q[k + 2];
        // Faces the point was outside of a step ago, with how deep it is now.
        const came = [];
        if (px <= x0) came.push([0, x - x0]); if (px >= x1) came.push([1, x1 - x]);
        if (py <= y0) came.push([2, y - y0]); if (py >= y1) came.push([3, y1 - y]);
        if (pz <= z0) came.push([4, z - z0]); if (pz >= z1) came.push([5, z1 - z]);
        let m;
        if (came.length) {
          came.sort((p, q) => p[1] - q[1]);
          m = came[0][0];
        } else {
          const d = [x - x0, x1 - x, y - y0, y1 - y, z - z0, z1 - z];
          m = 0;
          for (let i = 1; i < 6; i++) if (d[i] < d[m]) m = i;
        }
        if (m === 0) P[k] = x0; else if (m === 1) P[k] = x1;
        else if (m === 2) P[k + 1] = y0; else if (m === 3) P[k + 1] = y1;
        else if (m === 4) P[k + 2] = z0; else P[k + 2] = z1;
      }
    };
    // One step in the figure's frame, which turns at angular velocity
    // W = (wx, wy, wz) and speeds up or slows at A: centrifugal (-W x (W x r))
    // throws the cloth out from the axis, Coriolis (-2 W x v) turns its motion
    // aside, and the change of turn (-A x r) drags it the other way.
    function substep(W, A, h) {
      const h2 = h * h;
      speed = 0;
      const [wx, wy, wz] = W, [axx, axy, axz] = A;
      for (let a = NX; a < n; a++) {          // the top row is pinned
        const k = a * 3;
        const x = P[k], y = P[k + 1], z = P[k + 2];
        const vx = (x - Q[k]) / h, vy = (y - Q[k + 1]) / h, vz = (z - Q[k + 2]) / h;
        // W x r, then W x (W x r)
        const cx = wy * z - wz * y, cy = wz * x - wx * z, cz = wx * y - wy * x;
        const ccx = wy * cz - wz * cy, ccy = wz * cx - wx * cz, ccz = wx * cy - wy * cx;
        // W x v
        const vx2 = wy * vz - wz * vy, vy2 = wz * vx - wx * vz, vz2 = wx * vy - wy * vx;
        // A x r
        const ex = axy * z - axz * y, ey = axz * x - axx * z, ez = axx * y - axy * x;
        const ax = gDir.x * GRAVITY - ccx - 2 * vx2 - ex;
        const ay = gDir.y * GRAVITY - ccy - 2 * vy2 - ey;
        const az = gDir.z * GRAVITY - ccz - 2 * vz2 - ez;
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
      // `omega` is accepted for callers but not needed: the turn is measured
      // here, as the figure's turn relative to the camera. That is the same
      // whether the figure turns or the camera orbits it, sideways or up and
      // down -- the spin code only ever knew the sideways part.
      step(omega, dt) {
        dt = Math.min(Math.max(dt || 0, 0), 0.1);
        refreshMatrices();
        // Down, in the figure's frame (it can lean: flying lays it flat).
        const parent = group.parent;
        if (parent) {
          parent.updateMatrixWorld(true);
          gTmp.set(0, -1, 0);
          gDir.copy(gTmp).transformDirection(inv.copy(parent.matrixWorld).invert());
        } else gDir.set(0, -1, 0);
        measureBoxes();
        const W = measureTurn(dt);
        const A = dt > 0 ? W.map((w, i) => Math.max(-80, Math.min(80, (w - lastWv[i]) / dt))) : [0, 0, 0];
        lastWv = W;
        const steps = Math.min(MAX_SUBSTEPS, Math.max(1, Math.round(dt / SUB)));
        const h = dt > 0 ? dt / steps : SUB;
        for (let s = 0; s < steps; s++) substep(W, A, h);
        writeMesh();
        cloth.rested = speed < 2.5 && Math.hypot(W[0], W[1], W[2]) < 0.05;
      },
      // Straight to hanging still, as after a long rest.
      settle() {
        measureBoxes();
        for (let s = 0; s < 360; s++) { refreshMatrices(); gDir.set(0, -1, 0); substep([0, 0, 0], [0, 0, 0], SUB); }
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
