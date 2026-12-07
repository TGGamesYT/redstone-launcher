// The ground shadow and the name tag under and over a player render, the way
// Minecraft draws them.
//
// Every number here was read out of Minecraft 26.3's own client code
// (javap on net.minecraft.client.renderer.*), not remembered:
//
//   Shadow -- EntityRenderer.extractShadow / extractShadowPiece and
//   feature/ShadowFeatureRenderer:
//     radius     the player's shadowRadius, 0.5 blocks (AvatarRenderer's
//                constructor), drawn as a quad spanning +-radius textured with
//                textures/misc/shadow.png: a 64x64 black disc, opaque out to
//                30.5px from the centre with a one-pixel soft edge, clamped.
//                So: a black disc of 0.5 * 30.5/32 blocks.
//     alpha      strength = (1 - distanceToCamera^2 / 256) * shadowStrength (1.0),
//                then clamp((strength - (entityY - groundY) * 0.5) * 0.5 *
//                brightness, 0, 1). Standing on the ground in full light that
//                is 0.5 * strength.
//
//   Name tag -- EntityRenderer.submitNameDisplay and
//   SubmitNodeCollection.submitNameTag:
//     where      the NAME_TAG attachment, which for a player falls back to
//                the top of its 1.8-block box (Avatar.STANDING_DIMENSIONS),
//                plus 0.5: 2.3 blocks above the feet. Turned to face the
//                camera, scaled 0.025 blocks per font pixel.
//     text       centred (x = -width / 2), white, no drop shadow.
//     background black at the text background opacity, 0.25 by default,
//                from 1px left of the text to its right edge and from 1px
//                above the line to 9px below it (Font.PreparedTextBuilder
//                .markBackground).
//
// The model in these renders is drawn at its own size, and the game draws a
// player's model at 0.9375 of it (that is how 32 pixels of model fit a 1.8
// block box), so one block here is 16 / 0.9375 units.
(function () {
  if (window.McRenderExtras) return;

  const BLOCK = 16 / 0.9375;
  const SHADOW_RADIUS = 0.5;
  const SHADOW_DISC = 30.5 / 32;
  const NAME_TAG_HEIGHT = 1.8 + 0.5;
  const NAMETAG_SCALE = 0.025;
  const BACKGROUND = 0.25;

  // three's classes, from skinview3d's bundle: there is no other copy on the
  // page, and a second one would not mix with it.
  function classesFrom(viewer) {
    const skin = viewer.playerObject.skin;
    const mesh = skin.body.innerLayer;
    const tagProto = Object.getPrototypeOf(skinview3d.NameTagObject);   // Sprite
    const probe = new skinview3d.NameTagObject('');
    return {
      Mesh: mesh.constructor,
      BufferGeometry: Object.getPrototypeOf(mesh.geometry.constructor),
      Attr: mesh.geometry.getAttribute('position').constructor,
      Material: mesh.material.constructor,
      // The skin's own texture may not be loaded yet; the name tag's canvas
      // texture always exists.
      Texture: probe.material.map ? probe.material.map.constructor : null,
      Sprite: tagProto,
      SpriteMaterial: probe.material.constructor,
      Vector3: viewer.camera.position.constructor,
    };
  }

  // The disc of shadow.png, drawn rather than shipped: the same 64x64 disc,
  // opaque to 30.5px with a one-pixel edge.
  function shadowCanvas() {
    const c = document.createElement('canvas');
    c.width = c.height = 64;
    const g = c.getContext('2d');
    const img = g.createImageData(64, 64);
    for (let y = 0; y < 64; y++) {
      for (let x = 0; x < 64; x++) {
        const d = Math.hypot(x + 0.5 - 32, y + 0.5 - 32);
        const a = Math.max(0, Math.min(1, 31 - d));      // 1 inside 30, 0 past 31
        const i = (y * 64 + x) * 4;
        img.data[i + 3] = Math.round(a * 255);
      }
    }
    g.putImageData(img, 0, 0);
    return c;
  }

  // A flat square on the ground, centred on the feet.
  function quad(C, half) {
    const g = new C.BufferGeometry();
    // Wound to face up: seen from above it is drawn, from below it is not,
    // as the ground hides it in the game.
    const p = [-half, 0, -half, half, 0, half, half, 0, -half, -half, 0, -half, -half, 0, half, half, 0, half];
    const uv = [0, 0, 1, 1, 1, 0, 0, 0, 0, 1, 1, 1];
    g.setAttribute('position', new C.Attr(new Float32Array(p), 3));
    g.setAttribute('uv', new C.Attr(new Float32Array(uv), 2));
    return g;
  }

  // Where the feet are, with the model at rest: the lowest point of the legs
  // themselves, not of the skin's outer layer, which stands a little proud.
  function feetY(viewer, C) {
    const skin = viewer.playerObject.skin;
    viewer.playerObject.updateMatrixWorld(true);
    let min = Infinity;
    const v = new C.Vector3();
    for (const leg of [skin.leftLeg, skin.rightLeg]) {
      const inner = leg.innerLayer || leg;
      inner.traverse((o) => {
        if (!o.geometry || !o.geometry.getAttribute) return;
        const pos = o.geometry.getAttribute('position');
        for (let i = 0; i < pos.count; i++) {
          v.set(pos.getX(i), pos.getY(i), pos.getZ(i)).applyMatrix4(o.matrixWorld);
          if (v.y < min) min = v.y;
        }
      });
    }
    return Number.isFinite(min) ? min : -16;
  }

  // The name tag's picture, in font pixels times `k`: the background from
  // one pixel left of the text to its right edge, one above to nine below.
  function tagCanvas(text, k) {
    const font = (px) => `${px}px Pixel, monospace`;
    const probe = document.createElement('canvas').getContext('2d');
    // The game's glyphs sit in an 8px cell with a 7px capital. The font is
    // sized so its capital is 7 font pixels whatever its own metrics are.
    probe.font = font(8 * k);
    const capAt8 = probe.measureText('H').actualBoundingBoxAscent || 7 * k;
    const size = 8 * k * (7 * k) / capAt8;
    probe.font = font(size);
    // Width in whole font pixels, as Font.width counts it (each glyph's
    // advance, its trailing pixel included).
    const width = Math.max(1, Math.round(probe.measureText(text).width / k));
    const c = document.createElement('canvas');
    c.width = (width + 1) * k;
    c.height = 10 * k;
    const g = c.getContext('2d');
    g.fillStyle = `rgba(0,0,0,${BACKGROUND})`;
    g.fillRect(0, 0, c.width, c.height);
    g.font = font(size);
    g.fillStyle = '#ffffff';
    g.textBaseline = 'alphabetic';
    g.imageSmoothingEnabled = false;
    // Text starts one pixel in (the background reaches one past it on the
    // left), its capitals' tops one pixel below the background's top.
    g.fillText(text, k, k + 7 * k);
    return { canvas: c, width };
  }

  function attach(viewer, opts = {}) {
    if (!viewer || !viewer.playerObject || typeof skinview3d === 'undefined') return null;
    if (viewer._mcExtras) { viewer._mcExtras.setName(opts.name || ''); return viewer._mcExtras; }
    let C;
    try { C = classesFrom(viewer); } catch { return null; }
    if (!C.Texture) return null;
    const feet = feetY(viewer, C);

    // ── shadow ──
    const half = SHADOW_RADIUS * BLOCK;                 // the quad spans +-radius
    const tex = new C.Texture(shadowCanvas());
    tex.needsUpdate = true;
    const shadowMat = new C.Material({ map: tex, color: 0x000000, transparent: true, depthWrite: false });
    const shadow = new C.Mesh(quad(C, half), shadowMat);
    shadow.position.set(0, feet + 0.01, 0);
    shadow.renderOrder = -1;
    // Both ride on the wrapper the figure turns in, so moving the wrapper to
    // frame them (below) moves the three together.
    const holder = viewer.playerWrapper || viewer.scene;
    holder.add(shadow);

    // ── name tag ──
    let tag = null;
    const K = 8;                                          // texture pixels per font pixel
    function setName(text) {
      if (tag) { holder.remove(tag); try { tag.material.map.dispose(); tag.material.dispose(); } catch { /* gone */ } tag = null; }
      if (!text) return;
      const draw = () => {
        const { canvas, width } = tagCanvas(text, K);
        const t = new C.Texture(canvas);
        t.magFilter = 1003; t.minFilter = 1003;             // nearest, like the game's font atlas
        t.needsUpdate = true;
        const m = new C.SpriteMaterial({ map: t, transparent: true, depthWrite: false });
        tag = new C.Sprite(m);
        const px = NAMETAG_SCALE * BLOCK;                 // one font pixel, in render units
        tag.scale.set((width + 1) * px, 10 * px, 1);
        // The anchor is the text's origin: the background's centre is half a
        // pixel left of it (it runs from -width/2 - 1 to +width/2) and four
        // pixels below (from 1 above to 9 below, y pointing down).
        tag.position.set(-0.5 * px, feet + NAME_TAG_HEIGHT * BLOCK - 4 * px, 0);
        tag.renderOrder = 10;
        holder.add(tag);
      };
      // The pixel font has to be loaded before it is measured.
      if (document.fonts && document.fonts.load) document.fonts.load('16px Pixel', text).then(draw, draw);
      else draw();
    }
    setName(opts.name || '');

    // Framing. skinview3d points its camera at the origin and sets its
    // distance for a figure 33 units tall centred there. With a name tag over
    // the head and a shadow at the feet the picture is taller than that, so
    // the wrapper is lowered to centre all of it, and `fit` is what the zoom
    // has to be multiplied by for all of it to fit the same frame.
    const px = NAMETAG_SCALE * BLOCK;
    const top = feet + NAME_TAG_HEIGHT * BLOCK - 4 * px + 5 * px;
    const centre = (top + feet) / 2;
    const fit = 16.5 / ((top - feet) / 2 + 0.5);
    if (opts.frame && viewer.playerWrapper) viewer.playerWrapper.position.y = -centre;

    // The shadow fades with the camera's distance, as the game's does.
    const feetPoint = new C.Vector3();
    const update = () => {
      try {
        shadow.getWorldPosition(feetPoint);
        const d = viewer.camera.position.distanceTo(feetPoint) / BLOCK;
        const strength = (1 - (d * d) / 256) * 1.0;
        shadowMat.opacity = Math.max(0, Math.min(1, strength * 0.5));
      } catch { /* the viewer went */ }
    };
    update();
    const prevRender = viewer.render && viewer.render.bind(viewer);
    if (prevRender) viewer.render = function () { update(); return prevRender(); };

    viewer._mcExtras = {
      setName, shadow, fit: opts.frame ? fit : 1,
      get tag() { return tag; },
      // For the test: what the game's numbers come out as here.
      measures: { BLOCK, feet, shadowRadius: SHADOW_RADIUS * SHADOW_DISC * BLOCK, tagAnchor: feet + NAME_TAG_HEIGHT * BLOCK },
    };
    return viewer._mcExtras;
  }

  window.McRenderExtras = { attach, BLOCK, SHADOW_RADIUS, SHADOW_DISC, NAME_TAG_HEIGHT, NAMETAG_SCALE };
})();
