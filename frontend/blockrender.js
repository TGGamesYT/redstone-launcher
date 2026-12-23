/**
 * Draws a Minecraft block or item model as an isometric icon.
 *
 * The main process reads the model out of the instance's assets and flattens it
 * (backend/model-assets.js); this takes that description and makes a picture of
 * it, in the style of the wiki's isometric renders: a true isometric view, the
 * top face lit, the left face at base brightness, the right face shaded.
 *
 *   await BlockRender.render(flat, { size, rotX, rotY, uvlock })  -> data: URL
 *
 * `flat` is { kind: 'elements' | 'layers', elements, textures, layers }, where
 * `textures` maps each key to { url, width, height, frames }.
 *
 * Notes on the format, since they are all places it is easy to get wrong:
 *
 *  - Model space is 0..16 on each axis with the block's origin at its corner,
 *    so the centre is (8,8,8). Elements may stick out past that; nothing here
 *    assumes a 16-cube.
 *  - A face's `uv` is [u1, v1, u2, v2] in 0..16 of the TEXTURE, with v running
 *    DOWNWARD — the opposite of three.js, where v runs up from the bottom.
 *  - An animated texture is a vertical strip of square frames. A still picture
 *    of one is its first frame, i.e. the top 1/frames of the image, which is
 *    folded into the v coordinate rather than cropping the image.
 *  - `rotation` on a face is 0/90/180/270 and turns the texture, not the face.
 *  - Shading is per direction and flat, not a light source: up 1.0, down 0.5,
 *    north/south 0.8, east/west 0.6 — Minecraft's own numbers. The camera is
 *    placed so that +Y is the top, +Z is the left face and +X is the right one,
 *    which is what makes those numbers come out as "top lit, right shaded".
 *    `"shade": false` on a face turns it off, as in the game.
 */
