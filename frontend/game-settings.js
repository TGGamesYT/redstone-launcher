// Settings > Game: how every instance is run -- the window, the Java, and
// arguments for all of them. (Memory and "verify" are the page's own
// controls, moved here from Advanced; a phone's Amethyst settings are
// amethyst-settings.js.)
(() => {
  const { ipcRenderer } = require('electron');
  const $ = (id) => document.getElementById(id);
  const save = (o) => ipcRenderer.send('save-settings', o);

  async function fill() {
    const s = await ipcRenderer.invoke('get-settings').catch(() => ({})) || {};
    const num = (v) => (Number(v) > 0 ? String(Number(v)) : '');
    if ($('game-width')) $('game-width').value = num(s.gameWidth);
    if ($('game-height')) $('game-height').value = num(s.gameHeight);
    if ($('game-fullscreen')) $('game-fullscreen').checked = s.gameFullscreen === true;
    if ($('game-java')) $('game-java').value = s.customJavaPath || '';
    if ($('game-jvm-args')) $('game-jvm-args').value = s.jvmArgs || '';
    if ($('game-game-args')) $('game-game-args').value = s.gameArgs || '';
  }

  function wire() {
    // The size is saved as a pair: one side alone means nothing to the game.
    const size = () => {
      const w = Number($('game-width').value), h = Number($('game-height').value);
      if (w > 0 && h > 0) save({ gameWidth: Math.round(w), gameHeight: Math.round(h) });
      else if (!$('game-width').value && !$('game-height').value) save({ gameWidth: 0, gameHeight: 0 });
    };
    $('game-width')?.addEventListener('change', size);
    $('game-height')?.addEventListener('change', size);
    $('game-size-reset')?.addEventListener('click', () => { $('game-width').value = ''; $('game-height').value = ''; size(); });
    $('game-fullscreen')?.addEventListener('change', (e) => save({ gameFullscreen: e.target.checked }));

    const said = $('game-java-said'), plain = said ? said.textContent : '';
    $('game-java-pick')?.addEventListener('click', async () => {
      const r = await ipcRenderer.invoke('game:pickJava');
      if (!r || r.cancelled) return;
      if (r.error) { alert(r.error); return; }
      $('game-java').value = r.path;
      if (said) said.textContent = r.version ? `Using ${r.version}, for every version.` : plain;
      save({ customJavaPath: r.path });
    });
    $('game-java-auto')?.addEventListener('click', () => {
      $('game-java').value = '';
      if (said) said.textContent = plain;
      save({ customJavaPath: '' });
    });
    // Arguments saved as written, once you leave the box.
    $('game-jvm-args')?.addEventListener('change', (e) => save({ jvmArgs: e.target.value.trim() }));
    $('game-game-args')?.addEventListener('change', (e) => save({ gameArgs: e.target.value.trim() }));
  }

  // ── The game-argument picker ─────────────────────────────────────────
  // Every argument the game accepts (game-args.js), what each does and which
  // versions have it; picking one adds it to the box, with its value.
  const ARGS_BOX = 'game-game-args';
  const tokens = () => ($(ARGS_BOX).value.trim() ? $(ARGS_BOX).value.trim().split(/\s+/) : []);
  // The arguments in the box, flag -> its value (or true).
  const present = () => {
    const t = tokens(), out = new Map();
    for (let i = 0; i < t.length; i++) {
      if (!t[i].startsWith('--')) continue;
      const v = t[i + 1] && !t[i + 1].startsWith('--') ? t[i + 1] : true;
      out.set(t[i].slice(2), v);
    }
    return out;
  };
  const write = (map) => {
    const parts = [];
    for (const [k, v] of map) parts.push(v === true ? `--${k}` : `--${k} ${v}`);
    $(ARGS_BOX).value = parts.join(' ');
    save({ gameArgs: $(ARGS_BOX).value.trim() });
  };
  const versions = (a) => a.until ? (a.from === a.until ? `in ${a.from}` : `${a.from} to ${a.until}`) : `${a.from} and later`;

  function picker() {
    const list = window.GAME_ARGS || [];
    const wrap = document.createElement('div');
    wrap.className = 'ga-overlay';
    wrap.innerHTML = `<div class="ga-card" role="dialog" aria-label="Game arguments">
      <div class="ga-head"><h3>Game arguments</h3><button class="ga-x" title="Close"><i class="material-icons">close</i></button></div>
      <input class="ga-search" type="search" placeholder="Search arguments">
      <div class="ga-list"></div>
      <p class="ga-foot">Read from the game itself (1.8.9 to 26.4.1). A version that does not know an argument ignores it.</p>
    </div>`;
    const listEl = wrap.querySelector('.ga-list');
    const paint = () => {
      const q = wrap.querySelector('.ga-search').value.trim().toLowerCase();
      const have = present();
      listEl.innerHTML = '';
      let lastLauncher = null;
      for (const a of list) {
        if (q && !(`${a.flag} ${a.desc}`.toLowerCase().includes(q))) continue;
        if (a.launcher && lastLauncher !== true) {
          const h = document.createElement('div'); h.className = 'ga-sect'; h.textContent = 'Set by the launcher'; listEl.appendChild(h);
        }
        lastLauncher = !!a.launcher;
        const row = document.createElement('div');
        row.className = 'ga-row' + (a.launcher ? ' ga-off' : '') + (have.has(a.flag) ? ' ga-on' : '');
        const top = document.createElement('div'); top.className = 'ga-top';
        const name = document.createElement('code'); name.textContent = `--${a.flag}`;
        const ver = document.createElement('span'); ver.className = 'ga-ver'; ver.textContent = versions(a);
        top.append(name, ver);
        const d = document.createElement('div'); d.className = 'ga-desc'; d.textContent = a.desc;
        row.append(top, d);
        if (!a.launcher) {
          const act = document.createElement('div'); act.className = 'ga-act';
          let input = null;
          if (Array.isArray(a.value)) {
            input = document.createElement('select');
            for (const v of a.value) { const o = document.createElement('option'); o.value = o.textContent = v; input.appendChild(o); }
          } else if (a.value) {
            input = document.createElement('input');
            input.type = a.value === 'number' ? 'number' : 'text';
            input.placeholder = a.hint || (a.value === 'number' ? 'number' : 'value');
          }
          if (input) {
            const cur = have.get(a.flag);
            if (cur && cur !== true) input.value = cur;
            act.appendChild(input);
          }
          const b = document.createElement('button');
          const on = have.has(a.flag);
          b.textContent = on ? (input ? 'Update' : 'Remove') : 'Add';
          b.onclick = () => {
            const m = present();
            if (input) {
              const v = String(input.value || '').trim();
              if (!v) { input.focus(); return; }
              if (/\s/.test(v)) { alert('A value cannot have spaces in it.'); return; }
              m.set(a.flag, v);
            } else if (m.has(a.flag)) m.delete(a.flag);
            else m.set(a.flag, true);
            write(m); paint();
          };
          act.appendChild(b);
          if (on && input) {
            const rm = document.createElement('button');
            rm.textContent = 'Remove';
            rm.onclick = () => { const m = present(); m.delete(a.flag); write(m); paint(); };
            act.appendChild(rm);
          }
          row.appendChild(act);
        }
        listEl.appendChild(row);
      }
      if (!listEl.childElementCount) listEl.innerHTML = '<p class="ga-foot">No argument matches.</p>';
    };
    wrap.querySelector('.ga-search').addEventListener('input', paint);
    const close = () => wrap.remove();
    wrap.querySelector('.ga-x').onclick = close;
    wrap.addEventListener('click', (e) => { if (e.target === wrap) close(); });
    document.addEventListener('keydown', function esc(e) { if (e.key === 'Escape') { close(); document.removeEventListener('keydown', esc); } });
    document.body.appendChild(wrap);
    paint();
    wrap.querySelector('.ga-search').focus();
  }

  // The button, beside the box, once the list is in.
  (() => {
    const box = $(ARGS_BOX);
    if (!box) return;
    const b = document.createElement('button');
    b.type = 'button'; b.id = 'game-args-add'; b.className = 'game-btn';
    b.innerHTML = '<i class="material-icons" style="font-size:16px;vertical-align:middle;">playlist_add</i> Add an argument…';
    b.style.marginTop = '8px';
    b.onclick = () => {
      if (window.GAME_ARGS) { picker(); return; }
      const s = document.createElement('script');
      s.src = 'game-args.js';
      s.onload = picker;
      document.head.appendChild(s);
    };
    box.insertAdjacentElement('afterend', b);
  })();

  const css = document.createElement('style');
  css.textContent = `
    #game .game-hint { font-size: 12px; opacity: .75; margin: 6px 0 14px; max-width: 640px; line-height: 1.5; }
    #game .game-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
    #game .game-num { width: 96px; }
    #game .game-text { flex: 1 1 260px; min-width: 0; width: 100%; max-width: 640px; box-sizing: border-box; font-family: inherit; }
    #game textarea.game-text { display: block; resize: vertical; }
    #game .game-label { display: block; margin: 12px 0 6px; font-size: 13px; }
    #game .game-btn { white-space: nowrap; }
    .ga-overlay { position: fixed; inset: 0; z-index: 1000; background: rgba(0,0,0,.5); display: flex; align-items: center; justify-content: center; padding: 16px; box-sizing: border-box; }
    .ga-card { width: min(720px, 100%); max-height: 100%; display: flex; flex-direction: column; background: var(--menu-bg); border: 1px solid var(--border-dark); border-radius: var(--border-radius, 14px); padding: 14px 16px; box-sizing: border-box; box-shadow: 0 12px 40px rgba(0,0,0,.5); }
    .ga-head { display: flex; align-items: center; justify-content: space-between; }
    .ga-head h3 { margin: 0; }
    .ga-x { background: none !important; border: 0 !important; box-shadow: none !important; padding: 4px !important; }
    .ga-search { margin: 10px 0; width: 100%; box-sizing: border-box; }
    .ga-list { overflow-y: auto; flex: 1; min-height: 0; display: flex; flex-direction: column; gap: 6px; padding-right: 4px; }
    .ga-sect { margin: 12px 2px 2px; font-size: 12px; opacity: .7; text-transform: uppercase; letter-spacing: .04em; }
    .ga-row { border: 1px solid var(--border-dark); border-radius: 10px; padding: 8px 10px; }
    .ga-row.ga-on { outline: 2px solid var(--accent-color, #c62828); }
    .ga-row.ga-off { opacity: .6; }
    .ga-top { display: flex; align-items: baseline; justify-content: space-between; gap: 8px; flex-wrap: wrap; }
    .ga-top code { font-size: 13px; }
    .ga-ver { font-size: 11px; opacity: .65; white-space: nowrap; }
    .ga-desc { font-size: 12px; opacity: .85; margin-top: 3px; line-height: 1.45; }
    .ga-act { display: flex; gap: 6px; margin-top: 6px; flex-wrap: wrap; align-items: center; }
    .ga-act input, .ga-act select { flex: 1 1 140px; min-width: 0; }
    .ga-foot { font-size: 11px; opacity: .65; margin: 8px 2px 0; }
  `;
  document.head.appendChild(css);
  wire();
  fill();
})();
