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
      .sm-manage { margin:0 0 0 8px; padding:3px 10px; font-size:11px; border-radius:999px; text-transform:none; }
      .sm-filter button { margin:0; padding:3px 10px; font-size:11px; border-radius:999px; border:1px solid var(--border-dark);
        background:transparent; color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .sm-filter button.on { background:var(--base-color); border-color:transparent; }
      /* An instance's page. */
      .si { display:flex; flex-direction:column; gap:22px; padding:2px 2px 18px; max-width:1100px; }
      .si-hero { position:relative; min-height:170px; border-radius:calc(var(--border-radius) + 6px); overflow:hidden; display:flex; align-items:flex-end;
        justify-content:space-between; gap:16px; padding:20px 22px; flex-wrap:wrap; isolation:isolate;
        background:linear-gradient(135deg, color-mix(in srgb, var(--base-color) 65%, black), var(--very-dark, #111)); }
      .si-hero .art { position:absolute; inset:0; z-index:-2; background-size:cover; background-position:center; transform:scale(1.03); }
      .si-hero .art.banner { image-rendering:pixelated; }
      .si-hero::after { content:""; position:absolute; inset:0; z-index:-1; background:linear-gradient(180deg, rgba(0,0,0,0.05) 0%, rgba(0,0,0,0.25) 40%, rgba(0,0,0,0.78) 100%); }
      .si-hero .txt { min-width:0; text-shadow:0 1px 8px rgba(0,0,0,0.5); }
      .si-hero .big { font-size:30px; font-weight:800; line-height:1.1; }
      .si-hero .meta { font-size:13px; opacity:0.85; margin-top:6px; }
      .si-hero .tags { display:flex; flex-wrap:wrap; gap:6px; justify-content:flex-end; }
      .si-hero .tag { display:inline-flex; align-items:center; gap:6px; padding:5px 10px; border-radius:999px; font-size:12px;
        background:rgba(0,0,0,0.45); backdrop-filter:blur(6px); border:1px solid rgba(255,255,255,0.12); }
      .si-hero .tag .material-icons { font-size:15px; opacity:0.85; }
      .si-notice { display:flex; align-items:center; gap:10px; padding:10px 14px; border-radius:var(--border-radius); cursor:pointer; font-size:12.5px;
        background:rgba(255,210,122,0.12); color:#ffd27a; margin-top:-8px; }
      .si-notice .material-icons { font-size:18px; }
      .si-sec { min-width:0; }
      .si-h { display:flex; align-items:baseline; gap:10px; margin:0 0 10px; }
      .si-h h4 { margin:0; font-size:15px; font-weight:700; }
      .si-link { margin:0 0 0 auto; padding:0; border:none; background:none; color:var(--text-color); opacity:0.7; font-size:12px; text-transform:none; box-shadow:none; cursor:pointer; }
      .si-link:hover { opacity:1; text-decoration:underline; }
      .si-aside { margin-left:auto; font-size:13px; opacity:0.8; }
      .si-tiles { display:grid; grid-template-columns:repeat(auto-fill, minmax(170px, 1fr)); gap:10px; }
      .si-tile { display:flex; align-items:center; gap:12px; padding:10px; border-radius:calc(var(--border-radius) + 2px); cursor:pointer;
        background:rgba(255,255,255,0.04); transition:background 0.15s, transform 0.15s; }
      .si-tile:hover { background:rgba(255,255,255,0.09); transform:translateY(-1px); }
      .si-tile .stack { position:relative; width:52px; height:52px; flex:0 0 52px; border-radius:12px; background:rgba(0,0,0,0.3);
        display:flex; align-items:center; justify-content:center; overflow:hidden; background-size:cover; background-position:center; }
      .si-tile .stack .material-icons { font-size:26px; opacity:0.75; }
      .si-tile .stack img { position:absolute; width:30px; height:30px; border-radius:7px; image-rendering:pixelated; object-fit:cover; box-shadow:0 2px 6px rgba(0,0,0,0.5); }
      .si-tile .stack.n1 img { width:40px; height:40px; }
      .si-tile .stack.n2 img:nth-child(1) { left:5px; top:5px; } .si-tile .stack.n2 img:nth-child(2) { right:5px; bottom:5px; }
      .si-tile .stack.n3 img:nth-child(1) { left:4px; top:4px; } .si-tile .stack.n3 img:nth-child(2) { right:4px; top:11px; } .si-tile .stack.n3 img:nth-child(3) { left:12px; bottom:3px; }
      .si-tile .txt { display:flex; flex-direction:column; min-width:0; }
      .si-tile .txt b { font-size:20px; line-height:1.1; }
      .si-tile .txt span { font-size:12px; opacity:0.75; }
      .si-tile .txt small { font-size:11px; opacity:0.55; }
      .si-worlds { display:grid; grid-template-columns:repeat(auto-fill, minmax(260px, 1fr)); gap:10px; }
      .si-world { display:flex; align-items:center; gap:12px; padding:10px; border-radius:calc(var(--border-radius) + 2px); cursor:pointer;
        background:rgba(255,255,255,0.04); transition:background 0.15s; }
      .si-world:hover { background:rgba(255,255,255,0.09); }
      .si-world img { width:48px; height:48px; border-radius:8px; image-rendering:pixelated; flex:0 0 48px; background:rgba(0,0,0,0.3); }
      .si-world .mid { flex:1; min-width:0; }
      .si-world .n { font-size:14px; font-weight:600; white-space:nowrap; overflow:hidden; text-overflow:ellipsis; }
      .si-world .s { font-size:11.5px; opacity:0.7; }
      .si-play { flex:0 0 auto; width:36px; height:36px; margin:0; padding:0; border-radius:50%; display:flex; align-items:center; justify-content:center;
        background:var(--base-color) !important; opacity:0; transition:opacity 0.15s; }
      .si-world:hover .si-play, .si-play:focus { opacity:1; }
      .si-two { display:grid; grid-template-columns:repeat(auto-fit, minmax(300px, 1fr)); gap:28px; }
      .si-legend { display:flex; flex-direction:column; }
      .si-legend .row { display:flex; align-items:center; gap:10px; padding:7px 0; border-bottom:1px solid rgba(255,255,255,0.06); font-size:12.5px; }
      .si-legend .row:last-child { border-bottom:none; }
      .si-legend:not(.plain) .row::before { content:""; width:9px; height:9px; border-radius:3px; background:var(--c); flex:0 0 9px; }
      .si-legend .k { opacity:0.75; }
      .si-legend .v { margin-left:auto; text-align:right; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; max-width:65%; }
      .smp-cell .wait { width:20px; height:20px; border-radius:5px; background:rgba(255,255,255,0.08); animation:sm-pulse 1.2s ease-in-out infinite; }
      @keyframes sm-pulse { 50% { opacity:0.35; } }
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
    if (s < 86400 * 2) return 'yesterday';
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
  // Not a dashboard: an instance is something you play, so its page reads
  // like one -- a banner with how much it has been played, what is in it
  // shown by its own icons, its worlds to jump straight into, and then, quieter,
  // where its space goes and how it is set up.
  async function renderInstance(host, profile, opts = {}) {
    style();
    const r = await ipcRenderer.invoke('instance:summary', { profileId: profile.id }).catch(e => ({ success: false, error: e.message }));
    host.innerHTML = '';
    if (!r || !r.success) { host.appendChild(el('div', 'sm-empty', (r && r.error) || 'Could not read this instance.')); return; }
    const go = (tab) => opts.goTab && opts.goTab(tab);
    const root = el('div', 'si');
    const c = r.content, st = r.setup;

    // The banner: its latest screenshot, or the version's own art.
    const hero = el('div', 'si-hero');
    const heroArt = el('div', 'art');
    hero.appendChild(heroArt);
    if (r.latestShot) heroArt.style.backgroundImage = `url("${r.latestShot.url}")`;
    else ipcRenderer.invoke('icon:versionBanner', { version: profile.version }).then(b => {
      if (b && b.dataUrl) { heroArt.style.backgroundImage = `url("${b.dataUrl}")`; heroArt.classList.add('banner'); }
    }).catch(() => { });
    const left = el('div', 'txt');
    const played = r.play.total ? span(r.play.total) : null;
    left.append(el('div', 'big', played ? `${played} played` : 'Not played yet'));
    left.append(el('div', 'meta', played
      ? [`${r.play.sessions} session${r.play.sessions === 1 ? '' : 's'}`, r.play.sessions ? `about ${span(r.play.total / r.play.sessions)} each` : null, `last played ${ago(r.play.last)}`].filter(Boolean).join(' · ')
      : 'Press Play to start it the first time.'));
    const tags = el('div', 'tags');
    const tag = (icon, text) => { const t = el('span', 'tag'); t.innerHTML = `<i class="material-icons">${icon}</i>`; t.appendChild(document.createTextNode(text)); tags.appendChild(t); };
    tag('sports_esports', `${st.loader === 'vanilla' ? 'Vanilla' : cap(st.loader) + (st.loaderVersion ? ' ' + st.loaderVersion : '')} · ${profile.version}`);
    if (st.modpack) tag('inventory_2', `From ${st.modpack}${st.keepUpdated ? ' · kept up to date' : ''}`);
    if (st.unsup) tag('sync', 'Updates itself each launch');
    hero.append(left, tags);
    root.appendChild(hero);

    if (c.waiting) {
      const n = el('div', 'si-notice');
      n.innerHTML = '<i class="material-icons">schedule</i><span></span>';
      n.querySelector('span').textContent = `${c.waiting} mod${c.waiting === 1 ? ' is' : 's are'} waiting for a build for ${profile.version}, and come back by themselves once one is out.`;
      n.onclick = () => go('mods');
      root.appendChild(n);
    }

    // What is in it, shown by its own icons.
    const sec = (title, action, onAction) => {
      const s2 = el('section', 'si-sec');
      const h = el('div', 'si-h');
      h.appendChild(el('h4', null, title));
      if (action) { const a = el('button', 'si-link', action); a.onclick = onAction; h.appendChild(a); }
      s2.appendChild(h);
      root.appendChild(s2);
      return s2;
    };
    const inSec = sec("What's in it");
    const tiles = el('div', 'si-tiles');
    inSec.appendChild(tiles);
    const tile = (n, label, sub, tab, icon) => {
      const t = el('div', 'si-tile');
      const art = el('div', 'stack');
      art.innerHTML = `<i class="material-icons">${icon}</i>`;
      const txt = el('div', 'txt');
      txt.append(el('b', null, String(n)), el('span', null, label));
      if (sub) txt.appendChild(el('small', null, sub));
      t.append(art, txt);
      t.onclick = () => go(tab);
      tiles.appendChild(t);
      return art;
    };
    // A few of the things themselves on each tile, from the list the tab
    // itself shows (and caches).
    const fill = (art, tab) => {
      ipcRenderer.invoke('get-instance-mods', { profileId: profile.id, tab }).then((list) => {
        const icons = (list || []).filter(x => x && typeof x.icon === 'string' && x.icon && !x.disabled).slice(0, 3).map(x => x.icon);
        if (!icons.length || !art.isConnected) return;
        art.innerHTML = '';
        art.classList.add('n' + icons.length);
        for (const u of icons) { const i = el('img'); i.src = u; i.alt = ''; i.onerror = () => i.remove(); art.appendChild(i); }
      }).catch(() => { });
    };
    const modded = (profile.loader || 'vanilla') !== 'vanilla';
    if (modded || c.mods || c.modsOff) fill(tile(c.mods, c.mods === 1 ? 'mod' : 'mods', c.modsOff ? `${c.modsOff} switched off` : null, 'mods', 'extension'), 'mods');
    fill(tile(c.resourcepacks, c.resourcepacks === 1 ? 'resource pack' : 'resource packs', null, 'resourcepacks', 'texture'), 'resourcepacks');
    if (c.shaderpacks) tile(c.shaderpacks, c.shaderpacks === 1 ? 'shader pack' : 'shader packs', null, 'shaderpacks', 'wb_sunny');
    tile(c.worlds, c.worlds === 1 ? 'world' : 'worlds', null, 'worlds', 'public');
    const shots = tile(c.screenshots, c.screenshots === 1 ? 'screenshot' : 'screenshots', null, 'screenshots', 'photo_camera');
    if (r.latestShot) { shots.innerHTML = ''; shots.classList.add('photo'); shots.style.backgroundImage = `url("${r.latestShot.url}")`; }
    if (c.schematics) tile(c.schematics, c.schematics === 1 ? 'schematic' : 'schematics', null, 'schematics', 'architecture');

    // Worlds, to play straight into.
    if (r.worlds.length) {
      const wSec = sec('Jump back in', c.worlds > r.worlds.length ? `All ${c.worlds} worlds` : 'Worlds', () => go('worlds'));
      const wl = el('div', 'si-worlds');
      for (const w of r.worlds) {
        const row = el('div', 'si-world');
        const img = el('img');
        img.alt = '';
        if (w.icon) img.src = w.icon; else img.src = window.DEFAULT_ICON || 'assets/icons/Redstone_Ore_JE4_BE3.png';
        const mid = el('div', 'mid');
        mid.append(el('div', 'n', w.name), el('div', 's', [MODES[w.mode] || null, `played ${ago(w.last)}`].filter(Boolean).join(' · ')));
        const play = el('button', 'si-play');
        play.innerHTML = '<i class="material-icons">play_arrow</i>';
        play.title = `Play ${w.name}`;
        play.onclick = async (e) => {
          e.stopPropagation();
          const who = await ipcRenderer.invoke('get-selected-player').catch(() => null);
          if (who == null) { if (window.openAccounts) window.openAccounts(true); return; }
          ipcRenderer.send('launch-profile', { profileId: profile.id, playerId: who, quickPlay: { type: 'singleplayer', identifier: w.folder } });
          if (window.notify) window.notify(`Starting ${w.name}…`, 'info');
        };
        row.append(img, mid, play);
        row.onclick = () => go('worlds');
        wl.appendChild(row);
      }
      wSec.appendChild(wl);
    }

    // Quieter: the space it takes, and how it is set up.
    const two = el('div', 'si-two');
    root.appendChild(two);
    const space = el('section', 'si-sec');
    space.append(Object.assign(el('div', 'si-h'), {}));
    space.firstChild.append(el('h4', null, 'Space'), el('span', 'si-aside', size(r.size) + (r.sizePartial ? '+' : '')));
    const COLORS = { saves: '#4fd66a', mods: '#6aa9ff', resourcepacks: '#ffb347', shaderpacks: '#c77dff', screenshots: '#ff6b8a', config: '#9aa0a6', logs: '#5c6370' };
    const NAMES = { mods: 'Mods', saves: 'Worlds', resourcepacks: 'Resource packs', shaderpacks: 'Shaders', screenshots: 'Screenshots', config: 'Config', logs: 'Logs' };
    const bar = el('div', 'sm-bar'), legend = el('div', 'si-legend');
    let counted = 0;
    for (const [k, v] of Object.entries(r.parts).sort((a, b) => b[1] - a[1])) {
      if (!v) continue;
      counted += v;
      const i = el('i'); i.style.width = `${Math.max(0.5, (v / Math.max(1, r.size)) * 100)}%`; i.style.background = COLORS[k]; i.title = `${NAMES[k]}: ${size(v)}`;
      bar.appendChild(i);
      const row = el('div', 'row'); row.style.setProperty('--c', COLORS[k]);
      row.append(el('span', 'k', NAMES[k]), el('span', 'v', size(v)));
      legend.appendChild(row);
    }
    if (r.size - counted > 0) { const row = el('div', 'row'); row.style.setProperty('--c', 'rgba(255,255,255,0.25)'); row.append(el('span', 'k', 'Everything else'), el('span', 'v', size(r.size - counted))); legend.appendChild(row); }
    space.append(bar, legend);
    const setup = el('section', 'si-sec');
    setup.appendChild(el('div', 'si-h')).appendChild(el('h4', null, 'How it is set up'));
    const list = el('div', 'si-legend plain');
    const line = (k, v, title) => { if (v == null || v === '') return; const row = el('div', 'row'); const vv = el('span', 'v', String(v)); if (title) vv.title = title; row.append(el('span', 'k', k), vv); list.appendChild(row); };
    line('Memory', st.ramMax ? `${st.ramMin ? `${st.ramMin} – ` : 'up to '}${st.ramMax} MB` : 'Launcher default');
    line('Java', st.javaPath ? st.javaPath.split(/[\\/]/).slice(-3).join('/') : 'Picked for the version', st.javaPath || '');
    line('Arguments', st.launchArgs || 'None', st.launchArgs);
    if (st.agents) line('Java agents', st.agents);
    setup.appendChild(list);
    two.append(space, setup);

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
      // Who is whitelisted and who is an operator, changed from here.
      if (window.ServerSetup) {
        const m = el('button', 'sm-manage', 'Whitelist & ops');
        m.onclick = () => window.ServerSetup.managePlayers(serverName, { running: r.running, onChange: () => { last = null; load(); } });
        pc.querySelector('h3').appendChild(m);
      }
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
        // The item itself, drawn by the launcher's item renderer from the
        // version's own models (the icon picker's). A soft pulse while it is
        // drawn; its name only for something with no model to draw -- an
        // item from a mod the server has and the game jar does not.
        const ph = el('span', 'wait');
        c.appendChild(ph);
        if (it.count > 1) c.appendChild(el('span', 'c', String(it.count)));
        const named = () => { if (ph.isConnected) ph.replaceWith(el('span', 'ph', name)); };
        if (window.ModelPicker && window.ModelPicker.iconOf && window.BlockRender) {
          window.ModelPicker.iconOf(it.id, ctx).then((u) => {
            if (!c.isConnected) return;
            if (!u) return named();
            const img = el('img'); img.src = u; img.alt = '';
            ph.replaceWith(img);
          }).catch(named);
        } else named();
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
