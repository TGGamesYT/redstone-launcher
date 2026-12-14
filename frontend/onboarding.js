// First-run onboarding and the import-from-another-launcher modal.
//
// Both are reachable from Settings at any time; the onboarding also runs itself
// once, the first time the launcher is opened, and hands over to the import
// modal at the end (or when skipped).
(function () {
  // Loaded both directly by a few pages and injected by sidebar.js everywhere
  // else, so it has to be safe to evaluate twice.
  if (window.Onboarding) return;
  const { ipcRenderer } = require('electron');

  const SEEN_KEY = 'onboardingDone';
  // Survives a navigation within the tab, which is exactly the lifetime the
  // tour needs: it walks the user through the sidebar, so it has to live
  // across the page loads that clicking the sidebar causes.
  const STATE_KEY = 'onboardingTour';

  function ensureStyle() {
    if (document.getElementById('ob-style')) return;
    const s = document.createElement('style');
    s.id = 'ob-style';
    s.textContent = `
      /* ── the tour ── */
      .ob-overlay { position:fixed; inset:0; z-index:9000; }
      /* A hole punched over the thing being explained: four panels around it,
         so the target stays fully visible AND clickable. */
      .ob-shade { position:fixed; background:rgba(0,0,0,0.62); z-index:9000; animation:obFade 0.3s ease both;
        transition:left 0.35s cubic-bezier(0.2,0.8,0.2,1), top 0.35s cubic-bezier(0.2,0.8,0.2,1), width 0.35s cubic-bezier(0.2,0.8,0.2,1), height 0.35s cubic-bezier(0.2,0.8,0.2,1); }
      @keyframes obFade { from { opacity:0; } }
      .ob-ring { position:fixed; z-index:9001; border:2px solid var(--secondary-color); border-radius:14px; pointer-events:none;
        transition:left 0.35s cubic-bezier(0.2,0.8,0.2,1), top 0.35s cubic-bezier(0.2,0.8,0.2,1), width 0.35s cubic-bezier(0.2,0.8,0.2,1), height 0.35s cubic-bezier(0.2,0.8,0.2,1);
        animation: ob-pulse 1.8s ease-in-out infinite; }
      /* A soft pulse on whatever the step is pointing at, so the eye goes there. */
      @keyframes ob-pulse {
        0%, 100% { box-shadow:0 0 0 3px color-mix(in srgb, var(--secondary-color) 45%, transparent), 0 0 24px color-mix(in srgb, var(--secondary-color) 35%, transparent); }
        50% { box-shadow:0 0 0 10px color-mix(in srgb, var(--secondary-color) 8%, transparent), 0 0 40px color-mix(in srgb, var(--secondary-color) 20%, transparent); }
      }
      .ob-pop { position:fixed; z-index:9002; width:320px; max-width:80vw; padding:18px 18px 14px;
        background:color-mix(in srgb, var(--menu-bg) 88%, transparent); backdrop-filter:blur(14px);
        border:1px solid color-mix(in srgb, var(--text-color) 14%, transparent); border-radius:18px;
        box-shadow:0 24px 60px rgba(0,0,0,0.55);
        transition:left 0.35s cubic-bezier(0.2,0.8,0.2,1), top 0.35s cubic-bezier(0.2,0.8,0.2,1); }
      /* The little arrow from the card to what it is about. */
      .ob-pop::before { content:''; position:absolute; left:-7px; top:24px; width:12px; height:12px; transform:rotate(45deg);
        background:inherit; border-left:1px solid color-mix(in srgb, var(--text-color) 14%, transparent);
        border-bottom:1px solid color-mix(in srgb, var(--text-color) 14%, transparent); }
      .ob-pop.centred::before { display:none; }
      .ob-pop .ob-body { animation:obIn 0.35s cubic-bezier(0.2,0.8,0.2,1) both; }
      @keyframes obIn { from { opacity:0; transform:translateY(8px); } }
      .ob-pop .ob-kicker { font-size:11px; letter-spacing:0.08em; text-transform:uppercase; opacity:0.65; margin-bottom:4px; }
      .ob-pop h3 { margin:0 0 6px; font-size:1.1em; }
      .ob-pop p { margin:0 0 14px; font-size:13px; line-height:1.6; opacity:0.9; }
      .ob-pop .row { display:flex; gap:8px; justify-content:space-between; align-items:center; }
      .ob-dots { display:flex; gap:5px; }
      .ob-dots span { width:7px; height:7px; border-radius:4px; background:color-mix(in srgb, var(--text-color) 25%, transparent); transition:width 0.3s ease, background 0.3s ease; }
      .ob-dots span.on { width:20px; background:var(--secondary-color); }
      .ob-dots span.done { background:color-mix(in srgb, var(--secondary-color) 55%, transparent); }
      .ob-pop button { padding:7px 14px; border:1px solid color-mix(in srgb, var(--text-color) 14%, transparent); background:color-mix(in srgb, var(--text-color) 8%, transparent);
        color:var(--text-color); border-radius:999px; cursor:pointer; font-family:var(--text-font); transition:transform 0.15s ease, background 0.2s ease; margin:0; box-shadow:none; }
      .ob-pop button:hover { transform:translateY(-1px); background:var(--menu-hover-bg); }
      .ob-pop button.primary { background:var(--base-color); border-color:transparent; }
      .ob-pop button { white-space:nowrap; }
      .ob-pop button.ob-skip { background:none; border-color:transparent; opacity:0.7; padding:7px 8px; }
      .ob-step { font-size:11px; opacity:0.6; }

      /* ── the import window, and the welcome / finished cards ── */
      /* Stops where the chrome starts (38px top bar, 70px sidebar), its corner
         rounded to follow the joint between the two bars. */
      .imp-overlay { position:fixed; inset:38px 0 0 70px; display:flex; align-items:center; justify-content:center;
        background:rgba(0,0,0,0.5); backdrop-filter:blur(8px); z-index:7900;
        border-top-left-radius:var(--border-radius, 8px); animation:impFade 0.25s ease both; }
      .imp-overlay.closing { animation:impFadeOut 0.2s ease both; }
      .imp-overlay.closing .imp-card { animation:impCardOut 0.2s ease both; }
      @keyframes impFade { from { opacity:0; } }
      @keyframes impFadeOut { to { opacity:0; } }
      .imp-card { position:relative; overflow:hidden;
        background:color-mix(in srgb, var(--menu-bg) 90%, transparent); backdrop-filter:blur(16px);
        border:1px solid color-mix(in srgb, var(--text-color) 12%, transparent); border-radius:22px; padding:22px; width:700px; max-width:94%;
        max-height:86vh; display:flex; flex-direction:column; box-shadow:0 30px 80px rgba(0,0,0,0.55);
        animation:impPop 0.4s cubic-bezier(0.2,1.2,0.4,1) both; }
      /* A glow of the theme's colour along the top. */
      .imp-card::before { content:''; position:absolute; left:-20%; right:-20%; top:-120px; height:220px; pointer-events:none;
        background:radial-gradient(ellipse at center, color-mix(in srgb, var(--secondary-color) 35%, transparent), transparent 70%); }
      .imp-card > * { position:relative; }
      @keyframes impPop { from { opacity:0; transform:translateY(16px) scale(0.96); } }
      @keyframes impCardOut { to { opacity:0; transform:translateY(8px) scale(0.98); } }
      .imp-head { display:flex; align-items:center; gap:12px; margin-bottom:8px; }
      .imp-head .imp-badge { width:40px; height:40px; flex:0 0 40px; border-radius:12px; display:flex; align-items:center; justify-content:center;
        background:linear-gradient(135deg, var(--secondary-color), var(--base-color)); box-shadow:0 6px 18px color-mix(in srgb, var(--base-color) 45%, transparent); }
      .imp-head .imp-badge i { font-size:22px; }
      .imp-head h2 { margin:0; font-size:1.2em; flex:1; }
      .imp-x { width:32px; height:32px; border-radius:50%; border:0; background:color-mix(in srgb, var(--text-color) 8%, transparent) !important;
        color:var(--text-color); cursor:pointer; display:inline-flex; align-items:center; justify-content:center; transition:background 0.2s ease, transform 0.2s ease; box-shadow:none; margin:0; padding:0; }
      .imp-x:hover { background:var(--menu-hover-bg) !important; transform:rotate(90deg); }
      .imp-sub { margin:0; font-size:12.5px; opacity:0.8; line-height:1.55; }
      .imp-list { overflow-y:auto; flex:1; min-height:120px; margin-top:12px; padding:2px 4px 2px 2px; }
      .imp-group { display:flex; align-items:center; gap:8px; font-size:11px; text-transform:uppercase; letter-spacing:0.06em; opacity:0.8; margin:16px 0 8px;
        animation:impRise 0.4s ease both; animation-delay:calc(var(--i, 0) * 40ms); }
      .imp-group::after { content:''; flex:1; height:1px; background:color-mix(in srgb, var(--text-color) 14%, transparent); }
      .imp-group:first-child { margin-top:4px; }
      .imp-empty { opacity:0.75; padding:26px 4px; font-size:13px; line-height:1.6; text-align:center; animation:impRise 0.4s ease both; }
      .imp-empty.loading::before { content:''; display:block; width:28px; height:28px; margin:0 auto 12px; border-radius:50%;
        border:3px solid color-mix(in srgb, var(--text-color) 18%, transparent); border-top-color:var(--secondary-color); animation:impSpin 0.8s linear infinite; }
      @keyframes impSpin { to { transform:rotate(360deg); } }
      @keyframes impRise { from { opacity:0; transform:translateY(10px); } }
      /* Same shape as the mod/modpack search rows: art, title, a line under it. */
      .imp-row { display:flex; align-items:center; gap:12px; padding:10px 12px; margin-bottom:8px; border-radius:14px;
        border:1px solid color-mix(in srgb, var(--text-color) 10%, transparent);
        background:color-mix(in srgb, var(--text-color) 5%, transparent);
        transition:border-color 0.2s ease, background 0.2s ease, transform 0.2s ease, box-shadow 0.2s ease;
        animation:impRise 0.4s cubic-bezier(0.2,0.8,0.2,1) both; animation-delay:calc(var(--i, 0) * 40ms); }
      .imp-row.imp-click { cursor:pointer; }
      .imp-row:hover { transform:translateX(3px); border-color:color-mix(in srgb, var(--secondary-color) 60%, transparent); }
      .imp-row.on { border-color:var(--secondary-color); background:color-mix(in srgb, var(--secondary-color) 14%, transparent);
        box-shadow:0 0 0 1px color-mix(in srgb, var(--secondary-color) 35%, transparent) inset; }
      .imp-art { width:42px; height:42px; flex:0 0 42px; border-radius:10px; overflow:hidden; background:var(--very-dark);
        display:flex; align-items:center; justify-content:center; }
      .imp-art img { width:100%; height:100%; object-fit:cover; display:block; image-rendering:pixelated; }
      .imp-art i { font-size:22px; opacity:0.75; }
      .imp-row .n { font-size:13.5px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .imp-row .m { font-size:11.5px; opacity:0.72; margin-top:2px; line-height:1.4; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .imp-tag { font-size:10px; text-transform:uppercase; letter-spacing:0.05em; flex:0 0 auto; padding:3px 8px; border-radius:999px;
        background:color-mix(in srgb, var(--text-color) 10%, transparent); opacity:0.85; }
      /* A round check of its own instead of the system's square box. */
      .imp-row input[type=checkbox], .imp-skin input[type=checkbox] { appearance:none; -webkit-appearance:none; width:22px; height:22px; margin:0; flex:0 0 22px;
        border-radius:50%; border:2px solid color-mix(in srgb, var(--text-color) 35%, transparent); background:transparent; cursor:pointer; position:relative;
        transition:background 0.2s ease, border-color 0.2s ease, transform 0.2s cubic-bezier(0.2,1.6,0.4,1); }
      .imp-row input[type=checkbox]:checked, .imp-skin input[type=checkbox]:checked { background:var(--secondary-color); border-color:var(--secondary-color); transform:scale(1.08); }
      .imp-row input[type=checkbox]:checked::after, .imp-skin input[type=checkbox]:checked::after { content:''; position:absolute; left:6px; top:2px; width:5px; height:10px;
        border:solid #fff; border-width:0 2px 2px 0; transform:rotate(45deg); }
      .imp-ver { width:92px; flex:0 0 92px; padding:6px 8px; font-size:11px; border:1px solid var(--border-dark); border-radius:10px;
        background:var(--very-dark); color:var(--text-color); font-family:var(--text-font); }
      /* Skins as the skins page has them: a full-body render, its name under
         it, and the model it uses -- turned a little so it reads as a body,
         and turning round under the pointer. */
      .imp-cards { display:grid; grid-template-columns:repeat(auto-fill, minmax(124px, 1fr)); gap:10px; margin-bottom:8px; }
      .imp-skin { position:relative; border-radius:16px; padding:8px; cursor:pointer; text-align:center;
        border:1px solid color-mix(in srgb, var(--text-color) 10%, transparent); background:color-mix(in srgb, var(--text-color) 5%, transparent);
        transition:border-color 0.2s ease, background 0.2s ease, transform 0.25s cubic-bezier(0.2,0.8,0.2,1), box-shadow 0.2s ease;
        animation:impRise 0.45s cubic-bezier(0.2,0.8,0.2,1) both; animation-delay:calc(var(--i, 0) * 50ms); }
      .imp-skin:hover { transform:translateY(-4px); box-shadow:0 12px 28px rgba(0,0,0,0.35); }
      .imp-skin.on { border-color:var(--secondary-color); background:color-mix(in srgb, var(--secondary-color) 14%, transparent); }
      .imp-skin .sh { position:relative; width:100%; aspect-ratio:1/2; display:flex; align-items:center; justify-content:center; border-radius:12px; overflow:hidden;
        background:radial-gradient(ellipse at 50% 85%, color-mix(in srgb, var(--secondary-color) 30%, var(--very-dark)), var(--very-dark) 70%); }
      .imp-skin .sh img { width:100%; height:100%; object-fit:contain; display:block; transition:opacity 0.3s ease; }
      .imp-skin .sh img.flat { image-rendering:pixelated; object-fit:contain; padding:18% 22%; box-sizing:border-box; opacity:0.6; }
      .imp-skin .sh canvas { position:absolute; inset:0; width:100%; height:100%; }
      .imp-skin .n { font-size:12.5px; margin-top:8px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .imp-skin .m { font-size:10.5px; opacity:0.7; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .imp-skin input[type=checkbox] { position:absolute; top:12px; left:12px; z-index:2; }
      .imp-skin.taken { opacity:0.5; cursor:default; }
      .imp-skin.taken:hover { transform:none; box-shadow:none; }
      .imp-foot { display:flex; align-items:center; gap:10px; margin-top:16px; }
      .imp-picked { font-size:12px; opacity:0.75; flex:1; }
      .imp-progress { position:relative; flex:1; height:6px; border-radius:3px; overflow:hidden; background:color-mix(in srgb, var(--text-color) 12%, transparent); display:none; }
      .imp-progress > div { position:absolute; inset:0 auto 0 0; width:0; background:linear-gradient(90deg, var(--base-color), var(--secondary-color)); transition:width 0.35s ease; }
      .imp-busy .imp-progress { display:block; }
      .imp-busy .imp-picked { display:none; }
      .imp-actions { display:flex; gap:8px; justify-content:flex-end; margin-top:14px; }
      .imp-foot .imp-actions { margin-top:0; }
      .imp-actions button { padding:9px 18px; border:1px solid color-mix(in srgb, var(--text-color) 14%, transparent); background:color-mix(in srgb, var(--text-color) 8%, transparent);
        color:var(--text-color); border-radius:999px; cursor:pointer; font-family:var(--text-font); margin:0; box-shadow:none;
        transition:transform 0.15s ease, background 0.2s ease, box-shadow 0.2s ease, opacity 0.2s ease; }
      .imp-actions button:hover:not(:disabled) { transform:translateY(-1px); background:var(--menu-hover-bg); }
      .imp-actions button.primary { background:var(--base-color); border-color:transparent; box-shadow:0 6px 18px color-mix(in srgb, var(--base-color) 40%, transparent); }
      .imp-actions button:disabled { opacity:0.45; cursor:not-allowed; box-shadow:none; }
      /* The welcome and send-off cards: a big icon that pops in. */
      .imp-hero { width:76px; height:76px; margin:4px auto 14px; display:block; image-rendering:pixelated;
        filter:drop-shadow(0 8px 20px rgba(0,0,0,0.5)); animation:impHero 0.7s cubic-bezier(0.2,1.5,0.4,1) 0.1s both; }
      .imp-hero.emoji { font-size:56px; line-height:76px; text-align:center; filter:none; }
      @keyframes impHero { from { opacity:0; transform:scale(0.5) rotate(-12deg); } }
      .imp-card.centre { text-align:center; }
      .imp-card.centre > * { animation:impRise 0.45s ease both; }
      .imp-card.centre > *:nth-child(2) { animation-delay:0.08s; } .imp-card.centre > *:nth-child(3) { animation-delay:0.14s; } .imp-card.centre > *:nth-child(4) { animation-delay:0.2s; }
      @media (prefers-reduced-motion: reduce) {
        .ob-shade, .ob-ring, .ob-pop, .ob-pop .ob-body, .imp-overlay, .imp-card, .imp-row, .imp-skin, .imp-group, .imp-hero, .imp-card.centre > * { animation:none !important; transition:none !important; }
      }`;
    document.head.appendChild(s);
  }

  // ── Skin stills, the way the skins page draws them ────────────────────────
  // That page keeps ONE offscreen SkinViewer and renders each card's still
  // frame into an <img>, because a browser only allows about sixteen live
  // WebGL contexts. The same trick here, except skinview3d is not loaded on
  // the pages this modal opens from (the home page, the instances page,
  // settings), so the bundle is fetched the first time there is a skin to
  // show and never otherwise. If it will not load, or there is no WebGL, the
  // flat texture is shown instead — which is still the whole skin, just not
  // wrapped round a body.
  let _s3dLoad = null;
  function ensureSkinview3d() {
    if (typeof skinview3d !== 'undefined') return Promise.resolve(true);
    if (_s3dLoad) return _s3dLoad;
    _s3dLoad = new Promise((resolve) => {
      const tag = document.createElement('script');
      tag.src = 'skinview3d.bundle.js';
      tag.onload = () => resolve(typeof skinview3d !== 'undefined');
      tag.onerror = () => resolve(false);
      document.head.appendChild(tag);
    });
    return _s3dLoad;
  }

  let _impStill;                 // undefined = untried, null = unavailable
  let _impQueue = Promise.resolve();
  const _impCache = new Map();
  async function skinStill(base64, variant) {
    const key = (variant || 'classic') + '|' + base64;
    if (_impCache.has(key)) return _impCache.get(key);
    if (!(await ensureSkinview3d())) return null;
    const run = async () => {
      if (_impStill === undefined) {
        try {
          const canvas = document.createElement('canvas');
          // Drawn at three times the card's size, so it is sharp at the size
          // it is shown -- at its own size it was scaled and came out soft.
          _impStill = new skinview3d.SkinViewer({
            canvas, width: 360, height: 720, preserveDrawingBuffer: true,
          });
          _impStill.zoom = 0.85;
          _impStill.autoRotate = false;
          _impStill.renderPaused = true;
          _impStill._canvas = canvas;
        } catch { _impStill = null; }
      }
      if (!_impStill) return null;
      try {
        await _impStill.loadSkin('data:image/png;base64,' + base64,
          { model: variant === 'slim' ? 'slim' : 'default' });
        // Turned a little, as a figure and not a flat front: straight on, the
        // render looked like the texture laid out.
        try { (_impStill.playerWrapper || _impStill.playerObject).rotation.y = -0.5; } catch { }
        _impStill.render();
        const url = _impStill._canvas.toDataURL();
        if (url) _impCache.set(key, url);
        return url;
      } catch { return null; }
    };
    // One viewer, so one render at a time.
    _impQueue = _impQueue.then(run, run);
    return _impQueue;
  }

  // ── One live viewer, lent to whichever skin card is under the pointer ──
  // The stills are pictures; hovering one puts the body itself there, turning
  // round slowly, the way the skins page does. One viewer for all of them:
  // a browser only allows a handful of live WebGL contexts.
  let _live = null, _liveFor = null;
  async function liveSkin(host, sk) {
    if (!(await ensureSkinview3d())) return;
    try {
      if (!_live) {
        const canvas = document.createElement('canvas');
        _live = new skinview3d.SkinViewer({ canvas, width: 240, height: 480 });
        _live.zoom = 0.85;
        _live.autoRotate = true;
        _live.autoRotateSpeed = 1.2;
        try { _live.animation = new skinview3d.IdleAnimation(); } catch { }
        _live._canvas = canvas;
      }
      _liveFor = host;
      const r = host.getBoundingClientRect();
      _live.setSize(Math.max(60, Math.round(r.width)), Math.max(120, Math.round(r.height)));
      await _live.loadSkin('data:image/png;base64,' + sk.base64, { model: sk.variant === 'slim' ? 'slim' : 'default' });
      if (_liveFor !== host) return;           // moved on meanwhile
      try { (_live.playerWrapper || _live.playerObject).rotation.y = -0.5; } catch { }
      _live.renderPaused = false;
      host.appendChild(_live._canvas);
      const img = host.querySelector('img');
      if (img) img.style.opacity = '0';
    } catch { /* the still stays */ }
  }
  function liveSkinOff(host) {
    if (_liveFor !== host) return;
    _liveFor = null;
    try { if (_live) { _live.renderPaused = true; _live._canvas.remove(); } } catch { }
    const img = host.querySelector('img');
    if (img) img.style.opacity = '';
  }

  // A 1x1 transparent PNG: the row builder only makes an <img> when it is
  // given one, and the real head is filled in a moment later.
  const TRANSPARENT_PX = 'data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mNk+M9QDwADhgGAWjR9awAAAABJRU5ErkJggg==';

  const LAUNCHER_LABELS = {
    modrinth: 'Modrinth App',
    curseforge: 'CurseForge',
    prism: 'Prism Launcher',
    multimc: 'MultiMC',
    vanilla: 'Minecraft Launcher',
    lunar: 'Lunar Client',
  };

  // ── Import ────────────────────────────────────────────────────────────────
  // opts.single: pick ONE instance and hand it back, for "new instance → from
  // another launcher". Without it this is the bulk importer from Settings and
  // the end of the tour, which also offers accounts and skins.
  async function openImport(onClose, opts) {
    opts = opts || {};
    const single = !!opts.single;
    ensureStyle();
    const ov = document.createElement('div');
    ov.className = 'imp-overlay';
    // Opened from a step that already darkens the page: its backdrop is
    // kept, so this one brings none of its own.
    if (opts.backdrop === false) { ov.style.background = 'transparent'; ov.style.backdropFilter = 'none'; }
    ov.innerHTML = `
      <div class="imp-card">
        <div class="imp-head">
          <div class="imp-badge"><i class="material-icons">move_down</i></div>
          <h2>${single ? 'Import an instance' : 'Import from another launcher'}</h2>
          <button class="imp-x" title="Close"><i class="material-icons" style="font-size:18px;">close</i></button>
        </div>
        <p class="imp-sub">
          ${single
      ? 'Everything is copied, never moved — the launcher it came from keeps working exactly as it does now.'
      : 'Instances are copied, never moved — whichever launcher they came from keeps working exactly as it does now. Signed-in accounts and saved skins come across too.'}
        </p>
        <div class="imp-list"><div class="imp-empty loading">Looking for other launchers…</div></div>
        <div class="imp-foot">
          <span class="imp-picked"></span>
          <div class="imp-progress"><div></div></div>
          <div class="imp-actions">
            <button class="imp-cancel">${single ? 'Back' : 'Close'}</button>
            ${single ? '' : '<button class="imp-go primary" disabled>Import</button>'}
          </div>
        </div>
      </div>`;
    document.body.appendChild(ov);

    const listEl = ov.querySelector('.imp-list');
    const goBtn = ov.querySelector('.imp-go');
    // Out the way it came in: faded and dropped a little, then gone.
    const leave = (then) => { ov.classList.add('closing'); setTimeout(() => { ov.remove(); then && then(); }, 190); };
    const close = () => leave(() => { if (onClose) onClose(); });
    // In the single-instance flow the button already SAYS Back; make it go
    // back, to whatever opened this, rather than just closing.
    const back = () => leave(() => { if (typeof opts.onBack === 'function') opts.onBack(); else if (onClose) onClose(); });
    ov.querySelector('.imp-x').onclick = close;
    ov.querySelector('.imp-cancel').onclick = (single && opts.onBack) ? back : close;

    let found = {}, accounts = [], skins = [];
    try { found = await ipcRenderer.invoke('import:scan') || {}; } catch { }
    if (!single) {
      try { accounts = await ipcRenderer.invoke('import:accounts') || []; } catch { }
      try { skins = await ipcRenderer.invoke('import:skins') || []; } catch { }
    }
    const kinds = Object.keys(found);
    listEl.innerHTML = '';

    // Everything in the list comes in a moment after what is above it.
    let nth = 0;
    const stagger = (el) => el.style.setProperty('--i', String(Math.min(nth++, 24)));
    // Picked things are marked, and the foot says how many.
    const pickedEl = ov.querySelector('.imp-picked');
    const paintPicked = () => {
      ov.querySelectorAll('.imp-row, .imp-skin').forEach(el => { const c = el.querySelector('input[type=checkbox]'); el.classList.toggle('on', !!(c && c.checked)); });
      if (!pickedEl) return;
      const n = ov.querySelectorAll('.imp-row input[type=checkbox]:checked, .imp-skin input[type=checkbox]:checked').length;
      pickedEl.textContent = single ? '' : n ? `${n} selected` : 'Nothing selected';
      if (goBtn) goBtn.disabled = !n;
    };
    ov.addEventListener('change', paintPicked);
    const group = (text) => {
      const g = document.createElement('div');
      g.className = 'imp-group';
      g.textContent = text;
      stagger(g);
      listEl.appendChild(g);
    };
    // A row in the same shape as the mod/modpack search: icon, title, a line of
    // detail under it, and the whole row is the click target.
    const row = ({ icon, img, title, detail, tag, checkbox, onClick }) => {
      const el = document.createElement('div');
      el.className = 'imp-row' + (onClick ? ' imp-click' : '');
      let cb = null;
      if (checkbox) {
        cb = document.createElement('input');
        cb.type = 'checkbox'; cb.checked = true;
        cb.onclick = (e) => e.stopPropagation();
        el.appendChild(cb);
      }
      stagger(el);
      const art = document.createElement('div');
      art.className = 'imp-art';
      if (img) {
        const i = document.createElement('img');
        i.src = img;
        i.onerror = () => { art.innerHTML = `<i class="material-icons">${icon || 'widgets'}</i>`; };
        art.appendChild(i);
      } else {
        art.innerHTML = `<i class="material-icons">${icon || 'widgets'}</i>`;
      }
      el.appendChild(art);
      const body = document.createElement('div');
      body.style.cssText = 'flex:1;min-width:0;';
      const t = document.createElement('div'); t.className = 'n'; t.textContent = title;
      const d = document.createElement('div'); d.className = 'm'; d.textContent = detail || '';
      body.append(t, d);
      el.appendChild(body);
      if (tag) {
        const g = document.createElement('div');
        g.className = 'imp-tag'; g.textContent = tag;
        el.appendChild(g);
      }
      if (onClick) el.onclick = onClick;
      else if (cb) el.onclick = () => { cb.checked = !cb.checked; paintPicked(); };
      listEl.appendChild(el);
      return { el, cb };
    };

    const accountRows = [], skinRows = [], rows = [];

    // A heading that distinguishes "we looked and there was nothing" from "we
    // found them all and you already have them" — the two used to read the
    // same, which made working detection look broken.
    const countLabel = (what, all, fresh) => {
      if (!all.length) return `${what} — none found in other launchers`;
      const have = all.length - fresh.length;
      if (!fresh.length) return `${what} — ${have} found, all already here`;
      return have ? `${what} — ${fresh.length} to add, ${have} already here`
        : `${what} — ${fresh.length} found`;
    };

    // ── Accounts first: not having to sign in again is the best part of this.
    const newAccounts = accounts.filter(a => !a.already);
    if (!single) group(countLabel('Accounts', accounts, newAccounts));
    // The head is built by the launcher from the account's real skin rather
    // than fetched from an avatar service, so a rate limit cannot turn this
    // list into a column of strangers.
    // setPlayerHead comes from sidebar.js and waits for playerhead.js to
    // arrive; PlayerHead is the direct call, for the pages that include it
    // themselves. Either way a missing one just leaves the placeholder.
    const accountFace = (r, acc) => {
      const i = r.el.querySelector('img');
      if (!i) return;
      const opts = { uuid: acc.uuid, name: acc.username, size: 40, offline: !!acc.offline };
      if (window.setPlayerHead) window.setPlayerHead(i, opts);
      else if (window.PlayerHead) window.PlayerHead.set(i, opts);
    };
    newAccounts.forEach(acc => {
      const r = row({
        icon: 'person',
        img: TRANSPARENT_PX,
        title: acc.username,
        detail: acc.offline ? 'offline account'
          : acc.refreshToken ? 'signed in — comes across ready to play'
            : 'will need signing in again before long',
        tag: LAUNCHER_LABELS[acc.source] || acc.source,
        checkbox: true,
      });
      accountFace(r, acc);
      accountRows.push({ cb: r.cb, acc, row: r.el });
    });
    // Already-signed-in accounts are shown greyed out rather than hidden, so
    // the list reflects what is actually on the machine.
    if (!single) accounts.filter(a => a.already).forEach(acc => {
      const r = row({
        icon: 'person',
        img: TRANSPARENT_PX,
        title: acc.username,
        detail: 'already signed in here',
        tag: LAUNCHER_LABELS[acc.source] || acc.source,
      });
      accountFace(r, acc);
      r.el.style.opacity = '0.55';
    });

    const newSkins = skins.filter(sk => !sk.already);
    if (!single) group(countLabel('Skins', skins, newSkins));

    // A card per skin, in a grid, exactly as the skins page shows them: a
    // full-body still, the name under it, and the model it uses. The whole
    // card is the toggle.
    const skinCard = (sk, already, into) => {
      const el = document.createElement('div');
      el.className = 'imp-skin' + (already ? ' taken' : '');
      let cb = null;
      if (!already) {
        cb = document.createElement('input');
        cb.type = 'checkbox'; cb.checked = true;
        cb.onclick = (e) => e.stopPropagation();
        el.appendChild(cb);
        el.onclick = () => { cb.checked = !cb.checked; paintPicked(); };
      }
      stagger(el);
      const shot = document.createElement('div');
      shot.className = 'sh';
      const img = document.createElement('img');
      // The texture, dimmed and small, while the body is drawn -- never a
      // blank card, and never the texture passed off as the picture.
      img.src = 'data:image/png;base64,' + sk.base64;
      img.className = 'flat';
      shot.appendChild(img);
      el.appendChild(shot);
      skinStill(sk.base64, sk.variant).then(url => {
        if (url) { img.src = url; img.className = ''; }
      }).catch(() => { /* the texture stays */ });
      // Under the pointer, the body itself, turning round.
      el.addEventListener('mouseenter', () => liveSkin(shot, sk));
      el.addEventListener('mouseleave', () => liveSkinOff(shot));

      const n = document.createElement('div');
      n.className = 'n'; n.textContent = sk.name;
      n.title = sk.name;
      // Where it came from and which model it uses, on one line. As a corner
      // badge the launcher name was wider than the card and landed on top of
      // the checkbox.
      const m = document.createElement('div');
      m.className = 'm';
      const where = LAUNCHER_LABELS[sk.source] || sk.source;
      m.textContent = already ? 'already here'
        : `${where} · ${sk.variant === 'slim' ? 'slim' : 'wide'}`;
      m.title = m.textContent;
      el.append(n, m);
      into.appendChild(el);
      return cb;
    };

    if (skins.length) {
      const grid = document.createElement('div');
      grid.className = 'imp-cards';
      listEl.appendChild(grid);
      newSkins.forEach(sk => skinRows.push({ cb: skinCard(sk, false, grid), sk }));
      if (!single) skins.filter(sk => sk.already).forEach(sk => skinCard(sk, true, grid));
    }

    // Only wipe the list when there is genuinely nothing on the machine.
    // Accounts and skins that are already here count as "found" — they are
    // rendered above, and blanking over them would be a lie.
    if (!kinds.length && !accounts.length && !skins.length) {
      listEl.innerHTML = `<div class="imp-empty">
        No other launchers found in the usual places. If yours keeps its instances
        somewhere unusual, you can still add an instance by hand, or install a pack
        from the Modrinth tab.</div>`;
      if (goBtn) goBtn.disabled = true;
      return;
    }

    kinds.forEach(kind => {
      const list = found[kind].instances;
      group(`${LAUNCHER_LABELS[kind] || kind} — ${list.length} found`);
      list.forEach(inst => {
        const detail = inst.versionUnknown
          ? 'Minecraft version unknown — choose one below'
          : `${inst.version}${inst.loader && inst.loader !== 'vanilla' ? ' · ' + inst.loader : ''}`
          + (inst.approximate ? ' (best guess)' : '');
        const r = row({
          icon: 'inventory_2',
          img: inst.icon || undefined,
          title: inst.name,
          detail,
          tag: inst.loader && inst.loader !== 'vanilla' ? inst.loader : 'vanilla',
          checkbox: !single,
          onClick: single ? () => { ov.remove(); if (opts.onPick) opts.onPick(withVersion(inst, r)); } : null,
        });
        // An unknown version is no longer a reason to refuse the instance: ask
        // for it instead. Disabling the row left the user with nothing to do.
        if (inst.versionUnknown) {
          const pick = document.createElement('input');
          pick.type = 'text';
          pick.placeholder = 'e.g. 1.20.1';
          pick.className = 'imp-ver';
          pick.onclick = (e) => e.stopPropagation();
          r.el.appendChild(pick);
          r._ver = pick;
          if (r.cb) r.cb.checked = false;
        }
        rows.push({ cb: r.cb, inst, row: r.el, ver: r._ver || null });
      });
    });

    // Pair a row with whatever version the user typed into it.
    function withVersion(inst, r) {
      const typed = r && r._ver ? r._ver.value.trim() : '';
      return typed ? { ...inst, version: typed, versionUnknown: false } : inst;
    }

    paintPicked();
    if (single) return;   // one click picks; there is nothing to submit

    paintPicked();
    goBtn.onclick = async () => {
      const chosenAccounts = accountRows.filter(r => r.cb.checked).map(r => r.acc);
      const chosenSkins = skinRows.filter(r => r.cb.checked).map(r => r.sk);
      const chosen = rows.filter(r => r.cb && r.cb.checked);
      if (!chosen.length && !chosenAccounts.length && !chosenSkins.length) return;
      goBtn.disabled = true;
      // A bar across the foot, filling as each thing comes across.
      const foot = ov.querySelector('.imp-foot');
      const bar = ov.querySelector('.imp-progress > div');
      const total = chosen.length + (chosenAccounts.length ? 1 : 0) + (chosenSkins.length ? 1 : 0);
      let step = 0;
      const advance = () => { step++; if (bar) bar.style.width = `${Math.round(step / total * 100)}%`; };
      if (foot) foot.classList.add('imp-busy');

      if (chosenAccounts.length) {
        goBtn.textContent = 'Adding accounts…';
        try { await ipcRenderer.invoke('import:accountsAdd', { accounts: chosenAccounts }); } catch { }
        advance();
      }
      if (chosenSkins.length) {
        goBtn.textContent = 'Adding skins…';
        try { await ipcRenderer.invoke('import:skinsAdd', { skins: chosenSkins }); } catch { }
        advance();
      }

      let done = 0, failed = 0;
      for (const r of chosen) {
        goBtn.textContent = `Importing ${done + 1}/${chosen.length}…`;
        r.row.style.opacity = '0.5';
        const entry = r.ver && r.ver.value.trim()
          ? { ...r.inst, version: r.ver.value.trim() } : r.inst;
        try {
          const res = await ipcRenderer.invoke('import:instance', { entry });
          if (!res || !res.success) failed++;
        } catch { failed++; }
        done++;
        r.row.style.opacity = '';
        advance();
      }
      goBtn.textContent = 'Import';
      if (window.notify) {
        const bits = [];
        if (chosen.length) bits.push(`${done - failed} instance${done - failed === 1 ? '' : 's'}`);
        if (chosenAccounts.length) bits.push(`${chosenAccounts.length} account${chosenAccounts.length === 1 ? '' : 's'}`);
        if (chosenSkins.length) bits.push(`${chosenSkins.length} skin${chosenSkins.length === 1 ? '' : 's'}`);
        window.notify(failed ? `${failed} of ${chosen.length} could not be imported` : `Imported ${bits.join(', ')}`,
          failed ? 'error' : 'success');
      }
      close();
    };
  }

  // ── Onboarding ────────────────────────────────────────────────────────────
  // Each step points at a real sidebar item, so the tour teaches where things
  // are rather than just describing them. Next moves on.
  //
  // It used to ASK to be clicked -- "Open Instances" -- and wait. The sidebar
  // is on every page, so the ring lands on the right row wherever you are and
  // there was never anything to click for: being told to click a tab, and then
  // having to press Next anyway once you had, is two instructions for one
  // step. `page` is kept because clicking a tab of your own accord still has
  // to leave the tour standing, which the handoff below takes care of.
  const STEPS = [
    { sel: 'a[href="index.html"]', page: 'index.html', title: 'Home', body: "Where you land. Recent instances and what's new." },
    { sel: 'a[href="instances.html"]', page: 'instances.html', title: 'Instances', body: 'Every copy of the game you have set up. Create one here, or import from another launcher.' },
    { sel: 'a[href="modrinth.html"]', page: 'modrinth.html', title: 'Mods & modpacks', body: 'Browse Modrinth and CurseForge. Install a mod straight into an instance, or a whole modpack as a new one.' },
    { sel: 'a[href="server.html"]', page: 'server.html', title: 'Server manager', body: 'Run your own server, with mods and resource packs, and share it over the internet without port forwarding.' },
    { sel: '.menu.middle', title: 'Your instances', body: 'Pinned instances sit here for one-click launching. Hover one for its name.' },
    { sel: 'a[href="players.html"], #players-login', page: 'players.html', title: 'Accounts', body: 'Sign in with Microsoft here. You can add more than one account and switch between them.' },
    { sel: 'a[href="profile-manager.html"]', page: 'profile-manager.html', title: 'Skins', body: 'Your skin library — edit skins, browse thousands more, and apply them without leaving the launcher.' },
    { sel: 'a[href="settings.html"]', page: 'settings.html', title: 'Settings', body: 'Themes, RAM, syncing between instances — and this tour, if you ever want it again.' },
  ];

  // The sidebar is not consistent: most rows are `<a><li>…</li></a>`, but Skins
  // and Settings are `<li><a><i/></a><span/></li>`, so matching the <a> on
  // those two highlights the bare icon and nothing else. Climb to whichever of
  // <a>/<li> sits directly inside the menu list and highlight that, so every
  // row gets the same treatment.
  function navUnit(el) {
    let best = el;
    for (let n = el; n && n !== document.body; n = n.parentElement) {
      if (n.tagName === 'A' || n.tagName === 'LI') best = n;
      const p = n.parentElement;
      if (p && p.classList && p.classList.contains('menu')) return best;
    }
    return best;
  }

  const readState = () => {
    try { return JSON.parse(sessionStorage.getItem(STATE_KEY) || 'null'); } catch { return null; }
  };
  const writeState = (s) => {
    try {
      if (s) sessionStorage.setItem(STATE_KEY, JSON.stringify(s));
      else sessionStorage.removeItem(STATE_KEY);
    } catch { }
  };

  // Only ever one tour on screen. Two could start at once -- a resume landing
  // at the same time as a Settings "run the tour again", say -- and each built
  // its own shades and popup, so the screen ended up double-dimmed with two
  // conflicting rings.
  let closeCurrentTour = null;

  function openOnboarding(onFinish, startAt) {
    ensureStyle();
    if (closeCurrentTour) { try { closeCurrentTour(); } catch { /* gone already */ } }
    const shades = [0, 1, 2, 3].map(() => {
      const d = document.createElement('div');
      d.className = 'ob-shade';
      document.body.appendChild(d);
      return d;
    });
    const ring = document.createElement('div');
    ring.className = 'ob-ring';
    document.body.appendChild(ring);
    const pop = document.createElement('div');
    pop.className = 'ob-pop';
    document.body.appendChild(pop);

    let i = Math.max(0, Math.min(STEPS.length - 1, Number(startAt) || 0));

    // Whatever navigates the page, the tour goes with it, and comes back on
    // the same step. Nothing here asks to be clicked, but a tab or a pinned
    // instance can still be clicked at any point -- the "Your instances" step
    // is literally about them -- and the tour used to die on the spot when
    // that happened. beforeunload catches every route out of the page.
    const handoff = () => writeState({ i, andImport: !!openOnboarding._andImport });
    window.addEventListener('beforeunload', handoff);

    const cleanup = () => {
      shades.forEach(s => s.remove());
      ring.remove(); pop.remove();
      window.removeEventListener('resize', place);
      window.removeEventListener('beforeunload', handoff);
      if (closeCurrentTour === cleanup) closeCurrentTour = null;
    };
    closeCurrentTour = cleanup;
    const finish = (skipped) => {
      try { localStorage.setItem(SEEN_KEY, '1'); } catch { }
      writeState(null);
      cleanup();
      if (onFinish) onFinish(skipped);
    };

    function stepEl() {
      for (const sel of STEPS[i].sel.split(',')) {
        const el = document.querySelector(sel.trim());
        if (el && el.getBoundingClientRect().width) return navUnit(el);
      }
      return null;
    }
    function targetRect() {
      const el = stepEl();
      return el ? el.getBoundingClientRect() : null;
    }


    function place() {
      const r = targetRect();
      const pad = 6;
      if (r) {
        ring.style.display = '';
        ring.style.left = (r.left - pad) + 'px';
        ring.style.top = (r.top - pad) + 'px';
        ring.style.width = (r.width + pad * 2) + 'px';
        ring.style.height = (r.height + pad * 2) + 'px';
        // Four panels around the hole, so the highlighted control stays usable.
        const L = r.left - pad, T = r.top - pad, R = r.right + pad, B = r.bottom + pad;
        const set = (el, x, y, w, h) => {
          el.style.left = Math.max(0, x) + 'px'; el.style.top = Math.max(0, y) + 'px';
          el.style.width = Math.max(0, w) + 'px'; el.style.height = Math.max(0, h) + 'px';
        };
        set(shades[0], 0, 0, innerWidth, T);
        set(shades[1], 0, B, innerWidth, innerHeight - B);
        set(shades[2], 0, T, L, B - T);
        set(shades[3], R, T, innerWidth - R, B - T);
        pop.classList.remove('centred');
        pop.style.left = Math.min(innerWidth - 340, R + 16) + 'px';
        pop.style.top = Math.min(innerHeight - 210, Math.max(50, T)) + 'px';
      } else {
        // The step's target isn't on this page — dim everything and centre it.
        ring.style.display = 'none';
        shades.forEach((s, n) => {
          if (n) { s.style.width = '0'; s.style.height = '0'; return; }
          s.style.left = '0'; s.style.top = '0'; s.style.width = innerWidth + 'px'; s.style.height = innerHeight + 'px';
        });
        pop.classList.add('centred');
        pop.style.left = Math.max(20, innerWidth / 2 - 160) + 'px';
        pop.style.top = Math.max(60, innerHeight / 2 - 100) + 'px';
      }
    }

    function render() {
      const s = STEPS[i];
      // The words come in afresh on every step; the card itself glides to
      // where the next thing is.
      const dots = STEPS.map((_, n) => `<span class="${n === i ? 'on' : n < i ? 'done' : ''}"></span>`).join('');
      pop.innerHTML = `
        <div class="ob-body">
          <div class="ob-kicker">Step ${i + 1} of ${STEPS.length}</div>
          <h3></h3><p></p>
        </div>
        <div class="row">
          <span class="ob-dots" aria-hidden="true">${dots}</span>
          <span style="display:flex;gap:6px;">
            <button class="ob-skip">Skip tour</button>
            ${i > 0 ? '<button class="ob-back">Back</button>' : ''}
            <button class="ob-next primary">${i === STEPS.length - 1 ? 'Finish' : 'Next'}</button>
          </span>
        </div>`;
      pop.querySelector('h3').textContent = s.title;
      pop.querySelector('p').textContent = s.body;
      pop.querySelector('.ob-skip').onclick = () => finish(true);
      const back = pop.querySelector('.ob-back');
      if (back) back.onclick = () => { i--; render(); place(); };
      pop.querySelector('.ob-next').onclick = () => {
        if (i === STEPS.length - 1) return finish(false);
        i++; render(); place();
      };
      place();
    }

    window.addEventListener('resize', place);
    render();
  }

  // ── Welcome ───────────────────────────────────────────────────────────────
  // Shown before the tour, on first launch and whenever the tour is started
  // from Settings. Then the accounts found in other launchers, so nobody has to
  // sign in again — and when there are none, the ordinary sign-in instead,
  // because an empty "we found nothing" panel helps nobody.
  function showWelcome(onContinue) {
    ensureStyle();
    const ov = document.createElement('div');
    ov.className = 'imp-overlay';
    ov.style.zIndex = 9100;
    ov.innerHTML = `
      <div class="imp-card centre" style="width:460px;">
        <img class="imp-hero" src="assets/icon/redstone_logo.png" alt="">
        <h2 style="margin:0 0 10px;font-size:1.3em;">Welcome to Redstone Launcher</h2>
        <p style="margin:0 0 20px;font-size:13px;opacity:0.86;line-height:1.65;">
          Instances, modpacks, servers, skins and accounts in one place — and
          most of it set up for you. Let's get you playing.
        </p>
        <div class="imp-actions" style="justify-content:center;">
          <button class="ob-welcome-skip">Skip setup</button>
          <button class="ob-welcome-go primary">Get started</button>
        </div>
      </div>`;
    document.body.appendChild(ov);
    const done = (go) => { ov.remove(); if (onContinue) onContinue(go); };
    ov.querySelector('.ob-welcome-go').onclick = () => done(true);
    ov.querySelector('.ob-welcome-skip').onclick = () => done(false);
  }

  // Accounts from other launchers, or the sign-in page when there are none.
  async function offerAccounts(onDone) {
    // Signed in already -- the welcome screen before the launcher asks
    // first now -- so there is nothing to offer.
    try { if (((await ipcRenderer.invoke('list-players')) || []).length) { if (onDone) onDone(); return; } } catch { }
    let accounts = [];
    try { accounts = await ipcRenderer.invoke('import:accounts') || []; } catch { }
    const fresh = accounts.filter(a => !a.already);
    if (!fresh.length) {
      // Nothing to import: send them to the sign-in rather than showing an
      // empty importer.
      ensureStyle();
      const ov = document.createElement('div');
      ov.className = 'imp-overlay';
      ov.style.zIndex = 9100;
      ov.innerHTML = `
        <div class="imp-card centre" style="width:440px;">
          <div class="imp-hero emoji">🔑</div>
          <h2 style="margin:0 0 10px;font-size:1.15em;">Sign in to Minecraft</h2>
          <p style="margin:0 0 18px;font-size:13px;opacity:0.85;line-height:1.6;">
            No signed-in accounts were found in any other launcher on this
            computer, so you'll need to sign in once with Microsoft.
          </p>
          <div class="imp-actions" style="justify-content:center;">
            <button class="ob-login-later">Later</button>
            <button class="ob-login-go primary">Sign in</button>
          </div>
        </div>`;
      document.body.appendChild(ov);
      ov.querySelector('.ob-login-later').onclick = () => { ov.remove(); if (onDone) onDone(); };
      ov.querySelector('.ob-login-go').onclick = () => { ov.remove(); location.href = 'players.html'; };
      return;
    }
    openImport(onDone);
  }

  // The end of the tour. Finishing on the Settings page with the panel simply
  // vanishing gave no sense that it was over -- and left the user parked on
  // Settings, which is not where anyone wants to start. Say it's done, then go
  // home.
  function showFinished(onClose) {
    ensureStyle();
    const ov = document.createElement('div');
    ov.className = 'imp-overlay';
    ov.style.zIndex = 9100;
    ov.innerHTML = `
      <div class="imp-card centre" style="width:420px;">
        <div class="imp-hero emoji">🎉</div>
        <h2 style="margin:0 0 8px;font-size:1.15em;">That's the tour</h2>
        <p style="margin:0 0 18px;font-size:13px;opacity:0.85;line-height:1.6;">
          You know where everything lives now. Make an instance, or start one you
          imported — you're ready to play.
        </p>
        <div class="imp-actions" style="justify-content:center;">
          <button class="ob-done primary">Take me home</button>
        </div>
      </div>`;
    document.body.appendChild(ov);
    const go = () => {
      ov.remove();
      if (onClose) onClose();
      // Back to the start, not wherever the last step happened to be -- and
      // asked for an account there if setup ended without one.
      const here = (location.pathname.split('/').pop() || 'index.html').toLowerCase();
      if (here !== 'index.html') { askAccountLater(); location.href = 'index.html'; }
      else accountCheck();
    };
    ov.querySelector('.ob-done').onclick = go;
    ov.addEventListener('mousedown', e => { if (e.target === ov) go(); });
  }

  // Setup can end without an account however it ends -- skipping the
  // welcome, "Later" on the sign-in, the tour, the importer -- and then the
  // first anybody heard of it was Play refusing. So it ends with the question
  // (need-account.js), on the home page, where the tour's last step goes.
  const ASK_KEY = 'rl_askAccountAfterSetup';
  function askAccountLater() { try { localStorage.setItem(ASK_KEY, '1'); } catch { } }
  function accountCheck() {
    try { localStorage.removeItem(ASK_KEY); } catch { }
    if (window.NeedAccount) window.NeedAccount.afterSetup();
  }

  // Picks the tour back up after a sidebar click navigated the page.
  function resumeTour() {
    const st = readState();
    if (!st) return false;
    writeState(null);
    const next = Number(st.i) || 0;
    const done = (skipped) => {
      if (st.andImport) openImport(() => { if (!skipped) showFinished(); else accountCheck(); });
      else if (!skipped) showFinished();
    };
    if (next >= STEPS.length) {
      try { localStorage.setItem(SEEN_KEY, '1'); } catch { }
      done(false);
      return true;
    }
    // Let the page lay its sidebar out first, or the ring lands on nothing.
    setTimeout(() => {
      openOnboarding._andImport = !!st.andImport;
      openOnboarding((skipped) => done(skipped), next);
    }, 250);
    return true;
  }

  window.Onboarding = {
    openImport,
    openTour(onFinish) {
      openOnboarding._andImport = false;
      showWelcome((go) => {
        if (!go) { if (onFinish) onFinish(true); return; }
        openOnboarding((skipped) => {
          if (!skipped) showFinished();
          if (onFinish) onFinish(skipped);
        });
      });
    },
    // The whole first-run flow: welcome, then the accounts sitting in other
    // launchers (or the sign-in when there are none), then the tour, then the
    // importer, then a send-off home.
    start() {
      showWelcome((go) => {
        if (!go) { try { localStorage.setItem(SEEN_KEY, '1'); } catch { } accountCheck(); return; }
        offerAccounts(() => {
          openOnboarding._andImport = true;
          openOnboarding((skipped) => openImport(() => { if (!skipped) showFinished(); else accountCheck(); }));
        });
      });
    },
    welcome: showWelcome,
    hasRun() { try { return !!localStorage.getItem(SEEN_KEY); } catch { return true; } },
    resume: resumeTour,
    // Called on the home page; runs once ever.
    maybeRunFirstTime() {
      let ask = false;
      try { ask = localStorage.getItem(ASK_KEY) === '1'; } catch { }
      if (ask) { setTimeout(accountCheck, 500); return; }
      if (window.Onboarding.hasRun()) return;
      // Let the page settle so the sidebar is actually laid out.
      setTimeout(() => window.Onboarding.start(), 700);
    },
  };

  // Every page that has a sidebar loads this file, so this is where a tour in
  // progress comes back after a click navigated away.
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', resumeTour, { once: true });
  } else {
    resumeTour();
  }
})();
