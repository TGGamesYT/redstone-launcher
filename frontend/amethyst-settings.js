// The Game tab of Settings, on a phone: Amethyst's own settings (the game
// runs on Amethyst there), the renderer, and the on-screen controls. What is
// offered comes from Amethyst itself (AmethystSettings.kt reads its settings
// screens), so a new option in Amethyst turns up here without a change.
(() => {
  if (!window.__redstonePhone) return;
  const { ipcRenderer } = require('electron');
  const btn = document.getElementById('game-section-btn');
  const box = document.getElementById('amethyst-settings');
  if (!btn || !box) return;

  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };
  const save = async (it, value) => {
    const r = await ipcRenderer.invoke('amethyst:set', { key: it.key, type: it.type, value });
    if (r && r.error) alert(`Could not save: ${r.error}`);
    else it.value = value;
  };

  function row(it) {
    const r = el('div', 'am-row');
    const text = el('div', 'am-text');
    text.appendChild(el('div', 'am-title', it.title));
    if (it.summary) text.appendChild(el('div', 'am-sub', it.summary));
    r.appendChild(text);
    if (it.type === 'switch') {
      const lab = el('label', 'am-switch');
      const cb = el('input'); cb.type = 'checkbox'; cb.checked = !!it.value;
      cb.onchange = () => save(it, cb.checked);
      lab.appendChild(cb);
      r.appendChild(lab);
      r.onclick = (e) => { if (e.target !== cb && !lab.contains(e.target)) { cb.checked = !cb.checked; cb.onchange(); } };
    } else if (it.type === 'list') {
      const sel = el('select', 'am-select');
      for (const c of it.choices || []) { const o = el('option', '', c.t); o.value = c.v; sel.appendChild(o); }
      sel.value = it.value ?? '';
      sel.onchange = () => save(it, sel.value);
      r.classList.add('am-stack');
      r.appendChild(sel);
    } else if (it.type === 'slider') {
      const wrap = el('div', 'am-slider');
      const rng = el('input'); rng.type = 'range';
      rng.min = it.min; rng.max = it.max; rng.step = it.step || 1; rng.value = it.value;
      const out = el('span', 'am-val', `${it.value}${it.suffix || ''}`);
      rng.oninput = () => { out.textContent = `${rng.value}${it.suffix || ''}`; };
      rng.onchange = () => save(it, Number(rng.value));
      wrap.append(rng, out);
      r.classList.add('am-stack');
      r.appendChild(wrap);
    } else if (it.type === 'text') {
      const inp = el('input', 'am-input'); inp.value = it.value || '';
      inp.onchange = () => save(it, inp.value);
      r.classList.add('am-stack');
      r.appendChild(inp);
    } else if (it.type === 'actions') {
      r.classList.add('am-actions');
      r.innerHTML = '';
      for (const a of it.actions) {
        const b = el('button', 'am-btn');
        b.innerHTML = `<i class="material-icons">${a.icon || 'chevron_right'}</i>`;
        b.append(a.t);
        b.onclick = async () => {
          const res = await ipcRenderer.invoke('amethyst:action', { name: a.id });
          if (res && res.error) alert(res.error);
          else if (a.id === 'importControls' && res && res.path) draw();
        };
        r.appendChild(b);
      }
    }
    return r;
  }

  let drawing = null;
  async function draw() {
    if (drawing) return drawing;
    drawing = (async () => {
      box.innerHTML = '<p class="am-sub" style="margin:24px 4px">Loading Amethyst\'s settings…</p>';
      const res = await ipcRenderer.invoke('amethyst:settings').catch(e => ({ error: String(e) }));
      box.innerHTML = '';
      if (!res || res.error) { box.appendChild(el('p', 'am-sub', `Amethyst's settings could not be read: ${res && res.error}`)); return; }
      for (const g of res.groups || []) {
        box.appendChild(el('h3', 'am-group', g.title));
        const card = el('div', 'am-card');
        for (const it of g.items || []) card.appendChild(row(it));
        box.appendChild(card);
      }
    })().finally(() => { drawing = null; });
    return drawing;
  }

  // Drawn when first opened (and again each time: a layout made in the
  // controls editor is then in the list).
  btn.addEventListener('click', draw);
  if (document.getElementById('game').style.display === 'block') draw();
  new MutationObserver(() => { if (document.getElementById('game').style.display === 'block' && !box.childElementCount) draw(); })
    .observe(document.getElementById('game'), { attributes: true, attributeFilter: ['style'] });

  const css = el('style');
  css.textContent = `
    #amethyst-settings .am-group { margin: 22px 4px 8px; font-size: 14px; opacity: .85; }
    #amethyst-settings .am-card { background: var(--menu-bg); border: 1px solid var(--border-dark); border-radius: var(--border-radius, 12px); overflow: hidden; }
    #amethyst-settings .am-row { display: flex; align-items: center; gap: 12px; padding: 12px 14px; border-top: 1px solid var(--border-dark); }
    #amethyst-settings .am-row:first-child { border-top: 0; }
    #amethyst-settings .am-row.am-stack { flex-direction: column; align-items: stretch; }
    #amethyst-settings .am-text { flex: 1; min-width: 0; }
    #amethyst-settings .am-title { font-size: 14px; }
    #amethyst-settings .am-sub { font-size: 12px; opacity: .7; margin-top: 3px; line-height: 1.4; }
    #amethyst-settings .am-select, #amethyst-settings .am-input { width: 100%; box-sizing: border-box; }
    #amethyst-settings .am-slider { display: flex; align-items: center; gap: 10px; }
    #amethyst-settings .am-slider input { flex: 1; }
    #amethyst-settings .am-val { min-width: 56px; text-align: right; font-size: 13px; }
    #amethyst-settings .am-switch input { width: 20px; height: 20px; margin: 0; }
    #amethyst-settings .am-actions { flex-wrap: wrap; gap: 8px; }
    #amethyst-settings .am-btn { display: inline-flex; align-items: center; gap: 6px; flex: 1 1 auto; justify-content: center; }
    #amethyst-settings .am-btn i { font-size: 18px; }
  `;
  document.head.appendChild(css);
})();
