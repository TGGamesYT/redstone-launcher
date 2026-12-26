// Choosing HOW to make a new instance or server, before choosing what goes in
// it.
//
// "New instance" used to open the full creator straight away — name, version,
// loader, RAM, arguments — which is the right screen for maybe a quarter of the
// instances anyone actually makes. Most start from a modpack, a mod, a pack
// file, or another launcher. Those are offered first, in the same picker style
// as the sync-from-instance chooser in Settings, and the hand-built route is
// one of the four rather than the only one.
//
//   window.NewInstance.choose({
//     target: 'instance' | 'server',
//     onCustom(prefill),     // open the ordinary creator (prefill may be null)
//     onImportFile(),        // upload a .mrpack / CurseForge .zip
//   })
//
// `prefill` is { name, icon, version, loader, loaderVersion, projectId } when
// the user started from a mod, so the creator opens already filled in with that
// mod's name, icon and newest supported version.
(function () {
  if (window.NewInstance) return;
  const { ipcRenderer } = require('electron');

  function ensureStyle() {
    if (document.getElementById('ni-style')) return;
    const s = document.createElement('style');
    s.id = 'ni-style';
    s.textContent = `
      /* The darkening and the blur live on their own element, NOT on each
         step. Each step replaces the one before it, so when they carried the
         blur themselves it went away with the step that was leaving and came
         back with the one arriving -- the page behind visibly snapped sharp
         and then blurred again half a second later, both going forward to the
         loader and coming back to the versions. The backdrop stays put for as
         long as any step is open and only the card inside changes. */
      .ni-backdrop { position:fixed; inset:var(--bar-top,38px) 0 var(--bar-bottom,0px) var(--bar-left,70px); z-index:5399;
        border-top-left-radius:var(--border-radius, 8px);
        background:rgba(0,0,0,0.55); backdrop-filter:blur(4px); -webkit-backdrop-filter:blur(4px); }
      .ni-overlay { position:fixed; inset:var(--bar-top,38px) 0 var(--bar-bottom,0px) var(--bar-left,70px); display:flex; align-items:center; justify-content:center;
        border-top-left-radius:var(--border-radius, 8px); z-index:5400; }
      .ni-card { background:linear-gradient(135deg, var(--third-color), color-mix(in srgb, var(--third-color) 80%, black));
        border:2px solid var(--border-dark); border-radius:var(--border-radius); padding:18px; width:560px; max-width:94%;
        max-height:86vh; display:flex; flex-direction:column; box-shadow:0 18px 60px rgba(0,0,0,0.7); }
      .ni-head { display:flex; align-items:center; justify-content:space-between; margin-bottom:4px; }
      .ni-head h2 { margin:0; font-size:1.1em; }
      .ni-head button { background:none; border:none; color:var(--text-color); cursor:pointer; font-size:16px; }
      .ni-sub { margin:0 0 12px; font-size:12px; opacity:0.8; line-height:1.5; }
      .ni-list { overflow-y:auto; flex:1; min-height:0; display:flex; flex-direction:column; gap:8px; }
      .ni-row { display:flex; align-items:center; gap:12px; padding:12px 14px; cursor:pointer;
        background:linear-gradient(135deg, color-mix(in srgb, var(--secondary-color) 50%, black) 0%, var(--menu-bg) 100%);
        border:2px solid var(--border-dark); border-radius:var(--border-radius); transition:var(--smooth-transition); }
      .ni-row:hover { border-color:var(--base-color); }
      .ni-row > i { font-size:26px; opacity:0.85; flex:0 0 26px; }
      .ni-row img { width:44px; height:44px; flex:0 0 44px; border-radius:8px; object-fit:cover; background:var(--very-dark); }
      .ni-row .t { font-size:14px; }
      .ni-row .d { font-size:11px; opacity:0.72; margin-top:2px; line-height:1.45; }
      .ni-row .tag { font-size:10px; text-transform:uppercase; letter-spacing:0.04em; opacity:0.7;
        border:1px solid var(--border-dark); border-radius:6px; padding:2px 6px; margin-left:auto; flex:0 0 auto; }
      .ni-search { width:100%; box-sizing:border-box; padding:9px 12px; margin-bottom:10px;
        border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--very-dark); color:var(--text-color); font-family:var(--text-font); }
      .ni-head .ni-title { display:flex; align-items:center; gap:6px; }
      .ni-head .ni-back { font-size:22px; line-height:1; padding:0 4px; opacity:0.8; }
      .ni-head .ni-back:hover { opacity:1; }
      .ni-actions { display:flex; gap:8px; justify-content:flex-end; margin-top:14px; }
      /* One layout for every step: the left slot is Back (or Cancel on a
         first page), everything else is on the right. */
      .ni-actions .ni-backBtn, .ni-actions .ni-cancel { margin-right:auto; }
      .ni-actions button { padding:8px 16px; border:1px solid var(--border-dark); background:var(--menu-bg);
        color:var(--text-color); border-radius:var(--border-radius); cursor:pointer; font-family:var(--text-font); }
      .ni-empty { opacity:0.7; padding:24px 4px; font-size:13px; line-height:1.6; }

      /* Cloning a project: a form rather than a list of things to click. */
      .ni-clone { display:flex; flex-direction:column; padding:4px 2px; }
      .ni-clone label, .ni-token label { font-size:12px; opacity:0.75; margin-bottom:4px; display:block; }
      .ni-clone input, .ni-token input { width:100%; box-sizing:border-box; padding:8px 10px;
        background:var(--menu-bg); color:var(--text-color);
        border:1px solid var(--border-dark); border-radius:var(--border-radius);
        font-family:var(--text-font); font-size:13px; }
      .ni-where { font-size:12px; opacity:0.75; margin-top:6px; display:flex; gap:10px;
        align-items:baseline; flex-wrap:wrap; word-break:break-all; }
      .ni-note { font-size:12px; opacity:0.78; line-height:1.55; }
      /* A small button of its own. It used to be text in the accent colour,
         which is the colour of the dialog it sits in, so it vanished. */
      .ni-linkish { border:none; padding:3px 10px; cursor:pointer; font-size:12px;
        border-radius:var(--border-radius); font-family:var(--text-font);
        color:var(--text-color); background:color-mix(in srgb, var(--text-color) 16%, transparent); }
      .ni-linkish:hover { background:color-mix(in srgb, var(--text-color) 26%, transparent); }
      .ni-switch { display:flex; align-items:center; gap:10px; padding:8px 10px; margin:4px 0; cursor:pointer;
        border-radius:var(--border-radius); background:color-mix(in srgb, var(--text-color) 7%, transparent); }
      .ni-switch img { width:28px; height:28px; object-fit:contain; border-radius:6px; }
      .ni-switch input { order:3; margin-left:auto; width:18px; height:18px; accent-color:var(--base-color); }
      .ni-switch .ni-sw-body { display:flex; flex-direction:column; min-width:0; }
      .ni-switch .t { font-size:13.5px; }
      .ni-switch .d { font-size:11.5px; opacity:.72; }
      .ni-label { font-size:12px; opacity:.7; margin:12px 0 4px; text-transform:uppercase; letter-spacing:.04em; }
      .ni-allmods { margin-top:12px; }
      .ni-allmods summary { cursor:pointer; font-size:13px; opacity:.85; padding:6px 0; }
      .ni-fin .ni-addbtn { display:flex; align-items:center; justify-content:center; gap:8px; width:100%;
        margin-top:10px; padding:10px 12px; border:1px dashed var(--border-dark); border-radius:var(--border-radius);
        background:var(--menu-bg); color:var(--text-color); font-family:var(--text-font); cursor:pointer; }
      .ni-fin .ni-addbtn:hover { border-color:var(--secondary-color); background:var(--menu-hover-bg); }
      .ni-fin .ni-addbtn .material-icons { font-size:18px; }
      .ni-fin .ni-setup { justify-content:flex-start; text-align:left; margin-top:12px; }
      .ni-fin .ni-setup .ni-setup-t { display:flex; flex-direction:column; min-width:0; text-transform:none; }
      .ni-fin .ni-setup b { font-size:13px; } .ni-fin .ni-setup small { font-size:11px; opacity:0.7; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      /* Where the shell's page frame is -- the whole window, the bars drawn
         over it -- so the browser inside lays out exactly as it does there. */
      .ni-collect { position:fixed; inset:0; z-index:100000; }
      .ni-collect iframe { position:absolute; inset:0; width:100%; height:100%; border:0; background:transparent; }
      .ni-collect-bar { position:absolute; left:calc(var(--bar-left,70px) + 24px); right:24px; bottom:18px; display:flex; align-items:center;
        gap:10px; padding:10px 12px 10px 16px; border:2px solid var(--border-dark); border-radius:var(--border-radius);
        background:linear-gradient(135deg, var(--third-color), color-mix(in srgb, var(--third-color) 80%, black));
        box-shadow:0 10px 40px rgba(0,0,0,0.6); }
      .ni-collect-bar .t { flex:1; font-size:13px; }
      .ni-collect-bar button { padding:8px 16px; border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--base-color); color:var(--text-color); font-family:var(--text-font); cursor:pointer; }
      .ni-collect-bar button.ghost { background:var(--menu-bg); }
      .ni-fin .ni-x-small { margin-left:8px; flex:0 0 auto; border:none; background:transparent; color:var(--text-color);
        opacity:.6; cursor:pointer; font-size:13px; padding:2px 6px; border-radius:6px; }
      .ni-fin .ni-x-small:hover { opacity:1; background:var(--menu-bg); }
      .ni-fin label.ni-switch { display:flex; font-size:inherit; text-transform:none; letter-spacing:normal;
        opacity:1; margin:0; }
      .ni-fin .ni-contents .list li .t { flex:1; }
      .ni-fin .lp-creator > label { display:block; font-size:11px; text-transform:uppercase; letter-spacing:0.05em;
        opacity:0.65; margin-bottom:6px; }
      .ni-dev-tabs { margin-bottom:12px; }
      .ni-log { font-family:ui-monospace, Consolas, monospace; font-size:11px; line-height:1.5;
        white-space:pre-wrap; margin:10px 0 0; padding:8px 10px; max-height:180px; overflow:auto;
        background:var(--very-dark); border-radius:var(--border-radius); }

      /* The version / loader cards: the wiki banner behind, the version's own
         rendered icon on top of it, the name under that. */
      /* The version and loader pages are the whole job, not a dialog off to
         one side, so they take the window rather than a box in the middle. */
      .ni-card.wide { width:calc(100% - 56px); max-width:none; height:calc(100% - 56px); max-height:none; }
      .ni-cards { display:grid; grid-template-columns:repeat(auto-fill, minmax(190px, 1fr)); gap:12px;
        overflow-y:auto; flex:1; min-height:0; padding:2px; align-content:start; }
      .ni-tile { position:relative; height:132px; border:2px solid var(--border-dark);
        border-radius:var(--border-radius); overflow:hidden; cursor:pointer;
        background:var(--very-dark); transition:var(--smooth-transition); }
      .ni-tile:hover { border-color:var(--base-color); }
      .ni-tile.sel { border-color:var(--base-color); box-shadow:0 0 0 2px color-mix(in srgb, var(--base-color) 60%, transparent); }
      .ni-tile .bg { position:absolute; inset:0; background-size:cover; background-position:center;
        opacity:0; transition:opacity 0.25s ease; }
      .ni-tile .bg.on { opacity:1; }
      /* Readable names over whatever the banner happens to be. */
      .ni-tile .veil { position:absolute; inset:0; background:linear-gradient(180deg,
        rgba(0,0,0,0.25) 0%, rgba(0,0,0,0.35) 45%, rgba(0,0,0,0.78) 100%); }
      .ni-tile .inner { position:absolute; inset:0; display:flex; flex-direction:column;
        align-items:center; justify-content:center; gap:6px; padding:8px; text-align:center; }
      /* Pixel art, every one of them (the loaders, the blocks), scaled to
         whatever the card has room for -- smoothed, that came out blurred. */
      .ni-tile .inner img { width:54px; height:54px; object-fit:contain; image-rendering:pixelated;
        filter:drop-shadow(0 2px 4px rgba(0,0,0,0.7)); }
      .ni-tile .n { font-size:16px; font-weight:600; text-shadow:0 1px 3px rgba(0,0,0,0.9); }
      .ni-tile .s { font-size:11px; opacity:0.85; text-shadow:0 1px 3px rgba(0,0,0,0.9); }
      /* The snapshot card is the odd one out and says so. */
      .ni-tile.wide { grid-column:span 2; }

      /* A page with a handful of cards and no more coming -- the loaders.
         There are five of them, so a grid sized for a hundred releases left
         them huddled in the top-left corner of a window-sized page. These
         share the page out instead: one row, a column each, full height.
         --cols is the number of them, set when the page is built. */
      /* A column each, up to a point. Four tiles across a wide page look
         right; eight are slivers, which is what happened as soon as a
         server's plugin kinds were offered alongside the mod loaders. So the
         columns are capped and anything past that wraps onto another line --
         still filling the page, just over two rows instead of one. */
      .ni-cards.fill { grid-template-columns:repeat(min(var(--cols, 3), 4), 1fr);
        grid-auto-rows:1fr; align-content:stretch; overflow-y:auto; }
      .ni-cards.fill .ni-tile { height:auto; min-height:132px; }
      /* Below this a column each is too thin to read, so they wrap sooner. */
      @media (max-width: 1000px) {
        .ni-cards.fill { grid-template-columns:repeat(auto-fit, minmax(190px, 1fr)); grid-auto-rows:minmax(132px, 1fr); }
      }
      /* The art has the room now, so it takes it -- a logo the size of a
         thumbnail in a card this big just looks lost in it. */
      .ni-cards.fill .ni-tile .inner { gap:14px; }
      .ni-cards.fill .ni-tile .inner img { width:auto; height:auto; max-width:76%; max-height:38%;
        min-width:54px; aspect-ratio:1; object-fit:contain; }
      .ni-cards.fill .ni-tile .n { font-size:20px; }
      .ni-cards.fill .ni-tile .s { font-size:12.5px; }
      /* The veil is a gradient down to black for a banner with a name across
         the bottom of it. These are twice as tall and the name is in the
         middle, so it darkens towards the middle instead. */
      .ni-cards.fill .ni-tile .veil { background:radial-gradient(ellipse at 50% 55%,
        rgba(0,0,0,0.62) 0%, rgba(0,0,0,0.42) 45%, rgba(0,0,0,0.22) 100%); }
      .ni-plain { display:flex; align-items:center; justify-content:space-between; gap:10px;
        padding:9px 12px; cursor:pointer; border-bottom:1px solid color-mix(in srgb, var(--border-dark) 60%, transparent); }
      .ni-plain:last-child { border-bottom:none; }
      .ni-plain:hover { background:var(--menu-hover-bg, rgba(255,255,255,0.06)); }
      .ni-plain.sel { background:var(--base-color); }
      .ni-plain .m { font-size:11px; opacity:0.75; }
      .ni-plainlist { overflow-y:auto; flex:1; min-height:0; border:1px solid var(--border-dark);
        border-radius:var(--border-radius); }

      /* The last page: what is about to be made, and the few things worth
         changing before it is. */
      /* Two halves of a window-sized page, both of them stretching to the
         bottom of it: the icon is the thing being made, so it gets to be the
         size of the space rather than a thumbnail with a field of empty
         underneath it. */
      /* The two halves are a composition down the middle of the page rather
         than two columns stretched to the bottom of it: an icon in a tall
         empty frame looked like something had failed to load. */
      .ni-fin { display:flex; gap:30px; align-items:center; justify-content:center;
        overflow-y:auto; flex:1; min-height:0; padding:4px 2px; }
      /* Stretched, so its height is a real number for the square below to be
         measured against. */
      .ni-fin .pic { flex:0 1 48%; max-width:520px; min-width:150px; display:flex; flex-direction:column;
        gap:10px; align-self:stretch; justify-content:center; }
      /* Square, as big as the page allows, and the icon fills it -- it is a
         64px image shown at 400, which is exactly what the instance it is
         about to become will do with it. Its side is set in JS, by fitShot:
         a square that fits BOTH the width of the column and the height left
         in it is one axis too many for CSS, and the rule that used to clamp
         the height silently did nothing -- a percentage against a column of
         automatic height resolves to none -- which is why the page ended up a
         few pixels too tall and scrolled. */
      .ni-fin .pic .shot { flex:0 0 auto; align-self:center; box-sizing:border-box; display:flex;
        align-items:center; justify-content:center; padding:14px;
        border:2px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--very-dark); }
      .ni-fin .pic .shot img { width:100%; height:100%; object-fit:contain; image-rendering:pixelated; }
      .ni-fin .pic button { width:100%; padding:10px 12px; border:1px solid var(--border-dark);
        background:var(--menu-bg); color:var(--text-color); border-radius:var(--border-radius);
        cursor:pointer; font-family:var(--text-font); }
      .ni-fin .pic button:hover { border-color:var(--base-color); }
      /* Name and loader at the TOP of the column, with what is about to be
         installed filling the room under them -- rather than the two fields
         floating in the middle of an empty half. */
      .ni-fin .fields { flex:1; min-width:0; display:flex; flex-direction:column; gap:18px;
        justify-content:flex-start; align-self:stretch; min-height:0; }
      /* The mods the pack brings, or the one mod this instance is being made
         for. Scrolls on its own so a 200-mod pack does not stretch the page. */
      .ni-fin .ni-contents { flex:1; min-height:0; display:flex; flex-direction:column; }
      .ni-fin .ni-contents .list { flex:1; min-height:0; overflow-y:auto; margin:0; padding:6px;
        list-style:none; border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--very-dark); }
      /* The same row a mod gets everywhere else in the launcher: its icon,
         its name, and what kind of thing it is -- rather than a bare list of
         file names. */
      .ni-fin .ni-contents .list li { display:flex; align-items:center; gap:10px; padding:6px 8px;
        font-size:13px; border-radius:var(--border-radius); }
      .ni-fin .ni-contents .list li + li { margin-top:4px; }
      .ni-fin .ni-contents .list li img { width:32px; height:32px; flex:0 0 32px; border-radius:6px;
        object-fit:cover; background:var(--menu-bg); }
      .ni-fin .ni-contents .list li .t { min-width:0; overflow:hidden; text-overflow:ellipsis;
        white-space:nowrap; }
      .ni-fin .ni-contents .list li .k { margin-left:auto; flex:0 0 auto; font-size:10px; opacity:0.7;
        text-transform:uppercase; letter-spacing:0.04em;
        border:1px solid var(--border-dark); border-radius:6px; padding:2px 6px; }
      .ni-fin .ni-contents .note { font-size:12px; opacity:0.7; padding:8px 2px; }
      .ni-fin label { display:block; font-size:11px; text-transform:uppercase; letter-spacing:0.05em;
        opacity:0.65; margin-bottom:6px; }
      .ni-fin input[type=text] { width:100%; box-sizing:border-box; padding:13px 14px; margin:0;
        border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--very-dark); color:var(--text-color); font-family:var(--text-font); font-size:17px; }
      .ni-chips { display:flex; gap:12px; flex-wrap:wrap; }
      .ni-chip { display:flex; align-items:center; gap:10px; padding:11px 15px; cursor:pointer; flex:1 1 180px;
        border:2px solid var(--border-dark); border-radius:var(--border-radius); background:var(--menu-bg);
        transition:var(--smooth-transition); }
      .ni-chip:hover { border-color:var(--base-color); }
      .ni-chip img { width:34px; height:34px; object-fit:contain; image-rendering:pixelated; }
      .ni-chip .k { font-size:10px; text-transform:uppercase; letter-spacing:0.05em; opacity:0.6; }
      .ni-chip .v { font-size:16px; }
      /* What clicking it does, said once per chip rather than only in a
         tooltip nobody hovers long enough to see. */
      .ni-chip .c { font-size:10px; opacity:0.55; margin-left:auto; flex:0 0 auto; }
      .ni-fin .ni-note { font-size:13px; opacity:0.75; line-height:1.6; }`;
    document.head.appendChild(s);
  }

  /**
   * One screen of the chooser.
   *
   * `onBack` makes this screen a step in a sequence rather than a dead end:
   * Back returns to the screen that opened it, while ✕ and clicking away
   * still mean "I have changed my mind about the whole thing" and close
   * everything. Without it, picking "a modpack or a mod" and then deciding
   * against it dropped you all the way out and you had to start again.
   */
  // Only ever one of these on screen. Each step closes the one before it, but
  // the + button can be clicked again while one is already open -- and used to
  // stack a second, identical chooser on top of the first.
  let openShell = null;

  // The one backdrop, kept for as long as any step is on screen. Taking it
  // down is deferred a couple of frames so that a step closing in order to
  // open the next one never leaves the page unblurred in between; whoever
  // opens next cancels the removal.
  let backdropEl = null;
  let backdropGoing = null;
  function showBackdrop() {
    if (backdropGoing) { clearTimeout(backdropGoing); backdropGoing = null; }
    if (backdropEl && backdropEl.isConnected) return;
    backdropEl = document.createElement('div');
    backdropEl.className = 'ni-backdrop';
    document.body.appendChild(backdropEl);
  }
  function hideBackdrop() {
    if (backdropGoing) clearTimeout(backdropGoing);
    backdropGoing = setTimeout(() => {
      backdropGoing = null;
      // Something opened again while this was pending.
      // One that is still fading out is on its way, not on screen.
      if (document.querySelector('.ni-overlay:not([data-rlm-closing])')) return;
      if (backdropEl) { backdropEl.remove(); backdropEl = null; }
    }, 80);
  }

  // Where each step was scrolled to, so coming back to it lands where it was
  // left rather than at the top. Going down a long version list, opening one
  // and pressing Back used to mean finding your place again every time.
  const scrollMemory = new Map();
  function rememberScroll(key, list) {
    if (!key || !list) return;
    list.addEventListener('scroll', () => scrollMemory.set(key, list.scrollTop), { passive: true });
  }
  function restoreScroll(key, list) {
    if (!key || !list) return;
    const at = scrollMemory.get(key);
    if (!at) return;
    // After the rows are in and the browser has laid them out.
    requestAnimationFrame(() => { requestAnimationFrame(() => { list.scrollTop = at; }); });
  }

  // ── A creator left half-way ────────────────────────────────────────────
  // Going to another page while making an instance used to throw away
  // everything picked so far. What has been chosen is kept in the main
  // process instead (instanceDraft:set), shown as a see-through instance
  // pinned to the top of the instances page and the sidebar, and picked back
  // up from there (NewInstance.resume). Closing the creator -- ✕, Cancel,
  // clicking away -- is what throws it away, and making the instance.
  //
  // A step closes itself on its way to the next one, which then saves the
  // draft again; so clearing waits a moment, and a save cancels it.
  // An instance's draft and a server's are kept apart (instanceDraft and
  // serverDraft): each is shown on its own page, and both can be waiting.
  // `target` is whichever flow is open, set as it opens.
  const Draft = (() => {
    let clearTimer = null;
    const channel = (t) => (t === 'server' ? 'serverDraft:set' : 'instanceDraft:set');
    const send = (d, t) => {
      try { ipcRenderer.invoke(channel(t), d ? JSON.parse(JSON.stringify(d)) : null).catch(() => { }); } catch { }
    };
    const api = {
      target: 'instance',
      save(d) { clearTimeout(clearTimer); clearTimer = null; api.target = d.target || 'instance'; send(d, api.target); },
      clearSoon() { clearTimeout(clearTimer); const t = api.target; clearTimer = setTimeout(() => { clearTimer = null; send(null, t); }, 200); },
      clearNow(t) { clearTimeout(clearTimer); clearTimer = null; send(null, t || api.target); },
    };
    return api;
  })();

  const shell = (title, sub, opts = {}) => {
    ensureStyle();
    showBackdrop();
    // The step that is leaving fades out while the one arriving rises in,
    // rather than being taken away first and leaving a blurred empty screen
    // for the length of the incoming animation. ModalFX makes a closing
    // overlay click-through and marks it, so neither a stray click nor
    // anything reading the page can land on the one that is going.
    document.querySelectorAll('.ni-overlay').forEach(x => {
      // One already on its way out is left to finish: asking ModalFX to close
      // it a second time gets an immediate "already closing" and removes it
      // on the spot, which is the very snap this is here to avoid.
      if (x.dataset.rlmClosing) return;
      if (window.ModalFX) window.ModalFX.close(x, () => x.remove());
      else x.remove();
    });
    openShell = null;
    const ov = document.createElement('div');
    ov.className = 'ni-overlay';
    const card = document.createElement('div');
    card.className = 'ni-card' + (opts.wide ? ' wide' : '');
    card.innerHTML = `
      <div class="ni-head">
        <div class="ni-title"><button class="ni-back" style="display:none" title="Back">‹</button><h2></h2></div>
        <button class="ni-x" title="Close">✕</button>
      </div>
      <p class="ni-sub"></p>
      <div class="ni-list"></div>
      <div class="ni-actions"><button class="ni-backBtn" style="display:none">Back</button><button class="ni-cancel">Cancel</button></div>`;
    card.querySelector('h2').textContent = title;
    card.querySelector('.ni-sub').textContent = sub;
    ov.appendChild(card);
    document.body.appendChild(ov);
    openShell = ov;
    const close = () => {
      if (openShell === ov) openShell = null;
      if (window.ModalFX) window.ModalFX.close(ov, () => { ov.remove(); hideBackdrop(); });
      else { ov.remove(); hideBackdrop(); }
    };
    const back = typeof opts.onBack === 'function'
      ? () => { close(); opts.onBack(); }
      : null;
    // Closed by the user, not on the way to another step: the draft goes.
    const giveUp = () => { close(); Draft.clearSoon(); };
    card.querySelector('.ni-x').onclick = giveUp;
    ov.addEventListener('mousedown', e => { if (e.target === ov) giveUp(); });
    if (back) {
      for (const sel of ['.ni-back', '.ni-backBtn']) {
        const b = card.querySelector(sel);
        b.style.display = '';
        b.onclick = back;
      }
      // A step with a way back has Back and nothing else in that slot: a
      // Cancel beside it did the same thing. ✕ and clicking away still mean
      // "I have changed my mind about all of it".
      card.querySelector('.ni-cancel').remove();
    } else {
      card.querySelector('.ni-cancel').onclick = giveUp;
    }
    return { ov, card, list: card.querySelector('.ni-list'), close, back };
  };

  function row(list, { icon, img, title, desc, tag, onClick }) {
    const el = document.createElement('div');
    el.className = 'ni-row';
    if (img) {
      const i = document.createElement('img');
      i.src = img;
      i.onerror = () => { i.style.visibility = 'hidden'; };
      el.appendChild(i);
    } else if (icon) {
      const i = document.createElement('i');
      i.className = 'material-icons';
      i.textContent = icon;
      el.appendChild(i);
    }
    const body = document.createElement('div');
    body.style.minWidth = '0';
    body.style.flex = '1';
    const t = document.createElement('div'); t.className = 't'; t.textContent = title;
    const d = document.createElement('div'); d.className = 'd'; d.textContent = desc || '';
    body.append(t, d);
    el.appendChild(body);
    if (tag) {
      const g = document.createElement('div');
      g.className = 'tag';
      g.textContent = tag;
      el.appendChild(g);
    }
    el.onclick = onClick;
    list.appendChild(el);
    return el;
  }

  const fmtDownloads = (n) => {
    n = Number(n) || 0;
    if (n >= 1e6) return (n / 1e6).toFixed(n >= 1e7 ? 0 : 1) + 'M downloads';
    if (n >= 1e3) return (n / 1e3).toFixed(n >= 1e4 ? 0 : 1) + 'K downloads';
    return n + ' downloads';
  };

  // ── Search ────────────────────────────────────────────────────────────────
  // Modpacks and mods together, modpacks first because that is overwhelmingly
  // what someone making a new instance is looking for, each set sorted by
  // downloads. Modrinth's facets take a list-of-lists: the inner list is OR,
  // the outer is AND.
  // Both sites, because plenty of packs are only on one of them and a search
  // that quietly covered half of what exists looked like the pack was gone.
  // Each hit is flattened to the same handful of fields so the list and the
  // click do not care where it came from.
  const CF_WORKER = 'https://curseforge.tgdoescode.workers.dev';
  // 5 is their "Bukkit Plugins" class, which is where a server's plugins are.
  const CF_CLASS = { modpack: 4471, mod: 6, plugin: 5 };

  async function searchModrinth(query, type, limit) {
    const url = new URL('https://api.modrinth.com/v2/search');
    url.searchParams.set('query', query || '');
    url.searchParams.set('facets', JSON.stringify([[`project_type:${type}`]]));
    url.searchParams.set('index', 'downloads');
    url.searchParams.set('limit', String(limit));
    const res = await fetch(url, { headers: { Accept: 'application/json' } });
    if (!res.ok) throw new Error(`Modrinth returned HTTP ${res.status}`);
    const j = await res.json();
    return (j.hits || []).map(h => ({
      source: 'modrinth', type,
      id: h.project_id || h.slug, title: h.title, description: h.description,
      icon: h.icon_url || null, downloads: h.downloads || 0, raw: h,
    }));
  }

  async function searchCurseforge(query, type, limit) {
    const res = await fetch(`${CF_WORKER}/search`, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({
        gameId: 432, classId: CF_CLASS[type], searchFilter: query || '',
        sortField: 6, sortOrder: 'desc', pageSize: limit, index: 0,   // 6 = total downloads
      }),
    });
    if (!res.ok) throw new Error(`CurseForge returned HTTP ${res.status}`);
    const j = await res.json();
    return (j.data || []).map(m => ({
      source: 'curseforge', type,
      id: m.id, title: m.name, description: m.summary,
      icon: (m.logo && m.logo.url) || null, downloads: m.downloadCount || 0, raw: m,
    }));
  }

  // One list, most downloaded first whatever it is -- modpacks used to come
  // first regardless, so a mod with many times the downloads sat under all of
  // them. And a project on both sites under the same name is one row: it is
  // installed from Modrinth, and its downloads are both sites' together.
  const sameName = (t) => String(t || '').toLowerCase().replace(/[^a-z0-9]+/g, '');
  function mergeSites(hits) {
    const byKey = new Map();
    const out = [];
    for (const h of hits) {
      const key = h.type + ':' + sameName(h.title);
      const was = sameName(h.title) && byKey.get(key);
      if (was && was.source !== h.source && !was.alsoOn) {
        const keep = was.source === 'modrinth' ? was : h;
        const other = keep === was ? h : was;
        const merged = { ...keep, downloads: (was.downloads || 0) + (h.downloads || 0), alsoOn: other,
          icon: keep.icon || other.icon, description: keep.description || other.description };
        out[out.indexOf(was)] = merged;
        byKey.set(key, merged);
        continue;
      }
      if (!was) byKey.set(key, h);
      out.push(h);
    }
    return out.sort((a, b) => (b.downloads || 0) - (a.downloads || 0));
  }

  // One site being down, or blocked, should not take the other with it.
  const searchBoth = (query, type, limit) => Promise.all([
    searchModrinth(query, type, limit).catch(e => ({ error: e })),
    searchCurseforge(query, type, limit).catch(e => ({ error: e })),
  ]).then(([a, b]) => {
    const hits = [].concat(Array.isArray(a) ? a : [], Array.isArray(b) ? b : []);
    if (!Array.isArray(a) && !Array.isArray(b)) throw (a.error || b.error);
    return hits.sort((x, y) => y.downloads - x.downloads);
  });

  // CurseForge numbers its loaders. 0 is "any".
  const CF_LOADERS = { 1: 'forge', 2: 'cauldron', 3: 'liteloader', 4: 'fabric', 5: 'quilt', 6: 'neoforge' };

  async function curseforgeFiles(projectId) {
    const res = await fetch(`${CF_WORKER}/files?projectID=${encodeURIComponent(projectId)}`);
    if (!res.ok) return [];
    const j = await res.json();
    // Dressed as a Modrinth version, which is the shape the rest of the
    // launcher already speaks. The download link is deliberately absent: it
    // has to be asked for per file, and only when one is actually chosen.
    return (Array.isArray(j.data) ? j.data : []).map(f => ({
      source: 'curseforge',
      name: f.displayName || f.fileName,
      version_number: f.fileName,
      date_published: f.fileDate,
      game_versions: (f.gameVersions || []).filter(v => /^\d/.test(v)),
      loaders: (f.gameVersions || []).filter(v => !/^\d/.test(v)).map(v => v.toLowerCase()),
      files: [{ url: null, filename: f.fileName, cf: { projectID: projectId, fileID: f.id, fileName: f.fileName } }],
    }));
  }

  async function openSearch(opts) {
    // Most servers run plugins rather than mods, so a server's search looks
    // for those as well -- starting a server from a plugin was not possible
    // at all, which left out the commonest way anybody starts one.
    const forServer = opts.target === 'server';
    const { ov, card, list, close } = shell(
      forServer ? 'Find a modpack, plugin or mod for the server' : 'Find a modpack or mod',
      forServer
        ? 'Modrinth and CurseForge. Modpacks first, then plugins, then mods, each sorted by '
          + 'downloads. Picking one sets a server up for it.'
        : 'Modrinth and CurseForge. Modpacks first, then mods, each sorted by downloads. '
          + 'Picking a mod sets an instance up for it.',
      { onBack: opts.onBack }
    );
    const input = document.createElement('input');
    input.className = 'ni-search';
    input.type = 'text';
    input.placeholder = forServer ? 'Search modpacks, plugins and mods…' : 'Search modpacks and mods…';
    card.querySelector('.ni-sub').after(input);
    setTimeout(() => input.focus(), 0);
    // Other ways in that belong beside the search -- the Modded page puts
    // importing a file, or an instance from another launcher, here.
    if (Array.isArray(opts.extraActions) && opts.extraActions.length) {
      const actions = card.querySelector('.ni-actions');
      for (const a of opts.extraActions) {
        const b = document.createElement('button');
        b.type = 'button';
        b.innerHTML = `<i class="material-icons" style="font-size:16px;vertical-align:-3px;margin-right:4px;">${a.icon || ''}</i>`;
        b.appendChild(document.createTextNode(a.label));
        b.onclick = () => a.onClick(close);
        actions.appendChild(b);
      }
    }

    let seq = 0;
    async function run() {
      const mine = ++seq;
      const q = input.value.trim();
      list.innerHTML = '<div class="ni-empty">Searching…</div>';
      let packs = [], plugins = [], mods = [];
      try {
        [packs, plugins, mods] = await Promise.all([
          searchBoth(q, 'modpack', 20),
          forServer ? searchBoth(q, 'plugin', 20) : Promise.resolve([]),
          searchBoth(q, 'mod', 20),
        ]);
      } catch (err) {
        if (mine !== seq) return;
        list.innerHTML = '';
        const e = document.createElement('div');
        e.className = 'ni-empty';
        e.textContent = `Couldn't search: ${err.message}`;
        list.appendChild(e);
        return;
      }
      if (mine !== seq) return;   // a later keystroke won
      list.innerHTML = '';
      const all = mergeSites(packs.concat(plugins, mods));
      if (!all.length) {
        const e = document.createElement('div');
        e.className = 'ni-empty';
        e.textContent = q ? `Nothing found for "${q}".` : 'Nothing found.';
        list.appendChild(e);
        return;
      }
      for (const p of all) {
        row(list, {
          img: p.icon || undefined,
          icon: p.icon ? undefined : (p.type === 'modpack' ? 'inventory_2' : p.type === 'plugin' ? 'power' : 'extension'),
          title: p.title,
          desc: `${fmtDownloads(p.downloads)} · ${p.description || ''}`,
          // Which site it is from matters: the same pack is often on both,
          // under slightly different names and versions.
          tag: `${p.type} · ${p.alsoOn ? 'Modrinth + CurseForge' : p.source === 'curseforge' ? 'CurseForge' : 'Modrinth'}`,
          onClick: () => pick(p),
        });
      }
    }

    // Every published build of a project, in Modrinth's shape whichever site
    // it is from, newest first.
    async function versionsOf(project) {
      if (project.source === 'curseforge') {
        const files = await curseforgeFiles(project.id);
        return files.sort((a, b) => new Date(b.date_published) - new Date(a.date_published));
      }
      try {
        const res = await fetch(`https://api.modrinth.com/v2/project/${project.id}/version`);
        return res.ok ? await res.json() : [];
      } catch { return []; }
    }

    async function pick(project) {
      let versions = [];
      try { versions = await versionsOf(project); } catch { /* reported below */ }

      if (project.type === 'modpack') {
        // The modpack picker already knows how to choose a version and whether
        // to build an instance or a server.
        if (!versions.length) {
          return uiAlert("That modpack has no downloadable versions.", 'Nothing to install');
        }
        close();
        const asProject = { title: project.title, id: project.id, icon_url: project.icon, source: project.source };
        window.ModpackInstall.open(asProject, versions, {
          // A modpack gets the same last page a mod does: what is about to be
          // made, with a chance to name it and give it an icon first.
          onChoose: (picked) => window.NewInstance.finalizePack(picked, {
            onBack: () => window.ModpackInstall.open(asProject, versions, { onChoose: null }),
          }),
        });
        return;
      }

      // A mod: the creator should only offer what this mod actually has builds
      // for, so collect EVERY version and loader it supports, not just the
      // newest — picking anything outside that set makes an instance the mod
      // cannot run in.
      if (!versions.length) {
        close();
        return uiAlert('That mod has no published versions to build an instance around.', 'Nothing to install');
      }
      const supportedVersions = new Set();
      const supportedLoaders = new Set();
      for (const v of versions) {
        (v.game_versions || []).forEach(g => supportedVersions.add(g));
        (v.loaders || []).forEach(l => supportedLoaders.add(String(l).toLowerCase()));
      }
      // Default to the newest build's newest game version and first loader.
      const newest = versions[0];
      const gameVersion = (newest.game_versions || []).slice(-1)[0] || null;
      const loader = (newest.loaders || [])[0] || 'vanilla';
      const prefill = {
        name: project.title,
        icon: project.icon || null,
        version: gameVersion,
        loader,
        // Which site the mod comes from decides how it gets installed into the
        // instance once that instance exists.
        source: project.source,
        projectId: project.source === 'modrinth' ? project.id : null,
        curseId: project.source === 'curseforge' ? project.id : null,
        projectTitle: project.title,
        supportedVersions: [...supportedVersions],
        supportedLoaders: [...supportedLoaders],
      };
      // The same version and loader pages as building one by hand, limited to
      // what this mod runs on, and the same last page at the end of them.
      buildFlow(opts, () => openSearch(opts), prefill);
    }

    let timer = null;
    input.addEventListener('input', () => { clearTimeout(timer); timer = setTimeout(run, 350); });
    input.addEventListener('keydown', (e) => { if (e.key === 'Enter') { clearTimeout(timer); run(); } });
    run();   // the top downloads, before anything is typed
    return { ov, close };
  }

  // ── An instance from another launcher ─────────────────────────────────────
  // One instance, picked by clicking it -- not the bulk importer from
  // Settings. Shared by the server chooser's row and the Modded page.
  function fromAnotherLauncher(close, reopen) {
    if (!window.Onboarding) return;
    // The darkened, blurred backdrop stays where it is and the import step
    // goes on top of it; closing this step's own would leave two for the
    // length of the fade.
    const ov = openShell;
    openShell = null;
    if (ov) { if (window.ModalFX) window.ModalFX.close(ov, () => ov.remove()); else ov.remove(); }
    window.Onboarding.openImport(() => hideBackdrop(), {
      single: true,
      backdrop: false,
      onBack: reopen,
      onPick: async (entry) => {
        hideBackdrop();
        if (!entry) return;
        if (!entry.version) {
          return uiAlert('That instance does not say which Minecraft version it is. Type one in and pick it again.',
            'Version needed');
        }
        const res = await ipcRenderer.invoke('import:instance', { entry });
        if (!res || !res.success) {
          return uiAlert('Could not import it: ' + ((res && res.error) || 'unknown error'), 'Import failed');
        }
        if (window.notify) window.notify(`Imported ${entry.name}`, 'success');
        window.location.href = 'instances.html?i=' + encodeURIComponent(res.profileId);
      },
    });
  }

  // ── What kind of instance ─────────────────────────────────────────────────
  // Cards, the same as the version and loader pages: Preset, Modded, Custom,
  // and Dev for anybody with developer mode on.
  // Files from this computer, picked in the system's dialog and told apart
  // by the main process (files:pickLocal), as items for the list on the last
  // page. `local` marks them: they are copied in, not downloaded.
  async function pickLocalFiles(server) {
    const r = await ipcRenderer.invoke('files:pickLocal', { server: !!server }).catch(() => null);
    if (!r || r.canceled) return [];
    if (r.unknown && r.unknown.length && window.notify) {
      window.notify(`Not added -- not a mod, pack, world or schematic: ${r.unknown.join(', ')}`, 'error');
    }
    let files = (r.files || []).map(f => ({ source: 'local', id: f.path, file: f.path, local: true, type: f.type, title: f.title, loaders: f.loaders || null, icon: null }));
    // What each can take: a server has no use for a resource pack, shader or
    // schematic, and an instance none for a server plugin.
    const fits = server ? (f) => ['mod', 'plugin', 'world', 'datapack'].includes(f.type) : (f) => f.type !== 'plugin';
    const wrong = files.filter(f => !fits(f));
    if (wrong.length && window.notify) {
      window.notify(`Not added -- ${server ? 'for players, not a server' : 'a server plugin'}: ${wrong.map(f => f.title).join(', ')}`, 'error');
    }
    files = files.filter(fits);
    // What each mod says it runs on, its own icon, and the Modrinth or
    // CurseForge project it is a build of, when it is one.
    const mods = files.filter(f => f.type === 'mod' || f.type === 'resourcepack' || f.type === 'shader');
    if (mods.length) {
      if (window.notify) window.notify(`Reading ${mods.length === 1 ? mods[0].title : mods.length + ' files'}…`, 'info');
      const info = await ipcRenderer.invoke('files:localInfo', { paths: mods.map(f => f.file) }).catch(() => null);
      const by = new Map(((info && info.files) || []).map(i => [i.path, i]));
      for (const f of mods) {
        const i = by.get(f.file) || [...by.values()].find(x => x && x.path && x.path.replace(/\\/g, '/').endsWith('/' + String(f.file).split(/[\\/]/).pop()));
        if (!i) continue;
        if (i.name) f.title = i.name;
        f.icon = i.icon || (i.remote && i.remote.icon) || null;
        // Both, when the file and its project look different.
        if (i.icon && i.remote && i.remote.icon) f.altIcon = i.remote.icon;
        f.ownVersions = Array.isArray(i.versions) ? i.versions : null;
        f.remote = i.remote || null;
      }
    }
    return files;
  }

  // What a set of picked files can be made into: the Minecraft versions and
  // loaders every mod among them runs on -- its own file, or failing that a
  // build of the same project on Modrinth or CurseForge, which is then what
  // goes in instead (see swapForVersion). null where nothing limits it.
  function localLimits(picked) {
    const mods = picked.filter(f => f.type === 'mod');
    let versions = null, loaders = null;
    const meet = (a, b) => (a === null ? b : b === null ? a : a.filter(x => b.includes(x)));
    for (const f of mods) {
      const own = f.ownVersions;
      const remote = f.remote && f.remote.versions && f.remote.versions.length ? f.remote.versions : null;
      const vs = own && remote ? [...new Set([...own, ...remote])] : (own || remote || null);
      versions = meet(versions, vs);
      const ownL = Array.isArray(f.loaders) && f.loaders.length ? f.loaders : null;
      const remL = f.remote && f.remote.loaders && f.remote.loaders.length ? f.remote.loaders : null;
      const ls = ownL && remL ? [...new Set([...ownL, ...remL])] : (ownL || remL || null);
      loaders = meet(loaders, ls);
    }
    return {
      ...(versions && versions.length ? { supportedVersions: versions } : {}),
      ...(loaders && loaders.length ? { supportedLoaders: loaders } : {}),
    };
  }

  // A picked file the version it is going into does not take: its project's
  // build for that version instead, from wherever the file was found.
  function swapForVersion(extras, version) {
    return extras.map((x) => {
      if (!x || !x.local || !x.remote || !Array.isArray(x.ownVersions)) return x;
      if (x.ownVersions.includes(String(version))) return x;
      return { source: x.remote.source, id: x.remote.id, type: x.type, title: x.title, icon: x.icon, instead: x.file };
    });
  }

  // Pick mods (and the rest) on this computer and go on to the version and
  // loader pages, limited to what they run on. Offered on the Import page
  // and, beside the search, on the Modded one.
  async function startFromLocalFiles(opts, back, close) {
    const server = opts.target === 'server';
    const picked = await pickLocalFiles(server);
    if (!picked.length) return;
    if (close) close();
    const lim = localLimits(picked);
    if (server && picked.some(f => f.type === 'plugin') && !picked.some(f => f.type === 'mod')) {
      lim.supportedLoaders = ['paper', 'purpur', 'folia', 'spigot', 'bukkit'];
    }
    buildFlow(server ? opts : { ...opts, target: 'instance' }, back, { extras: picked, ...lim });
  }
  const filesAction = (opts, back) => ({
    icon: 'folder_open', label: 'From files on this computer',
    onClick: (close) => startFromLocalFiles(opts, back, close),
  });

  // ── A new server: the same cards as an instance's ────────────────────────
  // Modded (a modpack, plugin or mod), Custom (by hand), Import (files on
  // this computer, a pack file), and with developer mode on, Dev (a server
  // with your mod in it, rebuilt into it as you work).
  function chooseServerKind(opts) {
    const reopen = () => window.NewInstance.choose(opts);
    const { list, close } = shell('New server', 'What do you want to start from?', { wide: true });
    list.className = 'ni-cards fill';
    const kinds = [
      {
        name: 'Modded', sub: 'A modpack, a plugin or a mod from Modrinth or CurseForge.',
        icon: 'assets/loaders/fabric.png',
        go: () => { close(); openSearch({ ...opts, onBack: reopen, extraActions: [filesAction(opts, () => openSearch({ ...opts, onBack: reopen }))] }); },
      },
      {
        name: 'Custom', sub: 'Pick the version, what it runs and the rest yourself.',
        icon: 'assets/icons/Java_Edition_icon.png',
        go: () => { close(); buildFlow(opts, reopen, null); },
      },
      {
        name: 'Import', sub: 'Mods, plugins or a world on this computer, or a modpack file.',
        icon: 'assets/icons/Chest_(S)_JE2.png',
        go: () => { close(); openImport(); },
      },
    ];
    function openImport() {
      const { list, close } = shell('Import', 'Bring in what you already have.', { onBack: reopen });
      row(list, {
        icon: 'folder_open',
        title: 'Mods, plugins and worlds from this computer',
        desc: 'Mod or plugin jars, worlds or data packs: pick them, then the version and what the server runs, and they are copied in.',
        // Plugins want a plugin server, mods a loader -- and only the
        // versions and loaders the mods run on.
        onClick: () => startFromLocalFiles(opts, openImport, close),
      });
      row(list, {
        icon: 'folder_zip',
        title: 'A modpack file',
        desc: 'A Modrinth .mrpack or a CurseForge .zip you already have.',
        onClick: () => { close(); opts.onImportFile && opts.onImportFile(openImport); },
      });
    }
    const draw = () => {
      list.innerHTML = '';
      balanceCards(list);
      for (const k of kinds) {
        const t = makeTile({ name: k.name, sub: k.sub, icon: k.icon });
        t.onclick = k.go;
        list.appendChild(t);
      }
    };
    draw();
    ipcRenderer.invoke('get-setting', 'devMode').then((devOn) => {
      if (!devOn || !list.isConnected) return;
      kinds.push({
        name: 'Dev', sub: 'A server with your mod in it, built from its sources and swapped in again whenever it is rebuilt.',
        icon: 'assets/icons/Impulse_Command_Block_JE5_BE2.png',
        go: () => { close(); openServerDev(opts, reopen); },
      });
      draw();
    }).catch(() => { });
  }

  // A dev server: the dev mod half of the instance Developer page. Running
  // a mod project AS a server is the project's own Gradle run, so that half
  // is the instance's only.
  function openServerDev(opts, back) {
    ensureStyle();
    const { list, close } = shell('Developer', 'A server your mod is built into.', { onBack: back });
    const self = () => openServerDev(opts, back);
    row(list, {
      icon: 'folder_open',
      title: 'Mod sources on this computer',
      desc: 'A new server with your mod in it, built from the folder and swapped in again whenever it is rebuilt.',
      onClick: async () => {
        const pick = await ipcRenderer.invoke('devmod:pickFolder').catch(() => null);
        if (!pick || pick.canceled) return;
        close();
        devModInstance(opts, self, pick.root || pick.folder, pick, null);
      },
    });
    row(list, {
      icon: 'cloud_download',
      title: 'Clone one from Git',
      desc: 'Clone a mod\'s repository, then make a server it is built into.',
      onClick: () => { close(); openClone(opts, self, (r) => devModInstance(opts, self, r.dir, null, r.project)); },
    });
  }

  // ── A page of cards, in even rows ────────────────────────────────────────
  // At most four across; past that the cards are shared out between rows as
  // evenly as they go (five is three and two, seven is four and three), and
  // a shorter row's cards are wider, so every row spans the page. A grid of
  // four columns put five cards as four and one, the last alone at a
  // quarter of the width.
  //
  // Done on a grid with as many columns as the row lengths have in common
  // (three and two: six), each card spanning its row's share. Kept up as
  // cards are added or taken away and as the window changes size.
  const gcd = (a, b) => (b ? gcd(b, a % b) : a);
  function balanceCards(list) {
    const lay = () => {
      const cards = [...list.children].filter(c => c.classList.contains('ni-tile'));
      const n = cards.length;
      if (!n) return;
      const most = innerWidth < 1000 ? 3 : 4;
      const rows = Math.ceil(n / most);
      // Longer rows first: 3 + 2, not 2 + 3.
      const counts = Array.from({ length: rows }, (_, r) => Math.floor(n / rows) + (r < n % rows ? 1 : 0));
      const cols = counts.reduce((a, b) => a * b / gcd(a, b), 1);
      list.style.gridTemplateColumns = `repeat(${cols}, 1fr)`;
      list.style.gridAutoRows = '1fr';
      let i = 0;
      counts.forEach((c) => { for (let k = 0; k < c; k++) cards[i++].style.gridColumn = `span ${cols / c}`; });
    };
    lay();
    if (list._balanced) return;
    list._balanced = true;
    new MutationObserver(lay).observe(list, { childList: true });
    const onResize = () => { if (!list.isConnected) { window.removeEventListener('resize', onResize); return; } lay(); };
    window.addEventListener('resize', onResize);
  }

  function chooseKind(opts) {
    const reopen = () => window.NewInstance.choose(opts);
    const { list, close } = shell('New instance', 'What do you want to start from?', { wide: true });
    list.className = 'ni-cards fill';
    const kinds = [
      {
        name: 'Preset', sub: 'A ready-made setup — performance, redstone, PvP — with what is in it up to you.',
        icon: 'assets/icons/Beacon_JE6_BE2.png',
        go: () => { close(); openPresets(opts, reopen); },
      },
      {
        name: 'Modded', sub: 'A modpack or a mod from Modrinth or CurseForge.',
        icon: 'assets/loaders/fabric.png',
        go: () => { close(); openModded(); },
      },
      {
        name: 'Custom', sub: 'Pick the version, the loader, the icon and the rest yourself.',
        icon: 'assets/icons/Java_Edition_icon.png',
        go: () => { close(); buildFlow(opts, reopen, null); },
      },
      {
        name: 'Import', sub: 'A pack or an instance file, or an instance from another launcher.',
        icon: 'assets/icons/Chest_(S)_JE2.png',
        go: () => { close(); openImportKinds(); },
      },
    ];
    function openModded() { openSearch({ ...opts, onBack: reopen, extraActions: [filesAction({ ...opts, target: 'instance' }, openModded)] }); }
    // Import: a file -- a .mrpack, a CurseForge pack, or a Prism / MultiMC
    // instance (one that runs unsup is kept up to date by unsup itself at
    // every launch) -- or an instance from another launcher on this
    // computer. It was two small buttons on the Modded page.
    function openImportKinds() {
      const { list, close } = shell('Import', 'Bring in a pack or an instance you already have.', { onBack: reopen });
      row(list, {
        icon: 'folder_open',
        title: 'Mods and packs from this computer',
        desc: 'Mod jars, resource packs, shader packs, data packs, worlds or schematics: pick them, then the version and loader, and they are copied in.',
        onClick: () => startFromLocalFiles({ ...opts, target: 'instance' }, openImportKinds, close),
      });
      row(list, {
        icon: 'folder_zip',
        title: 'A pack or an instance file',
        desc: 'A Modrinth .mrpack, a CurseForge .zip, or a Prism Launcher / MultiMC instance .zip — including packs that update themselves with unsup.',
        onClick: () => { close(); opts.onImportFile && opts.onImportFile(openImportKinds); },
      });
      row(list, {
        icon: 'move_to_inbox',
        title: 'From another launcher',
        desc: 'An instance from Prism, MultiMC, the Modrinth app, CurseForge, the Minecraft Launcher or Lunar on this computer.',
        onClick: () => fromAnotherLauncher(close, openImportKinds),
      });
    }
    const draw = () => {
      list.innerHTML = '';
      balanceCards(list);
      for (const k of kinds) {
        const t = makeTile({ name: k.name, sub: k.sub, icon: k.icon });
        t.onclick = k.go;
        list.appendChild(t);
      }
    };
    draw();
    // Developer mode only. Added when the setting comes back rather than
    // making the page wait on it.
    ipcRenderer.invoke('get-setting', 'devMode').then((devOn) => {
      if (!devOn || !list.isConnected) return;
      kinds.push({
        name: 'Dev', sub: 'A mod project as an instance, or an instance with your mod in it.',
        icon: 'assets/icons/Impulse_Command_Block_JE5_BE2.png',
        go: () => { close(); openDevCreator(opts, reopen); },
      });
      draw();
    }).catch(() => { });
  }

  // ── Presets ───────────────────────────────────────────────────────────────
  // presets.json, as cards. Picking one shows its switches (when it has any)
  // and then the same last page as any modpack.
  async function openPresets(opts, back) {
    const { list } = shell('Presets', 'Ready-made setups. You can switch parts of them off before installing.', { onBack: back, wide: true });
    list.className = 'ni-cards fill';
    list.innerHTML = '<div class="ni-empty">Loading presets…</div>';
    const r = await ipcRenderer.invoke('presets:list').catch(() => null);
    if (!list.isConnected) return;
    const presets = (r && r.presets) || [];
    if (!presets.length) {
      list.className = 'ni-cards';
      list.innerHTML = '<div class="ni-empty">There are no presets.</div>';
      return;
    }
    list.innerHTML = '';
    balanceCards(list);
    for (const p of presets) {
      const t = makeTile({ name: p.name, sub: p.description || '', icon: p.icon || '' });
      t.onclick = () => presetOptions(opts, p, () => openPresets(opts, back));
      list.appendChild(t);
    }
  }

  async function presetOptions(opts, preset, back, kept) {
    const { card, list, close } = shell(preset.name, preset.description || '', { onBack: back });
    list.innerHTML = '<div class="ni-empty">Finding its newest version…</div>';
    const res = await ipcRenderer.invoke('presets:resolve', { id: preset.id }).catch(e => ({ success: false, error: e.message }));
    if (!list.isConnected) return;
    if (!res || !res.success) {
      list.innerHTML = '';
      const n = document.createElement('div'); n.className = 'ni-note';
      n.textContent = (res && res.error) || 'That preset could not be found.';
      list.appendChild(n);
      return;
    }
    list.innerHTML = '';
    const head = document.createElement('div'); head.className = 'ni-note';
    head.textContent = `${res.title}${res.packVersion ? ' ' + res.packVersion : ''} · Minecraft ${res.version || '?'} · ${LOADER_NAMES[res.loader] || res.loader || '?'}`;
    list.appendChild(head);

    // Which of the pack's files each switch covers is read off the pack
    // itself, by the start of the file name, so a newer pack still matches.
    const preview = await ipcRenderer.invoke('modpack:preview', { url: res.url }).catch(() => null);
    if (!list.isConnected) return;
    const files = (preview && preview.mods) || [];
    const base = (f) => String(f.path || '').split('/').pop().toLowerCase();
    const off = new Set(kept || []);
    const groups = (preset.options || []).map(o => ({
      ...o,
      paths: files.filter(f => (o.files || []).some(pre => base(f).startsWith(String(pre).toLowerCase()))).map(f => f.path),
    })).filter(g => g.paths.length);
    if (!kept) groups.forEach(g => { if (g.default === false) g.paths.forEach(x => off.add(x)); });

    const sw = (title, desc, isOn, onFlip, icon) => {
      const row = document.createElement('label');
      row.className = 'ni-switch';
      row.innerHTML = `<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>`;
      if (icon) { const i = document.createElement('img'); i.src = icon; i.onerror = () => i.remove(); row.prepend(i); }
      row.querySelector('.t').textContent = title;
      row.querySelector('.d').textContent = desc || '';
      const cb = row.querySelector('input');
      cb.checked = isOn;
      cb.onchange = () => onFlip(cb.checked);
      return row;
    };
    const groupBox = document.createElement('div');
    const modBox = document.createElement('div');
    const drawAll = () => {
      groupBox.innerHTML = ''; modBox.innerHTML = '';
      for (const g of groups) {
        const on = g.paths.some(x => !off.has(x));
        groupBox.appendChild(sw(g.name, g.description, on, (v) => {
          g.paths.forEach(x => (v ? off.delete(x) : off.add(x)));
          drawAll();
        }));
      }
      if (preset.anyMod) {
        for (const f of files) {
          modBox.appendChild(sw(f.name || base(f), f.kind || '', !off.has(f.path), (v) => {
            v ? off.delete(f.path) : off.add(f.path);
            drawAll();
          }, f.icon || null));
        }
      }
    };
    if (groups.length) {
      const l = document.createElement('div'); l.className = 'ni-label'; l.textContent = 'Options';
      list.append(l, groupBox);
    }
    if (preset.anyMod && files.length) {
      const det = document.createElement('details'); det.className = 'ni-allmods';
      const sum = document.createElement('summary'); sum.textContent = `Every mod in it (${files.length})`;
      det.append(sum, modBox);
      list.appendChild(det);
    }
    if (!groups.length && !(preset.anyMod && files.length)) {
      const n = document.createElement('div'); n.className = 'ni-note';
      n.textContent = preview && preview.error ? 'Its contents could not be read, so it is installed as it comes.' : 'Nothing in it to switch off.';
      list.appendChild(n);
    }
    drawAll();

    const actions = card.querySelector('.ni-actions');
    const go = document.createElement('button');
    go.textContent = 'Continue';
    go.style.background = 'var(--base-color)';
    actions.appendChild(go);
    go.onclick = () => {
      const skip = [...off];
      close();
      pickFinalize({
        version: res.version || '',
        loader: res.loader || 'vanilla',
        prefill: { name: preset.name, icon: preset.icon || res.icon || null, projectTitle: null },
        pack: true,
        packUrl: res.url,
        onBack: () => presetOptions(opts, preset, back, skip),
        onCreate: (profile, carried) => {
          window.NewInstance.closeAll();
          window.ModpackInstall.start(res.url, profile.name, 'instance', res.icon || null,
            { skip, rename: profile.name, icon: profile.icon || null, extras: (carried && carried.extras) || [] });
        },
      });
    };
  }

  // ── The chooser ───────────────────────────────────────────────────────────
  window.NewInstance = {
    search: openSearch,
    choose(opts) {
      opts = opts || {};
      const server = opts.target === 'server';
      Draft.target = server ? 'server' : 'instance';
      // Both start from cards: an instance from its kinds, a server from
      // its own (no presets -- those are client setups).
      if (!server) return chooseKind(opts);
      return chooseServerKind(opts);
      // Every step below can come back here.
      const reopen = () => window.NewInstance.choose(opts);
      const { list, close } = shell(
        server ? 'New server' : 'New instance',
        server
          ? 'Start from a modpack, or set the server up yourself.'
          : 'Start from a modpack or a mod, a pack file you already have, or another launcher — or set it all up yourself.'
      );

      row(list, {
        icon: 'travel_explore',
        title: 'A modpack or a mod',
        desc: 'Search Modrinth and CurseForge: install a modpack, or set an instance up for a single mod.',
        onClick: () => { close(); openSearch({ ...opts, onBack: reopen }); },
      });
      row(list, {
        icon: 'folder_zip',
        title: 'A modpack file',
        desc: 'A .mrpack or a CurseForge .zip you already have.',
        onClick: () => { close(); opts.onImportFile && opts.onImportFile(reopen); },
      });
      row(list, {
        icon: 'tune',
        title: 'Set it up myself',
        desc: server
          ? 'Pick the version, the loader and the rest by hand.'
          : 'Pick the version, the loader, the icon and the rest by hand.',
        // Which version, then which loader, then the creator with both filled
        // in. Going straight to the creator meant the first thing anybody saw
        // of a hand-built instance was a form with two dropdowns on it.
        onClick: () => {
          close();
          buildFlow(opts, reopen, null);
        },
      });
    },
    pickVersion,
    pickLoader,
    pickFinalize,
    // The collector, and the pieces the settings editor (instance-settings.js)
    // is built from, so it looks and behaves like the creator it edits for.
    openCollector,
    // A getter: the lists are declared further down this file than this.
    get _parts() { return { shell, ensureStyle, LOADERS, SERVER_KINDS, LOADER_NAMES, offeredLoaders }; },
    /**
     * The last page for a modpack: what is about to be made, what it will
     * install, and a chance to name it and give it an icon before anything is
     * downloaded. `picked` is what ModpackInstall.open hands to onChoose.
     * `onBack` reopens whatever offered the pack, if anything did.
     */
    finalizePack(picked, opts = {}) {
      ensureStyle();
      return pickFinalize({
        version: picked.mc || '',
        loader: picked.loader || 'vanilla',
        prefill: { name: picked.name, icon: picked.icon, projectTitle: null },
        pack: true,
        packUrl: picked.url,
        // Which Modrinth project and build, so it can be kept on its newest.
        packProject: picked.project && (picked.project.id || picked.project.project_id) && picked.version && picked.version.id
          ? { source: 'modrinth', id: picked.project.id || picked.project.project_id, versionId: picked.version.id } : null,
        onBack: opts.onBack || null,
        onCreate: (profile, carried) => {
          window.NewInstance.closeAll();
          const proj = picked.project && (picked.project.id || picked.project.project_id) && picked.version && picked.version.id
            ? { source: 'modrinth', id: picked.project.id || picked.project.project_id, versionId: picked.version.id } : null;
          window.ModpackInstall.start(picked.url, profile.name, picked.mode, profile.icon || picked.icon,
            { extras: (carried && carried.extras) || [], project: proj, keepUpdated: !!profile.keepProjectUpdated });
        },
      });
    },
    build: (opts, prefill) => buildFlow(opts, () => window.NewInstance.choose(opts), prefill || null),
    // Back into a creator left half-way, at the step it was left on. `opts`
    // are the same the page would open a new one with.
    resume(draft, opts) {
      if (!draft) return;
      const o = { ...(opts || {}), target: draft.target || 'instance' };
      buildFlow(o, () => window.NewInstance.choose(o), { ...(draft.prefill || {}), __resume: draft.at || {} });
    },
    discardDraft: (target) => Draft.clearNow(target || 'instance'),
    // Closing the flow has to take the blur with it. It did not, so
    // creating an instance left the
    // backdrop over the page with nothing on it and no way to be rid of it.
    closeAll() {
      document.querySelectorAll('.ni-overlay').forEach(x => x.remove());
      openShell = null;
      hideBackdrop();
    },
  };

  // Version, then loader, then the last page. `prefill` is what a mod or a
  // modpack brought with it; when it names a version and a loader those steps
  // are skipped, because the mod decided them.
  function buildFlow(opts, back, prefill) {
    const resumeAt = prefill && prefill.__resume;
    const pre = { ...(prefill || {}) };
    delete pre.__resume;
    // Every step says where it is, so a page change can come back to it.
    Draft.target = opts.target || 'instance';
    const saveAt = (at) => {
      Draft.save({ target: opts.target || 'instance', prefill: pre, at, savedAt: Date.now() });
    };
    // A server is a different set of choices from an instance -- see
    // SERVER_KINDS -- and its last page makes one rather than filling a form.
    const isServer = opts.target === 'server';
    const onlyVersions = pre.supportedVersions && pre.supportedVersions.length ? pre.supportedVersions : null;
    const onlyLoaders = pre.supportedLoaders && pre.supportedLoaders.length ? pre.supportedLoaders : null;

    // Going back from the last page is the step before it -- the loaders --
    // the same as going back from anywhere else. Changing one of the two
    // things it shows, though, is a detour and not a restart: it reopens that
    // one page and comes straight back here with the other choice untouched.
    // Clicking the version used to drop you at the start of the sequence and
    // make you walk the whole thing again.
    // `carry` is what the last page already had typed into it, so a detour
    // comes back to the page as it was rather than to a blank one.
    const finish = (version, loader, carry) => { saveAt({ version, loader, carry: carry || null }); return pickFinalize({
      version, loader,
      onState: (st) => saveAt({ version, loader, carry: st }),
      // An empty name is carried as empty -- clearing the field is a choice --
      // but there is no way to clear an ICON here, so a page that never had
      // one picked falls back to whatever the mod or pack brought.
      prefill: carry ? { ...pre, name: carry.name, icon: carry.icon || pre.icon || null, extras: carry.extras || pre.extras, pluginSettings: carry.pluginSettings || pre.pluginSettings, serverSetup: carry.serverSetup || pre.serverSetup } : pre,
      server: isServer,
      // Back is the step before this one -- but when no loader has a build
      // for this version the loader step was skipped, so going back to it
      // would skip forward again and Back would do nothing.
      onBack: async () => {
        // Back goes to the last step that actually ASKED something. A step
        // that was skipped -- because the mod named the only loader, or the
        // only version, or because nothing but vanilla runs on this version --
        // is skipped on the way out too, or Back would either show a page with
        // one option on it or bounce straight forward again and do nothing.
        const offer = await offeredLoaders(version);
        const loaderWasAsked = !oneLoader && !(offer && !offer.some(id => id !== 'vanilla'));
        if (loaderWasAsked) return loaderStep(version);
        if (!oneVersion) return versionStep();
        return back && back();
      },
      onChangeVersion: (state) => pickVersion({
        only: onlyVersions,
        onBack: () => finish(version, loader, state),
        onPick: (v) => finish(v, loader, state),
      }),
      onChangeLoader: (state) => pickLoader({
        version, only: onlyLoaders, server: isServer,
        onBack: () => finish(version, loader, state),
        onPick: (l) => finish(version, l, state),
      }),
      onCreate: (profile, carried) => {
        Draft.clearNow();
        window.NewInstance.closeAll();
        opts.onCreate
          ? opts.onCreate(profile, carried)
          : (opts.onCustom && opts.onCustom({ ...carried, ...profile }, back));
      },
    }); };

    // A question with one possible answer is not a question.
    //
    // A mod that has builds for exactly one Minecraft version still opened the
    // version picker, showing a single card there was no choice about -- and a
    // mod for exactly one loader did the same. Both steps are skipped when the
    // mod has already decided them, which also means Back has to skip them
    // again on the way out rather than landing on a page with one option.
    const oneVersion = onlyVersions && onlyVersions.length === 1 ? onlyVersions[0] : null;
    const oneLoader = onlyLoaders && onlyLoaders.length === 1 ? onlyLoaders[0] : null;

    const loaderStep = async (version) => {
      saveAt({ version });
      // Where no loader has a build for this version there is no choice to
      // make, so the question is not asked: straight on to the last page as
      // vanilla. It used to offer all five and fail at launch.
      const offer = await offeredLoaders(version);
      // A server always has something to choose, since the plugin kinds do
      // not depend on a mod loader having a build.
      if (!isServer && offer && !offer.some(id => id !== 'vanilla')) return finish(version, 'vanilla');
      if (oneLoader) return finish(version, oneLoader);
      pickLoader({
        version, server: isServer,
        // With the version step skipped there is nothing behind this but
        // whatever opened the flow.
        onBack: () => (oneVersion ? back && back() : versionStep()),
        // Only the loaders this mod has builds for, when it came from one.
        only: onlyLoaders,
        onPick: (loader) => finish(version, loader),
      });
    };

    const versionStep = () => { saveAt({}); return pickVersion({
      onBack: back,
      only: onlyVersions,
      onPick: (version) => loaderStep(version),
    }); };

    // Picked back up where it was left.
    if (resumeAt && resumeAt.version && resumeAt.loader) return finish(resumeAt.version, resumeAt.loader, resumeAt.carry || null);
    if (resumeAt && resumeAt.version) return loaderStep(resumeAt.version);
    if (oneVersion) loaderStep(oneVersion);
    else versionStep();
  }

  // ── Picking a version ─────────────────────────────────────────────────────
  // A card per release: the wiki's banner for that version behind it, that
  // version's own rendered icon on top. Both are already cached by the main
  // process, so the second visit costs nothing.
  //
  // Snapshots are not cards. There are thousands of them, almost none has a
  // banner, and nobody browses them — so they live behind a button next to
  // Continue, as a plain list.
  async function pickVersion(opts) {
    opts = opts || {};
    const { card, list } = shell(
      'Which Minecraft version?',
      'Releases, newest first. Snapshots are behind the button at the bottom.',
      { onBack: opts.onBack, wide: true }
    );
    list.className = 'ni-cards';
    // Coming back from the loader step, or from the snapshot list, lands
    // where the list was left rather than back at the top.
    const scrollKey = 'versions:' + (opts.only ? [...opts.only].sort().join(',') : 'all');
    rememberScroll(scrollKey, list);

    // Clicking a version IS choosing it. There was a Continue button to press
    // afterwards, and a Cancel that did what the ✕ already does.
    const choose = (version) => { if (version) opts.onPick && opts.onPick(version); };

    const actions = card.querySelector('.ni-actions');
    const snapBtn = document.createElement('button');
    snapBtn.textContent = 'Select a snapshot…';
    // On the right with the other actions, outside the cards so it does not
    // scroll away with them. It used to take the left slot, which is Back's.
    actions.appendChild(snapBtn);
    const cancel = actions.querySelector('.ni-cancel');
    if (cancel) cancel.remove();

    list.innerHTML = '<div class="ni-empty">Loading versions…</div>';
    let data = { releases: [], snapshots: [], latest: {}, next: null };
    try { data = await ipcRenderer.invoke('icon:pickerVersions') || data; } catch { /* below */ }
    if (!list.isConnected) return;
    if (!data.releases.length) {
      list.innerHTML = '<div class="ni-empty">Could not reach Mojang for the version list.</div>';
      return;
    }
    list.innerHTML = '';

    // The snapshot card. Its icon is the version these snapshots are building
    // up to -- the newest the icon list names, as long as that one is not out
    // yet; once it is, the snapshots are past it and the card goes back to the
    // plain snapshot mark. Its banner is the newest snapshot's own.
    const only = opts.only ? new Set(opts.only) : null;
    const latestSnapshot = only
      ? (data.snapshots.find(sn => only.has(sn.id)) || {}).id
      : ((data.latest && data.latest.snapshot) || (data.snapshots[0] && data.snapshots[0].id));
    if (latestSnapshot) {
      const tile = makeTile({
        name: 'Latest snapshot', sub: latestSnapshot, wide: true,
        iconVersion: data.next || latestSnapshot, bannerVersion: latestSnapshot,
      });
      tile.onclick = () => choose(latestSnapshot);
      list.appendChild(tile);
    }

    // Started from a mod: only what that mod has a build for. Picking
    // anything else makes an instance the mod cannot run in.
    const releases = only ? data.releases.filter(r => only.has(r.id)) : data.releases;
    for (const r of releases) {
      const tile = makeTile({ name: r.id, sub: whenShort(r.at), iconVersion: r.id, bannerVersion: r.id });
      tile.onclick = () => choose(r.id);
      list.appendChild(tile);
    }
    if (only && !releases.length) {
      list.innerHTML = '<div class="ni-empty">No release supports it. Try the snapshots.</div>';
    }
    restoreScroll(scrollKey, list);

    // A plain list, because a snapshot has no banner and no icon of its own
    // and a grid of identical grey cards would be worse than a list.
    snapBtn.onclick = () => {
      pickFromList({
        title: 'Which snapshot?',
        sub: 'Every snapshot, pre-release and release candidate, newest first. '
          + 'Picking one goes straight on, the same as picking a release.',
        items: data.snapshots
          .filter(sn => !only || only.has(sn.id))
          .map(sn => ({ id: sn.id, meta: whenShort(sn.at) })),
        onBack: () => pickVersion(opts),
        onPick: (id) => choose(id),
      });
    };
  }

  const whenShort = (ms) => {
    if (!ms) return '';
    try { return new Date(ms).toLocaleDateString(undefined, { year: 'numeric', month: 'short' }); }
    catch { return ''; }
  };

  // One card. The banner and the icon both arrive later and fade in, because
  // either may need the network the first time and neither should hold the
  // screen up.
  function makeTile({ name, sub, iconVersion, bannerVersion, icon, banner, wide }) {
    const tile = document.createElement('div');
    tile.className = 'ni-tile' + (wide ? ' wide' : '');
    const bg = document.createElement('div');
    bg.className = 'bg';
    const veil = document.createElement('div');
    veil.className = 'veil';
    const inner = document.createElement('div');
    inner.className = 'inner';
    const img = document.createElement('img');
    img.alt = '';
    const n = document.createElement('div');
    n.className = 'n';
    n.textContent = name;
    inner.appendChild(img);
    inner.appendChild(n);
    if (sub) {
      const s = document.createElement('div');
      s.className = 's';
      s.textContent = sub;
      inner.appendChild(s);
    }
    tile.append(bg, veil, inner);

    const showBanner = (url) => { if (url) { bg.style.backgroundImage = `url("${url}")`; bg.classList.add('on'); } };
    if (banner) showBanner(banner);
    if (icon) img.src = icon;

    // Only once it is actually on screen: a hundred releases is a hundred
    // banners and a hundred renders, and nobody scrolls to 1.0.
    if (iconVersion || bannerVersion) {
      const io = new IntersectionObserver((es) => {
        if (!es.some(e => e.isIntersecting)) return;
        io.disconnect();
        if (bannerVersion) {
          ipcRenderer.invoke('icon:versionBanner', { version: bannerVersion })
            .then(b => showBanner(b && (b.dataUrl || b.url)))
            .catch(() => { });
        }
        if (iconVersion && window.VersionIcon) {
          window.VersionIcon.get(iconVersion).then(u => { if (u) img.src = u; }).catch(() => { });
        }
      }, { rootMargin: '200px' });
      io.observe(tile);
    }
    return tile;
  }

  // A plain scrolling list with a Use button — the snapshots, and anything
  // else that has nothing to show for itself.
  function pickFromList({ title, sub, items, onBack, onPick }) {
    const { card, list, close } = shell(title, sub, { onBack, wide: true });
    list.className = 'ni-plainlist';
    const input = document.createElement('input');
    input.className = 'ni-search';
    input.type = 'text';
    input.placeholder = 'Search';
    card.querySelector('.ni-sub').after(input);
    const cancel = card.querySelector('.ni-cancel');
    if (cancel) cancel.remove();

    // Clicking one picks it, the same as clicking a card on the page before.
    const paint = () => {
      const q = input.value.trim().toLowerCase();
      list.innerHTML = '';
      const shown = items.filter(i => !q || i.id.toLowerCase().includes(q));
      if (!shown.length) {
        list.innerHTML = '<div class="ni-empty" style="padding:14px;">Nothing matches that.</div>';
        return;
      }
      for (const it of shown.slice(0, 600)) {
        const r = document.createElement('div');
        r.className = 'ni-plain';
        const a = document.createElement('div');
        a.textContent = it.id;
        const b = document.createElement('div');
        b.className = 'm';
        b.textContent = it.meta || '';
        r.append(a, b);
        r.onclick = () => { close(); onPick && onPick(it.id); };
        list.appendChild(r);
      }
    };
    input.oninput = paint;
    // Narrowing the list throws the old scroll position away, so only the
    // unfiltered list is worth remembering a place in.
    const scrollKey = 'list:' + title;
    rememberScroll(scrollKey, list);
    paint();
    restoreScroll(scrollKey, list);
    setTimeout(() => input.focus(), 0);
  }

  // ── The last page ─────────────────────────────────────────────────────────
  // What is about to be made, and the two things worth changing before it is:
  // its name and its icon, and what goes in with it. Everything else has a
  // sensible answer already and is in the instance's settings afterwards.
  //
  //   pickFinalize({ version, loader, prefill, onBack, onCreate,
  //                  onChangeVersion, onChangeLoader })
  //
  // `onBack` is the step before this one; `onChangeVersion`/`onChangeLoader`
  // are detours -- reopen that one page and come back here with the rest of
  // the choices intact. Leave them out (a pack decides both) and the chips
  // are just a statement of what it will be.
  //
  // `prefill` is what a mod or modpack the instance was started from brought
  // with it. `onCreate(profile, prefill)` is handed the finished thing -- the
  // page that opened this owns the making of it, because it also owns what
  // happens next (opening the instance, putting the mod in it).
  const LOADER_NAMES = { vanilla: 'Vanilla', fabric: 'Fabric', forge: 'Forge', neoforge: 'NeoForge', quilt: 'Quilt',
    paper: 'Paper', purpur: 'Purpur', folia: 'Folia', custom: 'Your own jar' };

  // ── Adding to an instance that does not exist yet ─────────────────────────
  // The mod browser, in its "install into" mode for this version and loader,
  // over the whole page -- with one difference: nothing is downloaded. Its
  // buttons stage projects here, "Add to <name>" puts the staged list into
  // `extras` and comes back to the last page, Cancel (or Escape) leaves
  // `extras` as it was. The creator installs the list once the instance has
  // been made.
  //
  // The page talks to this one by postMessage. File pages are each their own
  // origin in the launcher, so a frame cannot call into its parent's window
  // (theme-boot.js says the same about the shell) -- a direct call worked in
  // a test browser and did nothing in the app.
  //
  // `locked` is what is coming anyway -- the mod it was made from, the pack's
  // own mods -- and shows as "Included" rather than as something to add.
  // Adding a mod also stages what it needs (Modrinth's and CurseForge's
  // required dependencies), shown as included with it and gone with it.
  //
  // Two items with ids on the same site are the same only if the ids are:
  // matching those by name too showed a different mod that happens to share
  // a name as "Added" when it was not, and never would be. By name only
  // across the two sites (the same mod on Modrinth and CurseForge -- where
  // both know an author, it must be the same one) or where one has no id.
  const sameThing = (a, b) => {
    const sameTitle = !!sameName(a.title) && sameName(a.title) === sameName(b.title) && (!a.type || !b.type || a.type === b.type);
    if (a.source && b.source && a.id != null && b.id != null) {
      if (a.source === b.source) return String(a.id) === String(b.id);
      return sameTitle && (!a.author || !b.author || sameName(a.author) === sameName(b.author));
    }
    return sameTitle;
  };
  const keyOf = (x) => x.source && x.id != null ? `${x.source}:${x.id}` : `name:${sameName(x.title)}`;

  async function requiredDeps(it, version, loader) {
    const out = [];
    try {
      if (it.source === 'modrinth') {
        const q = `?game_versions=${encodeURIComponent(JSON.stringify([version]))}&loaders=${encodeURIComponent(JSON.stringify([loader]))}`;
        const vs = await (await fetch(`https://api.modrinth.com/v2/project/${encodeURIComponent(it.id)}/version${q}`)).json();
        const ids = ((vs && vs[0] && vs[0].dependencies) || [])
          .filter(d => d.dependency_type === 'required' && d.project_id).map(d => d.project_id);
        if (!ids.length) return out;
        const ps = await (await fetch(`https://api.modrinth.com/v2/projects?ids=${encodeURIComponent(JSON.stringify(ids))}`)).json();
        for (const p of (Array.isArray(ps) ? ps : [])) {
          out.push({ source: 'modrinth', id: p.id, type: 'mod', title: p.title, icon: p.icon_url || null });
        }
      } else if (it.source === 'curseforge') {
        const r = await fetch(`https://curseforge.tgdoescode.workers.dev/files?projectID=${encodeURIComponent(it.id)}`);
        const files = r.ok ? ((await r.json()).data || []) : [];
        const fits = files.filter(f => (f.gameVersions || []).map(String).includes(String(version)))
          .sort((a, b) => new Date(b.fileDate) - new Date(a.fileDate));
        for (const d of ((fits[0] && fits[0].dependencies) || []).filter(d => d.relationType === 3 && d.modId)) {
          // Its name is only known from one of its files.
          let title = `Project ${d.modId}`;
          try {
            const rr = await fetch(`https://curseforge.tgdoescode.workers.dev/files?projectID=${d.modId}`);
            const ff = rr.ok ? ((await rr.json()).data || []) : [];
            if (ff[0]) title = String(ff[0].displayName || ff[0].fileName || title).replace(/\.jar$/i, '').replace(/[-_ ]v?\d[\w.+-]*$/, '');
          } catch { /* the id will do */ }
          out.push({ source: 'curseforge', id: d.modId, type: 'mod', title, icon: null });
        }
      }
    } catch { /* none found, then */ }
    return out;
  }

  function openCollector({ version, loader, server, name, extras, locked, onChange }) {
    ensureStyle();
    const staged = extras.map(x => ({ ...x }));
    const lockedList = (locked || []).slice();
    const frame = document.createElement('iframe');
    const send = () => {
      try {
        frame.contentWindow.postMessage({
          niCollect: 'state',
          items: staged.map(({ source, id, type, title, author, depOf }) => ({ source, id, type, title, author: author || null, depOf: depOf || null })),
          locked: lockedList,
        }, '*');
      } catch { /* not loaded yet; it says hello when it is */ }
    };
    const toggle = async (it) => {
      const i = staged.findIndex(x => !x.depOf && sameThing(x, it));
      if (i >= 0) {
        // Out, with what came in with it.
        const gone = staged[i];
        staged.splice(i, 1);
        for (let j = staged.length - 1; j >= 0; j--) if (staged[j].depOf && staged[j].depKey === keyOf(gone)) staged.splice(j, 1);
      } else if (!staged.some(x => sameThing(x, it)) && !lockedList.some(x => sameThing(x, it))) {
        staged.push({ source: it.source, id: it.id, type: it.type, title: it.title, author: it.author || null, icon: it.icon || null });
        if (it.type === 'mod' && !server) {
          paint(); send();
          for (const d of await requiredDeps(it, version, loader)) {
            if (!staged.some(x => sameThing(x, d)) && !lockedList.some(x => sameThing(x, d))) staged.push({ ...d, depOf: it.title, depKey: keyOf(it) });
          }
        }
      }
      paint(); send();
    };
    const onMessage = (e) => {
      if (e.source !== frame.contentWindow || !e.data || typeof e.data !== 'object') return;
      if (e.data.niCollect === 'hello') send();
      else if (e.data.niCollect === 'toggle' && e.data.item) toggle(e.data.item);
    };
    window.addEventListener('message', onMessage);

    const ov = document.createElement('div');
    ov.className = 'ni-collect';
    // The bar floats over the content, not above the frame: the page in the
    // frame is laid out exactly as it is in the shell -- room left for the
    // title bar and the sidebar, which are drawn over it -- and putting the
    // frame below a bar of its own showed that empty title-bar strip.
    const bar = document.createElement('div');
    bar.className = 'ni-collect-bar';
    const t = document.createElement('div');
    t.className = 't';
    const cancel = document.createElement('button');
    cancel.type = 'button';
    cancel.className = 'ghost';
    cancel.textContent = 'Cancel';
    const done = document.createElement('button');
    done.type = 'button';
    bar.append(t, cancel, done);
    const label = name || 'the instance';
    const paint = () => {
      const own = staged.filter(x => !x.depOf).length, deps = staged.length - own;
      t.textContent = own
        ? `${own} to add${deps ? `, and ${deps} ${deps === 1 ? 'mod' : 'mods'} they need` : ''} — installed once ${label} is created`
        : `Nothing added — pick what to install with ${label}`;
      done.textContent = `Add to ${label}`;
    };
    paint();
    const q = new URLSearchParams({
      install: '1', collect: '1',
      type: server ? (['fabric', 'quilt', 'forge', 'neoforge'].includes(loader) ? 'mod' : 'plugin') : loader === 'vanilla' ? 'resourcepack' : 'mod',
      loader: loader || 'vanilla', version: version || '', name: name || '',
    });
    if (server) q.set('server', '1');
    frame.src = 'modrinth.html?' + q.toString();
    ov.append(frame, bar);
    document.body.appendChild(ov);
    const close = () => {
      ov.remove();
      window.removeEventListener('message', onMessage);
      document.removeEventListener('keydown', onKey, true);
    };
    const onKey = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
    document.addEventListener('keydown', onKey, true);
    cancel.onclick = close;
    done.onclick = () => {
      extras.splice(0, extras.length, ...staged);
      close();
      if (onChange) onChange();
    };
    return { close, toggle, get staged() { return staged.slice(); } };
  }

  function pickFinalize(opts) {
    opts = opts || {};
    const pre = opts.prefill || {};
    const version = opts.version;
    const loader = opts.loader || 'vanilla';
    const loaderName = LOADER_NAMES[loader] || loader;
    const autoName = pre.name || `${loaderName} ${version}`;

    // A copy of an instance (its menu's "Copy instance…") is this same page,
    // filled in from the original: its mods are the list, each can be left
    // out, and the version and loader can be changed like any other.
    const copyOf = pre.copyOf || null;
    const fromInst = pre.fromInstance || null;
    const leftOut = (fromInst && fromInst.leftOut) || [];
    const { card, list } = shell(
      fromInst ? `A server from ${fromInst.name}` : copyOf ? `A copy of ${copyOf.name}` : 'Ready to make it',
      fromInst ? `Its mods, worlds, resource packs and mod settings come across; the first world kept is the one it runs. Leave out what you do not want, or add more.${leftOut.length ? ` Left out, as they only belong on a player's game: ${leftOut.join(', ')}.` : ''}`
        : copyOf ? 'Everything in it comes across -- worlds, configs, settings. Leave out what you do not want, add more, or change the version or loader.'
        : 'Give it a name and an icon, or leave them and they will be filled in.',
      { onBack: opts.onBack, wide: true }
    );
    list.className = 'ni-fin';
    const cancelBtn = card.querySelector('.ni-cancel');
    if (cancelBtn) cancelBtn.remove();

    // ── the icon ──
    let icon = pre.icon || null;
    const pic = document.createElement('div');
    pic.className = 'pic';
    // The frame is what stretches; the icon is centred inside it at the size
    // it actually is, so it is never blown up into mush.
    const shot = document.createElement('div');
    shot.className = 'shot';
    const img = document.createElement('img');
    img.alt = '';
    shot.appendChild(img);
    const pickIcon = document.createElement('button');
    pickIcon.textContent = 'Change icon…';
    pic.append(shot, pickIcon);
    const showIcon = (src) => { if (src) img.src = src; };
    showIcon(icon);
    // No icon of its own: the block its version is remembered for, which is
    // what it would end up with anyway.
    if (!icon && window.VersionIcon) {
      window.VersionIcon.get(version).then(u => { if (!icon && u) showIcon(u); }).catch(() => { });
    }
    pickIcon.onclick = () => {
      if (!window.IconPicker) return;
      // What it is being made from and what was added, as an instance that
      // exists offers its mods' icons. Read when clicked: the lists below are
      // filled in after this.
      const ref = (x, from) => ({
        name: x.title, icon: x.icon || null, kind: x.type || 'mod', from,
        modrinthId: x.source === 'modrinth' ? x.id : null, curseId: x.source === 'curseforge' ? x.id : null,
      });
      const projects = [];
      if (opts.pack && pre.icon) projects.push({ name: pre.name || 'The pack', icon: pre.icon, from: true });
      for (const c of coming) projects.push(ref(c, c.why === 'base'));
      for (const x of extras) {
        projects.push(ref(x, false));
        if (x.altIcon) projects.push({ ...ref(x, false), icon: x.altIcon, name: `${x.title} (${x.remote && x.remote.source === 'curseforge' ? 'CurseForge' : 'Modrinth'})` });
      }
      window.IconPicker.open({ version, projects, currentIcon: icon || undefined, onPick: (d) => { icon = d; showIcon(d); } });
    };

    // The frame is the biggest square that fits the column: the smaller of the
    // room across it and the room left down it once the button underneath has
    // had its share. Measured rather than declared, because a square bounded
    // on both axes is one constraint more than CSS can express.
    const GAP = 10;
    const fitShot = () => {
      if (!shot.isConnected) return;
      const across = pic.clientWidth;
      const down = pic.clientHeight - pickIcon.offsetHeight - GAP;
      const side = Math.floor(Math.min(across, down));
      if (side < 80) return;                       // mid-layout; the observer fires again
      shot.style.width = shot.style.height = side + 'px';
      // The button belongs under the frame, not under the column, or it ends
      // up wider than the thing it is about.
      pickIcon.style.width = side + 'px';
      pickIcon.style.alignSelf = 'center';
    };
    if (window.ResizeObserver) {
      const ro = new ResizeObserver(() => fitShot());
      ro.observe(pic);
      // Stop watching with the page it belongs to.
      const stop = new MutationObserver(() => { if (!pic.isConnected) { ro.disconnect(); stop.disconnect(); } });
      stop.observe(document.body, { childList: true, subtree: true });
    }
    requestAnimationFrame(fitShot);

    // ── the fields ──
    const fields = document.createElement('div');
    fields.className = 'fields';
    const nameWrap = document.createElement('div');
    const nameLabel = document.createElement('label');
    nameLabel.textContent = 'Name';
    const name = document.createElement('input');
    name.type = 'text';
    name.placeholder = autoName;
    name.value = pre.name || '';
    nameWrap.append(nameLabel, name);

    // What was chosen on the way here, each one a way back to that step.
    const chips = document.createElement('div');
    chips.className = 'ni-chips';
    const chip = (kind, value, art, change) => {
      const c = document.createElement('div');
      c.className = 'ni-chip';
      if (art) { const i = document.createElement('img'); i.src = art; c.appendChild(i); }
      const t = document.createElement('div');
      const k = document.createElement('div'); k.className = 'k'; k.textContent = kind;
      const v = document.createElement('div'); v.className = 'v'; v.textContent = value;
      t.append(k, v);
      c.appendChild(t);
      // A pack decides both of these, so there is nothing to change.
      if (change) {
        c.title = 'Pick a different one and come back here';
        const hint = document.createElement('div');
        hint.className = 'c';
        hint.textContent = 'Change';
        c.appendChild(hint);
        c.onclick = change;
      } else {
        c.style.cursor = 'default';
      }
      chips.appendChild(c);
      return c;
    };
    // What has been typed here so far, so a detour -- changing the version,
    // changing the loader, opening the old creator -- can come back to it
    // instead of handing back a blank page. The name is the RAW field, not the
    // one filled in for it: coming back should still show the placeholder.
    // `extras` rides along too, so a detour to change the version does not
    // throw away what was added.
    const state = () => ({ name: name.value, icon, extras: extras.slice(), pluginSettings, serverSetup });
    // Kept up to date in the draft as it is filled in.
    if (opts.onState) {
      let t = null;
      const push = () => { clearTimeout(t); t = setTimeout(() => { if (card.isConnected) opts.onState(state()); }, 250); };
      for (const ev of ['input', 'change', 'click']) card.addEventListener(ev, push);
      window.addEventListener('focus', push);
    }

    const vChip = chip('Minecraft', version || 'from the pack', null,
      !opts.pack && opts.onChangeVersion ? () => opts.onChangeVersion(state()) : null);
    if (window.VersionIcon) {
      window.VersionIcon.get(version).then(u => {
        if (!u || !vChip.isConnected) return;
        const i = document.createElement('img');
        i.src = u;
        vChip.prepend(i);
      }).catch(() => { });
    }
    const loaderArt = (LOADERS.find(l => l.id === loader) || {}).icon;
    chip('Loader', loaderName, loaderArt,
      !opts.pack && opts.onChangeLoader ? () => opts.onChangeLoader(state()) : null);
    // A project decides its own loader and its own folder, so these are a
    // statement of what the instance will be rather than a way back.
    if (opts.project) chip('Project', opts.projectInfo && opts.projectInfo.name || 'Gradle', null, null);

    const chipWrap = document.createElement('div');
    const chipLabel = document.createElement('label');
    chipLabel.textContent = 'Running';
    chipWrap.append(chipLabel, chips);

    fields.append(nameWrap, chipWrap);

    // ── a server that runs a jar you already have ──
    let jarPath = null;
    if (opts.server && loader === 'custom') {
      const jarWrap = document.createElement('div');
      const jarLabel = document.createElement('label');
      jarLabel.textContent = 'Server jar';
      const jarRow = document.createElement('div');
      jarRow.style.cssText = 'display:flex;gap:10px;align-items:center;';
      const jarBtn = document.createElement('button');
      jarBtn.type = 'button';
      jarBtn.className = 'ni-linkish';
      jarBtn.style.padding = '9px 14px';
      jarBtn.textContent = 'Choose a jar…';
      const jarName = document.createElement('span');
      jarName.style.cssText = 'font-size:12px;opacity:.8;min-width:0;overflow:hidden;text-overflow:ellipsis;white-space:nowrap;';
      jarName.textContent = 'nothing chosen';
      jarBtn.onclick = async () => {
        const r = await ipcRenderer.invoke('server:pickJar');
        if (!r || r.canceled) return;
        jarPath = r.file;
        jarName.textContent = `${r.name} (${(r.size / 1048576).toFixed(1)} MB)`;
      };
      jarRow.append(jarBtn, jarName);
      jarWrap.append(jarLabel, jarRow);
      fields.appendChild(jarWrap);
    }

    // ── keep it on the newest ──
    // The old creator's "auto-update to newer game versions", offered when it
    // means something: the version picked is the newest release or snapshot.
    let autoUpdate = false;
    // Added on this page: { source, id, type, title, icon }.
    const extras = Array.isArray(pre.extras) ? pre.extras.slice() : [];
    if (!opts.pack && !opts.project && version) {
      ipcRenderer.invoke('icon:pickerVersions').then((d) => {
        const latest = (d && d.latest) || {};
        const kind = version === latest.release ? 'release' : version === latest.snapshot ? 'snapshot' : null;
        if (!kind || !fields.isConnected) return;
        const row = document.createElement('label');
        row.className = 'ni-switch ni-autoupdate';
        row.innerHTML = '<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>';
        row.querySelector('.t').textContent = kind === 'release' ? 'Keep it on the newest release' : 'Keep it on the newest snapshot';
        row.querySelector('.d').textContent = `It moves to each new ${kind} when Mojang puts one out.`;
        const cb = row.querySelector('input');
        cb.onchange = () => { autoUpdate = cb.checked; };
        chipWrap.after(row);
      }).catch(() => { });
    }

    // ── keep what it is made from on its newest build ──
    // A mod it was started from, or a Modrinth pack: kept on its newest build
    // for this Minecraft version, which stays where it is. (Following the
    // newest Minecraft also waits for this to have a build -- the launcher
    // does that whether or not this is on.)
    let keepProject = false;
    const baseId = pre.projectId || pre.curseId || null;
    const packProject = opts.pack && opts.packProject && opts.packProject.source === 'modrinth' ? opts.packProject : null;
    if (!opts.project && !opts.server && ((baseId && loader !== 'vanilla') || packProject)) {
      const what = packProject ? (pre.name || 'the pack') : (pre.projectTitle || 'the mod');
      const row = document.createElement('label');
      row.className = 'ni-switch ni-keepproject';
      row.innerHTML = '<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>';
      row.querySelector('.t').textContent = `Keep ${what} up to date`;
      row.querySelector('.d').textContent = `Its newest build for ${version || 'this version'} goes in each time it starts. Minecraft stays on ${version || 'this version'}.`;
      const cb = row.querySelector('input');
      cb.onchange = () => { keepProject = cb.checked; };
      fields.appendChild(row);
    }

    // ── a server's world and players ──
    // What the game's Create World screen asks -- world type, seed, game
    // rules, difficulty -- and who is whitelisted and an operator, in a
    // window of its own (server-setup.js), summed up here in one line.
    let serverSetup = pre.serverSetup ? JSON.parse(JSON.stringify(pre.serverSetup)) : {};
    if (opts.server && window.ServerSetup) {
      const b = document.createElement('button');
      b.type = 'button';
      b.className = 'ni-addbtn ni-setup';
      b.innerHTML = '<i class="material-icons">public</i><span class="ni-setup-t"><b>World & players</b><small></small></span>';
      const sayIt = () => { b.querySelector('small').textContent = window.ServerSetup.describe(serverSetup); };
      sayIt();
      b.onclick = () => window.ServerSetup.open(serverSetup, {
        copy: !!pre.copyOf,
        onSave: (s) => { serverSetup = s; sayIt(); if (opts.onState) opts.onState(state()); },
      });
      fields.appendChild(b);
    }

    // ── launcher plugins' updaters ──
    // The options plugins add for a new instance or server, the same cards
    // as in its settings. Kept through detours like the rest.
    const pluginSettings = pre.pluginSettings ? JSON.parse(JSON.stringify(pre.pluginSettings)) : {};
    if (!opts.pack && !opts.project && window.LauncherPlugins) {
      const sec = window.LauncherPlugins.creatorSection(opts.server ? 'server' : 'instance', pluginSettings);
      if (sec) fields.appendChild(sec);
    }

    // ── what is going in ──
    // A pack brings a list of mods; an instance started from one mod brings
    // that mod. Either way it belongs on this page: it is the rest of the
    // answer to "what is about to be made".
    const contents = document.createElement('div');
    contents.className = 'ni-contents';
    const contentsLabel = document.createElement('label');
    const contentsList = document.createElement('ul');
    contentsList.className = 'list';
    const contentsNote = document.createElement('div');
    contentsNote.className = 'note';
    const showNote = (text) => {
      contentsNote.textContent = text;
      contentsList.style.display = 'none';
      contentsNote.style.display = '';
    };
    // Whatever the launcher uses when a thing has no picture of its own.
    const fallbackIcon = () => window.DEFAULT_ICON || 'assets/icons/Redstone_Ore_JE4_BE3.png';
    const showList = (items) => {
      contentsList.innerHTML = '';
      for (const it of items) {
        const li = document.createElement('li');
        const img = document.createElement('img');
        img.alt = '';
        if (it.icon) { img.src = it.icon; img.onerror = () => { img.src = fallbackIcon(); }; }
        else img.src = fallbackIcon();
        const n = document.createElement('span');
        n.className = 't';
        n.textContent = it.name;
        li.append(img, n);
        if (it.kind && it.kind !== 'mod') {
          const k = document.createElement('span');
          k.className = 'k';
          k.textContent = it.kind;
          li.appendChild(k);
        }
        contentsList.appendChild(li);
      }
      contentsList.style.display = '';
      contentsNote.style.display = 'none';
    };
    contents.append(contentsLabel, contentsList, contentsNote);

    // ── what goes in with it, and adding to it ──
    // `coming` is what is installed anyway -- the mod it was made from (and
    // what that needs), or the pack's own mods. It is listed, and the browser
    // shows it as included rather than as something to add. What is added
    // goes in the list after it, each with a way to leave it out.
    const KIND_NAMES = { shader: 'shader pack', resourcepack: 'resource pack', world: 'world', mod: 'mod', plugin: 'plugin', datapack: 'data pack', schematic: 'schematic' };
    const coming = [];   // { title, type, source?, id?, icon?, why }
    const drawChosen = () => {
      const items = coming.map(c => ({ name: c.title, kind: c.why === 'pack' ? (c.kind || 'mod') : (c.why && c.why !== 'base' ? 'needed' : (KIND_NAMES[c.type] || 'mod')), icon: c.icon || null }))
        .concat(extras.map(x => ({ name: x.title, kind: x.depOf ? 'needed' : (KIND_NAMES[x.type] || 'mod'), icon: x.icon, extra: x })));
      if (!items.length) { showNote('Nothing yet.'); return; }
      showList(items);
      [...contentsList.children].forEach((li, i) => {
        const it = items[i];
        if (!it.extra || it.extra.depOf) return;
        const x = document.createElement('button');
        x.type = 'button'; x.className = 'ni-x-small'; x.title = 'Leave it out'; x.textContent = '✕';
        x.onclick = () => {
          const gone = it.extra;
          extras.splice(extras.indexOf(gone), 1);
          for (let j = extras.length - 1; j >= 0; j--) if (extras[j].depOf && (extras[j].depKey ? extras[j].depKey === keyOf(gone) : extras[j].depOf === gone.title)) extras.splice(j, 1);
          drawChosen();
        };
        li.appendChild(x);
      });
    };
    const addSection = () => {
      const addBtn = document.createElement('button');
      addBtn.type = 'button';
      addBtn.className = 'ni-addbtn';
      addBtn.innerHTML = '<i class="material-icons">add</i><span></span>';
      addBtn.querySelector('span').textContent = opts.server ? 'Add mods or plugins…'
        : loader === 'vanilla' ? 'Add resource packs, data packs, shaders or worlds…' : 'Add mods, resource packs, data packs, shaders or worlds…';
      addBtn.onclick = () => openCollector({
        version, loader, server: !!opts.server, name: name.value.trim() || autoName, extras,
        locked: coming.map(c => ({ source: c.source || null, id: c.id != null ? c.id : null, type: c.type || null, title: c.title,
          why: c.why === 'pack' ? 'In the pack' : c.why === 'base' ? 'It is made from this' : `Needed by ${c.why}` })),
        onChange: drawChosen,
      });
      contents.appendChild(addBtn);
      // And files already on this computer: copied in once it is made.
      {
        const localBtn = document.createElement('button');
        localBtn.type = 'button';
        localBtn.className = 'ni-addbtn ni-addlocal';
        localBtn.innerHTML = '<i class="material-icons">folder_open</i><span>From this computer…</span>';
        localBtn.onclick = async () => {
          const picked = await pickLocalFiles(!!opts.server);
          for (const f of picked) if (!extras.some(x => x.local && x.file === f.file)) extras.push(f);
          if (picked.length) drawChosen();
        };
        contents.appendChild(localBtn);
      }
    };

    if (opts.pack && opts.packUrl) {
      contentsLabel.textContent = 'What it installs';
      showNote('Reading the pack…');
      ipcRenderer.invoke('modpack:preview', { url: opts.packUrl }).then(r => {
        if (!contents.isConnected) return;
        if (!r || r.error) return showNote('Its mod list could not be read before installing.');
        if (r.mods && r.mods.length) {
          contentsLabel.textContent = `What it installs (${r.mods.length})`;
          for (const m of r.mods) coming.push({ title: m.name, type: m.kind === 'resource pack' ? 'resourcepack' : m.kind === 'shader pack' ? 'shader' : 'mod', kind: m.kind, icon: m.icon || null, why: 'pack' });
          return drawChosen();
        }
        // A CurseForge pack lists ids, not names.
        if (r.unnamed) {
          contentsLabel.textContent = 'What it installs';
          return showNote(`${r.unnamed} files, named only by id in this pack — they are fetched during the install.`);
        }
        showNote('This pack brings no files of its own.');
      }).catch(() => { if (contents.isConnected) showNote('Its mod list could not be read before installing.'); });
      contentsList.style.flex = '1 1 auto';
      addSection();
      fields.appendChild(contents);
    } else if (opts.project) {
      // What a dev instance actually is, said plainly before it is made:
      // where the game will run, what starts it and on which Java. None of
      // it is a choice on this page -- it is the project's own answer -- but
      // it is the part that is different from every other instance, so it is
      // the part worth showing.
      const p = opts.projectInfo || {};
      contentsLabel.textContent = 'How it runs';
      const say = [
        `Gradle runs ${p.task || 'runClient'} in ${p.root}`,
        `The game's folder is ${opts.project.dir}`,
        `On Java ${p.java}${p.gradleHow ? ', ' + p.gradleHow : ''}`,
      ];
      if (!p.gradleHow) {
      say.push('Nothing here can run Gradle: no wrapper, no wrapper settings naming one, '
        + 'and no gradle on your PATH. The instance can still be made, but it will not start '
        + 'until one of those exists.');
    }
    if (!p.knownLoader) say.push('The project does not say which loader it is for; ' + loaderName + ' is a guess.');
      if (p.setsUsername) say.push('It passes a username of its own, so the account you pick is left out of it.');
      showNote(say.join('\n'));
      contentsNote.style.whiteSpace = 'pre-line';
      fields.appendChild(contents);
    } else {
      // The mod it was started from, if any, what that mod needs, and
      // whatever is added in the browser (addSection above).
      contentsLabel.textContent = 'What it installs';
      if (pre.projectTitle) {
        const base = { title: pre.projectTitle, type: pre.projectKind || 'mod', icon: pre.icon || null, why: 'base',
          source: pre.source || (pre.curseId ? 'curseforge' : 'modrinth'), id: pre.projectId || pre.curseId || null };
        coming.push(base);
        if (base.id && base.type === 'mod' && !opts.server) {
          requiredDeps({ source: base.source, id: base.id }, version, loader).then((deps) => {
            for (const d of deps) if (!coming.some(c => sameThing(c, d))) coming.push({ ...d, why: base.title });
            if (contents.isConnected) drawChosen();
          });
        }
      }
      contentsList.style.maxHeight = '50%';
      contentsList.style.flex = '0 0 auto';
      addSection();
      drawChosen();
      fields.appendChild(contents);
    }

    list.append(pic, fields);

    // ── the buttons ──
    const actions = card.querySelector('.ni-actions');
    const make = document.createElement('button');
    make.textContent = opts.pack ? 'Install it' : fromInst ? 'Make the server' : copyOf ? 'Make the copy' : 'Create';
    make.style.background = 'var(--base-color)';
    make.onclick = async () => {
      if (opts.server && loader === 'custom' && !jarPath) {
        make.textContent = 'Choose the jar first';
        setTimeout(() => { make.textContent = 'Create'; }, 2000);
        return;
      }
      make.disabled = true;
      make.textContent = 'Creating…';
      let finalIcon = icon;
      if (!finalIcon && window.VersionIcon) {
        try { finalIcon = await window.VersionIcon.forNewInstance(version); } catch { /* the default will do */ }
      }
      opts.onCreate && opts.onCreate({
        name: name.value.trim() || autoName,
        version, loader,
        loaderVersion: '',
        icon: finalIcon || null,
        ...(autoUpdate ? { autoUpdateVersion: true } : {}),
        ...(jarPath ? { jarPath } : {}),
        ...(opts.server && Object.keys(serverSetup).length ? { serverSetup } : {}),
        // Only the updaters switched on.
        ...(Object.values(pluginSettings).some(c => c && c.enabled)
          ? { pluginSettings: Object.fromEntries(Object.entries(pluginSettings).filter(([, c]) => c && c.enabled)) } : {}),
        // Only a dev instance has one, and it is what makes it one.
        ...(opts.project ? { project: opts.project } : {}),
        // What it was made from: kept up to date if asked, and never moved to
        // a Minecraft version that has no build of it.
        ...(baseId && !opts.pack && !opts.project ? {
          fromProject: { source: pre.source || (pre.curseId ? 'curseforge' : 'modrinth'), id: baseId, title: pre.projectTitle || '' },
          keepProjectUpdated: keepProject,
        } : {}),
        ...(packProject ? { keepProjectUpdated: keepProject } : {}),
      }, extras.length ? { ...pre, extras: swapForVersion(extras, version) } : pre);
    };
    actions.appendChild(make);
    setTimeout(() => name.focus(), 0);
  }

  // ── An instance that is a mod project ─────────────────────────────────────
  //
  // The folder is picked in the OS's own dialog, so there is no modal to put
  // a Back button on: cancelling it comes back to the chooser. What the
  // project says about itself fills the last page in, and the one thing it
  // may not say -- which Minecraft version it builds against -- is asked for
  // in the ordinary way.
  // ── Developer: one creator, two kinds ─────────────────────────────────────
  //
  // "Project" is an instance that IS a Gradle mod project: its run folder,
  // played by running the project. "Dev mod" is an ordinary instance with a
  // mod you are working on put into it, rebuilt and swapped in from its
  // sources. Either can start from a folder on this computer or from a clone.
  function openDevCreator(opts, back, tab) {
    ensureStyle();
    const { list, close } = shell('Developer', 'What are you making?', { onBack: back });
    const self = (t) => () => openDevCreator(opts, back, t);
    const tabs = document.createElement('div');
    tabs.className = 'tabstrip ni-dev-tabs';   // the launcher's own strip (tabstrip.js)
    const body = document.createElement('div');
    list.appendChild(tabs);
    list.appendChild(body);
    const KINDS = [
      { id: 'project', label: 'Project' },
      { id: 'devmod', label: 'Dev mod' },
    ];
    const draw = (which) => {
      tabs.querySelectorAll('button').forEach(b => b.classList.toggle('active', b.dataset.id === which));
      body.innerHTML = '';
      if (which === 'project') {
        row(body, {
          icon: 'folder_open',
          title: 'A project on this computer',
          desc: 'A Gradle mod project you already have. The instance is its run folder, and playing it runs the project.',
          onClick: () => { close(); openProject(opts, self('project')); },
        });
        row(body, {
          icon: 'cloud_download',
          title: 'Clone one from Git',
          desc: 'Clone a repository and make a dev instance of what comes out of it.',
          onClick: () => { close(); openClone(opts, self('project')); },
        });
      } else {
        row(body, {
          icon: 'folder_open',
          title: 'Mod sources on this computer',
          desc: 'A new instance with your mod in it, built from the folder and swapped in again whenever it is rebuilt.',
          onClick: async () => {
            const pick = await ipcRenderer.invoke('devmod:pickFolder').catch(() => null);
            if (!pick || pick.canceled) return;
            close();
            devModInstance(opts, self('devmod'), pick.root || pick.folder, pick, null);
          },
        });
        row(body, {
          icon: 'cloud_download',
          title: 'Clone one from Git',
          desc: 'Clone a mod\'s repository, then make an instance it is built into.',
          onClick: () => {
            close();
            openClone(opts, self('devmod'), (r) => devModInstance(opts, self('devmod'), r.dir, null, r.project));
          },
        });
      }
    };
    for (const k of KINDS) {
      const b = document.createElement('button');
      b.type = 'button';
      b.dataset.id = k.id;
      b.textContent = k.label;
      b.onclick = () => draw(k.id);
      tabs.appendChild(b);
    }
    draw(tab || 'project');
  }

  // An ordinary instance for a dev mod: its version and loader come from the
  // project when it says, and the mod is added once the instance exists.
  async function devModInstance(opts, back, dir, pick, project) {
    const info = project || await ipcRenderer.invoke('project:inspect', { folder: dir }).catch(() => null);
    const p = pick || await ipcRenderer.invoke('devmod:inspect', { folder: dir }).catch(() => null) || {};
    const ok = info && info.success !== false;
    const modId = p.modId || (ok && info.modId) || null;
    const devMod = { folder: p.folder || dir, root: p.root || (ok && info.root) || null, modId };
    const wrapped = {
      ...opts,
      onCreate: (profile, carried) => opts.onCreate && opts.onCreate(profile, { ...(carried || {}), devMod }),
    };
    buildFlow(wrapped, back, {
      name: modId || (ok && info.name) || '',
      icon: (ok && info.icon) || null,
      supportedVersions: ok && info.version ? [info.version] : null,
      supportedLoaders: ok && info.loader ? [info.loader] : null,
    });
  }

  async function openProject(opts, back) {
    let info;
    try { info = await ipcRenderer.invoke('project:pick'); }
    catch (e) { return uiAlert('That folder could not be read: ' + e.message, 'Mod project'); }
    if (!info || info.canceled) return back && back();
    if (!info.success) {
      await uiAlert(info.error || 'That folder is not a Gradle project.', 'Mod project');
      return openProject(opts, back);
    }
    // From here, picking a project off the disk and cloning one are the same
    // thing: see finishProject, which both end in.
    finishProject(info, opts, back);
  }

  // ── A mod project that is not on this computer yet ────────────────────────
  //
  // The same thing at the end of it as the step above -- a dev instance
  // pointed at a Gradle project -- with the clone done first. Which is why
  // it hands straight over to that step's own finishing page once the clone
  // lands: there is one description of what a dev instance is, and it is
  // not in here.
  //
  // What is in here is the three ways this goes wrong. Git may not be on the
  // computer at all, which on Windows is a download and elsewhere is a
  // sentence about a package manager. The repository may be private, which
  // needs a sign-in and not a different address. And the clone may produce
  // something that is not a mod project, which is worth saying plainly
  // rather than failing at the next step with a Gradle error.
  async function openClone(opts, back, then) {
    ensureStyle();
    const { card, list, close } = shell(
      then ? 'Clone a dev mod' : 'Clone a mod project',
      then ? 'Paste a repository and it will be cloned, then built into a new instance.'
        : 'Paste a repository and it will be cloned, then set up as a dev instance.',
      { onBack: back });

    const have = await ipcRenderer.invoke('git:available').catch(() => null);
    if (!have || !have.bin) {
      const advice = (have && have.advice) || {};
      const box = document.createElement('div');
      box.className = 'ni-note';
      box.textContent = 'There is no Git on this computer. ' + (advice.say || '');
      list.appendChild(box);
      if (advice.canFetch) {
        const get = document.createElement('button');
        get.textContent = 'Get one';
        get.style.marginTop = '10px';
        const out = document.createElement('pre');
        out.className = 'ni-log';
        out.style.display = 'none';
        get.onclick = async () => {
          get.disabled = true;
          out.style.display = '';
          const onLine = (_e, m) => { out.textContent += (m.line || '') + '\n'; out.scrollTop = out.scrollHeight; };
          ipcRenderer.on('git-progress', onLine);
          const g = await ipcRenderer.invoke('git:install');
          ipcRenderer.removeListener('git-progress', onLine);
          if (g && g.success) { close(); openClone(opts, back, then); }
          else { get.disabled = false; out.textContent += ((g && g.error) || 'It could not be fetched') + '\n'; }
        };
        list.appendChild(get);
        list.appendChild(out);
      }
      return;
    }

    const form = document.createElement('div');
    form.className = 'ni-clone';
    form.innerHTML = `
      <label>The repository</label>
      <input type="text" class="ni-url" spellcheck="false"
        placeholder="https://github.com/someone/their-mod   ·   or just someone/their-mod">
      <div class="ni-where"></div>
      <label style="margin-top:10px;">A branch, if you want one in particular</label>
      <input type="text" class="ni-branch" spellcheck="false" placeholder="leave this empty for the default branch">
      <pre class="ni-log" style="display:none"></pre>`;
    list.appendChild(form);

    const urlEl = form.querySelector('.ni-url');
    const branchEl = form.querySelector('.ni-branch');
    const whereEl = form.querySelector('.ni-where');
    const logEl = form.querySelector('.ni-log');
    let target = null;

    // Where it will land, said before anybody presses anything -- a clone
    // that appears in a folder you did not expect is a folder you then have
    // to go and find.
    const look = async () => {
      const raw = urlEl.value.trim();
      if (!raw) { whereEl.textContent = ''; target = null; return; }
      const r = await ipcRenderer.invoke('git:cloneTarget', { url: raw, parent: target && target.parent }).catch(() => null);
      if (!r || !r.success) { whereEl.textContent = (r && r.error) || ''; target = null; return; }
      target = { ...r, parent: (target && target.parent) || r.parent };
      whereEl.innerHTML = '';
      const line = document.createElement('div');
      line.textContent = (r.alreadyCloned ? 'It is already cloned in ' + r.dest + ', which will be used'
        : r.taken ? 'There is already something else in ' + r.dest
        : 'It will be cloned to ' + r.dest);
      whereEl.appendChild(line);
      const pick = document.createElement('button');
      pick.className = 'ni-linkish';
      pick.textContent = 'Somewhere else…';
      pick.onclick = async () => {
        const p = await ipcRenderer.invoke('git:pickParent').catch(() => null);
        if (!p || !p.success) return;
        target = { ...(target || {}), parent: p.parent };
        look();
      };
      whereEl.appendChild(pick);
    };
    urlEl.addEventListener('input', () => { clearTimeout(urlEl.__t); urlEl.__t = setTimeout(look, 250); });
    // Enter in either box is the button.
    for (const el of [urlEl, branchEl]) {
      el.addEventListener('keydown', (e) => {
        if (e.key !== 'Enter' || e.isComposing) return;
        e.preventDefault();
        if (!go.disabled) go.click();
      });
    }

    const actions = card.querySelector('.ni-actions');
    const go = document.createElement('button');
    go.textContent = 'Clone it';
    go.style.background = 'var(--base-color)';
    actions.appendChild(go);

    go.onclick = async () => {
      const raw = urlEl.value.trim();
      if (!raw) return urlEl.focus();
      go.disabled = true;
      go.textContent = 'Cloning…';
      logEl.style.display = '';
      logEl.textContent = '';
      const onLine = (_e, m) => { logEl.textContent += (m.line || '') + '\n'; logEl.scrollTop = logEl.scrollHeight; };
      ipcRenderer.on('git-progress', onLine);
      let r = null;
      try {
        r = await ipcRenderer.invoke('git:clone', {
          url: raw,
          parent: target && target.parent,
          branch: branchEl.value.trim() || null,
        });
      } catch (e) { r = { success: false, error: e.message }; }
      ipcRenderer.removeListener('git-progress', onLine);
      go.disabled = false;
      go.textContent = 'Clone it';

      if (!r || !r.success) {
        logEl.textContent += '\n' + ((r && r.error) || 'It could not be cloned') + '\n';
        if (r && r.needsAuth) askForToken(form, logEl, () => go.click());
        return;
      }
      if (!r.project) {
        logEl.textContent += '\nIt was cloned to ' + r.dir
          + '\nbut there is no Gradle mod project in it'
          + (r.error ? ': ' + r.error : '.') + '\n';
        return;
      }
      // From here it is exactly a project picked off the disk.
      close();
      if (then) return then(r);
      finishProject(r.project, opts, () => openClone(opts, back));
    };

    setTimeout(() => urlEl.focus(), 0);
  }

  /**
   * The sign-in, offered only when the failure was actually a sign-in.
   *
   * Not a "Sign in with GitHub" button: that needs an OAuth application
   * registered to this launcher, and there is not one. A token is the thing
   * anybody can make in a minute and is what the launcher can honestly
   * offer today. It is kept for github.com alone and never synced.
   */
  function askForToken(form, logEl, retry) {
    if (form.querySelector('.ni-token')) return;
    const box = document.createElement('div');
    box.className = 'ni-token';
    // GitHub answers "not found" for a repository that is private as well as
    // for one that does not exist -- it will not tell a stranger which --
    // so this offers the sign-in without claiming to know which it was.
    box.innerHTML = `
      <label style="margin-top:12px;">Either that repository is private, or there is no such repository</label>
      <div class="ni-note" style="margin:4px 0 8px;">
        GitHub gives the same answer for both, so check the address first. If it is private and Git on
        this computer is not signed in, make a token at
        GitHub → Settings → Developer settings → Personal access tokens, with access to the
        repository's contents, and paste it here. It stays on this computer and is never synced.
      </div>
      <input type="password" class="ni-pat" spellcheck="false" placeholder="github_pat_…  or  ghp_…">`;
    const save = document.createElement('button');
    save.textContent = 'Save it and try again';
    save.style.marginTop = '8px';
    save.onclick = async () => {
      const token = box.querySelector('.ni-pat').value.trim();
      if (!token) return;
      await ipcRenderer.invoke('git:setToken', { token });
      logEl.textContent += '\nSigned in. Trying again…\n';
      retry();
    };
    box.appendChild(save);
    // Or the way `gh auth login` does it, where that is possible here.
    if (window.GitHubSignIn) {
      window.GitHubSignIn.mount(box, null, () => { logEl.textContent += '\nSigned in. Trying again…\n'; retry(); });
    }
    form.appendChild(box);
  }

  /** The last page of the project flow, shared by picking one and cloning one. */
  function finishProject(info, opts, back) {
    const project = { root: info.root, dir: info.dir, task: info.task, modId: info.modId };
    const finish = (version) => pickFinalize({
      version,
      loader: info.loader,
      project, projectInfo: info,
      prefill: { name: info.modId || info.name, icon: info.icon || null },
      onBack: back,
      onChangeVersion: () => pickVersion({
        onBack: () => finish(version),
        onPick: (v) => finish(v),
      }),
      onCreate: (profile) => {
        window.NewInstance.closeAll();
        opts.onCreate
          ? opts.onCreate(profile, {})
          : (opts.onCustom && opts.onCustom(profile, back));
      },
    });
    if (info.version) return finish(info.version);
    pickVersion({ onBack: back, onPick: (v) => finish(v) });
  }

  // ── Picking a loader ──────────────────────────────────────────────────────
  // The same cards, but a loader has a logo rather than a banner. The card's
  // background is that logo's own edge pixels pulled out across it, so each
  // one is in its own colours without a wide image existing for it.
  // What a SERVER can be, which is not the same question as what an instance
  // can be: most servers run plugins, not mods, and those kinds have no
  // client-side loader at all. Offering an instance's five and nothing else
  // meant the creator could not make the commonest sort of server there is.
  const SERVER_KINDS = [
    { id: 'paper', name: 'Paper', sub: 'Plugins, and much faster', icon: 'assets/icons/Java_Edition_icon.png' },
    { id: 'purpur', name: 'Purpur', sub: 'Paper, with more to tweak', icon: 'assets/icons/Java_Edition_icon.png' },
    { id: 'folia', name: 'Folia', sub: 'Paper, spread over threads', icon: 'assets/icons/Java_Edition_icon.png' },
    // The old form's "A jar of my own", which the creator had no way to make.
    { id: 'custom', name: 'Your own jar', sub: 'A server jar you already have', icon: 'assets/icons/Java_Edition_icon.png' },
  ];

  const LOADERS = [
    { id: 'vanilla', name: 'Vanilla', sub: 'No mods', icon: 'assets/icons/Java_Edition_icon.png' },
    { id: 'fabric', name: 'Fabric', sub: 'Light and quick to update', icon: 'assets/loaders/fabric.png' },
    { id: 'neoforge', name: 'NeoForge', sub: 'Forge, carried on', icon: 'assets/loaders/neoforge.png' },
    { id: 'forge', name: 'Forge', sub: 'The old standard', icon: 'assets/loaders/forge.png' },
    { id: 'quilt', name: 'Quilt', sub: 'A fork of Fabric', icon: 'assets/loaders/quilt.png' },
  ];

  // Which loaders have a build for a game version, asked once per version.
  // Every loader used to be offered for every version and the first anyone
  // heard otherwise was the launch failing -- after the instance had been
  // made and had mods put in it. A null answer means the question could not
  // be reached, and everything is offered: hiding Fabric because a request
  // timed out would be worse than the bug being fixed.
  const _loaderOffer = new Map();
  async function offeredLoaders(version) {
    if (!version) return null;
    if (_loaderOffer.has(version)) return _loaderOffer.get(version);
    let out = null;
    try {
      const r = await ipcRenderer.invoke('loader:supported', { gameVersion: version });
      if (r && r.success && Array.isArray(r.offer)) out = r.offer;
    } catch { /* leave it null, which offers everything */ }
    _loaderOffer.set(version, out);
    return out;
  }

  function pickLoader(opts) {
    opts = opts || {};
    const { card, list } = shell(
      opts.server ? 'What kind of server?' : 'Which mod loader?',
      opts.server
        ? (opts.version ? `For Minecraft ${opts.version}. Plugins or mods — not both.` : 'Pick what the server runs.')
        : (opts.version ? `For Minecraft ${opts.version}.` : 'Pick what the instance runs its mods with.'),
      { onBack: opts.onBack, wide: true }
    );
    list.className = 'ni-cards fill';
    const cancelBtn = card.querySelector('.ni-cancel');
    if (cancelBtn) cancelBtn.remove();

    // Started from a mod: only the loaders it has builds for.
    const only = opts.only ? new Set(opts.only.map(x => String(x).toLowerCase())) : null;
    // A server's choices are the mod loaders AND the plugin kinds. Vanilla
    // sits first either way.
    const all = opts.server
      // A jar of your own last: it is the way out of all the others.
      ? [LOADERS[0], ...SERVER_KINDS.filter(k => k.id !== 'custom'), ...LOADERS.slice(1), ...SERVER_KINDS.filter(k => k.id === 'custom')]
      : LOADERS;
    let offered = only ? all.filter(l => only.has(l.id)) : all;
    let shown = offered.length ? offered : all;
    // And only the ones with a build for this version. Already answered by
    // the time the flow gets here, so there is nothing to wait for; the
    // request below is for the paths that arrive without having asked.
    // Which loaders have a build for this version. It is a question about mod
    // loaders only, so a plugin kind is never dropped by it -- Paper's answer
    // is Paper's own and comes when the jar is fetched.
    const serverKind = new Set(SERVER_KINDS.map(k => k.id));
    const byVersion = _loaderOffer.get(opts.version);
    if (byVersion) {
      const keep = new Set(byVersion);
      const narrowed = shown.filter(l => keep.has(l.id) || serverKind.has(l.id));
      if (narrowed.length) shown = narrowed;
    }
    // A column each: this is the whole page, not the first of many rows.
    balanceCards(list);
    if (!byVersion) {
      offeredLoaders(opts.version).then(offer => {
        if (!offer || !list.isConnected) return;
        const keep = new Set(offer);
        const gone = [...list.children].filter(t => t.dataset.loader
          && !keep.has(t.dataset.loader) && !serverKind.has(t.dataset.loader));
        if (gone.length >= list.children.length) return;        // never empty the page
        gone.forEach(t => t.remove());
      }).catch(() => { });
    }
    for (const l of shown) {
      const tile = makeTile({ name: l.name, sub: l.sub, icon: l.icon });
      tile.dataset.loader = l.id;
      tile.onclick = () => opts.onPick && opts.onPick(l.id);
      list.appendChild(tile);
      edgeBanner(l.icon).then(url => {
        if (!url) return;
        const bg = tile.querySelector('.bg');
        bg.style.backgroundImage = `url("${url}")`;
        bg.classList.add('on');
      }).catch(() => { });
    }
  }

  // A wide background made out of a square logo: the logo scaled to the card's
  // height in the middle, and its leftmost and rightmost columns of pixels
  // stretched out to either side. Where those columns are transparent — which
  // for a logo on a clear background they usually are — they sit over the
  // logo's own average colour, so the card still comes out in its colours.
  const _edgeBanners = new Map();
  function edgeBanner(src, w = 320, h = 128) {
    if (_edgeBanners.has(src)) return _edgeBanners.get(src);
    const p = new Promise((res) => {
      const im = new Image();
      im.onload = () => {
        try {
          const cv = document.createElement('canvas');
          cv.width = w; cv.height = h;
          const cx = cv.getContext('2d');

          // The average of everything solid in the logo, as the base.
          const probe = document.createElement('canvas');
          probe.width = probe.height = 32;
          const pcx = probe.getContext('2d');
          pcx.drawImage(im, 0, 0, 32, 32);
          const d = pcx.getImageData(0, 0, 32, 32).data;
          let r = 0, g = 0, b = 0, n = 0;
          for (let i = 0; i < d.length; i += 4) {
            if (d[i + 3] < 128) continue;
            r += d[i]; g += d[i + 1]; b += d[i + 2]; n++;
          }
          cx.fillStyle = n ? `rgb(${Math.round(r / n)},${Math.round(g / n)},${Math.round(b / n)})` : '#333';
          cx.fillRect(0, 0, w, h);

          const side = Math.min(im.naturalWidth, im.naturalHeight) || 1;
          const scale = h / side;
          const dw = im.naturalWidth * scale;
          const x0 = (w - dw) / 2;
          // The edge columns, stretched out to the sides.
          cx.imageSmoothingEnabled = true;
          if (x0 > 0) {
            cx.drawImage(im, 0, 0, 1, im.naturalHeight, 0, 0, x0, h);
            cx.drawImage(im, im.naturalWidth - 1, 0, 1, im.naturalHeight, x0 + dw, 0, w - x0 - dw, h);
          }
          // The logo itself goes in the middle softened and faint: the card
          // already shows it crisply as its icon, and two copies of it on top
          // of each other is a mess.
          cx.save();
          cx.globalAlpha = 0.4;
          try { cx.filter = 'blur(6px)'; } catch { /* older engines */ }
          cx.drawImage(im, x0, 0, dw, h);
          cx.restore();
          res(cv.toDataURL('image/png'));
        } catch { res(null); }
      };
      im.onerror = () => res(null);
      im.src = src;
    });
    _edgeBanners.set(src, p);
    return p;
  }
})();
