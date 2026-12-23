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
      /* A group is one box the width of the list, its header on top and its
         cards inside, in the list's own layout: in grid view the tiles sit in
         a grid of their own inside the frame. */
      li.gp-box { list-style:none; grid-column:1 / -1; justify-self:stretch; align-self:start; width:100%; box-sizing:border-box;
        margin:6px 0; padding:0; border:2px solid var(--base-color); border-radius:calc(var(--border-radius) * 1.5);
        background:color-mix(in srgb, var(--base-color) 12%, transparent); }
      li.gp-box.hidden-group { opacity:0.55; border-style:dashed; }
      /* All the space under the header is the inner list's own padding, none
         of it the box's: folding animates the list's height AND its padding
         to nothing (Flip.height), so nothing is left to vanish afterwards. */
      li.gp-box > ul.gp-inner { list-style:none; margin:0; padding:6px 8px 6px; }
      /* !important: the grid view's own rule for the tiles below names the
         list by id, which outranks this and kept a folded group open. */
      li.gp-box.folded > ul.gp-inner { display:none !important; }
      #profiles-list.grid-mode li.gp-box > ul.gp-inner { display:grid; grid-template-columns:repeat(auto-fill, minmax(180px, 1fr));
        justify-items:center; align-items:start; grid-auto-rows:min-content; gap:16px; padding:10px 8px 10px; }
      @media (max-width: 800px) { #profiles-list.grid-mode li.gp-box > ul.gp-inner { grid-template-columns:repeat(auto-fill, minmax(150px, 1fr)); } }
      .gp-head { display:flex; align-items:center; gap:8px; padding:6px 12px; cursor:pointer; user-select:none;
        background:color-mix(in srgb, var(--base-color) 30%, transparent); border-radius:calc(var(--border-radius) * 1.5) calc(var(--border-radius) * 1.5) 0 0; }
      li.gp-box.folded .gp-head { border-radius:calc(var(--border-radius) * 1.5); }
      li.gp-box.folded { padding-bottom:0; }
      .gp-head .chev { transition:transform 0.15s ease; font-size:20px; }
      li.gp-box.folded .gp-head .chev { transform:rotate(-90deg); }
      .gp-head .nm { font-weight:700; font-size:13px; cursor:text; border-radius:3px; padding:0 2px; }
      .gp-head .nm:hover { background:rgba(255,255,255,0.12); }
      .gp-head .n { font-size:11px; opacity:0.8; }
      .gp-head .sp { flex:1; }
      .gp-head button { background:none !important; border:none !important; box-shadow:none !important; padding:2px 4px; margin:0; cursor:pointer; color:inherit; opacity:0.85; min-width:0; width:auto; height:auto; }
      .gp-head button:hover { opacity:1; }
      .gp-head button .material-icons { font-size:18px; vertical-align:middle; }
      .gp-head .gp-sw { font-size:28px !important; }
      /* Hidden groups: a bar at the top of the list, one chip each, its eye
         bringing that group back. */
      li.gp-hidden-note { list-style:none; grid-column:1 / -1; justify-self:stretch; display:flex; flex-wrap:wrap; align-items:center; gap:6px;
        padding:6px 10px; margin:4px 0; font-size:12px; border:1px dashed var(--border-dark); border-radius:calc(var(--border-radius) * 1.5); }
      li.gp-hidden-note .lbl { opacity:0.75; margin-right:2px; }
      li.gp-hidden-note button { display:inline-flex; align-items:center; gap:4px; padding:3px 8px; margin:0; font-size:12px; width:auto; height:auto; }
      li.gp-hidden-note button .material-icons { font-size:15px; }
      .gp-select-btn { display:inline-flex; align-items:center; gap:4px; }
      .gp-select-btn.on { background:var(--base-color) !important; }
      /* Picking: every card shows a round box in its corner, filled and
         ticked when picked; the picked ones are lit, the others dimmed. */
      .gp-selecting li[data-key] { cursor:pointer; position:relative; transition:opacity 0.12s ease; }
      .gp-selecting li[data-key] * { pointer-events:none; }
      .gp-selecting li[data-key]:not(.gp-picked) { opacity:0.7; }
      .gp-selecting li[data-key]:hover { opacity:1; }
      .gp-selecting li[data-key]::after { content:''; position:absolute; top:8px; right:8px; width:22px; height:22px; box-sizing:border-box;
        border-radius:50%; border:2px solid var(--text-color); background:rgba(0,0,0,0.35); z-index:2;
        font-family:'Material Icons'; font-size:16px; line-height:18px; text-align:center; color:var(--text-color); }
      .gp-selecting li.gp-picked { opacity:1; border-color:var(--text-color) !important;
        box-shadow:0 0 0 2px var(--text-color), 0 0 18px color-mix(in srgb, var(--base-color) 70%, transparent) !important;
        background:color-mix(in srgb, var(--base-color) 45%, var(--menu-bg)) !important; }
      .gp-selecting li.gp-picked::after { content:'check'; background:var(--base-color); border-color:var(--text-color); }
      .gp-actions { position:fixed; left:50%; bottom:22px; transform:translateX(-50%); z-index:6000; display:flex; gap:8px; align-items:center;
        padding:8px 12px; border-radius:calc(var(--border-radius) * 2); background:var(--menu-bg); border:1px solid var(--border-dark);
        box-shadow:0 10px 30px rgba(0,0,0,0.45); font-size:13px; }
      .gp-actions button, .gp-actions select { padding:6px 12px; font-size:12px; margin:0; }
      .gp-actions .gp-done { background:var(--base-color) !important; font-weight:700; }
      /* While picking, room under the list for the bar of actions floating
         over the bottom of the window: the last cards could not be scrolled
         out from under it to be picked. */
      .gp-selecting { padding-bottom:96px !important; }
      .gp-head .nm.editing { outline:1px solid var(--text-color); outline-offset:2px; border-radius:3px; padding:0 4px; cursor:text; background:rgba(0,0,0,0.25); }
      li.gp-box.folding > ul.gp-inner { overflow:hidden; }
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
      actions.innerHTML = `<span>${picked.size ? `${picked.size} picked` : 'Pick some'}</span>
        ${gs.length ? `<select data-a="add"${picked.size ? '' : ' disabled'}><option value="">Add to a group…</option>${gs.map(g => `<option value="${g.id}">${esc(g.name)}</option>`).join('')}</select>` : ''}
        ${inSome ? '<button type="button" data-a="out">Out of its group</button>' : ''}
        <button type="button" data-a="cancel">Cancel</button>
        <button type="button" data-a="done" class="gp-done"${picked.size ? '' : ' disabled'} title="Put them in a new group">Done</button>`;
      actions.querySelector('[data-a=cancel]').onclick = stop;
      // Done makes the group. It is named for you -- "Group 2" -- and the name
      // is ready to type over straight away, or to leave as it is.
      actions.querySelector('[data-a=done]').onclick = () => {
        if (!picked.size) return stop();
        const keys = [...picked];
        for (const g of groups()) g.members = g.members.filter(k => !keys.includes(k));
        all[scope] = groups().filter(g => g.members.length);
        const taken = new Set(groups().map(g => g.name));
        let n = 1; while (taken.has(`Group ${n}`)) n++;
        const g = { id: newId(), name: `Group ${n}`, members: keys, folded: false, hidden: false };
        groups().push(g);
        save(); stop(); animated();
        const nm = list.querySelector(`li.gp-box[data-group="${g.id}"] .gp-head .nm`);
        if (nm) renameInline(g, nm);
      };
      const add = actions.querySelector('[data-a=add]');
      if (add) add.onchange = () => {
        const g = groups().find(x => x.id === add.value);
        if (!g) return;
        const keys = [...picked];
        for (const o of groups()) if (o !== g) o.members = o.members.filter(k => !keys.includes(k));
        for (const k of keys) if (!g.members.includes(k)) g.members.push(k);
        all[scope] = groups().filter(x => x.members.length);
        save(); stop(); animated();
      };
      const out = actions.querySelector('[data-a=out]');
      if (out) out.onclick = () => {
        for (const g of groups()) g.members = g.members.filter(k => !picked.has(k));
        all[scope] = groups().filter(g => g.members.length);
        save(); stop(); animated();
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
      const li = document.createElement('div');
      li.className = 'gp-head';
      const keys = members.map(c => c.dataset.key);
      const onCount = onToggle && isOn ? keys.filter(k => isOn(k)).length : 0;
      const sw = onToggle && isOn && keys.length
        ? `<button type="button" data-a="sw" title="${onCount === keys.length ? 'Switch the whole group off' : 'Switch the whole group on'}"><i class="material-icons gp-sw">${onCount === keys.length ? 'toggle_on' : 'toggle_off'}</i></button>` : '';
      li.innerHTML = `<i class="material-icons chev" title="Fold">expand_more</i><span class="nm"></span>
        <span class="n">${members.length}${onToggle && isOn ? ` · ${onCount} on` : ''}</span><span class="sp"></span>${sw}
        <button type="button" data-a="hide" title="${g.hidden ? 'Show this group' : 'Hide this group: it and its cards leave the list, and wait in the Hidden groups bar at the top to be brought back'}"><i class="material-icons">${g.hidden ? 'visibility' : 'visibility_off'}</i></button>
        <button type="button" data-a="ungroup" title="Ungroup (the cards stay, the group goes)"><i class="material-icons">layers_clear</i></button>`;
      li.querySelector('.nm').textContent = g.name;
      li.title = 'Click to fold; click the name to rename';
      li.onclick = (e) => {
        const a = e.target.closest('button[data-a]');
        if (a) {
          e.stopPropagation();
          const box = li.closest('li.gp-box');
          if (a.dataset.a === 'hide') {
            // Out of the list, into the Hidden groups bar.
            fadeOut(box).then(() => { g.hidden = true; save(); animated(); });
          } else if (a.dataset.a === 'ungroup') {
            // The frame goes, the cards stay where they are.
            const head = box && box.querySelector('.gp-head');
            fadeOut(head).then(() => { all[scope] = groups().filter(x => x !== g); save(); animated(); });
          }
          else if (a.dataset.a === 'sw') {
            const turnOn = onCount !== keys.length;
            a.disabled = true;
            Promise.resolve(onToggle(keys.filter(k => isOn(k) !== turnOn), turnOn)).finally(() => { a.disabled = false; });
          }
          return;
        }
        if (li.querySelector('.nm[contenteditable="true"]')) return;
        // The name renames: a click on it folded the group, so the first
        // click of a double-click had already dropped it up or down before
        // the rename could start. The rest of the header folds.
        if (e.target.closest('.nm')) { e.stopPropagation(); renameInline(g, e.target.closest('.nm')); return; }
        fold(g, li.closest('li.gp-box'));
      };
      return li;
    }

    // ── moving ──
    // Every change to the groups slides the cards to their new places (see
    // flip.js): a new group gathering its cards, an ungrouped one letting
    // them go, a hidden one leaving and a shown one coming back.
    const F = () => window.Flip;
    function animated() {
      const before = F() ? F().capture(list) : null;
      arrange();
      if (before) F().play(list, before);
    }
    const fadeOut = (el) => (F() && el ? F().out(el) : Promise.resolve());
    // Folding slides the cards shut; unfolding slides them open.
    //
    // A click while it is moving turns it round from wherever it has got to,
    // as changing your mind would. Each click used to start a fold or an
    // unfold of its own over the one already running -- the group is only
    // marked folded once its slide ends -- so clicking a few times quickly
    // left several fighting over it and the cards all over the place.
    const moving = new Map();          // group id -> { anim, closing }
    async function fold(g, box) {
      const m = moving.get(g.id);
      if (m) { m.anim.reverse(); m.closing = !m.closing; return; }
      const inner = box && box.querySelector(':scope > ul.gp-inner');
      if (!g.folded) {
        if (F() && inner) {
          box.classList.add('folding');
          const p = F().height(inner, false);
          const st = { anim: p.animation, closing: true };
          if (st.anim) moving.set(g.id, st);
          await p;
          moving.delete(g.id);
          // Turned round on the way: it is back open, and stays so.
          if (!st.closing) { if (st.anim) st.anim.cancel(); box.classList.remove('folding'); return; }
        }
        g.folded = true; save(); animated();
      } else {
        g.folded = false; save();
        const before = F() ? F().capture(list) : null;
        arrange();
        const now = list.querySelector(`li.gp-box[data-group="${g.id}"] > ul.gp-inner`);
        // The slide open starts first: the cards below are measured for their
        // own slide with the group still at nothing, which is where they are.
        const p = F() && now ? F().height(now, true) : null;
        if (before) F().play(list, before, { appear: false });
        if (p) {
          const st = { anim: p.animation, closing: false };
          if (st.anim) moving.set(g.id, st);
          await p;
          moving.delete(g.id);
          // Turned round on the way: it has slid shut again, so it is folded.
          if (st.closing) { g.folded = true; save(); animated(); }
          else if (st.anim) st.anim.cancel();
        }
      }
    }
    // Typing a name over the old one, in the header itself: Enter or
    // clicking away keeps it, Escape puts it back.
    function renameInline(g, nm) {
      nm.contentEditable = 'true';
      nm.classList.add('editing');
      nm.focus();
      try { const r = document.createRange(); r.selectNodeContents(nm); const s = getSelection(); s.removeAllRanges(); s.addRange(r); } catch { }
      let done = false;
      const finish = (keep) => {
        if (done) return; done = true;
        nm.contentEditable = 'false';
        nm.classList.remove('editing');
        const t = nm.textContent.trim();
        if (keep && t) { g.name = t; save(); }
        nm.textContent = g.name;
      };
      nm.onkeydown = (e) => {
        e.stopPropagation();
        if (e.key === 'Enter') { e.preventDefault(); finish(true); nm.blur(); }
        else if (e.key === 'Escape') { e.preventDefault(); finish(false); nm.blur(); }
      };
      nm.onclick = (e) => { if (nm.isContentEditable) e.stopPropagation(); };
      nm.onblur = () => finish(true);
    }

    // The cards are the list's own children between arrangements (the
    // list's sorting and filtering works on them there); each arrangement
    // takes them out of the boxes, then builds the boxes again around them.
    function arrange() {
      for (const box of [...list.querySelectorAll(':scope > li.gp-box')]) {
        for (const c of [...box.querySelectorAll(':scope > ul.gp-inner > li')]) list.insertBefore(c, box);
        box.remove();
      }
      for (const h of list.querySelectorAll(':scope > li.gp-hidden-note')) h.remove();
      const cards = [...list.children].filter(c => c.dataset && c.dataset.key != null);
      for (const c of cards) { if (c.dataset.gpHid) { c.style.display = ''; delete c.dataset.gpHid; } }
      const gs = groups();
      const anchor = document.createComment('gp');
      list.insertBefore(anchor, cards[0] || null);
      const hidden = [];
      for (const g of gs) {
        const members = cards.filter(c => g.members.includes(c.dataset.key));
        if (!members.length) continue;
        // Filtered out by a search: a group with nothing showing says nothing.
        const visible = members.filter(c => c.style.display !== 'none');
        if (!visible.length) continue;
        if (g.hidden) {
          hidden.push([g, visible.length]);
          for (const c of visible) { c.style.display = 'none'; c.dataset.gpHid = '1'; }
          continue;
        }
        const box = document.createElement('li');
        box.className = 'gp-box' + (g.folded ? ' folded' : '');
        box.dataset.group = g.id;
        box.appendChild(header(g, visible));
        const inner = document.createElement('ul');
        inner.className = 'gp-inner';
        for (const c of members) inner.appendChild(c);
        box.appendChild(inner);
        list.insertBefore(box, anchor);
      }
      anchor.remove();
      if (hidden.length) {
        const bar = document.createElement('li');
        bar.className = 'gp-hidden-note';
        bar.innerHTML = '<span class="lbl">Hidden groups:</span>';
        for (const [g, n] of hidden) {
          const b = document.createElement('button');
          b.type = 'button';
          b.title = 'Show this group again';
          b.innerHTML = `<i class="material-icons">visibility</i><span></span>`;
          b.querySelector('span').textContent = `${g.name} (${n})`;
          b.onclick = () => { g.hidden = false; save(); animated(); };
          bar.appendChild(b);
        }
        list.insertBefore(bar, list.firstChild);
      }
    }
    arrange();
    return { arrange, animated, stop };
  }

  window.Groups = { mount };
})();
