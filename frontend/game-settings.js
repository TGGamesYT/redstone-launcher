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
      box: 'game-game-args', key: 'gameArgs', title: 'Game arguments', list: () => (live && live.game) || window.GAME_ARGS,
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
      box: 'game-jvm-args', key: 'jvmArgs', title: 'Java arguments', list: () => (live && live.jvm) || window.JVM_ARGS,
      label: (a) => a.prefix + (a.value ? `<${a.hint || 'value'}>` : ''),
      // Each token as it is, under the prefix it starts with (if one does).
      read(box) {
        const out = new Map();
        for (const tok of tokens(box)) {
          const a = (KINDS.jvm.list() || []).find(x => x.value ? tok.startsWith(x.prefix) : tok === x.prefix);
          out.set(a ? a.prefix : tok, a && a.value ? tok.slice(a.prefix.length) : true);
        }
        return out;
      },
      write: (m) => [...m].map(([k, v]) => (v === true ? k : `${k}${v}`)).join(' '),
      key0: (a) => a.prefix,
    },
  };
  // ── The list, from the wiki ─────────────────────────────────────────
  // The Minecraft Wiki's "Java Edition client command line arguments", read
  // as it is now (wiki:page: the backend fetches it, keeps it a day, and
  // falls back to the last copy): its tables give every argument, the wiki's
  // own description and, for the removed ones, their versions. game-args.js
  // fills in what the tables do not carry (the choices a value has, when a
  // current argument was added, which ones the launcher sets itself), and is
  // the whole list when the wiki cannot be read at all.
  const WIKI_PAGE = 'Java_Edition_client_command_line_arguments';
  let live = null; // { game, jvm, revid, stale } once read
  function fromWiki(html) {
    const doc = new DOMParser().parseFromString(html, 'text/html');
    const game = [], jvm = [];
    const clean = (el) => {
      const c = el.cloneNode(true);
      c.querySelectorAll('sup, .mw-editsection, style').forEach(n => n.remove());
      return c.textContent.replace(/\u200b/g, '').replace(/\s+/g, ' ').trim();
    };
    for (const table of doc.querySelectorAll('table.wikitable')) {
      // The section it is under: the heading before it (MediaWiki wraps a
      // heading in a div of its own).
      let h = table.previousElementSibling;
      while (h && !/^H[2-4]$/.test(h.tagName) && !(h.classList && h.classList.contains('mw-heading'))) h = h.previousElementSibling;
      const section = h ? (h.querySelector('h2,h3,h4') || h).textContent.trim().toLowerCase() : '';
      const heads = [...table.querySelectorAll('tr:first-child th')].map(th => th.textContent.trim().toLowerCase());
      const col = (name) => heads.indexOf(name);
      const ai = col('argument'), di = col('description'), vi = col('versions');
      if (ai < 0 || di < 0) continue;
      const legacy = section.startsWith('legacy'), wrapper = section.startsWith('launch wrapper');
      for (const tr of table.querySelectorAll('tr')) {
        const td = tr.querySelectorAll('td');
        if (td.length <= Math.max(ai, di)) continue;
        const arg = clean(td[ai]), desc = clean(td[di]);
        const versionsText = vi >= 0 && td[vi] ? clean(td[vi]) : '';
        if (section.startsWith('jvm')) {
          const m = /^(-[^<\s]*)(?:\s*<([^>]*)>)?$/.exec(arg);
          if (!m) continue;
          jvm.push({ prefix: m[1], value: m[2] ? 'text' : undefined, hint: m[2], desc });
        } else if (section.startsWith('game') || legacy || wrapper) {
          const m = /^--(\S+)(?:\s+(\[)?<([^>]*)>\]?)?$/.exec(arg);
          if (!m) continue;
          game.push({ flag: m[1], value: m[3] ? 'text' : undefined, hint: m[3], optional: !!m[2], desc, versionsText, legacy, wrapper });
        }
      }
    }
    // The History table: when each argument was added and removed, and
    // what else changed about it. A release's cell (and a snapshot's) runs
    // down as many rows as it has changes, so both are carried down.
    const history = new Map(); // flag -> { added, removed, notes: [{ v, text }] }
    const hist = doc.querySelector('table[data-description="History"]');
    if (hist) {
      let rel = null, snap = null;
      const label = () => {
        const r = rel && rel.t, s = snap && snap.t;
        if (!r) return s || '';
        if (!s) return r;
        let m;
        if (/^(pre|rc)\d+$/i.test(s)) return `${r}-${s}`;
        if ((m = /^snap(?:shot)?\s*(\d+)$/i.exec(s))) return `${r} snapshot ${m[1]}`;
        return `${r} (${s})`;
      };
      const at = (flag) => { if (!history.has(flag)) history.set(flag, { notes: [] }); return history.get(flag); };
      for (const tr of hist.querySelectorAll('tr')) {
        for (const th of tr.querySelectorAll('th')) {
          const cs = Number(th.getAttribute('colspan') || 1), rs = Number(th.getAttribute('rowspan') || 1);
          const txt = clean(th);
          if (cs >= 8) { rel = snap = null; continue; } // "Java Edition", "Java Edition Beta"...
          if (cs === 4) snap = { t: txt, left: rs };
          else { rel = { t: txt, left: rs }; snap = cs >= 7 ? null : snap; }
        }
        const td = tr.querySelector('td');
        if (td) {
          const v = label();
          // A list in a change is applet parameters turned into arguments
          // ("username to --username"): each of those arguments came then.
          // (Lines after a <br>, or list items.)
          const body = td.cloneNode(true);
          body.querySelectorAll('br').forEach(n => n.replaceWith('\u0001'));
          body.querySelectorAll('li').forEach(n => n.append('\u0001'));
          const lines = clean(body).split('\u0001').map(s => s.trim()).filter(Boolean);
          const prose = [];
          for (const line of lines) {
            const m = /^\S+\s+to\s+--([A-Za-z][\w-]*)\.?$/.exec(line);
            if (m) { const h = at(m[1]); if (!h.added) h.added = v; continue; }
            if (/^\S+\s+merged with\s+--/.test(line)) continue;
            prose.push(line);
          }
          for (const sentence of prose.join(' ').split(/(?<=\.)\s+/)) {
            const flags = [...sentence.matchAll(/--([A-Za-z][\w-]*)/g)].map(m => m[1]);
            if (!flags.length) continue;
            if (/^Added\b/.test(sentence)) {
              // "Added demo as an applet parameter and --demo as a command line argument."
              for (const f of flags) { const h = at(f); if (!h.added) h.added = v; }
            } else if (/^Removed\b/.test(sentence)) {
              for (const f of flags) at(f).removed = v;
            } else {
              for (const f of flags) at(f).notes.push({ v, text: sentence });
            }
          }
        }
        if (rel && --rel.left <= 0) rel = null;
        if (snap && --snap.left <= 0) snap = null;
      }
      for (const a of game) {
        const h = history.get(a.flag);
        if (!h) continue;
        a.added = h.added; a.removed = h.removed; a.notes = h.notes;
        if (h.added || h.removed) a.versionsText = '';
      }
    }
    return { game, jvm, history: history.size };
  }
  // The wiki's entries, with what the built-in list knows added in.
  function merge(wiki, built, keyOf) {
    const out = [], seen = new Set();
    for (const w of wiki) {
      const k = keyOf(w);
      if (seen.has(k)) continue; // the launch wrapper's --version and the rest
      seen.add(k);
      const b = built.find(x => keyOf(x) === k) || {};
      out.push({
        ...b, ...w,
        added: w.added || (w.removed ? undefined : b.added), removed: w.removed || (w.added ? undefined : b.removed),
        versionsText: w.versionsText || b.versionsText,
        value: b.value || w.value, hint: b.hint || w.hint, optional: b.optional ?? w.optional,
        launcher: !!b.launcher, fromWiki: true,
      });
    }
    // Any the page does not have (yet) stay offered.
    for (const b of built) if (!seen.has(keyOf(b))) out.push(b);
    // What the launcher sets goes last, as in the built-in list.
    return [...out.filter(a => !a.launcher), ...out.filter(a => a.launcher)];
  }
  async function loadLive() {
    if (live) return live;
    try {
      const r = await Promise.race([
        ipcRenderer.invoke('wiki:page', { title: WIKI_PAGE }),
        new Promise(res => setTimeout(() => res({ error: 'The wiki took too long' }), 8000)),
      ]);
      if (!r || r.error || !r.html) throw new Error((r && r.error) || 'nothing');
      const w = fromWiki(r.html);
      if (w.game.length < 10) throw new Error('the page could not be read');
      live = {
        game: merge(w.game, window.GAME_ARGS || [], a => a.flag),
        jvm: merge(w.jvm, window.JVM_ARGS || [], a => a.prefix),
        revid: r.revid, fetchedAt: r.fetchedAt, stale: !!r.stale,
      };
    } catch (e) {
      live = { failed: String(e && e.message || e) };
    }
    return live;
  }

  const versions = (a) => {
    if (a.added && a.removed) return `added in ${a.added}, removed in ${a.removed}`;
    if (a.added) return `added in ${a.added}`;
    if (a.removed) return `removed in ${a.removed}`;
    return a.versionsText || '';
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
      <p class="ga-foot"></p>
    </div>`;
    wrap.querySelector('h3').textContent = K.title;
    const foot = wrap.querySelector('.ga-foot');
    const when = live && live.fetchedAt ? new Date(live.fetchedAt).toLocaleDateString() : '';
    foot.innerHTML = live && !live.failed
      ? `From the Minecraft Wiki: <a href="#" class="ga-wiki">Java Edition client command line arguments</a> (CC BY-NC-SA 3.0), revision ${Number(live.revid) || '?'}${live.stale ? `, the copy from ${when}: the wiki could not be reached` : `, read ${when}`}. A version that does not know an argument ignores it.`
      : `The wiki could not be read (${String(live && live.failed || '').replace(/[<>&]/g, '')}), so this is the launcher's own copy of <a href="#" class="ga-wiki">its list</a>. A version that does not know an argument ignores it.`;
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
        for (const n of a.notes || []) {
          const nd = document.createElement('div'); nd.className = 'ga-note';
          nd.textContent = `${n.v}: ${n.text}`;
          row.appendChild(nd);
        }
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
    b.onclick = async () => {
      if (b.disabled) return;
      b.disabled = true;
      try {
        if (!window.GAME_ARGS) {
          await new Promise((res) => {
            const s = document.createElement('script');
            s.src = 'game-args.js'; s.onload = res; s.onerror = res;
            document.head.appendChild(s);
          });
        }
        await loadLive();
        picker(kind);
      } finally { b.disabled = false; }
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
    .ga-note { font-size: 11px; opacity: .7; margin-top: 3px; font-style: italic; }
    .ga-foot a { color: inherit; text-decoration: underline; cursor: pointer; }
  `;
  document.head.appendChild(css);
  wire();
  fill();
})();
