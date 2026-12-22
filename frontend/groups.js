// Groups in a list: instances on the instances page, and an instance's mods,
// resource packs, shaders and the rest, each tab its own set.
//
// Select some cards, put them in a group; a group folds up under its header
// and can be hidden. In a content list a group also switches on and off as
// one: the switch on its header sets every member.
//
//   Groups.mount({ list, scope, bar, keyOf, isOn, onToggle })
//     list      the <ul> whose <li> cards are listed (each with data-key)
//     scope     which set of groups ("instances", "content:<id>:<tab>")
//     bar       where the Select button goes
//     isOn      (key) -> whether that member is switched on (content only)
//     onToggle  (keys, on) -> switch them; a group switch appears when given
//   -> { arrange }   arrange() again after the list is sorted or filtered
//
// Kept in the launcher's settings ("listGroups"), by scope.
(function () {
  const { ipcRenderer } = require('electron');
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  let all = null;
  const load = async () => {
    if (all) return all;
    try { all = (await ipcRenderer.invoke('get-setting', 'listGroups')) || {}; } catch { all = {}; }
    if (typeof all !== 'object' || Array.isArray(all)) all = {};
    return all;
  };
  const save = () => ipcRenderer.invoke('set-setting', 'listGroups', all).catch(() => { });
  const newId = () => 'g' + Date.now().toString(36) + Math.random().toString(36).slice(2, 6);

  function style() {
    if (document.getElementById('groups-style')) return;
    const s = document.createElement('style');
    s.id = 'groups-style';
    s.textContent = `
      li.gp-head { list-style:none; display:flex; align-items:center; gap:8px; padding:6px 10px; margin:8px 0 4px;
        border-radius:var(--border-radius); background:rgba(255,255,255,0.06); border:1px solid var(--border-dark);
        cursor:pointer; user-select:none; grid-column:1 / -1; min-height:0; }
      li.gp-head:hover { border-color:var(--base-color); }
      li.gp-head .chev { transition:transform 0.15s ease; font-size:20px; }
      li.gp-head.folded .chev { transform:rotate(-90deg); }
      li.gp-head .nm { font-weight:700; font-size:13px; }
      li.gp-head .n { font-size:11px; opacity:0.7; }
      li.gp-head .sp { flex:1; }
      li.gp-head button { background:none; border:none; box-shadow:none; padding:2px 4px; margin:0; cursor:pointer; color:inherit; opacity:0.8; min-width:0; }
      li.gp-head button:hover { opacity:1; }
      li.gp-head button .material-icons { font-size:18px; vertical-align:middle; }
      li.gp-head.hidden-group { opacity:0.55; }
      li.gp-head .gp-sw { font-size:26px !important; }
      li.gp-member { margin-left:14px; }
      .grid-mode li.gp-member { margin-left:0; }
      li.gp-hidden-note { list-style:none; grid-column:1 / -1; font-size:12px; opacity:0.75; padding:6px 4px; cursor:pointer; }
      li.gp-hidden-note:hover { opacity:1; text-decoration:underline; }
      .gp-select-btn { display:inline-flex; align-items:center; gap:4px; }
      .gp-select-btn.on { background:var(--base-color) !important; }
      ul.gp-selecting li[data-key] { cursor:copy; }
      ul.gp-selecting li[data-key] * { pointer-events:none; }
      li.gp-picked { outline:2px solid var(--base-color); outline-offset:-2px; }
      .gp-actions { position:fixed; left:50%; bottom:22px; transform:translateX(-50%); z-index:6000; display:flex; gap:8px; align-items:center;
        padding:8px 12px; border-radius:calc(var(--border-radius) * 2); background:var(--menu-bg); border:1px solid var(--border-dark);
        box-shadow:0 10px 30px rgba(0,0,0,0.45); font-size:13px; }
      .gp-actions button, .gp-actions select { padding:6px 12px; font-size:12px; margin:0; }
    `;
    document.head.appendChild(s);
  }

  async function mount({ list, scope, bar, isOn, onToggle, label = 'Select' } = {}) {
    if (!list) return { arrange() { } };
    style();
    await load();
    const groups = () => (all[scope] = all[scope] || []);
    let selecting = false;
    const picked = new Set();
    let showHidden = false;

    // ── selecting ──
    const sel = document.createElement('button');
    sel.type = 'button';
    sel.className = 'gp-select-btn';
    sel.title = 'Pick some to put in a group';
    sel.innerHTML = `<i class="material-icons" style="font-size:16px;">checklist</i><span>${esc(label)}</span>`;
    if (bar) bar.appendChild(sel);
    let actions = null;
    const stop = () => {
      selecting = false; picked.clear();
      list.classList.remove('gp-selecting');
      sel.classList.remove('on');
      for (const c of list.querySelectorAll('li.gp-picked')) c.classList.remove('gp-picked');
      if (actions) { actions.remove(); actions = null; }
    };
    const paintActions = () => {
      if (!selecting) return;
      if (!actions) { actions = document.createElement('div'); actions.className = 'gp-actions'; document.body.appendChild(actions); }
      const gs = groups();
      const inSome = [...picked].some(k => gs.some(g => g.members.includes(k)));
      actions.innerHTML = `<span>${picked.size} picked</span>
        <button type="button" data-a="new"${picked.size ? '' : ' disabled'}>New group</button>
        ${gs.length ? `<select data-a="add"${picked.size ? '' : ' disabled'}><option value="">Add to…</option>${gs.map(g => `<option value="${g.id}">${esc(g.name)}</option>`).join('')}</select>` : ''}
        ${inSome ? '<button type="button" data-a="out">Out of its group</button>' : ''}
        <button type="button" data-a="cancel">Done</button>`;
      actions.querySelector('[data-a=cancel]').onclick = stop;
      const nb = actions.querySelector('[data-a=new]');
      nb.onclick = async () => {
        const name = window.uiPrompt ? await window.uiPrompt('Name the group', '', { title: 'New group' }) : prompt('Name the group');
        if (!name || !String(name).trim()) return;
        const keys = [...picked];
        for (const g of groups()) g.members = g.members.filter(k => !keys.includes(k));
        groups().push({ id: newId(), name: String(name).trim(), members: keys, folded: false, hidden: false });
        save(); stop(); arrange();
      };
      const add = actions.querySelector('[data-a=add]');
      if (add) add.onchange = () => {
        const g = groups().find(x => x.id === add.value);
        if (!g) return;
        const keys = [...picked];
        for (const o of groups()) if (o !== g) o.members = o.members.filter(k => !keys.includes(k));
        for (const k of keys) if (!g.members.includes(k)) g.members.push(k);
        save(); stop(); arrange();
      };
      const out = actions.querySelector('[data-a=out]');
      if (out) out.onclick = () => {
        for (const g of groups()) g.members = g.members.filter(k => !picked.has(k));
        all[scope] = groups().filter(g => g.members.length);
        save(); stop(); arrange();
      };
    };
    sel.onclick = () => {
      if (selecting) return stop();
      selecting = true;
      sel.classList.add('on');
      list.classList.add('gp-selecting');
      paintActions();
    };
    // While picking, a click on a card picks it rather than opening it.
    list.addEventListener('click', (e) => {
      if (!selecting) return;
      const card = e.target.closest('li[data-key]');
      if (!card || !list.contains(card)) return;
      e.preventDefault(); e.stopPropagation();
      const k = card.dataset.key;
      if (picked.has(k)) { picked.delete(k); card.classList.remove('gp-picked'); }
      else { picked.add(k); card.classList.add('gp-picked'); }
      paintActions();
    }, true);
    // Leaving the page (the list is gone) takes the bar with it.
    const gone = new MutationObserver(() => { if (!list.isConnected) { stop(); gone.disconnect(); } });
    gone.observe(document.body, { childList: true, subtree: true });

    // ── drawing the groups ──
    function header(g, members) {
      const li = document.createElement('li');
      li.className = 'gp-head' + (g.folded ? ' folded' : '') + (g.hidden ? ' hidden-group' : '');
      li.dataset.group = g.id;
      const keys = members.map(c => c.dataset.key);
      const onCount = onToggle && isOn ? keys.filter(k => isOn(k)).length : 0;
      const sw = onToggle && isOn && keys.length
        ? `<button type="button" data-a="sw" title="${onCount === keys.length ? 'Switch the whole group off' : 'Switch the whole group on'}"><i class="material-icons gp-sw">${onCount === keys.length ? 'toggle_on' : 'toggle_off'}</i></button>` : '';
      li.innerHTML = `<i class="material-icons chev">expand_more</i><span class="nm"></span>
        <span class="n">${members.length}${onToggle && isOn ? ` · ${onCount} on` : ''}</span><span class="sp"></span>${sw}
        <button type="button" data-a="hide" title="${g.hidden ? 'Show this group' : 'Hide this group'}"><i class="material-icons">${g.hidden ? 'visibility' : 'visibility_off'}</i></button>
        <button type="button" data-a="ungroup" title="Ungroup (the cards stay, the group goes)"><i class="material-icons">layers_clear</i></button>`;
      li.querySelector('.nm').textContent = g.name;
      li.title = 'Click to fold; double-click the name to rename';
      li.onclick = (e) => {
        const a = e.target.closest('button[data-a]');
        if (a) {
          e.stopPropagation();
          if (a.dataset.a === 'hide') { g.hidden = !g.hidden; save(); arrange(); }
          else if (a.dataset.a === 'ungroup') { all[scope] = groups().filter(x => x !== g); save(); arrange(); }
          else if (a.dataset.a === 'sw') {
            const turnOn = onCount !== keys.length;
            a.disabled = true;
            Promise.resolve(onToggle(keys.filter(k => isOn(k) !== turnOn), turnOn)).finally(() => { a.disabled = false; });
          }
          return;
        }
        g.folded = !g.folded; save(); arrange();
      };
      li.querySelector('.nm').ondblclick = async (e) => {
        e.stopPropagation();
        const name = window.uiPrompt ? await window.uiPrompt('Rename the group', g.name, { title: 'Rename' }) : prompt('Rename the group', g.name);
        if (name && String(name).trim()) { g.name = String(name).trim(); save(); arrange(); }
      };
      return li;
    }

    function arrange() {
      for (const h of list.querySelectorAll(':scope > li.gp-head, :scope > li.gp-hidden-note')) h.remove();
      const cards = [...list.children].filter(c => c.dataset && c.dataset.key != null && !c.classList.contains('gp-head'));
      for (const c of cards) { c.classList.remove('gp-member'); if (c.dataset.gpHid) { c.style.display = ''; delete c.dataset.gpHid; } }
      const gs = groups();
      const first = cards[0] || null;
      let hiddenN = 0;
      const anchor = document.createComment('gp');
      list.insertBefore(anchor, first);
      for (const g of gs) {
        const members = cards.filter(c => g.members.includes(c.dataset.key));
        if (!members.length) continue;
        // Filtered out by a search: a group with nothing showing says nothing.
        const visible = members.filter(c => c.style.display !== 'none');
        if (!visible.length) continue;
        if (g.hidden && !showHidden) {
          hiddenN++;
          for (const c of members) if (c.style.display !== 'none') { c.style.display = 'none'; c.dataset.gpHid = '1'; }
          continue;
        }
        list.insertBefore(header(g, visible), anchor);
        for (const c of members) {
          list.insertBefore(c, anchor);
          c.classList.add('gp-member');
          if (g.folded && c.style.display !== 'none') { c.style.display = 'none'; c.dataset.gpHid = '1'; }
        }
      }
      anchor.remove();
      if (hiddenN || (showHidden && gs.some(g => g.hidden))) {
        const note = document.createElement('li');
        note.className = 'gp-hidden-note';
        note.textContent = showHidden ? 'Hide the hidden groups again' : `${hiddenN} hidden group${hiddenN === 1 ? '' : 's'} · Show`;
        note.onclick = () => { showHidden = !showHidden; arrange(); };
        list.appendChild(note);
      }
    }
    arrange();
    return { arrange, stop };
  }

  window.Groups = { mount };
})();
