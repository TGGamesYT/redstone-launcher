// Shared icon picker modal. Lets the user choose a predefined icon, a custom
// image file, or (for an instance/server) one of its world icons. Resolves the
// chosen icon as a data:image/png URL via onPick.
(function () {
  const { ipcRenderer } = require('electron');

  // Out the way it came in. ModalFX plays the leaving animation and then
  // does the removing; without it (a page that does not load it) the modal
  // just goes, which is what used to happen everywhere.
  const bye = (el, after) => {
    if (window.ModalFX) window.ModalFX.close(el, () => { el.remove(); if (after) after(); });
    else { el.remove(); if (after) after(); }
  };

  // Predefined icons — Minecraft block renders bundled in assets/icons.
  const PRESET_ICONS = [
    'Block_of_Diamond_JE5_BE3.png', 'Block_of_Emerald_JE4_BE3.png', 'Block_of_Gold_JE6_BE3.png',
    'Block_of_Iron_JE4_BE3.png', 'Block_of_Copper_JE1_BE1.png', 'Block_of_Lapis_Lazuli_JE3_BE3.png',
    'Diamond_Ore_JE5_BE5.png', 'Deepslate_Diamond_Ore_JE2_BE1.png', 'Redstone_Ore_JE4_BE3.png',
    'Deepslate_Redstone_Ore_JE2_BE1.png', 'Cobblestone_JE5_BE3.png', 'Reinforced_Deepslate_JE1_BE1.png',
    'Beacon_JE6_BE2.png', 'Piston_(U)_JE3.png', 'Chest_(S)_JE2.png', 'Copper_Chest_(S)_JE2.png',
    'Xmas_Chest.png', 'Chorus_Flower_JE2_BE2.png', 'Camera_(block).png',
    'Impulse_Command_Block_JE5_BE2.png', 'Chain_Command_Block_JE3_BE2.png',
    'Repeating_Command_Block_JE4_BE2.png', 'Missing_Model_JE2.png', 'Missing_Tile_BE3.png',
  ];
  const presetSrc = (file) => 'assets/icons/' + file;

  // The edition marks, straight from the wiki.
  const EDITION_ICONS = [
    { label: 'Java Edition', url: 'https://minecraft.wiki/images/thumb/Java_Edition_icon_3.png/600px-Java_Edition_icon_3.png?f7112&20230420150005' },
    { label: 'Snapshot', url: 'https://minecraft.wiki/images/thumb/Snapshot_icon.png/600px-Snapshot_icon.png?87457&20230420150007' },
    { label: 'Bedrock Edition', url: 'https://minecraft.wiki/images/thumb/Bedrock_Edition_App_Store_icon_2.png/600px-Bedrock_Edition_App_Store_icon_2.png?ec415&20230919155825' },
    { label: 'Minecraft Preview', url: 'https://minecraft.wiki/images/thumb/Minecraft_Preview_App_Store_icon_2.png/600px-Minecraft_Preview_App_Store_icon_2.png?37044&20230628220644' },
    { label: 'Minecraft Dungeons', url: 'https://minecraft.wiki/images/Dungeons.svg?39ef5' },
    { label: 'Code Connection', url: 'https://minecraft.wiki/images/Code_Connection.png?fb6cd&20230318022334' },
    { label: 'Launcher', url: 'https://minecraft.wiki/images/Launcher_Icon.png?7773a&20210401155244' },
  ];
  function fileToDataUrl(file) {
    return new Promise((res, rej) => { const r = new FileReader(); r.onload = () => res(r.result); r.onerror = rej; r.readAsDataURL(file); });
  }
  // Convert a (possibly relative) image URL to a self-contained data: URL so the
  // chosen icon survives being embedded in serverinfo.json / a desktop shortcut.
  // A file of the launcher's own (an icon saved before, a screenshot) is
  // shown through a file address the page may not READ: on the Tauri edition
  // that is another origin, so a fetch of it fails and a canvas it is drawn
  // on can no longer be read back -- the frame's Edit and Use this then did
  // nothing at all. The backend hands such a file over as data instead.
  async function urlToDataUrl(url) {
    url = String(url);
    if (url.startsWith('data:')) return url;
    try {
      const r = await fetch(url);
      if (!r.ok) throw new Error(`HTTP ${r.status}`);
      const b = await r.blob();
      return await new Promise((res, rej) => { const fr = new FileReader(); fr.onload = () => res(fr.result); fr.onerror = rej; fr.readAsDataURL(b); });
    } catch (e) {
      const d = await ipcRenderer.invoke('icon:dataUrl', { filePath: url }).catch(() => null);
      if (d) return d;
      throw e;
    }
  }
  const readable = (src) => /^(data:|blob:)/.test(String(src)) || (() => { try { return new URL(src, location.href).origin === location.origin; } catch { return false; } })();
  // A screenshot is a 16:9 file of a megabyte or two; an icon is a small square
  // that gets embedded in serverinfo.json and desktop shortcuts. Centre-crop to
  // a square and downscale, so what the picker previews is exactly what the
  // icon ends up being.
  // An absolute path from the main process -> something an <img> can load.
  // Each segment is encoded so spaces and # survive, but a Windows drive letter
  // keeps its colon: file:///C%3A/... doesn't resolve.
  const toFileUrl = (p) => {
    const norm = String(p).replace(/\\/g, '/');
    const enc = norm.split('/')
      .map(seg => /^[A-Za-z]:$/.test(seg) ? seg : encodeURIComponent(seg))
      .join('/');
    return 'file://' + (enc.startsWith('/') ? '' : '/') + enc;
  };

  const ICON_PX = 128;
  function squareIconDataUrl(src) {
    return new Promise((res, rej) => {
      const im = new Image();
      im.onload = () => {
        try {
          const side = Math.min(im.naturalWidth, im.naturalHeight);
          const sx = (im.naturalWidth - side) / 2, sy = (im.naturalHeight - side) / 2;
          const cv = document.createElement('canvas');
          cv.width = ICON_PX; cv.height = ICON_PX;
          cv.getContext('2d').drawImage(im, sx, sy, side, side, 0, 0, ICON_PX, ICON_PX);
          res(cv.toDataURL('image/png'));
        } catch (e) { rej(e); }
      };
      im.onerror = rej;
      im.src = src;
    });
  }

  // Is every pixel opaque? A photo or a rendered banner is; a block render with
  // a transparent surround is not, and masking one of those to a circle just
  // eats its corners for no reason. Drives the default of the circle toggle.
  function isFullyOpaque(im) {
    try {
      const n = 64;
      const cv = document.createElement('canvas');
      cv.width = n; cv.height = n;
      const cx = cv.getContext('2d', { willReadFrequently: true });
      cx.drawImage(im, 0, 0, n, n);
      const d = cx.getImageData(0, 0, n, n).data;
      for (let i = 3; i < d.length; i += 4) if (d[i] < 250) return false;
      return true;
    } catch { return false; }   // a tainted canvas is not worth guessing about
  }

  // ── Hold right-click on a cell to see it big ──────────────────────────────
  // A 56px cell is too small to tell one grey block render from another, or to
  // see which of forty screenshots this one is. Holding the right button blows
  // the cell up over the middle of the screen for as long as it is held; let go
  // and it is gone. Nothing is picked by it — the left click still does that —
  // so it is safe to go through the whole grid this way.
  //
  // It is wired on the modal, not on each cell, so cells that arrive later (the
  // panorama, the screenshots, a server that was still being pinged) are
  // covered without anyone remembering to opt them in.
  let _peek = null;
  function hidePeek() {
    if (!_peek) return;
    _peek.remove();
    _peek = null;
  }
  function showPeek(src, label) {
    hidePeek();
    _peek = document.createElement('div');
    // Content area only (38px top bar, 70px sidebar), corner rounded to follow
    // the joint between them, like every other dimmed layer in the launcher.
    _peek.style.cssText = 'position:fixed; inset:var(--bar-top,38px) 0 var(--bar-bottom,0px) var(--bar-left,70px); z-index:6300; display:flex;'
      + 'flex-direction:column; align-items:center; justify-content:center; gap:10px;'
      + 'border-top-left-radius:var(--border-radius, 8px);'
      + 'background:rgba(0,0,0,0.55); pointer-events:none;';
    const im = document.createElement('img');
    im.src = src;
    // A short side of 320px: big enough to read a 16px texture, small enough
    // that a 4K screenshot still fits on a laptop screen.
    im.style.cssText = 'max-width:min(70vw,520px); max-height:70vh; min-width:120px;'
      + 'border-radius:8px; box-shadow:0 10px 40px rgba(0,0,0,0.6); background:#0006;';
    // pixelart.js decides whether this wants smoothing, from the size it
    // actually is against the size it is being drawn at.
    _peek.appendChild(im);
    if (label) {
      const cap = document.createElement('div');
      cap.textContent = label;
      cap.style.cssText = 'font-size:13px; color:#fff; text-shadow:0 1px 3px #000; max-width:70vw; text-align:center;';
      _peek.appendChild(cap);
    }
    document.body.appendChild(_peek);
  }
  function wirePeek(root) {
    const cellAt = (e) => (e.target && e.target.closest) ? e.target.closest('.ip-cell') : null;
    // Suppress the context menu over a cell only, so right-clicking the rest of
    // the modal behaves normally.
    root.addEventListener('contextmenu', (e) => { if (cellAt(e)) e.preventDefault(); });
    root.addEventListener('pointerdown', (e) => {
      if (e.button !== 2) return;
      const cell = cellAt(e);
      const img = cell && cell.querySelector('img');
      if (!img || !img.getAttribute('src')) return;
      e.preventDefault();
      showPeek(img.src, cell.title || '');
    });
    // Let go anywhere — including outside the modal, which is where the pointer
    // ends up if the preview is big — and it closes. Losing the window counts.
    for (const ev of ['pointerup', 'pointercancel']) window.addEventListener(ev, hidePeek);
    window.addEventListener('blur', hidePeek);
    root.addEventListener('scroll', hidePeek, true);
  }

  // ── The version panorama, as a panorama ───────────────────────────────────
  // It used to be the six faces laid out flat in a horizontal strip you
  // scrolled sideways, which is not what a panorama looks like: the cube is
  // unfolded, the corners are wrong, and the up and down faces are missing
  // entirely. This puts the camera inside the cube, exactly where the title
  // screen puts it, and lets you drag to look around.
  //
  // three.js is loaded on demand — it is already vendored for the skin editor,
  // and the icon picker has no other use for it.
  let _threePromise = null;
  function loadThree() {
    if (!_threePromise) _threePromise = import('./three.module.js');
    return _threePromise;
  }

  // Minecraft's panorama faces are 0 north, 1 east, 2 south, 3 west, 4 up,
  // 5 down. three's BoxGeometry wants its materials as +X, -X, +Y, -Y, +Z, -Z,
  // and the game faces north along -Z.
  //
  // East and west are the other way round here because the cube is turned
  // inside out by scaling X by -1 (so the faces are not mirrored), and that
  // swaps which side of the box the +X and -X materials land on. Checked by
  // rendering six labelled faces and looking in each direction.
  const FACE_ORDER = [3, 1, 4, 5, 2, 0];
  // The same inside-out cube leaves the up and down faces turned through half a
  // turn, so those two textures are rotated back.
  const FACE_SPIN = { 2: Math.PI, 3: Math.PI };

  function openPanorama(p, onCrop) {
    const ov = document.createElement('div');
    ov.className = 'modal-overlay active';
    ov.style.zIndex = 6100;
    ov.innerHTML = `<div class="modal-content" style="max-width:900px; width:94%;">
      <div class="modal-header"><h2>Pick a spot</h2><button class="modal-close" id="ipPanX">✕</button></div>
      <p style="margin:0 0 8px; font-size:12px; opacity:0.75;">Drag to look around · scroll to zoom · the square is what gets cropped.</p>
      <div id="ipPanStage" style="position:relative; border:1px solid var(--border-dark);
        border-radius:var(--border-radius); overflow:hidden; background:var(--menu-bg); cursor:grab;">
        <canvas id="ipPanCv" style="display:block; width:100%; height:360px;"></canvas>
        <!-- The still image the title screen lays over the panorama. It is
             stretched across the whole view in game, not tiled, so it is one
             element over the canvas rather than anything the 3D scene knows
             about — and it is composited into the crop the same way. -->
        <img id="ipPanOverlay" alt="" style="position:absolute; inset:0; width:100%; height:100%;
          pointer-events:none; display:none;" />
        <div id="ipPanFrame" style="position:absolute; pointer-events:none; border:2px solid #fff;
          box-shadow:0 0 0 9999px rgba(0,0,0,0.45); border-radius:6px;"></div>
      </div>
      <div class="modal-actions">
        <button id="ipPanCancel">Cancel</button>
        <button id="ipPanUse" class="primary">Use this view</button>
      </div>
    </div>`;
    document.body.appendChild(ov);

    const stage = ov.querySelector('#ipPanStage');
    const cv = ov.querySelector('#ipPanCv');
    const frame = ov.querySelector('#ipPanFrame');
    const overlayEl = ov.querySelector('#ipPanOverlay');
    if (p.overlay) { overlayEl.src = p.overlay; overlayEl.style.display = ''; }
    let disposed = false, raf = null, renderer = null;
    const close = () => {
      disposed = true;
      if (raf) cancelAnimationFrame(raf);
      try { renderer && renderer.dispose(); } catch { }
      try { renderer && renderer.forceContextLoss(); } catch { }
      bye(ov);
    };
    ov.querySelector('#ipPanX').onclick = close;
    ov.querySelector('#ipPanCancel').onclick = close;
    ov.addEventListener('mousedown', e => { if (e.target === ov) close(); });

    const fail = (why) => {
      const box = ov.querySelector('#ipPanStage');
      if (box) box.innerHTML = '<div style="padding:28px 12px;opacity:0.75;font-size:13px;">'
        + (why || "Couldn't read this version's panorama.") + '</div>';
    };

    // The crop square: the biggest square that fits, centred — so what you
    // frame is what you get.
    const sizeFrame = () => {
      const r = stage.getBoundingClientRect();
      const side = Math.min(r.width, r.height);
      frame.style.width = frame.style.height = side + 'px';
      frame.style.left = ((r.width - side) / 2) + 'px';
      frame.style.top = ((r.height - side) / 2) + 'px';
    };

    loadThree().then(async (THREE) => {
      if (disposed) return;
      const faces = p.faces || [];
      if (faces.length < 6) return fail("This version's panorama is incomplete.");

      const loader = new THREE.TextureLoader();
      const load = (src) => new Promise(res => loader.load(src, res, undefined, () => res(null)));
      const textures = await Promise.all(FACE_ORDER.map(i => load(faces[i])));
      if (disposed) return;
      if (textures.some(t => !t)) return fail("Couldn't read this version's panorama.");

      try {
        renderer = new THREE.WebGLRenderer({ canvas: cv, antialias: true, preserveDrawingBuffer: true });
      } catch { return fail('This machine cannot render 3D.'); }
      renderer.setPixelRatio(Math.min(2, window.devicePixelRatio || 1));

      const scene = new THREE.Scene();
      const camera = new THREE.PerspectiveCamera(80, 1, 0.1, 100);
      textures.forEach((t, slot) => {
        t.colorSpace = THREE.SRGBColorSpace;
        // No mipmaps. A face is 512px shown at roughly that size, so there is
        // nothing to gain, and the mip path is what collapsed a face to its
        // average colour when the view landed square on a cube corner.
        t.generateMipmaps = false;
        t.minFilter = THREE.LinearFilter;
        t.magFilter = THREE.LinearFilter;
        if (FACE_SPIN[slot]) { t.center.set(0.5, 0.5); t.rotation = FACE_SPIN[slot]; }
      });
      // A cube seen from the inside. Scaling X by -1 turns it inside out, which
      // keeps the faces the right way round rather than mirrored.
      const geo = new THREE.BoxGeometry(2, 2, 2);
      geo.scale(-1, 1, 1);
      scene.add(new THREE.Mesh(geo, textures.map(map => new THREE.MeshBasicMaterial({ map }))));

      let yaw = 0, pitch = 0, fov = 80;
      const resize = () => {
        const r = stage.getBoundingClientRect();
        if (!r.width || !r.height) return;
        renderer.setSize(r.width, r.height, false);
        camera.aspect = r.width / r.height;
        camera.updateProjectionMatrix();
        sizeFrame();
      };

      const draw = () => {
        camera.fov = fov;
        camera.updateProjectionMatrix();
        camera.rotation.set(0, 0, 0);
        camera.rotateY(yaw);
        camera.rotateX(pitch);
        renderer.render(scene, camera);
      };
      const schedule = () => { if (!raf) raf = requestAnimationFrame(() => { raf = null; draw(); }); };

      // Drag to look, as though the view itself were being pulled: drag right
      // and the scene follows the cursor to the right, which means the camera
      // turns left. Both axes used to be the other way round, so a drag pushed
      // the world away from the pointer.
      //
      // The rate is the real radians-per-pixel at the centre of the view,
      // 2*tan(fov/2)/height, not fov/height. Those differ by about 17% at the
      // default 80 degrees, which is why a grabbed point used to drift behind
      // the cursor. It is the SAME figure for both axes: the aspect ratio only
      // widens the frustum, it does not change the scale of the image plane,
      // so a horizontal pixel and a vertical pixel are worth the same angle.
      //
      // Pitch is clamped short of straight up and down, where there is nothing
      // to see and the view rolls over.
      const PITCH_STOP = Math.PI / 2 - 0.05;
      const radPerPx = (height) => 2 * Math.tan((fov * Math.PI / 180) / 2) / Math.max(1, height);
      let dragging = false, lx = 0, ly = 0;
      stage.addEventListener('pointerdown', (e) => {
        dragging = true; lx = e.clientX; ly = e.clientY;
        stage.style.cursor = 'grabbing';
        stage.setPointerCapture(e.pointerId);
      });
      stage.addEventListener('pointermove', (e) => {
        if (!dragging) return;
        const r = stage.getBoundingClientRect();
        const perPx = radPerPx(r.height);
        yaw += (e.clientX - lx) * perPx;
        pitch = Math.max(-PITCH_STOP, Math.min(PITCH_STOP, pitch + (e.clientY - ly) * perPx));
        lx = e.clientX; ly = e.clientY;
        schedule();
      });
      const stop = (e) => {
        if (!dragging) return;
        dragging = false;
        stage.style.cursor = 'grab';
        try { stage.releasePointerCapture(e.pointerId); } catch { }
      };
      stage.addEventListener('pointerup', stop);
      stage.addEventListener('pointercancel', stop);
      stage.addEventListener('wheel', (e) => {
        e.preventDefault();
        fov = Math.max(30, Math.min(100, fov + Math.sign(e.deltaY) * 4));
        schedule();
      }, { passive: false });
      window.addEventListener('resize', resize);

      resize();
      draw();

      ov.querySelector('#ipPanUse').onclick = () => {
        // Crop the square that was framed on screen, out of the frame that is
        // on screen — render first so the buffer is guaranteed current.
        draw();
        const r = stage.getBoundingClientRect();
        const dpr = renderer.getPixelRatio();
        const side = Math.round(Math.min(r.width, r.height) * dpr);
        const sx = Math.round((r.width * dpr - side) / 2);
        const sy = Math.round((r.height * dpr - side) / 2);
        const out = document.createElement('canvas');
        out.width = out.height = side;
        const octx = out.getContext('2d');
        octx.drawImage(cv, sx, sy, side, side, 0, 0, side, side);
        // The overlay is stretched over the WHOLE view, so the crop takes the
        // part of it that lines up with the square being cropped — otherwise
        // what you picked and what you get would not match.
        if (p.overlay && overlayEl.complete && overlayEl.naturalWidth) {
          const fx = overlayEl.naturalWidth / (r.width * dpr);
          const fy = overlayEl.naturalHeight / (r.height * dpr);
          try {
            octx.drawImage(overlayEl, sx * fx, sy * fy, side * fx, side * fy, 0, 0, side, side);
          } catch { /* a tainted image would throw; the crop is still fine */ }
        }
        let url = null;
        try { url = out.toDataURL('image/png'); } catch { }
        close();
        if (url) onCrop(url);
      };
    }).catch((e) => fail('Could not load the 3D view: ' + (e && e.message)));
  }

  // Where you are in making an icon: Choose, (Adjust, for a render,) Frame.
  // The same bar on all three windows, so they read as one tool.
  // A step already done is a way back to it: clicked, the window it belongs
  // to comes back (see wireSteps). There was no way back at all -- only
  // using the icon as it was or cancelling the whole thing.
  function stepsHtml(steps, at) {
    return `<ol class="ipx-steps">${steps.map((t, i) => (i < at
      ? `<li class="done go" data-step="${i}" role="button" tabindex="0" title="Back to ${t}"><i class="material-icons">check</i>${t}</li>`
      : `<li class="${i === at ? 'on' : ''}"><b>${i + 1}</b>${t}</li>`)).join('')}</ol>`;
  }
  function wireSteps(root, onStep) {
    for (const li of root.querySelectorAll('.ipx-steps li.go')) {
      const go = () => onStep(+li.dataset.step);
      li.addEventListener('click', go);
      li.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); go(); } });
    }
  }

  // ── How an icon was made, to make it again ──────────────────────────────
  // When an icon is picked, what it was made from -- the model, its render
  // settings and its framing, or the picture and its framing -- is kept,
  // filed under the finished picture. Opening the picker on an instance whose
  // icon is one of those then offers to edit it from where it was left,
  // rather than starting again from the flat result.
  const RECIPES = 'iconRecipes';
  const RECIPE_MAX = 40;
  const pictureKey = (dataUrl) => {
    // FNV-1a over the whole picture, with its length: two different icons
    // would have to collide on both.
    let h = 0x811c9dc5;
    const str = String(dataUrl || '');
    for (let i = 0; i < str.length; i++) { h ^= str.charCodeAt(i); h = Math.imul(h, 0x01000193); }
    return str.length + ':' + (h >>> 0).toString(16);
  };
  function saveRecipe(dataUrl, recipe) {
    if (!dataUrl || !recipe) return;
    try {
      const all = JSON.parse(localStorage.getItem(RECIPES) || '{}');
      // A picture that is too big to keep is still worth its framing.
      if (recipe.src && recipe.src.length > 1500000) recipe = { ...recipe, src: null };
      all[pictureKey(dataUrl)] = { ...recipe, at: Date.now() };
      const keys = Object.keys(all).sort((a, b) => (all[b].at || 0) - (all[a].at || 0));
      for (const k of keys.slice(RECIPE_MAX)) delete all[k];
      localStorage.setItem(RECIPES, JSON.stringify(all));
    } catch { /* full or unavailable: the icon is still picked */ }
  }
  function loadRecipe(dataUrl) {
    try { return JSON.parse(localStorage.getItem(RECIPES) || '{}')[pictureKey(dataUrl)] || null; }
    catch { return null; }
  }

  /**
   * Turning, sizing and part-switching a rendered model, before it is cropped.
   *
   * A render is not a photograph: it was drawn here, from a model, at an
   * angle and a size this launcher chose, with every part of the model in it.
   * The game hides some of those parts depending on what the mob is doing and
   * nothing in the model data says which -- so rather than guess (which took
   * the hands off a pillager and the legs off a chicken), each part is a
   * switch and the person looking at it decides.
   *
   * `info` is { desc, item, state } from the model picker.
   */
  function openModelAdjust(info, onDone, how = {}) {
    ensureStyle();
    const base = info.desc;
    // Where it was left, when it is being made again (see saveRecipe).
    const was = info.adjust || {};
    let curState = info.state || '';
    let curVariant = info.variant || null;
    const ov = document.createElement('div');
    ov.className = 'modal-overlay active';
    ov.style.zIndex = 6150;
    ov.innerHTML = `<div class="modal-content ipx ip-adjust">
      <div class="ipx-head"><h2>Adjust the render</h2>${stepsHtml(['Choose', 'Adjust', 'Frame'], 1)}<button class="modal-close" id="ipAdjX">✕</button></div>
      <div class="ipx-body">
        <div class="ipx-stage" id="ipAdjStage">
          <img id="ipAdjImg" alt="" class="ipx-preview" draggable="false">
          <div class="ipx-busy" id="ipAdjBusy"></div>
          <p class="ipx-stagehint" id="ipAdjDragHint">Drag it to turn it · it snaps to the sides and the 45s</p>
        </div>
        <div class="ipx-panel ip-scroll">
          <section class="ipx-card">
            <h3><i class="material-icons">3d_rotation</i>View</h3>
            <div class="ip-seg" id="ipAdjDepth" role="radiogroup" style="display:none; margin-bottom:10px;">
              <button type="button" data-depth="flat" title="The picture, as in the inventory">Flat</button>
              <button type="button" data-depth="3d" title="Solid, as the game draws it in the hand or on the ground: it can be turned, and casts a real shadow">3D</button>
            </div>
            <div id="ipAdjTurnWrap">
              <div class="ipx-row"><span class="lbl">Turn</span><input type="range" id="ipAdjYaw" min="-180" max="180" step="1" value="0"><input type="number" class="ipx-num" id="ipAdjYawNum" min="-180" max="180" step="1" value="0" title="Degrees"></div>
              <div class="ipx-row"><span class="lbl">Tilt</span><input type="range" id="ipAdjPitch" min="-180" max="180" step="1" value="0"><input type="number" class="ipx-num" id="ipAdjPitchNum" min="-180" max="180" step="1" value="0" title="Degrees"></div>
            </div>
            <div class="ipx-row"><span class="lbl">Detail</span><input type="range" id="ipAdjSize" min="0" max="3" step="1" value="1"><span class="val" id="ipAdjSizeLabel"></span></div>
          </section>
          <section class="ipx-card">
            <h3><i class="material-icons">light_mode</i>Light</h3>
            <div class="ip-seg" id="ipAdjLight" role="radiogroup">
              <button type="button" data-light="flat" title="Every side at full brightness: the textures as they are">Bright</button>
              <button type="button" data-light="game" title="Lit the way the game lights a block">Game</button>
              <button type="button" data-light="strong" title="The sides fall away into shadow">Dramatic</button>
            </div>
          </section>
          <section class="ipx-card">
            <h3><i class="material-icons">contrast</i>Shadow on the ground</h3>
            <div class="ip-seg" id="ipAdjShadowKind" role="radiogroup">
              <button type="button" data-kind="cast" title="Cast by a light from the shape itself, onto the ground under it">Cast</button>
              <button type="button" data-kind="soft" title="A soft round patch of shade under it">Soft</button>
            </div>
            <div class="ipx-row" style="margin-top:10px;"><span class="lbl">How dark</span><input type="range" id="ipAdjShadow" min="0" max="100" step="5" value="0"><span class="val" id="ipAdjShadowLabel"></span></div>
            <div class="ipx-row"><span class="lbl">Edge</span><input type="range" id="ipAdjBlur" min="0" max="100" step="5" value="25" title="From a hard edge to a very soft one"><span class="val" id="ipAdjBlurLabel"></span></div>
            <label class="ipx-row" style="cursor:pointer;" title="The shadow is fitted in around it rather than moving it off the middle"><input type="checkbox" id="ipAdjCentre" checked> Keep it in the middle, whatever the shadow does</label>
            <div class="ipx-lightrow" id="ipAdjLightWrap">
              <div class="ipx-pad" id="ipAdjLightPad" title="Drag the sun: where the light comes from"><span class="dot"></span></div>
              <div class="ipx-padnote">
                <b>Light from</b>
                <span id="ipAdjLightLabel"></span>
                <div class="ipx-row" style="margin-top:6px;"><span class="lbl">Around</span><input type="number" class="ipx-num" id="ipAdjSunAround" min="-180" max="180" step="1" title="Degrees round from the front: 0 in front, 90 right, 180 behind, -90 left"><span class="val">°</span></div>
                <div class="ipx-row"><span class="lbl">Height</span><input type="number" class="ipx-num" id="ipAdjSunHeight" min="15" max="85" step="1" title="Degrees above the ground: 85 is nearly overhead, 15 low for a long shadow"><span class="val">°</span></div>
                <small>Drag the sun, or type where it is. The middle is straight above; the edge is low, for a long shadow. The sides it lights and the shadow it casts follow it.</small>
              </div>
            </div>
          </section>
          <section class="ipx-card" id="ipAdjVariantWrap" style="display:none;">
            <h3><i class="material-icons">style</i>Variant</h3>
            <select id="ipAdjVariant" style="width:100%;"></select>
          </section>
          <section class="ipx-card" id="ipAdjStateWrap" style="display:none;">
            <h3><i class="material-icons">tune</i>Block state</h3>
            <div id="ipAdjStates" class="ip-states"></div>
          </section>
          <section class="ipx-card" id="ipAdjPartsWrap" style="display:none;">
            <h3><i class="material-icons">category</i>Parts</h3>
            <div id="ipAdjParts" class="ipx-checks"></div>
          </section>
          <section class="ipx-card" id="ipAdjTintWrap" style="display:none;">
            <h3><i class="material-icons">palette</i>Colour</h3>
            <div class="ipx-row">
              <label style="display:flex; align-items:center; gap:5px; cursor:pointer;">
                <input type="checkbox" id="ipAdjTintOn" checked> Coloured
              </label>
              <input type="color" id="ipAdjTint" class="ipx-color">
              <button type="button" id="ipAdjTintReset" class="ipx-ghost">Default</button>
            </div>
            <div id="ipAdjDyes" class="ip-swatches" style="margin-top:8px;"></div>
          </section>
        </div>
      </div>
      <!-- Outside the scrolling part: the buttons stay where they are however
           long the list of parts or variants gets. -->
      <div class="ipx-foot modal-actions"><span class="ipx-hint">Next: frame it in the square.</span><button id="ipAdjCancel" class="ipx-ghost">Cancel</button><button id="ipAdjOk" class="ipx-primary">Continue</button></div>
    </div>`;
    document.body.appendChild(ov);

    const img = ov.querySelector('#ipAdjImg');
    const yaw = ov.querySelector('#ipAdjYaw');
    const pitch = ov.querySelector('#ipAdjPitch');
    const sizeEl = ov.querySelector('#ipAdjSize');
    const sizeLabel = ov.querySelector('#ipAdjSizeLabel');
    const SIZES = [128, 256, 512, 1024];
    if (Number.isFinite(was.yaw)) yaw.value = String(was.yaw);
    if (Number.isFinite(was.pitch)) pitch.value = String(was.pitch);
    if (Number.isFinite(was.size)) sizeEl.value = String(was.size);
    const close = (v) => bye(ov, () => onDone(v));
    ov.querySelector('#ipAdjX').onclick = () => close(null);
    ov.querySelector('#ipAdjCancel').onclick = () => close(null);
    ov.addEventListener('mousedown', e => { if (e.target === ov) close(null); });
    // Back to Choose: the picker is still open underneath.
    wireSteps(ov, () => close(null));

    // Which parts are drawn. Everything the mob is made of, and none of the
    // things it only wears sometimes -- an iron golem's cracks, a creeper's
    // charge -- which come marked for exactly this.
    const off = new Set();
    const startOff = (d) => {
      for (const p of ((d && d.parts) || [])) if (p.off) off.add(p.key);
    };
    let desc = base;
    if (Array.isArray(was.off)) for (const k of was.off) off.add(k);
    else startOff(desc);
    let url = null;

    // A flat item is a picture, not a shape: the game draws a stick by
    // stacking its texture layers and so does this, with no camera involved.
    // Turning and tilting one did nothing at all, so they are not offered.
    const turnWrap = ov.querySelector('#ipAdjTurnWrap');
    // ...unless it is shown solid, the way the game draws an item in the hand
    // or on the ground (BlockRender.extrude): then it is a shape like any
    // block, and turns, and casts a real shadow.
    const depthBox = ov.querySelector('#ipAdjDepth');
    let solidItem = false;
    if (info.adjust && typeof info.adjust.solid === 'boolean') solidItem = info.adjust.solid;
    let solidOf = null, solidDesc = null;
    const asDrawn = async () => {
      if (!(desc && desc.kind === 'layers' && solidItem && window.BlockRender && window.BlockRender.extrude)) return desc;
      if (solidOf !== desc) { solidOf = desc; solidDesc = await window.BlockRender.extrude(desc); }
      return solidDesc || desc;
    };
    const paintDepth = () => {
      depthBox.style.display = desc && desc.kind === 'layers' ? '' : 'none';
      for (const b of depthBox.querySelectorAll('button')) {
        const on = (b.dataset.depth === '3d') === solidItem;
        b.classList.toggle('on', on);
        b.setAttribute('aria-checked', on ? 'true' : 'false');
      }
    };
    depthBox.onclick = (e) => {
      const b = e.target.closest('button[data-depth]');
      if (!b) return;
      solidItem = b.dataset.depth === '3d';
      showTurn(); redraw();
    };
    // An item shows the turning controls flat too: turning one -- by them or
    // by dragging the picture -- makes it solid first, since a flat picture
    // has no other side to turn to (see goSolid).
    const showTurn = () => {
      paintDepth();
      turnWrap.style.display = '';
      try { paintTurnable(); } catch { /* not set up yet: it paints itself */ }
    };

    const partsWrap = ov.querySelector('#ipAdjPartsWrap');
    const partsBox = ov.querySelector('#ipAdjParts');
    function paintParts() {
      partsBox.innerHTML = '';
      const list = (desc && desc.parts) || [];
      partsWrap.style.display = list.length > 1 ? '' : 'none';
      for (const p of list) {
        const l = document.createElement('label');
        l.style.cssText = 'display:flex; align-items:center; gap:5px; cursor:pointer;';
        const cb = document.createElement('input');
        cb.type = 'checkbox';
        cb.checked = !off.has(p.key);
        cb.onchange = () => { if (cb.checked) off.delete(p.key); else off.add(p.key); redraw(); };
        const t = document.createElement('span');
        t.textContent = p.label;
        l.append(cb, t);
        partsBox.appendChild(l);
      }
    }

    // What colour the game paints the tinted faces. It has one answer -- the
    // plains biome, or the item's undyed leather -- and the point of a chosen
    // icon is that it does not have to be the one the game would pick, so the
    // colour is offered, along with the sixteen dyes for the things that are
    // dyed with them.
    const DYES = [
      ['White', '#F9FFFE'], ['Light gray', '#9D9D97'], ['Gray', '#474F52'], ['Black', '#1D1D21'],
      ['Brown', '#835432'], ['Red', '#B02E26'], ['Orange', '#F9801D'], ['Yellow', '#FED83D'],
      ['Lime', '#80C71F'], ['Green', '#5E7C16'], ['Cyan', '#169C9C'], ['Light blue', '#3AB3DA'],
      ['Blue', '#3C44AA'], ['Purple', '#8932B8'], ['Magenta', '#C74EBD'], ['Pink', '#F38BAA'],
    ];
    const hex2rgb = (h) => [1, 3, 5].map(i => parseInt(h.slice(i, i + 2), 16) / 255);
    const rgb2hex = (c) => '#' + c.map(v => Math.round(Math.max(0, Math.min(1, v)) * 255)
      .toString(16).padStart(2, '0')).join('');
    const tintWrap = ov.querySelector('#ipAdjTintWrap');
    const tintOn = ov.querySelector('#ipAdjTintOn');
    const tintEl = ov.querySelector('#ipAdjTint');
    const dyesBox = ov.querySelector('#ipAdjDyes');
    for (const [name, hex] of DYES) {
      const b = document.createElement('button');
      b.type = 'button';
      b.title = name;
      b.style.cssText = `width:18px;height:18px;padding:0;border:1px solid var(--border-dark);
        border-radius:3px;background:${hex};cursor:pointer;`;
      b.onclick = () => {
        tintEl.value = hex; tintEl.dataset.touched = '1'; tintOn.checked = true; redraw();
      };
      dyesBox.appendChild(b);
    }
    // The colour it would be left to itself, which is what "Default" goes back
    // to and what the picker starts on.
    const ownTint = () => {
      if (desc && desc.kind === 'layers') {
        const first = (desc.layerTints || []).find(Boolean);
        if (first) return rgb2hex(first);
      }
      return desc && desc.tint ? rgb2hex(desc.tint) : '#91BD59';
    };
    function paintTint() {
      const any = !!(window.BlockRender && window.BlockRender.tinted && window.BlockRender.tinted(desc));
      tintWrap.style.display = any ? '' : 'none';
      // Only the dyed things are dyed; a fern's green is not one of the
      // sixteen and offering them beside it would say it was.
      dyesBox.style.display = (desc && (desc.layerTints || []).some(Boolean)) ? '' : 'none';
      if (any && !tintEl.dataset.touched) tintEl.value = ownTint();
    }
    tintEl.oninput = () => { tintEl.dataset.touched = '1'; tintOn.checked = true; redraw(); };
    tintOn.onchange = redraw;
    ov.querySelector('#ipAdjTintReset').onclick = () => {
      delete tintEl.dataset.touched;
      tintEl.value = ownTint();
      tintOn.checked = true;
      redraw();
    };

    // The same model wearing a different skin: a cow is six textures, a
    // cushion sixteen.
    const variantWrap = ov.querySelector('#ipAdjVariantWrap');
    const variantSel = ov.querySelector('#ipAdjVariant');
    // The list belongs to the THING, not to the variant of it you are looking
    // at. Some of a mob's skins come with a model of their own -- a cold cow
    // is its own layer -- and that layer's own list of skins is just itself,
    // so picking "cold" rebuilt the dropdown with one entry in it and then
    // hid it for having only one. It is built once and kept; a later
    // description only replaces it if it has MORE to offer.
    let varList = (base && base.variants) || [];

    // A player wears whatever skin you give it.
    //
    // The nine in the jar are the game's own, and the thing anybody actually
    // wants on a player, a player head or a slim player is one of THEIRS. So
    // every skin in the library is offered alongside them, as the picture
    // itself rather than as a path into the jar -- which is how the editor's
    // "copy faces from a skin" picker takes one too.
    const PLAYER_LAYER = /^(player|player_slim|player_head)$/;
    const wearsSkins = () => !!(info.item && (
      PLAYER_LAYER.test(String(info.item.id).replace(/^entity:/, ''))
      || /(^|:)(player_head|player_wall_head)$/.test(String(info.item.id))));
    async function addLibrarySkins() {
      if (!wearsSkins() || !ipcRenderer) return;
      let lib = [];
      try { lib = await ipcRenderer.invoke('skins:allLibrary'); } catch { return; }
      const mine = (lib || []).filter(sk => sk && sk.base64).map(sk => ({
        path: /^data:/.test(sk.base64) ? sk.base64 : 'data:image/png;base64,' + sk.base64,
        label: sk.name || 'Saved skin',
        layer: null,
        key: 'skin:' + sk.id,
      }));
      if (!mine.length || !ov.isConnected) return;
      varList = [...varList, ...mine];
      paintVariants();
    }

    function paintVariants() {
      const fresh = (desc && desc.variants) || [];
      if (fresh.length > varList.length) varList = fresh;
      const list = varList;
      variantWrap.style.display = list.length > 1 ? '' : 'none';
      if (list.length < 2) return;
      variantSel.innerHTML = '';
      // A texture path is not a key on its own: every minecart wears the same
      // one, so the backend names each entry and that is what is picked by.
      const keyOf = (v) => v.key || v.path;
      for (const v of list) {
        const o = document.createElement('option');
        o.value = keyOf(v);
        o.textContent = v.label || String(v.path || '').split('/').pop().replace(/\.png$/, '');
        variantSel.appendChild(o);
      }
      // Whichever of them this is. A variant that brought its own layer with
      // it answers under that layer's name, so the key is tried first and the
      // texture and the model after it.
      const here = list.find(v => [desc.variantKey, desc.variantOf].includes(keyOf(v)))
        || list.find(v => v.path && v.path === desc.texture)
        || list.find(v => keyOf(v) === desc.variantOf)
        || list[0];
      variantSel.value = keyOf(here);
      variantSel.onchange = async () => {
        // A mob's variants are textures on one model; an item's are whole
        // models -- every trim on a chestplate, every hand position on a
        // clock -- so which one is asked for depends on what this is.
        //
        // Except that some of a mob's skins come with a model of their own: a
        // cold chicken has no beak, a warm cow no horns. Those carry the layer
        // they belong to, and it is asked for instead, or the new skin goes on
        // the old shape.
        const pick = (list || []).find(v => keyOf(v) === variantSel.value);
        curVariant = pick ? { path: pick.path || variantSel.value, layer: pick.layer || null, key: keyOf(pick) } : null;
        const next = info.item && info.item.kind === 'entity'
          ? await ipcRenderer.invoke('model:entity', {
            profileId: opts0.instanceId ?? null, version: opts0.version || null, overrides: !!info.overrides,
            name: (pick && pick.layer) || String(info.item.id).replace(/^entity:/, ''),
            texture: (pick && pick.path) || null,
          })
          : await ipcRenderer.invoke('model:describe', {
            profileId: opts0.instanceId ?? null, version: opts0.version || null, overrides: !!info.overrides,
            id: info.item.id, state: info.state || undefined,
            variant: (pick && pick.path) || variantSel.value,
          });
        // The list follows the model: a cold cow's skins are its own.
        if (next && !next.error) { desc = next; startOff(desc); paintParts(); paintVariants(); paintTint(); showTurn(); redraw(); }
      };
    }

    // ── The same block in another state ──────────────────────────────────
    //
    // A blockstate is a list of combinations: oak_stairs has forty of them,
    // "facing=east,half=top,shape=outer_left" and the thirty-nine others.
    // Offering that list as one dropdown is offering somebody a product of
    // three separate decisions and asking them to find the row they want --
    // and with a door (facing × half × hinge × open × powered, sixty-four
    // rows) it is unusable.
    //
    // They are separate decisions, so they get separate dropdowns: which way
    // it faces, which half, which shape. The combinations are still what the
    // game has, and that is what the dropdowns are built FROM -- so a
    // property only offers the values this block really has, and nothing can
    // be asked for that does not exist.
    const stateWrap = ov.querySelector('#ipAdjStateWrap');
    const stateBox = ov.querySelector('#ipAdjStates');

    /** "facing=east,half=top" -> { facing: "east", half: "top" } */
    const readState = (s) => {
      const out = {};
      for (const bit of String(s || '').split(',')) {
        if (!bit) continue;
        const at = bit.indexOf('=');
        if (at < 0) continue;
        out[bit.slice(0, at)] = bit.slice(at + 1);
      }
      return out;
    };
    // Written the way the game writes it: the properties in the order the
    // blockstate file lists them, which is the order they came in.
    const writeState = (props, order) =>
      order.filter(k => props[k] != null).map(k => `${k}=${props[k]}`).join(',');

    // A word a person reads rather than an identifier: "outer_left" ->
    // "Outer left", "north" -> "North".
    const pretty = (s) => {
      const t = String(s).replace(/_/g, ' ').trim();
      return t ? t[0].toUpperCase() + t.slice(1) : t;
    };

    async function loadStates() {
      if (!info.item || info.item.kind !== 'block') return;
      let r = null;
      try {
        r = await ipcRenderer.invoke('model:states', {
          profileId: opts0.instanceId ?? null, version: opts0.version || null, overrides: !!info.overrides, id: info.item.id,
        });
      } catch { /* a block with no states is the usual case */ }
      const list = (Array.isArray(r) ? r : ((r && r.states) || []))
        .map(st => (typeof st === 'string' ? { state: st } : st))
        .filter(st => st && typeof st.state === 'string');
      if (list.length < 2) return;

      const states = list.map(st => st.state);
      const preferred = (list.find(st => st.preferred) || {}).state || '';
      let current = states.includes(info.state) ? info.state
        : (states.includes(preferred) ? preferred : states[0]);

      // The properties, in the order the blockstate file lists them, and
      // every value each one is ever given.
      const order = [];
      const values = new Map();
      for (const s of states) {
        for (const [k, v] of Object.entries(readState(s))) {
          if (!values.has(k)) { values.set(k, []); order.push(k); }
          const have = values.get(k);
          if (!have.includes(v)) have.push(v);
        }
      }
      // A property with one value is not a decision; it is a fact about the
      // block, and a dropdown that can only say one thing is noise.
      const choosable = order.filter(k => (values.get(k) || []).length > 1);

      stateWrap.style.display = '';
      stateBox.innerHTML = '';
      // Made before either branch below: useState puts the dropdowns where
      // the state is, and with no dropdowns that is simply nothing to do.
      const selects = new Map();

      // Nothing named, or nothing to choose between: the old single list,
      // which is still right for a blockstate whose variants are not
      // property=value at all.
      if (!choosable.length) {
        const sel = document.createElement('select');
        sel.style.width = '100%';
        for (const s of states) {
          const o = document.createElement('option');
          o.value = s;
          o.textContent = s || 'default';
          sel.appendChild(o);
        }
        sel.value = current;
        sel.onchange = () => useState(sel.value);
        stateBox.appendChild(sel);
        return;
      }

      for (const key of choosable) {
        const row = document.createElement('label');
        row.className = 'ip-state-row';
        const name = document.createElement('span');
        name.textContent = pretty(key);
        const sel = document.createElement('select');
        for (const v of values.get(key)) {
          const o = document.createElement('option');
          o.value = v;
          o.textContent = pretty(v);
          sel.appendChild(o);
        }
        sel.onchange = () => pick(key, sel.value);
        row.append(name, sel);
        stateBox.appendChild(row);
        selects.set(key, sel);
      }

      show(current);

      /**
       * One property changed. Which combination is that?
       *
       * Usually the obvious one -- everything else as it was. But a
       * blockstate is not always a full grid: a door's hinge only exists
       * while it is a door, and some mods' blocks list combinations that
       * others skip. So the answer is the state that has the new value and
       * differs from where we are in as few other ways as possible, which
       * for a full grid IS the obvious one.
       */
      function pick(key, value) {
        const now = readState(current);
        const want = { ...now, [key]: value };
        const exact = writeState(want, order);
        if (states.includes(exact)) return useState(exact);
        let best = null, bestScore = -1;
        for (const s of states) {
          const p = readState(s);
          if (p[key] !== value) continue;
          let same = 0;
          for (const k of order) if (p[k] != null && p[k] === now[k]) same++;
          if (same > bestScore) { bestScore = same; best = s; }
        }
        if (best == null) { show(current); return; }     // nothing has it: put the dropdown back
        useState(best);
      }

      /** Put the dropdowns where the state actually is. */
      function show(state) {
        const props = readState(state);
        for (const [key, sel] of selects) if (props[key] != null) sel.value = props[key];
      }

      async function useState(state) {
        current = state;
        curState = state;
        show(state);
        const next = await ipcRenderer.invoke('model:describe', {
          profileId: opts0.instanceId ?? null, version: opts0.version || null, overrides: !!info.overrides,
          id: info.item.id, state,
        });
        if (next && !next.error) { desc = next; startOff(desc); paintParts(); paintVariants(); paintTint(); showTurn(); redraw(); }
      }

    }

    // Lighting and the shadow under it. Not carried over to the next icon
    // (see below): each starts from the defaults, or from how it was made.
    const lightBox = ov.querySelector('#ipAdjLight');
    const shadowEl = ov.querySelector('#ipAdjShadow');
    const shadowLabel = ov.querySelector('#ipAdjShadowLabel');
    const kindBox = ov.querySelector('#ipAdjShadowKind');
    let light = 'game';
    // Cast: a real shadow, from a light, in the 3D render. Soft: a round
    // patch of shade painted under the picture -- which is also what a flat
    // item gets, having no shape in 3D to cast one.
    let shadowKind = 'cast';
    const centreEl = ov.querySelector('#ipAdjCentre');
    // How soft the shadow's edge is, 0 (hard) to 100.
    const blurEl = ov.querySelector('#ipAdjBlur');
    const blurLabel = ov.querySelector('#ipAdjBlurLabel');
    // Every icon starts from the defaults, or -- being made again -- from
    // exactly how it was made. Nothing carries over from the last icon: the
    // light and shadow chosen for one used to become every later one's.
    if (was.light && ['flat', 'game', 'strong'].includes(was.light)) light = was.light;
    if (Number.isFinite(was.shadow)) shadowEl.value = String(was.shadow);
    if (was.kind && ['cast', 'soft'].includes(was.kind)) shadowKind = was.kind;
    if (typeof was.centre === 'boolean') centreEl.checked = was.centre;
    if (Number.isFinite(was.blur)) blurEl.value = String(was.blur);
    const paintBlur = () => {
      const v = +blurEl.value;
      blurLabel.textContent = v === 0 ? 'Sharp' : v >= 100 ? 'Softest' : v + '%';
    };
    blurEl.oninput = () => { paintBlur(); redraw({ quick: true }); };
    blurEl.onchange = () => redraw();
    paintBlur();
    centreEl.onchange = () => redraw();
    // ── where the light comes from ──
    // A pad seen from above the model as you look at it: up is away from
    // you, right is right. The middle is straight overhead and the rim is
    // low in the sky, for a long shadow. Turned into a direction in the
    // model's world, which the renderer uses for the shadow AND for how
    // each face is lit.
    const pad = ov.querySelector('#ipAdjLightPad');
    const sunDot = pad.querySelector('.dot');
    const lightWrap = ov.querySelector('#ipAdjLightWrap');
    const lightLabel = ov.querySelector('#ipAdjLightLabel');
    // Halfway up, in front of it and to the left.
    let sun = { x: -0.4, y: -0.4 };
    if (was.sun && Number.isFinite(was.sun.x) && Number.isFinite(was.sun.y)) sun = { x: was.sun.x, y: was.sun.y };
    const lightFromSun = () => {
      const r = Math.min(1, Math.hypot(sun.x, sun.y));
      const el = (85 - r * 70) * Math.PI / 180;
      const R = Math.SQRT1_2;
      // Screen right is (1, 0, -1), away from you is (-1, 0, -1): the camera
      // looks down the (1, 1, 1) diagonal.
      let hx = sun.x * R - sun.y * R, hz = -sun.x * R - sun.y * R;
      const hl = Math.hypot(hx, hz);
      if (hl < 1e-6) return [0, 1, 0];
      hx /= hl; hz /= hl;
      return [hx * Math.cos(el), Math.sin(el), hz * Math.cos(el)];
    };
    const sunWords = () => {
      const r = Math.hypot(sun.x, sun.y);
      if (r < 0.08) return 'Straight above';
      const side = [sun.y > 0.35 * r ? 'behind' : sun.y < -0.35 * r ? 'in front' : '', sun.x < -0.35 * r ? 'left' : sun.x > 0.35 * r ? 'right' : '']
        .filter(Boolean).join(', ');
      return `${r < 0.4 ? 'High' : r < 0.75 ? 'Halfway up' : 'Low'}${side ? ', ' + side : ''}`;
    };
    // The same sun as two numbers: how far round from the front (0 in
    // front, 90 to the right, 180 behind, -90 to the left) and how high above
    // the ground, in degrees -- the pad's middle is 85 and its rim 15 (see
    // lightFromSun).
    const aroundEl = ov.querySelector('#ipAdjSunAround');
    const heightEl = ov.querySelector('#ipAdjSunHeight');
    const sunAngles = () => {
      const r = Math.min(1, Math.hypot(sun.x, sun.y));
      return { around: r < 1e-6 ? 0 : Math.round(Math.atan2(sun.x, -sun.y) * 180 / Math.PI), height: Math.round(85 - r * 70) };
    };
    const sunFromAngles = (around, height) => {
      const r = Math.max(0, Math.min(1, (85 - Math.max(15, Math.min(85, height))) / 70));
      const a = around * Math.PI / 180;
      sun = { x: Math.round(Math.sin(a) * r * 1000) / 1000, y: Math.round(-Math.cos(a) * r * 1000) / 1000 };
    };
    const paintSun = () => {
      sunDot.style.left = `${50 + sun.x * 50}%`;
      sunDot.style.top = `${50 - sun.y * 50}%`;
      lightLabel.textContent = sunWords();
      const g = sunAngles();
      if (document.activeElement !== aroundEl) aroundEl.value = String(g.around);
      if (document.activeElement !== heightEl) heightEl.value = String(g.height);
    };
    const typedSun = () => {
      const a = Number(aroundEl.value), h = Number(heightEl.value);
      if (!Number.isFinite(a) || !Number.isFinite(h)) return;
      sunFromAngles(((a + 180) % 360 + 360) % 360 - 180, h);
      paintSun(); redraw();
    };
    aroundEl.onchange = heightEl.onchange = typedSun;
    aroundEl.onkeydown = heightEl.onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); typedSun(); e.target.blur(); } };
    let sunRaf = 0;
    const sunAt = (e) => {
      const r = pad.getBoundingClientRect();
      let x = ((e.clientX - r.left) / r.width) * 2 - 1, y = -(((e.clientY - r.top) / r.height) * 2 - 1);
      const d = Math.hypot(x, y);
      if (d > 1) { x /= d; y /= d; }
      sun = { x: Math.round(x * 100) / 100, y: Math.round(y * 100) / 100 };
      paintSun();
      if (!sunRaf) sunRaf = requestAnimationFrame(() => { sunRaf = 0; redraw(); });
    };
    pad.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      try { pad.setPointerCapture(e.pointerId); } catch { }
      pad.classList.add('dragging');
      sunAt(e);
    });
    pad.addEventListener('pointermove', (e) => { if (pad.classList.contains('dragging')) sunAt(e); });
    const sunUp = () => { if (!pad.classList.contains('dragging')) return; pad.classList.remove('dragging'); };
    pad.addEventListener('pointerup', sunUp);
    pad.addEventListener('pointercancel', sunUp);
    paintSun();

    kindBox.onclick = (e) => {
      const b = e.target.closest('button[data-kind]');
      if (!b) return;
      shadowKind = b.dataset.kind;
      if (!+shadowEl.value) shadowEl.value = '60';
      paintLight(); redraw();
    };
    const paintLight = () => {
      for (const b of lightBox.querySelectorAll('button')) {
        const on = b.dataset.light === light;
        b.classList.toggle('on', on);
        b.setAttribute('aria-checked', on ? 'true' : 'false');
      }
      for (const b of kindBox.querySelectorAll('button')) {
        const on = b.dataset.kind === shadowKind;
        b.classList.toggle('on', on);
        b.setAttribute('aria-checked', on ? 'true' : 'false');
      }
      const v = +shadowEl.value;
      shadowLabel.textContent = v ? v + '%' : 'None';
      // The sun only matters to a shadow it casts.
      if (lightWrap) lightWrap.classList.toggle('off', !(shadowKind === 'cast' && v > 0));
    };
    lightBox.onclick = (e) => {
      const b = e.target.closest('button[data-light]');
      if (!b) return;
      light = b.dataset.light;
      paintLight(); redraw();
    };
    shadowEl.oninput = () => { paintLight(); redraw(); };
    paintLight();

    // One render at a time, and the newest settings next. Every step of a
    // slider used to start a render of its own, all of them at once, so the
    // picture trailed behind the slider by however many were queued. While
    // something is being dragged the render is a rougher, smaller one; the
    // full one follows when it is let go.
    let rendering = false, again = false, quick = false, hold = null;
    function redraw(opts) {
      quick = !!(opts && opts.quick);
      if (rendering) { again = true; return; }
      rendering = true;
      (async () => {
        try {
          do { again = false; await drawOnce(quick); } while (again && ov.isConnected);
        } finally { rendering = false; }
      })();
    }
    const busy = ov.querySelector('#ipAdjBusy');
    async function drawOnce(rough) {
      if (!window.BlockRender || !desc) return;
      const full = SIZES[+sizeEl.value] || 256;
      const size = rough ? Math.min(full, 192) : full;
      sizeLabel.textContent = full + 'px';
      const d = await asDrawn();
      const shown = off.size && d.elements
        ? { ...d, elements: d.elements.filter(el => !off.has(el.group || '')) }
        : d;
      const cast = shadowKind === 'cast' && +shadowEl.value > 0;
      const slow = setTimeout(() => { if (busy) busy.classList.add('on'); }, 150);
      const out = await window.BlockRender.render(shown, {
        size,
        quick: rough,
        hold: rough ? hold : null,
        // The model's own x rotation is the game's, about the world axis; the
        // slider's is a tilt towards the viewer, over whatever it is turned to.
        rotX: d.rotX || 0,
        tilt: +pitch.value,
        rotY: (d.rotY || 0) + (+yaw.value),
        uvlock: !!d.uvlock,
        // The switches decide; `off` already holds the ones that start off.
        overlays: true,
        // The chosen colour, or none at all.
        tint: tintOn.checked,
        tintColor: tintOn.checked && tintEl.dataset.touched ? hex2rgb(tintEl.value) : null,
        light,
        castShadow: cast ? +shadowEl.value / 100 : 0,
        lightFrom: lightFromSun(),
        shadowBlur: +blurEl.value / 100,
        // Framed about the thing itself, the shadow fitted in around it.
        centre: centreEl.checked,
      }).then(u => (u && +shadowEl.value && !cast ? groundShadow(u, +shadowEl.value / 100, centreEl.checked, +blurEl.value / 100) : u));
      clearTimeout(slow);
      if (!ov.isConnected) return;
      if (busy) busy.classList.remove('on');
      if (out) { url = out; img.src = out; }
    }
    // ── turning it ──
    // By the sliders or by dragging the picture itself; either way it comes
    // to rest on the sides and the diagonals when it is near one.
    const yawNum = ov.querySelector('#ipAdjYawNum');
    const pitchNum = ov.querySelector('#ipAdjPitchNum');
    const SNAP_DEG = 6;
    const snapAngle = (v) => {
      const near = Math.round(v / 45) * 45;
      return Math.abs(near - v) <= SNAP_DEG ? near : Math.round(v);
    };
    const wrap = (v) => ((((v + 180) % 360) + 360) % 360) - 180;
    const paintAngles = () => {
      if (document.activeElement !== yawNum) yawNum.value = yaw.value;
      if (document.activeElement !== pitchNum) pitchNum.value = pitch.value;
    };
    // While it is being moved, the framing of where it started is held (see
    // BlockRender's `hold`), so it turns in place rather than breathing.
    const startHold = () => { if (!hold) { const f = window.BlockRender.frame && window.BlockRender.frame(); hold = f ? { ...f } : null; } };
    const endHold = () => { hold = null; redraw(); };
    const goSolid = () => {
      if (!(desc && desc.kind === 'layers') || solidItem) return;
      solidItem = true;
      showTurn();
    };
    const turnTo = (y, t, rough, exact) => {
      goSolid();
      yaw.value = String(exact ? Math.round(wrap(y)) : snapAngle(wrap(y)));
      pitch.value = String(exact ? Math.round(Math.max(-180, Math.min(180, t))) : snapAngle(Math.max(-180, Math.min(180, t))));
      paintAngles();
      if (rough) startHold();
      redraw({ quick: rough });
    };
    yaw.oninput = () => turnTo(+yaw.value, +pitch.value, true);
    pitch.oninput = () => turnTo(+yaw.value, +pitch.value, true);
    yaw.onchange = pitch.onchange = endHold;
    // Typed: exactly what was typed, no snapping.
    const typed = () => {
      const y = Number(yawNum.value), t = Number(pitchNum.value);
      if (!Number.isFinite(y) || !Number.isFinite(t)) return;
      turnTo(y, t, false, true);
    };
    yawNum.onchange = pitchNum.onchange = typed;
    yawNum.onkeydown = pitchNum.onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); typed(); e.target.blur(); } };
    const stageEl = ov.querySelector('#ipAdjStage');
    const dragHint = ov.querySelector('#ipAdjDragHint');
    let spin = null;
    stageEl.addEventListener('pointerdown', (e) => {
      e.preventDefault();
      goSolid();
      spin = { x: e.clientX, y: e.clientY, yaw: +yaw.value, pitch: +pitch.value };
      try { stageEl.setPointerCapture(e.pointerId); } catch { }
      stageEl.classList.add('turning');
    });
    stageEl.addEventListener('pointermove', (e) => {
      if (!spin) return;
      // Half a degree a pixel: across the stage is most of a full turn. The
      // side nearest you follows the mouse, and dragging down brings the top
      // towards you -- the angles run the other way round to the mouse.
      const dx = (e.clientX - spin.x) * 0.5, dy = (e.clientY - spin.y) * 0.5;
      turnTo(spin.yaw - dx, spin.pitch - dy, true);
    });
    const endSpin = () => { if (!spin) return; spin = null; stageEl.classList.remove('turning'); endHold(); };
    stageEl.addEventListener('pointerup', endSpin);
    stageEl.addEventListener('pointercancel', endSpin);
    const paintTurnable = () => {
      stageEl.style.cursor = 'grab';
      if (dragHint) {
        dragHint.style.display = '';
        dragHint.textContent = desc && desc.kind === 'layers' && !solidItem
          ? 'Drag it to turn it · it becomes 3D to turn'
          : 'Drag it to turn it · it snaps to the sides and the 45s';
      }
    };
    paintAngles();
    sizeEl.oninput = () => redraw();
    // What it takes to make this render again (see saveRecipe).
    const recipe = () => ({
      v: 1, kind: 'model', item: info.item || null, state: curState || '', overrides: !!info.overrides,
      variant: curVariant,
      adjust: {
        yaw: +yaw.value, pitch: +pitch.value, size: +sizeEl.value, light, shadow: +shadowEl.value,
        kind: shadowKind, sun: { ...sun }, centre: centreEl.checked, blur: +blurEl.value,
        solid: solidItem, tintOn: tintOn.checked, tint: tintEl.dataset.touched ? tintEl.value : null,
        off: [...off],
      },
    });
    ov.querySelector('#ipAdjOk').onclick = () => {
      if (!how.keep) { close(url); return; }
      // Kept, hidden, while it is framed: going back to it from the frame
      // brings it back exactly as it was left.
      ov.style.display = 'none';
      onDone(url, {
        back: () => { ov.style.display = ''; },
        done: () => { if (ov.isConnected) bye(ov); },
        recipe,
      });
    };

    if (typeof was.tintOn === 'boolean') tintOn.checked = was.tintOn;
    if (was.tint) { tintEl.value = was.tint; tintEl.dataset.touched = '1'; }
    paintParts();
    paintVariants();
    addLibrarySkins();
    paintTint();
    showTurn();
    loadStates();
    redraw();
  }
  /**
   * A render standing on the ground: a soft shadow under it, where the
   * ground would be.
   *
   * The render is drawn to fill its square, so it is shrunk a little and
   * lifted to leave room under it, and the shadow is laid at its foot: an
   * ellipse as wide as the thing is, flattened the way a patch of floor seen
   * from the render's angle is, darkest in the middle and fading out.
   * `strength` is 0..1.
   */
  function groundShadow(src, strength, centred, blur = 0.25) {
    return new Promise((resolve) => {
      const im = new Image();
      im.onload = () => {
        const W = im.naturalWidth, H = im.naturalHeight;
        if (!W || !H) return resolve(src);
        // Where the thing actually is in its square.
        const probe = document.createElement('canvas');
        probe.width = W; probe.height = H;
        const pc = probe.getContext('2d');
        pc.drawImage(im, 0, 0);
        let data;
        try { data = pc.getImageData(0, 0, W, H).data; } catch { return resolve(src); }
        let x0 = W, x1 = -1, y0 = H, y1 = -1;
        for (let y = 0; y < H; y++) {
          for (let x = 0; x < W; x++) {
            if (data[(y * W + x) * 4 + 3] > 24) {
              if (x < x0) x0 = x; if (x > x1) x1 = x;
              if (y < y0) y0 = y; if (y > y1) y1 = y;
            }
          }
        }
        if (x1 < 0) return resolve(src);
        const out = document.createElement('canvas');
        out.width = W; out.height = H;
        const cx = out.getContext('2d');
        cx.imageSmoothingEnabled = false;
        // Shrunk about its middle so its foot clears the bottom by the depth
        // of the shadow.
        const bw = x1 - x0 + 1, bh = y1 - y0 + 1;
        const room = H * 0.12;
        // Centred, there has to be the shadow's room both above and below.
        const k = Math.min(1, (H - room * (centred ? 2.6 : 1.6)) / bh, (W * 0.96) / bw);
        const dw = W * k, dh = H * k;
        const footNow = y1 + 1;
        // Centred: the thing's own middle on the square's, the shadow under it.
        // Otherwise the picture as a whole is lifted to make room.
        const dx = centred ? W / 2 - ((x0 + x1 + 1) / 2) * k : (W - dw) / 2;
        const dy = centred ? H / 2 - ((y0 + y1 + 1) / 2) * k : Math.min((H - dh) / 2, H - room - footNow * k);
        const foot = dy + footNow * k;
        const midX = dx + ((x0 + x1 + 1) / 2) * k;
        const rx = Math.max(4, bw * k * 0.5 * 0.92);
        const ry = Math.max(2, Math.min(room * 0.8, rx * 0.26));
        cx.save();
        cx.translate(midX, foot - ry * 0.35);
        cx.scale(1, ry / rx);
        const g = cx.createRadialGradient(0, 0, 0, 0, 0, rx);
        const a = Math.max(0, Math.min(1, strength)) * 0.75;
        // How soft its edge is: at 0 it is solid to the rim, and the softer
        // it is the further in the fading starts (the old look is 0.25).
        const b = Math.max(0, Math.min(1, Number(blur) || 0));
        const solidTo = Math.max(0, 0.97 - b * 0.97);
        g.addColorStop(0, `rgba(0,0,0,${a})`);
        g.addColorStop(solidTo, `rgba(0,0,0,${b < 0.02 ? a : a * (1 - b * 0.45)})`);
        g.addColorStop(1, 'rgba(0,0,0,0)');
        cx.fillStyle = g;
        cx.beginPath();
        cx.arc(0, 0, rx, 0, Math.PI * 2);
        cx.fill();
        cx.restore();
        cx.drawImage(im, 0, 0, W, H, Math.round(dx), Math.round(dy), Math.round(dw), Math.round(dh));
        try { resolve(out.toDataURL('image/png')); } catch { resolve(src); }
      };
      im.onerror = () => resolve(src);
      im.src = src;
    });
  }

  // The options the picker was opened with, so the adjust dialog can ask for
  // the same instance's models.
  let opts0 = {};

  // Crop + optional circle mask. Everything reaching this is already a data:
  // URL, so the canvas is never tainted and toDataURL always works.
  function openCropper(src, onDone, opts) {
    // The cropper can be opened on its own -- the settings page frames the
    // launcher's background with it without ever opening the picker -- and
    // it was the one entry point that did not put the stylesheet in first.
    // So its own section titles, its slider row and the layout that keeps
    // the buttons in view had no rules at all on that page.
    ensureStyle();
    const ov = document.createElement('div');
    ov.className = 'modal-overlay active';
    ov.style.zIndex = 6200;
    // Why this is a flex column with its own scrolling middle.
    //
    // It was an ordinary modal: one tall column, bounded at 85vh, with the
    // browser's own scrollbar. In an 800-pixel window that came to 757
    // pixels of content in a 676-pixel box, which put "Use this" and
    // "Cancel" below the bottom edge, cut in half. Scrolling was the way to
    // them in theory and not in practice: the square in the middle takes up
    // most of the dialog and it answers the wheel by ZOOMING, so the wheel
    // only scrolled over the few pixels of margin either side of it.
    //
    // So the buttons are no longer in the scrolling part, and the square is
    // allowed to shrink -- `44vh` rather than the full width -- which makes
    // the dialog fit a short window outright instead of fitting it by being
    // scrolled.
    ov.innerHTML = `<div class="modal-content ipx ip-crop">
      <div class="ipx-head"><h2>${(opts && opts.title) || 'Frame the icon'}</h2>${opts && opts.steps ? stepsHtml(opts.steps, opts.steps.length - 1) : ''}<button class="modal-close" id="ipCropX">✕</button></div>
      <div class="ipx-body ip-crop-body">
        <div class="ipx-stage ipx-stage-crop">
          <!-- Square, and as big as the room allows: it shrinks with the
               window rather than pushing the buttons off it. -->
          <div id="ipCropStage" class="ipx-square" style="touch-action:none; cursor:grab;">
            <canvas id="ipCropCv" style="width:100%; height:100%; display:block; pointer-events:none;"></canvas>
          </div>
          <p id="ipCropHint" class="ipx-stagehint">Drag to choose what's in frame · scroll to zoom</p>
        </div>
        <div class="ipx-panel">
          <section class="ipx-card">
            <h3><i class="material-icons">crop</i>Framing</h3>
            <div class="ipx-row"><span class="lbl">Zoom</span><input type="range" id="ipCropZoom" min="100" max="400" value="100"></div>
            <!-- Lining a picture up with the square by eye is a pixel-at-a-time
                 job, and being one pixel out is visible in a 32-pixel icon. -->
            <label class="ipx-row" style="cursor:pointer;"><input type="checkbox" id="ipCropSnap"> Snap to the edges and the middle — of the square, of the render, and of the render with its shadow</label>
          </section>
          <section class="ipx-card">
            <h3><i class="material-icons">rounded_corner</i>Corners</h3>
            <div class="ipx-row"><span class="lbl">Rounding</span><input type="range" id="ipCropRound" min="0" max="50" value="0"><span class="val" id="ipCropRoundLabel"></span></div>
          </section>
          <!-- A colour under the picture, filling the square: a render or a
               cut-out icon on a tile of its own, rounded with the corners. -->
          <section class="ipx-card">
            <h3><i class="material-icons">format_color_fill</i>Background</h3>
            <div class="ip-swatches" id="ipCropBack"></div>
          </section>
        </div>
      </div>
      <div class="ipx-foot modal-actions"><span class="ipx-hint"></span><button id="ipCropCancel" class="ipx-ghost">Cancel</button><button id="ipCropEdit" class="ipx-ghost" title="Draw on it, as in a paint program"><i class="material-icons" style="font-size:16px;vertical-align:middle;">brush</i> Edit</button><button id="ipCropOk" class="ipx-primary">Use this</button></div>
    </div>`;
    document.body.appendChild(ov);

    const cv = ov.querySelector('#ipCropCv');
    const stage = ov.querySelector('#ipCropStage');
    const zoomEl = ov.querySelector('#ipCropZoom');
    // How rounded, as a percentage of half the icon's width: 0 is a square,
    // 50 is a circle, and everything between is a rounded square. It used to be
    // a checkbox, which only offered those two ends.
    const roundEl = ov.querySelector('#ipCropRound');
    const roundLabel = ov.querySelector('#ipCropRoundLabel');
    const OUT = 256;
    cv.width = OUT; cv.height = OUT;
    const cx = cv.getContext('2d');
    const im = new Image();
    // 1 is "cover": the square is filled, and for anything that is not already
    // square part of the image is outside it. Below 1 the image shrinks toward
    // "contain", where all of it is in frame with transparent bars either side
    // — which is the only way to get a wide banner in whole. minZoom is exactly
    // the contain-to-cover ratio, so a 16:9 screenshot zooms out to 56% and a
    // square image cannot zoom out at all, because it has nothing outside the
    // frame to go and find.
    let zoom = 1, minZoom = 1, ox = 0, oy = 0, drag = null;
    const fitZoom = () => {
      const w = im.naturalWidth, h = im.naturalHeight;
      if (!w || !h) return 1;
      return Math.min(1, Math.min(w, h) / Math.max(w, h));
    };

    // ── the colour under it ──
    // None, the theme's own colours, black and white, or any colour. The
    // rounding is the square's, so it rounds the colour too.
    let backdrop = null;
    const backBox = ov.querySelector('#ipCropBack');
    const css = getComputedStyle(document.documentElement);
    const asHex = (c) => {
      const t = document.createElement('canvas').getContext('2d');
      t.fillStyle = '#000'; t.fillStyle = String(c || '').trim() || '#000';
      const v = t.fillStyle;
      return /^#[0-9a-f]{6}$/i.test(v) ? v : '#000000';
    };
    const SWATCHES = [
      ['None', null],
      ['Theme colour', asHex(css.getPropertyValue('--base-color'))],
      ['Theme second colour', asHex(css.getPropertyValue('--secondary-color'))],
      ['Theme third colour', asHex(css.getPropertyValue('--third-color'))],
      ['White', '#ffffff'],
      ['Black', '#000000'],
      ['Theme dark', asHex(css.getPropertyValue('--very-dark') || '#1d1d21')],
    ].filter(([, c], i, all) => c === null || all.findIndex(([, d]) => d === c) === i);
    const custom = document.createElement('input');
    custom.type = 'color';
    custom.title = 'Any colour';
    custom.style.cssText = 'width:34px; height:24px; padding:0; margin:0; border:1px solid var(--border-dark); background:none; cursor:pointer;';
    const paintBack = () => {
      for (const b of backBox.querySelectorAll('button')) {
        b.classList.toggle('on', (b.dataset.c || null) === backdrop);
      }
      custom.style.outline = backdrop && !SWATCHES.some(([, c]) => c === backdrop) ? '2px solid var(--text-color)' : '';
    };
    const setBack = (c) => {
      const was = backdrop;
      backdrop = c;
      // Behind a picture with nothing round it, a colour reads as a tile --
      // and a tile with square corners is rarely what is wanted, so the
      // first colour brings a little rounding with it if there was none.
      if (c && !was && (Number(roundEl.value) || 0) === 0) roundEl.value = '11';
      // With something to show round it, the picture may be made smaller
      // than the square.
      minZoom = Math.min(fitZoom(), 0.3);
      zoomEl.min = String(Math.floor(minZoom * 100));
      zoom = Math.max(minZoom, zoom);
      zoomEl.value = String(Math.round(zoom * 100));
      paintBack();
      draw();
    };
    for (const [name, c] of SWATCHES) {
      const b = document.createElement('button');
      b.type = 'button';
      b.title = name;
      if (c) { b.dataset.c = c; b.style.background = c; } else b.className = 'none';
      b.onclick = () => setBack(c);
      backBox.appendChild(b);
    }
    custom.oninput = () => setBack(custom.value);
    backBox.appendChild(custom);
    paintBack();

    const draw = () => {
      cx.clearRect(0, 0, OUT, OUT);
      // Pixel art stays pixel art. The cropper's output is 256 across, so a
      // 32-pixel mod icon is being blown up eight times on the way through
      // -- with smoothing on, what came out the other side was a blurred
      // 256-pixel image, and nothing downstream could tell it had ever been
      // sharp. Only interpolate when shrinking, where it is right.
      const shrinking = (im.naturalWidth || 0) > OUT * 1.05;
      cx.imageSmoothingEnabled = shrinking;
      if (shrinking) cx.imageSmoothingQuality = 'high';
      cx.save();
      const roundPct = Number(roundEl.value) || 0;
      if (roundPct > 0) {
        const r = (OUT / 2) * (roundPct / 50);
        cx.beginPath();
        if (cx.roundRect) cx.roundRect(0, 0, OUT, OUT, r);
        else {
          // Older canvas: trace it by hand.
          cx.moveTo(r, 0);
          cx.arcTo(OUT, 0, OUT, OUT, r);
          cx.arcTo(OUT, OUT, 0, OUT, r);
          cx.arcTo(0, OUT, 0, 0, r);
          cx.arcTo(0, 0, OUT, 0, r);
          cx.closePath();
        }
        cx.clip();
      }
      if (backdrop) { cx.fillStyle = backdrop; cx.fillRect(0, 0, OUT, OUT); }
      // Cover the square, then apply zoom and the dragged offset.
      const base = Math.max(OUT / im.naturalWidth, OUT / im.naturalHeight);
      const s = base * zoom;
      const w = im.naturalWidth * s, h = im.naturalHeight * s;
      // How far it may be pushed.
      //
      // The limit used to be "however much of it is hanging over the edge",
      // which means a wide picture could be slid along but its ends could
      // never be brought inside the square, and a square one could not be
      // moved at all. Both are exactly when you want to move it: to put a
      // corner of the picture in the icon, or to sit a logo off to one side.
      //
      // So it may go right out past the edges, stopped only by having to leave
      // a tenth of the square still covered -- far enough to frame any part of
      // it, near enough that it cannot be lost off-screen with nothing to drag
      // back.
      const overX = (w - OUT) / 2, overY = (h - OUT) / 2;
      const KEEP = 0.1;
      const maxX = (w + OUT) / 2 - OUT * KEEP;
      const maxY = (h + OUT) / 2 - OUT * KEEP;
      ox = Math.max(-maxX, Math.min(maxX, ox));
      oy = Math.max(-maxY, Math.min(maxY, oy));
      // On whole pixels. A destination landing on a half pixel makes the
      // canvas blend the outermost row and column with what is behind them,
      // which is the faint fringe down the edges of an image that is otherwise
      // sharp -- and it moves as the image is dragged, so it reads as the
      // picture being slightly wrong rather than as an artefact.
      cx.drawImage(im,
        Math.round((OUT - w) / 2 + ox), Math.round((OUT - h) / 2 + oy),
        Math.round(w), Math.round(h));
      cx.restore();
      if (roundLabel) {
        roundLabel.textContent = roundPct === 0 ? 'Square'
          : roundPct === 50 ? 'Circle'
            : `${Math.round(roundPct * 2)}%`;
      }
      const hint = ov.querySelector('#ipCropHint');
      if (hint) {
        hint.textContent = (overX > 0.5 || overY > 0.5)
          ? "Drag to choose what's in frame · scroll to zoom"
          : 'Drag to place it in the square · scroll to zoom';
      }
    };

    im.onload = () => {
      // An image with no transparency of its own has nothing to lose from
      // rounding, and usually wants it; one that is already a cut-out shape
      // would just have its corners eaten.
      roundEl.value = isFullyOpaque(im) ? '50' : (backdrop ? '11' : '0');
      // Smaller than the square is allowed whatever is behind it: a render
      // moved off to one side needs room to come back into frame, and empty
      // space round an icon is a choice like any other.
      minZoom = Math.min(fitZoom(), 0.3);
      zoomEl.min = String(Math.floor(minZoom * 100));
      // Framed as it was last time.
      const was = opts && opts.initial;
      if (was) {
        if (typeof was.backdrop === 'string' || was.backdrop === null) { backdrop = was.backdrop; paintBack(); }
        if (Number.isFinite(was.round)) roundEl.value = String(was.round);
        if (Number.isFinite(was.zoom)) { zoom = Math.max(minZoom, Math.min(4, was.zoom)); zoomEl.value = String(Math.round(zoom * 100)); }
        if (Number.isFinite(was.ox)) ox = was.ox;
        if (Number.isFinite(was.oy)) oy = was.oy;
      }
      measureCentres();
      draw();
    };
    im.onerror = () => bye(ov, () => onDone(null));
    if (readable(src)) im.src = src;
    else urlToDataUrl(src).then(d => { im.src = d; }, () => { im.src = src; });

    // Where the middles worth snapping to are, read off the picture: the
    // middle of everything in it (a render with its shadow), and the middle
    // of what is solid (the render alone -- a shadow is never fully opaque).
    let centres = { whole: null, solid: null };
    function measureCentres() {
      centres = { whole: null, solid: null };
      const W = im.naturalWidth, H = im.naturalHeight;
      if (!W || !H || W * H > 4096 * 4096) return;
      let d;
      try {
        const c = document.createElement('canvas'); c.width = W; c.height = H;
        const x = c.getContext('2d', { willReadFrequently: true }); x.drawImage(im, 0, 0);
        d = x.getImageData(0, 0, W, H).data;
      } catch { return; }
      const box = (min) => {
        let x0 = W, y0 = H, x1 = -1, y1 = -1;
        for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) {
          if (d[(y * W + x) * 4 + 3] < min) continue;
          if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
        }
        return x1 < 0 ? null : { x: (x0 + x1 + 1) / 2, y: (y0 + y1 + 1) / 2, full: x0 === 0 && y0 === 0 && x1 === W - 1 && y1 === H - 1 };
      };
      const whole = box(8), solid = box(240);
      // A picture that fills itself has no middle but its own.
      if (whole && !whole.full) centres.whole = whole;
      if (solid && !solid.full && (!whole || Math.hypot(solid.x - whole.x, solid.y - whole.y) > 0.5)) centres.solid = solid;
    }
    zoomEl.oninput = () => { zoom = Math.max(minZoom, zoomEl.value / 100); draw(); };
    roundEl.oninput = draw;

    // Zooming with the wheel, which is what anyone tries first on a crop box.
    // Keeps the slider in step so the two never disagree.
    stage.addEventListener('wheel', (e) => {
      e.preventDefault();
      const next = Math.max(minZoom, Math.min(4, zoom * (e.deltaY < 0 ? 1.12 : 1 / 1.12)));
      zoom = next;
      zoomEl.value = String(Math.round(zoom * 100));
      draw();
    }, { passive: false });

    stage.addEventListener('pointerdown', e => {
      // The canvas is pointer-events:none, so every press lands on the stage —
      // a press that started on the canvas used to depend on bubbling, and a
      // native image-drag could take it away first.
      e.preventDefault();
      drag = { x: e.clientX, y: e.clientY, ox, oy };
      try { stage.setPointerCapture(e.pointerId); } catch { /* not captured; move still works */ }
      stage.style.cursor = 'grabbing';
    });
    // ── snapping ──
    //
    // The places worth landing on are the middle of the square and each of
    // its edges: an offset of zero is centred, and an offset of exactly how
    // much is hanging over puts that side of the picture flush with that
    // side of the square. Everything else is wherever you put it.
    const snapBox = ov.querySelector('#ipCropSnap');
    let cropSnap = true;
    try { cropSnap = localStorage.getItem('iconCropSnap') !== 'off'; } catch { /* no storage */ }
    if (snapBox) {
      snapBox.checked = cropSnap;
      snapBox.onchange = () => {
        cropSnap = !!snapBox.checked;
        try { localStorage.setItem('iconCropSnap', cropSnap ? 'on' : 'off'); } catch { /* no storage */ }
        draw();
      };
    }
    const SNAP_PX = 10;              // of the 256 the square is across
    const pull = (v, lines) => {
      let best = v, near = SNAP_PX + 1;
      for (const line of lines) {
        const d = Math.abs(line - v);
        if (d < near) { near = d; best = line; }
      }
      return near <= SNAP_PX ? best : v;
    };
    const snapOffsets = () => {
      if (!cropSnap || !im.naturalWidth) return;
      const s = Math.max(OUT / im.naturalWidth, OUT / im.naturalHeight) * zoom;
      const overX = (im.naturalWidth * s - OUT) / 2, overY = (im.naturalHeight * s - OUT) / 2;
      // A point of the picture is in the middle of the square when the
      // offset is how far it is from the picture's own middle, scaled.
      const mid = (c) => c ? [(im.naturalWidth / 2 - c.x) * s, (im.naturalHeight / 2 - c.y) * s] : null;
      const extra = [mid(centres.whole), mid(centres.solid)].filter(Boolean);
      ox = pull(ox, [0, overX, -overX, ...extra.map(e => e[0])]);
      oy = pull(oy, [0, overY, -overY, ...extra.map(e => e[1])]);
    };

    stage.addEventListener('pointermove', e => {
      if (!drag) return;
      // Stage pixels -> canvas pixels.
      const k = OUT / stage.getBoundingClientRect().width;
      ox = drag.ox + (e.clientX - drag.x) * k;
      oy = drag.oy + (e.clientY - drag.y) * k;
      snapOffsets();
      draw();
    });
    const endDrag = () => { drag = null; stage.style.cursor = 'grab'; };
    stage.addEventListener('pointerup', endDrag);
    stage.addEventListener('pointercancel', endDrag);

    // Where it is framed, to hand back with the picture -- and to start from
    // when the same icon is framed again (opts.initial).
    const framing = () => ({ zoom, ox, oy, round: Number(roundEl.value) || 0, backdrop });
    const close = (v) => bye(ov, () => onDone(v, v ? framing() : null));
    // Back to an earlier step. The window for it is the caller's to show.
    wireSteps(ov, (i) => bye(ov, () => { if (opts && opts.onStep) opts.onStep(i, framing()); }));
    ov.querySelector('#ipCropX').onclick = () => close(null);
    ov.querySelector('#ipCropCancel').onclick = () => close(null);
    ov.addEventListener('mousedown', e => { if (e.target === ov) close(null); });
    // Said out loud when the framed picture cannot be read back, rather
    // than the button quietly doing nothing.
    const cantRead = (e) => {
      const h = ov.querySelector('.ipx-hint');
      if (h) { h.textContent = `This picture can't be read back (${(e && e.message) || e}). Pick it again from the list.`; h.style.color = '#ff8a80'; }
    };
    ov.querySelector('#ipCropOk').onclick = () => {
      let url;
      try { url = cv.toDataURL('image/png'); } catch (e) { cantRead(e); return; }
      close(url);
    };
    // The last step: the framed icon opened in a paint editor (paint-editor.js)
    // to draw on by hand; what it gives back is the icon.
    ov.querySelector('#ipCropEdit').onclick = async () => {
      const btn = ov.querySelector('#ipCropEdit');
      if (btn.disabled) return;
      let url;
      try { url = cv.toDataURL('image/png'); } catch (e) { cantRead(e); return; }
      btn.disabled = true;
      try {
        if (!window.PaintEditor) {
          await new Promise((res) => { const s = document.createElement('script'); s.src = 'paint-editor.js'; s.onload = res; s.onerror = res; document.head.appendChild(s); });
        }
        if (!window.PaintEditor) throw new Error('the editor did not load');
        const edited = await window.PaintEditor.open(url, { title: 'Edit the icon' });
        if (edited) close(edited);
      } catch (e) {
        const h = ov.querySelector('.ipx-hint');
        if (h) { h.textContent = `The editor could not open: ${(e && e.message) || e}`; h.style.color = '#ff8a80'; }
        console.error('[paint editor]', e);
      } finally { btn.disabled = false; }
    };
  }
  function ensureStyle() {
    if (document.getElementById('iconpicker-style')) return;
    const s = document.createElement('style'); s.id = 'iconpicker-style';
    s.textContent = `
      .ip-grid { display:grid; grid-template-columns:repeat(auto-fill,minmax(56px,1fr)); gap:8px; max-height:280px; overflow-y:auto; padding:4px; }
      /* Screenshots get cropped square on pick, so preview them cropped too. */
      .ip-cell.ip-shot img { padding:0; object-fit:cover; }
      /* A banner or panorama is wide; give it two columns so it reads as one. */
      .ip-cell.ip-wide { width:auto; grid-column:span 2; }
      .ip-circle-row { display:flex; align-items:center; gap:10px; margin:4px 0 0; font-size:12px; }
      .ip-seg { display:flex; gap:4px; padding:3px; border-radius:var(--border-radius); background:var(--menu-bg); border:1px solid var(--border-dark); }
      .ip-seg button { flex:1; margin:0; padding:6px 4px; font-size:12px; border:none; border-radius:calc(var(--border-radius) - 2px);
        background:transparent; color:var(--text-color); cursor:pointer; box-shadow:none; text-transform:none; }
      .ip-seg button:hover { background:rgba(255,255,255,0.07); }
      .ip-seg button.on { background:var(--base-color); }
      .ip-swatches { display:flex; flex-wrap:wrap; gap:5px; align-items:center; }
      .ip-swatches button { width:22px; height:22px; margin:0; padding:0; border-radius:5px; border:1px solid var(--border-dark); cursor:pointer; box-shadow:none; }
      .ip-swatches button.on { outline:2px solid var(--text-color); outline-offset:1px; }
      .ip-swatches button.none { background:repeating-conic-gradient(#888 0 25%, #ccc 0 50%) 50% / 10px 10px; }
      .ip-circle-row input[type=range] { margin:0; }
      /* One dropdown per block-state property, side by side while there is room. */
      .ip-states { display:grid; grid-template-columns:repeat(auto-fit, minmax(130px, 1fr)); gap:6px 10px; }
      .ip-state-row { display:flex; flex-direction:column; gap:2px; font-size:11px; min-width:0; }
      .ip-state-row span { opacity:0.7; }
      .ip-state-row select { width:100%; min-width:0; }
      .ip-cell { width:56px; height:56px; border:2px solid var(--border-dark); border-radius:var(--border-radius); cursor:pointer; display:flex; align-items:center; justify-content:center; background:var(--menu-bg); overflow:hidden; }
      .ip-cell:hover { border-color:var(--accent); }
      .ip-cell img { width:100%; height:100%; object-fit:contain; padding:4px; image-rendering:auto; }
      .ip-section-title { font-size:12px; text-transform:uppercase; opacity:0.7; margin:12px 0 4px; }
      /* ── One layout for the three windows of making an icon ──────────────
         Choose, Adjust and Frame are one tool: the same frame, the picture on
         the left as big as the room allows, what can be changed on the right
         in cards that scroll on their own, and the buttons in a footer that
         never scrolls away -- they used to sit below a square that answers
         the wheel by zooming, out of reach. Each window has a set size, so
         it does not grow and shrink as sections come and go. */
      .modal-content.ipx { width:min(980px, 100%); max-width:none; height:min(720px, 100%); max-height:100%;
        display:flex; flex-direction:column; overflow:hidden; padding:0; box-sizing:border-box; }
      .ipx-head { flex:0 0 auto; display:flex; align-items:center; gap:14px; padding:14px 18px 12px; border-bottom:1px solid var(--border-dark); }
      .ipx-head h2 { margin:0; font-size:18px; white-space:nowrap; }
      .ipx-head .modal-close { margin-left:auto; position:static; }
      .ipx-steps { display:flex; gap:6px; list-style:none; margin:0 0 0 auto; padding:0; font-size:11px; }
      .ipx-steps + .modal-close { margin-left:6px; }
      .ipx-steps li { display:flex; align-items:center; gap:6px; padding:4px 10px 4px 5px; border-radius:999px; background:rgba(255,255,255,0.06); opacity:0.55; white-space:nowrap; }
      .ipx-steps li b, .ipx-steps li .material-icons { display:inline-flex; align-items:center; justify-content:center; width:16px; height:16px;
        border-radius:50%; background:rgba(255,255,255,0.12); font-size:10px; }
      .ipx-steps li .material-icons { font-size:12px; }
      .ipx-steps li.done { opacity:0.85; }
      .ipx-steps li.on { opacity:1; background:var(--base-color); }
      .ipx-steps li.go { cursor:pointer; }
      /* The current icon: a pencil on its corner, since it opens on how it
         was made. The cell clips to its rounding, which cut a corner badge
         off -- so this cell does not clip; its picture is rounded instead,
         and the badge sits on the corner over the border. */
      .ip-cell.ip-current { position:relative; overflow:visible; }
      .ip-cell.ip-current img { border-radius:inherit; }
      .ip-cell.ip-current::after { content:'edit'; font-family:'Material Icons'; font-size:12px; line-height:18px; text-align:center;
        position:absolute; right:-6px; bottom:-6px; width:18px; height:18px; border-radius:50%;
        background:var(--base-color); color:var(--text-color); box-shadow:0 1px 3px rgba(0,0,0,0.4); pointer-events:none; z-index:1; }
      .ipx-steps li.go:hover, .ipx-steps li.go:focus-visible { opacity:1; background:rgba(255,255,255,0.14); outline:none; }
      .ipx-body { flex:1 1 auto; min-height:0; display:grid; grid-template-columns:minmax(0, 1fr) 340px; }
      .ipx-stage { position:relative; margin:16px; border-radius:calc(var(--border-radius) + 4px); min-height:0; overflow:hidden;
        display:flex; flex-direction:column; align-items:center; justify-content:center; gap:8px;
        background-color:var(--very-dark, #111);
        background-image:conic-gradient(rgba(255,255,255,0.045) 25%, transparent 0 50%, rgba(255,255,255,0.045) 0 75%, transparent 0);
        background-size:22px 22px; border:1px solid var(--border-dark); container-type:size; }
      .ipx-preview { width:min(86cqw, 86cqh, 420px); height:min(86cqw, 86cqh, 420px); object-fit:contain; image-rendering:pixelated; }
      .ipx-busy { position:absolute; top:12px; right:12px; width:18px; height:18px; border-radius:50%;
        border:2px solid rgba(255,255,255,0.2); border-top-color:var(--text-color); opacity:0; transition:opacity 0.15s; animation:ipx-spin 0.8s linear infinite; }
      .ipx-busy.on { opacity:1; }
      @keyframes ipx-spin { to { transform:rotate(360deg); } }
      /* The square for framing: as big as the stage allows either way, and
         shrinking with the window rather than pushing anything off it. */
      .ipx-square { width:min(calc(100cqw - 32px), calc(100cqh - 56px)); aspect-ratio:1/1; border-radius:var(--border-radius);
        overflow:hidden; box-shadow:0 0 0 1px rgba(255,255,255,0.18), 0 10px 40px rgba(0,0,0,0.45); }
      .ipx-stagehint { margin:0; font-size:11px; opacity:0.7; text-align:center; }
      .ipx-panel { min-height:0; overflow-y:auto; padding:16px 18px 16px 2px; display:flex; flex-direction:column; gap:12px; }
      .ipx-card { flex:0 0 auto; background:rgba(0,0,0,0.16); border:1px solid var(--border-dark); border-radius:calc(var(--border-radius) + 2px); padding:12px 14px; }
      .ipx-card > h3 { display:flex; align-items:center; gap:7px; margin:0 0 10px; font-size:11px; font-weight:600; text-transform:uppercase;
        letter-spacing:0.06em; opacity:0.75; }
      .ipx-card > h3 .material-icons { font-size:16px; opacity:0.85; }
      .ipx-num { width:58px; flex:0 0 auto; padding:3px 6px; text-align:right; }
      .ipx-row { display:flex; align-items:center; gap:10px; font-size:12px; margin:0; }
      .ipx-row + .ipx-row, #ipAdjTurnWrap + .ipx-row { margin-top:8px; }
      .ipx-row .lbl { flex:0 0 64px; opacity:0.85; }
      .ipx-row input[type=range] { flex:1; min-width:0; margin:0; }
      .ipx-row .val { flex:0 0 44px; text-align:right; font-size:11px; opacity:0.75; font-variant-numeric:tabular-nums; }
      .ipx-checks { display:flex; flex-wrap:wrap; gap:6px 14px; font-size:12px; }
      .ipx-color { width:40px; height:26px; padding:0; margin:0; border:1px solid var(--border-dark); background:none; cursor:pointer; }
      .ipx-lightrow { display:flex; gap:14px; align-items:center; margin-top:12px; transition:opacity 0.15s; }
      .ipx-lightrow.off { opacity:0.35; pointer-events:none; }
      .ipx-pad { position:relative; flex:0 0 112px; width:112px; height:112px; border-radius:50%; cursor:grab; touch-action:none;
        background:radial-gradient(circle at 50% 50%, rgba(255,255,255,0.14), rgba(0,0,0,0.28) 70%), var(--very-dark, #111);
        border:1px solid var(--border-dark); box-shadow:inset 0 0 0 28px rgba(255,255,255,0.02), inset 0 0 0 29px rgba(255,255,255,0.06); }
      .ipx-pad.dragging { cursor:grabbing; }
      .ipx-pad::before, .ipx-pad::after { content:""; position:absolute; background:rgba(255,255,255,0.08); }
      .ipx-pad::before { left:50%; top:8px; bottom:8px; width:1px; }
      .ipx-pad::after { top:50%; left:8px; right:8px; height:1px; }
      .ipx-pad .dot { position:absolute; z-index:1; width:16px; height:16px; border-radius:50%; transform:translate(-50%, -50%);
        background:#ffd65a; box-shadow:0 0 0 3px rgba(255,214,90,0.25), 0 0 14px #ffd65a; pointer-events:none; }
      .ipx-padnote { display:flex; flex-direction:column; gap:3px; font-size:12px; min-width:0; }
      .ipx-padnote small { font-size:10.5px; opacity:0.6; line-height:1.35; }
      .ipx-foot { flex:0 0 auto; display:flex; align-items:center; gap:8px; padding:12px 18px; margin:0 !important; border-top:1px solid var(--border-dark); }
      .ipx-foot .ipx-hint { flex:1 1 auto; font-size:11px; opacity:0.65; min-width:0; }
      .ipx-foot button { flex:0 0 auto !important; min-width:104px; margin:0; }
      .ipx-primary { background:var(--base-color) !important; }
      .ipx-ghost { background:rgba(255,255,255,0.07) !important; }
      /* Choosing: the icons on the left, blocks, items and mobs (a part of
         their own with their own scroll and search) on the right. */
      .ipx-pickbody { grid-template-columns:minmax(0, 1fr) minmax(0, 1fr); }
      .ip-pick .ip-scroll { padding:0 16px 16px; display:block; }
      .ipx-jump { position:sticky; top:0; z-index:2; display:flex; flex-wrap:wrap; gap:5px; padding:12px 0 10px; margin-bottom:2px;
        background:color-mix(in srgb, var(--third-color, #333) 55%, transparent); backdrop-filter:blur(8px); }
      .ipx-jump button { margin:0; padding:4px 10px; font-size:11px; border-radius:999px; border:1px solid var(--border-dark);
        background:rgba(255,255,255,0.05); color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .ipx-jump button:hover { background:rgba(255,255,255,0.12); }
      .ipx-sec .ip-section-title { margin-top:10px; }
      .ip-section-title .material-icons { font-size:15px; vertical-align:-3px; margin-right:4px; }
      .ip-modal .ip-grid { max-height:none; overflow:visible; }
      .ip-modal .ip-models-box { min-height:0; display:flex; flex-direction:column; padding:4px 16px 16px; border-left:1px solid var(--border-dark); }
      .ip-modal .ip-models-box #ipModels { flex:1; min-height:0; display:flex; flex-direction:column; }
      .ip-modal .ip-models-box .mp-grid { flex:1 1 auto; min-height:0; overflow-y:auto; max-height:none; align-content:flex-start; }
      @media (max-width: 820px) {
        .ipx-body { grid-template-columns:1fr; grid-template-rows:minmax(200px, 42%) minmax(0, 1fr); }
        .ipx-pickbody { grid-template-rows:minmax(0, 1fr) minmax(0, 1fr); }
        .ipx-panel { padding:0 16px 16px; }
        .ip-modal .ip-models-box { border-left:none; border-top:1px solid var(--border-dark); }
        .ipx-steps li:not(.on) { display:none; }
      }`;
    document.head.appendChild(s);
  }

  window.IconPicker = {
    // Exposed for the tests: the adjust dialog and the cropper on their
    // own, without the picker around them.
    __adjust: (info, done) => openModelAdjust(info, done),
    __crop: (src, done) => openCropper(src, done),
    // opts: { instanceId?, serverName?, version?, onPick }
    open(opts) {
      ensureStyle();
      opts0 = opts || {};
      const ov = document.createElement('div');
      ov.className = 'modal-overlay active';
      ov.style.zIndex = 6000;
      // The heading and the buttons stay put; only the icons scroll. With
      // everything in one scrolling box, "Choose an icon" and the Custom
      // image button were both somewhere up or down the page.
      ov.innerHTML = `<div class="modal-content ipx ip-modal ip-pick">
        <div class="ipx-head"><h2>Choose an icon</h2>${stepsHtml(['Choose', 'Adjust', 'Frame'], 0)}<button class="modal-close" id="ipClose">✕</button></div>
        <div class="ipx-body ipx-pickbody">
          <div class="ipx-panel ip-scroll">
            <nav class="ipx-jump" id="ipJump"></nav>
            <section class="ipx-sec" data-name="Presets"><div class="ip-section-title">Presets</div><div class="ip-grid" id="ipPresets"></div></section>
            <section class="ipx-sec" data-name="This version" id="ipVersionWrap" style="display:none;"><div class="ip-section-title">This version</div><div class="ip-grid" id="ipVersion"></div></section>
            <section class="ipx-sec" data-name="Editions"><div class="ip-section-title">Editions</div><div class="ip-grid" id="ipEditions"></div></section>
            <section class="ipx-sec" data-name="Screenshots" id="ipShotsWrap" style="display:none;"><div class="ip-section-title">Screenshots</div><div class="ip-grid" id="ipShots"></div></section>
            <section class="ipx-sec" data-name="Worlds" id="ipWorldsWrap" style="display:none;"><div class="ip-section-title">Worlds</div><div class="ip-grid" id="ipWorlds"></div></section>
            <section class="ipx-sec" data-name="Servers" id="ipServersWrap" style="display:none;"><div class="ip-section-title">Servers</div><div class="ip-grid" id="ipServers"></div></section>
            <section class="ipx-sec" data-name="Mods" id="ipModsWrap" style="display:none;"><div class="ip-section-title">Mods</div><div class="ip-grid" id="ipMods"></div></section>
            <section class="ipx-sec" data-name="Resource packs" id="ipPacksWrap" style="display:none;"><div class="ip-section-title">Resource packs</div><div class="ip-grid" id="ipPacks"></div></section>
          </div>
          <div class="ip-models-box">
            <div class="ip-section-title"><i class="material-icons">view_in_ar</i>Blocks, items &amp; mobs</div>
            <div id="ipModels"></div>
          </div>
        </div>
        <div class="ipx-foot modal-actions"><span class="ipx-hint">Pick one, then adjust and frame it.</span><button id="ipCustom" class="ipx-ghost"><i class="material-icons" style="font-size:16px;vertical-align:-3px;">upload_file</i> Your own image…</button><button id="ipCancel" class="ipx-ghost">Cancel</button></div>
        <input type="file" id="ipFile" accept="image/*" style="display:none;" />
      </div>`;
      document.body.appendChild(ov);
      const close = () => { hidePeek(); bye(ov); };
      wirePeek(ov);
      // A bar of the sections that have something in them, to jump to.
      // Sections appear as what they show is found, so it follows them.
      const jump = ov.querySelector('#ipJump');
      const scroller = ov.querySelector('.ip-scroll');
      const paintJump = () => {
        const secs = [...ov.querySelectorAll('.ipx-sec')].filter(x => x.style.display !== 'none');
        const want = secs.map(x => x.dataset.name).join('|');
        if (jump.dataset.was === want) return;
        jump.dataset.was = want;
        jump.innerHTML = '';
        for (const sec of secs) {
          const b = document.createElement('button');
          b.type = 'button';
          b.textContent = sec.dataset.name;
          // Measured against the scrolling box itself: offsetTop counts from
          // whatever the nearest positioned ancestor is, which is not the box,
          // so a section landed under the bar of buttons rather than below it.
          b.onclick = () => {
            const at = scroller.scrollTop + (sec.getBoundingClientRect().top - scroller.getBoundingClientRect().top);
            scroller.scrollTo({ top: Math.max(0, at - jump.offsetHeight - 6), behavior: 'smooth' });
          };
          jump.appendChild(b);
        }
      };
      paintJump();
      new MutationObserver(paintJump).observe(scroller, { subtree: true, attributes: true, attributeFilter: ['style'] });
      const pick = (dataUrl) => { close(); opts.onPick && opts.onPick(dataUrl); };
      // EVERYTHING goes through the cropper. It used to be only the wide
      // sources (banner, panorama, screenshots) — so a mod icon, a world icon
      // or a custom image was taken exactly as it came, which for anything that
      // wasn't already square meant it got stretched into the icon slot, with
      // no way to zoom or choose the framing. The cropper opens on the whole
      // image fitted, so "Use this" is one click and gives a proper square.
      const finish = (out, recipe) => { saveRecipe(out, recipe); pick(out); };
      const editThenPick = (src, rendered, startCrop) => openCropper(src, (out, crop) => {
        if (out) finish(out, rendered ? null : { v: 1, kind: 'image', src: /^data:/.test(String(src)) ? src : null, crop });
      }, { steps: rendered ? ['Choose', 'Adjust', 'Frame'] : ['Choose', 'Frame'], initial: startCrop || null });
      // A render: adjusted, then framed. Going back from the frame to Adjust
      // finds it as it was left; going back further leaves both.
      const adjustThenPick = (info, startCrop) => {
        let lastCrop = startCrop || null;
        openModelAdjust(info, (out, ctl) => {
          if (!out || !ctl) return;
          openCropper(out, (res, crop) => {
            ctl.done();
            if (res) finish(res, { ...ctl.recipe(), crop });
          }, {
            steps: ['Choose', 'Adjust', 'Frame'], initial: lastCrop,
            onStep: (i, crop) => { lastCrop = crop; if (i === 1) ctl.back(); else ctl.done(); },
          });
        }, { keep: true });
      };
      // Read a remote/preset URL as data first: the cropper draws onto a canvas
      // and reads it back, which a cross-origin or file:// image would taint.
      const editUrlThenPick = async (url) => {
        try { editThenPick(await urlToDataUrl(url)); }
        catch { editThenPick(url); }
      };
      ov.querySelector('#ipClose').onclick = close;
      ov.querySelector('#ipCancel').onclick = close;
      ov.addEventListener('mousedown', (e) => { if (e.target === ov) close(); });

      // ── Editions: fixed, always available. ───────────────────────────────
      const editions = ov.querySelector('#ipEditions');
      EDITION_ICONS.forEach(({ label, url }) => {
        const cell = document.createElement('div');
        cell.className = 'ip-cell';
        cell.title = label;
        const img = document.createElement('img');
        img.src = url; img.loading = 'lazy';
        img.onerror = () => cell.remove();
        cell.appendChild(img);
        cell.onclick = () => editUrlThenPick(url);
        editions.appendChild(cell);
      });

      // ── Every block, item and mob the instance has ───────────────────────
      // Its own section with a search box, because there are thousands of them
      // and a flat grid of thousands is not a thing anyone can use.
      try {
        if (window.ModelPicker) {
          window.ModelPicker.ensureStyle();
          window.ModelPicker.mount(ov.querySelector('#ipModels'), {
            instanceId: opts.instanceId ?? null,
            version: opts.version || null,
            // A model goes through the adjust dialog first -- turn it, size
            // it, switch a part off -- and then the cropper, like everything
            // else.
            onPick: (url, info) => {
              if (info && info.desc) adjustThenPick(info);
              else editThenPick(url);
            },
          });
        }
      } catch (e) { console.info('[icon picker] models unavailable:', e && e.message); }

      // ── This version: the wiki's banner, and the in-game panorama. ────────
      const versionWrap = ov.querySelector('#ipVersionWrap');
      const versionGrid = ov.querySelector('#ipVersion');
      const addVersionCell = (title, src, onClick, wide) => {
        // One picture once: the instance's current icon is usually also its
        // version's, or its project's.
        if ([...versionGrid.querySelectorAll('img')].some(i => i.dataset.src === String(src))) return null;
        versionWrap.style.display = '';
        const cell = document.createElement('div');
        cell.className = 'ip-cell' + (wide ? ' ip-wide' : '');
        cell.title = title;
        const img = document.createElement('img');
        img.src = src;
        img.dataset.src = String(src);
        img.style.cssText = 'padding:0;object-fit:cover;';
        cell.appendChild(img);
        cell.onclick = onClick;
        versionGrid.appendChild(cell);
        return cell;
      };

      // A resource pack or a mod in this instance may replace the title
      // screen's panorama, and that is one of the first things anyone would
      // want their instance's icon taken from. Offered alongside the vanilla
      // one, labelled with the pack it came from, enabled packs first.
      if (opts.instanceId) {
        ipcRenderer.invoke('icon:packPanoramas', { profileId: opts.instanceId }).then(r => {
          for (const p of (r && r.panoramas) || []) {
            if (!p || !p.forward) continue;
            // A pack that replaces only the title screen's overlay has a
            // picture but no cube to look around, so that picture goes
            // straight to the cropper.
            const flat = !!p.overlayOnly || !(p.faces && p.faces.length === 6);
            const label = `${p.name} ${flat ? 'title screen' : 'panorama'}`
              + (p.enabled ? ' (on)' : p.kind === 'mod' ? ' (mod)' : '');
            const cell = addVersionCell(label, p.forward,
              () => (flat ? editThenPick(p.forward) : openPanorama(p, editThenPick)), true);
            const img = cell && cell.querySelector('img');
            if (img) img.onerror = () => cell.remove();
            // The heading says "This version", which stops being the whole
            // truth as soon as a pack's own panorama is in there.
            const title = versionWrap.querySelector('.ip-section-title');
            if (title) title.textContent = 'This version & its packs';
          }
        }).catch((e) => console.info('[icon picker] pack panorama lookup failed:', e && e.message));
      }

      // Which version this is about. The caller usually says, but an instance
      // started from a mod or a modpack is opened from places that do not --
      // and that is exactly the instance whose icon came from the pack and
      // wants a way back to its version's own. So where the caller is silent
      // and there is an instance, the instance is asked.
      const profileAsked = (async () => {
        if (opts.instanceId == null || !ipcRenderer) return null;
        try { return await ipcRenderer.invoke('get-profile-by-id', opts.instanceId); }
        catch { return null; }
      })();
      // ── The icon it has now ──
      // First, and editable from where it was left: a render opens on its
      // model with the settings it was made with, a picture on its framing.
      // An icon with no record of how it was made (picked before this, or
      // from elsewhere) is framed again as it is.
      const editCurrent = async (src) => {
        let data = /^data:/.test(String(src)) ? String(src) : null;
        if (!data) { try { data = await urlToDataUrl(src); } catch { } }
        const r = data ? loadRecipe(data) : null;
        if (r && r.kind === 'model' && r.item && ipcRenderer) {
          let desc = null;
          try {
            desc = r.item.kind === 'entity'
              ? await ipcRenderer.invoke('model:entity', {
                profileId: opts.instanceId ?? null, version: opts0.version || opts.version || null, overrides: !!r.overrides,
                name: (r.variant && r.variant.layer) || String(r.item.id).replace(/^entity:/, ''),
                texture: (r.variant && r.variant.path) || null,
              })
              : await ipcRenderer.invoke('model:describe', {
                profileId: opts.instanceId ?? null, version: opts0.version || opts.version || null, overrides: !!r.overrides,
                id: r.item.id, state: r.state || undefined, variant: (r.variant && r.variant.path) || undefined,
              });
          } catch { }
          if (desc && !desc.error) {
            return adjustThenPick({ desc, item: r.item, state: r.state, overrides: r.overrides, variant: r.variant, adjust: r.adjust }, r.crop);
          }
        }
        if (r && r.kind === 'image' && r.src) return editThenPick(r.src, false, r.crop);
        editThenPick(data || src, false, r && r.crop);
      };
      const addCurrent = (src) => {
        if (!src || !ov.isConnected) return;
        const cell = addVersionCell('Current icon (edit it)', src, () => editCurrent(src));
        if (!cell) return;
        versionGrid.prepend(cell);
        cell.classList.add('ip-current');
        const img = cell.querySelector('img');
        if (img) { img.style.cssText = 'padding:4px;object-fit:contain;'; img.onerror = () => cell.remove(); }
      };
      if (opts.currentIcon) addCurrent(opts.currentIcon);

      const versionAsked = (async () =>
        opts.version || ((await profileAsked) || {}).version
        || ((await profileAsked) || {}).gameVersion || null)();

      // The pack an instance was made from has an icon of its own, and an
      // instance made from one had no way back to it once its icon had been
      // changed -- a mod's and a resource pack's are both offered, and the
      // pack the whole instance came from was the one thing that was not.
      // Installing records it apart from the instance's own icon; an instance
      // installed before that falls back to the icon it was given, which for a
      // pack IS the pack's.
      // And an existing one's: the mod project a dev instance is, the dev
      // mods in it, the mod it was started from.
      if (opts.instanceId != null) {
        ipcRenderer.invoke('icon:projectIcons', { profileId: opts.instanceId }).then(r => {
          for (const f of (r && r.icons) || []) {
            if (!ov.isConnected || !f || !f.icon) continue;
            const cell = addVersionCell(f.name, f.icon,
              () => (/^data:/.test(f.icon) ? editThenPick(f.icon) : editUrlThenPick(f.icon)));
            const img = cell && cell.querySelector('img');
            if (img) { img.style.cssText = 'padding:4px;object-fit:contain;'; img.onerror = () => cell.remove(); }
          }
        }).catch(() => { });
      }
      if (!opts.currentIcon) {
        profileAsked.then(p => { if (p && p.icon) addCurrent(window.instanceIcon ? window.instanceIcon(p.icon) : p.icon); }).catch(() => { });
      }
      profileAsked.then(p => {
        if (!p || !ov.isConnected) return;
        const url = p.modpackIcon || (p.modpack ? p.icon : null);
        if (!url) return;
        const label = `${p.modpackName || p.name || 'Modpack'} (modpack)`;
        const cell = addVersionCell(label, url, () => editThenPick(url));
        const img = cell && cell.querySelector('img');
        if (img) { img.style.cssText = 'padding:4px;object-fit:contain;'; img.onerror = () => cell.remove(); }
      }).catch(() => { });

      // The block this version is remembered for, drawn the way a new
      // instance's default icon is drawn — so what the picker offers and what
      // an instance starts with are the same picture.
      versionAsked.then(version => {
        if (!version || !ov.isConnected) return;
        // The adjust dialog asks for this version's models too.
        if (!opts0.version) opts0.version = version;
        if (window.VersionIcon) {
          window.VersionIcon.get(version, opts.instanceId ?? null).then(url => {
            if (!url || !ov.isConnected) return;
            // It is a render like any in the grid below, so it gets the same
            // Adjust step -- turn it, light it, a shadow -- before framing.
            // Where it is not a model (an old version's picture), straight on.
            const cell = addVersionCell(`${version} icon`, url, async () => {
              let r = null;
              try { r = await ipcRenderer.invoke('icon:versionIcon', { version, profileId: opts.instanceId ?? null }); } catch { }
              if (r && r.kind === 'model' && r.name) {
                const id = r.modelKind === 'item' ? `minecraft:item/${r.name}` : `minecraft:${r.name}`;
                let desc = r.draw || null;
                if (!desc) {
                  try { desc = await ipcRenderer.invoke('model:describe', { profileId: opts.instanceId ?? null, version: r.from || version, id }); } catch { }
                }
                if (desc && !desc.error) {
                  return adjustThenPick({ desc, item: { id, name: r.name, kind: r.modelKind === 'item' ? 'item' : 'block' }, state: '' });
                }
              }
              editThenPick(url);
            });
            const img = cell && cell.querySelector('img');
            if (img) { img.style.cssText = 'padding:4px;object-fit:contain;'; img.onerror = () => cell.remove(); }
          }).catch(() => { });
        }
        const addCell = addVersionCell;
        ipcRenderer.invoke('icon:versionBanner', { version }).then(b => {
          // Plenty of versions have no banner at all; that's simply nothing to show.
          if (b && b.dataUrl) {
            const cell = addCell(`${version} banner`, b.dataUrl, () => editThenPick(b.dataUrl), true);
            const img = cell && cell.querySelector('img');
            if (img) img.onerror = () => cell.remove();
          }
        }).catch(() => { });
        ipcRenderer.invoke('icon:versionPanorama', { version }).then(p => {
          // No cell at all unless there is an image to put in it. Adding one
          // regardless is what left a grey box with nothing in it, and the
          // reason was only ever in the main process log.
          if (!p || !p.forward) {
            if (p && p.error) console.info('[icon picker] no panorama:', p.error);
            return;
          }
          const flat = !(p.faces && p.faces.length === 6);
          const cell = addCell(`${version} ${flat ? 'title screen' : 'panorama'}`, p.forward,
            () => (flat ? editThenPick(p.forward) : openPanorama(p, editThenPick)), true);
          // Belt and braces: if the data URL somehow won't decode, drop the
          // cell rather than leaving it empty.
          const img = cell && cell.querySelector('img');
          if (img) img.onerror = () => cell.remove();
        }).catch((e) => console.info('[icon picker] panorama lookup failed:', e && e.message));
      });

      const presets = ov.querySelector('#ipPresets');
      PRESET_ICONS.forEach(file => {
        const src = presetSrc(file);
        const cell = document.createElement('div'); cell.className = 'ip-cell';
        cell.title = file.replace(/_JE.*$|_BE.*$|\.png$/g, '').replace(/_/g, ' ');
        cell.innerHTML = `<img src="${src}" />`;
        cell.onclick = () => editUrlThenPick(src);
        presets.appendChild(cell);
      });

      const fileInput = ov.querySelector('#ipFile');
      ov.querySelector('#ipCustom').onclick = () => fileInput.click();
      fileInput.onchange = async () => {
        if (!fileInput.files[0]) return;
        // Straight to the cropper: a photo or a screenshot is almost never
        // square, and picking one used to squash it into the icon slot.
        editThenPick(await fileToDataUrl(fileInput.files[0]));
      };

      // World + server icons from the instance (if any).
      if (opts.instanceId) {
        const toUrl = (icon) => icon.startsWith('data:') ? icon : ('data:image/png;base64,' + icon);
        // The instance's own screenshots, newest first — the handler already
        // sorts them that way.
        ipcRenderer.invoke('get-instance-screenshots', { profileId: opts.instanceId }).then(shots => {
          const list = (shots || []).slice(0, 60);
          if (!list.length) return;
          ov.querySelector('#ipShotsWrap').style.display = '';
          const sc = ov.querySelector('#ipShots');
          list.forEach(s => {
            const cell = document.createElement('div');
            cell.className = 'ip-cell ip-shot'; cell.title = s.name || '';
            const img = document.createElement('img'); img.loading = 'lazy';
            // A thumbnail, NOT the original: these are routinely 4K PNGs of
            // several megabytes each, and putting sixty of them into 56px cells
            // is what made opening this modal crawl.
            ipcRenderer.invoke('icon:thumb', { filePath: s.path, size: 96 })
              .then(d => { if (d) img.src = d; else cell.remove(); })
              .catch(() => cell.remove());
            img.onerror = () => cell.remove();
            cell.appendChild(img);
            cell.onclick = async () => {
              // Read the FULL image through the main process for the cropper: a
              // canvas that has drawn a file:// image is tainted and would throw
              // on toDataURL, but a data: URL doesn't taint anything.
              try {
                const d = await ipcRenderer.invoke('icon:dataUrl', { filePath: s.path });
                if (!d) return;
                editThenPick(d);
              } catch { /* unreadable or too large */ }
            };
            sc.appendChild(cell);
          });
        }).catch(() => {});
        ipcRenderer.invoke('get-instance-worlds', { profileId: opts.instanceId }).then(worlds => {
          const withIcons = (worlds || []).filter(w => w.icon);
          if (!withIcons.length) return;
          ov.querySelector('#ipWorldsWrap').style.display = '';
          const wc = ov.querySelector('#ipWorlds');
          withIcons.forEach(w => {
            const url = toUrl(w.icon);
            const cell = document.createElement('div'); cell.className = 'ip-cell'; cell.title = w.name || '';
            cell.innerHTML = `<img src="${url}" />`;
            cell.onclick = () => editThenPick(url);
            wc.appendChild(cell);
          });
        }).catch(() => {});
        ipcRenderer.invoke('get-instance-servers', { profileId: opts.instanceId }).then(servers => {
          const list = servers || [];
          const sc = ov.querySelector('#ipServers');
          const addServerCell = (s, url) => {
            ov.querySelector('#ipServersWrap').style.display = '';
            const cell = document.createElement('div'); cell.className = 'ip-cell';
            cell.title = (s.name || s.ip || '') + (s.ip ? ` (${s.ip})` : '');
            const img = document.createElement('img');
            img.src = url;
            img.onerror = () => cell.remove();
            cell.appendChild(img);
            cell.onclick = () => editThenPick(url);
            sc.appendChild(cell);
          };
          list.filter(s => s.icon).forEach(s => addServerCell(s, toUrl(s.icon)));
          // A server added and pinged in the launcher has its favicon stored
          // now, but one added before that change — or added and never looked
          // at — has nothing in servers.dat. Ask those servers directly, so the
          // picker is not quietly missing an icon the launcher could see.
          // Capped, because each one is a socket to somewhere on the internet.
          const PING_LIMIT = 12;
          list.filter(s => !s.icon && s.ip).slice(0, PING_LIMIT).forEach(s => {
            ipcRenderer.invoke('get-server-status', { ip: s.ip }).then(st => {
              if (!st || !st.online || !st.icon || !ov.isConnected) return;
              addServerCell(s, st.icon);
              // And remember it, so next time it comes straight out of
              // servers.dat and no ping is needed at all.
              ipcRenderer.invoke('remember-server-icon', {
                profileId: opts.instanceId, ip: s.ip, icon: st.icon,
              }).catch(() => { });
            }).catch(() => { });
          });
        }).catch(() => {});
        // A dev instance's project icon, and its dev mods' icons, are offered
        // under "This version" (icon:projectIcons). They had a "This project"
        // section of their own as well, which only ever showed the same icon
        // a second time.
        // Anything installed in the instance has an icon of its own — a mod's,
        // a resource pack's — so offer those too, not just worlds and servers.
        addContentSection('mods', '#ipModsWrap', '#ipMods');
        addContentSection('resourcepacks', '#ipPacksWrap', '#ipPacks');
      }

      // An instance that does not exist yet: what it is being made from and
      // what was added on the creator's last page, as an existing instance
      // shows what is in it. opts.projects: [{ name, icon, kind?, modrinthId?,
      // curseId? }], the thing it is made from first.
      if (Array.isArray(opts.projects) && opts.projects.length) {
        const withIcon = opts.projects.filter(x => x && x.icon);
        const from = withIcon.filter(x => x.from);
        const rest = withIcon.filter(x => !x.from);
        // What it is made from goes beside its version's own icon: the two
        // things an instance is most likely to want to look like.
        for (const f of from) {
          const cell = addVersionCell(`${f.name || 'The mod'} (made from)`, f.icon,
            () => (/^data:/.test(f.icon) ? editThenPick(f.icon) : editUrlThenPick(f.icon)));
          const img = cell && cell.querySelector('img');
          if (img) { img.style.cssText = 'padding:4px;object-fit:contain;'; img.onerror = () => cell.remove(); }
        }
        const packs = rest.filter(x => x.kind === 'resourcepack');
        renderContentCells(rest.filter(x => x.kind !== 'resourcepack'), '#ipModsWrap', '#ipMods');
        renderContentCells(packs, '#ipPacksWrap', '#ipPacks');
      }

      // Servers browse their own mods through a different handler (their content
      // isn't indexed against Modrinth), but the cells work the same way.
      if (opts.serverName) {
        ipcRenderer.invoke('server-mods:info', { name: opts.serverName, dir: 'mods' }).then(info => {
          const items = Object.entries(info || {})
            .filter(([, m]) => m && m.icon)
            .map(([file, m]) => ({ icon: m.icon, iconPath: m.iconPath, name: m.name || file }));
          renderContentCells(items, '#ipModsWrap', '#ipMods');
        }).catch(() => {});
      }

      function addContentSection(tab, wrapSel, gridSel) {
        const shape = (x) => ({
          icon: x.icon, iconPath: x.iconPath, name: x.name,
          modrinthId: x.projectId || null, curseId: x.curseId || null,
        });
        // A big modpack takes a while: the launcher reads every file off the
        // disk and then asks Modrinth and CurseForge about each one. The
        // first pass is sent as soon as the disk has been read, so the icons
        // appear then rather than after every lookup has finished, and the
        // full answer tops them up.
        const seen = new Set();
        const add = (list) => {
          const fresh = (list || []).filter(x => x.icon && !seen.has(x.filename || x.name));
          fresh.forEach(x => seen.add(x.filename || x.name));
          if (fresh.length) renderContentCells(fresh.map(shape), wrapSel, gridSel);
        };
        const onPartial = (_e, msg) => {
          if (!ov.isConnected || !msg || msg.tab !== tab) return;
          if (String(msg.profileId) !== String(opts.instanceId)) return;
          add(msg.results);
        };
        ipcRenderer.on('instance-content-partial', onPartial);
        ipcRenderer.invoke('get-instance-mods', { profileId: opts.instanceId, tab })
          .then(list => add(list))
          .catch(() => { })
          .finally(() => {
            // `removeListener` is Electron's; a page that stubs ipcRenderer
            // may not have it, and a missing tidy-up must not throw.
            try { ipcRenderer.removeListener('instance-content-partial', onPartial); } catch { /* nothing to remove */ }
          });
      }

      function renderContentCells(items, wrapSel, gridSel) {
        if (!items.length) return;
        ov.querySelector(wrapSel).style.display = '';
        const g = ov.querySelector(gridSel);
        items.forEach(it => {
          const cell = document.createElement('div'); cell.className = 'ip-cell'; cell.title = it.name || '';
          const img = document.createElement('img');
          // `icon` prefers the Modrinth/CurseForge artwork, which for
          // CurseForge is the project LOGO — frequently a wide banner rather
          // than a square. `iconPath` is the icon out of the jar itself. The
          // click used to take iconPath while the cell previewed icon, so the
          // picker showed one image and handed over another. Preview whichever
          // one is actually going to be used.
          img.src = it.iconPath ? toFileUrl(it.iconPath) : it.icon;
          // A cached icon that has since been cleaned up would leave a blank cell.
          img.onerror = () => { if (it.icon && img.src !== it.icon) img.src = it.icon; else cell.remove(); };
          cell.appendChild(img);
          cell.onclick = () => pickFromProject(it);
          g.appendChild(cell);
        });
      }

      // A mod has more than one picture: the icon inside the file, the one on
      // Modrinth or CurseForge, the banner across the top of its page and
      // every screenshot in its gallery. Clicking it offers all of them and
      // only then goes to the cropper — except when there is genuinely only
      // one, where a dialog to pick from one thing would be in the way.
      async function pickFromProject(it) {
        const local = [];
        if (it.iconPath) {
          // Read as data rather than previewed from file:// and read again on
          // the click: it is a local file either way, and the chosen icon has
          // to travel as data anyway (it gets embedded in serverinfo.json and
          // in desktop shortcuts, where a path would not survive).
          let d = null;
          try { d = await ipcRenderer.invoke('icon:dataUrl', { filePath: it.iconPath }); } catch { /* gone */ }
          if (d) local.push({ preview: d, kind: 'file', title: 'From the file', full: () => d });
        }
        if (it.icon && !/^file:/.test(it.icon)) {
          local.push({ preview: it.icon, kind: 'icon', title: 'Project icon', full: () => urlToDataUrl(it.icon) });
        }

        if (!it.modrinthId && !it.curseId) {
          const one = local[0];
          if (!one) return;
          try { const d = await one.full(); if (d) return editThenPick(d); } catch { /* below */ }
          return editThenPick(one.preview);
        }

        openImageChoice(it.name || 'This project', local, async () => {
          let r = null;
          try {
            r = await ipcRenderer.invoke('project:images',
              { modrinthId: it.modrinthId, curseId: it.curseId });
          } catch { /* offline, or the site is down */ }
          const seen = new Set(local.map(c => c.preview));
          return ((r && r.images) || [])
            .filter(i => !seen.has(i.url))
            .map(i => ({ preview: i.url, kind: i.kind, title: i.title, full: () => urlToDataUrl(i.url) }));
        });
      }

      // `known` is shown at once; `fetchMore` fills in what the sites have, so
      // the dialog opens on the click rather than after a round trip.
      function openImageChoice(name, known, fetchMore) {
        const sub = document.createElement('div');
        sub.className = 'modal-overlay active';
        sub.style.zIndex = 6100;
        sub.innerHTML = `<div class="modal-content" style="max-width:460px;">
          <div class="modal-header"><h2>Which picture?</h2><button class="modal-close" id="ipWhichX">✕</button></div>
          <p style="margin:0 0 4px; font-size:12px; opacity:0.75;"></p>
          <div id="ipWhichBody"></div>
          <div id="ipWhichNote" style="font-size:11px; opacity:0.7; padding:6px 2px;">Looking for more…</div>
          <div class="modal-actions"><button id="ipWhichCancel">Cancel</button></div>
        </div>`;
        sub.querySelector('p').textContent = name;
        document.body.appendChild(sub);
        const body = sub.querySelector('#ipWhichBody');
        const close = () => bye(sub);
        sub.querySelector('#ipWhichX').onclick = close;
        sub.querySelector('#ipWhichCancel').onclick = close;
        sub.addEventListener('mousedown', e => { if (e.target === sub) close(); });

        const GROUPS = [
          ['file', 'In the file'],
          ['icon', 'Icon'],
          ['banner', 'Banner'],
          ['gallery', 'Gallery'],
        ];
        const grids = {};
        for (const [kind, label] of GROUPS) {
          const wrap = document.createElement('div');
          wrap.style.display = 'none';
          const title = document.createElement('div');
          title.className = 'ip-section-title';
          title.textContent = label;
          const grid = document.createElement('div');
          grid.className = 'ip-grid';
          wrap.append(title, grid);
          body.appendChild(wrap);
          grids[kind] = { wrap, grid };
        }

        const add = (choice) => {
          const g = grids[choice.kind] || grids.gallery;
          g.wrap.style.display = '';
          const cell = document.createElement('div');
          // A banner or a screenshot is wide; a 56px square of it is unreadable.
          cell.className = 'ip-cell' + (choice.kind === 'banner' || choice.kind === 'gallery' ? ' ip-wide ip-shot' : '');
          cell.title = choice.title || '';
          const img = document.createElement('img');
          img.loading = 'lazy';
          img.src = choice.preview;
          img.onerror = () => cell.remove();
          cell.appendChild(img);
          cell.onclick = async () => {
            close();
            try {
              const d = await choice.full();
              if (d) return editThenPick(d);
            } catch { /* fall through to the preview, which may be remote */ }
            editThenPick(choice.preview);
          };
          g.grid.appendChild(cell);
        };
        known.forEach(add);

        fetchMore().then(more => {
          if (!sub.isConnected) return;
          more.forEach(add);
          const note = sub.querySelector('#ipWhichNote');
          note.textContent = more.length ? '' : 'Nothing else found for this one.';
          if (more.length) note.remove();
        }).catch(() => {
          if (sub.isConnected) sub.querySelector('#ipWhichNote').textContent = 'Could not reach Modrinth or CurseForge.';
        });
      }
    },
  };
})();
