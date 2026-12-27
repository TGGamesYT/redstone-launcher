// A paint editor for a picture (the launcher's icons): the last step of
// making an icon, after it has been framed, for drawing on it by hand the
// way a paint program does.
//
//   PaintEditor.open(dataUrl, { title }) -> Promise<dataUrl | null>
//
// Pencil (hard pixels, on a grid of "pixel size" cells for pixel art), brush,
// eraser, fill, colour picker, line, rectangle and ellipse; colour, opacity,
// a palette and the colours used last; undo and redo; flip and clear; zoom
// with the wheel and move the picture with the middle button or Space.
(() => {
  if (window.PaintEditor) return;

  const TOOLS = [
    { id: 'pencil', icon: 'edit', name: 'Pencil', key: 'p' },
    { id: 'brush', icon: 'brush', name: 'Brush', key: 'b' },
    { id: 'eraser', icon: 'auto_fix_normal', name: 'Eraser', key: 'e' },
    { id: 'fill', icon: 'format_color_fill', name: 'Fill', key: 'g' },
    { id: 'picker', icon: 'colorize', name: 'Pick a colour', key: 'i' },
    { id: 'line', icon: 'horizontal_rule', name: 'Line', key: 'l' },
    { id: 'rect', icon: 'crop_square', name: 'Rectangle', key: 'r' },
    { id: 'ellipse', icon: 'radio_button_unchecked', name: 'Ellipse', key: 'o' },
  ];
  // Minecraft's dye colours, black and white first.
  const PALETTE = ['#000000', '#ffffff', '#1d1d21', '#474f52', '#9d9d97', '#f9fffe', '#b02e26', '#f9801d', '#fed83d',
    '#80c71f', '#5e7c16', '#169c9c', '#3ab3da', '#3c44aa', '#8932b8', '#c74ebd', '#f38baa', '#835432'];

  const hex2rgb = (h) => { const s = h.replace('#', ''); return [0, 2, 4].map(i => parseInt(s.slice(i, i + 2), 16)); };
  const rgb2hex = (r, g, b) => '#' + [r, g, b].map(v => v.toString(16).padStart(2, '0')).join('');

  function ensureStyle() {
    if (document.getElementById('paint-editor-style')) return;
    const s = document.createElement('style');
    s.id = 'paint-editor-style';
    s.textContent = `
      .pe-ov { position: fixed; inset: 0; z-index: 2147482000; background: rgba(0,0,0,.55); display: flex; align-items: center; justify-content: center; padding: 16px; box-sizing: border-box; }
      .pe-card { width: min(1100px, 100%); height: min(760px, 100%); display: flex; flex-direction: column; background: var(--menu-bg); border: 1px solid var(--border-dark);
        border-radius: var(--border-radius, 14px); box-shadow: 0 16px 50px rgba(0,0,0,.55); overflow: hidden; color: var(--text-color); }
      .pe-head { display: flex; align-items: center; gap: 10px; padding: 12px 16px; }
      .pe-head h2 { margin: 0; font-size: 18px; flex: 1; }
      .pe-body { flex: 1; min-height: 0; display: flex; gap: 12px; padding: 0 16px; }
      .pe-tools { display: flex; flex-direction: column; gap: 6px; }
      .pe-tools button, .pe-small { width: 40px; height: 40px; padding: 0 !important; margin: 0; display: flex; align-items: center; justify-content: center; border-radius: 10px !important; }
      .pe-tools button.on { background: var(--base-color) !important; outline: 2px solid var(--text-color); outline-offset: -2px; }
      .pe-stage { flex: 1; min-width: 0; position: relative; border-radius: 12px; overflow: hidden; background: rgba(0,0,0,.25); cursor: crosshair; touch-action: none; }
      .pe-stage canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
      .pe-zoom { position: absolute; right: 8px; bottom: 8px; font-size: 11px; opacity: .8; background: rgba(0,0,0,.45); padding: 3px 8px; border-radius: 8px; pointer-events: none; }
      .pe-panel { width: 230px; display: flex; flex-direction: column; gap: 10px; overflow-y: auto; }
      .pe-sec { background: rgba(0,0,0,.15); border: 1px solid var(--border-dark); border-radius: 12px; padding: 10px; display: flex; flex-direction: column; gap: 8px; }
      .pe-sec h3 { margin: 0; font-size: 12px; opacity: .75; text-transform: uppercase; letter-spacing: .04em; }
      .pe-row { display: flex; align-items: center; gap: 8px; font-size: 12px; }
      .pe-row input[type=range] { flex: 1; margin: 0; }
      .pe-row .v { min-width: 34px; text-align: right; opacity: .8; }
      .pe-colour { display: flex; align-items: center; gap: 8px; }
      .pe-colour input[type=color] { width: 44px; height: 34px; padding: 0; border: 1px solid var(--border-dark); border-radius: 8px; background: none; cursor: pointer; }
      .pe-sw { display: grid; grid-template-columns: repeat(9, 1fr); gap: 4px; }
      .pe-sw button { width: 100%; aspect-ratio: 1; padding: 0 !important; margin: 0; border-radius: 5px !important; border: 1px solid rgba(0,0,0,.35) !important; box-shadow: none !important; cursor: pointer; }
      .pe-seg { display: flex; gap: 4px; flex: 1; }
      .pe-seg button { flex: 1; min-width: 26px; padding: 5px 0 !important; margin: 0; font-size: 11px !important; text-transform: none !important; border-radius: 8px !important; }
      .pe-seg button.on { outline: 2px solid var(--text-color); outline-offset: -2px; }
      .pe-acts { display: grid; grid-template-columns: repeat(4, 1fr); gap: 6px; }
      .pe-acts button { width: auto; }
      .pe-foot { display: flex; align-items: center; gap: 10px; padding: 12px 16px; }
      .pe-foot .hint { flex: 1; font-size: 11px; opacity: .65; }
      @media (max-width: 760px) {
        .pe-body { flex-direction: column; padding: 0 10px; }
        .pe-tools { flex-direction: row; flex-wrap: wrap; }
        .pe-stage { min-height: 300px; }
        .pe-panel { width: auto; max-height: 34vh; }
        .pe-foot .hint { display: none; }
      }
    `;
    document.head.appendChild(s);
  }

  function load(src) {
    return new Promise((res, rej) => { const im = new Image(); im.onload = () => res(im); im.onerror = rej; im.src = src; });
  }

  async function open(dataUrl, opts = {}) {
    ensureStyle();
    const im = await load(dataUrl);
    const W = Math.min(1024, im.naturalWidth || 256), H = Math.min(1024, im.naturalHeight || 256);
    const doc = document.createElement('canvas'); doc.width = W; doc.height = H;
    const dc = doc.getContext('2d', { willReadFrequently: true });
    dc.drawImage(im, 0, 0, W, H);

    return new Promise((done) => {
      const ov = document.createElement('div');
      ov.className = 'pe-ov';
      ov.innerHTML = `<div class="pe-card" role="dialog" aria-label="Edit the icon">
        <div class="pe-head"><h2></h2>
          <button class="pe-small" id="peUndo" title="Undo (Ctrl+Z)"><i class="material-icons">undo</i></button>
          <button class="pe-small" id="peRedo" title="Redo (Ctrl+Y)"><i class="material-icons">redo</i></button>
          <button class="pe-small modal-close" id="peX" title="Cancel">✕</button></div>
        <div class="pe-body">
          <div class="pe-tools"></div>
          <div class="pe-stage"><canvas id="peView"></canvas><span class="pe-zoom" id="peZoomLbl"></span></div>
          <div class="pe-panel">
            <section class="pe-sec"><h3>Colour</h3>
              <div class="pe-colour"><input type="color" id="peColour" value="#b02e26"><span id="peHex" style="font-size:12px;opacity:.8"></span></div>
              <div class="pe-row"><span>Opacity</span><input type="range" id="peAlpha" min="5" max="100" value="100"><span class="v" id="peAlphaV"></span></div>
              <div class="pe-sw" id="pePal"></div>
              <div class="pe-sw" id="peRecent"></div>
            </section>
            <section class="pe-sec"><h3>Size</h3>
              <div class="pe-row"><span>Size</span><input type="range" id="peSize" min="1" max="64" value="1"><span class="v" id="peSizeV"></span></div>
              <div class="pe-row" title="Pencil and eraser paint whole cells of this many pixels: blocky, pixel-art strokes"><span>Pixel</span>
                <div class="pe-seg" id="peCell"></div></div>
              <div class="pe-row" id="peFillRow" title="How different a colour may be and still be filled"><span>Fill match</span><input type="range" id="peTol" min="0" max="128" value="16"><span class="v" id="peTolV"></span></div>
              <label class="pe-row" id="peShapeRow"><input type="checkbox" id="peFilled"> Filled shapes</label>
              <label class="pe-row"><input type="checkbox" id="peGrid" checked> Pixel grid when zoomed in</label>
            </section>
            <section class="pe-sec"><h3>Picture</h3>
              <div class="pe-acts">
                <button class="pe-small" id="peFlipH" title="Flip left to right"><i class="material-icons">flip</i></button>
                <button class="pe-small" id="peFlipV" title="Flip upside down"><i class="material-icons" style="transform:rotate(90deg)">flip</i></button>
                <button class="pe-small" id="peFit" title="Fit to the window"><i class="material-icons">fit_screen</i></button>
                <button class="pe-small" id="peClear" title="Clear everything"><i class="material-icons">delete_sweep</i></button>
              </div>
            </section>
          </div>
        </div>
        <div class="pe-foot"><span class="hint">Wheel to zoom · Space or middle button to move · Alt-click picks a colour · [ ] size · P B E G I L R O tools</span>
          <button id="peCancel" class="ipx-ghost">Cancel</button><button id="peOk" class="ipx-primary">Use this</button></div>
      </div>`;
      ov.querySelector('h2').textContent = opts.title || 'Edit the icon';
      document.body.appendChild(ov);
      const $ = (id) => ov.querySelector('#' + id);
      const stage = ov.querySelector('.pe-stage'), view = $('peView'), vc = view.getContext('2d');

      // ── state ──
      let tool = 'pencil', colour = '#b02e26', alpha = 1, size = 1, cell = 1, tol = 16, filled = false, grid = true;
      let zoom = 1, panX = 0, panY = 0; // view px per doc px; doc origin on screen
      const undo = [], redo = [];
      const recent = [];
      let preview = null; // a shape being drawn: { x0, y0, x1, y1 }
      let stroke = null;  // { last: [x, y] }
      let spaceDown = false, pan = null;

      const snapshot = () => { undo.push(dc.getImageData(0, 0, W, H)); if (undo.length > 60) undo.shift(); redo.length = 0; };
      const undoIt = () => { if (!undo.length) return; redo.push(dc.getImageData(0, 0, W, H)); dc.putImageData(undo.pop(), 0, 0); draw(); };
      const redoIt = () => { if (!redo.length) return; undo.push(dc.getImageData(0, 0, W, H)); dc.putImageData(redo.pop(), 0, 0); draw(); };

      // ── the view ──
      const dpr = () => window.devicePixelRatio || 1;
      function size2() {
        const r = stage.getBoundingClientRect();
        view.width = Math.max(1, Math.round(r.width * dpr())); view.height = Math.max(1, Math.round(r.height * dpr()));
      }
      function fit() {
        size2();
        const r = stage.getBoundingClientRect();
        zoom = Math.max(0.1, Math.min(r.width / W, r.height / H) * 0.92);
        panX = (r.width - W * zoom) / 2; panY = (r.height - H * zoom) / 2;
        draw();
      }
      const toDoc = (e) => {
        const r = stage.getBoundingClientRect();
        return [(e.clientX - r.left - panX) / zoom, (e.clientY - r.top - panY) / zoom];
      };
      let checker = null;
      function draw() {
        const k = dpr();
        vc.setTransform(1, 0, 0, 1, 0, 0);
        vc.clearRect(0, 0, view.width, view.height);
        vc.setTransform(k, 0, 0, k, 0, 0);
        // A checkerboard under the picture, for its transparent parts.
        if (!checker) {
          const c = document.createElement('canvas'); c.width = c.height = 16;
          const x = c.getContext('2d'); x.fillStyle = '#bbb'; x.fillRect(0, 0, 16, 16); x.fillStyle = '#888'; x.fillRect(0, 0, 8, 8); x.fillRect(8, 8, 8, 8);
          checker = vc.createPattern(c, 'repeat');
        }
        vc.fillStyle = checker;
        vc.fillRect(panX, panY, W * zoom, H * zoom);
        vc.imageSmoothingEnabled = zoom < 1;
        vc.drawImage(doc, panX, panY, W * zoom, H * zoom);
        if (preview) {
          vc.save(); vc.translate(panX, panY); vc.scale(zoom, zoom);
          shape(vc, preview, true); vc.restore();
        }
        // The pixel grid (or the cell grid) once a pixel is big enough to see.
        const step = (cell > 1 ? cell : 1) * zoom;
        if (grid && step >= 6) {
          vc.strokeStyle = 'rgba(0,0,0,.18)'; vc.lineWidth = 1;
          vc.beginPath();
          for (let x = 0; x <= W; x += cell) { const sx = Math.round(panX + x * zoom) + .5; vc.moveTo(sx, panY); vc.lineTo(sx, panY + H * zoom); }
          for (let y = 0; y <= H; y += cell) { const sy = Math.round(panY + y * zoom) + .5; vc.moveTo(panX, sy); vc.lineTo(panX + W * zoom, sy); }
          vc.stroke();
        }
        vc.strokeStyle = 'rgba(255,255,255,.35)'; vc.strokeRect(panX - .5, panY - .5, W * zoom + 1, H * zoom + 1);
        $('peZoomLbl').textContent = `${Math.round(zoom * 100)}% · ${W}×${H}`;
      }

      // ── painting ──
      const rgba = () => { const [r, g, b] = hex2rgb(colour); return `rgba(${r},${g},${b},${alpha})`; };
      function stamp(x, y) {
        // A square of `size` cells, on the cell grid.
        const n = Math.max(1, size) * cell;
        const cx = Math.floor(x / cell) * cell - Math.floor((size - 1) / 2) * cell;
        const cy = Math.floor(y / cell) * cell - Math.floor((size - 1) / 2) * cell;
        if (tool === 'eraser') dc.clearRect(cx, cy, n, n);
        else { dc.fillStyle = rgba(); dc.fillRect(cx, cy, n, n); }
      }
      function along(a, b, fn) {
        // Every cell between two points, so a fast stroke has no gaps.
        const [x0, y0] = a, [x1, y1] = b;
        const steps = Math.max(1, Math.ceil(Math.hypot(x1 - x0, y1 - y0) / Math.max(0.5, cell / 2)));
        for (let i = 0; i <= steps; i++) fn(x0 + (x1 - x0) * i / steps, y0 + (y1 - y0) * i / steps);
      }
      // A pencil stroke at partial opacity would darken where it crosses
      // itself; it is drawn on a layer of its own and laid on once per move.
      let strokeLayer = null, strokeBase = null;
      function pencilStart(p) {
        if (alpha < 1 && tool === 'pencil') {
          strokeBase = dc.getImageData(0, 0, W, H);
          strokeLayer = document.createElement('canvas'); strokeLayer.width = W; strokeLayer.height = H;
        }
        pencilTo(p, p);
      }
      function pencilTo(a, b) {
        if (strokeLayer) {
          const lc = strokeLayer.getContext('2d');
          const [r, g, bb] = hex2rgb(colour); lc.fillStyle = `rgb(${r},${g},${bb})`;
          along(a, b, (x, y) => {
            const n = Math.max(1, size) * cell;
            lc.fillRect(Math.floor(x / cell) * cell - Math.floor((size - 1) / 2) * cell, Math.floor(y / cell) * cell - Math.floor((size - 1) / 2) * cell, n, n);
          });
          dc.putImageData(strokeBase, 0, 0);
          dc.globalAlpha = alpha; dc.drawImage(strokeLayer, 0, 0); dc.globalAlpha = 1;
        } else along(a, b, stamp);
      }
      function brushTo(a, b) {
        dc.save();
        dc.globalCompositeOperation = 'source-over';
        dc.strokeStyle = rgba(); dc.lineWidth = Math.max(1, size); dc.lineCap = 'round'; dc.lineJoin = 'round';
        dc.beginPath(); dc.moveTo(a[0], a[1]); dc.lineTo(b[0] + 0.01, b[1]); dc.stroke();
        dc.restore();
      }
      function shape(ctx, s, onView) {
        const [r, g, b] = hex2rgb(colour);
        ctx.save();
        ctx.strokeStyle = ctx.fillStyle = `rgba(${r},${g},${b},${alpha})`;
        ctx.lineWidth = Math.max(1, size);
        ctx.imageSmoothingEnabled = false;
        let { x0, y0, x1, y1 } = s;
        if (cell > 1) { const q = (v) => Math.round(v / cell) * cell; x0 = q(x0); y0 = q(y0); x1 = q(x1); y1 = q(y1); }
        ctx.beginPath();
        if (s.tool === 'line') { ctx.lineCap = 'square'; ctx.moveTo(x0, y0); ctx.lineTo(x1, y1); ctx.stroke(); }
        else if (s.tool === 'rect') {
          const x = Math.min(x0, x1), y = Math.min(y0, y1), w = Math.abs(x1 - x0), h = Math.abs(y1 - y0);
          if (filled) ctx.fillRect(x, y, w, h); else ctx.strokeRect(x + ctx.lineWidth / 2, y + ctx.lineWidth / 2, Math.max(0, w - ctx.lineWidth), Math.max(0, h - ctx.lineWidth));
        } else {
          const cx = (x0 + x1) / 2, cy = (y0 + y1) / 2, rx = Math.abs(x1 - x0) / 2, ry = Math.abs(y1 - y0) / 2;
          ctx.ellipse(cx, cy, Math.max(0.5, rx - (filled ? 0 : ctx.lineWidth / 2)), Math.max(0.5, ry - (filled ? 0 : ctx.lineWidth / 2)), 0, 0, Math.PI * 2);
          if (filled) ctx.fill(); else ctx.stroke();
        }
        ctx.restore();
        void onView;
      }
      function fillAt(x, y) {
        x = Math.floor(x); y = Math.floor(y);
        if (x < 0 || y < 0 || x >= W || y >= H) return;
        const img = dc.getImageData(0, 0, W, H), d = img.data;
        const at = (y * W + x) * 4;
        const t = [d[at], d[at + 1], d[at + 2], d[at + 3]];
        const [r, g, b] = hex2rgb(colour), a = Math.round(alpha * 255);
        const blend = (i) => {
          // Laid over what is there, as paint is.
          const sa = a / 255, da = d[i + 3] / 255, oa = sa + da * (1 - sa);
          if (oa <= 0) { d[i + 3] = 0; return; }
          d[i] = Math.round((r * sa + d[i] * da * (1 - sa)) / oa);
          d[i + 1] = Math.round((g * sa + d[i + 1] * da * (1 - sa)) / oa);
          d[i + 2] = Math.round((b * sa + d[i + 2] * da * (1 - sa)) / oa);
          d[i + 3] = Math.round(oa * 255);
        };
        const same = (i) => Math.abs(d[i] - t[0]) <= tol && Math.abs(d[i + 1] - t[1]) <= tol && Math.abs(d[i + 2] - t[2]) <= tol && Math.abs(d[i + 3] - t[3]) <= tol;
        const seen = new Uint8Array(W * H);
        const stack = [x, y];
        while (stack.length) {
          const py = stack.pop(), px = stack.pop();
          let lx = px;
          while (lx >= 0 && !seen[py * W + lx] && same((py * W + lx) * 4)) lx--;
          lx++;
          let up = false, down = false;
          for (let cx = lx; cx < W; cx++) {
            const k = py * W + cx;
            if (seen[k] || !same(k * 4)) break;
            seen[k] = 1;
            if (py > 0) { const u = k - W; if (!seen[u] && same(u * 4)) { if (!up) { stack.push(cx, py - 1); up = true; } } else up = false; }
            if (py < H - 1) { const v = k + W; if (!seen[v] && same(v * 4)) { if (!down) { stack.push(cx, py + 1); down = true; } } else down = false; }
          }
        }
        for (let k = 0; k < seen.length; k++) if (seen[k]) blend(k * 4);
        dc.putImageData(img, 0, 0);
      }
      function pickAt(x, y) {
        x = Math.floor(x); y = Math.floor(y);
        if (x < 0 || y < 0 || x >= W || y >= H) return;
        const p = dc.getImageData(x, y, 1, 1).data;
        if (p[3] === 0) return;
        setColour(rgb2hex(p[0], p[1], p[2]));
        $('peAlpha').value = Math.max(5, Math.round(p[3] / 2.55)); alpha = Number($('peAlpha').value) / 100; showVals();
      }
      function used() {
        const i = recent.indexOf(colour); if (i >= 0) recent.splice(i, 1);
        recent.unshift(colour); if (recent.length > 9) recent.pop();
        paintRecent();
      }

      // ── pointer ──
      stage.addEventListener('pointerdown', (e) => {
        stage.setPointerCapture(e.pointerId);
        if (e.button === 1 || spaceDown) { pan = { x: e.clientX, y: e.clientY, px: panX, py: panY }; stage.style.cursor = 'grabbing'; return; }
        if (e.button !== 0) return;
        const p = toDoc(e);
        if (e.altKey || tool === 'picker') { pickAt(p[0], p[1]); return; }
        snapshot();
        if (tool === 'fill') { fillAt(p[0], p[1]); used(); draw(); return; }
        if (tool === 'line' || tool === 'rect' || tool === 'ellipse') { preview = { tool, x0: p[0], y0: p[1], x1: p[0], y1: p[1] }; draw(); return; }
        stroke = { last: p };
        if (tool === 'brush') brushTo(p, p); else pencilStart(p);
        if (tool !== 'eraser') used();
        draw();
      });
      stage.addEventListener('pointermove', (e) => {
        if (pan) { panX = pan.px + e.clientX - pan.x; panY = pan.py + e.clientY - pan.y; draw(); return; }
        const p = toDoc(e);
        if (preview) {
          let [x1, y1] = p;
          if (e.shiftKey) {
            // Square, a circle, or a line at 45° steps.
            const dx = x1 - preview.x0, dy = y1 - preview.y0;
            if (preview.tool === 'line') {
              const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4), len = Math.hypot(dx, dy);
              x1 = preview.x0 + Math.cos(ang) * len; y1 = preview.y0 + Math.sin(ang) * len;
            } else { const m = Math.max(Math.abs(dx), Math.abs(dy)); x1 = preview.x0 + Math.sign(dx || 1) * m; y1 = preview.y0 + Math.sign(dy || 1) * m; }
          }
          preview.x1 = x1; preview.y1 = y1; draw(); return;
        }
        if (!stroke) return;
        if (tool === 'brush') brushTo(stroke.last, p); else pencilTo(stroke.last, p);
        stroke.last = p; draw();
      });
      const end = () => {
        if (pan) { pan = null; stage.style.cursor = spaceDown ? 'grab' : 'crosshair'; }
        if (preview) { shape(dc, preview); preview = null; used(); draw(); }
        stroke = null; strokeLayer = null; strokeBase = null;
      };
      stage.addEventListener('pointerup', end);
      stage.addEventListener('pointercancel', end);
      stage.addEventListener('contextmenu', (e) => e.preventDefault());
      stage.addEventListener('wheel', (e) => {
        e.preventDefault();
        const r = stage.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top;
        const nz = Math.max(0.1, Math.min(64, zoom * Math.pow(1.0015, -e.deltaY)));
        panX = mx - (mx - panX) * nz / zoom; panY = my - (my - panY) * nz / zoom; zoom = nz;
        draw();
      }, { passive: false });

      // ── the panel ──
      const toolsEl = ov.querySelector('.pe-tools');
      const toolBtns = {};
      for (const t of TOOLS) {
        const b = document.createElement('button');
        b.innerHTML = `<i class="material-icons">${t.icon}</i>`;
        b.title = `${t.name} (${t.key.toUpperCase()})`;
        b.onclick = () => setTool(t.id);
        toolsEl.appendChild(b); toolBtns[t.id] = b;
      }
      function setTool(id) {
        tool = id;
        for (const [k, b] of Object.entries(toolBtns)) b.classList.toggle('on', k === id);
        $('peFillRow').style.display = id === 'fill' ? '' : 'none';
        $('peShapeRow').style.display = (id === 'rect' || id === 'ellipse') ? '' : 'none';
      }
      const showVals = () => {
        $('peAlphaV').textContent = `${Math.round(alpha * 100)}%`;
        $('peSizeV').textContent = tool === 'brush' ? `${size}px` : `${size}`;
        $('peTolV').textContent = String(tol);
        $('peHex').textContent = colour;
      };
      function setColour(c) { colour = c; $('peColour').value = c; showVals(); }
      $('peColour').oninput = (e) => setColour(e.target.value);
      $('peAlpha').oninput = (e) => { alpha = Number(e.target.value) / 100; showVals(); };
      $('peSize').oninput = (e) => { size = Number(e.target.value); showVals(); };
      $('peTol').oninput = (e) => { tol = Number(e.target.value); showVals(); };
      $('peFilled').onchange = (e) => { filled = e.target.checked; };
      $('peGrid').onchange = (e) => { grid = e.target.checked; draw(); };
      const pal = $('pePal');
      for (const c of PALETTE) { const b = document.createElement('button'); b.style.background = c; b.title = c; b.onclick = () => setColour(c); pal.appendChild(b); }
      function paintRecent() {
        const el = $('peRecent'); el.innerHTML = '';
        for (const c of recent) { const b = document.createElement('button'); b.style.background = c; b.title = `${c} (used)`; b.onclick = () => setColour(c); el.appendChild(b); }
      }
      const cellEl = $('peCell');
      for (const n of [1, 2, 4, 8, 16]) {
        const b = document.createElement('button'); b.textContent = n === 1 ? '1' : String(n);
        b.title = n === 1 ? 'Every pixel' : `Cells of ${n}×${n} pixels (the icon as ${Math.round(W / n)}×${Math.round(H / n)})`;
        b.onclick = () => { cell = n; for (const x of cellEl.children) x.classList.toggle('on', x === b); draw(); };
        if (n === 1) b.classList.add('on');
        cellEl.appendChild(b);
      }
      $('peFlipH').onclick = () => { snapshot(); const c = document.createElement('canvas'); c.width = W; c.height = H; c.getContext('2d').drawImage(doc, 0, 0); dc.clearRect(0, 0, W, H); dc.save(); dc.translate(W, 0); dc.scale(-1, 1); dc.drawImage(c, 0, 0); dc.restore(); draw(); };
      $('peFlipV').onclick = () => { snapshot(); const c = document.createElement('canvas'); c.width = W; c.height = H; c.getContext('2d').drawImage(doc, 0, 0); dc.clearRect(0, 0, W, H); dc.save(); dc.translate(0, H); dc.scale(1, -1); dc.drawImage(c, 0, 0); dc.restore(); draw(); };
      $('peClear').onclick = () => { snapshot(); dc.clearRect(0, 0, W, H); draw(); };
      $('peFit').onclick = fit;
      $('peUndo').onclick = undoIt; $('peRedo').onclick = redoIt;

      // ── keys ──
      const onKey = (e) => {
        if (e.target && /INPUT|TEXTAREA|SELECT/.test(e.target.tagName) && e.target.type !== 'range' && e.target.type !== 'checkbox') return;
        if (e.type === 'keyup') { if (e.code === 'Space') { spaceDown = false; stage.style.cursor = 'crosshair'; } return; }
        const k = e.key.toLowerCase();
        if ((e.ctrlKey || e.metaKey) && k === 'z') { e.preventDefault(); if (e.shiftKey) redoIt(); else undoIt(); return; }
        if ((e.ctrlKey || e.metaKey) && k === 'y') { e.preventDefault(); redoIt(); return; }
        if (e.code === 'Space') { spaceDown = true; stage.style.cursor = 'grab'; e.preventDefault(); return; }
        if (k === 'escape') { finish(null); return; }
        if (k === '[') { size = Math.max(1, size - 1); $('peSize').value = size; showVals(); return; }
        if (k === ']') { size = Math.min(64, size + 1); $('peSize').value = size; showVals(); return; }
        const t = TOOLS.find(x => x.key === k);
        if (t && !e.ctrlKey && !e.metaKey && !e.altKey) setTool(t.id);
      };
      document.addEventListener('keydown', onKey, true);
      document.addEventListener('keyup', onKey, true);
      const ro = new ResizeObserver(() => { size2(); draw(); });
      ro.observe(stage);

      function finish(v) {
        document.removeEventListener('keydown', onKey, true);
        document.removeEventListener('keyup', onKey, true);
        ro.disconnect();
        ov.remove();
        done(v);
      }
      $('peX').onclick = () => finish(null);
      $('peCancel').onclick = () => finish(null);
      $('peOk').onclick = () => { try { finish(doc.toDataURL('image/png')); } catch { finish(null); } };

      setTool('pencil'); setColour(colour); showVals();
      requestAnimationFrame(fit);
      // For tests and plugins: the picture as it is now.
      ov._paint = { doc, setTool, setColour, set size(v) { size = v; }, set cell(v) { cell = v; } };
    });
  }

  window.PaintEditor = { open };
})();