(function () {
  if (window.BlockRender) return;

  let _three = null;
  const loadThree = () => (_three || (_three = import('./three.module.js')));

  // Minecraft's per-direction brightness.
  const SHADE = { up: 1.0, down: 0.5, north: 0.8, south: 0.8, east: 0.6, west: 0.6 };
  // BoxGeometry's material slots, in order: +X, -X, +Y, -Y, +Z, -Z.
  const SLOT_DIR = ['east', 'west', 'up', 'down', 'south', 'north'];
  const DIR_NORMAL = {
    east: [1, 0, 0], west: [-1, 0, 0],
    up: [0, 1, 0], down: [0, -1, 0],
    south: [0, 0, 1], north: [0, 0, -1],
  };
  // Which two model axes a face's default UV comes from, and which way round.
  // Straight out of the format: a north face reads x right-to-left, an east
  // face reads z right-to-left, and so on.
  const DEFAULT_UV = {
    north: (f, t) => [16 - t[0], 16 - t[1], 16 - f[0], 16 - f[1]],
    south: (f, t) => [f[0], 16 - t[1], t[0], 16 - f[1]],
    west: (f, t) => [f[2], 16 - t[1], t[2], 16 - f[1]],
    east: (f, t) => [16 - t[2], 16 - t[1], 16 - f[2], 16 - f[1]],
    up: (f, t) => [f[0], f[2], t[0], t[2]],
    down: (f, t) => [f[0], 16 - t[2], t[0], 16 - f[2]],
  };

  // A zero-thickness element (a plant's crossed planes) would put two faces in
  // exactly the same place and let them fight over which is in front.
  const MIN_THICK = 0.002;

  // A face with a `tintindex` is drawn greyscale and coloured by the game from
  // the biome — grass, leaves, vines, stems. Without a tint, a grass block's
  // top and a patch of short grass come out a dead grey, which is not what
  // anyone means by a picture of grass. There is no biome here, so this is
  // Minecraft's own plains colour, which is what the wiki's renders use too.
  // (Tints that are not foliage — redstone dust, water — are rare enough among
  // blocks that getting those slightly wrong is the better trade.)
  const DEFAULT_TINT = [0x91 / 255, 0xBD / 255, 0x59 / 255];
  // A face says it is tinted by carrying a `tintindex`, and that is the whole
  // test. It used to be gated on the texture being nearly grey as well, which
  // left jungle leaves, water and some of the grasses flatly grey -- they are
  // greyish but not grey enough for the number that had been picked.
  //
  // What the model data cannot tell apart is cherry, azalea and pale oak
  // leaves, which inherit `tintindex` from block/leaves and are NOT tinted by
  // the game: every leaf block shares one model file, so there is nothing in
  // it that separates them. A texture that is already properly coloured is
  // therefore left alone. The number is the median pixel's saturation (see
  // model-assets.js): pale oak leaves sit at 0.060 and cherry at 0.301, where
  // oak leaves are 0.016 and jungle leaves 0.007.
  const TINT_MAX_SATURATION = 0.04;
  const wantsTint = (face, spec, opts, flat) =>
    opts.tint !== false
    && ((face.tintindex != null && face.tintindex >= 0) || (flat && flat.tintAll))
    && !(spec && typeof spec.saturation === 'number' && spec.saturation > TINT_MAX_SATURATION);

  function textureKey(name, textures) {
    // A face's texture is "#key"; the flattened map is already keyed by name
    // with the references resolved, so "#all" means textures.all.
    const k = String(name || '').replace(/^#/, '');
    return textures[k] || null;
  }

  // Is anything in this image part-way see-through? Minecraft's textures are
  // overwhelmingly cutout — every pixel either solid or absent — and those want
  // to be drawn as cutouts. A few are genuinely translucent: the breeze's wind
  // is white at a third to three quarters opacity and nothing else, and drawing
  // that as a cutout turns a draught into grey slabs that hide the mob behind
  // them.
  //
  // Measured once per image, from the image itself, because nothing in the
  // model data says it.
  // ...and WHERE in the image it is, because one sheet can hold both.
  //
  // A slime is a solid body inside a translucent cube and the two are painted
  // on one 64x32: the body, its eyes and its mouth out of the opaque part, the
  // gel out of the part at two thirds alpha. Asking the sheet as a whole makes
  // the eyes translucent too, and a translucent surface writes no depth, so
  // the eyes landed on top of the gel in front of them however the gel was
  // drawn. The answer is per BOX: what does the unwrap this face uses actually
  // contain?
  function alphaMap(img) {
    try {
      const w = img.naturalWidth || img.width, h = img.naturalHeight || img.height;
      if (!w || !h || w * h > 1024 * 1024) return null;
      const cv = document.createElement('canvas');
      cv.width = w; cv.height = h;
      const cx = cv.getContext('2d', { willReadFrequently: true });
      cx.drawImage(img, 0, 0);
      const d = cx.getImageData(0, 0, w, h).data;
      const part = new Uint8Array(w * h);
      let partN = 0, solidN = 0;
      for (let i = 0, p = 0; i < d.length; i += 4, p++) {
        const a = d[i + 3];
        if (a >= 250) solidN++;
        else if (a > 8) { part[p] = 1; partN++; }
      }
      return { w, h, part, partN, solidN };
    } catch { return null; }
  }

  // Is this part of the sheet painted see-through? A stray part-way pixel is
  // an antialiased edge somebody left in, not an intent to be see-through, so
  // it has to be a good fraction of what the region shows.
  function regionTranslucent(map, u1, v1, u2, v2) {
    if (!map || !map.partN) return false;
    // UVs are 0..16 of the texture, and may run either way round.
    const x0 = Math.max(0, Math.floor(Math.min(u1, u2) / 16 * map.w));
    const x1 = Math.min(map.w, Math.ceil(Math.max(u1, u2) / 16 * map.w));
    const y0 = Math.max(0, Math.floor(Math.min(v1, v2) / 16 * map.h));
    const y1 = Math.min(map.h, Math.ceil(Math.max(v1, v2) / 16 * map.h));
    if (x1 <= x0 || y1 <= y0) return false;
    let part = 0, n = 0;
    for (let y = y0; y < y1; y++) {
      for (let x = x0; x < x1; x++) { if (map.part[y * map.w + x]) part++; n++; }
    }
    return part > 0 && part >= n * 0.25;
  }

  async function makeTexture(THREE, spec, cache) {
    if (!spec || !spec.url) return null;
    if (cache.has(spec.url)) return cache.get(spec.url);
    const p = new Promise((res) => {
      const loader = new THREE.TextureLoader();
      loader.load(spec.url, (t) => {
        // Pixel art, so nothing is interpolated and no mip chain is built —
        // a mipped 16px texture at icon size turns to mush.
        t.magFilter = THREE.NearestFilter;
        t.minFilter = THREE.NearestFilter;
        t.generateMipmaps = false;
        t.colorSpace = THREE.SRGBColorSpace;
        t.wrapS = t.wrapT = THREE.ClampToEdgeWrapping;
        t.userData.alpha = alphaMap(t.image);
        res(t);
      }, undefined, () => res(null));
    });
    cache.set(spec.url, p);
    return p;
  }

  // Write one face's UVs into a BoxGeometry's uv attribute.
  //
  // The four corners of a box face, in BoxGeometry's vertex order, are
  // top-left, top-right, bottom-left, bottom-right of that face as the format
  // describes it, so [u1,v1] is the first corner and [u2,v2] the last.
  function setFaceUv(uvAttr, slot, uv, rotation, frames) {
    const [u1, v1, u2, v2] = uv;
    const f = Math.max(1, frames || 1);
    // 0..16 -> 0..1, and v flipped because three counts up from the bottom.
    // Dividing v by the frame count keeps it inside the first frame of an
    // animated strip.
    const U = (u) => u / 16;
    const V = (v) => 1 - (v / 16) / f;
    // corners: TL, TR, BR, BL
    let c = [[U(u1), V(v1)], [U(u2), V(v1)], [U(u2), V(v2)], [U(u1), V(v2)]];
    const turns = ((Math.round((rotation || 0) / 90) % 4) + 4) % 4;
    for (let i = 0; i < turns; i++) c = [c[3], c[0], c[1], c[2]];
    // BoxGeometry's per-face vertex order is TL, TR, BL, BR.
    const order = [c[0], c[1], c[3], c[2]];
    const base = slot * 4;
    for (let i = 0; i < 4; i++) uvAttr.setXY(base + i, order[i][0], order[i][1]);
  }

  // The world direction a face ends up pointing, once the element's own
  // rotation has been applied, snapped to the nearest axis — which is what
  // decides its shade.
  // How squarely a face is turned towards the camera, 0..1.
  //
  // The camera always looks down the (1,1,1) diagonal, so "towards it" is that
  // same direction. 1 is head-on, 0 is edge-on or facing away.
  function facingCamera(THREE, dir, quat) {
    const n = DIR_NORMAL[dir];
    const v = new THREE.Vector3(n[0], n[1], n[2]).applyQuaternion(quat);
    const k = 1 / Math.sqrt(3);
    return Math.max(0, v.x * k + v.y * k + v.z * k);
  }

  function shadedDir(THREE, dir, quat) {
    const n = DIR_NORMAL[dir];
    const v = new THREE.Vector3(n[0], n[1], n[2]).applyQuaternion(quat);
    const a = [Math.abs(v.x), Math.abs(v.y), Math.abs(v.z)];
    const i = a.indexOf(Math.max(...a));
    if (i === 1) return v.y >= 0 ? 'up' : 'down';
    if (i === 0) return v.x >= 0 ? 'east' : 'west';
    return v.z >= 0 ? 'south' : 'north';
  }

  // The box of actually-drawn pixels on a rendered canvas, or null. The canvas
  // is a WebGL one, so it is copied onto a 2d canvas to be read — which needs
  // the renderer's preserveDrawingBuffer, and has it.
  function contentBox(canvas) {
    const n = canvas.width;
    let d;
    try {
      const scratch = document.createElement('canvas');
      scratch.width = n; scratch.height = canvas.height;
      const sx = scratch.getContext('2d', { willReadFrequently: true });
      sx.drawImage(canvas, 0, 0);
      d = sx.getImageData(0, 0, n, canvas.height).data;
    } catch { return null; }
    let minX = n, minY = n, maxX = -1, maxY = -1;
    for (let y = 0; y < canvas.height; y++) {
      for (let x = 0; x < n; x++) {
        if (d[(y * n + x) * 4 + 3] < 8) continue;
        if (x < minX) minX = x;
        if (x > maxX) maxX = x;
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
      }
    }
    return maxX < 0 ? null : { minX, minY, maxX, maxY };
  }

  // One renderer, kept. A new WebGL context for every picture threw away
  // every shader it had compiled, and compiling the shadow pass again was
  // most of the time a render took (360 ms of software GL, 120 without a
  // shadow) -- which is the lag between moving a slider and seeing it. Kept,
  // a render after the first reuses them. Renders take turns on it.
  let shared = null;
  function sharedRenderer(THREE, size) {
    if (shared && shared.renderer.getContext().isContextLost()) shared = null;
    if (!shared) {
      const canvas = document.createElement('canvas');
      const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: true, preserveDrawingBuffer: true });
      shared = { canvas, renderer };
    }
    const { canvas, renderer } = shared;
    canvas.width = canvas.height = size;
    renderer.setClearColor(0x000000, 0);
    renderer.setSize(size, size, false);
    renderer.shadowMap.enabled = false;
    return shared;
  }
  let turn = Promise.resolve();
  let lastFrame = null;

  async function renderElements(THREE, flat, opts) {
    const size = Math.max(16, Math.min(1024, opts.size || 256));
    const { canvas, renderer } = sharedRenderer(THREE, size);

    const scene = new THREE.Scene();
    const root = new THREE.Group();
    // Model space is 0..16 with the origin at a corner; put the block's middle
    // at the world origin so rotations turn it about its own centre.
    const inner = new THREE.Group();
    // A block's space is 0..16 with the origin at a corner, so its middle has
    // to be brought to the world origin for rotations to turn it about itself.
    // An entity's is already centred on its own pivot and carries its own
    // transforms, so it is left where it is.
    if (flat.space !== 'entity') inner.position.set(-8, -8, -8);
    root.add(inner);
    scene.add(root);

    // The blockstate variant's rotation. Minecraft turns the model clockwise
    // seen from above for `y`, which is the other way round from three's
    // right-handed Y rotation.
    root.rotation.y = -(opts.rotY || 0) * Math.PI / 180;
    root.rotation.x = -(opts.rotX || 0) * Math.PI / 180;
    // Tilting it towards you, which is a different thing from the model's own
    // x rotation above.
    //
    // That one is Minecraft's: a blockstate says "this model is rotated 90
    // about x" and it means about the world's x axis, before anything else.
    // Applying a person's tilt the same way tipped the model about an axis
    // that runs diagonally across the screen, so a turned model went sideways
    // instead of leaning back -- "it tilts from the original angle rather than
    // the current one". A tilt is about the screen's horizontal, which for a
    // camera looking down the (1,1,1) diagonal is (1,0,-1), and it is applied
    // last, over whatever the model has already been turned to.
    if (opts.tilt) {
      const axis = new THREE.Vector3(1, 0, -1).normalize();
      const q = new THREE.Quaternion().setFromAxisAngle(axis, -opts.tilt * Math.PI / 180);
      root.quaternion.premultiply(q);
    }

    // Where the light comes from, as a direction in the model's world: the
    // same for the shadow it casts and for how its faces are lit, so a face
    // turned away from it is the dark side of the shadow it throws.
    // `lightFrom` is [x, y, z]; by default above and behind the model as it
    // is looked at, so the shadow falls forward where it can be seen.
    const castK = Math.max(0, Math.min(1, Number(opts.castShadow) || 0));
    const lightFrom = (() => {
      const v = Array.isArray(opts.lightFrom) && opts.lightFrom.length === 3 ? opts.lightFrom : [-0.55, 1.5, -0.2];
      const t = new THREE.Vector3(+v[0] || 0, +v[1] || 0, +v[2] || 0);
      if (t.y < 0.05) t.y = 0.05;            // never from under the floor
      return t.normalize();
    })();

    const texCache = new Map();
    const disposables = [];
    // Things a mob only wears sometimes -- an iron golem's cracks, a
    // creeper's charge -- travel with the model but are not part of it, so
    // they are left out unless whoever is drawing asks for them. The adjust
    // dialog asks, and then decides for itself which are switched on.
    const all = Array.isArray(flat.elements) ? flat.elements : [];
    const elements = opts.overlays ? all : all.filter(el => !el.over);

    // Which elements are the two halves of a cross — grass, a fern, a sapling,
    // every small flower: a pair of upright planes, one with no width and one
    // with no depth, turned 45° about the same point.
    //
    // The game turns them so a plant reads from wherever you happen to be
    // standing in the world. This view is not wherever you happen to be
    // standing: it looks down the (1,1,1) diagonal, every time, and that turn
    // puts one plane exactly across the screen and the other exactly edge-on.
    // So a flower was ONE plane seen flat, stretched 41% wider by the
    // `rescale` that comes with the turn and squashed to 82% of its height by
    // the projection: a red disc on a stick, and a patch of short grass as a
    // wide low mat. Left unturned, the two planes meet the camera at equal
    // angles and it is a plant again.
    //
    // Only the pair, and only the 45° that lines it up with this view. A
    // single turned plane -- a brewing stand's bottle, a hanging sign's board
    // -- is left exactly where the model puts it.
    const unturned = new Set();
    {
      const pairs = new Map();
      elements.forEach((el, i) => {
        const r = el.rotation;
        if (!r || r.axis !== 'y' || Math.abs(Math.abs(Number(r.angle)) - 45) > 0.01) return;
        const f = (el.from || [0, 0, 0]).map(Number), t = (el.to || [16, 16, 16]).map(Number);
        const thinX = Math.abs(t[0] - f[0]) < 0.01, thinZ = Math.abs(t[2] - f[2]) < 0.01;
        if (thinX === thinZ) return;               // not a plane standing on edge
        const key = (r.origin || [8, 8, 8]).join(',');
        if (!pairs.has(key)) pairs.set(key, { x: [], z: [] });
        pairs.get(key)[thinX ? 'x' : 'z'].push(i);
      });
      for (const g of pairs.values()) {
        if (g.x.length && g.z.length) for (const i of [...g.x, ...g.z]) unturned.add(i);
      }
    }

    for (const [elIndex, el] of elements.entries()) {
      const from = (el.from || [0, 0, 0]).map(Number);
      const to = (el.to || [16, 16, 16]).map(Number);
      const dim = [0, 1, 2].map(i => Math.max(MIN_THICK, to[i] - from[i]));
      const geo = new THREE.BoxGeometry(dim[0], dim[1], dim[2]);
      disposables.push(geo);

      const mesh = new THREE.Mesh(geo);
      mesh.position.set(
        from[0] + (to[0] - from[0]) / 2,
        from[1] + (to[1] - from[1]) / 2,
        from[2] + (to[2] - from[2]) / 2,
      );

      // An entity's box comes with a matrix instead — the part tree it hangs
      // off has already been walked and composed, which a single axis and
      // angle could not express.
      let holder = mesh;
      if (Array.isArray(el.transform) && el.transform.length === 16) {
        const g = new THREE.Group();
        g.matrixAutoUpdate = false;
        g.matrix.fromArray(el.transform);
        g.add(mesh);
        holder = g;
      } else if (el.rotation && el.rotation.axis && el.rotation.angle && !unturned.has(elIndex)) {
        const o = (el.rotation.origin || [8, 8, 8]).map(Number);
        const g = new THREE.Group();
        g.position.set(o[0], o[1], o[2]);
        mesh.position.sub(new THREE.Vector3(o[0], o[1], o[2]));
        const a = Number(el.rotation.angle) * Math.PI / 180;
        if (el.rotation.axis === 'x') g.rotation.x = a;
        else if (el.rotation.axis === 'y') g.rotation.y = a;
        else g.rotation.z = a;
        // `rescale` stretches the element so a 22.5 or 45 degree rotation still
        // meets its neighbours. 1/cos(angle) is the factor the game uses.
        if (el.rotation.rescale) {
          const k = 1 / Math.cos(Math.abs(a));
          if (el.rotation.axis === 'x') g.scale.set(k, 1, k);
          else if (el.rotation.axis === 'y') g.scale.set(k, 1, k);
          else g.scale.set(1, k, k);
        }
        g.add(mesh);
        holder = g;
      }
      inner.add(holder);
      holder.updateWorldMatrix(true, true);

      const uvAttr = geo.getAttribute('uv');
      const materials = [];
      const worldQuat = new THREE.Quaternion();
      mesh.getWorldQuaternion(worldQuat);

      for (let slot = 0; slot < 6; slot++) {
        const dir = SLOT_DIR[slot];
        const face = (el.faces || {})[dir];
        if (!face) {
          // A face the model does not declare is simply not there.
          const m = new THREE.MeshBasicMaterial({ visible: false });
          materials.push(m); disposables.push(m);
          continue;
        }
        const spec = textureKey(face.texture, flat.textures || {});
        const map = await makeTexture(THREE, spec, texCache);
        const frames = (spec && spec.frames) || 1;

        let uv = Array.isArray(face.uv) && face.uv.length === 4
          ? face.uv.map(Number)
          : DEFAULT_UV[dir](from, to);
        let rot = face.rotation || 0;
        // uvlock keeps a texture world-aligned when the variant turns the
        // model. For the up and down faces under a y rotation that is a turn
        // of the texture the other way, which covers logs, stairs, slabs and
        // most of what it is used for. The x-rotation case is not handled.
        if (opts.uvlock && opts.rotY) {
          if (dir === 'up') rot -= opts.rotY;
          else if (dir === 'down') rot += opts.rotY;
        }
        setFaceUv(uvAttr, slot, uv, rot, frames);

        // `shade` is an ELEMENT property in the format, not a face one —
        // block/cross and block/tinted_cross both turn it off on the element,
        // which is why every plant and sapling came out two shades too dark
        // when only the face was looked at. A face may still override it.
        // `shade: false` on the whole render is a picture that is not of a
        // block in a world: a background tile is a WALL, and a wall whose
        // top face is bright and whose sides are at 60% reads as a pile of
        // boxes rather than as the material. Every face at full brightness
        // is what the texture itself looks like.
        const shadeOff = opts.shade === false
          || face.shade === false || (face.shade === undefined && el.shade === false);
        // A model can also name the direction its shading should be taken
        // from, whatever way its faces actually point. Every cross -- grass,
        // saplings, mushrooms, the plant in a flower pot -- says "up", which
        // is full brightness, and is why they all came out two shades too
        // dark: their quads are turned 45 degrees and were being shaded as
        // though they faced north and west.
        const override = el.shade_direction_override || el.shadeDirectionOverride;
        const table = shadeOff ? 1
          : (override && SHADE[override] !== undefined ? SHADE[override]
            : SHADE[shadedDir(THREE, dir, worldQuat)]);
        // A face turned to look straight at you is lit, whatever direction it
        // happens to point in the world.
        //
        // The table is Minecraft's, and it is about a block sitting in a world
        // with the sun overhead: the top is bright, the sides less so. Here the
        // model can be turned to any angle, and a face brought round to face
        // the camera head-on was still being dimmed to 60% because it happened
        // to be pointing east -- so turning something to look at its front made
        // the front go dark. Taking whichever is brighter leaves the table
        // alone at the standing angle, where nothing points at the camera
        // (every face is 58% on, below its own table value), and lifts a face
        // only as it comes round to meet you.
        let shade = shadeOff ? 1 : Math.max(table, facingCamera(THREE, dir, worldQuat));
        // The lighting chosen for an icon: 'flat' is every face at full
        // brightness (the texture as it is), 'strong' the game's shading
        // pushed further, so the sides fall away into shadow. Anything else
        // is the game's own.
        if (opts.light === 'flat') shade = 1;
        else if (opts.light === 'strong' && !shadeOff) shade = Math.max(0.2, 1 - (1 - shade) * 1.9);
        // With a shadow cast, the faces are lit by the light that casts it:
        // bright where they face it, darker the further they turn away, and
        // darker overall the darker the shadow. Game lighting keeps half of
        // the game's own shading in it; Dramatic is the light alone.
        if (castK > 0 && opts.light !== 'flat' && !shadeOff) {
          const nv = DIR_NORMAL[dir];
          const n = new THREE.Vector3(nv[0], nv[1], nv[2]).applyQuaternion(worldQuat);
          const lam = Math.max(0, n.dot(lightFrom));
          const strong = opts.light === 'strong';
          const amb = 1 - (strong ? 0.8 : 0.6) * castK;
          const lit = amb + (1 - amb) * lam;
          shade = strong ? lit : (shade + lit) / 2;
        }
        // The factor is stated in sRGB, not in three's linear working space.
        // `new Color(0.8, 0.8, 0.8)` means 0.8 of LINEAR white, which comes out
        // at 231/255 rather than the 204/255 that "80% brightness" means
        // everywhere else — visibly too pale, and not what the game does.
        // The colour comes with the model: the game keeps a table of which
        // block is coloured from which biome map, and the backend has read
        // the right one out of the jar.
        const t = wantsTint(face, spec, opts, flat)
          ? (opts.tintColor || flat.tint || DEFAULT_TINT) : [1, 1, 1];
        const tint = new THREE.Color();
        tint.setRGB(shade * t[0], shade * t[1], shade * t[2], THREE.SRGBColorSpace);
        // A texture that is part-way see-through is drawn as what it is:
        // blended at its own opacity, and not writing depth, so what is behind
        // it shows through instead of being cut away.
        //
        // A cutout is opaque as far as the renderer is concerned — every pixel
        // of it either covers what is behind or is thrown away — and saying so
        // is what gets it drawn in the opaque pass, with depth written, before
        // anything blended. A see-through surface then goes in the pass after
        // it, back to front, over a depth buffer that already knows where
        // everything solid is. With everything in the blended pass instead, the
        // breeze's wind and the breeze itself raced: the two are on the same
        // centre, so nothing about where they sit decides the order, and
        // whichever went first cut the other away.
        //
        // Asked of the part of the sheet THIS face is unwrapped onto, not of
        // the sheet as a whole: a slime's body and its gel share one picture.
        const seeThrough = regionTranslucent(
          map && map.userData && map.userData.alpha, uv[0], uv[1], uv[2], uv[3]);
        // A charged creeper's crackle and the wither's shield are not paint on
        // the mob: the game scrolls them across it and ADDS them to what is
        // behind, so they read as a glow. Drawn as a skin, the wither's sheet
        // of little skull faces lands on its heads, which is what it looked
        // like. Added instead, it lights the mob up and leaves it recognisable.
        const glow = !!el.glow;
        const m = new THREE.MeshBasicMaterial({
          map: map || null,
          color: tint,
          blending: glow ? THREE.AdditiveBlending : THREE.NormalBlending,
          transparent: seeThrough || glow,
          // Cutout rather than blending, which is what leaves, grass and glass
          // panes need; without it their transparent corners punch holes in
          // whatever is behind them.
          alphaTest: (seeThrough || glow) ? 0 : 0.02,
          // Front faces only for a BLOCK, so it is not see-through. With both
          // sides drawn, glass and leaves showed the INSIDE of their own far
          // faces through their transparent parts, which reads as a wireframe
          // box rather than a block. A model that needs both sides says so by
          // declaring a face in each direction, which a cross-shaped plant
          // does — those still work, because a zero-thickness element is
          // given a hair of depth and so has two real faces.
          //
          // A mob is the other way about, and the game agrees: it draws them
          // with culling off. Their boxes are routinely painted on one side
          // only — a chicken's leg is a 3x5x3 box with a single one-pixel
          // column of art on its south face and nothing on the other three, an
          // axolotl's tail and a fish's fins are flat plates with one painted
          // side — so culling the back of that one painted face leaves the leg
          // visible from one direction and simply gone from the other.
          //
          // ...except a SEE-THROUGH one. A slime is a solid body inside a
          // translucent cube, and the cube's own far side, drawn both-sided
          // and writing no depth, came out over the body in front of it: the
          // back of the slime on top of its face. The reason for drawing both
          // sides is that a cutout box is routinely painted on one side only,
          // and a cutout is opaque -- it never shows what is behind it, so it
          // never had the problem. The game culls these too.
          side: (seeThrough && !opts.doubleSide) ? THREE.FrontSide
            : (opts.doubleSide || flat.space === 'entity')
              ? THREE.DoubleSide : THREE.FrontSide,
          depthWrite: !seeThrough && !glow,
        });
        if (!map) m.visible = false;      // a texture that could not be read
        materials.push(m); disposables.push(m);
      }
      uvAttr.needsUpdate = true;
      mesh.material = materials;
    }

    // A true isometric view: an orthographic camera down the (1,1,1) diagonal,
    // which puts the top, the +Z side and the +X side on screen at equal
    // angles. That is also what makes the shading table read as "top lit, left
    // plain, right shaded" — +Z lands on the left of the screen and +X on the
    // right.
    const box = new THREE.Box3().setFromObject(root);
    const centre = box.getCenter(new THREE.Vector3());

    // A real shadow, cast onto the ground it stands on: a light above and a
    // little behind, the model's own shape in its shadow map, and a floor
    // that is invisible except where the shadow falls on it. `castShadow` is
    // how dark, 0..1. The picture is framed to what is drawn (below), so the
    // shadow is framed in with it.
    const castShadow = castK;
    // What the picture is framed to: the model, and its shadow when it has one.
    const frameBox = box.clone();
    if (castShadow > 0) {
      renderer.shadowMap.enabled = true;
      // PCF rather than PCF-soft: it honours `radius`, which is the blur
      // at the shadow's edge.
      renderer.shadowMap.type = THREE.PCFShadowMap;
      const sz = box.getSize(new THREE.Vector3());
      const reach = Math.max(sz.x, sz.y, sz.z, 8);
      root.traverse((o) => {
        if (!o.isMesh) return;
        o.castShadow = true;
        // A cutout casts the shape of its pixels, not of its box: a leaf
        // block's shadow is dappled and a flower's is a flower. Only where the
        // element wears one texture all round -- the depth pass has one
        // material per mesh.
        const mats = Array.isArray(o.material) ? o.material : [o.material];
        const maps = [...new Set(mats.filter(m => m && m.visible !== false).map(m => m.map).filter(Boolean))];
        if (maps.length === 1) {
          const dm = new THREE.MeshDepthMaterial({ depthPacking: THREE.RGBADepthPacking, map: maps[0], alphaTest: 0.5,
            side: THREE.DoubleSide });
          o.customDepthMaterial = dm;
          disposables.push(dm);
        }
      });
      const floorGeo = new THREE.PlaneGeometry(reach * 8, reach * 8);
      const floorMat = new THREE.ShadowMaterial({ opacity: 0.25 + castShadow * 0.6 });
      disposables.push(floorGeo, floorMat);
      const floor = new THREE.Mesh(floorGeo, floorMat);
      floor.rotation.x = -Math.PI / 2;
      floor.position.set(centre.x, box.min.y - 0.01, centre.z);
      floor.receiveShadow = true;
      scene.add(floor);
      // From above, and from behind the model as you look at it, so the
      // shadow falls forward and to the side, where it can be seen.
      const sun = new THREE.DirectionalLight(0xffffff, 1);
      const from = lightFrom.clone();
      // Where the shadow lands: each corner of the model, slid down the
      // light's direction to the floor.
      const floorY = box.min.y;
      for (let i = 0; i < 8; i++) {
        const c = new THREE.Vector3((i & 1) ? box.max.x : box.min.x, (i & 2) ? box.max.y : box.min.y, (i & 4) ? box.max.z : box.min.z);
        const t = (c.y - floorY) / from.y;
        frameBox.expandByPoint(c.sub(from.clone().multiplyScalar(t)));
      }
      sun.position.copy(centre).add(from.clone().multiplyScalar(reach * 4));
      sun.target.position.copy(centre);
      sun.castShadow = true;
      // A rough pass while something is being dragged, the full one after.
      const mapSide = opts.quick ? 512 : 1024;
      sun.shadow.mapSize.set(mapSide, mapSide);
      sun.shadow.bias = -0.0004;
      sun.shadow.normalBias = 0.02;
      // How soft its edge is: `shadowBlur` 0 is a hard edge, 1 very soft.
      // PCF's radius widens the filter; the map is made coarser as well
      // past halfway, which is what softens it further than the filter can.
      const blurK = Number.isFinite(Number(opts.shadowBlur)) ? Math.max(0, Math.min(1, Number(opts.shadowBlur))) : 0.25;
      sun.shadow.radius = 0.5 + blurK * 14;
      if (blurK > 0.5) { const side = Math.round(mapSide / (1 + (blurK - 0.5) * 4)); sun.shadow.mapSize.set(side, side); }
      const sc = sun.shadow.camera;
      sc.left = -reach * 2.5; sc.right = reach * 2.5; sc.top = reach * 2.5; sc.bottom = -reach * 2.5;
      sc.near = 0.1; sc.far = reach * 10;
      sc.updateProjectionMatrix();
      scene.add(sun, sun.target);
      // Its shadow map is a render target on the kept renderer: freed with the rest.
      disposables.push({ dispose: () => sun.shadow.dispose() });
    }
    // Far enough out to be outside the model, whatever size it is. A fixed 40
    // units is comfortably outside a 16-unit block and comfortably INSIDE the
    // ender dragon, which is 256 across — the camera ended up in its head, and
    // the near plane cut a hole in the head and the near wing. The frustum is
    // sized from the model too, since an orthographic camera's near and far
    // have to straddle it.
    const radius = Math.max(8, box.getSize(new THREE.Vector3()).length() / 2);
    const dist = radius * 4 + 40;
    const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, dist * 2 + radius * 4);
    // Straight on, when a side is asked for.
    //
    // `view` puts the camera on one axis instead of the diagonal, which is
    // what a block looks like as a WALL rather than as an icon: a stair
    // seen from the north is the shape of a stair, and a stair seen
    // isometrically is a little toy on a shelf. The shading is left as it
    // is -- the game shades a face by which way it points, whoever is
    // looking at it.
    const VIEW = {
      north: [0, 0, -1], south: [0, 0, 1], east: [1, 0, 0], west: [-1, 0, 0],
      up: [0, 1, 0], down: [0, -1, 0],
    };
    const along = opts.view && VIEW[opts.view];
    if (along) {
      camera.position.copy(centre).add(new THREE.Vector3(...along).multiplyScalar(dist));
      // Looking straight down or straight up, "up" cannot be the Y axis as
      // well -- the camera would have no idea which way round it is.
      camera.up.set(0, 1, 0);
      if (along[1]) camera.up.set(0, 0, along[1] > 0 ? -1 : 1);
    } else {
      camera.position.copy(centre).add(new THREE.Vector3(dist, dist, dist).multiplyScalar(1 / Math.sqrt(3)));
      camera.up.set(0, 1, 0);
    }
    camera.lookAt(centre);
    camera.updateMatrixWorld();

    // Fit: measure the model's corners in the camera's own frame so the icon
    // is as big as it can be without touching the edge, whatever shape it is.
    const half = (() => {
      const inv = camera.matrixWorldInverse;
      const min = frameBox.min, max = frameBox.max;
      let w = 0, h = 0;
      for (let i = 0; i < 8; i++) {
        const p = new THREE.Vector3(
          (i & 1) ? max.x : min.x,
          (i & 2) ? max.y : min.y,
          (i & 4) ? max.z : min.z,
        ).applyMatrix4(inv);
        w = Math.max(w, Math.abs(p.x));
        h = Math.max(h, Math.abs(p.y));
      }
      return Math.max(w, h, 0.001) * 1.04;   // a hair of margin
    })();
    // A tile is framed by the BLOCK, not by the model in it.
    //
    // Fitting to the model is right for an icon, where the thing should be
    // as big as the picture allows. A picture that is going to be TILED has
    // to be exactly one block across, or the tiles do not line up: a slab
    // framed to itself would be stretched to a full block, and a torch would
    // be a wall of giant torches. `span` is how many model units the picture
    // covers -- 16 is one block -- and what sticks out past it is cropped,
    // which is what the game does with it too.
    const spanHalf = Number(opts.span) > 0 ? Number(opts.span) / 2 : 0;
    // Held framing, while something is being dragged: the frame the last
    // full render settled on, grown if the model needs more room at this
    // angle but never shrunk, and no refit to the drawn pixels. Refitting
    // every frame of a drag made the picture breathe in and out as it
    // turned -- the jitter -- and at a drag's small size, in steps of whole
    // pixels.
    const hold = opts.hold && opts.hold.half > 0 ? opts.hold : null;
    let finalHalf = spanHalf || half, shiftX = 0, shiftY = 0;
    if (hold && !spanHalf) {
      finalHalf = Math.max(hold.half, (hold.ratio || 1) * half);
      hold.half = finalHalf;
      shiftX = hold.dx || 0; shiftY = hold.dy || 0;
      const r0 = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
      const u0 = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
      camera.position.add(r0.multiplyScalar(shiftX)).add(u0.multiplyScalar(shiftY));
      camera.updateMatrixWorld();
    }
    const halfUse = finalHalf;
    camera.left = -halfUse; camera.right = halfUse;
    camera.top = halfUse; camera.bottom = -halfUse;
    camera.updateProjectionMatrix();

    renderer.render(scene, camera);

    // Fit to what was actually DRAWN, not to the model's box.
    //
    // A torch, a flower and a patch of grass each fill a 16-cube's worth of
    // geometry while covering a fraction of it in opaque pixels, so fitting the
    // camera to the geometry leaves them as a speck in the middle of an icon.
    // Rather than cropping and blowing up the first render — which would be
    // four times magnified and soft — the alpha box is measured, turned back
    // into camera-space units, and the scene is rendered AGAIN through a
    // frustum that frames it. The second render is at full resolution.
    if (hold) {
      /* held: drawn as it is */
    } else if (opts.fit !== 'model' && !spanHalf && opts.centre && castShadow > 0) {
      // Kept in the middle: the camera stays on the model's own centre, which
      // is the middle of the picture, and the picture is made just big
      // enough for the shadow on whichever side it reaches furthest. Fitting
      // to what was drawn (below) slid the model over to make room for it.
      const box2 = contentBox(canvas);
      if (box2) {
        const c = size / 2;
        const hw = Math.max(c - box2.minX, box2.maxX + 1 - c), hh = Math.max(c - box2.minY, box2.maxY + 1 - c);
        const side = 2 * Math.max(hw, hh);
        if (side < size * 0.94) {
          const perPx = (2 * half) / size;
          const half2 = Math.max(0.001, (side * perPx) / 2 * 1.04);
          finalHalf = half2;
          camera.left = -half2; camera.right = half2;
          camera.top = half2; camera.bottom = -half2;
          camera.updateProjectionMatrix();
          renderer.render(scene, camera);
        }
      }
    } else if (opts.fit !== 'model' && !spanHalf) {
      const box2 = contentBox(canvas);
      if (box2) {
        const w = box2.maxX - box2.minX + 1, h = box2.maxY - box2.minY + 1;
        const side = Math.max(w, h);
        if (side < size * 0.94) {
          // Pixels -> the camera's own units. x runs left..right over the
          // frustum's width; y runs top..bottom, which is +half down to -half.
          const perPx = (2 * half) / size;
          const cxCam = -half + ((box2.minX + box2.maxX + 1) / 2) * perPx;
          const cyCam = half - ((box2.minY + box2.maxY + 1) / 2) * perPx;
          const right = new THREE.Vector3(1, 0, 0).applyQuaternion(camera.quaternion);
          const upv = new THREE.Vector3(0, 1, 0).applyQuaternion(camera.quaternion);
          camera.position.add(right.multiplyScalar(cxCam)).add(upv.multiplyScalar(cyCam));
          const half2 = Math.max(0.001, (side * perPx) / 2 * 1.06);
          finalHalf = half2; shiftX = cxCam; shiftY = cyCam;
          camera.left = -half2; camera.right = half2;
          camera.top = half2; camera.bottom = -half2;
          camera.updateProjectionMatrix();
          camera.updateMatrixWorld();
          renderer.render(scene, camera);
        }
      }
    }

    // How this one was framed, for a drag that starts from it to hold.
    lastFrame = { half: finalHalf, ratio: half > 0 ? finalHalf / half : 1, dx: shiftX, dy: shiftY };
    let url = null;
    try { url = canvas.toDataURL('image/png'); } catch { /* tainted, somehow */ }

    for (const d of disposables) { try { d.dispose(); } catch { } }
    for (const p of texCache.values()) { try { (await p)?.dispose(); } catch { } }
    try { renderer.renderLists.dispose(); } catch { }
    return url;
  }

  // A flat item sprite: layer0 under layer1 under layer2… drawn as-is, which is
  // how the game draws them. No 3D, so no three.js either.
  function renderLayers(flat, opts) {
    const size = Math.max(16, Math.min(1024, opts.size || 256));
    const specs = (flat.layers || []).map(id => (flat.textures || {})[id] || null);
    if (!specs.some(Boolean)) return Promise.resolve(null);
    const canvas = document.createElement('canvas');
    canvas.width = canvas.height = size;
    const cx = canvas.getContext('2d');
    cx.imageSmoothingEnabled = false;
    // Leather armour is a grey mask the game paints with the item's dye
    // colour, layer by layer -- the definition's `tints`. The overlay on top
    // of it (the stitching) carries no tint and keeps its own colours. The
    // layer is painted on a canvas of its own: multiply puts the colour on,
    // and destination-in puts the mask's own transparency back, since
    // multiply leaves the empty pixels filled.
    const own = Array.isArray(flat.layerTints) ? flat.layerTints : [];
    // A colour chosen in the dialog replaces the item's own dye colour, and
    // only on the layers that have one -- the stitching over a leather
    // chestplate keeps its own.
    const tints = opts.tintColor ? own.map(t => (t ? opts.tintColor : null)) : own;
    const paint = (im, side, tint) => {
      const pad = document.createElement('canvas');
      pad.width = pad.height = size;
      const px = pad.getContext('2d');
      px.imageSmoothingEnabled = false;
      px.drawImage(im, 0, 0, side, side, 0, 0, size, size);
      if (tint) {
        px.globalCompositeOperation = 'multiply';
        px.fillStyle = `rgb(${tint.map(v => Math.round(v * 255)).join(',')})`;
        px.fillRect(0, 0, size, size);
        px.globalCompositeOperation = 'destination-in';
        px.drawImage(im, 0, 0, side, side, 0, 0, size, size);
      }
      cx.drawImage(pad, 0, 0);
    };
    return specs.reduce((chain, spec, i) => chain.then(() => new Promise((res) => {
      if (!spec) return res();
      const im = new Image();
      im.onload = () => {
        // The first frame only, for an animated item like a clock or compass.
        const side = Math.min(im.naturalWidth, im.naturalHeight / Math.max(1, spec.frames || 1))
          || im.naturalWidth;
        try { paint(im, side, opts.tint === false ? null : tints[i]); } catch { }
        res();
      };
      im.onerror = () => res();
      im.src = spec.url;
    })), Promise.resolve()).then(() => {
      const out = Number(opts.castShadow) > 0 ? castPane(canvas, opts)
        : (opts.centre ? centred(canvas) : canvas);
      try { return out.toDataURL('image/png'); } catch { return null; }
    });
  }

  // The picture moved so that what is in it sits in the middle, the way a 3D
  // render is framed on the model. A sword fills its 16x16 along a diagonal
  // and a stick sits off to one side, so the flat one stood somewhere other
  // than the solid one, and switching between them moved it.
  function centred(canvas) {
    const box = contentBox(canvas);
    if (!box) return canvas;
    const size = canvas.width;
    const dx = Math.round(size / 2 - (box.minX + box.maxX + 1) / 2);
    const dy = Math.round(size / 2 - (box.minY + box.maxY + 1) / 2);
    if (!dx && !dy) return canvas;
    const out = document.createElement('canvas');
    out.width = out.height = size;
    const o = out.getContext('2d');
    o.imageSmoothingEnabled = false;
    o.drawImage(canvas, dx, dy);
    return out;
  }

  /**
   * A flat item's shadow: the picture stood upright on the ground, as a
   * pane, and its silhouette thrown along the light onto the floor.
   *
   * The floor is seen from above at an angle, so depth on it is drawn at
   * half height; a light from behind throws the shadow forward (down the
   * picture), from in front back behind it, and from one side across to the
   * other. Then the whole is fitted into the square -- or, `centre`, the item
   * kept in the middle and the square made big enough for the shadow round it.
   */
  function castPane(canvas, opts) {
    const size = canvas.width;
    const box = contentBox(canvas);
    if (!box) return canvas;
    const v = Array.isArray(opts.lightFrom) && opts.lightFrom.length === 3 ? opts.lightFrom : [-0.55, 1.5, -0.2];
    const len = Math.hypot(v[0], v[1], v[2]) || 1;
    const lx = v[0] / len, ly = Math.max(0.12, v[1] / len), lz = v[2] / len;
    // The light in the picture's own terms (the camera looks down the (1,1,1)
    // diagonal, so screen right is (1,0,-1) and away is (-1,0,-1)).
    const right = (lx - lz) / Math.SQRT2, away = (-lx - lz) / Math.SQRT2;
    const kx = -right / ly;              // sideways, per pixel of height
    let ks = (away / ly) * 0.5;          // towards you, at half height
    // A light exactly from the side would lay it down as a line.
    if (Math.abs(ks) < 0.08) ks = ks < 0 ? -0.08 : 0.08;
    const base = box.maxY + 1;           // where it stands
    const a = Math.max(0, Math.min(1, Number(opts.castShadow) || 0));
    // The silhouette, black.
    const sil = document.createElement('canvas');
    sil.width = sil.height = size;
    const sc = sil.getContext('2d');
    sc.drawImage(canvas, 0, 0);
    sc.globalCompositeOperation = 'source-in';
    sc.fillStyle = '#000';
    sc.fillRect(0, 0, size, size);
    // Where the shadow reaches, to size the picture by.
    const H = base - box.minY;
    const xs = [box.minX, box.maxX + 1, box.minX + kx * H, box.maxX + 1 + kx * H];
    const ys = [box.minY, base, base + ks * H];
    const minX = Math.min(...xs), maxX = Math.max(...xs), minY = Math.min(...ys), maxY = Math.max(...ys);
    const midX = (box.minX + box.maxX + 1) / 2, midY = (box.minY + base) / 2;
    let w, h, cx0, cy0;
    if (opts.centre) {
      const hw = Math.max(midX - minX, maxX - midX), hh = Math.max(midY - minY, maxY - midY);
      w = h = 2 * Math.max(hw, hh) * 1.04;
      cx0 = midX; cy0 = midY;
    } else {
      w = (maxX - minX) * 1.04; h = (maxY - minY) * 1.04;
      cx0 = (minX + maxX) / 2; cy0 = (minY + maxY) / 2;
    }
    const k = Math.min(1, size / Math.max(w, h, 1));
    const out = document.createElement('canvas');
    out.width = out.height = size;
    const o = out.getContext('2d');
    o.imageSmoothingEnabled = false;
    // Into the square: scaled about where it is framed, then put in the middle.
    o.translate(size / 2, size / 2);
    o.scale(k, k);
    o.translate(-cx0, -cy0);
    // The shadow: a point h above the ground line lands kx*h across and
    // ks*h down from where the pane meets the floor.
    o.save();
    o.globalAlpha = 0.25 + a * 0.6;
    o.imageSmoothingEnabled = true;
    // How soft: `shadowBlur` 0 is a hard edge, 1 very soft.
    const blurK = Number.isFinite(Number(opts.shadowBlur)) ? Math.max(0, Math.min(1, Number(opts.shadowBlur))) : 0.25;
    if ('filter' in o && blurK > 0) o.filter = `blur(${(size / 40) * blurK}px)`;
    o.transform(1, 0, -kx, -ks, kx * base, base * (1 + ks));
    o.drawImage(sil, 0, 0);
    o.restore();
    o.drawImage(canvas, 0, 0);
    return out;
  }

  /**
   * A flat item made solid, the way the game makes one for the hand and the
   * ground (ItemModelGenerator): the sprite as a front and a back face a
   * sixteenth apart, and an edge face along every side of an opaque pixel
   * that has a transparent one (or the sprite's border) next to it -- which
   * is what gives a held sword its thickness. Each edge wears the pixel it
   * belongs to, stretched over it, as in the game.
   *
   * Returns an 'elements' description the ordinary 3D path draws, so it turns,
   * is lit and casts a real shadow like any block. Standing upright, facing
   * south, as a dropped item stands.
   */
  async function extrude(flat) {
    if (!flat || flat.kind !== 'layers') return flat;
    const elements = [];
    const textures = {};
    const own = Array.isArray(flat.layerTints) ? flat.layerTints : [];
    let tint = null;
    const ids = flat.layers || [];
    for (let li = 0; li < ids.length; li++) {
      const spec = (flat.textures || {})[ids[li]];
      if (!spec || !spec.url) continue;
      const im = await new Promise((res) => {
        const i = new Image(); i.onload = () => res(i); i.onerror = () => res(null); i.src = spec.url;
      });
      if (!im) continue;
      const N = Math.min(im.naturalWidth, im.naturalHeight / Math.max(1, spec.frames || 1)) || im.naturalWidth;
      if (!N) continue;
      const c = document.createElement('canvas'); c.width = N; c.height = N;
      const x2 = c.getContext('2d', { willReadFrequently: true });
      x2.drawImage(im, 0, 0, N, N, 0, 0, N, N);
      let data;
      try { data = x2.getImageData(0, 0, N, N).data; } catch { continue; }
      const key = 'l' + li;
      textures[key] = { ...spec };
      const ref = '#' + key;
      const t = own[li] ? 0 : undefined;
      if (own[li] && !tint) tint = own[li];
      const face = (uv) => (t === undefined ? { texture: ref, uv } : { texture: ref, uv, tintindex: t });
      // A layer over another sits a hair in front of it, as the game's do.
      const z0 = 7.5 - li * 0.001, z1 = 8.5 + li * 0.001;
      elements.push({ from: [0, 0, z0], to: [16, 16, z1], faces: { south: face([0, 0, 16, 16]), north: face([16, 0, 0, 16]) } });
      const solid = (x, y) => x >= 0 && y >= 0 && x < N && y < N && data[(y * N + x) * 4 + 3] > 0;
      const s = 16 / N;
      // Too fine a sprite would be tens of thousands of edges; a 64-pixel
      // pack sprite is the most that is worth giving them.
      if (N > 64) continue;
      for (let y = 0; y < N; y++) {
        for (let x = 0; x < N; x++) {
          if (!solid(x, y)) continue;
          const uv = [x * s, y * s, (x + 1) * s, (y + 1) * s];
          const faces = {};
          if (!solid(x, y - 1)) faces.up = face(uv);
          if (!solid(x, y + 1)) faces.down = face(uv);
          if (!solid(x - 1, y)) faces.west = face(uv);
          if (!solid(x + 1, y)) faces.east = face(uv);
          if (!Object.keys(faces).length) continue;
          // Texture y runs down, the model's runs up.
          elements.push({ from: [x * s, 16 - (y + 1) * s, z0], to: [(x + 1) * s, 16 - y * s, z1], faces });
        }
      }
    }
    if (!elements.length) return flat;
    return {
      kind: 'elements', elements, textures,
      ...(tint ? { tint, tintAll: false } : {}),
      // Turned to show its face and a little of its edge. The camera looks
      // down the block diagonal, which at no turn at all has an item seen
      // edge-on; at -30 the face is towards you with the thickness showing.
      rotY: -30,
      extruded: true,
    };
  }

  async function render(flat, opts = {}) {
    if (!flat) return null;
    if (flat.kind === 'layers') return renderLayers(flat, opts);
    if (flat.kind !== 'elements' || !Array.isArray(flat.elements) || !flat.elements.length) return null;
    const THREE = await loadThree();
    const run = turn.then(() => renderElements(THREE, flat, opts));
    turn = run.catch(() => { });
    return run;
  }

  // Is there anything in this model the tint colour would change? A flat item
  // says so in its definition; a block says so face by face, and a face only
  // counts if its texture is grey enough to be meant for it. Asked by the
  // adjust dialog, which offers the colour only where it does something.
  function tinted(flat) {
    if (!flat) return false;
    if (flat.kind === 'layers') return (flat.layerTints || []).some(Boolean);
    if (flat.tintAll) return true;
    for (const el of (flat.elements || [])) {
      for (const face of Object.values((el && el.faces) || {})) {
        if (!face) continue;
        const spec = textureKey(face.texture, flat.textures || {});
        if (wantsTint(face, spec, {}, flat)) return true;
      }
    }
    return false;
  }

  window.BlockRender = { render, tinted, extrude, frame: () => (lastFrame ? { ...lastFrame } : null) };
})();
