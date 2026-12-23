// Search, sort and filter for a list of installed things -- an instance's or a
// server's mods, resource packs, shader packs, data packs, plugins -- the way
// the mod browser has them for things to install.
//
// It works on the cards already drawn, by what each one says about itself in
// data attributes, so every list keeps drawing its cards its own way:
//
//   data-name      what it is called (searched, and sorted by)
//   data-search    anything else to search (author, file name, description)
//   data-enabled   "1" or "0"
//   data-update    "1" when an update is available
//   data-source    "modrinth", "curseforge", "dev", or "" for a file of its own
//   data-at        when it was added (ms), for "Newest"
//
//   ListFilter.attach({ list, key, before })
//     list    the <ul> (or anything) whose children are the cards
//     key     what to remember the search and filters under while the page
//             is open, so a refresh of the list keeps them
//     before  where the bar goes: inserted before this element (default: the
//             list itself)
//     sortable  false for a list whose order means something (a server's
//             resource packs, top first): searched and filtered, never moved
//   -> { apply() }   call after the list's cards change
(function () {
  if (window.ListFilter) return;
  const STATE = new Map();
  const FILTERS = [
    ['all', 'All'],
    ['on', 'Enabled'],
    ['off', 'Disabled'],
    ['update', 'Updates'],
    ['modrinth', 'Modrinth'],
    ['curseforge', 'CurseForge'],
    ['local', 'Other'],
  ];
  const SORTS = [['name', 'Name'], ['newest', 'Newest'], ['state', 'Enabled first']];

  function style() {
    if (document.getElementById('lf-style')) return;
    const s = document.createElement('style');
    s.id = 'lf-style';
    s.textContent = `
      .lf-bar { position: sticky; top: 0; z-index: 3; display: flex; flex-wrap: wrap; align-items: center; gap: 8px;
        padding: 8px; margin-bottom: 6px; border-radius: var(--border-radius);
        /* The same flat colour the Files tab's list sits on -- never the
           app's background image: painted again in a framed page, that image
           was lined up with the frame rather than the window. */
        background: color-mix(in srgb, var(--very-dark) 72%, transparent);
        -webkit-backdrop-filter: blur(10px); backdrop-filter: blur(10px); }
      .lf-search { position: relative; flex: 1 1 220px; min-width: 160px; }
      .lf-search i { position: absolute; left: 10px; top: 50%; transform: translateY(-50%); font-size: 18px; opacity: 0.7; pointer-events: none; }
      .lf-search input { width: 100%; box-sizing: border-box; height: 34px; margin: 0; padding: 0 30px 0 36px; border-radius: calc(var(--border-radius) * 0.6);
        border: 1px solid var(--border-dark); background: var(--very-dark); color: var(--text-color); font-family: var(--text-font); font-size: 13px; outline: none; }
      .lf-search input:focus { border-color: var(--secondary-color); }
      .lf-search .lf-clear { position: absolute; right: 4px; top: 50%; transform: translateY(-50%); width: 26px; height: 26px; padding: 0; margin: 0; border: 0;
        border-radius: 50%; background: transparent; color: var(--text-color); cursor: pointer; display: none; box-shadow: none; }
      .lf-search .lf-clear.shown { display: inline-flex; align-items: center; justify-content: center; }
      .lf-search .lf-clear i { position: static; transform: none; font-size: 16px; }
      .lf-chips { display: flex; gap: 4px; flex-wrap: wrap; }
      .lf-chip { height: 28px; padding: 0 10px; margin: 0; border-radius: 999px; font-family: var(--text-font); font-size: 12px; cursor: pointer;
        border: 1px solid var(--border-dark); background: color-mix(in srgb, var(--text-color) 6%, transparent); color: var(--text-color); box-shadow: none; }
      .lf-chip:hover { background: var(--menu-hover-bg); }
      .lf-chip.on { background: var(--base-color); border-color: transparent; }
      .lf-chip .n { opacity: 0.7; margin-left: 4px; }
      .lf-sort { height: 30px; margin: 0; padding: 0 8px; border-radius: calc(var(--border-radius) * 0.6); border: 1px solid var(--border-dark);
        background: var(--very-dark); color: var(--text-color); font-family: var(--text-font); font-size: 12px; }
      .lf-count { font-size: 12px; opacity: 0.7; margin-left: auto; white-space: nowrap; }
      .lf-none { padding: 18px; text-align: center; opacity: 0.7; font-size: 13px; list-style: none; }
    `;
    document.head.appendChild(s);
  }

  // The list's cards, including those gathered into a group's box
  // (groups.js); sorting moves them back out, and the groups gather them again.
  const cardsOf = (list) => [...list.children, ...list.querySelectorAll(':scope > li.gp-box > ul.gp-inner > li')]
    .filter(c => !c.classList.contains('lf-none') && !c.classList.contains('gp-box') && c.dataset && c.dataset.name != null);
  const matches = (card, f) => {
    const d = card.dataset;
    switch (f) {
      case 'on': return d.enabled !== '0';
      case 'off': return d.enabled === '0';
      case 'update': return d.update === '1';
      case 'modrinth': return d.source === 'modrinth';
      case 'curseforge': return d.source === 'curseforge';
      case 'local': return !d.source || d.source === 'dev';
      default: return true;
    }
  };

  // `onApply` runs after every sort and filter -- groups.js gathers each
  // group's cards back under its header there.
  function attach({ list, key, before, sortable = true, onApply } = {}) {
    if (!list) return { apply() { } };
    style();
    const st = STATE.get(key) || { q: '', f: 'all', sort: 'name' };
    STATE.set(key, st);
    const bar = document.createElement('div');
    bar.className = 'lf-bar';
    bar.innerHTML = `<div class="lf-search"><i class="material-icons">search</i><input type="text" placeholder="Search" autocomplete="off" spellcheck="false">
      <button type="button" class="lf-clear" title="Clear"><i class="material-icons">close</i></button></div>
      <div class="lf-chips"></div><select class="lf-sort" title="Order"></select><span class="lf-count"></span>`;
    (before || list).parentNode.insertBefore(bar, before || list);
    const input = bar.querySelector('input');
    const clear = bar.querySelector('.lf-clear');
    const chips = bar.querySelector('.lf-chips');
    const sort = bar.querySelector('.lf-sort');
    const count = bar.querySelector('.lf-count');
    input.value = st.q;
    for (const [v, t] of SORTS) { const o = document.createElement('option'); o.value = v; o.textContent = t; sort.appendChild(o); }
    sort.value = st.sort;
    if (!sortable) sort.style.display = 'none';

    let order = null;     // the list's own order, to come back to
    let drawn = false;
    const apply = () => {
      // Where every card is now, so a new order slides into place (flip.js)
      // rather than jumping. Not on the first drawing: nothing moved there.
      const before = drawn && window.Flip ? window.Flip.capture(list) : null;
      drawn = true;
      const cards = cardsOf(list);
      if (!order || cards.some(c => !order.includes(c))) order = cards.slice();
      // Chips only for what this list has: a "CurseForge" chip on a list with
      // nothing from CurseForge filters to nothing.
      chips.innerHTML = '';
      for (const [v, t] of FILTERS) {
        const n = v === 'all' ? cards.length : cards.filter(c => matches(c, v)).length;
        if (v !== 'all' && !n && st.f !== v) continue;
        const b = document.createElement('button');
        b.type = 'button';
        b.className = 'lf-chip' + (st.f === v ? ' on' : '');
        b.innerHTML = `${t}<span class="n">${n}</span>`;
        b.onclick = () => { st.f = v; apply(); };
        chips.appendChild(b);
      }
      const q = st.q.trim().toLowerCase();
      const shown = [];
      for (const c of cards) {
        const hay = `${c.dataset.name || ''} ${c.dataset.search || ''}`.toLowerCase();
        const ok = (!q || hay.includes(q)) && matches(c, st.f);
        c.style.display = ok ? '' : 'none';
        if (ok) shown.push(c);
      }
      // Sorted by moving the cards, which keeps them the same nodes.
      const by = {
        name: (a, b) => (a.dataset.name || '').localeCompare(b.dataset.name || '', undefined, { sensitivity: 'base', numeric: true }),
        newest: (a, b) => (Number(b.dataset.at) || 0) - (Number(a.dataset.at) || 0),
        state: (a, b) => (a.dataset.enabled === '0') - (b.dataset.enabled === '0') || by.name(a, b),
      };
      const sorted = (st.sort === 'name' && !q) ? order.filter(c => cards.includes(c)).sort(by.name) : cards.slice().sort(by[st.sort] || by.name);
      if (sortable) for (const c of sorted) list.appendChild(c);
      let none = list.querySelector(':scope > .lf-none');
      if (cards.length && !shown.length) {
        if (!none) { none = document.createElement('li'); none.className = 'lf-none'; list.appendChild(none); }
        none.textContent = q ? `Nothing here matches "${st.q.trim()}".` : 'Nothing here matches that.';
      } else if (none) none.remove();
      count.textContent = cards.length ? (shown.length === cards.length ? `${cards.length}` : `${shown.length} of ${cards.length}`) : '';
      clear.classList.toggle('shown', !!st.q);
      bar.style.display = cards.length ? '' : 'none';
      if (typeof onApply === 'function') { try { onApply(); } catch { /* the list is still sorted */ } }
      if (before) window.Flip.play(list, before);
    };
    input.addEventListener('input', () => { st.q = input.value; apply(); });
    clear.onclick = () => { st.q = ''; input.value = ''; apply(); input.focus(); };
    sort.onchange = () => { st.sort = sort.value; apply(); };
    apply();
    return { apply, bar };
  }

  window.ListFilter = { attach };
})();
