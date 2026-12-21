// The Summary tab of an instance and of a server.
//
// An instance's: what is in it, how much it has been played, where its space
// goes, how it is set up, its latest worlds and screenshot -- what is not in
// its header and was otherwise spread over half a dozen tabs or not shown.
//
// A server's: the panel a server host gives you. Whether it is up and for
// how long, its address, what it is using, its world and its settings, and
// its players -- who is on, everybody who has joined, operators, whitelist
// and bans -- each opening to their health, where they are and what they
// carry, with the things a host lets you do to them.
//
// Both read once from the main process (instance:summary, server:summary,
// server:player) and draw cards; a server's refreshes while it is shown.
(function () {
  if (window.Summary) return;
  const { ipcRenderer } = require('electron');

  function style() {
    if (document.getElementById('summary-style')) return;
    const s = document.createElement('style');
    s.id = 'summary-style';
    s.textContent = `
      .sm { display:flex; flex-direction:column; gap:14px; padding:4px 2px 16px; }
      .sm-grid { display:grid; grid-template-columns:repeat(auto-fill, minmax(280px, 1fr)); gap:14px; align-items:start; }
      .sm-card { background:rgba(0,0,0,0.18); border:1px solid var(--border-dark); border-radius:calc(var(--border-radius) + 2px); padding:14px 16px; min-width:0; }
      .sm-card.wide { grid-column:1 / -1; }
      .sm-card > h3 { display:flex; align-items:center; gap:8px; margin:0 0 12px; font-size:11px; font-weight:600; text-transform:uppercase; letter-spacing:0.06em; opacity:0.75; }
      .sm-card > h3 .material-icons { font-size:16px; }
      .sm-card > h3 .grow { flex:1; }
      .sm-chips { display:flex; flex-wrap:wrap; gap:8px; }
      .sm-chip { display:flex; flex-direction:column; gap:2px; min-width:92px; padding:10px 12px; border-radius:var(--border-radius);
        background:rgba(255,255,255,0.05); border:1px solid transparent; cursor:pointer; transition:background 0.15s, border-color 0.15s; }
      .sm-chip:hover { background:rgba(255,255,255,0.1); border-color:var(--border-dark); }
      .sm-chip b { font-size:20px; line-height:1.1; }
      .sm-chip span { font-size:11px; opacity:0.7; }
      .sm-kv { display:grid; grid-template-columns:auto 1fr; gap:6px 14px; font-size:12.5px; }
      .sm-kv dt { opacity:0.65; white-space:nowrap; }
      .sm-kv dd { margin:0; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
      .sm-kv dd code { font-size:11.5px; opacity:0.9; }
      .sm-big { font-size:26px; font-weight:700; line-height:1.1; }
      .sm-sub { font-size:12px; opacity:0.7; }
      .sm-note { font-size:12px; opacity:0.75; margin-top:10px; }
      .sm-note.warn { color:#ffd27a; opacity:1; }
      .sm-bar { display:flex; height:10px; border-radius:6px; overflow:hidden; background:rgba(255,255,255,0.08); margin:10px 0 8px; }
      .sm-bar i { display:block; height:100%; }
      .sm-legend { display:flex; flex-wrap:wrap; gap:4px 12px; font-size:11px; opacity:0.85; }
      .sm-legend span::before { content:""; display:inline-block; width:8px; height:8px; border-radius:2px; margin-right:5px; background:var(--c); }
      .sm-list { display:flex; flex-direction:column; gap:2px; }
      .sm-row { display:flex; align-items:center; gap:10px; padding:7px 8px; border-radius:var(--border-radius); cursor:pointer; transition:background 0.15s; min-width:0; }
      .sm-row:hover { background:rgba(255,255,255,0.07); }
      .sm-row img { width:32px; height:32px; flex:0 0 32px; border-radius:6px; image-rendering:pixelated; background:var(--very-dark); }
      .sm-row .mid { flex:1; min-width:0; }
      .sm-row .n { font-size:13px; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; display:flex; align-items:center; gap:6px; }
      .sm-row .s { font-size:11px; opacity:0.7; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .sm-badge { font-size:9.5px; font-weight:700; letter-spacing:0.04em; padding:1px 6px; border-radius:999px; background:rgba(255,255,255,0.1); opacity:0.9; }
      .sm-badge.op { background:#d9a520; color:#1b1200; }
      .sm-badge.ban { background:#c33; color:#fff; }
      .sm-badge.wl { background:rgba(110,224,138,0.25); }
      .sm-dot { width:9px; height:9px; border-radius:50%; background:#777; flex:0 0 9px; }
      .sm-dot.on { background:#4fd66a; box-shadow:0 0 0 3px rgba(79,214,106,0.2); }
      .sm-shot { width:100%; aspect-ratio:16/9; object-fit:cover; border-radius:var(--border-radius); display:block; }
      .sm-status { display:flex; flex-wrap:wrap; align-items:center; gap:22px; }
      .sm-status .cell { display:flex; flex-direction:column; gap:3px; min-width:120px; }
      .sm-status .cell .k { font-size:10.5px; text-transform:uppercase; letter-spacing:0.06em; opacity:0.6; }
      .sm-status .cell .v { font-size:16px; font-weight:600; display:flex; align-items:center; gap:8px; }
      .sm-status .mem { flex:1; min-width:200px; }
      .sm-copy { border:none; background:rgba(255,255,255,0.08); color:var(--text-color); border-radius:6px; padding:2px 6px; cursor:pointer; margin:0; }
      .sm-copy .material-icons { font-size:14px; vertical-align:middle; }
      .sm-empty { font-size:12px; opacity:0.65; padding:8px 2px; }
      .sm-filter { display:flex; gap:4px; }
      .sm-filter button { margin:0; padding:3px 10px; font-size:11px; border-radius:999px; border:1px solid var(--border-dark);
        background:transparent; color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .sm-filter button.on { background:var(--base-color); border-color:transparent; }
      /* A player, opened. */
      .smp-head { display:flex; align-items:center; gap:14px; }
      .smp-head img { width:56px; height:56px; border-radius:8px; image-rendering:pixelated; }
      .smp-head h2 { margin:0; font-size:20px; display:flex; align-items:center; gap:8px; }
      .smp-stats { display:flex; flex-wrap:wrap; gap:16px; margin:14px 0 4px; font-size:12.5px; }
      .smp-stats .st { display:flex; flex-direction:column; gap:3px; }
      .smp-stats .st .k { font-size:10.5px; text-transform:uppercase; letter-spacing:0.06em; opacity:0.6; }
      .smp-meter { display:flex; gap:1px; }
      .smp-meter { padding:2px; border-radius:4px; background:rgba(0,0,0,0.35); }
      .smp-meter i { width:9px; height:9px; border-radius:2px; background:rgba(255,255,255,0.12); }
      .smp-meter.hp i.f { background:#ff4a4a; } .smp-meter.food i.f { background:#c98a3a; }
      .smp-meter i.h { background:linear-gradient(90deg, var(--c) 50%, rgba(255,255,255,0.12) 50%); }
      .smp-meter.hp i.h { --c:#ff4a4a; } .smp-meter.food i.h { --c:#c98a3a; }
      .smp-inv { display:flex; gap:16px; flex-wrap:wrap; margin-top:12px; }
      .smp-col { display:flex; flex-direction:column; gap:4px; }
      .smp-grid { display:grid; grid-template-columns:repeat(9, 40px); gap:4px; }
      .smp-hotbar { margin-top:8px; }
      .smp-cell { position:relative; width:40px; height:40px; border-radius:5px; background:rgba(0,0,0,0.35); border:1px solid rgba(255,255,255,0.08);
        display:flex; align-items:center; justify-content:center; }
      .smp-cell.sel { border-color:var(--text-color); box-shadow:0 0 0 1px var(--text-color); }
      .smp-cell img { width:32px; height:32px; object-fit:contain; image-rendering:pixelated; }
      .smp-cell.ench img { filter:drop-shadow(0 0 3px #b77cff) drop-shadow(0 0 1px #d6b4ff); }
      .smp-cell .c { position:absolute; right:2px; bottom:0; font-size:11px; font-weight:700; text-shadow:1px 1px 0 #000; }
      .smp-cell .ph { font-size:9px; opacity:0.75; text-align:center; line-height:1.05; padding:2px; word-break:break-all; }
      .smp-cell .slot { font-size:16px; opacity:0.18; }
      .smp-label { font-size:10.5px; text-transform:uppercase; letter-spacing:0.06em; opacity:0.6; margin:12px 0 6px; }
      .modal-content.smp-modal { width:min(760px, 100%); max-width:none; max-height:100%; padding:0; display:flex; flex-direction:column; overflow:hidden; }
      .smp-top { flex:0 0 auto; display:flex; align-items:center; gap:14px; padding:16px 20px 12px; border-bottom:1px solid var(--border-dark); }
      .smp-top .modal-close { margin-left:auto; position:static; }
      .smp-foot { flex:0 0 auto; padding:12px 20px; margin:0 !important; border-top:1px solid var(--border-dark); }
      .smp-foot button, .smp-foot select { flex:0 0 auto !important; width:auto !important; }
      .smp-hint { flex:1 1 auto; font-size:11px; opacity:0.65; }
      .smp-actions { display:flex; flex-wrap:wrap; gap:6px; align-items:center; }
      .smp-actions button, .smp-actions select { margin:0; font-size:12px; padding:6px 12px; }`;
    document.head.appendChild(s);
  }

  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const size = (n) => {
    if (!Number.isFinite(n)) return '—';
    const u = ['B', 'KB', 'MB', 'GB', 'TB']; let i = 0, v = n;
    while (v >= 1024 && i < u.length - 1) { v /= 1024; i++; }
    return `${v < 10 && i ? v.toFixed(1) : Math.round(v)} ${u[i]}`;
  };
  const span = (ms) => {
    if (!ms || ms < 0) return '—';
    const t = Math.round(ms / 1000), d = Math.floor(t / 86400), h = Math.floor((t % 86400) / 3600), m = Math.floor((t % 3600) / 60);
    if (d) return `${d}d ${h}h`;
    if (h) return `${h}h ${m}m`;
    if (m) return `${m}m`;
    return `${t}s`;
  };
  const ago = (at) => {
    if (!at) return 'never';
    const s = (Date.now() - at) / 1000;
    if (s < 60) return 'just now';
    if (s < 3600) return `${Math.round(s / 60)} min ago`;
    if (s < 86400) return `${Math.round(s / 3600)} h ago`;
    if (s < 86400 * 30) return `${Math.round(s / 86400)} days ago`;
    return new Date(at).toLocaleDateString();
  };
  const card = (title, icon, wide) => {
    const c = el('section', 'sm-card' + (wide ? ' wide' : ''));
    const h = el('h3');
    h.innerHTML = `<i class="material-icons">${icon}</i><span class="grow"></span>`;
    h.querySelector('.grow').textContent = title;
    c.appendChild(h);
    return c;
  };
  const kv = (rows) => {
    const dl = el('dl', 'sm-kv');
    for (const [k, v, title] of rows) {
      if (v == null || v === '') continue;
      dl.append(el('dt', null, k));
      const dd = el('dd');
      if (v instanceof Node) dd.appendChild(v); else dd.textContent = String(v);
      if (title) dd.title = title;
      dl.append(dd);
    }
    return dl;
  };
  const MODES = ['Survival', 'Creative', 'Adventure', 'Spectator'];
  const DIFF = ['Peaceful', 'Easy', 'Normal', 'Hard'];
  const cap = (s) => (s ? String(s).charAt(0).toUpperCase() + String(s).slice(1) : s);

  // ── An instance ─────────────────────────────────────────────────────────
  async function renderInstance(host, profile, opts = {}) {
    style();
    const r = await ipcRenderer.invoke('instance:summary', { profileId: profile.id }).catch(e => ({ success: false, error: e.message }));
    host.innerHTML = '';
    if (!r || !r.success) { host.appendChild(el('div', 'sm-empty', (r && r.error) || 'Could not read this instance.')); return; }
    const root = el('div', 'sm');
    const grid = el('div', 'sm-grid');
    root.appendChild(grid);
    const go = (tab) => opts.goTab && opts.goTab(tab);

    // What is in it.
    const inIt = card('In it', 'inventory_2', true);
    const chips = el('div', 'sm-chips');
    const chip = (n, label, tab, sub) => {
      const c = el('div', 'sm-chip');
      c.append(el('b', null, String(n)), el('span', null, sub ? `${label} · ${sub}` : label));
      c.onclick = () => go(tab);
      chips.appendChild(c);
    };
    const c = r.content;
    if ((profile.loader || 'vanilla') !== 'vanilla' || c.mods || c.modsOff) chip(c.mods, c.mods === 1 ? 'Mod' : 'Mods', 'mods', c.modsOff ? `${c.modsOff} off` : null);
    chip(c.resourcepacks, 'Resource packs', 'resourcepacks');
    if (c.shaderpacks) chip(c.shaderpacks, 'Shader packs', 'shaderpacks');
    chip(c.worlds, c.worlds === 1 ? 'World' : 'Worlds', 'worlds');
    chip(c.screenshots, 'Screenshots', 'screenshots');
    if (c.schematics) chip(c.schematics, 'Schematics', 'schematics');
    inIt.appendChild(chips);
    if (c.waiting) inIt.appendChild(el('div', 'sm-note warn', `${c.waiting} waiting for a build for ${profile.version}: they come back by themselves once one is out.`));
    grid.appendChild(inIt);

    // Playing.
    const play = card('Playing', 'sports_esports');
    play.append(el('div', 'sm-big', r.play.total ? span(r.play.total) : 'Not yet'), el('div', 'sm-sub', 'played in total'));
    play.appendChild(el('div', 'sm-note'));
    play.lastChild.appendChild(kv([
      ['Sessions', r.play.sessions || 0],
      ['Average', r.play.sessions ? span(r.play.total / r.play.sessions) : null],
      ['Last played', ago(r.play.last)],
    ]));
    grid.appendChild(play);

    // Space.
    const space = card('Space on disk', 'pie_chart');
    space.append(el('div', 'sm-big', size(r.size) + (r.sizePartial ? '+' : '')), el('div', 'sm-sub', 'the whole instance'));
    const COLORS = { mods: '#6aa9ff', saves: '#4fd66a', resourcepacks: '#ffb347', shaderpacks: '#c77dff', screenshots: '#ff6b8a', config: '#9aa0a6', logs: '#5c6370' };
    const NAMES = { mods: 'Mods', saves: 'Worlds', resourcepacks: 'Resource packs', shaderpacks: 'Shaders', screenshots: 'Screenshots', config: 'Config', logs: 'Logs' };
    const bar = el('div', 'sm-bar'), legend = el('div', 'sm-legend');
    let counted = 0;
    for (const [k, v] of Object.entries(r.parts).sort((a, b) => b[1] - a[1])) {
      if (!v) continue;
      counted += v;
      const i = el('i'); i.style.width = `${Math.max(0.5, (v / Math.max(1, r.size)) * 100)}%`; i.style.background = COLORS[k]; i.title = `${NAMES[k]}: ${size(v)}`;
      bar.appendChild(i);
      const l = el('span', null, `${NAMES[k]} ${size(v)}`); l.style.setProperty('--c', COLORS[k]);
      legend.appendChild(l);
    }
    if (r.size - counted > 0) { const l = el('span', null, `Other ${size(r.size - counted)}`); l.style.setProperty('--c', 'rgba(255,255,255,0.25)'); legend.appendChild(l); }
    space.append(bar, legend);
    grid.appendChild(space);

    // How it is set up.
    const st = r.setup;
    const setup = card('Setup', 'tune');
    setup.appendChild(kv([
      ['Loader', st.loader === 'vanilla' ? 'Vanilla' : `${cap(st.loader)}${st.loaderVersion ? ' ' + st.loaderVersion : ''}`],
      ['Memory', st.ramMax ? `${st.ramMin ? `${st.ramMin} – ` : 'up to '}${st.ramMax} MB` : 'Launcher default'],
      ['Java', st.javaPath ? st.javaPath : 'Picked for the version', st.javaPath || ''],
      ['Arguments', st.launchArgs ? Object.assign(el('code', null, st.launchArgs), {}) : null, st.launchArgs],
      ['Made from', st.modpack ? `${st.modpack}${st.keepUpdated ? ' (kept up to date)' : ''}` : null],
      ['Updates', st.unsup ? 'Itself, with unsup, each launch' : null],
      ['Java agents', st.agents || null],
    ]));
    grid.appendChild(setup);

    // Worlds.
    const worlds = card('Latest worlds', 'public');
    if (!r.worlds.length) worlds.appendChild(el('div', 'sm-empty', 'No worlds yet.'));
    const wl = el('div', 'sm-list');
    for (const w of r.worlds) {
      const row = el('div', 'sm-row');
      const mid = el('div', 'mid');
      mid.append(el('div', 'n', w.name), el('div', 's', [MODES[w.mode] || null, `played ${ago(w.last)}`].filter(Boolean).join(' · ')));
      const ic = el('i', 'material-icons', 'landscape'); ic.style.cssText = 'font-size:22px;opacity:0.7;';
      row.append(ic, mid);
      row.onclick = () => go('worlds');
      wl.appendChild(row);
    }
    worlds.appendChild(wl);
    grid.appendChild(worlds);

    if (r.latestShot) {
      const shot = card('Latest screenshot', 'photo_camera');
      const img = el('img', 'sm-shot'); img.src = r.latestShot.url; img.alt = '';
      img.style.cursor = 'pointer'; img.onclick = () => go('screenshots');
      shot.append(img, el('div', 'sm-sub', ago(r.latestShot.at)));
      shot.lastChild.style.marginTop = '6px';
      grid.appendChild(shot);
    }
    host.appendChild(root);
  }

  // ── A server ────────────────────────────────────────────────────────────
  async function renderServer(host, serverName, opts = {}) {
    style();
    let filter = 'all', last = null, tick = null;
    const root = el('div', 'sm');
    host.innerHTML = '';
    host.appendChild(root);
    root.appendChild(el('div', 'sm-empty', 'Reading the server…'));
    const send = (cmd) => ipcRenderer.invoke('send-server-command', serverName, cmd).catch(() => null);

    async function load() {
      const r = await ipcRenderer.invoke('server:summary', { name: serverName }).catch(e => ({ success: false, error: e.message }));
      if (!root.isConnected) { clearInterval(tick); return; }
      const key = JSON.stringify(r);
      if (key === last) return;
      last = key;
      draw(r);
    }

    function draw(r) {
      root.innerHTML = '';
      if (!r || !r.success) { root.appendChild(el('div', 'sm-empty', (r && r.error) || 'Could not read this server.')); return; }
      const grid = el('div', 'sm-grid');
      root.appendChild(grid);

      // Status strip.
      const status = card('Status', 'dns', true);
      const strip = el('div', 'sm-status');
      const cell = (k, v) => { const c = el('div', 'cell'); c.append(el('span', 'k', k)); const vv = el('span', 'v'); if (v instanceof Node) vv.appendChild(v); else vv.textContent = v; c.appendChild(vv); strip.appendChild(c); return c; };
      const st = el('span'); st.append(el('span', 'sm-dot' + (r.running ? ' on' : '')), document.createTextNode(r.running ? ' Online' : ' Offline'));
      st.style.cssText = 'display:flex;align-items:center;gap:6px;';
      cell('Server', st);
      const up = cell('Up for', r.running && r.startedAt ? span(Date.now() - r.startedAt) : '—');
      up.dataset.started = r.startedAt || '';
      const addr = el('span', null, `localhost:${r.port}`);
      const copy = el('button', 'sm-copy'); copy.innerHTML = '<i class="material-icons">content_copy</i>'; copy.title = 'Copy';
      copy.onclick = () => { try { navigator.clipboard.writeText(`localhost:${r.port}`); if (window.notify) window.notify('Address copied', 'success'); } catch { } };
      const a = el('span'); a.style.cssText = 'display:flex;align-items:center;gap:6px;'; a.append(addr, copy);
      cell('Address', a);
      cell('Players', `${r.onlineCount} / ${r.props.maxPlayers}`);
      cell('Version', `${cap(r.type)} ${r.version}`);
      const mem = cell('Memory', r.memory ? `${size(r.memory)}${r.memoryMax ? ` of ${size(r.memoryMax)}` : ''}` : (r.memoryMax ? `up to ${size(r.memoryMax)}` : 'Java default'));
      mem.classList.add('mem');
      if (r.memory && r.memoryMax) {
        const b = el('div', 'sm-bar'); b.style.margin = '4px 0 0';
        const i = el('i'); i.style.width = `${Math.min(100, (r.memory / r.memoryMax) * 100)}%`; i.style.background = 'var(--base-color)';
        b.appendChild(i); mem.appendChild(b);
      }
      status.appendChild(strip);
      if (r.props.motd) status.appendChild(el('div', 'sm-note', `“${r.props.motd}”`));
      grid.appendChild(status);

      // Players.
      const pc = card('Players', 'groups', true);
      const fb = el('div', 'sm-filter');
      const counts = {
        all: r.players.length, online: r.players.filter(p => p.online).length,
        op: r.players.filter(p => p.op).length, whitelisted: r.players.filter(p => p.whitelisted).length, banned: r.players.filter(p => p.banned).length,
      };
      for (const [k, label] of [['all', 'Everyone'], ['online', 'Online'], ['op', 'Operators'], ['whitelisted', 'Whitelist'], ['banned', 'Banned']]) {
        if (k !== 'all' && k !== 'online' && !counts[k]) continue;
        const b = el('button', filter === k ? 'on' : '', `${label} ${counts[k]}`);
        b.onclick = () => { filter = k; draw(r); };
        fb.appendChild(b);
      }
      pc.querySelector('h3').appendChild(fb);
      const shown = r.players.filter(p => filter === 'all' || p[filter]);
      if (!shown.length) pc.appendChild(el('div', 'sm-empty', r.players.length ? 'Nobody here.' : 'Nobody has joined yet.'));
      const list = el('div', 'sm-list');
      for (const p of shown) {
        const row = el('div', 'sm-row');
        const img = el('img');
        if (window.setPlayerHead) window.setPlayerHead(img, { uuid: p.uuid, name: p.name, size: 32 });
        const mid = el('div', 'mid');
        const n = el('div', 'n');
        n.append(el('span', 'sm-dot' + (p.online ? ' on' : '')), document.createTextNode(p.name));
        if (p.op) n.appendChild(el('span', 'sm-badge op', 'OP'));
        if (p.whitelisted && r.props.whitelist) n.appendChild(el('span', 'sm-badge wl', 'WHITELISTED'));
        if (p.banned) n.appendChild(el('span', 'sm-badge ban', 'BANNED'));
        const bits = [
          p.online ? `Online${p.onlineSince ? ' since ' + p.onlineSince : ''}` : `Last seen ${ago(p.lastSeen)}`,
          p.playTicks ? `played ${span(p.playTicks * 50)}` : null,
          p.deaths ? `${p.deaths} death${p.deaths === 1 ? '' : 's'}` : null,
        ].filter(Boolean);
        mid.append(n, el('div', 's', bits.join(' · ')));
        row.append(img, mid);
        const chev = el('i', 'material-icons', 'chevron_right'); chev.style.opacity = '0.5';
        row.appendChild(chev);
        row.onclick = () => openPlayer(r, p);
        list.appendChild(row);
      }
      pc.appendChild(list);
      grid.appendChild(pc);

      // World.
      const w = r.world;
      const wc = card('World', 'public');
      if (!w.exists) wc.appendChild(el('div', 'sm-empty', `"${w.name}" has not been made yet: it is, the first time the server starts.`));
      else {
        let seed = null;
        if (w.seed) {
          seed = el('span'); seed.style.cssText = 'display:inline-flex;align-items:center;gap:6px;';
          const b = el('button', 'sm-copy'); b.innerHTML = '<i class="material-icons">content_copy</i>'; b.title = 'Copy the seed';
          b.onclick = () => { try { navigator.clipboard.writeText(w.seed); if (window.notify) window.notify('Seed copied', 'success'); } catch { } };
          seed.append(el('code', null, w.seed), b);
        }
        wc.appendChild(kv([
          ['Name', w.levelName || w.name],
          ['Seed', seed],
          ['Age', w.ticks ? `${Math.floor(w.ticks / 24000)} in-game days` : null],
          ['Made in', w.version],
          ['Difficulty', w.hardcore ? 'Hardcore' : DIFF[w.difficulty] || cap(r.props.difficulty)],
          ['Spawn', w.spawn ? w.spawn.join(', ') : null],
          ['On disk', size(w.bytes)],
        ]));
      }
      grid.appendChild(wc);

      // Settings.
      const sc = card('Settings', 'settings');
      const p = r.props;
      sc.appendChild(kv([
        ['Max players', p.maxPlayers],
        ['Game mode', cap(p.gamemode)],
        ['Difficulty', cap(p.difficulty)],
        ['Online mode', p.onlineMode ? 'On (accounts are checked)' : 'Off'],
        ['Whitelist', p.whitelist ? 'On' : 'Off'],
        ['PvP', p.pvp ? 'On' : 'Off'],
        ['View distance', p.viewDistance ? `${p.viewDistance} chunks` : null],
      ]));
      if (opts.editProperties) {
        const b = el('button', null, 'Edit server.properties');
        b.style.cssText = 'margin-top:12px;font-size:12px;';
        b.onclick = () => opts.editProperties();
        sc.appendChild(b);
      }
      grid.appendChild(sc);

      // Content.
      const cc = card('Content', 'extension');
      const chips = el('div', 'sm-chips');
      const chip = (n, label, tab) => { const c = el('div', 'sm-chip'); c.append(el('b', null, String(n)), el('span', null, label)); c.onclick = () => opts.goTab && opts.goTab(tab); chips.appendChild(c); };
      if (r.content.plugins || !r.content.mods) chip(r.content.plugins, 'Plugins', 'mods');
      if (r.content.mods) chip(r.content.mods, 'Mods', 'mods');
      chip(r.content.resourcepacks, 'Resource packs', 'resourcepacks');
      cc.appendChild(chips);
      cc.appendChild(el('div', 'sm-note', `${size(r.size)} on disk in all.`));
      grid.appendChild(cc);
    }

    // One player, opened.
    async function openPlayer(r, p) {
      const ov = el('div', 'modal-overlay active');
      ov.style.zIndex = 5600;
      ov.innerHTML = `<div class="modal-content smp-modal">
        <div class="smp-top"><div class="smp-head"><img alt=""><div><h2></h2><div class="sm-sub smp-sub"></div></div></div><button class="modal-close">✕</button></div>
        <div class="smp-body" style="overflow-y:auto; padding:6px 20px 16px;"><div class="sm-empty">Reading their file…</div></div>
        <div class="smp-foot modal-actions smp-actions"></div>
      </div>`;
      document.body.appendChild(ov);
      const close = () => ov.remove();
      ov.querySelector('.modal-close').onclick = close;
      ov.addEventListener('mousedown', (e) => { if (e.target === ov) close(); });
      const head = ov.querySelector('.smp-head img');
      if (window.setPlayerHead) window.setPlayerHead(head, { uuid: p.uuid, name: p.name, size: 56 });
      const h2 = ov.querySelector('h2');
      h2.textContent = p.name;
      if (p.op) h2.appendChild(el('span', 'sm-badge op', 'OP'));
      if (p.banned) h2.appendChild(el('span', 'sm-badge ban', 'BANNED'));
      ov.querySelector('.smp-sub').textContent = [p.online ? 'Online now' : `Last seen ${ago(p.lastSeen)}`, p.uuid].filter(Boolean).join(' · ');

      // What a host lets you do. Commands, so the server must be up.
      const acts = ov.querySelector('.smp-actions');
      if (!r.running) acts.appendChild(el('span', 'smp-hint', 'Start the server to kick, ban, op or change their game mode.'));
      else {
        acts.appendChild(el('span', 'smp-hint', 'Sent to the server as commands.'));
        const btn = (label, cmd, after) => {
          const b = el('button', null, label);
          b.onclick = async () => { await send(cmd); if (window.notify) window.notify(`Sent: /${cmd}`, 'success'); if (after) after(); setTimeout(load, 900); };
          acts.appendChild(b);
        };
        if (p.online) {
          const gm = el('select');
          gm.innerHTML = '<option value="">Game mode…</option>' + ['survival', 'creative', 'adventure', 'spectator'].map(m => `<option value="${m}">${cap(m)}</option>`).join('');
          gm.onchange = async () => { if (!gm.value) return; await send(`gamemode ${gm.value} ${p.name}`); if (window.notify) window.notify(`${p.name} is in ${gm.value} now`, 'success'); gm.value = ''; };
          acts.appendChild(gm);
          btn('Kick', `kick ${p.name}`, close);
        }
        btn(p.op ? 'Take op' : 'Make op', `${p.op ? 'deop' : 'op'} ${p.name}`);
        btn(p.whitelisted ? 'Off the whitelist' : 'Whitelist', `whitelist ${p.whitelisted ? 'remove' : 'add'} ${p.name}`);
        btn(p.banned ? 'Unban' : 'Ban', `${p.banned ? 'pardon' : 'ban'} ${p.name}`, close);
      }

      const body = ov.querySelector('.smp-body');
      if (!p.uuid) { body.innerHTML = ''; body.appendChild(el('div', 'sm-empty', 'Their file is not in the world yet.')); return; }
      const d = await ipcRenderer.invoke('server:player', { name: serverName, uuid: p.uuid }).catch(e => ({ success: false, error: e.message }));
      if (!ov.isConnected) return;
      body.innerHTML = '';
      if (!d || !d.success) { body.appendChild(el('div', 'sm-empty', (d && d.error) || 'Their file could not be read.')); return; }

      const stats = el('div', 'smp-stats');
      const stat = (k, v) => { const s = el('div', 'st'); s.append(el('span', 'k', k)); if (v instanceof Node) s.appendChild(v); else s.appendChild(el('span', null, v)); stats.appendChild(s); };
      const meter = (val, kind) => {
        const m = el('div', 'smp-meter ' + kind);
        const v = Math.max(0, Math.min(20, Number(val) || 0));
        for (let i = 0; i < 10; i++) m.appendChild(el('i', v >= (i + 1) * 2 ? 'f' : v >= i * 2 + 1 ? 'h' : ''));
        m.title = `${Math.round(v * 10) / 10} / 20`;
        return m;
      };
      if (d.health != null) stat('Health', meter(d.health, 'hp'));
      if (d.food != null) stat('Food', meter(d.food, 'food'));
      stat('Level', `${d.xpLevel}${d.xpProgress ? ` (+${Math.round(d.xpProgress * 100)}%)` : ''}`);
      if (d.gameMode != null) stat('Game mode', MODES[d.gameMode] || String(d.gameMode));
      stat('In', cap(String(d.dimension).replace(/_/g, ' ')));
      if (d.pos) stat('At', d.pos.map(v => Math.round(v)).join(', '));
      body.appendChild(stats);

      const ctx = { version: r.version };
      const cellFor = (it, extra) => {
        const c = el('div', 'smp-cell' + (extra ? ' ' + extra : ''));
        if (!it) return c;
        if (it.enchanted) c.classList.add('ench');
        const name = String(it.id).replace(/^minecraft:/, '').replace(/_/g, ' ');
        c.title = `${it.label ? it.label + ' — ' : ''}${name}${it.count > 1 ? ' ×' + it.count : ''}`;
        const ph = el('span', 'ph', name);
        c.appendChild(ph);
        if (it.count > 1) c.appendChild(el('span', 'c', String(it.count)));
        if (window.ModelPicker && window.ModelPicker.iconOf && window.BlockRender) {
          window.ModelPicker.iconOf(it.id, ctx).then((u) => {
            if (!u || !c.isConnected) return;
            const img = el('img'); img.src = u; img.alt = '';
            ph.replaceWith(img);
          }).catch(() => { });
        }
        return c;
      };
      const inv = el('div', 'smp-inv');
      const gear = el('div', 'smp-col');
      gear.appendChild(el('div', 'smp-label', 'Worn'));
      for (const k of ['head', 'chest', 'legs', 'feet']) gear.appendChild(cellFor(d.armor[k]));
      gear.appendChild(el('div', 'smp-label', 'Off hand'));
      gear.appendChild(cellFor(d.offhand));
      const mainCol = el('div', 'smp-col');
      mainCol.appendChild(el('div', 'smp-label', 'Inventory'));
      const g = el('div', 'smp-grid');
      for (let i = 9; i < 36; i++) g.appendChild(cellFor(d.main[i]));
      const hb = el('div', 'smp-grid smp-hotbar');
      for (let i = 0; i < 9; i++) hb.appendChild(cellFor(d.main[i], i === d.selected ? 'sel' : ''));
      mainCol.append(g, hb);
      mainCol.appendChild(el('div', 'smp-label', 'Ender chest'));
      const eg = el('div', 'smp-grid');
      for (const it of d.ender) eg.appendChild(cellFor(it));
      mainCol.appendChild(eg);
      inv.append(gear, mainCol);
      body.appendChild(inv);
      if (p.online) body.appendChild(el('div', 'sm-note', 'Online now: this is as of the last time the server saved them, which it does every few minutes.'));
    }

    await load();
    // Kept current while it is on screen: the clock every second, the rest
    // every few seconds while the server is up.
    tick = setInterval(() => {
      if (!root.isConnected) { clearInterval(tick); return; }
      const up = root.querySelector('[data-started]');
      if (up && up.dataset.started) up.querySelector('.v').textContent = span(Date.now() - Number(up.dataset.started));
    }, 1000);
    const poll = setInterval(() => { if (!root.isConnected) { clearInterval(poll); return; } if (!document.hidden) load(); }, 5000);
    return { reload: load };
  }

  window.Summary = { instance: renderInstance, server: renderServer };
})();
