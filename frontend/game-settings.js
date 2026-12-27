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

  // ── The argument pickers ──────────────────────────────────────────────
  // Every argument there is (game-args.js, from the Minecraft Wiki), what
  // each does and which versions have it; picking one puts it in its box,
  // with its value. One for the game's arguments, one for Java's.
  const tokens = (box) => (box.value.trim() ? box.value.trim().split(/\s+/) : []);
  const KINDS = {
    game: {
      box: 'game-game-args', key: 'gameArgs', title: 'Game arguments', list: () => window.GAME_ARGS,
      label: (a) => `--${a.flag}`,
      // flag -> its value, or true; in the order they are in the box.
      read(box) {
        const t = tokens(box), out = new Map();
        for (let i = 0; i < t.length; i++) {
          if (!t[i].startsWith('--')) continue;
          const v = t[i + 1] && !t[i + 1].startsWith('--') ? t[i + 1] : true;
          out.set(t[i].slice(2), v);
        }
        return out;
      },
      write: (m) => [...m].map(([k, v]) => (v === true ? `--${k}` : `--${k} ${v}`)).join(' '),
      key0: (a) => a.flag,
    },
    jvm: {
      box: 'game-jvm-args', key: 'jvmArgs', title: 'Java arguments', list: () => window.JVM_ARGS,
      label: (a) => a.prefix + (a.value ? `<${a.hint || 'value'}>` : ''),
      // Each token as it is, under the prefix it starts with (if one does).
      read(box) {
        const out = new Map();
        for (const tok of tokens(box)) {
          const a = (window.JVM_ARGS || []).find(x => x.value ? tok.startsWith(x.prefix) : tok === x.prefix);
          out.set(a ? a.prefix : tok, a && a.value ? tok.slice(a.prefix.length) : true);
        }
        return out;
      },
      write: (m) => [...m].map(([k, v]) => (v === true ? k : `${k}${v}`)).join(' '),
      key0: (a) => a.prefix,
    },
  };
  const versions = (a) => {
    if (!a.added) return '';
    return a.removed ? `${a.added} to before ${a.removed}` : `added in ${a.added}`;
  };

  function picker(kind) {
    const K = KINDS[kind], box = $(K.box);
    const save1 = () => save({ [K.key]: box.value.trim() });
    const wrap = document.createElement('div');
    wrap.className = 'ga-overlay';
    wrap.innerHTML = `<div class="ga-card" role="dialog">
      <div class="ga-head"><h3></h3><button class="ga-x" title="Close"><i class="material-icons">close</i></button></div>
      <input class="ga-search" type="search" placeholder="Search">
      <div class="ga-list"></div>
      <p class="ga-foot">From the Minecraft Wiki's <a href="#" class="ga-wiki">Java Edition client command line arguments</a> (CC BY-NC-SA 3.0), in our words. A version that does not know an argument ignores it.</p>
    </div>`;
    wrap.querySelector('h3').textContent = K.title;
    wrap.querySelector('.ga-wiki').onclick = (e) => { e.preventDefault(); try { require('electron').shell.openExternal(window.WIKI_ARGS_URL); } catch { /* no browser */ } };
    const listEl = wrap.querySelector('.ga-list');
    const paint = () => {
      const q = wrap.querySelector('.ga-search').value.trim().toLowerCase();
      const have = K.read(box);
      listEl.innerHTML = '';
      let inLauncher = false;
      for (const a of K.list() || []) {
        const id = K.key0(a);
        if (q && !(`${id} ${a.desc}`.toLowerCase().includes(q))) continue;
        if (a.launcher && !inLauncher) {
          inLauncher = true;
          const h = document.createElement('div'); h.className = 'ga-sect'; h.textContent = 'Set by the launcher'; listEl.appendChild(h);
        }
        const on = have.has(id);
        const row = document.createElement('div');
        row.className = 'ga-row' + (a.launcher ? ' ga-off' : '') + (on ? ' ga-on' : '');
        const top = document.createElement('div'); top.className = 'ga-top';
        const name = document.createElement('code'); name.textContent = K.label(a);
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
            input.placeholder = a.hint || 'value';
          }
          if (input) {
            const cur = have.get(id);
            if (cur && cur !== true) input.value = cur;
            act.appendChild(input);
          }
          const b = document.createElement('button');
          b.textContent = on ? (input ? 'Update' : 'Remove') : 'Add';
          b.onclick = () => {
            const m = K.read(box);
            if (input) {
              const v = String(input.value || '').trim();
              if (!v && !a.optional) { input.focus(); return; }
              if (/\s/.test(v)) { alert('A value cannot have spaces in it.'); return; }
              m.set(id, v || true);
            } else if (m.has(id)) m.delete(id);
            else m.set(id, true);
            box.value = K.write(m); save1(); paint();
          };
          act.appendChild(b);
          if (on && input) {
            const rm = document.createElement('button');
            rm.textContent = 'Remove';
            rm.onclick = () => { const m = K.read(box); m.delete(id); box.value = K.write(m); save1(); paint(); };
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
  }

  // A button under each box; the list is loaded the first time one is used.
  for (const kind of Object.keys(KINDS)) {
    const box = $(KINDS[kind].box);
    if (!box) continue;
    const b = document.createElement('button');
    b.type = 'button'; b.className = 'game-btn game-args-add'; b.id = `game-args-add-${kind}`;
    b.innerHTML = '<i class="material-icons" style="font-size:16px;vertical-align:middle;">playlist_add</i> Add an argument…';
    b.style.marginTop = '8px';
    b.onclick = () => {
      if (window.GAME_ARGS) { picker(kind); return; }
      const s = document.createElement('script');
      s.src = 'game-args.js';
      s.onload = () => picker(kind);
      document.head.appendChild(s);
    };
    box.insertAdjacentElement('afterend', b);
  }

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
    .ga-foot a { color: inherit; text-decoration: underline; cursor: pointer; }
  `;
  document.head.appendChild(css);
  wire();
  fill();
})();
