// Accounts and Minecraft friends, in the title bar beside the running
// instances -- the same kind of pill, opening the same kind of panel.
//
// Accounts was a sidebar entry next to Skins, and the two were both a face:
// which one was which had to be learnt. The account in use is now a pill
// with its head and name; its panel picks another, removes one, and adds one
// every way the accounts page could -- that page is gone. To its left, "N
// friends online": the friends list of the account in use -- its tabs, your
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
    #toolbar .toolbar-buttons .tp-wrap .ib-pill img.head { width:18px; height:18px; border-radius:4px; image-rendering:pixelated; flex:0 0 18px; }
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
    #toolbar .toolbar-buttons .tp-act .tp-act-t { display:flex; flex-direction:column; min-width:0; }
    #toolbar .toolbar-buttons .tp-act small { font-size:11px; opacity:0.65; }
    #toolbar .toolbar-buttons .tp-note { padding:2px 8px 6px; font-size:11px; opacity:0.65; }
    #toolbar .toolbar-buttons .tp-qr { display:flex; flex-direction:column; align-items:center; gap:4px; padding:4px 8px 10px; text-align:center; }
    #toolbar .toolbar-buttons .tp-qr img { width:150px; height:150px; border-radius:8px; background:#fff; padding:6px; box-sizing:border-box; image-rendering:pixelated; margin-bottom:6px; }
    #toolbar .toolbar-buttons .tp-qr-line { font-size:11px; opacity:0.7; }
    #toolbar .toolbar-buttons .tp-qr-link { font-size:13px; color:var(--text-color); text-decoration:underline; cursor:pointer; }
    #toolbar .toolbar-buttons .tp-qr-code { font:600 20px/1.3 monospace; letter-spacing:2px; padding:4px 10px; border-radius:var(--border-radius); background:rgba(255,255,255,0.08); cursor:copy; }
    #toolbar .toolbar-buttons .tp-qr-status { font-size:12px; opacity:0.8; margin-top:4px; }
    #toolbar .toolbar-buttons .tp-qr-status.bad { color:#ff7b7b; opacity:1; }
    #toolbar .toolbar-buttons .tp-empty { padding:14px 8px; font-size:12px; opacity:0.7; text-align:center; }
    /* Three pills now: they keep their size and the title in the middle
       gives way, rather than "No running instances" being cut to
       "No running inst". */
    #toolbar #instance-processes, #toolbar .toolbar-buttons .tp-wrap, #toolbar .toolbar-buttons > button { flex-shrink: 0; }
    /* The right-hand group takes what it needs; the title stays centred on
       the window, over the bar, and steps aside (titleFits below) when the
       pills reach it. */
    #toolbar .toolbar-buttons { flex: 1 0 auto; }
    #toolbar .drag-region { position: absolute; left: 50%; transform: translateX(-50%); transition: opacity 0.15s ease; }
    #toolbar .drag-region.tp-hidden { opacity: 0; }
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
    const opts = { uuid: (p.auth && p.auth.uuid) || p.uuid, name, size, offline: p.type !== 'microsoft', playerId: p.type !== 'microsoft' ? p.id : null };
    if (window.setPlayerHead) window.setPlayerHead(img, opts);
    else if (window.PlayerHead) window.PlayerHead.set(img, opts);
    return name;
  };
  const confirmIt = async (text, title) => (window.uiConfirm
    ? window.uiConfirm(text, { title, ok: 'Remove', danger: true })
    : window.confirm(text));

  // ── Accounts ──────────────────────────────────────────────────────────────
  // Every account in a list that scrolls once there are more than fit, and
  // one "Add account" that opens, in place, every way there is to add one:
  // Microsoft in a browser window, Microsoft with a code on another device,
  // an account already signed in to another launcher, or an offline one
  // where those are allowed. There is no accounts page behind it.
  const acc = pill('account-pill', 'Accounts');
  let players = [], selected = null, offlineAllowed = false;
  // null: the list. 'menu': the ways to add one. 'qr', 'offline', 'import':
  // one of them, under way.
  let adding = null;
  const QR = { active: false, data: null, status: '', error: '' };
  const IMP = { loading: false, list: null };

  function paintAccountPill() {
    const p = players.find(x => String(x.id) === String(selected));
    acc.lead.innerHTML = '';
    if (p) {
      const img = document.createElement('img');
      img.className = 'head';
      acc.text.textContent = face(img, p, 18);
      acc.lead.appendChild(img);
    } else {
      acc.lead.innerHTML = '<i class="material-icons lead">login</i>';
      acc.text.textContent = players.length ? 'Pick an account' : 'Sign in';
    }
  }

  const el = (tag, cls, text) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  };
  const actionIn = (parent, icon, text, run, sub) => {
    const b = el('button', 'tp-act');
    b.innerHTML = `<i class="material-icons">${icon}</i><span class="tp-act-t"><span></span><small></small></span>`;
    b.querySelector('span span').textContent = text;
    if (sub) b.querySelector('small').textContent = sub; else b.querySelector('small').remove();
    b.onclick = run;
    parent.appendChild(b);
    return b;
  };

  function stopQr() {
    if (QR.active) { QR.active = false; ipcRenderer.send('cancel-qr-login'); }
    QR.data = null; QR.status = ''; QR.error = '';
  }
  function setAdding(v) {
    if (adding === 'qr' && v !== 'qr') stopQr();
    adding = v;
    paintAccounts();
  }

  function paintAccounts() {
    const el0 = acc.panel;
    el0.innerHTML = '';
    if (adding) return paintAdding(el0);
    const head = el('div', 'tp-head');
    head.appendChild(el('span', 'grow', 'Accounts'));
    if (players.length > 1) head.appendChild(el('span', null, String(players.length)));
    el0.appendChild(head);
    const list = el('div', 'tp-scroll');
    el0.appendChild(list);
    if (!players.length) list.appendChild(el('div', 'tp-empty', 'No accounts yet. Add one to play.'));
    for (const p of players) {
      const on = String(p.id) === String(selected);
      const row = el('div', 'tp-row' + (on ? ' on' : ''));
      row.dataset.id = p.id;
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
      row.onclick = () => { ipcRenderer.send('set-selected-player', p.id); acc.setOpen(false); };
      list.appendChild(row);
    }
    el0.appendChild(el('div', 'tp-sep'));
    actionIn(el0, 'person_add', 'Add account', () => setAdding('menu')).classList.add('tp-add');
  }

  function paintAdding(box) {
    const head = el('div', 'tp-head');
    const back = el('button', 'tp-mini tp-back');
    back.innerHTML = '<i class="material-icons" style="font-size:14px;vertical-align:middle;">arrow_back</i>';
    back.title = 'Back';
    back.onclick = () => setAdding(adding === 'menu' ? null : 'menu');
    head.append(back, el('span', 'grow', adding === 'menu' ? 'Add an account'
      : adding === 'qr' ? 'Sign in with a code' : adding === 'offline' ? 'Offline account' : 'From another launcher'));
    box.appendChild(head);

    if (adding === 'menu') {
      actionIn(box, 'open_in_browser', 'Microsoft', () => {
        acc.setOpen(false);
        ipcRenderer.send('login-microsoft');
      }, 'Sign in in a window that opens');
      actionIn(box, 'qr_code_2', 'Microsoft, with a code', () => {
        stopQr();
        QR.active = true;
        QR.status = 'Getting a code…';
        ipcRenderer.send('login-microsoft-qr');
        setAdding('qr');
      }, 'Sign in on your phone or another computer');
      actionIn(box, 'move_down', 'From another launcher', () => { loadImportable(); setAdding('import'); },
        'Accounts already signed in on this computer');
      if (offlineAllowed) actionIn(box, 'person_off', 'Offline account', () => setAdding('offline'), 'Just a name; no online servers');
      return;
    }

    if (adding === 'qr') {
      const q = el('div', 'tp-qr');
      if (QR.data && QR.data.qr) {
        const img = document.createElement('img');
        img.src = QR.data.qr;
        img.alt = 'Sign-in code';
        q.appendChild(img);
      }
      if (QR.data && QR.data.userCode) {
        q.appendChild(el('div', 'tp-qr-line', 'Go to'));
        const link = el('a', 'tp-qr-link', QR.data.verificationUri || QR.data.link || '');
        link.href = '#';
        link.onclick = (e) => { e.preventDefault(); try { require('electron').shell.openExternal(QR.data.link || QR.data.verificationUri); } catch { } };
        q.appendChild(link);
        q.appendChild(el('div', 'tp-qr-line', 'and enter'));
        const code = el('div', 'tp-qr-code', QR.data.userCode);
        code.title = 'Click to copy';
        code.onclick = () => { try { navigator.clipboard.writeText(QR.data.userCode); if (window.notify) window.notify('Code copied', 'success'); } catch { } };
        q.appendChild(code);
      }
      q.appendChild(el('div', 'tp-qr-status' + (QR.error ? ' bad' : ''), QR.error || QR.status));
      box.appendChild(q);
      if (QR.error) actionIn(box, 'refresh', 'Try again', () => {
        stopQr(); QR.active = true; QR.status = 'Getting a code…'; ipcRenderer.send('login-microsoft-qr'); paintAccounts();
      });
      return;
    }

    if (adding === 'offline') {
      const line = el('div', 'tp-line');
      const input = document.createElement('input');
      input.placeholder = 'Username';
      input.maxLength = 16;
      const ok = el('button', 'tp-mini', 'Add');
      const add = () => {
        const name = input.value.trim();
        if (!/^\w{3,16}$/.test(name)) { input.focus(); input.style.borderColor = '#e04040'; return; }
        ipcRenderer.send('create-cracked-player', name);
        adding = null;
        acc.setOpen(false);
      };
      ok.onclick = add;
      input.onkeydown = (e) => { if (e.key === 'Enter') add(); };
      line.append(input, ok);
      box.appendChild(line);
      box.appendChild(el('div', 'tp-note', '3 to 16 letters, numbers or underscores.'));
      setTimeout(() => input.focus(), 0);
      return;
    }

    // From another launcher.
    const list = el('div', 'tp-scroll');
    box.appendChild(list);
    if (IMP.loading || !IMP.list) { list.appendChild(el('div', 'tp-empty', 'Looking in other launchers…')); return; }
    const fresh = IMP.list.filter(a => a && a.username && !a.already);
    if (!fresh.length) {
      list.appendChild(el('div', 'tp-empty', IMP.list.length
        ? 'Every account signed in to another launcher here is already added.'
        : 'No accounts signed in to another launcher on this computer.'));
      return;
    }
    for (const a of fresh) {
      const row = el('div', 'tp-row');
      const img = document.createElement('img');
      if (window.setPlayerHead) window.setPlayerHead(img, { uuid: a.uuid, name: a.username, size: 28, offline: !!a.offline });
      const mid = el('div', 'mid');
      mid.append(el('div', 'n', a.username), el('div', 's', [a.source, a.offline ? 'offline' : 'Microsoft'].filter(Boolean).join(' · ')));
      row.append(img, mid, el('button', 'tp-mini', 'Add'));
      row.onclick = async () => {
        row.style.opacity = '0.5';
        row.style.pointerEvents = 'none';
        const r = await ipcRenderer.invoke('import:accountsAdd', { accounts: [a] }).catch(e => ({ success: false, error: e.message }));
        if (!r || !r.success) {
          row.style.opacity = ''; row.style.pointerEvents = '';
          if (window.notify) window.notify('That account could not be added: ' + ((r && r.error) || 'unknown error'), 'error');
          return;
        }
        if (window.notify) window.notify(`Added ${a.username}`, 'success');
        a.already = true;
        ipcRenderer.send('get-players');
        adding = null;
        acc.setOpen(false);
      };
      list.appendChild(row);
    }
  }

  async function loadImportable() {
    IMP.loading = true;
    try { IMP.list = (await ipcRenderer.invoke('import:accounts')) || []; } catch { IMP.list = []; }
    IMP.loading = false;
    if (acc.open && adding === 'import') paintAccounts();
  }

  ipcRenderer.on('qr-login-update', (_e, data) => {
    if (!data || !QR.active) return;
    if (data.status === 'pending') { QR.data = data; QR.error = ''; QR.status = 'Waiting for you to finish signing in…'; }
    else if (data.status === 'success') {
      QR.active = false;
      if (window.notify) window.notify(`Signed in as ${data.username}`, 'success');
      ipcRenderer.send('get-players');
      adding = null;
      acc.setOpen(false);
      return;
    } else if (data.status === 'error') { QR.active = false; QR.error = 'Could not sign in: ' + (data.error || 'unknown error'); }
    else if (data.status === 'cancelled') { QR.active = false; QR.status = 'Cancelled.'; }
    if (acc.open && adding === 'qr') paintAccounts();
  });

  async function refreshAccounts() {
    try { selected = await ipcRenderer.invoke('get-selected-player'); } catch { }
    try { offlineAllowed = !!(await ipcRenderer.invoke('are-crackeds-allowed')); } catch { }
    paintAccountPill();
    if (acc.open) paintAccounts();
  }
  // Closing it gives up a sign-in by code that was waiting.
  acc.onOpen = () => { paintAccounts(); };
  acc.onClose = () => { stopQr(); adding = null; };
  ipcRenderer.on('players-list', (_e, list) => { players = list || []; refreshAccounts(); });
  ipcRenderer.on('players-updated', (_e, list) => { players = list || []; refreshAccounts(); });
  ipcRenderer.on('selected-player-changed', (_e, id) => { selected = id; paintAccountPill(); if (acc.open) paintAccounts(); loadFriends(); });

  // ── Friends ───────────────────────────────────────────────────────────────
  const fr = pill('friends-pill', 'Friends');
  fr.lead.innerHTML = '<i class="material-icons lead">group</i>';
  const STATUS = { ONLINE: 'Online', OFFLINE: 'Offline', PLAYING_OFFLINE: 'In singleplayer', PLAYING_SERVER: 'On a server', PLAYING_HOSTED_SERVER: 'On a server', PLAYING_REALMS: 'On a realm' };
  const stClass = (st) => st === 'ONLINE' || st === 'PLAYING_OFFLINE' ? 'on' : /SERVER|REALMS/.test(st || '') ? 'server' : '';
  const undash = (u) => String(u || '').replace(/-/g, '').toLowerCase();
  const FR = { friends: [], incoming: [], outgoing: [], presence: {}, tab: 'friends', note: null, busy: false, filter: '',
    myStatus: (() => { try { return localStorage.getItem('frMyStatus') || 'ONLINE'; } catch { return 'ONLINE'; } })() };
  const onlineCount = () => FR.friends.filter(f => (FR.presence[undash(f.profileId)] || 'OFFLINE') !== 'OFFLINE').length;

  function paintFriendsPill() {
    if (FR.note) fr.text.textContent = 'Friends';
    else {
      const n = onlineCount();
      fr.text.textContent = n ? `${n} friend${n === 1 ? '' : 's'} online` : 'No friends online';
    }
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
        if (window.setPlayerHead) window.setPlayerHead(img, { uuid: f.profileId, name: f.name, size: 28 });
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
        list.appendChild(row);
      }
    }
    paintList();
  }

  async function act(player, type, ok) {
    if (!player || !selected) return;
    const r = await ipcRenderer.invoke('friends:update', { accountId: selected, player, type }).catch(e => ({ success: false, error: e.message }));
    if (!r || !r.success) { if (window.notify) window.notify((r && r.error) || 'That did not work', 'error'); return; }
    if (window.notify) window.notify(ok, 'success');
    if (type === 'ADD' && FR.tab !== 'incoming') FR.filter = '';
    await loadFriends(true);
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
      const pr = await ipcRenderer.invoke('friends:presence', { accountId: want, status: FR.myStatus, force: !!force }).catch(() => null);
      if (pr && pr.success) FR.presence = pr.presence || {};
    } finally {
      FR.busy = false;
      paintFriendsPill();
      if (fr.open) paintFriends();
    }
  }
  fr.onOpen = () => { paintFriends(); loadFriends(false); };
  // Friends come and go online: asked again now and then, as the accounts
  // page does while it is open.
  setInterval(() => { if (!document.hidden) loadFriends(false); }, 60 * 1000);

  // The centred title, out of the way when the pills reach it.
  const title = document.querySelector('#toolbar .drag-region');
  const left = document.querySelector('#toolbar .toolbar-buttons-left');
  const titleFits = () => {
    if (!title) return;
    title.classList.remove('tp-hidden');
    const t = title.getBoundingClientRect();
    const firstRight = [...bar.children].find(c => c.getBoundingClientRect().width > 0);
    const r = firstRight ? firstRight.getBoundingClientRect().left : Infinity;
    const l = left ? left.getBoundingClientRect().right : 0;
    title.classList.toggle('tp-hidden', t.right + 8 > r || t.left - 8 < l);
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
    if (add) adding = 'menu';
    if (acc.open) paintAccounts(); else acc.setOpen(true);
  }
  function openFriends(who) {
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
