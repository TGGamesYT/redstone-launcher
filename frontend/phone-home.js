// The home page on a phone, laid out like Amethyst's (PojavLauncher's) own
// launcher: its buttons (controls, run a .jar, the game's log, its folder,
// its settings) above the home page's segments, and at the bottom the
// instance to play with a big Play button. Everything else is a tap away in
// the bottom bar, as on the desktop.
(() => {
  if (!window.__redstonePhone) return;
  const { ipcRenderer } = require('electron');
  const KEY = 'phoneHomeInstance';
  let profiles = [];
  let chosen = null;
  try { chosen = localStorage.getItem(KEY); } catch { /* private */ }

  const el = (tag, cls, html) => { const e = document.createElement(tag); if (cls) e.className = cls; if (html != null) e.innerHTML = html; return e; };
  const esc = (s) => String(s ?? '').replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

  // ── Amethyst's buttons ──────────────────────────────────────────────────
  const menu = el('div', 'ph-menu');
  const action = (name) => async () => {
    const r = await ipcRenderer.invoke('amethyst:action', { name }).catch(e => ({ error: String(e) }));
    if (r && r.error) alert(r.error);
  };
  for (const [icon, label, go] of [
    ['gamepad', 'Controls', action('editControls')],
    ['terminal', 'Run a .jar', action('runJar')],
    ['share', 'Share log', action('shareLog')],
    ['folder_open', 'Game folder', action('openGameFolder')],
    ['tune', 'Game settings', () => { location.href = 'settings.html?section=game'; }],
  ]) {
    const b = el('button', 'ph-mbtn', `<i class="material-icons">${icon}</i><span>${label}</span>`);
    b.onclick = go;
    menu.appendChild(b);
  }

  // ── the instance and Play ───────────────────────────────────────────────
  const bar = el('div', 'ph-play');
  const pick = el('button', 'ph-pick');
  const edit = el('button', 'ph-edit', '<i class="material-icons">edit</i>');
  edit.title = 'Open the instance';
  const play = el('button', 'ph-go', '<i class="material-icons">play_arrow</i><span>Play</span>');
  const row = el('div', 'ph-row');
  row.append(pick, edit);
  bar.append(row, play);

  const current = () => profiles.find(p => p.id === chosen) || profiles[0] || null;
  function paint() {
    const p = current();
    pick.innerHTML = '';
    if (!p) {
      pick.innerHTML = '<i class="material-icons">add</i><span class="ph-t"><b>No instances yet</b><small>Tap to make one</small></span>';
      edit.style.display = 'none';
      play.disabled = true;
      return;
    }
    const img = el('img');
    if (window.instanceIconInto) window.instanceIconInto(img, p); else img.src = window.DEFAULT_ICON || '';
    img.style.imageRendering = 'pixelated';
    pick.appendChild(img);
    pick.appendChild(el('span', 'ph-t', `<b>${esc(p.name)}</b><small>${esc(p.version || '')}${p.loader && p.loader !== 'vanilla' ? ' · ' + esc(p.loader) : ''}</small>`));
    pick.appendChild(el('i', 'material-icons ph-caret', 'unfold_more'));
    edit.style.display = '';
    play.disabled = false;
  }

  function chooser() {
    if (!profiles.length) { location.href = 'instances.html?i=NEWINSTANCE'; return; }
    const sheet = el('div', 'ph-sheet');
    const card = el('div', 'ph-sheet-card');
    card.appendChild(el('div', 'ph-grab'));
    card.appendChild(el('h3', '', 'Play which instance?'));
    const list = el('div', 'ph-list');
    for (const p of profiles) {
      const it = el('button', 'ph-item' + (current() && p.id === current().id ? ' on' : ''));
      const img = el('img');
      if (window.instanceIconInto) window.instanceIconInto(img, p); else img.src = window.DEFAULT_ICON || '';
      img.style.imageRendering = 'pixelated';
      it.append(img, el('span', 'ph-t', `<b>${esc(p.name)}</b><small>${esc(p.version || '')}${p.loader && p.loader !== 'vanilla' ? ' · ' + esc(p.loader) : ''}</small>`));
      it.onclick = () => {
        chosen = p.id;
        try { localStorage.setItem(KEY, chosen); } catch { }
        sheet.remove(); paint();
      };
      list.appendChild(it);
    }
    const make = el('button', 'ph-item ph-new', '<i class="material-icons">add</i><span class="ph-t"><b>New instance</b></span>');
    make.onclick = () => { location.href = 'instances.html?i=NEWINSTANCE'; };
    list.appendChild(make);
    card.appendChild(list);
    sheet.appendChild(card);
    sheet.onclick = (e) => { if (e.target === sheet) sheet.remove(); };
    document.body.appendChild(sheet);
  }

  pick.onclick = chooser;
  edit.onclick = () => { const p = current(); if (p) location.href = `instances.html?i=${encodeURIComponent(p.id)}`; };
  play.onclick = async () => {
    const p = current();
    if (!p) return;
    const who = await ipcRenderer.invoke('get-selected-player');
    if (who == null) { if (window.openAccounts) window.openAccounts(true); return; }
    ipcRenderer.send('launch-profile', { profileId: p.id, playerId: who });
    // Its page shows it getting ready, as the home page's own Play does.
    location.href = `instances.html?i=${encodeURIComponent(p.id)}`;
  };

  // The same list the page is sent (most recently played first).
  const take = (_e, list) => { profiles = Array.isArray(list) ? list.filter(p => p && p.id && !p.draft) : []; paint(); };
  ipcRenderer.on('profiles-list', take);
  ipcRenderer.on('profiles-updates', take);

  function mount() {
    const segs = document.getElementById('home-segments');
    if (!segs) return;
    segs.parentElement.insertBefore(menu, segs);
    document.body.appendChild(bar);
    document.documentElement.classList.add('ph-home');
    paint();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', mount); else mount();

  const css = el('style');
  css.textContent = `
    html.ph-home .main-scrolly { padding-bottom: 150px !important; }
    .ph-menu { display: grid; grid-template-columns: repeat(5, 1fr); gap: 6px; margin: 6px 0 12px; }
    .ph-mbtn { display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 4px; padding: 10px 2px !important;
      min-height: 64px; border-radius: var(--border-radius, 12px) !important; font-size: 10px !important; line-height: 1.15; text-align: center; }
    .ph-mbtn i { font-size: 24px; }
    .ph-play { position: fixed; left: 0; right: 0; bottom: 0; z-index: 50; padding: 10px 12px 12px;
      background: var(--menu-bg); border-top: 1px solid var(--border-dark); box-shadow: 0 -6px 18px rgba(0,0,0,.35);
      display: flex; flex-direction: column; gap: 8px; }
    .ph-row { display: flex; gap: 8px; }
    .ph-pick { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; text-align: left; padding: 6px 10px !important; height: 52px; }
    .ph-pick img, .ph-item img { width: 36px; height: 36px; border-radius: 6px; flex: 0 0 36px; object-fit: cover; }
    .ph-t { display: flex; flex-direction: column; min-width: 0; flex: 1; }
    .ph-t b { white-space: nowrap; overflow: hidden; text-overflow: ellipsis; font-size: 14px; }
    .ph-t small { opacity: .7; font-size: 11px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
    .ph-caret { opacity: .7; }
    .ph-edit { flex: 0 0 52px; height: 52px; padding: 0 !important; display: flex; align-items: center; justify-content: center; }
    .ph-go { height: 54px; font-size: 18px !important; display: flex; align-items: center; justify-content: center; gap: 6px;
      background: var(--accent-color, #c62828) !important; color: #fff !important; }
    .ph-go i { font-size: 28px; }
    .ph-go:disabled { opacity: .5; }
    .ph-sheet { position: fixed; inset: 0; z-index: 100; background: rgba(0,0,0,.45); display: flex; align-items: flex-end; }
    .ph-sheet-card { width: 100%; max-height: 75vh; overflow-y: auto; background: var(--menu-bg); border-radius: 18px 18px 0 0; padding: 8px 12px 16px; box-sizing: border-box; }
    .ph-sheet-card h3 { margin: 6px 4px 10px; }
    .ph-grab { width: 40px; height: 4px; border-radius: 2px; background: currentColor; opacity: .3; margin: 4px auto 6px; }
    .ph-list { display: flex; flex-direction: column; gap: 6px; }
    .ph-item { display: flex; align-items: center; gap: 10px; text-align: left; padding: 8px 10px !important; }
    .ph-item.on { outline: 2px solid var(--accent-color, #c62828); }
    .ph-new i { width: 36px; text-align: center; }
  `;
  document.head.appendChild(css);
})();
