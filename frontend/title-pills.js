// Accounts and Minecraft friends, in the title bar beside the running
// instances -- the same kind of pill, opening the same kind of panel.
//
// Accounts was a sidebar entry next to Skins, and the two were both a face:
// which one was which had to be learnt. The account in use is now a pill
// with its head and name; its panel picks another, removes one, or opens the
// dialog for adding one (add-account.js) -- the accounts page is gone. To
// its left, "N friends online": the friends list of the account in use -- its tabs, your
// own status, adding by name and answering requests -- in a drop-down.
//
// Loaded by the shell only. The panels use the instances pill's styles
// (.ib-*, sidebar.js), so the three read as one row.
(function () {
  if (window.TitlePills) return;
  const { ipcRenderer } = require('electron');
  const bar = document.querySelector('#toolbar .toolbar-buttons');
  const procs = document.getElementById('instance-processes');
  if (!bar || !procs) return;

  const style = document.createElement('style');
  style.textContent = `
    #toolbar .toolbar-buttons .tp-wrap { position:relative; display:flex; flex-direction:column; justify-content:center; }
    #toolbar .toolbar-buttons .tp-wrap .ib-pill img.head { width:26px; height:26px; border-radius:5px; image-rendering:pixelated; flex:0 0 26px; }
    #toolbar .toolbar-buttons .tp-wrap.tp-faceonly .ib-pill { padding:3px 4px 3px 5px; gap:3px; }
    /* The face sat on the text baseline inside its holder, which left a gap
       under it and put it a pixel above the middle of the bar. */
    #toolbar .toolbar-buttons #account-pill .ib-pill > span:first-child { display:flex; align-items:center; }
    #toolbar .toolbar-buttons .tp-wrap .ib-pill img.head { display:block; }
    #toolbar .toolbar-buttons .tp-wrap.tp-faceonly .ib-pill .t { display:none; }
    /* The bar's buttons gain a 2px border on hover; these have none to start
       with, so that border made a hovered tab grow and the panel shift. */
    #toolbar .toolbar-buttons .tp-wrap button:hover { border:none; }
    #toolbar .toolbar-buttons .tp-wrap .ib-pill .material-icons.lead { font-size:18px; opacity:0.9; }
    #toolbar .toolbar-buttons .tp-wrap .ib-panel { width:340px; }
    #toolbar .toolbar-buttons .tp-head { display:flex; align-items:center; gap:8px; padding:4px 6px 8px; font-size:12px; opacity:0.85; }
    #toolbar .toolbar-buttons .tp-head .grow { flex:1; }
    #toolbar .toolbar-buttons .tp-row { display:flex; align-items:center; gap:10px; padding:7px 8px; border-radius:var(--border-radius); cursor:pointer; transition:background 0.15s ease; }
    #toolbar .toolbar-buttons .tp-row:hover { background:rgba(255,255,255,0.07); }
    #toolbar .toolbar-buttons .tp-row.on { background:color-mix(in srgb, var(--base-color) 45%, transparent); }
    #toolbar .toolbar-buttons .tp-row img { width:28px; height:28px; flex:0 0 28px; border-radius:6px; image-rendering:pixelated; background:var(--very-dark); }
    #toolbar .toolbar-buttons .tp-row .mid { flex:1; min-width:0; }
    #toolbar .toolbar-buttons .tp-row .n { font-size:13px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
    #toolbar .toolbar-buttons .tp-row .s { font-size:11px; opacity:0.72; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
    #toolbar .toolbar-buttons .tp-row .s.on { color:#6ee08a; opacity:1; } #toolbar .toolbar-buttons .tp-row .s.server { color:#7fb7ff; opacity:1; }
    #toolbar .toolbar-buttons .tp-row .check { font-size:18px; opacity:0.9; }
    #toolbar .toolbar-buttons .tp-mini { flex:0 0 auto; border:none; background:rgba(255,255,255,0.08); color:var(--text-color); border-radius:var(--border-radius);
      padding:4px 8px; cursor:pointer; font:inherit; font-size:11px; white-space:nowrap; transition:background 0.15s ease; }
    #toolbar .toolbar-buttons .tp-mini:hover { background:rgba(255,255,255,0.16); }
    #toolbar .toolbar-buttons .tp-mini.warn:hover { background:rgba(255,0,0,0.6); }
    #toolbar .toolbar-buttons .tp-x { opacity:0; } #toolbar .toolbar-buttons .tp-row:hover .tp-x { opacity:1; }
    #toolbar .toolbar-buttons .tp-sep { height:1px; margin:6px 4px; background:rgba(255,255,255,0.1); }
    #toolbar .toolbar-buttons .tp-wrap button.tp-act { display:flex; align-items:center; gap:8px; width:100%; box-sizing:border-box; padding:8px; border:none; background:none;
      color:var(--text-color); font:inherit; font-size:13px; text-align:left; text-transform:none; border-radius:var(--border-radius); cursor:pointer; }
    #toolbar .toolbar-buttons .tp-act:hover { background:rgba(255,255,255,0.07); }
    #toolbar .toolbar-buttons .tp-act .material-icons { font-size:18px; opacity:0.85; }
    #toolbar .toolbar-buttons .tp-line { display:flex; gap:6px; padding:4px 6px; }
    #toolbar .toolbar-buttons .tp-line input { flex:1; min-width:0; height:30px; box-sizing:border-box; padding:0 10px; margin:0; border-radius:var(--border-radius);
      border:1px solid var(--border-dark); background:var(--very-dark); color:var(--text-color); font:inherit; font-size:12px; }
    #toolbar .toolbar-buttons .tp-tabs { display:flex; gap:4px; padding:0 4px 6px; }
    #toolbar .toolbar-buttons .tp-tab { flex:1; border:none; background:rgba(255,255,255,0.06); color:var(--text-color); font:inherit; font-size:11px; padding:5px 4px;
      border-radius:var(--border-radius); cursor:pointer; }
    #toolbar .toolbar-buttons .tp-tab.on { background:var(--base-color); }
    #toolbar .toolbar-buttons .tp-select { height:26px; margin:0; padding:0 6px; border-radius:var(--border-radius); border:1px solid var(--border-dark);
      background:var(--very-dark); color:var(--text-color); font:inherit; font-size:11px; }
    #toolbar .toolbar-buttons .tp-scroll { max-height:236px; overflow-y:auto; }
    #toolbar .toolbar-buttons #account-pill .tp-row { touch-action:none; }
    #toolbar .toolbar-buttons .tp-row.dragging { position:relative; z-index:2; cursor:grabbing; background:color-mix(in srgb, var(--secondary-color) 70%, black);
      box-shadow:0 10px 24px rgba(0,0,0,0.5); transition:none; }
    #toolbar .toolbar-buttons .tp-drag { font-size:16px; opacity:0; margin-left:-4px; cursor:grab; transition:opacity 0.15s; }
    #toolbar .toolbar-buttons #account-pill .tp-row:hover .tp-drag { opacity:0.5; }
    #toolbar .toolbar-buttons .tp-empty { padding:14px 8px; font-size:12px; opacity:0.7; text-align:center; }
    /* Three pills now: they keep their size and the title in the middle
       gives way, rather than "No running instances" being cut to
       "No running inst". */
    #toolbar #instance-processes, #toolbar .toolbar-buttons .tp-wrap, #toolbar .toolbar-buttons > button { flex-shrink: 0; }
    /* The right-hand group takes what it needs; the title stays centred on
       the window, over the bar, and steps aside (titleFits below) when the
       pills reach it. */
    #toolbar .toolbar-buttons { flex: 1 0 auto; }
    #toolbar .drag-region { position: absolute; left: 50%; transform: translateX(-50%); }
    /* Not enough room in the middle: the title takes the gap between the two
       groups, and shortens with "…" rather than disappearing. */
    #toolbar.tp-squeeze .drag-region { position: static; transform: none; flex: 1 1 0; min-width: 0; overflow: hidden; text-overflow: ellipsis; text-align: center; padding: 0 8px; }
    #toolbar.tp-squeeze .toolbar-buttons-left { flex: 0 0 auto; }
    #toolbar.tp-squeeze .toolbar-buttons { flex: 0 0 auto; }
    /* In the title bar, but not a handle to drag the window by. */
    #toolbar .tp-wrap, #toolbar .tp-wrap .ib-panel { -webkit-app-region: no-drag; }
    #toolbar .toolbar-buttons .tp-wrap button { width:auto; height:auto; display:inline-flex; align-items:center; justify-content:flex-start; }
    #toolbar .toolbar-buttons .tp-wrap button.tp-tab { justify-content:center; }`;
  document.head.appendChild(style);

  // A pill and its panel, opened and closed the way the instances one is.
  function pill(id, title) {
    const wrap = document.createElement('div');
    wrap.className = 'ib-wrap tp-wrap';
    wrap.id = id;
    const p = document.createElement('div');
    p.className = 'ib-pill';
    p.setAttribute('role', 'button');
    p.tabIndex = 0;
    p.title = title;
    const lead = document.createElement('span');
    const text = document.createElement('span');
    text.className = 't';
    const caret = document.createElement('i');
    caret.className = 'material-icons caret';
    caret.textContent = 'expand_more';
    p.append(lead, text, caret);
    const panel = document.createElement('div');
    panel.className = 'ib-panel';
    wrap.append(p, panel);
    let open = false;
    const place = () => {
      const r = wrap.getBoundingClientRect();
      panel.style.top = (r.bottom + 6) + 'px';
      panel.style.right = Math.max(6, window.innerWidth - r.right) + 'px';
    };
    const api = {
      wrap, pill: p, lead, text, panel, onOpen: null, onClose: null,
      get open() { return open; },
      setOpen(v) {
        const was = open;
        open = !!v;
        if (open) { place(); if (api.onOpen) api.onOpen(); }
        else if (was && api.onClose) api.onClose();
        wrap.classList.toggle('open', open);
      },
    };
    p.onclick = (e) => { e.stopPropagation(); api.setOpen(!open); };
    p.onkeydown = (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); api.setOpen(!open); } };
    document.addEventListener('mousedown', (e) => { if (open && !wrap.contains(e.target)) api.setOpen(false); });
    document.addEventListener('keydown', (e) => { if (open && e.key === 'Escape') api.setOpen(false); });
    window.addEventListener('resize', () => { if (open) place(); });
    return api;
  }

  const face = (img, p, size) => {
    const name = p.type === 'microsoft' ? (p.auth && p.auth.name) || 'Microsoft account' : (p.username || 'Offline');
    headInto(img, { uuid: (p.auth && p.auth.uuid) || p.uuid, name, size, offline: p.type !== 'microsoft', playerId: p.type !== 'microsoft' ? p.id : null });
    return name;
  };
  // Heads, ready before they are looked at.
  //
  // The drop-downs were built when they were opened, and each head in them
  // was then asked for and loaded: a list of grey squares that filled in a
  // moment later, every time. Now each head's address is kept once known,
  // set straight onto its <img> when a row is drawn, and the picture itself
  // loaded ahead (warm) -- and the lists are drawn when their data arrives,
  // not when they open, so opening one only shows what is already there.
  const knownHead = new Map();
  // What the pills showed last time, drawn at once on the next start -- they
  // used to come up as "Sign in" and "No friends online" and change a moment
  // later when the answers arrived. Names and ids only: nothing that signs in.
  const LAST = 'titlePills:last';
  const lastGet = () => { try { return JSON.parse(localStorage.getItem(LAST) || 'null') || {}; } catch { return {}; } };
  const lastSet = (patch) => { try { localStorage.setItem(LAST, JSON.stringify(Object.assign(lastGet(), patch))); } catch { /* only costs the next start a moment */ } };
  const slim = (p) => ({ id: p.id, type: p.type, username: p.username, uuid: p.uuid, auth: p.auth ? { name: p.auth.name, uuid: p.auth.uuid } : undefined });
  const LAST0 = lastGet();
  for (const [k, u] of Object.entries(LAST0.heads || {})) if (typeof u === 'string') knownHead.set(k, u);
  const headKey = (o) => [o.offline ? 'off' : 'on', o.playerId == null ? '' : String(o.playerId),
    String(o.uuid || '').replace(/-/g, '').toLowerCase(), String(o.name || '').toLowerCase()].join('|');
  const warmed = new Set();
  const warm = (u) => { if (warmed.has(u)) return; warmed.add(u); const i = new Image(); i.src = u; if (i.decode) i.decode().catch(() => { }); };
  function headUrl(o) {
    const k = headKey(o);
    if (knownHead.has(k)) return Promise.resolve(knownHead.get(k));
    if (!window.PlayerHead || !window.PlayerHead.url) return Promise.resolve(null);
    return window.PlayerHead.url(o).then((r) => {
      const u = r && r.url;
      if (u) {
        knownHead.set(k, u); warm(u);
        // The faces of your own accounts are kept for the next start.
        if (u.length < 30000 && players.some(p => p.id != null && (String(p.id) === String(o.playerId) || String((p.auth && p.auth.uuid) || p.uuid || '').replace(/-/g, '').toLowerCase() === String(o.uuid || '').replace(/-/g, '').toLowerCase()))) {
          const heads = Object.assign({}, lastGet().heads || {}); heads[k] = u;
          const keys = Object.keys(heads); while (keys.length > 8) delete heads[keys.shift()];
          lastSet({ heads });
        }
      }
      return u || null;
    }).catch(() => null);
  }
  function headInto(img, o) {
    img.style.imageRendering = 'pixelated';
    const k = headKey(o);
    if (knownHead.has(k)) { img.src = knownHead.get(k); return; }
    if (!window.PlayerHead || !window.PlayerHead.url) { if (window.setPlayerHead) window.setPlayerHead(img, o); return; }
    headUrl(o).then((u) => { if (u) img.src = u; });
  }
  const confirmIt = async (text, title) => (window.uiConfirm
    ? window.uiConfirm(text, { title, ok: 'Remove', danger: true })
    : window.confirm(text));

  // ── Accounts ──────────────────────────────────────────────────────────────
  // Every account in a list that scrolls once there are more than fit, and
  // "Add account", which opens the accounts page's own dialog for adding one
  // (add-account.js) over whatever page is showing.
  const acc = pill('account-pill', 'Accounts');
  let players = Array.isArray(LAST0.players) ? LAST0.players : [], selected = LAST0.selected ?? null;

  function paintAccountPill() {
    const p = players.find(x => String(x.id) === String(selected));
    acc.lead.innerHTML = '';
    // The account in use is its face, as big as the bar allows; its name is
    // in the tooltip and the drop-down. With none, it says what to do.
    acc.wrap.classList.toggle('tp-faceonly', !!p);
    if (p) {
      const img = document.createElement('img');
      img.className = 'head';
      const name = face(img, p, 26);
      acc.text.textContent = '';
      acc.pill.title = `${name} · Accounts`;
      acc.lead.appendChild(img);
    } else {
      acc.lead.innerHTML = '<i class="material-icons lead">login</i>';
      acc.text.textContent = players.length ? 'Pick an account' : 'Sign in';
      acc.pill.title = 'Accounts';
    }
  }

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  };

  function addAccount() {
    acc.setOpen(false);
    if (window.AddAccount) window.AddAccount.open();
  }

  function paintAccounts() {
    const box = acc.panel;
    box.innerHTML = '';
    const head = el('div', 'tp-head');
    head.appendChild(el('span', 'grow', 'Accounts'));
    if (players.length > 1) head.appendChild(el('span', null, String(players.length)));
    box.appendChild(head);
    const list = el('div', 'tp-scroll');
    box.appendChild(list);
    if (!players.length) list.appendChild(el('div', 'tp-empty', 'No accounts yet. Add one to play.'));
    for (const p of players) {
      const on = String(p.id) === String(selected);
      const row = el('div', 'tp-row' + (on ? ' on' : ''));
      row.dataset.id = p.id;
      if (players.length > 1) { const h = el('i', 'material-icons tp-drag', 'drag_indicator'); h.title = 'Drag to put them in order'; row.appendChild(h); }
      const img = document.createElement('img');
      const mid = el('div', 'mid');
      const n = el('div', 'n', face(img, p, 28));
      const s = el('div', 's', p.type === 'microsoft' ? 'Microsoft account' : 'Offline account');
      mid.append(n, s);
      row.append(img, mid);
      if (on) row.appendChild(el('i', 'material-icons check', 'check'));
      const x = el('button', 'tp-mini warn tp-x', 'Remove');
      x.onclick = async (e) => {
        e.stopPropagation();
        if (!await confirmIt(`Remove ${n.textContent} from the launcher? It can be added again.`, 'Remove account')) return;
        ipcRenderer.send('delete-player', p.id);
      };
      row.appendChild(x);
      // The click that ends a drag is not a choice of account.
      // A new press starts afresh, so a drag never eats a later click.
      row.onclick = () => { if (row._dragged) { row._dragged = false; return; } ipcRenderer.send('set-selected-player', p.id); acc.setOpen(false); };
      row.addEventListener('pointerdown', (e) => startDrag(e, row, list));
      list.appendChild(row);
    }
    box.appendChild(el('div', 'tp-sep'));
    const b = el('button', 'tp-act tp-add');
    b.innerHTML = '<i class="material-icons">person_add</i><span>Add account</span>';
    b.onclick = addAccount;
    box.appendChild(b);
  }

  // Dragging an account up or down the list puts them in that order, as the
  // accounts page let you. The row follows the pointer, the others step out
  // of its way, and the order is saved when it is let go (players:reorder).
  function startDrag(e, row, list) {
    if (e.button !== 0 || e.target.closest('button')) return;
    row._dragged = false;
    const startY = e.clientY;
    let moving = false;
    const rows = () => [...list.querySelectorAll('.tp-row')];
    const before = rows().map(r => r.dataset.id);
    const move = (ev) => {
      const dy = ev.clientY - startY;
      if (!moving) {
        if (Math.abs(dy) < 5) return;
        moving = true;
        row.classList.add('dragging');
        try { row.setPointerCapture(e.pointerId); } catch { }
      }
      // Where it would land: before the first row whose middle is below it.
      const others = rows().filter(r => r !== row);
      const y = ev.clientY;
      const next = others.find(r => { const b = r.getBoundingClientRect(); return y < b.top + b.height / 2; }) || null;
      if (row.nextElementSibling !== next) list.insertBefore(row, next);
      // The row stays under the pointer, wherever the list has put it.
      row.style.transform = '';
      const b = row.getBoundingClientRect();
      row.style.transform = `translateY(${y - (b.top + b.height / 2)}px)`;
    };
    const up = async () => {
      document.removeEventListener('pointermove', move);
      document.removeEventListener('pointerup', up);
      document.removeEventListener('pointercancel', up);
      if (!moving) return;
      row.classList.remove('dragging');
      row.style.transform = '';
      row._dragged = true;
      const after = rows().map(r => r.dataset.id);
      if (after.join() === before.join()) return;
      const byId = new Map(players.map(p => [String(p.id), p]));
      players = after.map(id => byId.get(String(id))).filter(Boolean);
      try { await ipcRenderer.invoke('players:reorder', { order: after }); } catch { }
    };
    document.addEventListener('pointermove', move);
    document.addEventListener('pointerup', up);
    document.addEventListener('pointercancel', up);
  }

  async function refreshAccounts() {
    try { selected = await ipcRenderer.invoke('get-selected-player'); } catch { }
    paintAccountPill();
    paintAccounts();
    lastSet({ players: players.map(slim), selected });
  }
  ipcRenderer.on('players-list', (_e, list) => { players = list || []; refreshAccounts(); });
  ipcRenderer.on('players-updated', (_e, list) => { players = list || []; refreshAccounts(); });
  ipcRenderer.on('selected-player-changed', (_e, id) => { selected = id; paintAccountPill(); paintAccounts(); loadFriends(); });

  // ── Friends ───────────────────────────────────────────────────────────────
  const fr = pill('friends-pill', 'Friends');
  fr.lead.innerHTML = '<i class="material-icons lead">group</i>';
  const STATUS = { ONLINE: 'Online', OFFLINE: 'Offline', PLAYING_OFFLINE: 'In singleplayer', PLAYING_SERVER: 'On a server', PLAYING_HOSTED_SERVER: 'On a server', PLAYING_REALMS: 'On a realm' };
  const stClass = (st) => st === 'ONLINE' || st === 'PLAYING_OFFLINE' ? 'on' : /SERVER|REALMS/.test(st || '') ? 'server' : '';
  const undash = (u) => String(u || '').replace(/-/g, '').toLowerCase();
  const FR = { friends: [], incoming: [], outgoing: [], presence: {}, tab: 'friends', note: null, busy: false, filter: '',
    myStatus: (() => { try { return localStorage.getItem('frMyStatus') || 'ONLINE'; } catch { return 'ONLINE'; } })() };
  const onlineCount = () => FR.friends.filter(f => (FR.presence[undash(f.profileId)] || 'OFFLINE') !== 'OFFLINE').length;

  // A pill's text changing changes its width, and everything beside it in the
  // title bar -- the running instances -- moved with it in one jump. The width
  // is taken from what it was to what it is now instead, so they slide.
  function smoothText(o, t) {
    if (o.text.textContent === t) return;
    const p = o.pill;
    const w0 = p.getBoundingClientRect().width;
    o.text.textContent = t;
    let reduced = false;
    try { reduced = matchMedia('(prefers-reduced-motion: reduce)').matches; } catch { }
    if (!w0 || reduced || !p.isConnected) return;
    clearTimeout(p._wt);
    p.style.transition = 'none';
    p.style.width = '';
    const w1 = p.getBoundingClientRect().width;
    if (Math.abs(w1 - w0) < 1) return;
    p.style.width = w0 + 'px';
    p.style.overflow = 'hidden';
    void p.offsetWidth;
    p.style.transition = 'width 0.26s cubic-bezier(0.2, 0.8, 0.2, 1)';
    p.style.width = w1 + 'px';
    p._wt = setTimeout(() => { p.style.width = ''; p.style.transition = ''; p.style.overflow = ''; }, 300);
  }

  function paintFriendsPill() {
    // Before the first answer, what it said last time.
    if (!FR.loaded) { smoothText(fr, LAST0.friendsText || 'Friends'); return; }
    let t;
    if (FR.note) t = 'Friends';
    else { const n = onlineCount(); t = n ? `${n} friend${n === 1 ? '' : 's'} online` : 'No friends online'; }
    smoothText(fr, t);
    lastSet({ friendsText: t });
  }

  function paintFriends() {
    const el = fr.panel;
    el.innerHTML = '';
    const head = document.createElement('div');
    head.className = 'tp-head';
    head.innerHTML = '<span class="grow">Friends</span>';
    // Your own status: what the launcher tells Mojang, so your friends see it.
    const sel = document.createElement('select');
    sel.className = 'tp-select';
    sel.title = 'What your friends see';
    sel.innerHTML = '<option value="ONLINE">Online</option><option value="OFFLINE">Appear offline</option>';
    sel.value = FR.myStatus;
    sel.onchange = async () => {
      FR.myStatus = sel.value;
      try { localStorage.setItem('frMyStatus', FR.myStatus); } catch { }
      if (selected) await ipcRenderer.invoke('friends:presence', { accountId: selected, status: FR.myStatus, force: true }).catch(() => { });
    };
    const refresh = document.createElement('button');
    refresh.className = 'tp-mini';
    refresh.innerHTML = '<i class="material-icons" style="font-size:14px;vertical-align:middle;">refresh</i>';
    refresh.title = 'Refresh';
    refresh.onclick = () => loadFriends(true);
    head.append(sel, refresh);
    el.appendChild(head);
    if (FR.note) {
      const e = document.createElement('div');
      e.className = 'tp-empty';
      e.textContent = FR.note;
      el.appendChild(e);
      return;
    }
    const tabs = document.createElement('div');
    tabs.className = 'tp-tabs';
    for (const [k, label] of [['friends', 'Friends'], ['incoming', 'Incoming'], ['outgoing', 'Outgoing']]) {
      const t = document.createElement('button');
      t.className = 'tp-tab' + (FR.tab === k ? ' on' : '');
      t.dataset.tab = k;
      t.textContent = `${label} ${FR[k].length || ''}`.trim();
      t.onclick = () => { FR.tab = k; paintFriends(); };
      tabs.appendChild(t);
    }
    el.appendChild(tabs);
    // Search the list, or add somebody who is not in it by name.
    const line = document.createElement('div');
    line.className = 'tp-line';
    const input = document.createElement('input');
    input.placeholder = 'Search, or add by username…';
    input.value = FR.filter;
    const add = document.createElement('button');
    add.className = 'tp-mini';
    add.textContent = 'Add';
    add.onclick = () => act(input.value.trim(), 'ADD', `Friend request sent to ${input.value.trim()}`);
    input.oninput = () => { FR.filter = input.value; paintList(); };
    input.onkeydown = (e) => { if (e.key === 'Enter' && input.value.trim()) add.click(); };
    line.append(input, add);
    el.appendChild(line);
    const list = document.createElement('div');
    el.appendChild(list);
    function paintList() {
      list.innerHTML = '';
      const q = FR.filter.trim().toLowerCase();
      let items = FR[FR.tab].filter(f => !q || String(f.name || '').toLowerCase().includes(q));
      if (FR.tab === 'friends') {
        items = items.slice().sort((a, b) => {
          const on = (f) => (FR.presence[undash(f.profileId)] || 'OFFLINE') !== 'OFFLINE' ? 0 : 1;
          return on(a) - on(b) || String(a.name || '').localeCompare(String(b.name || ''));
        });
      }
      if (!items.length) {
        const e = document.createElement('div');
        e.className = 'tp-empty';
        e.textContent = q ? 'Nobody here matches that.' : FR.tab === 'friends' ? 'No friends yet.' : FR.tab === 'incoming' ? 'No requests to you.' : 'No requests from you.';
        list.appendChild(e);
        return;
      }
      for (const f of items) {
        const row = document.createElement('div');
        row.className = 'tp-row';
        const img = document.createElement('img');
        headInto(img, { uuid: f.profileId, name: f.name, size: 28 });
        const mid = document.createElement('div'); mid.className = 'mid';
        const n = document.createElement('div'); n.className = 'n'; n.textContent = f.name || undash(f.profileId).slice(0, 8);
        mid.appendChild(n);
        if (FR.tab === 'friends') {
          const st = FR.presence[undash(f.profileId)] || 'OFFLINE';
          const s = document.createElement('div'); s.className = 's ' + stClass(st); s.textContent = STATUS[st] || st;
          mid.appendChild(s);
        }
        row.append(img, mid);
        const btn = (label, type, msg, warn) => {
          const b = document.createElement('button');
          b.className = 'tp-mini' + (warn ? ' warn' : '');
          b.textContent = label;
          b.onclick = (e) => { e.stopPropagation(); act(f.profileId, type, msg); };
          row.appendChild(b);
        };
        if (FR.tab === 'incoming') { btn('Accept', 'ADD', `You and ${n.textContent} are friends`); btn('Decline', 'REMOVE', 'Declined', true); }
        else if (FR.tab === 'outgoing') btn('Cancel', 'REMOVE', 'Request cancelled', true);
        else {
          const b = document.createElement('button');
          b.className = 'tp-mini warn tp-x';
          b.textContent = 'Remove';
          b.onclick = async (e) => {
            e.stopPropagation();
            if (await confirmIt(`Remove ${n.textContent} from your friends?`, 'Remove friend')) act(f.profileId, 'REMOVE', 'Removed');
          };
          row.appendChild(b);
        }
        row.onclick = () => openFriend(f);
        list.appendChild(row);
      }
    }
    paintList();
  }

  async function act(player, type, ok) {
    if (!player || !selected) return;
    const r = await ipcRenderer.invoke('friends:update', { accountId: selected, player, type }).catch(e => ({ success: false, error: e.message }));
    if (!r || !r.success) { if (window.notify) window.notify((r && r.error) || 'That did not work', 'error'); return false; }
    if (window.notify) window.notify(ok, 'success');
    if (type === 'ADD' && FR.tab !== 'incoming') FR.filter = '';
    await loadFriends(true);
    return true;
  }

  // A friend, or somebody in the requests, opened in their own window
  // (friend-detail.js): their skin to turn round, what they are doing, and
  // what you can do about them.
  function relationOf(f) {
    const u = undash(f.profileId);
    return FR.friends.some(x => undash(x.profileId) === u) ? 'friend'
      : FR.incoming.some(x => undash(x.profileId) === u) ? 'incoming'
        : FR.outgoing.some(x => undash(x.profileId) === u) ? 'outgoing' : null;
  }
  function openFriend(f) {
    if (!window.FriendDetail) return;
    fr.setOpen(false);
    const rel = relationOf(f);
    const nm = f.name || undash(f.profileId).slice(0, 8);
    window.FriendDetail.open(f, {
      relation: rel, status: FR.presence[undash(f.profileId)] || 'OFFLINE',
      act: (type) => act(f.profileId, type,
        type === 'ADD' ? (rel === 'incoming' ? `You and ${nm} are friends` : `Friend request sent to ${nm}`)
          : rel === 'friend' ? 'Removed' : rel === 'incoming' ? 'Declined' : 'Request cancelled'),
    });
  }

  async function loadFriends(force) {
    if (FR.busy) return;
    FR.busy = true;
    const want = selected;
    try {
      if (!want) { FR.note = 'Sign in to see your friends.'; return; }
      const r = await ipcRenderer.invoke('friends:list', { accountId: want, force: !!force }).catch(() => null);
      if (String(want) !== String(selected)) return;
      if (!r || !r.success) {
        const err = (r && r.error) || '';
        FR.note = /sign in again|no valid session|not found|invalid_grant|expired|offline/i.test(err) || !r
          ? 'Friends are for Microsoft accounts. Sign in with one to see yours.'
          : `Could not load friends: ${err}`;
        FR.friends = FR.incoming = FR.outgoing = [];
        return;
      }
      FR.note = null;
      FR.friends = r.friends || []; FR.incoming = r.incoming || []; FR.outgoing = r.outgoing || [];
      // Their faces, fetched now rather than when the list is opened.
      for (const f of [...FR.friends, ...FR.incoming, ...FR.outgoing]) headUrl({ uuid: f.profileId, name: f.name });
      const pr = await ipcRenderer.invoke('friends:presence', { accountId: want, status: FR.myStatus, force: !!force }).catch(() => null);
      if (pr && pr.success) FR.presence = pr.presence || {};
    } finally {
      FR.busy = false;
      FR.loaded = true;
      paintFriendsPill();
      // Drawn whether or not it is open, so opening it shows it as it is.
      // While it is open and being typed in, the list is left be.
      const typing = fr.open && fr.panel.contains(document.activeElement) && document.activeElement.tagName === 'INPUT';
      if (!typing) paintFriends();
    }
  }
  fr.onOpen = () => { loadFriends(false); };
  // Friends come and go online: asked again now and then, as the accounts
  // page does while it is open.
  setInterval(() => { if (!document.hidden) loadFriends(false); }, 60 * 1000);

  // The centred title, out of the way when the pills reach it.
  const title = document.querySelector('#toolbar .drag-region');
  const left = document.querySelector('#toolbar .toolbar-buttons-left');
  const toolbar = document.getElementById('toolbar');
  // Centred on the window while that leaves it clear of both groups; in the
  // gap between them, shortened, when it does not.
  const titleFits = () => {
    if (!title || !toolbar) return;
    toolbar.classList.remove('tp-squeeze');
    const t = title.getBoundingClientRect();
    const firstRight = [...bar.children].find(c => c.getBoundingClientRect().width > 0);
    const r = firstRight ? firstRight.getBoundingClientRect().left : Infinity;
    const l = left ? [...left.children].reduce((m, c) => Math.max(m, c.getBoundingClientRect().right), left.getBoundingClientRect().left) : 0;
    toolbar.classList.toggle('tp-squeeze', t.right + 8 > r || t.left - 8 < l);
  };
  if (window.ResizeObserver) new ResizeObserver(titleFits).observe(bar);
  window.addEventListener('resize', titleFits);

  // Instances, then friends, then the account -- and the window's own
  // buttons after them.
  procs.after(fr.wrap);
  fr.wrap.after(acc.wrap);
  paintAccountPill();
  paintFriendsPill();
  ipcRenderer.send('get-players');
  refreshAccounts().then(() => loadFriends(false));

  function openAccounts(add) {
    if (add) return addAccount();
    if (acc.open) paintAccounts(); else acc.setOpen(true);
  }
  // From Home's friends: that friend's own window, as clicking them on the
  // accounts page did; the drop-down, filtered to them, if they cannot be
  // found in the lists.
  async function openFriends(who) {
    if (who) {
      const want = String(who).toLowerCase();
      const find = () => [...FR.friends, ...FR.incoming, ...FR.outgoing]
        .find(f => String(f.name || '').toLowerCase() === want || undash(f.profileId) === undash(who));
      let f = find();
      if (!f && !FR.friends.length) { await loadFriends(false); f = find(); }
      if (f && window.FriendDetail) { openFriend(f); return; }
    }
    FR.tab = 'friends';
    FR.filter = who ? String(who) : '';
    if (fr.open) paintFriends(); else fr.setOpen(true);
  }
  // From the page in the frame, which is its own origin and cannot always
  // call these directly (openAccounts/openFriends in sidebar.js).
  window.addEventListener('message', (e) => {
    const m = e.data;
    if (!m || typeof m !== 'object') return;
    if (m.rsAccounts) setTimeout(() => openAccounts(m.rsAccounts === 'add'), 0);
    else if ('rsFriends' in m) setTimeout(() => openFriends(m.rsFriends), 0);
  });

  window.TitlePills = { accounts: acc, friends: fr, reloadFriends: loadFriends, openAccounts, openFriends };
})();
