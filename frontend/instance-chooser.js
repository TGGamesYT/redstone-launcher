// Picking an instance to install into (or to do anything else with).
//
// It was a <select> of names in a box: nothing to tell two instances of the
// same name apart, no icons, no versions until opened, and no sign of which
// ones could not take what was being installed. This shows them as the rest
// of the launcher does -- icon, name, loader and version, when last played --
// newest first, with a search, the current one marked, and the ones that
// cannot take this kind of thing (a mod into vanilla) set apart and saying why.
//
//   await InstanceChooser.open({
//     profiles,                 the instances (servers are left out)
//     title, go,                heading, and the word for choosing
//     kind,                     what is being installed: 'mod', 'shader', ...
//     current,                  the id being installed into now, if any
//     extra: { label },         a second way out, resolving { extra: true }
//   })                          -> the chosen profile, { extra: true }, or null
(function () {
  if (window.InstanceChooser) return;

  const LOADERS = { fabric: 'Fabric', forge: 'Forge', neoforge: 'NeoForge', quilt: 'Quilt', vanilla: 'Vanilla' };
  const NEEDS_LOADER = new Set(['mod', 'modpack', 'plugin']);

  function style() {
    if (document.getElementById('ich-style')) return;
    const s = document.createElement('style');
    s.id = 'ich-style';
    s.textContent = `
      .ich-overlay { position: fixed; inset: var(--bar-top,38px) 0 var(--bar-bottom,0px) var(--bar-left,70px); z-index: 5000; display: flex; align-items: center; justify-content: center; background: rgba(0,0,0,0.55); animation: ichFade 0.15s ease; }
      @keyframes ichFade { from { opacity: 0 } to { opacity: 1 } }
      .ich-box { width: min(620px, 92vw); max-height: min(640px, 86vh); display: flex; flex-direction: column; gap: 12px; padding: 18px 20px;
        border-radius: var(--border-radius); background: var(--menu-bg); border: 1px solid var(--border-dark); color: var(--text-color);
        font-family: var(--text-font); box-shadow: 0 12px 40px rgba(0,0,0,0.5); }
      .ich-head { display: flex; align-items: center; gap: 10px; }
      .ich-head h2 { margin: 0; font-size: 1.15em; flex: 1; }
      .ich-search { position: relative; }
      .ich-search i { position: absolute; left: 10px; top: 50%; transform: translateY(-50%); font-size: 18px; opacity: 0.7; pointer-events: none; }
      .ich-search input { width: 100%; box-sizing: border-box; height: 36px; margin: 0; padding: 0 12px 0 36px; border-radius: calc(var(--border-radius) * 0.6);
        border: 1px solid var(--border-dark); background: var(--very-dark); color: var(--text-color); font-family: inherit; font-size: 14px; outline: none; }
      .ich-search input:focus { border-color: var(--secondary-color); }
      .ich-list { overflow-y: auto; display: flex; flex-direction: column; gap: 6px; padding: 2px; min-height: 80px; }
      .ich-row { display: flex; align-items: center; gap: 12px; padding: 8px 10px; border-radius: 12px; cursor: pointer; text-align: left; width: 100%; box-sizing: border-box;
        border: 1px solid transparent; background: color-mix(in srgb, var(--text-color) 5%, transparent); color: inherit; font-family: inherit; margin: 0; box-shadow: none; }
      .ich-row:hover, .ich-row.on { background: var(--menu-hover-bg); border-color: var(--menu-hover-border); }
      .ich-row img { width: 44px; height: 44px; border-radius: 8px; object-fit: cover; image-rendering: pixelated; background: var(--very-dark); flex: 0 0 44px; }
      .ich-main { flex: 1; min-width: 0; }
      .ich-name { font-size: 15px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
      .ich-meta { font-size: 12px; opacity: 0.75; margin-top: 2px; display: flex; gap: 8px; flex-wrap: wrap; }
      .ich-meta > span + span::before { content: '·'; margin-right: 8px; opacity: 0.6; }
      .ich-tag { font-size: 11px; padding: 2px 8px; border-radius: 999px; background: var(--accent); white-space: nowrap; }
      .ich-row.cannot { opacity: 0.5; cursor: not-allowed; }
      .ich-row.cannot:hover { background: color-mix(in srgb, var(--text-color) 5%, transparent); border-color: transparent; }
      .ich-why { font-size: 11px; opacity: 0.85; }
      .ich-sep { font-size: 11px; opacity: 0.6; text-transform: uppercase; letter-spacing: 0.05em; margin: 6px 4px 0; }
      .ich-empty { opacity: 0.7; text-align: center; padding: 20px; font-size: 13px; }
      .ich-actions { display: flex; gap: 8px; justify-content: flex-end; }
      .ich-actions button { font-family: inherit; }
    `;
    document.head.appendChild(s);
  }

  const ago = (t) => {
    if (!t) return 'Never played';
    const d = (Date.now() - Number(t)) / 1000;
    if (d < 90) return 'Played just now';
    if (d < 3600) return `Played ${Math.round(d / 60)} min ago`;
    if (d < 86400) return `Played ${Math.round(d / 3600)} h ago`;
    if (d < 86400 * 30) return `Played ${Math.round(d / 86400)} days ago`;
    return `Played ${new Date(Number(t)).toLocaleDateString()}`;
  };

  function open({ profiles = [], title = 'Install into which instance?', go = 'Install', kind = null, current = null, extra = null } = {}) {
    style();
    const all = (profiles || []).filter(p => p && !p.isServer)
      .sort((a, b) => (Number(b.lastUsed) || 0) - (Number(a.lastUsed) || 0));
    const cannot = (p) => kind && NEEDS_LOADER.has(kind) && String(p.loader || 'vanilla').toLowerCase() === 'vanilla'
      ? 'Vanilla has no mod loader' : null;

    return new Promise((resolve) => {
      const ov = document.createElement('div');
      ov.className = 'ich-overlay';
      ov.innerHTML = `<div class="ich-box" role="dialog" aria-modal="true">
        <div class="ich-head"><h2></h2></div>
        <div class="ich-search"><i class="material-icons">search</i><input type="text" placeholder="Search instances" autocomplete="off"></div>
        <div class="ich-list" role="listbox"></div>
        <div class="ich-actions">${extra ? '<button type="button" class="ich-extra"></button>' : ''}<button type="button" class="ich-no">Cancel</button></div>
      </div>`;
      ov.querySelector('h2').textContent = title;
      const list = ov.querySelector('.ich-list');
      const search = ov.querySelector('input');
      let rows = [], at = -1;
      const done = (v) => { ov.remove(); document.removeEventListener('keydown', onKey, true); resolve(v); };
      if (extra) {
        ov.querySelector('.ich-extra').textContent = extra.label;
        ov.querySelector('.ich-extra').onclick = () => done({ extra: true });
      }
      ov.querySelector('.ich-no').onclick = () => done(null);
      ov.addEventListener('mousedown', (e) => { if (e.target === ov) done(null); });

      const row = (p) => {
        const why = cannot(p);
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'ich-row' + (why ? ' cannot' : '');
        b.setAttribute('role', 'option');
        b.title = why ? `${why}` : `${go} into ${p.name}`;
        const img = document.createElement('img');
        img.alt = '';
        try { if (window.instanceIconInto) window.instanceIconInto(img, p); else img.src = p.icon || window.DEFAULT_ICON || ''; } catch { }
        const main = document.createElement('div');
        main.className = 'ich-main';
        const n = document.createElement('div');
        n.className = 'ich-name';
        n.textContent = p.name || p.id;
        const meta = document.createElement('div');
        meta.className = 'ich-meta';
        const loader = LOADERS[String(p.loader || 'vanilla').toLowerCase()] || p.loader;
        const lv = document.createElement('span');
        lv.textContent = `${loader} ${p.version || ''}`.trim();
        const when = document.createElement('span');
        when.textContent = ago(p.lastUsed);
        meta.append(lv, when);
        if (why) { const w = document.createElement('span'); w.className = 'ich-why'; w.textContent = why; meta.appendChild(w); }
        main.append(n, meta);
        b.append(img, main);
        if (current != null && String(p.id) === String(current)) {
          const t = document.createElement('span');
          t.className = 'ich-tag';
          t.textContent = 'Installing here';
          b.appendChild(t);
        }
        if (!why) b.onclick = () => done(p);
        b._p = p;
        b._ok = !why;
        return b;
      };
      const paint = () => {
        const q = search.value.trim().toLowerCase();
        const hit = (p) => !q || [p.name, p.version, p.loader].some(x => String(x || '').toLowerCase().includes(q));
        const shown = all.filter(hit);
        const yes = shown.filter(p => !cannot(p)), no = shown.filter(p => cannot(p));
        list.innerHTML = '';
        rows = [];
        if (!all.length) { list.innerHTML = '<div class="ich-empty">There are no instances yet. Make one first.</div>'; return; }
        if (!shown.length) { list.innerHTML = '<div class="ich-empty">No instance matches that.</div>'; return; }
        for (const p of yes) { const r = row(p); list.appendChild(r); rows.push(r); }
        if (no.length) {
          const sep = document.createElement('div');
          sep.className = 'ich-sep';
          sep.textContent = 'Cannot take this';
          list.appendChild(sep);
          for (const p of no) list.appendChild(row(p));
        }
        at = rows.length ? 0 : -1;
        mark();
      };
      const mark = () => rows.forEach((r, i) => r.classList.toggle('on', i === at));
      const onKey = (e) => {
        if (e.key === 'Escape') { e.preventDefault(); done(null); }
        else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
          e.preventDefault();
          if (!rows.length) return;
          at = (at + (e.key === 'ArrowDown' ? 1 : -1) + rows.length) % rows.length;
          mark();
          rows[at].scrollIntoView({ block: 'nearest' });
        } else if (e.key === 'Enter' && at >= 0 && rows[at]) { e.preventDefault(); done(rows[at]._p); }
      };
      document.addEventListener('keydown', onKey, true);
      search.addEventListener('input', paint);
      document.body.appendChild(ov);
      paint();
      search.focus();
    });
  }

  window.InstanceChooser = { open };
})();
