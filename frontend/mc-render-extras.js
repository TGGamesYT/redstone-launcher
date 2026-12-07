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

  // ── the game's font, as pixels ──
  // minecraft.ttf has the game's glyphs, but drawn as type it comes out
  // anti-aliased and monospaced: every letter 6 pixels apart, where the game
  // gives "i" 2 and "W" 6. So each glyph is drawn once at 8x size and read
  // back cell by cell -- the centre of each font pixel, which is either ink or
  // not -- and the text is laid out from those bitmaps the way the game lays
  // it out: each glyph its ink width plus one, a space four.
  //
  // At 10px the face's grid is one font pixel per px (a capital is 7 tall,
  // its baseline 9 rows down from the top of the em box), which is what the
  // sampling relies on.
  const GLYPH_S = 8;
  const glyphs = new Map();
  // Where the face's pixel grid starts. Its glyphs are drawn from half a font
  // pixel in, so the cells are found by looking rather than assumed: the
  // first lit column of an "H" is the left edge of a cell.
  let gridX = null;
  function gridOffset() {
    if (gridX != null) return gridX;
    const S = GLYPH_S;
    const c = document.createElement('canvas');
    c.width = 14 * S; c.height = 12 * S;
    const g = c.getContext('2d');
    g.font = `${10 * S}px Pixel`;
    g.fillStyle = '#fff';
    g.fillText('H', 0, 9 * S);
    const row = g.getImageData(0, 5 * S, c.width, 1).data;
    let left = 0;
    while (left < c.width && row[left * 4 + 3] <= 127) left++;
    gridX = left < c.width ? left % S : 0;
    return gridX;
  }
  function glyph(ch) {
    if (glyphs.has(ch)) return glyphs.get(ch);
    const S = GLYPH_S;
    const ox = gridOffset();
    const c = document.createElement('canvas');
    c.width = 15 * S; c.height = 12 * S;
    const g = c.getContext('2d');
    g.font = `${10 * S}px Pixel`;
    g.fillStyle = '#fff';
    g.fillText(ch, 0, 9 * S);
    const d = g.getImageData(0, 0, c.width, c.height).data;
    // Rows 2..9 of the sample are the glyph's 8-pixel cell: 7 above the
    // baseline, 1 below it for descenders.
    const rows = [];
    let maxX = -1;
    for (let y = 0; y < 8; y++) {
      const row = [];
      for (let x = 0; x < 14; x++) {
        const a = d[(((y + 2) * S + S / 2) * c.width + ox + x * S + S / 2) * 4 + 3];
        const on = a > 127;
        row.push(on);
        if (on && x > maxX) maxX = x;
      }
      rows.push(row);
    }
    const g2 = { rows, advance: ch === ' ' ? 4 : (maxX < 0 ? 6 : maxX + 2) };
    glyphs.set(ch, g2);
    return g2;
  }
  // Font.width: every glyph's advance, the last one's trailing pixel included.
  function textWidth(text) {
    let w = 0;
    for (const ch of text) w += glyph(ch).advance;
    return w;
  }

  // The name tag's picture, one texel per font pixel, drawn with nearest
  // filtering so each one is a hard square however big it is on screen: the
  // background from one pixel left of the text to its right edge and from
  // one pixel above the line to nine below it, the text white on top.
  function tagCanvas(text) {
    const width = Math.max(1, textWidth(text));
    const c = document.createElement('canvas');
    c.width = width + 1;
    c.height = 10;
    const g = c.getContext('2d');
    const img = g.createImageData(c.width, c.height);
    const bgA = Math.round(BACKGROUND * 255);
    for (let i = 0; i < img.data.length; i += 4) img.data[i + 3] = bgA;
    let x0 = 1;
    for (const ch of text) {
      const gl = glyph(ch);
      for (let y = 0; y < 8; y++) {
        for (let x = 0; x < gl.rows[y].length; x++) {
          if (!gl.rows[y][x]) continue;
          const px = x0 + x, py = 1 + y;
          if (px >= c.width) continue;
          const i = (py * c.width + px) * 4;
          img.data[i] = img.data[i + 1] = img.data[i + 2] = 255;
          img.data[i + 3] = 255;
        }
      }
      x0 += gl.advance;
    }
    g.putImageData(img, 0, 0);
    return { canvas: c, width };
  }

  // ── the launcher's font ──
  // The tag is in whatever font the launcher is set to: Minecraft's own
  // pixels when that is Pixel, laid out from its glyphs as above, and
  // otherwise the chosen face, drawn as text. "Sharp font" (Settings) decides
  // whether its edges are hard or smoothed.
  function uiFont() {
    let f = '';
    try { f = getComputedStyle(document.documentElement).getPropertyValue('--text-font'); } catch { /* none */ }
    // The first family of the list ("'LauncherCustomFont', sans-serif").
    f = String(f || '').split(',')[0].trim().replace(/^['"]|['"]$/g, '');
    return f || 'Pixel';
  }
  function sharpFont() {
    try {
      const t = JSON.parse(localStorage.getItem('launcherTheme') || '{}');
      return t.sharpFont !== false;
    } catch { return true; }
  }
  const K = 8;   // texels per font pixel for a face drawn as text
  function faceTagCanvas(text, face, sharp) {
    const probe = document.createElement('canvas').getContext('2d');
    const css = (px) => `${px}px "${face}", sans-serif`;
    probe.font = css(100);
    const cap = probe.measureText('H').actualBoundingBoxAscent || 70;
    // A capital seven font pixels tall, as the game's are.
    const size = (7 * K) * 100 / cap;
    probe.font = css(size);
    const width = Math.max(1, Math.ceil(probe.measureText(text).width / K));
    const c = document.createElement('canvas');
    c.width = (width + 1) * K;
    c.height = 10 * K;
    const g = c.getContext('2d');
    g.font = css(size);
    g.fillStyle = '#fff';
    g.textBaseline = 'alphabetic';
    g.fillText(text, K, K + 7 * K);
    const img = g.getImageData(0, 0, c.width, c.height);
    const bgA = Math.round(BACKGROUND * 255);
    for (let i = 0; i < img.data.length; i += 4) {
      let a = img.data[i + 3];
      if (sharp) a = a >= 128 ? 255 : 0;       // no smoothing: in or out
      // White text over the tag's black background.
      const t = a / 255;
      const outA = t + (bgA / 255) * (1 - t);
      img.data[i] = img.data[i + 1] = img.data[i + 2] = outA ? Math.round(255 * t / outA) : 0;
      img.data[i + 3] = Math.round(outA * 255);
    }
    g.putImageData(img, 0, 0);
    return { canvas: c, width };
  }
  // The pixel tag at K texels a pixel, for smoothed edges: a texture of one
  // texel a pixel blurred whole pixels into each other when filtered.
  function upscale(canvas) {
    const c = document.createElement('canvas');
    c.width = canvas.width * K; c.height = canvas.height * K;
    const g = c.getContext('2d');
    g.imageSmoothingEnabled = false;
    g.drawImage(canvas, 0, 0, c.width, c.height);
    return c;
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
    shadow.visible = opts.shadow !== false;
    // Not on the wrapper the figure turns in: the ground does not turn, and a
    // billboard placed half a pixel off-centre on a turning parent swings
    // left and right as it goes round, which is what the tag did. A group of
    // their own in the scene, moved only to frame the picture.
    const holder = new viewer.playerWrapper.constructor();   // three's Group
    viewer.scene.add(holder);
    holder.add(shadow);

    // ── name tag ──
    // Drawn in a pass of its own AFTER skinview3d's anti-aliasing, and then
    // copied to the screen. FXAA runs over the whole frame and blurred the
    // edges of every font pixel -- the text came out soft where the game's is
    // hard squares. The model keeps its smoothing; the tag never gets any.
    const tagScene = new viewer.scene.constructor();
    const tagHolder = new viewer.playerWrapper.constructor();
    tagScene.add(tagHolder);
    try {
      const RenderPass = viewer.renderPass.constructor;
      const ShaderPass = viewer.fxaaPass.constructor;
      const over = new RenderPass(tagScene, viewer.camera);
      over.clear = false;
      const copy = new ShaderPass({
        uniforms: { tDiffuse: { value: null } },
        vertexShader: viewer.fxaaPass.material.vertexShader,
        fragmentShader: 'uniform sampler2D tDiffuse; varying vec2 vUv; void main() { gl_FragColor = texture2D(tDiffuse, vUv); }',
      });
      viewer.composer.addPass(over);
      viewer.composer.addPass(copy);
    } catch {
      // No composer to hook into: the tag goes in the scene, soft but there.
      viewer.scene.add(tagHolder);
    }
    let tag = null;
    function setName(text) {
      if (tag) { tagHolder.remove(tag); try { tag.material.map.dispose(); tag.material.dispose(); } catch { /* gone */ } tag = null; }
      if (!text) return;
      const face = uiFont();
      const pixel = /^pixel$/i.test(face);
      const sharp = sharpFont();
      const draw = () => {
        let { canvas, width } = pixel ? tagCanvas(text) : faceTagCanvas(text, face, sharp);
        if (pixel && !sharp) canvas = upscale(canvas);
        const t = new C.Texture(canvas);
        // Nearest for hard pixels, like the game's font atlas; linear for a
        // smoothed face.
        t.magFilter = t.minFilter = sharp ? 1003 : 1006;
        t.needsUpdate = true;
        t.generateMipmaps = false;
        const m = new C.SpriteMaterial({ map: t, transparent: true, depthWrite: false, depthTest: false });
        tag = new C.Sprite(m);
        const px = NAMETAG_SCALE * BLOCK;                 // one font pixel, in render units
        tag.scale.set((width + 1) * px, 10 * px, 1);
        // The anchor -- the point on the axis the game places the tag at -- is
        // the text's origin: the background runs from -width/2 - 1 to
        // +width/2 across it and from 1 above to 9 below it. That offset is
        // in the tag's own flat, camera-facing frame, as the game draws it, so
        // it goes in the sprite's anchor (`center`, measured from the bottom
        // left) and the sprite itself sits exactly on the axis. Put in the
        // world as a position instead, half a pixel to one side, it went
        // round the axis as the camera orbited and the tag swung left and
        // right with every turn.
        tag.center.set((width / 2 + 1) / (width + 1), 9 / 10);
        tag.position.set(0, feet + NAME_TAG_HEIGHT * BLOCK, 0);
        tag.renderOrder = 10;
        tagHolder.add(tag);
      };
      // The pixel font has to be loaded before it is measured.
      if (document.fonts && document.fonts.load) document.fonts.load(`16px "${face}"`, text).then(draw, draw);
      else draw();
    }
    setName(opts.name || '');

    // Framing. skinview3d points its camera at the origin and sets its
    // distance for a figure 33 units tall centred there. With a name tag over
    // the head and a shadow at the feet the picture is taller than that, so
    // the wrapper is lowered to centre all of it, and `fit` is what the zoom
    // has to be multiplied by for all of it to fit the same frame.
    const px = NAMETAG_SCALE * BLOCK;
    // Without a tag the top is the head (32 units over the feet, 0.5 of the
    // outer layer above that).
    const top = opts.name ? feet + NAME_TAG_HEIGHT * BLOCK - 4 * px + 5 * px : feet + 32.5;
    const centre = (top + feet) / 2;
    const fit = 16.5 / ((top - feet) / 2 + 0.5);
    if (opts.frame && viewer.playerWrapper) {
      viewer.playerWrapper.position.y = -centre;
      holder.position.y = tagHolder.position.y = -centre;
    }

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
      setName, shadow, tagScene, fit: opts.frame ? fit : 1,
      get tag() { return tag; },
      // For the test: what the game's numbers come out as here.
      measures: { BLOCK, feet, shadowRadius: SHADOW_RADIUS * SHADOW_DISC * BLOCK, tagAnchor: feet + NAME_TAG_HEIGHT * BLOCK },
    };
    return viewer._mcExtras;
  }

  window.McRenderExtras = { attach, BLOCK, SHADOW_RADIUS, SHADOW_DISC, NAME_TAG_HEIGHT, NAMETAG_SCALE };
})();
