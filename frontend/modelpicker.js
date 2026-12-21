/**
 * The icon picker's blocks, items and entities.
 *
 * A jar holds several thousand models and the picker is opened a lot, so
 * nothing here renders anything it does not have to:
 *
 *   - the catalogue is a list of names from the main process, not pictures;
 *   - a cell draws only once it has scrolled into view;
 *   - what it drew is kept on disk, so the second time the picker is opened
 *     the grid fills from the cache with no WebGL at all;
 *   - one viewer does all the drawing, in turn, rather than sixty contexts
 *     fighting over the GPU.
 *
 *   ModelPicker.mount(container, { instanceId, version, onPick })
 *
 * `onPick` is handed a data: URL, the same as every other cell in the picker.
 */
(function () {
  if (window.ModelPicker) return;
  let ipcRenderer = null;
  try { ({ ipcRenderer } = require('electron')); } catch { /* not in the app */ }

  const CELL_PX = 128;          // what a thumbnail is drawn at
  const PAGE = 90;              // how many names to ask for at a time
  const DEBOUNCE = 180;

  // key -> data URL, for this session. The disk cache behind it survives
  // restarts; this one saves even the round trip.
  const memo = new Map();
  // What a thumbnail was drawn FROM, not just what of. The same id is a
  // different picture on a different version, in an instance whose mods
  // supply it, and again with that instance's packs allowed to override it --
  // and the cache is on disk, so without this a block drawn once came back
  // wrong for every other instance and never refreshed.
  const keyOf = (it, state, ctx) => [
    it.kind, it.id, state || '',
    (ctx && ctx.version) || '-',
    (ctx && ctx.overrides) ? `i${ctx.instanceId ?? '-'}` : '-',
    // A straight-on unlit view is a different picture of the same block, so
    // it cannot share the icon's cache entry.
    (ctx && ctx.view) ? `v${ctx.view}` : '-',
  ].join('|');

  // One drawing queue. Two WebGL contexts racing makes both slower, and
  // Chromium starts dropping contexts past a dozen or so.
  const queue = [];
  let working = false;
  function enqueue(fn) {
    return new Promise((res) => {
      queue.push({ fn, res });
      pump();
    });
  }
  async function pump() {
    if (working) return;
    working = true;
    while (queue.length) {
      const job = queue.shift();
      let out = null;
      try { out = await job.fn(); } catch { /* one failed cell is not the grid */ }
      job.res(out);
    }
    working = false;
  }

  // The description a cell was drawn from, kept so that picking it can open
  // the adjust dialog without asking for it all over again.
  const described = new Map();

  async function describe(it, ctx, state) {
    const key = keyOf(it, state, ctx);
    if (described.has(key)) return described.get(key);
    const p = it.kind === 'entity'
      ? ipcRenderer.invoke('model:entity', {
        profileId: ctx.instanceId, version: ctx.version, name: it.id.replace(/^entity:/, ''),
        overrides: !!ctx.overrides,
      })
      : ipcRenderer.invoke('model:describe', {
        profileId: ctx.instanceId, version: ctx.version, id: it.id, state,
        overrides: !!ctx.overrides,
      });
    described.set(key, p);
    return p;
  }

  async function draw(it, ctx, state) {
    const key = keyOf(it, state, ctx);
    if (memo.has(key)) return memo.get(key);
    const p = (async () => {
      const desc = await describe(it, ctx, state);
      if (!desc || desc.error) return null;
      // The usual thumbnail is the isometric icon. A host that is choosing
      // a WALL asks for the view it will actually get: straight on from one
      // side, framed by the block, and unlit -- which for a full cube comes
      // out as exactly its side texture.
      const url = await enqueue(() => window.BlockRender.render(desc, ctx.view
        ? { size: CELL_PX, view: ctx.view, span: 16, shade: false }
        : { size: CELL_PX, rotX: desc.rotX || 0, rotY: desc.rotY || 0, uvlock: !!desc.uvlock }));
      if (url) ipcRenderer.invoke('model:thumbPut', { key, dataUrl: url }).catch(() => { });
      return url;
    })();
    memo.set(key, p);
    return p;
  }

  function cellFor(it, ctx, state) {
    const cell = document.createElement('div');
    cell.className = 'ip-cell';
    cell.title = (it.ns && it.ns !== 'minecraft' ? it.ns + ':' : '') + it.name
      + (state ? ` [${state}]` : '') + (it.kind === 'entity' ? ' (entity)' : '');
    const img = document.createElement('img');
    img.alt = '';
    img.style.cssText = 'padding:2px;object-fit:contain;';
    cell.appendChild(img);
    cell._item = it;
    cell._state = state || '';
    cell.onclick = async () => {
      const url = img.getAttribute('src') || await draw(it, ctx, state);
      if (!url) return;
      // The description comes with it: what is picked here is a model, and
      // the next step is a chance to turn it, size it, and switch off a part
      // the game would not have drawn.
      let desc = null;
      try { desc = await describe(it, ctx, state); } catch { /* the picture will do */ }
      ctx.onPick(url, {
        desc: desc && !desc.error ? desc : null, item: it, state: state || '',
        // So the adjust dialog's own re-describes (a variant, another state)
        // come back from the same sources this was drawn from.
        overrides: !!ctx.overrides,
      });
    };
    return cell;
  }

  // Draw the cells that are on screen, nearest the top first. An
  // IntersectionObserver rather than a scroll handler, so a cell that is never
  // scrolled to is never drawn.
  function watcher(ctx) {
    let io = null;
    try {
      io = new IntersectionObserver((entries) => {
        for (const e of entries) {
          if (!e.isIntersecting) continue;
          const cell = e.target;
          io.unobserve(cell);
          const img = cell.querySelector('img');
          if (!img || img.getAttribute('src')) continue;
          draw(cell._item, ctx, cell._state).then(url => {
            if (!url) { cell.remove(); return; }
            img.src = url;
          });
        }
      }, { root: null, rootMargin: '200px' });
    } catch { /* no observer: draw everything */ }
    return io;
  }

  async function prefill(cells, ctx) {
    // One round trip for every thumbnail already on disk, before any drawing
    // starts. This is what makes a second visit instant.
    if (!ipcRenderer) return;
    const keys = cells.map(c => keyOf(c._item, c._state, ctx));
    let got = {};
    try { got = await ipcRenderer.invoke('model:thumbs', { keys }); } catch { return; }
    for (const c of cells) {
      const k = keyOf(c._item, c._state, ctx);
      const url = got[k];
      if (!url) continue;
      memo.set(k, Promise.resolve(url));
      const img = c.querySelector('img');
      if (img && !img.getAttribute('src')) img.src = url;
    }
  }

  function mount(container, opts) {
    // Its own styles, rather than relying on whoever mounted it having put
    // the icon picker's up: without them the grid is not a grid at all and
    // the cells come out as a list down the page.
    ensureStyle();
    const ctx = {
      instanceId: opts.instanceId ?? null,
      version: opts.version || null,
      // Which sources the catalogue is drawn from, and whether this
      // instance's packs are allowed to override what the jar has. See
      // stackFor in backend/icon-models.js.
      vanilla: true,
      modded: true,
      overrides: false,
      // Which way the thumbnails are drawn, when the host wants the picture
      // it is going to use rather than an icon.
      view: opts.view || null,
      onPick: opts.onPick || (() => { }),
    };
    // The source switches only make sense for an instance: a bare version has
    // nothing but its jar.
    const hasInstance = ctx.instanceId != null;
    // Where only one kind is wanted -- the background takes blocks and
    // nothing else -- the switches have nothing to offer and are left out.
    const only = Array.isArray(opts.only) && opts.only.length ? opts.only : null;
    const KIND_WORD = { block: 'blocks', item: 'items', entity: 'mobs' };
    const looking = (only || ['block', 'item', 'entity']).map(k => KIND_WORD[k] || k);
    container.innerHTML = `
      <div class="mp-bar">
        <input type="text" class="mp-search" placeholder="Search ${looking.join(', ').replace(/, ([^,]*)$/, ' and $1')}…" />
        <div class="mp-kinds" ${only ? 'style="display:none;"' : ''}>
          <label><input type="checkbox" data-kind="block" checked> Blocks</label>
          <label><input type="checkbox" data-kind="item" checked> Items</label>
          <label><input type="checkbox" data-kind="entity" checked> Mobs</label>
        </div>
      </div>
      <div class="mp-bar mp-sources" ${hasInstance || opts.sources ? '' : 'style="display:none;"'}>
        <div class="mp-kinds">
          <label title="Everything the game itself has"><input type="checkbox" data-src="vanilla" checked> Vanilla</label>
          <label title="Everything this instance's mods add"><input type="checkbox" data-src="modded" checked> Modded</label>
          <label title="Draw them with this instance's enabled resource packs and mods on top"><input type="checkbox" data-src="overrides"> Resource packs</label>
        </div>
      </div>
      <div class="ip-grid mp-grid"></div>
      <div class="mp-more" style="display:none;"></div>`;
    const search = container.querySelector('.mp-search');
    const grid = container.querySelector('.mp-grid');
    const more = container.querySelector('.mp-more');
    const kindBoxes = [...container.querySelectorAll('.mp-kinds input[data-kind]')];
    const srcBoxes = [...container.querySelectorAll('.mp-kinds input[data-src]')];
    let io = watcher(ctx);
    let seq = 0, offset = 0, total = 0, query = '';

    const kinds = () => (only || kindBoxes.filter(b => b.checked).map(b => b.dataset.kind));

    // The scrolling box the grid lives in, so a reload can put you back where
    // you were. Toggling a switch rebuilds the list, which emptied the grid and
    // threw the scroll to the top -- and left it there even when exactly the
    // same things came back.
    const scroller = () => {
      let n = grid.parentElement;
      while (n && n !== document.body) {
        const o = getComputedStyle(n).overflowY;
        if ((o === 'auto' || o === 'scroll') && n.scrollHeight > n.clientHeight) return n;
        n = n.parentElement;
      }
      return null;
    };

    // Set while a reload is working its way back to where it was.
    let restore = null;
    const putBack = () => {
      if (!restore || !restore.box.isConnected) return;
      const { box, wasAt } = restore;
      box.scrollTop = Math.min(wasAt, Math.max(0, box.scrollHeight - box.clientHeight));
    };

    function showWaiting() {
      const box = document.createElement('div');
      box.className = 'mp-wait';
      box.innerHTML = '<div class="mp-spin"></div><div class="mp-wait-text"></div><div class="mp-wait-time"></div>';
      // The launcher's own loader -- the pistons pushing redstone round --
      // rather than a ring like every other program's. The ring stays only
      // for a page that has not got loading.js.
      let pistons = null;
      if (window.Loading && typeof window.Loading.mount === 'function') {
        const spot = box.querySelector('.mp-spin');
        spot.className = 'mp-pistons';
        try { pistons = window.Loading.mount(spot, { size: 48 }); } catch { pistons = null; }
      }
      const text = box.querySelector('.mp-wait-text');
      const time = box.querySelector('.mp-wait-time');
      text.textContent = 'Loading the blocks, items and mobs…';
      grid.appendChild(box);
      const t0 = Date.now();
      const tick = setInterval(() => {
        if (!box.isConnected) { clearInterval(tick); return; }
        const secs = Math.round((Date.now() - t0) / 1000);
        if (secs >= 3) {
          text.textContent = "Reading them out of the game's files. The first time for a version takes a while; after that it is quick.";
          time.textContent = secs + 's';
        }
      }, 1000);
      return {
        stop() {
          clearInterval(tick);
          if (pistons && pistons.stop) { try { pistons.stop(); } catch { /* gone already */ } }
          box.remove();
        },
      };
    }

    async function load(reset) {
      const mine = ++seq;
      loading = true;
      const box = reset ? scroller() : null;
      const wasAt = box ? box.scrollTop : 0;
      const hadRoom = box ? box.scrollHeight : 0;
      // How many were on show before. A reload starts at the first page
      // again, so getting back to where you were means loading back to it.
      const wasShowing = reset ? offset : 0;
      if (reset) {
        offset = 0;
        grid.innerHTML = '';
        if (io) { io.disconnect(); io = watcher(ctx); }
      }
      more.textContent = 'Loading…';
      more.style.display = '';
      // An empty grid while it loads is a blank box that looks like "there is
      // nothing here" -- and the first look at a version is the slow one,
      // because the blocks, items and mobs are read out of the game's own
      // files before anything can be listed. So the grid itself says it is
      // working, with a spinner and how long it has been at it.
      const waiting = grid.children.length ? null : showWaiting();
      if (waiting) more.style.display = 'none';      // the grid is saying it already
      let r;
      try {
        r = await ipcRenderer.invoke('model:list', {
          profileId: ctx.instanceId, version: ctx.version,
          query, kinds: kinds(), limit: PAGE, offset,
          vanilla: ctx.vanilla, modded: ctx.modded, overrides: ctx.overrides,
        });
      } catch { r = null; }
      if (waiting) waiting.stop();
      if (mine !== seq) { loading = false; return; }  // a newer search overtook
      if (!r || r.error || !r.items) {
        loading = false;
        more.textContent = (r && r.error) || 'Nothing to show for this version yet.';
        return;
      }
      total = r.total;
      const cells = r.items.map(it => cellFor(it, ctx, ''));
      for (const c of cells) { grid.appendChild(c); if (io) io.observe(c); }
      offset += r.items.length;
      await prefill(cells, ctx);
      loading = false;
      if (mine !== seq) return;
      if (restore && !reset) {
        if (offset < restore.want && offset < total) { putBack(); load(false); return; }
        putBack();
        // The grid fills in as thumbnails arrive, so the height it ends at is
        // not the height it starts at; once more on the next frame.
        const again = restore;
        requestAnimationFrame(() => { if (again === restore) putBack(); });
        restore = null;
      }
      // Back where you were: the pages you had, then the place you were at.
      if (box && wasAt && box.isConnected) {
        restore = { box, wasAt, hadRoom, want: wasShowing };
        if (offset < wasShowing && offset < total) { putBack(); load(false); return; }
        putBack();
        restore = null;
      }
      if (offset < total) {
        more.style.display = '';
        more.innerHTML = `<button class="mp-moreBtn">Show more (${total - offset} left)</button>`;
        more.querySelector('button').onclick = () => load(false);
        // ...and it loads itself when you reach it, so scrolling to the
        // bottom is enough and the button is only there to say how many are
        // left.
        watchMore();
      } else {
        more.style.display = total ? 'none' : '';
        if (!total) more.textContent = 'No match.';
      }
    }

    // Reaching the end asks for the next page. One observer, re-pointed at
    // the button each time, so a page that loads instantly does not chain
    // into a dozen more before anything has been seen.
    let moreIo = null;
    let loading = false;
    function watchMore() {
      if (!moreIo) {
        try {
          moreIo = new IntersectionObserver((es) => {
            if (!es.some(e => e.isIntersecting) || loading) return;
            if (offset >= total) return;
            load(false);
          }, { root: null, rootMargin: '300px' });
        } catch { return; }
      }
      moreIo.disconnect();
      moreIo.observe(more);
    }

    let timer = null;
    search.addEventListener('input', () => {
      clearTimeout(timer);
      timer = setTimeout(() => { query = search.value.trim(); load(true); }, DEBOUNCE);
    });
    for (const b of kindBoxes) b.addEventListener('change', () => load(true));
    for (const b of srcBoxes) {
      b.addEventListener('change', () => {
        ctx[b.dataset.src] = b.checked;
        // Turning the pack overrides on or off changes the PICTURES, not just
        // which of them are listed, so what has already been drawn is no
        // longer the answer.
        if (b.dataset.src === 'overrides') { memo.clear(); described.clear(); }
        load(true);
      });
    }
    load(true);
    return {
      reload: () => load(true),
      // Which instance's blocks are listed, changed after mounting -- the
      // background's picker offers that as a dropdown, since a background
      // belongs to no instance but can be made of any instance's mods.
      setInstance: (id) => {
        ctx.instanceId = id ?? null;
        const bar = container.querySelector('.mp-sources');
        if (bar) bar.style.display = ctx.instanceId != null ? '' : 'none';
        if (ctx.instanceId == null) ctx.overrides = false;
        load(true);
      },
    };
  }

  function ensureStyle() {
    if (document.getElementById('modelpicker-style')) return;
    const s = document.createElement('style');
    s.id = 'modelpicker-style';
    s.textContent = `
      .mp-bar { display:flex; gap:8px; align-items:center; flex-wrap:wrap; margin:4px 0 6px; }
      .mp-bar .mp-search { flex:1 1 180px; min-width:140px; margin:0; }
      .mp-kinds { display:flex; gap:10px; font-size:12px; opacity:0.85; }
      .mp-sources { margin-top:-2px; }
      .mp-kinds label { display:flex; align-items:center; gap:4px; }
      /* A plain checkbox, whatever the page around it does to its own.
         The settings page styles checkboxes as switches, and an unstyled
         one picking up half of that came out as a raised block sitting
         above the words. */
      .mp-kinds input[type="checkbox"] {
        appearance:auto; -webkit-appearance:checkbox;
        width:13px; height:13px; min-width:0; min-height:0; flex:0 0 auto;
        margin:0; padding:0; border:0; border-radius:0; background:none;
        box-shadow:none; transform:none; position:static; inset:auto;
        vertical-align:middle; accent-color:var(--base-color,#b30c0c);
      }
      .mp-kinds input[type="checkbox"]::before,
      .mp-kinds input[type="checkbox"]::after { content:none; display:none; }
      /* The picker's own .ip-grid rules cover this when it is mounted there,
         but repeating the essentials means the grid is not at the mercy of
         load order, or of being mounted anywhere else. */
      /* A fixed height, not a maximum: the grid is emptied and refilled
         whenever a switch is changed or a search is typed, and with a
         maximum the whole dialog jumped shorter and then taller again as
         the cells came back. */
      .mp-grid { display:grid; grid-template-columns:repeat(auto-fill,minmax(56px,1fr)); gap:8px;
                 height:300px; align-content:start; overflow-y:auto; padding:4px; }
      .mp-grid .ip-cell { width:56px; height:56px; border:2px solid var(--border-dark,#444);
                 border-radius:var(--border-radius,6px); cursor:pointer; display:flex;
                 align-items:center; justify-content:center; background:var(--menu-bg,#222); overflow:hidden; }
      .mp-grid .ip-cell:hover { border-color:var(--accent,#c33); }
      .mp-grid .ip-cell img { width:100%; height:100%; object-fit:contain; }
      .mp-more { font-size:12px; opacity:0.75; text-align:center; padding:6px 0; }
      /* Shown inside the grid while it is empty and loading, so a long first
         load is visibly a load and not an empty result. */
      .mp-wait { grid-column:1 / -1; align-self:center; justify-self:center; margin-top:90px;
                 display:flex; flex-direction:column; align-items:center; gap:8px;
                 font-size:12px; opacity:0.85; text-align:center; max-width:320px; }
      .mp-spin { width:26px; height:26px; border-radius:50%;
                 border:3px solid var(--border-dark,#444); border-top-color:var(--base-color,#c33);
                 animation:mp-spin 0.9s linear infinite; }
      .mp-wait-time { opacity:0.6; font-size:11px; min-height:1em; }
      .mp-pistons { width:48px; height:48px; }
      @keyframes mp-spin { to { transform:rotate(360deg); } }
      .mp-more button { margin:0; }`;
    document.head.appendChild(s);
  }

  // One item's icon by its id, for showing a thing rather than choosing
  // one -- a player's inventory on a server's Summary. From the disk cache
  // when it has been drawn before, drawn (and cached) when not.
  async function iconOf(id, ctx = {}) {
    if (!ipcRenderer || !id) return null;
    const it = { kind: 'item', id: String(id).includes(':') ? String(id) : 'minecraft:' + id };
    const c = { instanceId: ctx.instanceId ?? null, version: ctx.version || null };
    const key = keyOf(it, '', c);
    if (memo.has(key)) return memo.get(key);
    try {
      const got = await ipcRenderer.invoke('model:thumbs', { keys: [key] });
      if (got && got[key]) { memo.set(key, Promise.resolve(got[key])); return got[key]; }
    } catch { /* drawn below */ }
    return draw(it, c, '');
  }

  window.ModelPicker = { mount, ensureStyle, draw, keyOf, iconOf };
})();
