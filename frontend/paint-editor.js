// A paint editor for a picture (the launcher's icons): the last step of
// making an icon, after it has been framed, for drawing on it by hand.
//
//   PaintEditor.open(dataUrl, { title }) -> Promise<dataUrl | null>
//
// It is meant to stand next to the skin editor, not below it:
//
//   Tools     pencil (hard pixels, round or square, on a grid of "pixel size"
//             cells for pixel art), brush (soft, with hardness and pen
//             pressure), spray, texture (the skin editor's noisy brush),
//             shade (lighten, or darken with Shift), eraser (hard or soft),
//             fill (connected or every matching colour, with tolerance, from
//             this layer or from everything), gradient (straight or round,
//             to the second colour or to clear), colour picker (goes back to
//             the tool it was picked from; hold Alt for it on the fly), line,
//             rectangle and ellipse (outline, filled, or both in the two
//             colours; crisp or smooth edges), text, select (rectangle,
//             ellipse, freehand or magic wand; Shift adds, Alt takes away)
//             and move.
//   Selection anything painted stays inside it; lift it and drag it, scale it
//             by its corners, nudge it with the arrows, flip or turn it, copy,
//             cut and paste (pictures from outside too), delete, fill it.
//   Layers    add, duplicate, hide, rename, opacity, reorder, merge down.
//   Picture   flip, turn, adjust colours (hue, saturation, brightness,
//             contrast, tint, invert), outline, add an image, clear.
//   Colours   two colours to swap between, typed hex, opacity, a palette, the
//             colours used last (remembered) and the colours in the picture.
//   Also      mirror painting left/right and up/down, a pixel grid, zoom and
//             pan (wheel, Space or middle button, two fingers), and undo for
//             all of it.
(() => {
  if (window.PaintEditor) return;

  const TOOLS = [
    { id: 'pencil', icon: 'edit', name: 'Pencil', key: 'p', tip: 'Hard pixels, square or round' },
    { id: 'brush', icon: 'brush', name: 'Brush', key: 'b', tip: 'Soft round brush' },
    { id: 'spray', icon: 'blur_on', name: 'Spray', key: 'a', tip: 'Spray paint' },
    { id: 'texture', icon: 'grain', name: 'Texture', key: 'n', tip: 'Paints the colour with a little noise in it, like the skin editor' },
    { id: 'shade', icon: 'contrast', name: 'Shade', key: 'd', tip: 'Lightens what is there; hold Shift to darken' },
    { id: 'eraser', icon: 'auto_fix_normal', name: 'Eraser', key: 'e', tip: 'Rubs out to transparent' },
    { id: 'fill', icon: 'format_color_fill', name: 'Fill', key: 'g', tip: 'Fills an area of one colour' },
    { id: 'gradient', icon: 'gradient', name: 'Gradient', key: 'q', tip: 'Drag to lay a gradient' },
    { id: 'picker', icon: 'colorize', name: 'Pick', key: 'i', tip: 'Takes a colour from the picture, then goes back to the tool you had (Alt does it from any tool)' },
    { id: 'line', icon: 'horizontal_rule', name: 'Line', key: 'l', tip: 'Shift for 45° steps' },
    { id: 'rect', icon: 'crop_square', name: 'Rectangle', key: 'r', tip: 'Shift for a square, Ctrl from the centre' },
    { id: 'ellipse', icon: 'radio_button_unchecked', name: 'Ellipse', key: 'o', tip: 'Shift for a circle, Ctrl from the centre' },
    { id: 'text', icon: 'title', name: 'Text', key: 't', tip: 'Click where the text goes' },
    { id: 'select', icon: 'highlight_alt', name: 'Select', key: 's', tip: 'Shift adds to the selection, Alt takes away; drag inside it to move it' },
    { id: 'move', icon: 'open_with', name: 'Move', key: 'v', tip: 'Moves the selection, or the whole layer' },
  ];
  const SIZED = new Set(['pencil', 'brush', 'spray', 'texture', 'shade', 'eraser', 'line', 'rect', 'ellipse']);
  const STROKE = new Set(['pencil', 'brush', 'spray', 'texture', 'shade', 'eraser']);
  const SHAPES = new Set(['line', 'rect', 'ellipse']);
  // Minecraft's dye colours, with black and white and greys first.
  const PALETTE = ['#000000', '#3a3a3a', '#7a7a7a', '#bdbdbd', '#ffffff', '#474f52', '#9d9d97', '#f9fffe',
    '#b02e26', '#f9801d', '#fed83d', '#80c71f', '#5e7c16', '#169c9c', '#3ab3da', '#3c44aa', '#8932b8', '#c74ebd', '#f38baa', '#835432'];
  const RECENT_KEY = 'paintEditorRecent';
  const OPTS_KEY = 'paintEditorOptions';

  const clamp = (v, a, b) => Math.max(a, Math.min(b, v));
  const hex2rgb = (h) => { const s = String(h).replace('#', ''); return { r: parseInt(s.slice(0, 2), 16), g: parseInt(s.slice(2, 4), 16), b: parseInt(s.slice(4, 6), 16) }; };
  const rgb2hex = (c) => '#' + [c.r, c.g, c.b].map(v => clamp(Math.round(v), 0, 255).toString(16).padStart(2, '0')).join('');
  function parseHex(text) {
    let t = String(text || '').trim().replace(/^#/, '').toLowerCase();
    if (/^[0-9a-f]{3}$/.test(t)) t = t.split('').map(c => c + c).join('');
    return /^[0-9a-f]{6}$/.test(t) ? hex2rgb(t) : null;
  }
  function rgbToHsl(r, g, b) {
    r /= 255; g /= 255; b /= 255;
    const mx = Math.max(r, g, b), mn = Math.min(r, g, b), l = (mx + mn) / 2, d = mx - mn;
    let h = 0, s = 0;
    if (d) {
      s = l > 0.5 ? d / (2 - mx - mn) : d / (mx + mn);
      h = mx === r ? (g - b) / d + (g < b ? 6 : 0) : mx === g ? (b - r) / d + 2 : (r - g) / d + 4;
      h /= 6;
    }
    return [h * 360, s, l];
  }
  function hslToRgb(h, s, l) {
    h = (((h % 360) + 360) % 360) / 360;
    if (!s) { const v = Math.round(l * 255); return [v, v, v]; }
    const q = l < 0.5 ? l * (1 + s) : l + s - l * s, p = 2 * l - q;
    const f = (t) => { t = t < 0 ? t + 1 : t > 1 ? t - 1 : t; return t < 1 / 6 ? p + (q - p) * 6 * t : t < 1 / 2 ? q : t < 2 / 3 ? p + (q - p) * (2 / 3 - t) * 6 : p; };
    return [Math.round(f(h + 1 / 3) * 255), Math.round(f(h) * 255), Math.round(f(h - 1 / 3) * 255)];
  }
  const canvas = (w, h) => { const c = document.createElement('canvas'); c.width = Math.max(1, w); c.height = Math.max(1, h); return c; };
  const ctx2 = (c) => { const x = c.getContext('2d', { willReadFrequently: true }); x.imageSmoothingEnabled = false; return x; };
  const ipc = (() => { try { return window.require ? window.require('electron').ipcRenderer : null; } catch { return null; } })();

  function ensureStyle() {
    if (document.getElementById('paint-editor-style')) return;
    const s = document.createElement('style');
    s.id = 'paint-editor-style';
    s.textContent = `
      /* The content area only: the launcher's own bars are drawn OVER the page,
         so an overlay on the whole window put the top of the card under the
         title bar. */
      .pe-ov { position: fixed; top: var(--bar-top, 38px); left: var(--bar-left, 70px); right: 0; bottom: var(--bar-bottom, 0px);
        z-index: 2147482000; background: rgba(0,0,0,.55); backdrop-filter: blur(4px); display: flex; align-items: center; justify-content: center;
        padding: 12px; box-sizing: border-box; }
      .pe-card { position: relative; width: min(1280px, 100%); height: min(860px, 100%); display: flex; flex-direction: column; background: var(--menu-bg, #2a2a2a);
        border: 1px solid var(--border-dark, #111); border-radius: var(--border-radius, 14px); box-shadow: 0 16px 50px rgba(0,0,0,.55); overflow: hidden;
        color: var(--text-color, #eee); font-size: 12px; box-sizing: border-box; }
      .pe-card * { box-sizing: border-box; }
      .pe-card button { font-family: inherit; color: inherit; text-transform: none; letter-spacing: normal; margin: 0; }
      .pe-btn { min-width: 34px; height: 34px; padding: 0 8px !important; display: inline-flex; align-items: center; justify-content: center; gap: 4px;
        background: rgba(255,255,255,.06) !important; border: 1px solid var(--border-dark, #111) !important; border-radius: 9px !important; cursor: pointer; font-size: 12px !important; box-shadow: none !important; }
      .pe-btn:hover { border-color: var(--base-color, #c33) !important; }
      .pe-btn:disabled { opacity: .35; cursor: default; }
      .pe-btn.on { background: var(--base-color, #c33) !important; border-color: var(--text-color, #fff) !important; }
      .pe-btn .material-icons { font-size: 18px; }
      .pe-head { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-bottom: 1px solid var(--border-dark, #111); flex-wrap: wrap; }
      .pe-head h2 { margin: 0 8px 0 4px; font-size: 16px; }
      .pe-head .sp { flex: 1; }
      .pe-head .grp { display: flex; gap: 4px; align-items: center; }
      .pe-body { flex: 1; min-height: 0; display: flex; }
      .pe-tools { width: 132px; flex: none; padding: 10px; display: grid; grid-template-columns: 1fr 1fr; gap: 6px; align-content: start; overflow-y: auto;
        border-right: 1px solid var(--border-dark, #111); }
      .pe-tool { height: 50px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 1px; padding: 0 !important;
        background: rgba(255,255,255,.05) !important; border: 2px solid var(--border-dark, #111) !important; border-radius: 10px !important; cursor: pointer; font-size: 10px !important; box-shadow: none !important; }
      .pe-tool .material-icons { font-size: 20px; }
      .pe-tool:hover { border-color: var(--base-color, #c33) !important; }
      .pe-tool.on { background: var(--base-color, #c33) !important; border-color: var(--text-color, #fff) !important; }
      .pe-mid { flex: 1; min-width: 0; display: flex; flex-direction: column; }
      /* One line, whatever the tool: a bar that wrapped to two lines for some
         tools moved the picture down under the pointer when the tool changed. */
      .pe-opts { display: flex; align-items: center; gap: 12px; padding: 8px 12px; height: 50px; flex: none; flex-wrap: nowrap; overflow-x: auto; overflow-y: hidden;
        scrollbar-width: none; border-bottom: 1px solid var(--border-dark, #111); }
      /* Scrolls sideways when the tool has more options than fit (the wheel
         works on it), without a bar of its own: a white one appeared under
         the fill tool's options. */
      .pe-opts::-webkit-scrollbar { display: none; height: 0; }
      /* More off to the side: that edge fades, so it reads as "there is more". */
      .pe-opts.more-r { -webkit-mask-image: linear-gradient(to right, #000 calc(100% - 40px), transparent); mask-image: linear-gradient(to right, #000 calc(100% - 40px), transparent); }
      .pe-opts.more-l { -webkit-mask-image: linear-gradient(to left, #000 calc(100% - 40px), transparent); mask-image: linear-gradient(to left, #000 calc(100% - 40px), transparent); }
      .pe-opts.more-l.more-r { -webkit-mask-image: linear-gradient(to right, transparent, #000 40px, #000 calc(100% - 40px), transparent); mask-image: linear-gradient(to right, transparent, #000 40px, #000 calc(100% - 40px), transparent); }
      .pe-opts > * { flex: none; }
      .pe-opt { display: flex; align-items: center; gap: 6px; white-space: nowrap; }
      .pe-opt input[type=range] { width: 110px; margin: 0; }
      .pe-opt .v { min-width: 30px; opacity: .8; text-align: right; }
      .pe-opt select { background: rgba(0,0,0,.25); color: inherit; border: 1px solid var(--border-dark, #111); border-radius: 7px; padding: 4px 6px; font: inherit; }
      .pe-seg { display: inline-flex; gap: 2px; padding: 2px; border-radius: 9px; background: rgba(0,0,0,.25); border: 1px solid var(--border-dark, #111); }
      .pe-seg button { min-width: 28px; height: 26px; padding: 0 8px !important; border: none !important; border-radius: 7px !important; background: transparent !important; cursor: pointer; font-size: 11px !important; display: inline-flex; align-items: center; gap: 3px; box-shadow: none !important; }
      .pe-seg button .material-icons { font-size: 16px; }
      .pe-seg button.on { background: var(--base-color, #c33) !important; }
      .pe-stage { flex: 1; min-height: 0; position: relative; overflow: hidden; background: rgba(0,0,0,.28); cursor: crosshair; touch-action: none; }
      .pe-stage canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
      .pe-zoombar { position: absolute; right: 8px; bottom: 8px; display: flex; gap: 4px; align-items: center; background: rgba(0,0,0,.5); padding: 4px; border-radius: 10px; }
      .pe-zoombar .pe-btn { height: 28px; min-width: 28px; }
      .pe-zoombar span { min-width: 46px; text-align: center; font-size: 11px; }
      .pe-pos { position: absolute; left: 8px; bottom: 8px; font-size: 11px; background: rgba(0,0,0,.5); padding: 4px 8px; border-radius: 8px; pointer-events: none; }
      .pe-side { width: 268px; flex: none; overflow-y: auto; padding: 10px; display: flex; flex-direction: column; gap: 10px; border-left: 1px solid var(--border-dark, #111); }
      .pe-sec { background: rgba(0,0,0,.15); border: 1px solid var(--border-dark, #111); border-radius: 12px; padding: 10px; display: flex; flex-direction: column; gap: 8px; }
      .pe-sec h3 { margin: 0; font-size: 11px; opacity: .7; text-transform: uppercase; letter-spacing: .05em; display: flex; align-items: center; gap: 6px; }
      .pe-sec h3 .sp { flex: 1; }
      .pe-row { display: flex; align-items: center; gap: 8px; }
      .pe-row input[type=range] { flex: 1; margin: 0; min-width: 0; }
      .pe-row .v { min-width: 34px; text-align: right; opacity: .8; }
      .pe-cols { display: flex; align-items: center; gap: 10px; }
      .pe-pair { position: relative; width: 62px; height: 52px; flex: none; }
      .pe-pair .sw { position: absolute; width: 36px; height: 36px; border-radius: 8px; border: 2px solid var(--text-color, #fff); cursor: pointer; box-shadow: 0 2px 6px rgba(0,0,0,.5);
        background-image: linear-gradient(45deg,#888 25%,transparent 25%,transparent 75%,#888 75%),linear-gradient(45deg,#888 25%,#bbb 25%,#bbb 75%,#888 75%); background-size: 10px 10px; background-position: 0 0,5px 5px; overflow: hidden; }
      .pe-pair .sw i { position: absolute; inset: 0; }
      .pe-pair .sw.p { left: 0; top: 0; z-index: 2; }
      .pe-pair .sw.s { right: 0; bottom: 0; z-index: 1; }
      .pe-pair .swap { position: absolute; right: -2px; top: -4px; font-size: 16px; cursor: pointer; opacity: .8; }
      .pe-hex { width: 82px; background: rgba(0,0,0,.25); color: inherit; border: 1px solid var(--border-dark, #111); border-radius: 7px; padding: 5px 6px; font: inherit; font-family: monospace; }
      .pe-hex.bad { border-color: #e53935; }
      .pe-sw { display: grid; grid-template-columns: repeat(auto-fill, minmax(18px, 1fr)); gap: 3px; max-width: 300px; }
      .pe-sw button { width: 100%; aspect-ratio: 1; padding: 0 !important; border-radius: 4px !important; border: 1px solid rgba(0,0,0,.4) !important; box-shadow: none !important; cursor: pointer; min-width: 0; }
      .pe-sw button.cur { outline: 2px solid var(--text-color, #fff); outline-offset: 0; }
      .pe-sub { font-size: 10px; opacity: .6; margin-bottom: -4px; }
      .pe-layers { display: flex; flex-direction: column; gap: 4px; max-height: 220px; overflow-y: auto; }
      .pe-layer { display: flex; align-items: center; gap: 6px; padding: 4px; border-radius: 8px; border: 1px solid transparent; cursor: pointer; background: rgba(255,255,255,.03); }
      .pe-layer.on { border-color: var(--base-color, #c33); background: rgba(255,255,255,.08); }
      .pe-layer.off { opacity: .5; }
      .pe-layer canvas { width: 32px; height: 32px; border-radius: 4px; image-rendering: pixelated; flex: none;
        background-image: linear-gradient(45deg,#888 25%,transparent 25%,transparent 75%,#888 75%),linear-gradient(45deg,#888 25%,#bbb 25%,#bbb 75%,#888 75%); background-size: 8px 8px; background-position: 0 0,4px 4px; }
      .pe-layer .nm { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .pe-layer .eye { background: none !important; border: none !important; padding: 2px !important; cursor: pointer; box-shadow: none !important; min-width: 0; }
      .pe-layer .eye .material-icons { font-size: 17px; }
      .pe-acts { display: flex; flex-wrap: wrap; gap: 4px; }
      .pe-acts .pe-btn { flex: 1 1 auto; }
      .pe-foot { display: flex; align-items: center; gap: 8px; padding: 10px 12px; border-top: 1px solid var(--border-dark, #111); }
      .pe-foot .hint { flex: 1; font-size: 11px; opacity: .6; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
      .pe-primary { background: var(--base-color, #c33) !important; border-color: var(--text-color, #fff) !important; font-weight: bold; padding: 0 16px !important; }
      .pe-dlg-ov { position: absolute; inset: 0; z-index: 10; background: rgba(0,0,0,.45); display: flex; align-items: center; justify-content: center; padding: 12px; }
      .pe-dlg { width: min(380px, 100%); max-height: 100%; overflow-y: auto; background: var(--menu-bg, #2a2a2a); border: 1px solid var(--border-dark, #111); border-radius: 12px; padding: 14px; display: flex; flex-direction: column; gap: 10px; box-shadow: 0 10px 40px rgba(0,0,0,.6); }
      .pe-dlg h3 { margin: 0; font-size: 15px; }
      .pe-dlg .pe-row label { width: 80px; flex: none; }
      .pe-dlg .pe-row input[type=number] { width: 56px; background: rgba(0,0,0,.25); color: inherit; border: 1px solid var(--border-dark, #111); border-radius: 7px; padding: 4px; font: inherit; }
      .pe-dlg .btns { display: flex; gap: 8px; justify-content: flex-end; margin-top: 4px; }
      .pe-text { position: absolute; z-index: 5; min-width: 40px; min-height: 1em; padding: 0; margin: 0; border: 1px dashed #fff; outline: 1px dashed #000; background: rgba(0,0,0,.15);
        resize: none; overflow: hidden; white-space: pre; line-height: 1.15; }
      .pe-mob { display: none; }
      @media (max-width: 820px) {
        .pe-ov { padding: 0; }
        .pe-card { border-radius: 0; width: 100%; height: 100%; }
        .pe-body { flex-direction: column; min-height: 0; }
        .pe-mid { min-height: 0; }
        .pe-tools { flex: none; width: auto; display: flex; grid-template-columns: none; overflow-x: auto; overflow-y: hidden; padding: 6px; border-right: none; border-bottom: 1px solid var(--border-dark, #111); }
        .pe-tool { width: 54px; flex: none; height: 48px; }
        .pe-stage { min-height: 140px; }
        .pe-side { flex: none; width: auto; max-height: 40%; border-left: none; border-top: 1px solid var(--border-dark, #111); }
        .pe-side.closed { display: none; }
        .pe-mob { display: inline-flex; }
        .pe-foot .hint { display: none; }
        .pe-foot { justify-content: flex-end; }
        .pe-head h2 { font-size: 14px; }
      }
    `;
    document.head.appendChild(s);
  }

  function loadImage(src) {
    return new Promise((res, rej) => { const im = new Image(); im.onload = () => res(im); im.onerror = rej; im.src = src; });
  }

  async function open(dataUrl, opts = {}) {
    ensureStyle();
    const im = await loadImage(dataUrl);
    const W = Math.min(1024, im.naturalWidth || 256), H = Math.min(1024, im.naturalHeight || 256);

    return new Promise((done) => {
      const ov = document.createElement('div');
      ov.className = 'pe-ov';
      ov.innerHTML = `<div class="pe-card" role="dialog">
        <div class="pe-head"><h2></h2>
          <div class="grp"><button class="pe-btn" id="peUndo" title="Undo (Ctrl+Z)"><i class="material-icons">undo</i></button>
          <button class="pe-btn" id="peRedo" title="Redo (Ctrl+Y)"><i class="material-icons">redo</i></button></div>
          <div class="grp"><button class="pe-btn" id="peCut" title="Cut (Ctrl+X)"><i class="material-icons">content_cut</i></button>
          <button class="pe-btn" id="peCopy" title="Copy (Ctrl+C)"><i class="material-icons">content_copy</i></button>
          <button class="pe-btn" id="pePaste" title="Paste (Ctrl+V); a picture copied from elsewhere pastes too"><i class="material-icons">content_paste</i></button></div>
          <div class="grp"><button class="pe-btn" id="peSelAll" title="Select everything (Ctrl+A)"><i class="material-icons">select_all</i></button>
          <button class="pe-btn" id="peDesel" title="Select nothing (Ctrl+D)"><i class="material-icons">deselect</i></button></div>
          <span class="sp"></span>
          <button class="pe-btn pe-mob" id="peSideT" title="Colours and layers"><i class="material-icons">palette</i></button>
          <button class="pe-btn" id="peX" title="Close">✕</button></div>
        <div class="pe-body">
          <div class="pe-tools"></div>
          <div class="pe-mid">
            <div class="pe-opts" id="peOpts"></div>
            <div class="pe-stage"><canvas id="peView"></canvas><span class="pe-pos" id="pePos"></span>
              <div class="pe-zoombar"><button class="pe-btn" id="peZOut" title="Zoom out (-)"><i class="material-icons">remove</i></button><span id="peZLbl"></span>
                <button class="pe-btn" id="peZIn" title="Zoom in (+)"><i class="material-icons">add</i></button>
                <button class="pe-btn" id="peFit" title="Fit (0)"><i class="material-icons">fit_screen</i></button>
                <button class="pe-btn" id="peGrid" title="Pixel grid when zoomed in"><i class="material-icons">grid_on</i></button></div></div>
          </div>
          <div class="pe-side" id="peSide">
            <section class="pe-sec"><h3>Colour</h3>
              <div class="pe-cols">
                <div class="pe-pair"><div class="sw p" id="peSwP" title="First colour: left button paints with it. Click to change"><i></i></div>
                  <div class="sw s" id="peSwS" title="Second colour: right button paints with it. Click to change"><i></i></div>
                  <i class="material-icons swap" id="peSwap" title="Swap the colours (X)">swap_horiz</i>
                  <input type="color" id="peColP" style="position:absolute;left:0;top:0;opacity:0;pointer-events:none;width:36px;height:36px;">
                  <input type="color" id="peColS" style="position:absolute;right:0;bottom:0;opacity:0;pointer-events:none;width:36px;height:36px;"></div>
                <div style="display:flex;flex-direction:column;gap:6px;min-width:0;">
                  <input class="pe-hex" id="peHex" spellcheck="false" maxlength="7" title="Type a colour">
                </div>
              </div>
              <div class="pe-row"><span>Opacity</span><input type="range" id="peAlpha" min="1" max="100" value="100"><span class="v" id="peAlphaV"></span></div>
              <div class="pe-sub">Palette</div><div class="pe-sw" id="pePal"></div>
              <div class="pe-sub" id="peRecentL">Used last</div><div class="pe-sw" id="peRecent"></div>
              <div class="pe-sub">In the picture</div><div class="pe-sw" id="peInPic"></div>
            </section>
            <section class="pe-sec"><h3>Layers<span class="sp"></span></h3>
              <div class="pe-layers" id="peLayers"></div>
              <div class="pe-row"><span>Opacity</span><input type="range" id="peLOp" min="0" max="100" value="100"><span class="v" id="peLOpV"></span></div>
              <div class="pe-acts">
                <button class="pe-btn" id="peLAdd" title="New layer"><i class="material-icons">add</i></button>
                <button class="pe-btn" id="peLDup" title="Duplicate"><i class="material-icons">library_add</i></button>
                <button class="pe-btn" id="peLUp" title="Move up"><i class="material-icons">arrow_upward</i></button>
                <button class="pe-btn" id="peLDown" title="Move down"><i class="material-icons">arrow_downward</i></button>
                <button class="pe-btn" id="peLMerge" title="Merge into the layer below"><i class="material-icons">vertical_align_bottom</i></button>
                <button class="pe-btn" id="peLDel" title="Delete layer"><i class="material-icons">delete</i></button>
              </div>
            </section>
            <section class="pe-sec"><h3>Picture</h3>
              <div class="pe-acts">
                <button class="pe-btn" id="peFlipH" title="Flip left to right (the selection, or the layer)"><i class="material-icons">flip</i></button>
                <button class="pe-btn" id="peFlipV" title="Flip upside down (the selection, or the layer)"><i class="material-icons" style="transform:rotate(90deg)">flip</i></button>
                <button class="pe-btn" id="peRotL" title="Turn left (the selection, or the whole picture)"><i class="material-icons">rotate_left</i></button>
                <button class="pe-btn" id="peRotR" title="Turn right (the selection, or the whole picture)"><i class="material-icons">rotate_right</i></button>
              </div>
              <div class="pe-acts">
                <button class="pe-btn" id="peAdjust" title="Hue, saturation, brightness, contrast, tint (the selection, or the layer)"><i class="material-icons">tune</i> Colours</button>
                <button class="pe-btn" id="peOutline" title="An outline around what is drawn on the layer"><i class="material-icons">border_outer</i> Outline</button>
              </div>
              <div class="pe-acts">
                <button class="pe-btn" id="peAddImg" title="Put another picture in, then drag and scale it"><i class="material-icons">add_photo_alternate</i> Add image</button>
                <button class="pe-btn" id="peFillSel" title="Fill the selection with the first colour (Shift+Backspace)"><i class="material-icons">format_color_fill</i> Fill</button>
                <button class="pe-btn" id="peClear" title="Clear the selection, or the whole layer (Delete)"><i class="material-icons">delete_sweep</i> Clear</button>
              </div>
            </section>
          </div>
        </div>
        <div class="pe-foot"><span class="hint" id="peHint"></span>
          <button class="pe-btn" id="peCancel">Cancel</button><button class="pe-btn pe-primary" id="peOk">Use this</button></div>
      </div>`;
      ov.querySelector('h2').textContent = opts.title || 'Edit the icon';
      document.body.appendChild(ov);
      const card = ov.querySelector('.pe-card');
      const $ = (id) => ov.querySelector('#' + id);
      const stage = ov.querySelector('.pe-stage'), view = $('peView'), vc = view.getContext('2d');

      // ── options, remembered between uses ──
      const O = Object.assign({
        sizes: { pencil: 1, brush: 12, spray: 18, texture: 4, shade: 12, eraser: 8, line: 2, rect: 2, ellipse: 2 },
        cell: 1, shape: 'round', hardness: 70, eraserSoft: false, tol: 15, contiguous: true, sampleAll: false, fillWith: 'colour',
        shapeMode: 'outline', smooth: false, gradType: 'linear', gradTo: 'second', shadeAmt: 25, noise: 18, density: 40,
        selMode: 'rect', mirrorX: false, mirrorY: false, grid: true, font: 'launcher', fontSize: 32, bold: false, crispText: false,
      }, (() => { try { return JSON.parse(localStorage.getItem(OPTS_KEY) || '{}'); } catch { return {}; } })());
      O.sizes = Object.assign({ pencil: 1, brush: 12, spray: 18, texture: 4, shade: 12, eraser: 8, line: 2, rect: 2, ellipse: 2 }, O.sizes || {});
      const saveOpts = () => { try { localStorage.setItem(OPTS_KEY, JSON.stringify(O)); } catch { } };

      // ── the picture: a stack of layers ──
      let seq = 1;
      const makeLayer = (name) => { const cv = canvas(W, H); return { id: seq++, name: name || `Layer ${seq - 1}`, cv, ctx: ctx2(cv), visible: true, opacity: 1 }; };
      let layers = [makeLayer('Picture')];
      layers[0].ctx.drawImage(im, 0, 0, W, H);
      let active = 0;
      const cur = () => layers[active];
      const comp = canvas(W, H), cc = ctx2(comp);   // everything flattened
      let changed = false;

      // ── state ──
      let tool = 'pencil', prevTool = 'pencil';
      let prim = { r: 176, g: 46, b: 38 }, sec = { r: 255, g: 255, b: 255 }, alpha = 1;
      let zoom = 1, panX = 0, panY = 0;
      let sel = null;           // { cv, data: Uint8Array, path: Path2D, box }
      let float = null;         // { cv, mcv, x, y, w, h, smooth }
      let selDraft = null;      // a selection being dragged out
      let hover = null;         // the pointer, in picture pixels
      let spaceDown = false, altPick = false;
      let recent = [];
      try { recent = JSON.parse(localStorage.getItem(RECENT_KEY) || '[]').filter(c => /^#[0-9a-f]{6}$/.test(c)).slice(0, 20); } catch { }

      // ── history: the whole stack, so layer changes undo like strokes ──
      const undoS = [], redoS = [];
      const snap = () => ({
        active, layers: layers.map(l => ({ id: l.id, name: l.name, visible: l.visible, opacity: l.opacity, data: l.ctx.getImageData(0, 0, W, H) })),
        sel: sel ? new Uint8Array(sel.data) : null,
      });
      function pushUndo() { undoS.push(snap()); if (undoS.length > 50) undoS.shift(); redoS.length = 0; changed = true; refreshUndo(); }
      function restore(s) {
        float = null;
        layers = s.layers.map(o => { const l = makeLayer(o.name); l.id = o.id; l.visible = o.visible; l.opacity = o.opacity; l.ctx.putImageData(o.data, 0, 0); return l; });
        active = clamp(s.active, 0, layers.length - 1);
        setSelData(s.sel);
        renderLayers(); dirty();
      }
      function undo() { if (busy()) return; commitFloat(); if (!undoS.length) return; redoS.push(snap()); restore(undoS.pop()); refreshUndo(); }
      function redo() { if (busy()) return; if (!redoS.length) return; undoS.push(snap()); restore(redoS.pop()); refreshUndo(); }
      function refreshUndo() { $('peUndo').disabled = !undoS.length && !float; $('peRedo').disabled = !redoS.length; }

      // ── flattening and the view ──
      let needFlat = true, needDraw = true, raf = 0;
      const dirty = () => { needFlat = true; needDraw = true; schedule(); };
      const redraw = () => { needDraw = true; schedule(); };
      function schedule() { if (!raf) raf = requestAnimationFrame(frame); }
      function flatten() {
        cc.clearRect(0, 0, W, H);
        layers.forEach((l, i) => {
          if (!l.visible) return;
          cc.globalAlpha = l.opacity;
          if (i === active && float) {
            // The layer with the lifted pixels on it, drawn where they are now.
            const t = scratch(); t.x.clearRect(0, 0, W, H); t.x.drawImage(l.cv, 0, 0);
            t.x.imageSmoothingEnabled = !!float.smooth; t.x.drawImage(float.cv, float.x, float.y, float.w, float.h); t.x.imageSmoothingEnabled = false;
            cc.drawImage(t.c, 0, 0);
          } else cc.drawImage(l.cv, 0, 0);
        });
        cc.globalAlpha = 1;
      }
      let _scr = null;
      const scratch = () => { if (!_scr) { const c = canvas(W, H); _scr = { c, x: ctx2(c) }; } return _scr; };
      const dpr = () => window.devicePixelRatio || 1;
      function sizeView() { const r = stage.getBoundingClientRect(); view.width = Math.max(1, Math.round(r.width * dpr())); view.height = Math.max(1, Math.round(r.height * dpr())); }
      function fit() {
        sizeView();
        const r = stage.getBoundingClientRect();
        zoom = Math.max(0.05, Math.min(r.width / W, r.height / H) * 0.9);
        // Whole steps when the picture is blown up, so every pixel is the same size.
        if (zoom >= 2) zoom = Math.floor(zoom);
        panX = Math.round((r.width - W * zoom) / 2); panY = Math.round((r.height - H * zoom) / 2);
        redraw();
      }
      // Until the picture has been zoomed or moved by hand, it keeps fitting
      // the window as the window changes size.
      let userView = false;
      function zoomAt(nz, mx, my) {
        userView = true;
        nz = clamp(nz, 0.05, 64);
        panX = mx - (mx - panX) * nz / zoom; panY = my - (my - panY) * nz / zoom; zoom = nz; redraw();
      }
      const toDoc = (e) => { const r = stage.getBoundingClientRect(); return [(e.clientX - r.left - panX) / zoom, (e.clientY - r.top - panY) / zoom]; };
      let checker = null;
      let antsT = 0;
      function frame() {
        raf = 0;
        if (needFlat) { flatten(); needFlat = false; }
        if (!needDraw) return;
        needDraw = false;
        const k = dpr();
        vc.setTransform(1, 0, 0, 1, 0, 0);
        vc.clearRect(0, 0, view.width, view.height);
        vc.setTransform(k, 0, 0, k, 0, 0);
        if (!checker) {
          const c = canvas(16, 16), x = c.getContext('2d');
          x.fillStyle = '#c4c4c4'; x.fillRect(0, 0, 16, 16); x.fillStyle = '#8c8c8c'; x.fillRect(0, 0, 8, 8); x.fillRect(8, 8, 8, 8);
          checker = vc.createPattern(c, 'repeat');
        }
        vc.fillStyle = checker; vc.fillRect(panX, panY, W * zoom, H * zoom);
        vc.imageSmoothingEnabled = zoom < 1;
        vc.drawImage(comp, panX, panY, W * zoom, H * zoom);
        vc.imageSmoothingEnabled = false;
        // The grid: pixels, or the pencil's cells, once they are big enough to see.
        const cell = O.cell > 1 ? O.cell : 1, step = cell * zoom;
        if (O.grid && step >= 6) {
          vc.strokeStyle = 'rgba(0,0,0,.2)'; vc.lineWidth = 1; vc.beginPath();
          const r = stage.getBoundingClientRect();
          const x0 = Math.max(0, Math.floor(-panX / zoom / cell) * cell), x1 = Math.min(W, Math.ceil((r.width - panX) / zoom));
          const y0 = Math.max(0, Math.floor(-panY / zoom / cell) * cell), y1 = Math.min(H, Math.ceil((r.height - panY) / zoom));
          for (let x = x0; x <= x1; x += cell) { const sx = Math.round(panX + x * zoom) + .5; vc.moveTo(sx, panY + y0 * zoom); vc.lineTo(sx, panY + y1 * zoom); }
          for (let y = y0; y <= y1; y += cell) { const sy = Math.round(panY + y * zoom) + .5; vc.moveTo(panX + x0 * zoom, sy); vc.lineTo(panX + x1 * zoom, sy); }
          vc.stroke();
        }
        if (O.mirrorX || O.mirrorY) {
          vc.save(); vc.strokeStyle = 'rgba(80,200,255,.7)'; vc.setLineDash([6, 4]); vc.beginPath();
          if (O.mirrorX) { vc.moveTo(panX + W * zoom / 2 + .5, panY); vc.lineTo(panX + W * zoom / 2 + .5, panY + H * zoom); }
          if (O.mirrorY) { vc.moveTo(panX, panY + H * zoom / 2 + .5); vc.lineTo(panX + W * zoom, panY + H * zoom / 2 + .5); }
          vc.stroke(); vc.restore();
        }
        vc.strokeStyle = 'rgba(255,255,255,.35)'; vc.strokeRect(panX - .5, panY - .5, W * zoom + 1, H * zoom + 1);
        drawSelection();
        drawCursor();
        $('peZLbl').textContent = `${Math.round(zoom * 100)}%`;
      }

      // ── the selection ──
      function setSelData(data) {
        if (!data) { sel = null; refreshSelUI(); redraw(); return; }
        let any = false, x0 = W, y0 = H, x1 = -1, y1 = -1;
        for (let y = 0; y < H; y++) for (let x = 0; x < W; x++) if (data[y * W + x]) { any = true; if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y; }
        if (!any) { sel = null; refreshSelUI(); redraw(); return; }
        const cv = canvas(W, H), x = ctx2(cv), img = x.createImageData(W, H);
        for (let i = 0; i < W * H; i++) if (data[i]) img.data[i * 4 + 3] = 255;
        x.putImageData(img, 0, 0);
        sel = { cv, data, path: edgePath(data), box: { x: x0, y: y0, w: x1 - x0 + 1, h: y1 - y0 + 1 } };
        refreshSelUI(); redraw();
      }
      // The outline of a mask, as runs of edges rather than one per pixel.
      function edgePath(data) {
        const p = new Path2D(), on = (x, y) => x >= 0 && y >= 0 && x < W && y < H && data[y * W + x];
        for (let y = 0; y <= H; y++) {
          let run = -1;
          for (let x = 0; x <= W; x++) {
            const e = x < W && on(x, y) !== on(x, y - 1);
            if (e && run < 0) run = x;
            if (!e && run >= 0) { p.moveTo(run, y); p.lineTo(x, y); run = -1; }
          }
        }
        for (let x = 0; x <= W; x++) {
          let run = -1;
          for (let y = 0; y <= H; y++) {
            const e = y < H && on(x, y) !== on(x - 1, y);
            if (e && run < 0) run = y;
            if (!e && run >= 0) { p.moveTo(x, run); p.lineTo(x, y); run = -1; }
          }
        }
        return p;
      }
      const selHas = (x, y) => !sel || (x >= 0 && y >= 0 && x < W && y < H && !!sel.data[(y | 0) * W + (x | 0)]);
      function maskFromCanvas(c) {
        const d = c.getContext('2d').getImageData(0, 0, W, H).data, m = new Uint8Array(W * H);
        for (let i = 0; i < W * H; i++) m[i] = d[i * 4 + 3] >= 128 ? 1 : 0;
        return m;
      }
      function combineSel(m, how) {
        if (how === 'add' && sel) for (let i = 0; i < m.length; i++) m[i] = m[i] || sel.data[i];
        else if (how === 'sub') { if (!sel) return; const o = new Uint8Array(sel.data); for (let i = 0; i < m.length; i++) if (m[i]) o[i] = 0; m = o; }
        setSelData(m);
      }
      function drawSelection() {
        const k = dpr();
        vc.save();
        vc.setTransform(k * zoom, 0, 0, k * zoom, k * panX, k * panY);
        vc.lineWidth = 1 / zoom;
        const ants = (path) => {
          vc.setLineDash([]); vc.strokeStyle = '#000'; vc.stroke(path);
          vc.setLineDash([4 / zoom, 4 / zoom]); vc.lineDashOffset = -antsT / zoom; vc.strokeStyle = '#fff'; vc.stroke(path);
        };
        if (float) {
          const r = new Path2D(); r.rect(float.x, float.y, float.w, float.h); ants(r);
        } else if (sel) ants(sel.path);
        if (selDraft) {
          const p = new Path2D(), d = selDraft;
          if (d.mode === 'rect') { const b = draftBox(d); p.rect(b.x, b.y, b.w, b.h); }
          else if (d.mode === 'ellipse') { const b = draftBox(d); p.ellipse(b.x + b.w / 2, b.y + b.h / 2, b.w / 2, b.h / 2, 0, 0, Math.PI * 2); }
          else if (d.pts.length) { p.moveTo(d.pts[0][0], d.pts[0][1]); for (const q of d.pts) p.lineTo(q[0], q[1]); p.closePath(); }
          ants(p);
        }
        vc.restore();
        // Handles to scale a lifted selection by.
        if (float) {
          vc.save(); vc.setTransform(k, 0, 0, k, 0, 0);
          for (const h of handles()) { vc.fillStyle = '#fff'; vc.strokeStyle = '#000'; vc.fillRect(h.sx - 5, h.sy - 5, 10, 10); vc.strokeRect(h.sx - 5.5, h.sy - 5.5, 11, 11); }
          vc.restore();
        }
      }
      setInterval(() => { if (ov.isConnected && (sel || float || selDraft)) { antsT = (antsT + 1) % 8; redraw(); } }, 140);
      const draftBox = (d) => ({ x: Math.min(d.x0, d.x1), y: Math.min(d.y0, d.y1), w: Math.abs(d.x1 - d.x0) || 0, h: Math.abs(d.y1 - d.y0) || 0 });
      function handles() {
        if (!float) return [];
        const L = panX + float.x * zoom, T = panY + float.y * zoom, R = L + float.w * zoom, B = T + float.h * zoom;
        return [{ k: 'nw', sx: L, sy: T }, { k: 'ne', sx: R, sy: T }, { k: 'sw', sx: L, sy: B }, { k: 'se', sx: R, sy: B },
          { k: 'n', sx: (L + R) / 2, sy: T }, { k: 's', sx: (L + R) / 2, sy: B }, { k: 'w', sx: L, sy: (T + B) / 2 }, { k: 'e', sx: R, sy: (T + B) / 2 }];
      }
      function refreshSelUI() {
        const has = !!(sel || float);
        $('peCut').disabled = !has; $('peCopy').disabled = !has; $('peDesel').disabled = !has; $('peFillSel').disabled = !sel && !float;
        hint();
      }

      // The pixels under the selection, lifted off the layer so they can be
      // moved and scaled. Nothing is final until it is put down again.
      function liftFloat() {
        if (float) return;
        const L = cur();
        const box = sel ? sel.box : { x: 0, y: 0, w: W, h: H };
        const cv = canvas(box.w, box.h), x = ctx2(cv), mcv = canvas(box.w, box.h), mx = ctx2(mcv);
        if (sel) { mx.drawImage(sel.cv, -box.x, -box.y); } else { mx.fillRect(0, 0, box.w, box.h); }
        x.drawImage(L.cv, -box.x, -box.y);
        x.globalCompositeOperation = 'destination-in'; x.drawImage(mcv, 0, 0); x.globalCompositeOperation = 'source-over';
        // Taken off the layer.
        L.ctx.save(); L.ctx.globalCompositeOperation = 'destination-out';
        if (sel) L.ctx.drawImage(sel.cv, 0, 0); else L.ctx.fillRect(0, 0, W, H);
        L.ctx.restore();
        float = { cv, mcv, x: box.x, y: box.y, w: box.w, h: box.h, smooth: false };
        refreshSelUI(); refreshUndo(); dirty();
      }
      function commitFloat() {
        if (!float) return;
        const f = float, L = cur();
        L.ctx.save(); L.ctx.imageSmoothingEnabled = !!f.smooth;
        L.ctx.drawImage(f.cv, Math.round(f.x), Math.round(f.y), Math.round(f.w), Math.round(f.h)); L.ctx.restore();
        // The selection is wherever the pixels went.
        const m = canvas(W, H), mx = ctx2(m);
        mx.imageSmoothingEnabled = false; mx.drawImage(f.mcv, Math.round(f.x), Math.round(f.y), Math.round(f.w), Math.round(f.h));
        float = null;
        setSelData(f.fromPaste && !f.keepSel ? null : maskFromCanvas(m));
        renderLayers(); dirty(); refreshUndo();
      }
      function placeFloat(src, opt = {}) {
        commitFloat();
        pushUndo();
        let w = src.width, h = src.height;
        // Something bigger than the picture comes in scaled down to fit.
        const s = Math.min(1, W / w, H / h); w = Math.max(1, Math.round(w * s)); h = Math.max(1, Math.round(h * s));
        const cv = canvas(src.width, src.height), x = ctx2(cv); x.drawImage(src, 0, 0);
        const mcv = canvas(src.width, src.height), mx = ctx2(mcv); mx.drawImage(cv, 0, 0);
        const px = opt.x != null ? opt.x : Math.round((W - w) / 2), py = opt.y != null ? opt.y : Math.round((H - h) / 2);
        float = { cv, mcv, x: px, y: py, w, h, smooth: s < 1 || !!opt.smooth, fromPaste: true, keepSel: true };
        setSelData(null);
        setTool('select', true);
        refreshSelUI(); refreshUndo(); dirty();
      }

      // ── painting: every stroke tool draws a MASK, and the mask is laid on ──
      // the layer from a copy of it taken when the stroke began. A stroke at
      // half opacity is half opacity all over, however often it crosses
      // itself; the selection and mirroring are applied to the mask in one
      // place, so every tool honours them.
      const maskCv = canvas(W, H), mk = ctx2(maskCv);
      const tmpCv = canvas(W, H), tk = ctx2(tmpCv);
      const mirCv = canvas(W, H), mrk = ctx2(mirCv);
      let stroke = null;   // { base: ImageData, colour, source, eraser, darken, last, pressure }
      function beginStroke(extra) {
        commitFloat();
        pushUndo();
        mk.clearRect(0, 0, W, H);
        stroke = Object.assign({ base: cur().ctx.getImageData(0, 0, W, H), colour: prim, source: 'colour', seed: Math.random() * 1e9 }, extra);
      }
      // The mask with the mirror copies added.
      function finalMask() {
        if (!O.mirrorX && !O.mirrorY) return maskCv;
        mrk.clearRect(0, 0, W, H); mrk.drawImage(maskCv, 0, 0);
        const flip = (sx, sy) => { mrk.save(); mrk.translate(sx < 0 ? W : 0, sy < 0 ? H : 0); mrk.scale(sx, sy); mrk.drawImage(maskCv, 0, 0); mrk.restore(); };
        if (O.mirrorX) flip(-1, 1);
        if (O.mirrorY) flip(1, -1);
        if (O.mirrorX && O.mirrorY) flip(-1, -1);
        return mirCv;
      }
      let noiseCache = null;
      function noiseFill(c) {
        // The texture brush: the colour with a little random variation per
        // pixel, the same pixels each time it is redrawn during one stroke.
        const key = `${rgb2hex(c)}|${O.noise}|${stroke.seed}`;
        if (noiseCache && noiseCache.key === key) return noiseCache.cv;
        const cv = canvas(W, H), x = ctx2(cv), img = x.createImageData(W, H), d = img.data;
        let s = stroke.seed >>> 0 || 1;
        const rnd = () => { s ^= s << 13; s ^= s >>> 17; s ^= s << 5; return ((s >>> 0) / 4294967296); };
        const amt = O.noise * 2.2;
        for (let i = 0; i < W * H; i++) {
          const j = (rnd() * 2 - 1) * amt;   // one shift for all three keeps it the same hue
          d[i * 4] = clamp(c.r + j, 0, 255); d[i * 4 + 1] = clamp(c.g + j, 0, 255); d[i * 4 + 2] = clamp(c.b + j, 0, 255); d[i * 4 + 3] = 255;
        }
        x.putImageData(img, 0, 0);
        noiseCache = { key, cv };
        return cv;
      }
      function applyStroke() {
        if (!stroke) return;
        const L = cur();
        L.ctx.putImageData(stroke.base, 0, 0);
        const m = finalMask();
        if (stroke.source === 'shade') { shadePixels(L, m); dirty(); return; }
        const passes = stroke.passes || [{ mask: m, colour: stroke.colour, source: stroke.source }];
        for (const p of passes) {
          tk.globalCompositeOperation = 'source-over'; tk.clearRect(0, 0, W, H);
          if (p.source === 'texture') tk.drawImage(noiseFill(p.colour), 0, 0);
          else if (p.source === 'gradient') tk.drawImage(p.gradient, 0, 0);
          else { tk.fillStyle = rgb2hex(p.colour); tk.fillRect(0, 0, W, H); }
          tk.globalCompositeOperation = 'destination-in'; tk.drawImage(p.mask, 0, 0);
          if (sel) tk.drawImage(sel.cv, 0, 0);
          tk.globalCompositeOperation = 'source-over';
          L.ctx.save(); L.ctx.globalAlpha = alpha;
          L.ctx.globalCompositeOperation = stroke.eraser ? 'destination-out' : 'source-over';
          L.ctx.drawImage(tmpCv, 0, 0); L.ctx.restore();
        }
        dirty();
      }
      function shadePixels(L, m) {
        const md = m.getContext('2d').getImageData(0, 0, W, H).data;
        const img = L.ctx.getImageData(0, 0, W, H), d = img.data, amt = O.shadeAmt / 100 * alpha;
        for (let i = 0; i < W * H; i++) {
          const a = md[i * 4 + 3]; if (!a || !d[i * 4 + 3]) continue;
          if (sel && !sel.data[i]) continue;
          const f = amt * a / 255, o = i * 4;
          for (let c = 0; c < 3; c++) d[o + c] = stroke.darken ? d[o + c] * (1 - f) : d[o + c] + (255 - d[o + c]) * f;
        }
        L.ctx.putImageData(img, 0, 0);
      }
      function endStroke() {
        if (!stroke) return;
        applyStroke();
        if (!stroke.eraser && stroke.source !== 'shade') used(stroke.colour);
        stroke = null; renderLayers(); refreshInPic();
      }

      // Stamps, into the mask. Hard ones sit on the cell grid.
      const roundRows = new Map();
      function hardRows(n) {
        // For a round pencil of n cells: how far each row reaches.
        if (roundRows.has(n)) return roundRows.get(n);
        const rows = [], r = n / 2;
        for (let j = 0; j < n; j++) {
          const yc = j + 0.5 - r; let w = 0;
          for (let i = 0; i < n; i++) { const xc = i + 0.5 - r; if (xc * xc + yc * yc <= r * r + 0.25 * (n > 2 ? 1 : 2)) w++; }
          rows.push(w);
        }
        roundRows.set(n, rows); return rows;
      }
      function hardStamp(x, y, n, round) {
        const c = O.cell, cx = Math.floor(x / c), cy = Math.floor(y / c), off = Math.floor((n - 1) / 2);
        const L = (cx - off) * c, T = (cy - off) * c;
        if (!round || n <= 2) { mk.fillRect(L, T, n * c, n * c); return; }
        const rows = hardRows(n);
        rows.forEach((w, j) => { if (w) mk.fillRect(L + Math.floor((n - w) / 2) * c, T + j * c, w * c, c); });
      }
      function softStamp(x, y, d, hard) {
        const r = Math.max(0.5, d / 2);
        if (hard >= 0.99) { mk.beginPath(); mk.arc(x, y, r, 0, Math.PI * 2); mk.fill(); return; }
        const g = mk.createRadialGradient(x, y, r * hard, x, y, r);
        g.addColorStop(0, 'rgba(0,0,0,1)'); g.addColorStop(1, 'rgba(0,0,0,0)');
        mk.fillStyle = g; mk.beginPath(); mk.arc(x, y, r, 0, Math.PI * 2); mk.fill(); mk.fillStyle = '#000';
      }
      function hardLine(a, b, n, round) {
        const c = O.cell;
        let x0 = Math.floor(a[0] / c), y0 = Math.floor(a[1] / c);
        const x1 = Math.floor(b[0] / c), y1 = Math.floor(b[1] / c);
        const dx = Math.abs(x1 - x0), dy = Math.abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1;
        let err = dx - dy;
        for (let guard = 0; guard < 20000; guard++) {
          hardStamp(x0 * c, y0 * c, n, round);
          if (x0 === x1 && y0 === y1) break;
          const e2 = 2 * err;
          if (e2 > -dy) { err -= dy; x0 += sx; }
          if (e2 < dx) { err += dx; y0 += sy; }
        }
      }
      function strokeTo(a, b, pressure) {
        mk.fillStyle = '#000';
        const t = stroke.tool, size = O.sizes[t] || 1;
        const hardTool = t === 'pencil' || t === 'texture' || (t === 'eraser' && !O.eraserSoft);
        if (hardTool) { hardLine(a, b, size, O.shape === 'round'); return; }
        if (t === 'spray') return;      // the spray has its own timer
        const d = size * (pressure || 1), hard = t === 'eraser' ? O.hardness / 100 : O.hardness / 100;
        const dist = Math.hypot(b[0] - a[0], b[1] - a[1]), stepLen = Math.max(0.5, d * 0.15), n = Math.max(1, Math.ceil(dist / stepLen));
        for (let i = (a === b ? 0 : 1); i <= n; i++) softStamp(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n, d, hard);
      }
      let sprayTimer = 0;
      function spray() {
        if (!stroke || !stroke.last) return;
        const r = (O.sizes.spray || 10) / 2, n = Math.max(1, Math.round(O.density / 100 * r * r * 0.25 + 1));
        mk.fillStyle = '#000';
        for (let i = 0; i < n; i++) {
          const ang = Math.random() * Math.PI * 2, rr = Math.sqrt(Math.random()) * r;
          const px = Math.floor(stroke.last[0] + Math.cos(ang) * rr), py = Math.floor(stroke.last[1] + Math.sin(ang) * rr);
          mk.fillRect(Math.floor(px / O.cell) * O.cell, Math.floor(py / O.cell) * O.cell, O.cell, O.cell);
        }
        applyStroke();
      }

      // Shapes: the mask is redrawn from scratch on every move.
      function constrain(s, e) {
        let [x1, y1] = [s.x1, s.y1];
        const dx = x1 - s.x0, dy = y1 - s.y0;
        if (e.shiftKey) {
          if (s.tool === 'line') {
            const ang = Math.round(Math.atan2(dy, dx) / (Math.PI / 4)) * (Math.PI / 4), len = Math.hypot(dx, dy);
            x1 = s.x0 + Math.cos(ang) * len; y1 = s.y0 + Math.sin(ang) * len;
          } else { const m = Math.max(Math.abs(dx), Math.abs(dy)); x1 = s.x0 + Math.sign(dx || 1) * m; y1 = s.y0 + Math.sign(dy || 1) * m; }
        }
        let x0 = s.x0, y0 = s.y0;
        if ((e.ctrlKey || e.metaKey) && s.tool !== 'line') { x0 = s.x0 - (x1 - s.x0); y0 = s.y0 - (y1 - s.y0); }
        return { x0, y0, x1, y1 };
      }
      function drawShapeMasks(s, e) {
        const g = constrain(s, e || {});
        const n = O.sizes[s.tool] || 1, c = O.cell;
        const outline = O.shapeMode !== 'fill', filled = O.shapeMode !== 'outline';
        const fillMask = s.fillMask, fm = s.fm;
        mk.clearRect(0, 0, W, H); fm.clearRect(0, 0, W, H);
        mk.fillStyle = '#000'; fm.fillStyle = '#000';
        if (s.tool === 'line') {
          if (O.smooth) { mk.strokeStyle = '#000'; mk.lineWidth = n; mk.lineCap = 'round'; mk.beginPath(); mk.moveTo(g.x0, g.y0); mk.lineTo(g.x1 + 0.001, g.y1); mk.stroke(); }
          else hardLine([g.x0, g.y0], [g.x1, g.y1], n, O.shape === 'round');
          return { outline: true, filled: false };
        }
        // Snapped to the cell grid, ends included, the way pixel editors do.
        const q = (v) => Math.floor(v / c) * c;
        let L = q(Math.min(g.x0, g.x1)), T = q(Math.min(g.y0, g.y1)), R = q(Math.max(g.x0, g.x1)) + c, B = q(Math.max(g.y0, g.y1)) + c;
        if (O.smooth) { L = Math.min(g.x0, g.x1); T = Math.min(g.y0, g.y1); R = Math.max(g.x0, g.x1); B = Math.max(g.y0, g.y1); }
        const w = R - L, h = B - T, t = n * (O.smooth ? 1 : c);
        if (s.tool === 'rect') {
          if (filled) fm.fillRect(L, T, w, h);
          if (outline) { mk.fillRect(L, T, w, Math.min(t, h)); mk.fillRect(L, B - Math.min(t, h), w, Math.min(t, h)); mk.fillRect(L, T, Math.min(t, w), h); mk.fillRect(R - Math.min(t, w), T, Math.min(t, w), h); }
        } else if (O.smooth) {
          const cx = L + w / 2, cy = T + h / 2;
          if (filled) { fm.beginPath(); fm.ellipse(cx, cy, Math.max(.5, w / 2), Math.max(.5, h / 2), 0, 0, Math.PI * 2); fm.fill(); }
          if (outline) { mk.strokeStyle = '#000'; mk.lineWidth = t; mk.beginPath(); mk.ellipse(cx, cy, Math.max(.5, w / 2 - t / 2), Math.max(.5, h / 2 - t / 2), 0, 0, Math.PI * 2); mk.stroke(); }
        } else {
          // A crisp ellipse, cell by cell: inside the outer one, and for an
          // outline, not inside the inner one.
          const cw = w / c, ch = h / c, rx = cw / 2, ry = ch / 2, irx = rx - n, iry = ry - n;
          for (let j = 0; j < ch; j++) for (let i = 0; i < cw; i++) {
            const dx = i + 0.5 - rx, dy = j + 0.5 - ry;
            const inOuter = (dx * dx) / (rx * rx) + (dy * dy) / (ry * ry) <= 1;
            if (!inOuter) continue;
            const inInner = irx > 0 && iry > 0 && (dx * dx) / (irx * irx) + (dy * dy) / (iry * iry) <= 1;
            if (filled) fm.fillRect(L + i * c, T + j * c, c, c);
            if (outline && !inInner) mk.fillRect(L + i * c, T + j * c, c, c);
          }
        }
        return { outline, filled };
      }
      function applyShape(e) {
        const s = stroke.shape;
        const r = drawShapeMasks(s, e);
        const m = finalMask();
        const passes = [];
        if (r.filled) {
          // The fill goes on with the mirror too.
          let fmCv = s.fillMask;
          if (O.mirrorX || O.mirrorY) { const c2 = canvas(W, H), x2 = ctx2(c2); x2.drawImage(fmCv, 0, 0); const fl = (sx, sy) => { x2.save(); x2.translate(sx < 0 ? W : 0, sy < 0 ? H : 0); x2.scale(sx, sy); x2.drawImage(fmCv, 0, 0); x2.restore(); }; if (O.mirrorX) fl(-1, 1); if (O.mirrorY) fl(1, -1); if (O.mirrorX && O.mirrorY) fl(-1, -1); fmCv = c2; }
          // Outline and fill: the fill is the second colour.
          passes.push({ mask: fmCv, colour: r.outline ? s.colour2 : s.colour, source: 'colour' });
        }
        if (r.outline) passes.push({ mask: m, colour: s.colour, source: 'colour' });
        stroke.passes = passes;
        applyStroke();
      }

      // Gradient: the whole picture (or the selection) from one point to another.
      function applyGradient(a, b, e) {
        if (e && e.shiftKey) { const ang = Math.round(Math.atan2(b[1] - a[1], b[0] - a[0]) / (Math.PI / 4)) * (Math.PI / 4), len = Math.hypot(b[0] - a[0], b[1] - a[1]); b = [a[0] + Math.cos(ang) * len, a[1] + Math.sin(ang) * len]; }
        const gc = stroke.gcv || (stroke.gcv = canvas(W, H)), gx = ctx2(gc);
        gx.clearRect(0, 0, W, H);
        const g = O.gradType === 'radial'
          ? gx.createRadialGradient(a[0], a[1], 0, a[0], a[1], Math.max(1, Math.hypot(b[0] - a[0], b[1] - a[1])))
          : gx.createLinearGradient(a[0], a[1], b[0] + 0.001, b[1]);
        const c1 = stroke.colour, c2 = stroke.colour2;
        g.addColorStop(0, `rgba(${c1.r},${c1.g},${c1.b},1)`);
        g.addColorStop(1, O.gradTo === 'clear' ? `rgba(${c1.r},${c1.g},${c1.b},0)` : `rgba(${c2.r},${c2.g},${c2.b},1)`);
        gx.fillStyle = g; gx.fillRect(0, 0, W, H);
        mk.fillStyle = '#000'; mk.fillRect(0, 0, W, H);
        stroke.passes = [{ mask: maskCv, source: 'gradient', gradient: gc }];
        stroke.line = [a, b];
        applyStroke();
      }

      // Fill: which pixels.
      function regionAt(x, y, source) {
        x = Math.floor(x); y = Math.floor(y);
        if (x < 0 || y < 0 || x >= W || y >= H) return null;
        const d = source.getContext('2d').getImageData(0, 0, W, H).data;
        const at = (y * W + x) * 4, t = [d[at], d[at + 1], d[at + 2], d[at + 3]];
        const tol = (O.tol / 100) * 255, tol2 = tol * tol * 4;
        const same = (i) => {
          // Two fully clear pixels match whatever colour they nominally hold.
          if (t[3] === 0 && d[i + 3] === 0) return true;
          const a = d[i] - t[0], b = d[i + 1] - t[1], c = d[i + 2] - t[2], e = d[i + 3] - t[3];
          return a * a + b * b + c * c + e * e <= tol2 + (O.tol === 0 ? 0 : 1);
        };
        const m = new Uint8Array(W * H);
        if (!O.contiguous) { for (let i = 0; i < W * H; i++) if (same(i * 4)) m[i] = 1; return m; }
        const stack = [x, y];
        while (stack.length) {
          const py = stack.pop(), px = stack.pop();
          let lx = px;
          while (lx >= 0 && !m[py * W + lx] && same((py * W + lx) * 4)) lx--;
          lx++;
          let up = false, down = false;
          for (let cx = lx; cx < W; cx++) {
            const k = py * W + cx;
            if (m[k] || !same(k * 4)) break;
            m[k] = 1;
            if (py > 0) { const u = k - W; if (!m[u] && same(u * 4)) { if (!up) { stack.push(cx, py - 1); up = true; } } else up = false; }
            if (py < H - 1) { const v = k + W; if (!m[v] && same(v * 4)) { if (!down) { stack.push(cx, py + 1); down = true; } } else down = false; }
          }
        }
        return m;
      }
      const sampleSource = () => O.sampleAll ? comp : cur().cv;
      function fillAt(x, y, colour) {
        if (needFlat) { flatten(); needFlat = false; }
        const m = regionAt(x, y, sampleSource()); if (!m) return;
        beginStroke({ tool: 'fill', colour, source: O.fillWith === 'texture' ? 'texture' : 'colour', eraser: O.fillWith === 'eraser' });
        const img = mk.createImageData(W, H);
        for (let i = 0; i < W * H; i++) if (m[i]) img.data[i * 4 + 3] = 255;
        mk.putImageData(img, 0, 0);
        endStroke();
      }
      function pickAt(x, y, second) {
        if (needFlat) { flatten(); needFlat = false; }
        x = Math.floor(x); y = Math.floor(y);
        if (x < 0 || y < 0 || x >= W || y >= H) return false;
        const p = cc.getImageData(x, y, 1, 1).data;
        if (p[3] === 0) return false;
        const c = { r: p[0], g: p[1], b: p[2] };
        if (second) sec = c; else prim = c;
        showColours();
        return true;
      }

      // ── colours ──
      function used(c) {
        const h = rgb2hex(c), i = recent.indexOf(h);
        if (i === 0) return;
        if (i > 0) recent.splice(i, 1);
        recent.unshift(h); recent.length = Math.min(recent.length, 20);
        try { localStorage.setItem(RECENT_KEY, JSON.stringify(recent)); } catch { }
        paintSwatches($('peRecent'), recent);
      }
      function showColours() {
        const p = rgb2hex(prim), s = rgb2hex(sec);
        $('peSwP').firstChild.style.background = p; $('peSwS').firstChild.style.background = s;
        $('peColP').value = p; $('peColS').value = s;
        if (document.activeElement !== $('peHex')) { $('peHex').value = p; $('peHex').classList.remove('bad'); }
        $('peAlphaV').textContent = Math.round(alpha * 100) + '%';
        for (const b of ov.querySelectorAll('.pe-sw button')) b.classList.toggle('cur', b.dataset.c === p);
        redraw();
      }
      function paintSwatches(el, list) {
        el.innerHTML = '';
        for (const c of list) {
          const b = document.createElement('button'); b.style.background = c; b.dataset.c = c; b.title = `${c} — left for the first colour, right for the second`;
          b.onclick = () => { prim = hex2rgb(c); showColours(); };
          b.oncontextmenu = (e) => { e.preventDefault(); sec = hex2rgb(c); showColours(); };
          el.appendChild(b);
        }
        $('peRecentL').style.display = recent.length ? '' : 'none';
      }
      let inPicT = 0;
      function refreshInPic() {
        clearTimeout(inPicT);
        inPicT = setTimeout(() => {
          // The colours the picture is mostly made of, so matching them is a click.
          if (needFlat) { flatten(); needFlat = false; }
          const d = cc.getImageData(0, 0, W, H).data, count = new Map(), stepPx = Math.max(1, Math.floor((W * H) / 65536));
          for (let i = 0; i < W * H; i += stepPx) {
            const o = i * 4; if (d[o + 3] < 128) continue;
            const k = ((d[o] >> 3) << 10) | ((d[o + 1] >> 3) << 5) | (d[o + 2] >> 3);
            const e = count.get(k); if (e) e.n++; else count.set(k, { n: 1, c: rgb2hex({ r: d[o], g: d[o + 1], b: d[o + 2] }) });
          }
          const top = [...count.values()].sort((a, b) => b.n - a.n).slice(0, 20).map(e => e.c);
          paintSwatches($('peInPic'), top);
          showColours();
        }, 250);
      }

      // ── the tool options bar ──
      const optsEl = $('peOpts');
      const edges = () => {
        optsEl.classList.toggle('more-l', optsEl.scrollLeft > 2);
        optsEl.classList.toggle('more-r', optsEl.scrollLeft + optsEl.clientWidth < optsEl.scrollWidth - 2);
      };
      optsEl.addEventListener('scroll', edges);
      new ResizeObserver(edges).observe(optsEl);
      // The wheel scrolls it sideways when there is more than fits.
      optsEl.addEventListener('wheel', (e) => {
        if (optsEl.scrollWidth <= optsEl.clientWidth || Math.abs(e.deltaX) > Math.abs(e.deltaY)) return;
        if (e.target && e.target.type === 'range') return;
        optsEl.scrollLeft += e.deltaY; e.preventDefault();
      }, { passive: false });
      function seg(label, items, get, set, tip) {
        const w = document.createElement('div'); w.className = 'pe-opt'; if (tip) w.title = tip;
        if (label) { const s = document.createElement('span'); s.textContent = label; w.appendChild(s); }
        const g = document.createElement('div'); g.className = 'pe-seg';
        for (const [v, text, icon, t] of items) {
          const b = document.createElement('button'); b.innerHTML = icon ? `<i class="material-icons">${icon}</i>${text ? ' ' + text : ''}` : text; if (t) b.title = t;
          b.classList.toggle('on', get() === v);
          b.onclick = () => { set(v); saveOpts(); for (const x of g.children) x.classList.toggle('on', x === b); redraw(); };
          g.appendChild(b);
        }
        w.appendChild(g); optsEl.appendChild(w);
      }
      function toggle(label, get, set, tip, icon) {
        const b = document.createElement('button'); b.className = 'pe-btn' + (get() ? ' on' : ''); if (tip) b.title = tip;
        b.innerHTML = (icon ? `<i class="material-icons">${icon}</i>` : '') + (label ? `<span>${label}</span>` : '');
        b.onclick = () => { set(!get()); saveOpts(); b.classList.toggle('on', get()); redraw(); };
        optsEl.appendChild(b);
      }
      function slider(label, min, max, get, set, fmt, tip) {
        const w = document.createElement('label'); w.className = 'pe-opt'; if (tip) w.title = tip;
        w.innerHTML = `<span>${label}</span><input type="range" min="${min}" max="${max}"><span class="v"></span>`;
        const r = w.querySelector('input'), v = w.querySelector('.v');
        r.value = get(); v.textContent = fmt ? fmt(get()) : get();
        r.oninput = () => { set(Number(r.value)); v.textContent = fmt ? fmt(get()) : get(); saveOpts(); redraw(); };
        optsEl.appendChild(w);
        return r;
      }
      let sizeSlider = null;
      function renderOpts() {
        optsEl.innerHTML = ''; sizeSlider = null;
        const t = tool;
        if (SIZED.has(t)) sizeSlider = slider('Size', 1, t === 'pencil' || t === 'texture' || SHAPES.has(t) ? 32 : 128, () => O.sizes[t], v => { O.sizes[t] = v; peekSize(); }, v => v + (O.cell > 1 && (t === 'pencil' || t === 'texture') ? '×' + O.cell : 'px'), '[ and ] change it');
        if (t === 'pencil' || t === 'texture' || (t === 'eraser' && !O.eraserSoft) || (t === 'line' && !O.smooth)) {
          seg('', [['round', '', 'circle', 'Round'], ['square', '', 'square', 'Square']], () => O.shape, v => { O.shape = v; });
        }
        if (t === 'pencil' || t === 'texture' || t === 'spray' || t === 'eraser' || SHAPES.has(t)) {
          seg('Pixel', [[1, '1'], [2, '2'], [4, '4'], [8, '8'], [16, '16']], () => O.cell, v => { O.cell = v; renderOpts(); peekSize(); },
            'Paint in cells of this many pixels: blocky strokes for pixel art. The grid follows it.');
        }
        if (t === 'eraser') seg('', [[false, 'Hard'], [true, 'Soft']], () => O.eraserSoft, v => { O.eraserSoft = v; renderOpts(); });
        if (t === 'brush' || t === 'shade' || (t === 'eraser' && O.eraserSoft)) slider('Hardness', 0, 100, () => O.hardness, v => { O.hardness = v; peekSize(); }, v => v + '%');
        if (t === 'texture') slider('Noise', 0, 60, () => O.noise, v => { O.noise = v; noiseCache = null; });
        if (t === 'spray') slider('Density', 1, 100, () => O.density, v => { O.density = v; });
        if (t === 'shade') slider('Strength', 1, 100, () => O.shadeAmt, v => { O.shadeAmt = v; }, v => v + '%', 'Shift darkens instead');
        if (t === 'fill' || (t === 'select' && O.selMode === 'wand')) {
          slider('Tolerance', 0, 100, () => O.tol, v => { O.tol = v; }, v => v + '%', 'How different a colour may be and still count');
          seg('', [[true, 'Connected'], [false, 'Everywhere']], () => O.contiguous, v => { O.contiguous = v; }, 'Only the area you click, or that colour wherever it is');
          seg('', [[false, 'This layer'], [true, 'All layers']], () => O.sampleAll, v => { O.sampleAll = v; }, 'Which layers decide what counts as one area');
        }
        if (t === 'fill') seg('With', [['colour', 'Colour'], ['texture', 'Texture'], ['eraser', 'Clear']], () => O.fillWith, v => { O.fillWith = v; });
        if (SHAPES.has(t) && t !== 'line') seg('', [['outline', 'Outline'], ['fill', 'Filled'], ['both', 'Both', null, 'Outlined in the first colour, filled with the second']], () => O.shapeMode, v => { O.shapeMode = v; });
        if (SHAPES.has(t)) seg('Edges', [[false, 'Crisp'], [true, 'Smooth']], () => O.smooth, v => { O.smooth = v; renderOpts(); });
        if (t === 'gradient') {
          seg('', [['linear', 'Straight', 'trending_flat'], ['radial', 'Round', 'radio_button_checked']], () => O.gradType, v => { O.gradType = v; });
          seg('To', [['second', 'Second colour'], ['clear', 'Clear']], () => O.gradTo, v => { O.gradTo = v; });
        }
        if (t === 'select') {
          seg('', [['rect', '', 'crop_square', 'Rectangle'], ['ellipse', '', 'radio_button_unchecked', 'Ellipse'], ['lasso', '', 'gesture', 'Freehand'], ['wand', '', 'auto_fix_high', 'Magic wand: one colour']],
            () => O.selMode, v => { O.selMode = v; renderOpts(); });
        }
        if (t === 'select' || t === 'move') {
          if (float) toggle('Smooth scaling', () => !!(float && float.smooth), v => { if (float) { float.smooth = v; dirty(); } }, 'Smooth for photos, off for pixel art');
          if (float) { const b = document.createElement('button'); b.className = 'pe-btn'; b.innerHTML = '<i class="material-icons">check</i> Put down'; b.title = 'Enter'; b.onclick = () => { commitFloat(); renderOpts(); }; optsEl.appendChild(b); }
        }
        if (t === 'text') {
          const w = document.createElement('label'); w.className = 'pe-opt'; w.innerHTML = '<span>Font</span>';
          const s = document.createElement('select');
          for (const [v, n] of [['launcher', 'The launcher\'s'], ['sans-serif', 'Sans'], ['serif', 'Serif'], ['monospace', 'Mono'], ['cursive', 'Hand']]) { const o = document.createElement('option'); o.value = v; o.textContent = n; s.appendChild(o); }
          s.value = O.font; s.onchange = () => { O.font = s.value; saveOpts(); styleText(); };
          w.appendChild(s); optsEl.appendChild(w);
          slider('Size', 6, 200, () => O.fontSize, v => { O.fontSize = v; styleText(); }, v => v + 'px');
          toggle('', () => O.bold, v => { O.bold = v; styleText(); }, 'Bold', 'format_bold');
          toggle('Crisp', () => O.crispText, v => { O.crispText = v; }, 'No soft edges: for pixel art');
        }
        if (STROKE.has(t) || SHAPES.has(t) || t === 'fill' || t === 'gradient') {
          toggle('', () => O.mirrorX, v => { O.mirrorX = v; }, 'Mirror left and right', 'swap_horiz');
          toggle('', () => O.mirrorY, v => { O.mirrorY = v; }, 'Mirror top and bottom', 'swap_vert');
        }
        requestAnimationFrame(edges);
        if (!optsEl.children.length) { const s = document.createElement('span'); s.style.opacity = '.6'; s.textContent = TOOLS.find(x => x.id === t).tip; optsEl.appendChild(s); }
      }

      // ── tools ──
      const toolsEl = ov.querySelector('.pe-tools'), toolBtns = {};
      for (const t of TOOLS) {
        const b = document.createElement('button'); b.className = 'pe-tool';
        b.innerHTML = `<i class="material-icons">${t.icon}</i>${t.name}`;
        b.title = `${t.name} (${t.key.toUpperCase()}): ${t.tip}`;
        b.onclick = () => setTool(t.id);
        toolsEl.appendChild(b); toolBtns[t.id] = b;
      }
      function setTool(id, keepFloat) {
        if (id === tool && optsEl.children.length) return;
        if (textBox) commitText();
        if (!keepFloat && id !== 'select' && id !== 'move') commitFloat();
        // The picker remembers what it was picked from, to go back to it.
        if (id === 'picker' && tool !== 'picker') prevTool = tool;
        tool = id;
        for (const [k, b] of Object.entries(toolBtns)) b.classList.toggle('on', k === id);
        stage.style.cursor = id === 'move' ? 'move' : id === 'text' ? 'text' : 'crosshair';
        if (hover) pointerStyle();
        renderOpts(); hint(); redraw();
      }
      function hint() {
        const h = {
          select: float ? 'Drag to move · corners to scale (Shift keeps the shape) · arrows nudge · Enter puts it down' : 'Drag to select · Shift adds · Alt takes away · drag inside to move it · Ctrl+A all',
          move: 'Drag to move the selection, or the whole layer',
          picker: 'Left click: first colour · right click: second · then back to the tool you had',
          text: 'Click where the text goes · Enter puts it in · Shift+Enter for a new line',
        }[tool] || 'Left button: first colour · right: second · Alt picks a colour · Space or middle button to move · wheel zooms · X swaps colours';
        $('peHint').textContent = h;
      }

      // ── the brush outline under the pointer ──
      // The brush under the pointer, as Paint shows it: the very pixels a
      // click would colour, filled in the colour it would put down (the
      // eraser's are shown clear), mirrored with the painting.
      function footprint(t, at) {
        at = at || hover;
        const n = O.sizes[t] || 1;
        const hard = t === 'pencil' || t === 'texture' || (t === 'eraser' && !O.eraserSoft) || (SHAPES.has(t) && !O.smooth);
        if (!hard) return { soft: true, d: n };
        const c = O.cell, off = Math.floor((n - 1) / 2);
        const round = (O.shape === 'round' && t !== 'rect' && t !== 'ellipse') && n > 2;
        const rows = round ? hardRows(n) : Array(n).fill(n);
        // The cells it covers, as a little mask, so its outline is its real shape.
        const L = (Math.floor(at[0] / c) - off) * c, T = (Math.floor(at[1] / c) - off) * c;
        const cells = rows.map(w => { const a = Math.floor((n - w) / 2); return [a, a + w]; });
        return { soft: false, L, T, c, n, cells };
      }
      function footPath(f, mx, my) {
        // In picture pixels; mx/my mirror it.
        const p = new Path2D(), o = new Path2D();
        const X = (x, w) => mx ? W - x - w : x, Y = (y, h) => my ? H - y - h : y;
        const inside = (i, j) => j >= 0 && j < f.n && i >= f.cells[j][0] && i < f.cells[j][1];
        f.cells.forEach(([a, b], j) => { if (b > a) p.rect(X(f.L + a * f.c, (b - a) * f.c), Y(f.T + j * f.c, f.c), (b - a) * f.c, f.c); });
        for (let j = 0; j <= f.n; j++) for (let i = 0; i < f.n; i++) {
          if (inside(i, j) !== inside(i, j - 1)) { const x = X(f.L + i * f.c, f.c), y = Y(f.T + j * f.c, 0); o.moveTo(x, y); o.lineTo(x + f.c, y); }
        }
        for (let i = 0; i <= f.n; i++) for (let j = 0; j < f.n; j++) {
          if (inside(i, j) !== inside(i - 1, j)) { const x = X(f.L + i * f.c, 0), y = Y(f.T + j * f.c, f.c); o.moveTo(x, y); o.lineTo(x, y + f.c); }
        }
        return { fill: p, line: o };
      }
      // Changing the size shows the brush in the middle of the view, at the
      // new size, for a moment -- as Paint does -- since the pointer is on the
      // slider and not over the picture.
      let sizePeek = 0, sizePeekT = 0;
      function peekSize() {
        sizePeek = Date.now() + 900;
        clearTimeout(sizePeekT);
        sizePeekT = setTimeout(redraw, 950);
        redraw();
      }
      function drawCursor() {
        if (pan || pinch || drag || selDraft) return;
        if (stroke && (stroke.shape || stroke.tool === 'gradient')) return;
        const t = altPick ? 'picker' : tool;
        if (!SIZED.has(t)) return;
        let at = hover, peeking = false;
        if (Date.now() < sizePeek) {
          const r = stage.getBoundingClientRect();
          at = [(r.width / 2 - panX) / zoom, (r.height / 2 - panY) / zoom];
          peeking = true;
        }
        if (!at) return;
        const hover0 = hover; hover = at;      // footPath and the circle read it
        try { drawCursorAt(t, peeking); } finally { hover = hover0; }
      }
      function drawCursorAt(t, peeking) {
        const k = dpr(), f = footprint(t);
        const colour = t === 'eraser' ? null : t === 'shade' ? 'rgba(255,255,255,.35)' : rgb2hex(prim);
        const mirrors = [[false, false]];
        if (O.mirrorX && STROKE.has(t)) mirrors.push([true, false]);
        if (O.mirrorY && STROKE.has(t)) mirrors.push([false, true]);
        if (O.mirrorX && O.mirrorY && STROKE.has(t)) mirrors.push([true, true]);
        vc.save();
        vc.setTransform(k * zoom, 0, 0, k * zoom, k * panX, k * panY);
        for (const [mx, my] of mirrors) {
          if (f.soft) {
            const cx = mx ? W - hover[0] : hover[0], cy = my ? H - hover[1] : hover[1], r = Math.max(0.5, f.d / 2);
            vc.beginPath(); vc.arc(cx, cy, r, 0, Math.PI * 2);
            if (colour) { vc.globalAlpha = 0.45 * alpha; vc.fillStyle = colour; vc.fill(); vc.globalAlpha = 1; }
            vc.lineWidth = 1 / zoom; vc.setLineDash([]); vc.strokeStyle = 'rgba(0,0,0,.7)'; vc.stroke();
            vc.setLineDash([3 / zoom, 3 / zoom]); vc.strokeStyle = 'rgba(255,255,255,.95)'; vc.stroke();
          } else {
            const fp = footPath(f, mx, my);
            if (colour) { vc.globalAlpha = 0.85 * alpha; vc.fillStyle = colour; vc.fill(fp.fill); vc.globalAlpha = 1; }
            else { vc.fillStyle = 'rgba(255,255,255,.3)'; vc.fill(fp.fill); }
            vc.lineWidth = 1 / zoom; vc.setLineDash([]); vc.strokeStyle = 'rgba(0,0,0,.75)'; vc.stroke(fp.line);
            vc.setLineDash([2 / zoom, 2 / zoom]); vc.strokeStyle = 'rgba(255,255,255,.95)'; vc.stroke(fp.line);
          }
        }
        vc.restore();
        if (peeking) {
          // Its size, under it.
          const n = O.sizes[t] || 1, hard = !f.soft;
          const label = hard && O.cell > 1 ? `${n} × ${O.cell}px` : `${n}px`;
          const ext = (hard ? n * O.cell : n) * zoom / 2;
          const sx = panX + hover[0] * zoom, sy = panY + hover[1] * zoom + Math.max(10, ext) + 16;
          vc.save(); vc.setTransform(k, 0, 0, k, 0, 0);
          vc.font = 'bold 13px sans-serif'; vc.textAlign = 'center'; vc.textBaseline = 'middle';
          const w = vc.measureText(label).width + 14;
          vc.fillStyle = 'rgba(0,0,0,.65)'; vc.fillRect(sx - w / 2, sy - 11, w, 22);
          vc.fillStyle = '#fff'; vc.fillText(label, sx, sy);
          vc.restore();
        }
      }
      // The system pointer is hidden over the picture once the brush itself is
      // big enough on screen to point with, as in Paint.
      function pointerStyle() {
        if (spaceDown || pan) return;
        const t = altPick ? 'picker' : tool;
        if (!hover || !SIZED.has(t)) { stage.style.cursor = t === 'move' ? 'move' : t === 'text' ? 'text' : 'crosshair'; return; }
        const n = O.sizes[t] || 1, hard = !footprint(t).soft;
        const px = (hard ? n * O.cell : n) * zoom;
        stage.style.cursor = px >= 5 ? 'none' : 'crosshair';
      }

      // ── the pointer ──
      let pan = null, pinch = null, drag = null;
      const pointers = new Map();
      const handleAt = (e) => { const r = stage.getBoundingClientRect(), mx = e.clientX - r.left, my = e.clientY - r.top; return handles().find(h => Math.abs(mx - h.sx) <= 8 && Math.abs(my - h.sy) <= 8); };
      const inFloat = (p) => float && p[0] >= float.x && p[1] >= float.y && p[0] < float.x + float.w && p[1] < float.y + float.h;
      stage.addEventListener('pointerdown', (e) => {
        stage.setPointerCapture(e.pointerId);
        pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
        if (pointers.size === 2) {
          // Two fingers: zoom and move, and whatever the first one started is undone.
          cancelGesture();
          const [a, b] = [...pointers.values()];
          pinch = { d: Math.hypot(a.x - b.x, a.y - b.y), cx: (a.x + b.x) / 2, cy: (a.y + b.y) / 2, zoom, panX, panY };
          return;
        }
        if (pointers.size > 2) return;
        if (textBox) { commitText(); if (tool === 'text') return; }
        if (e.button === 1 || spaceDown) { pan = { x: e.clientX, y: e.clientY, px: panX, py: panY }; stage.style.cursor = 'grabbing'; return; }
        if (e.button !== 0 && e.button !== 2) return;
        const p = toDoc(e), second = e.button === 2;
        // Alt picks a colour from any tool -- except in the select tool, where
        // it takes away from the selection.
        const t = e.altKey && tool !== 'select' ? 'picker' : tool;
        if (t === 'picker') {
          pickAt(p[0], p[1], second);
          // Back to what it was picked for -- unless it was only Alt.
          if (tool === 'picker') setTool(prevTool && prevTool !== 'picker' ? prevTool : 'pencil');
          return;
        }
        const colour = second ? sec : prim, colour2 = second ? prim : sec;
        if (t === 'fill') { fillAt(p[0], p[1], colour); return; }
        if (t === 'text') { startText(e, p); return; }
        if (t === 'select' || t === 'move') {
          const h = handleAt(e);
          if (float && h) { drag = { kind: 'scale', h: h.k, start: p, box: { x: float.x, y: float.y, w: float.w, h: float.h } }; return; }
          if (float && inFloat(p)) { drag = { kind: 'move', start: p, box: { x: float.x, y: float.y } }; return; }
          if (t === 'move' || (sel && selHas(p[0], p[1]) && !e.shiftKey && !e.altKey && O.selMode !== 'wand')) {
            commitFloat(); pushUndo(); liftFloat();
            drag = { kind: 'move', start: p, box: { x: float.x, y: float.y } }; renderOpts(); return;
          }
          commitFloat();
          const how = e.shiftKey ? 'add' : e.altKey ? 'sub' : 'new';
          if (O.selMode === 'wand') {
            if (needFlat) { flatten(); needFlat = false; }
            const m = regionAt(p[0], p[1], sampleSource()); if (m) combineSel(m, how);
            renderOpts(); return;
          }
          selDraft = { mode: O.selMode, how, x0: Math.round(p[0]), y0: Math.round(p[1]), x1: Math.round(p[0]), y1: Math.round(p[1]), pts: [p] };
          redraw(); return;
        }
        if (t === 'gradient') { beginStroke({ tool: t, colour, colour2 }); stroke.from = p; applyGradient(p, p, e); return; }
        if (SHAPES.has(t)) {
          beginStroke({ tool: t, colour });
          const fillMask = canvas(W, H);
          stroke.shape = { tool: t, x0: p[0], y0: p[1], x1: p[0], y1: p[1], colour, colour2, fillMask, fm: ctx2(fillMask) };
          applyShape(e); return;
        }
        if (STROKE.has(t)) {
          beginStroke({ tool: t, colour, eraser: t === 'eraser', source: t === 'texture' ? 'texture' : t === 'shade' ? 'shade' : 'colour', darken: t === 'shade' && (e.shiftKey || second) });
          stroke.last = p;
          const pr = e.pointerType === 'pen' && e.pressure ? clamp(e.pressure, 0.15, 1) : 1;
          strokeTo(p, p, pr);
          if (t === 'spray') { spray(); sprayTimer = setInterval(spray, 35); }
          applyStroke();
        }
      });
      stage.addEventListener('pointermove', (e) => {
        if (pointers.has(e.pointerId)) pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
        if (pinch && pointers.size >= 2) {
          const [a, b] = [...pointers.values()], r = stage.getBoundingClientRect();
          const d = Math.hypot(a.x - b.x, a.y - b.y), cx = (a.x + b.x) / 2, cy = (a.y + b.y) / 2;
          const nz = clamp(pinch.zoom * d / Math.max(1, pinch.d), 0.05, 64);
          const mx = pinch.cx - r.left, my = pinch.cy - r.top;
          userView = true; zoom = nz; panX = mx - (mx - pinch.panX) * nz / pinch.zoom + (cx - pinch.cx); panY = my - (my - pinch.panY) * nz / pinch.zoom + (cy - pinch.cy);
          redraw(); return;
        }
        const p = toDoc(e);
        hover = p;
        pointerStyle();
        $('pePos').textContent = (p[0] >= 0 && p[1] >= 0 && p[0] < W && p[1] < H) ? `${Math.floor(p[0])}, ${Math.floor(p[1])}` : `${W} × ${H}`;
        if (pan) { userView = true; panX = pan.px + e.clientX - pan.x; panY = pan.py + e.clientY - pan.y; redraw(); return; }
        if (drag && float) {
          if (drag.kind === 'move') { float.x = Math.round(drag.box.x + p[0] - drag.start[0]); float.y = Math.round(drag.box.y + p[1] - drag.start[1]); }
          else {
            const b = drag.box, dx = p[0] - drag.start[0], dy = p[1] - drag.start[1], k = drag.h;
            let x = b.x, y = b.y, w = b.w, h = b.h;
            if (k.includes('e')) w = b.w + dx; if (k.includes('w')) { x = b.x + dx; w = b.w - dx; }
            if (k.includes('s')) h = b.h + dy; if (k.includes('n')) { y = b.y + dy; h = b.h - dy; }
            if (e.shiftKey && k.length === 2) {
              // Keep its shape: the larger change wins.
              const s = Math.max(w / b.w, h / b.h); const nw = b.w * s, nh = b.h * s;
              if (k.includes('w')) x = b.x + b.w - nw; if (k.includes('n')) y = b.y + b.h - nh; w = nw; h = nh;
            }
            if (w < 1) { w = 1; } if (h < 1) { h = 1; }
            float.x = Math.round(x); float.y = Math.round(y); float.w = Math.round(w); float.h = Math.round(h);
          }
          dirty(); return;
        }
        if (selDraft) {
          if (selDraft.mode === 'lasso') { const l = selDraft.pts[selDraft.pts.length - 1]; if (Math.hypot(p[0] - l[0], p[1] - l[1]) >= 0.5) selDraft.pts.push(p); }
          else {
            let x1 = Math.round(p[0]), y1 = Math.round(p[1]);
            if (e.shiftKey && selDraft.how === 'new') { const m = Math.max(Math.abs(x1 - selDraft.x0), Math.abs(y1 - selDraft.y0)); x1 = selDraft.x0 + Math.sign(x1 - selDraft.x0 || 1) * m; y1 = selDraft.y0 + Math.sign(y1 - selDraft.y0 || 1) * m; }
            selDraft.x1 = clamp(x1, 0, W); selDraft.y1 = clamp(y1, 0, H);
          }
          redraw(); return;
        }
        if (stroke) {
          if (stroke.shape) { stroke.shape.x1 = p[0]; stroke.shape.y1 = p[1]; applyShape(e); return; }
          if (stroke.tool === 'gradient') { applyGradient(stroke.from, p, e); return; }
          if (stroke.tool === 'fill') return;
          const pr = e.pointerType === 'pen' && e.pressure ? clamp(e.pressure, 0.15, 1) : 1;
          // Every coalesced point, so a quick stroke stays a smooth one.
          const pts = (e.getCoalescedEvents ? e.getCoalescedEvents() : []).map(toDoc);
          if (!pts.length) pts.push(p);
          for (const q of pts) { strokeTo(stroke.last, q, pr); stroke.last = q; }
          scheduleApply();
          return;
        }
        redraw();
      });
      let applyRaf = 0;
      const scheduleApply = () => { if (!applyRaf) applyRaf = requestAnimationFrame(() => { applyRaf = 0; applyStroke(); }); };
      function finishSelDraft() {
        const d = selDraft; selDraft = null;
        const c = canvas(W, H), x = ctx2(c); x.fillStyle = '#000';
        if (d.mode === 'lasso') {
          if (d.pts.length < 3) { if (d.how === 'new') setSelData(null); return; }
          x.beginPath(); x.moveTo(d.pts[0][0], d.pts[0][1]); for (const q of d.pts) x.lineTo(q[0], q[1]); x.closePath(); x.fill();
        } else {
          const b = draftBox(d);
          if (b.w < 1 || b.h < 1) { if (d.how === 'new') setSelData(null); return; }
          if (d.mode === 'rect') x.fillRect(b.x, b.y, b.w, b.h);
          else { x.beginPath(); x.ellipse(b.x + b.w / 2, b.y + b.h / 2, b.w / 2, b.h / 2, 0, 0, Math.PI * 2); x.fill(); }
        }
        combineSel(maskFromCanvas(c), d.how);
      }
      const end = (e) => {
        pointers.delete(e.pointerId);
        if (pinch) { if (pointers.size < 2) pinch = null; return; }
        clearInterval(sprayTimer); sprayTimer = 0;
        if (pan) { pan = null; stage.style.cursor = spaceDown ? 'grab' : (tool === 'move' ? 'move' : 'crosshair'); }
        if (drag) { drag = null; dirty(); }
        if (selDraft) finishSelDraft();
        if (stroke) { if (applyRaf) { cancelAnimationFrame(applyRaf); applyRaf = 0; } endStroke(); }
      };
      function cancelGesture() {
        clearInterval(sprayTimer); sprayTimer = 0;
        if (stroke) { cur().ctx.putImageData(stroke.base, 0, 0); stroke = null; undoS.pop(); refreshUndo(); dirty(); }
        selDraft = null; drag = null; pan = null;
      }
      stage.addEventListener('pointerup', end);
      stage.addEventListener('pointercancel', end);
      stage.addEventListener('pointerleave', () => { hover = null; redraw(); });
      stage.addEventListener('contextmenu', (e) => e.preventDefault());
      stage.addEventListener('wheel', (e) => {
        e.preventDefault();
        const r = stage.getBoundingClientRect();
        if (e.ctrlKey || !e.shiftKey) zoomAt(zoom * Math.pow(1.0018, -e.deltaY), e.clientX - r.left, e.clientY - r.top);
        else { userView = true; panX -= e.deltaY; redraw(); }
      }, { passive: false });

      // ── text ──
      let textBox = null;
      const fontFamily = () => O.font === 'launcher' ? (getComputedStyle(document.body).fontFamily || 'sans-serif') : O.font;
      function styleText() {
        if (!textBox) return;
        textBox.el.style.font = `${O.bold ? 'bold ' : ''}${O.fontSize * zoom}px ${fontFamily()}`;
        textBox.el.style.color = rgb2hex(textBox.colour);
        textBox.el.style.left = (panX + textBox.p[0] * zoom) + 'px'; textBox.el.style.top = (panY + textBox.p[1] * zoom) + 'px';
        fitText();
      }
      function fitText() { const el = textBox.el; el.style.width = '10px'; el.style.height = '10px'; el.style.width = (el.scrollWidth + 8) + 'px'; el.style.height = (el.scrollHeight + 2) + 'px'; }
      function startText(e, p) {
        const el = document.createElement('textarea'); el.className = 'pe-text'; el.spellcheck = false; el.rows = 1;
        stage.appendChild(el);
        textBox = { el, p: [Math.round(p[0]), Math.round(p[1])], colour: e.button === 2 ? sec : prim };
        styleText();
        el.addEventListener('input', fitText);
        el.addEventListener('keydown', (k) => {
          k.stopPropagation();
          if (k.key === 'Enter' && !k.shiftKey) { k.preventDefault(); commitText(); }
          if (k.key === 'Escape') { k.preventDefault(); el.remove(); textBox = null; }
        });
        setTimeout(() => el.focus(), 0);
      }
      function commitText() {
        const tb = textBox; textBox = null; if (!tb) return;
        const text = tb.el.value; tb.el.remove();
        if (!text.trim()) return;
        // Drawn at its own size and handed over as a lifted selection, so it
        // can be moved and scaled before it is put down.
        const font = `${O.bold ? 'bold ' : ''}${O.fontSize}px ${fontFamily()}`;
        const lines = text.split('\n'), lh = Math.round(O.fontSize * 1.15);
        const m = ctx2(canvas(1, 1)); m.font = font;
        const w = Math.ceil(Math.max(...lines.map(l => m.measureText(l).width))) + 4, h = lh * lines.length + 4;
        const c = canvas(w, h), x = ctx2(c);
        x.font = font; x.textBaseline = 'top'; x.fillStyle = rgb2hex(tb.colour); x.globalAlpha = alpha;
        lines.forEach((l, i) => x.fillText(l, 2, 2 + i * lh));
        if (O.crispText) {
          const img = x.getImageData(0, 0, w, h);
          for (let i = 3; i < img.data.length; i += 4) img.data[i] = img.data[i] >= 110 * alpha ? Math.round(255 * alpha) : 0;
          x.putImageData(img, 0, 0);
        }
        used(tb.colour);
        placeFloat(c, { x: tb.p[0] - 2, y: tb.p[1] - 2 });
        float.smooth = !O.crispText;
        float.keepSel = false;
        renderOpts();
      }

      // ── copy and paste ──
      let clip = null;
      function selectionImage() {
        if (float) {
          const c = canvas(Math.max(1, float.w), Math.max(1, float.h)), x = ctx2(c); x.imageSmoothingEnabled = !!float.smooth; x.drawImage(float.cv, 0, 0, float.w, float.h);
          return { c, x: float.x, y: float.y };
        }
        if (!sel) return null;
        const b = sel.box, c = canvas(b.w, b.h), x = ctx2(c);
        x.drawImage(cur().cv, -b.x, -b.y); x.globalCompositeOperation = 'destination-in'; x.drawImage(sel.cv, -b.x, -b.y);
        return { c, x: b.x, y: b.y };
      }
      function copy() {
        const s = selectionImage(); if (!s) return false;
        clip = s;
        // Also onto the system clipboard, where that is allowed.
        try { s.c.toBlob(b => { try { navigator.clipboard.write([new ClipboardItem({ 'image/png': b })]).catch(() => { }); } catch { } }); } catch { }
        return true;
      }
      function deleteSel() {
        if (float) { pushUndo(); float = null; setSelData(null); dirty(); refreshUndo(); renderOpts(); return; }
        pushUndo();
        const L = cur(); L.ctx.save(); L.ctx.globalCompositeOperation = 'destination-out';
        if (sel) L.ctx.drawImage(sel.cv, 0, 0); else L.ctx.fillRect(0, 0, W, H);
        L.ctx.restore(); renderLayers(); dirty();
      }
      function cut() { if (copy()) deleteSel(); }
      function paste() {
        if (clip) { placeFloat(clip.c, { x: clip.x, y: clip.y }); renderOpts(); return; }
        pasteSystem();
      }
      async function pasteSystem() {
        try {
          const items = await navigator.clipboard.read();
          for (const it of items) {
            const type = it.types.find(t => t.startsWith('image/'));
            if (type) { const b = await it.getType(type); await pasteBlob(b); return; }
          }
        } catch { }
      }
      async function pasteBlob(b) {
        const url = URL.createObjectURL(b);
        try { const im2 = await loadImage(url); placeFloat(im2, { smooth: true }); renderOpts(); } catch { } finally { URL.revokeObjectURL(url); }
      }
      const onPaste = (e) => {
        if (!ov.isConnected || (e.target && /INPUT|TEXTAREA/.test(e.target.tagName))) return;
        const f = [...(e.clipboardData && e.clipboardData.items || [])].find(i => i.type.startsWith('image/'));
        if (f) { e.preventDefault(); pasteBlob(f.getAsFile()); }
        else if (clip) { e.preventDefault(); paste(); }
      };
      document.addEventListener('paste', onPaste, true);
      // A picture dropped on the editor comes in the same way.
      stage.addEventListener('dragover', (e) => e.preventDefault());
      stage.addEventListener('drop', (e) => { e.preventDefault(); const f = [...(e.dataTransfer.files || [])].find(x => x.type.startsWith('image/')); if (f) pasteBlob(f); });

      // ── layers ──
      function renderLayers() {
        const wrap = $('peLayers'); wrap.innerHTML = '';
        for (let i = layers.length - 1; i >= 0; i--) {
          const l = layers[i], row = document.createElement('div');
          row.className = 'pe-layer' + (i === active ? ' on' : '') + (l.visible ? '' : ' off');
          const th = canvas(64, 64), tx = th.getContext('2d'); tx.imageSmoothingEnabled = false; tx.drawImage(l.cv, 0, 0, 64, 64);
          const nm = document.createElement('span'); nm.className = 'nm'; nm.textContent = l.name; nm.title = 'Double-click to rename';
          const eye = document.createElement('button'); eye.className = 'eye'; eye.title = l.visible ? 'Hide' : 'Show';
          eye.innerHTML = `<i class="material-icons">${l.visible ? 'visibility' : 'visibility_off'}</i>`;
          eye.onclick = (e) => { e.stopPropagation(); pushUndo(); l.visible = !l.visible; renderLayers(); dirty(); };
          row.onclick = () => { if (i === active) return; commitFloat(); active = i; renderLayers(); };
          nm.ondblclick = (e) => {
            e.stopPropagation();
            const inp = document.createElement('input'); inp.value = l.name; inp.className = 'pe-hex'; inp.style.width = '100%';
            nm.replaceWith(inp); inp.focus(); inp.select();
            const done2 = (ok) => { if (ok && inp.value.trim() && inp.value.trim() !== l.name) { pushUndo(); l.name = inp.value.trim(); } renderLayers(); };
            inp.onkeydown = (k) => { k.stopPropagation(); if (k.key === 'Enter') done2(true); if (k.key === 'Escape') done2(false); };
            inp.onblur = () => done2(true);
          };
          row.append(th, nm, eye); wrap.appendChild(row);
        }
        const l = cur();
        $('peLOp').value = Math.round(l.opacity * 100); $('peLOpV').textContent = Math.round(l.opacity * 100) + '%';
        $('peLDel').disabled = layers.length < 2; $('peLMerge').disabled = active === 0;
        $('peLUp').disabled = active >= layers.length - 1; $('peLDown').disabled = active === 0;
      }
      let lopDrag = false;
      $('peLOp').oninput = (e) => { if (!lopDrag) { lopDrag = true; pushUndo(); } cur().opacity = Number(e.target.value) / 100; $('peLOpV').textContent = e.target.value + '%'; dirty(); };
      $('peLOp').onchange = () => { lopDrag = false; renderLayers(); };
      // Named after the next free number, not an internal counter that undo also moves on.
      const nextName = () => { let n = layers.length + 1; while (layers.some(l => l.name === `Layer ${n}`)) n++; return `Layer ${n}`; };
      $('peLAdd').onclick = () => { commitFloat(); pushUndo(); layers.splice(active + 1, 0, makeLayer(nextName())); active++; renderLayers(); dirty(); };
      $('peLDup').onclick = () => { commitFloat(); pushUndo(); const s = cur(), c = makeLayer(s.name + ' copy'); c.ctx.drawImage(s.cv, 0, 0); c.opacity = s.opacity; layers.splice(active + 1, 0, c); active++; renderLayers(); dirty(); };
      $('peLDel').onclick = () => { if (layers.length < 2) return; commitFloat(); pushUndo(); layers.splice(active, 1); active = clamp(active, 0, layers.length - 1); renderLayers(); dirty(); };
      const moveLayer = (d) => { const to = active + d; if (to < 0 || to >= layers.length) return; commitFloat(); pushUndo(); const [l] = layers.splice(active, 1); layers.splice(to, 0, l); active = to; renderLayers(); dirty(); };
      $('peLUp').onclick = () => moveLayer(1); $('peLDown').onclick = () => moveLayer(-1);
      $('peLMerge').onclick = () => {
        if (active === 0) return; commitFloat(); pushUndo();
        const top = cur(), below = layers[active - 1];
        if (top.visible) { below.ctx.save(); below.ctx.globalAlpha = top.opacity; below.ctx.drawImage(top.cv, 0, 0); below.ctx.restore(); }
        layers.splice(active, 1); active--; renderLayers(); dirty();
      };

      // ── picture actions ──
      function transformLayerOrFloat(fn, wholePicture) {
        if (float || sel) {
          if (!float) { pushUndo(); liftFloat(); }
          const f = float, nc = fn(f.cv), nm = fn(f.mcv);
          const cx = f.x + f.w / 2, cy = f.y + f.h / 2, swap = nc.width !== f.cv.width;
          const nw = swap ? f.h : f.w, nh = swap ? f.w : f.h;
          Object.assign(f, { cv: nc, mcv: nm, w: nw, h: nh, x: Math.round(cx - nw / 2), y: Math.round(cy - nh / 2) });
          setTool('select', true); dirty(); return;
        }
        pushUndo();
        for (const l of (wholePicture ? layers : [cur()])) { const n = fn(l.cv); l.ctx.clearRect(0, 0, W, H); l.ctx.drawImage(n, 0, 0, W, H); }
        renderLayers(); dirty();
      }
      const flipC = (h) => (c) => { const n = canvas(c.width, c.height), x = ctx2(n); x.translate(h ? c.width : 0, h ? 0 : c.height); x.scale(h ? -1 : 1, h ? 1 : -1); x.drawImage(c, 0, 0); return n; };
      const rotC = (cw) => (c) => { const n = canvas(c.height, c.width), x = ctx2(n); x.translate(cw ? c.height : 0, cw ? 0 : c.width); x.rotate((cw ? 1 : -1) * Math.PI / 2); x.drawImage(c, 0, 0); return n; };
      $('peFlipH').onclick = () => transformLayerOrFloat(flipC(true));
      $('peFlipV').onclick = () => transformLayerOrFloat(flipC(false));
      $('peRotL').onclick = () => { if (!sel && !float && W !== H) return; transformLayerOrFloat(rotC(false), true); };
      $('peRotR').onclick = () => { if (!sel && !float && W !== H) return; transformLayerOrFloat(rotC(true), true); };
      $('peClear').onclick = () => deleteSel();
      $('peFillSel').onclick = () => fillSelection(prim);
      function fillSelection(colour) {
        if (!sel && !float) return;
        commitFloat();
        beginStroke({ tool: 'fill', colour });
        mk.fillStyle = '#000'; mk.fillRect(0, 0, W, H);
        endStroke();
      }
      $('peAddImg').onclick = async () => {
        let url = null;
        if (ipc) { try { const r = await ipc.invoke('pick-image', { title: 'Choose a picture to add' }); if (r && r.dataUrl) url = r.dataUrl; else if (r && (r.canceled || r.error)) return; } catch { } }
        if (!url) {
          url = await new Promise((res) => {
            const inp = document.createElement('input'); inp.type = 'file'; inp.accept = 'image/*';
            inp.onchange = () => { const f = inp.files && inp.files[0]; if (!f) return res(null); const r = new FileReader(); r.onload = () => res(r.result); r.onerror = () => res(null); r.readAsDataURL(f); };
            inp.click();
          });
        }
        if (!url) return;
        try { const im2 = await loadImage(url); placeFloat(im2, { smooth: Math.max(im2.width, im2.height) > W }); renderOpts(); } catch { }
      };

      // A small dialog inside the editor.
      function dialog(title, html) {
        const d = document.createElement('div'); d.className = 'pe-dlg-ov';
        d.innerHTML = `<div class="pe-dlg"><h3></h3>${html}<div class="btns"><button class="pe-btn" data-x="0">Cancel</button><button class="pe-btn pe-primary" data-x="1">Apply</button></div></div>`;
        d.querySelector('h3').textContent = title;
        card.appendChild(d);
        return d;
      }
      // Hue, saturation, brightness, contrast, tint, invert -- previewed live.
      $('peAdjust').onclick = () => {
        commitFloat();
        const L = cur(), before = L.ctx.getImageData(0, 0, W, H);
        const rows = [['Hue', 'h', -180, 180, '°'], ['Saturation', 's', -100, 100, ''], ['Brightness', 'l', -100, 100, ''], ['Contrast', 'c', -100, 100, ''], ['Tint', 'ta', 0, 100, '%']];
        const d = dialog(sel ? 'Adjust the selection\'s colours' : 'Adjust the layer\'s colours',
          rows.map(([n, k, a, b, u]) => `<div class="pe-row"><label>${n}</label>${k === 'ta' ? '<input type="color" data-k="tc" value="' + rgb2hex(prim) + '" style="width:30px;height:24px;padding:0;border:none;background:none;">' : ''}<input type="range" data-k="${k}" min="${a}" max="${b}" value="0"><input type="number" data-n="${k}" min="${a}" max="${b}" value="0"><span>${u}</span></div>`).join('')
          + '<label class="pe-row"><input type="checkbox" data-k="inv"> Invert</label>');
        const q = (k) => d.querySelector(`[data-k="${k}"]`);
        const read = () => ({ h: +q('h').value, s: +q('s').value, l: +q('l').value, c: +q('c').value, ta: +q('ta').value, tc: hex2rgb(q('tc').value), inv: q('inv').checked });
        const run = () => {
          const o = read(), img = new ImageData(new Uint8ClampedArray(before.data), W, H), px = img.data;
          const cf = (259 * (o.c * 2.55 + 255)) / (255 * (259 - o.c * 2.55));
          for (let i = 0; i < W * H; i++) {
            if (sel && !sel.data[i]) continue;
            const j = i * 4; if (!px[j + 3]) continue;
            let r = px[j], g = px[j + 1], b = px[j + 2];
            if (o.inv) { r = 255 - r; g = 255 - g; b = 255 - b; }
            if (o.h || o.s || o.l) { let [hh, ss, ll] = rgbToHsl(r, g, b); hh += o.h; ss = clamp(ss + o.s / 100, 0, 1); ll = clamp(ll + o.l / 200, 0, 1); [r, g, b] = hslToRgb(hh, ss, ll); }
            if (o.c) { r = cf * (r - 128) + 128; g = cf * (g - 128) + 128; b = cf * (b - 128) + 128; }
            if (o.ta) { const t = o.ta / 100; r += (o.tc.r - r) * t; g += (o.tc.g - g) * t; b += (o.tc.b - b) * t; }
            px[j] = clamp(r, 0, 255); px[j + 1] = clamp(g, 0, 255); px[j + 2] = clamp(b, 0, 255);
          }
          L.ctx.putImageData(img, 0, 0); dirty();
        };
        for (const r of d.querySelectorAll('input[type=range]')) { const n = d.querySelector(`[data-n="${r.dataset.k}"]`); r.oninput = () => { n.value = r.value; run(); }; n.oninput = () => { if (n.value === '' || n.value === '-') return; r.value = clamp(+n.value, +r.min, +r.max); run(); }; }
        q('tc').oninput = run; q('inv').onchange = run;
        d.onclick = (e) => {
          const x = e.target.closest('[data-x]'); if (!x && e.target !== d) return;
          L.ctx.putImageData(before, 0, 0);
          if (x && x.dataset.x === '1') { pushUndo(); run(); renderLayers(); refreshInPic(); }
          d.remove(); dirty();
        };
      };
      // An outline around everything drawn on the layer.
      $('peOutline').onclick = () => {
        commitFloat();
        const L = cur(), before = L.ctx.getImageData(0, 0, W, H);
        const d = dialog('Outline', `<div class="pe-row"><label>Colour</label><input type="color" data-k="c" value="${rgb2hex(prim)}" style="width:40px;height:26px;padding:0;border:none;background:none;"></div>
          <div class="pe-row"><label>Width</label><input type="range" data-k="w" min="1" max="16" value="${Math.max(1, Math.round(W / 128))}"><span data-v></span></div>
          <div class="pe-row"><label>Corners</label><div class="pe-seg"><button class="on" data-r="1">Round</button><button data-r="0">Square</button></div></div>
          <div class="pe-row"><label>Where</label><div class="pe-seg"><button class="on" data-o="1">Outside</button><button data-o="0">Inside</button></div></div>`);
        let round = true, outside = true;
        const run = () => {
          L.ctx.putImageData(before, 0, 0);
          const w = +d.querySelector('[data-k="w"]').value; d.querySelector('[data-v]').textContent = w + 'px';
          const col = d.querySelector('[data-k="c"]').value;
          const sil = canvas(W, H), sx = ctx2(sil); sx.drawImage(L.cv, 0, 0); sx.globalCompositeOperation = 'source-in'; sx.fillStyle = col; sx.fillRect(0, 0, W, H);
          const ring = canvas(W, H), rx = ctx2(ring);
          if (outside) {
            for (let dy = -w; dy <= w; dy++) for (let dx = -w; dx <= w; dx++) { if (round && dx * dx + dy * dy > w * w + w * 0.6) continue; rx.drawImage(sil, dx, dy); }
            if (sel) { rx.globalCompositeOperation = 'destination-in'; rx.drawImage(sel.cv, 0, 0); }
            L.ctx.save(); L.ctx.globalCompositeOperation = 'destination-over'; L.ctx.drawImage(ring, 0, 0); L.ctx.restore();
          } else {
            // Inside: where the shape, moved a little, no longer covers it.
            const inv = canvas(W, H), ix = ctx2(inv); ix.fillStyle = '#000'; ix.fillRect(0, 0, W, H); ix.globalCompositeOperation = 'destination-out'; ix.drawImage(L.cv, 0, 0);
            const grow = canvas(W, H), gx = ctx2(grow);
            for (let dy = -w; dy <= w; dy++) for (let dx = -w; dx <= w; dx++) { if (round && dx * dx + dy * dy > w * w + w * 0.6) continue; gx.drawImage(inv, dx, dy); }
            const ins = canvas(W, H), nx = ctx2(ins); nx.drawImage(sil, 0, 0); nx.globalCompositeOperation = 'destination-in'; nx.drawImage(grow, 0, 0);
            if (sel) { nx.drawImage(sel.cv, 0, 0); }
            L.ctx.drawImage(ins, 0, 0);
          }
          dirty();
        };
        d.querySelector('[data-k="w"]').oninput = run; d.querySelector('[data-k="c"]').oninput = run;
        for (const b of d.querySelectorAll('[data-r]')) b.onclick = (e) => { e.stopPropagation(); round = b.dataset.r === '1'; for (const x of d.querySelectorAll('[data-r]')) x.classList.toggle('on', x === b); run(); };
        for (const b of d.querySelectorAll('[data-o]')) b.onclick = (e) => { e.stopPropagation(); outside = b.dataset.o === '1'; for (const x of d.querySelectorAll('[data-o]')) x.classList.toggle('on', x === b); run(); };
        d.onclick = (e) => {
          const x = e.target.closest('[data-x]'); if (!x && e.target !== d) return;
          if (x && x.dataset.x === '1') { const after = L.ctx.getImageData(0, 0, W, H); L.ctx.putImageData(before, 0, 0); pushUndo(); L.ctx.putImageData(after, 0, 0); renderLayers(); refreshInPic(); }
          else L.ctx.putImageData(before, 0, 0);
          d.remove(); dirty();
        };
        run();
      };

      // ── colour controls ──
      $('peSwP').onclick = () => $('peColP').click();
      $('peSwS').onclick = () => $('peColS').click();
      $('peColP').oninput = (e) => { prim = hex2rgb(e.target.value); showColours(); };
      $('peColS').oninput = (e) => { sec = hex2rgb(e.target.value); showColours(); };
      const swap = () => { [prim, sec] = [sec, prim]; showColours(); };
      $('peSwap').onclick = swap;
      $('peHex').oninput = (e) => { const c = parseHex(e.target.value); e.target.classList.toggle('bad', !c); if (c) { prim = c; showColours(); } };
      $('peHex').onblur = () => showColours();
      $('peHex').onkeydown = (e) => { e.stopPropagation(); if (e.key === 'Enter' || e.key === 'Escape') e.target.blur(); };
      $('peAlpha').oninput = (e) => { alpha = Number(e.target.value) / 100; showColours(); };
      paintSwatches($('pePal'), PALETTE);
      paintSwatches($('peRecent'), recent);

      // ── the head and the zoom bar ──
      $('peUndo').onclick = undo; $('peRedo').onclick = redo;
      $('peCut').onclick = cut; $('peCopy').onclick = () => { copy(); };
      $('pePaste').onclick = paste;
      $('peSelAll').onclick = () => { commitFloat(); setSelData(new Uint8Array(W * H).fill(1)); setTool('select'); };
      $('peDesel').onclick = () => { commitFloat(); setSelData(null); renderOpts(); };
      $('peZIn').onclick = () => { const r = stage.getBoundingClientRect(); zoomAt(zoom * 1.5, r.width / 2, r.height / 2); };
      $('peZOut').onclick = () => { const r = stage.getBoundingClientRect(); zoomAt(zoom / 1.5, r.width / 2, r.height / 2); };
      $('peFit').onclick = () => { userView = false; fit(); };
      $('peGrid').classList.toggle('on', O.grid);
      $('peGrid').onclick = () => { O.grid = !O.grid; saveOpts(); $('peGrid').classList.toggle('on', O.grid); redraw(); };
      $('peSideT').onclick = () => $('peSide').classList.toggle('closed');
      if (window.matchMedia && window.matchMedia('(max-width: 820px)').matches) $('peSide').classList.add('closed');

      // ── keys ──
      const busy = () => !!(stroke || drag || selDraft || card.querySelector('.pe-dlg-ov'));
      const onKey = (e) => {
        if (!ov.isConnected) return;
        const typing = e.target && /INPUT|TEXTAREA|SELECT/.test(e.target.tagName) && !['range', 'checkbox', 'color'].includes(e.target.type);
        if (e.type === 'keyup') {
          if (e.code === 'Space') { spaceDown = false; stage.style.cursor = tool === 'move' ? 'move' : 'crosshair'; }
          if (e.key === 'Alt') { altPick = false; redraw(); }
          return;
        }
        if (typing) return;
        if (card.querySelector('.pe-dlg-ov')) { if (e.key === 'Escape') { const c = card.querySelector('.pe-dlg-ov [data-x="0"]'); if (c) c.click(); } return; }
        const k = e.key.toLowerCase(), mod = e.ctrlKey || e.metaKey;
        const stop = () => { e.preventDefault(); e.stopPropagation(); };
        if (mod && k === 'z') { stop(); if (e.shiftKey) redo(); else undo(); return; }
        if (mod && k === 'y') { stop(); redo(); return; }
        if (mod && k === 'a') { stop(); $('peSelAll').click(); return; }
        if (mod && k === 'd') { stop(); $('peDesel').click(); return; }
        if (mod && k === 'c') { stop(); copy(); return; }
        if (mod && k === 'x') { stop(); cut(); return; }
        if (mod && k === 'v') { if (!clip) return; stop(); paste(); return; }   // the paste event brings outside pictures
        if (mod) return;
        if (e.code === 'Space') { spaceDown = true; stage.style.cursor = 'grab'; stop(); return; }
        if (e.key === 'Alt') { altPick = true; e.preventDefault(); redraw(); return; }
        if (k === 'escape') { stop(); if (float && float.fromPaste && !float.keepSel) { float = null; dirty(); } else commitFloat(); setSelData(null); renderOpts(); return; }
        if (k === 'enter') { if (float) { stop(); commitFloat(); renderOpts(); } return; }
        if (k === 'delete' || k === 'backspace') { stop(); if (e.shiftKey) fillSelection(prim); else if (sel || float) deleteSel(); return; }
        if (float && k.startsWith('arrow')) {
          stop(); const n = e.shiftKey ? 10 : 1;
          if (k === 'arrowleft') float.x -= n; if (k === 'arrowright') float.x += n; if (k === 'arrowup') float.y -= n; if (k === 'arrowdown') float.y += n;
          dirty(); return;
        }
        if (k === '[' || k === ']') {
          if (!SIZED.has(tool)) return;
          stop(); const v = O.sizes[tool], d = v < 10 ? 1 : v < 40 ? 2 : 5;
          O.sizes[tool] = clamp(v + (k === ']' ? d : -d), 1, sizeSlider ? +sizeSlider.max : 128); saveOpts(); renderOpts();
          if (hover) redraw(); else peekSize();       // over the picture the brush under the pointer already shows it
          return;
        }
        if (k === 'x') { stop(); swap(); return; }
        if (k === '+' || k === '=') { stop(); $('peZIn').click(); return; }
        if (k === '-') { stop(); $('peZOut').click(); return; }
        if (k === '0') { stop(); userView = false; fit(); return; }
        if (k === '1') { stop(); const r = stage.getBoundingClientRect(); zoomAt(1, r.width / 2, r.height / 2); return; }
        const t = TOOLS.find(x => x.key === k);
        if (t && !e.altKey) { stop(); setTool(t.id); }
      };
      document.addEventListener('keydown', onKey, true);
      document.addEventListener('keyup', onKey, true);
      const onBlur = () => { spaceDown = false; altPick = false; };
      window.addEventListener('blur', onBlur);
      const ro = new ResizeObserver(() => { sizeView(); if (!userView) fit(); else redraw(); });
      ro.observe(stage);

      function finish(v) {
        document.removeEventListener('keydown', onKey, true);
        document.removeEventListener('keyup', onKey, true);
        document.removeEventListener('paste', onPaste, true);
        window.removeEventListener('blur', onBlur);
        clearInterval(sprayTimer);
        ro.disconnect();
        ov.remove();
        done(v);
      }
      function askClose() {
        if (!changed) { finish(null); return; }
        const d = document.createElement('div'); d.className = 'pe-dlg-ov';
        d.innerHTML = `<div class="pe-dlg"><h3>Throw away your changes?</h3><div style="opacity:.8">What you drew here will not be kept.</div>
          <div class="btns"><button class="pe-btn" data-x="0">Keep editing</button><button class="pe-btn pe-primary" data-x="1">Throw away</button></div></div>`;
        card.appendChild(d);
        d.onclick = (e) => { const x = e.target.closest('[data-x]'); if (!x && e.target !== d) return; d.remove(); if (x && x.dataset.x === '1') finish(null); };
      }
      $('peX').onclick = askClose;
      $('peCancel').onclick = askClose;
      $('peOk').onclick = () => {
        if (textBox) commitText();
        commitFloat();
        flatten();
        try { finish(comp.toDataURL('image/png')); } catch { finish(null); }
      };

      renderLayers(); setTool('pencil'); showColours(); refreshUndo(); refreshSelUI(); refreshInPic();
      requestAnimationFrame(fit);
      // For tests and plugins.
      ov._paint = {
        get doc() { flatten(); return comp; }, get layers() { return layers; }, setTool, get tool() { return tool; },
        setColour: (h) => { prim = hex2rgb(h); showColours(); }, setSecond: (h) => { sec = hex2rgb(h); showColours(); },
        opts: O, get zoom() { return zoom; }, get pan() { return [panX, panY]; }, get sel() { return sel; }, get float() { return float; }, renderOpts,
      };
    });
  }

  window.PaintEditor = { open };
})();
