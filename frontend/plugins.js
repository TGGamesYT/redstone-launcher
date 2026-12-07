// Launcher plugins, as the pages see them: the options a plugin's updaters
// add to an instance's or a server's settings and to the new-instance
// creator's last page. What a plugin is, and what it may do, is in
// backend/plugins.js and docs/plugins.md.
//
// Each updater is stored on the instance (or server) under
// pluginSettings["<plugin id>/<updater id>"]:
//   { enabled, schedule, hours, time, options: { <option id>: value } }
(function () {
  if (window.LauncherPlugins) return;
  const { ipcRenderer } = require('electron');

  let list = [];
  const load = () => ipcRenderer.invoke('plugins:list')
    .then(l => { list = Array.isArray(l) ? l : []; return list; })
    .catch(() => { list = []; return list; });
  const ready = load();
  ipcRenderer.on('plugins-changed', () => { load(); });

  const SCHEDULE_NAMES = {
    launch: 'Each time it starts',
    startup: 'When the launcher opens',
    daily: 'Once a day',
    hours: 'Every few hours',
    time: 'Every day at a set time',
  };

  // Every updater that applies to this kind of thing.
  function updatersFor(kind) {
    const out = [];
    for (const p of list) {
      if (!p.enabled || !p.id) continue;
      for (const u of p.updaters || []) {
        if ((u.targets || []).includes(kind)) out.push({ key: `${p.id}/${u.id}`, plugin: p, u });
      }
    }
    return out;
  }

  function el(tag, cls, text) {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }
  function labelled(label, control, hint) {
    const w = el('div', 'lp-field');
    w.append(el('label', 'k', label), control);
    if (hint) w.appendChild(el('div', 'hint', hint));
    return w;
  }

  function ensureStyle() {
    if (document.getElementById('lp-style')) return;
    const s = document.createElement('style');
    s.id = 'lp-style';
    s.textContent = `
      .lp-card { border:1px solid var(--border-dark); border-radius:var(--border-radius); padding:12px;
        background:color-mix(in srgb, var(--text-color) 5%, transparent); display:flex; flex-direction:column; gap:12px; }
      .lp-card .by { font-size:11px; opacity:.6; }
      .lp-body { display:flex; flex-direction:column; gap:12px; }
      .lp-row { display:flex; gap:10px; flex-wrap:wrap; }
      .lp-row > .lp-field { flex:1 1 180px; min-width:0; }
      .lp-field label.k { display:block; font-size:11px; text-transform:uppercase; letter-spacing:.05em; opacity:.65; margin-bottom:6px; }
      .lp-field input[type=text], .lp-field input[type=number], .lp-field input[type=time], .lp-field select {
        width:100%; box-sizing:border-box; padding:9px 11px; border:1px solid var(--border-dark);
        border-radius:var(--border-radius); background:var(--very-dark); color:var(--text-color);
        font-family:var(--text-font); font-size:13px; }
      .lp-field .hint, .lp-card .hint { font-size:11.5px; opacity:.7; margin-top:4px; line-height:1.5; }
      .lp-check { display:flex; gap:10px; align-items:center; }
      .lp-check button { padding:7px 12px; border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--menu-bg); color:var(--text-color); font-family:var(--text-font); cursor:pointer; }
      .lp-check span { font-size:12px; opacity:.8; }
    `;
    document.head.appendChild(s);
  }

  // One updater's card: on/off, when, and its own options. `store` is the
  // pluginSettings object being edited; `target` ({ kind, id }) offers
  // "Check now" for something that already exists.
  function updaterCard({ key, plugin, u }, store, target) {
    ensureStyle();
    const cfg = store[key] || (store[key] = { enabled: false, schedule: u.defaultSchedule, options: {} });
    cfg.options = cfg.options || {};
    const card = el('div', 'lp-card');
    const sw = el('label', 'ni-switch');
    sw.innerHTML = '<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>';
    sw.querySelector('.t').textContent = u.name;
    sw.querySelector('.d').textContent = u.description || '';
    const cb = sw.querySelector('input');
    cb.checked = !!cfg.enabled;
    card.appendChild(sw);
    card.appendChild(el('div', 'by', `From the plugin “${plugin.name}”${plugin.hosts && plugin.hosts.length ? ' — reads ' + plugin.hosts.join(', ') : ''}`));
    const body = el('div', 'lp-body');
    card.appendChild(body);

    const draw = () => {
      body.innerHTML = '';
      body.style.display = cfg.enabled ? '' : 'none';
      if (!cfg.enabled) return;
      // When.
      const when = el('div', 'lp-row');
      const sched = el('select');
      for (const sId of u.schedules) {
        const o = el('option', null, SCHEDULE_NAMES[sId] || sId);
        o.value = sId;
        sched.appendChild(o);
      }
      if (!u.schedules.includes(cfg.schedule)) cfg.schedule = u.defaultSchedule;
      sched.value = cfg.schedule;
      sched.onchange = () => { cfg.schedule = sched.value; draw(); };
      when.appendChild(labelled('When it checks', sched));
      if (cfg.schedule === 'hours') {
        const h = el('input'); h.type = 'number'; h.min = '1'; h.max = '168';
        h.value = cfg.hours || 6;
        h.oninput = () => { cfg.hours = Math.max(1, parseInt(h.value, 10) || 6); };
        when.appendChild(labelled('Every how many hours', h));
      }
      if (cfg.schedule === 'time') {
        const t = el('input'); t.type = 'time';
        t.value = cfg.time || '06:00';
        cfg.time = t.value;
        t.oninput = () => { cfg.time = t.value; };
        when.appendChild(labelled('At', t));
      }
      body.appendChild(when);
      // Its own options.
      for (const o of u.options || []) {
        const cur = cfg.options[o.id] !== undefined ? cfg.options[o.id] : o.default;
        let control;
        if (o.type === 'toggle') {
          const row = el('label', 'ni-switch');
          row.innerHTML = '<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>';
          row.querySelector('.t').textContent = o.label;
          row.querySelector('.d').textContent = o.hint || '';
          const c = row.querySelector('input');
          c.checked = !!cur;
          c.onchange = () => { cfg.options[o.id] = c.checked; };
          body.appendChild(row);
          continue;
        }
        if (o.type === 'select') {
          control = el('select');
          for (const ch of o.choices || []) { const op = el('option', null, ch.label); op.value = ch.value; control.appendChild(op); }
          if (cur !== undefined) control.value = String(cur);
          control.onchange = () => { cfg.options[o.id] = control.value; };
          if (cfg.options[o.id] === undefined) cfg.options[o.id] = control.value;
        } else {
          control = el('input');
          control.type = o.type === 'number' ? 'number' : 'text';
          if (o.placeholder) control.placeholder = o.placeholder;
          if (cur !== undefined && cur !== null) control.value = String(cur);
          control.oninput = () => { cfg.options[o.id] = o.type === 'number' ? Number(control.value) : control.value; };
        }
        body.appendChild(labelled(o.label, control, o.hint));
      }
      // Try it, on something that exists.
      if (target) {
        const row = el('div', 'lp-check');
        const btn = el('button', null, 'Check now');
        btn.type = 'button';
        const say = el('span');
        btn.onclick = async () => {
          btn.disabled = true;
          say.textContent = 'Checking…';
          const r = await ipcRenderer.invoke('plugins:checkNow', { kind: target.kind, id: target.id, key, cfg }).catch(e => ({ success: false, error: e.message }));
          btn.disabled = false;
          if (!r || !r.success) say.textContent = 'It did not work: ' + ((r && r.error) || 'unknown error');
          else if (!r.changed) say.textContent = 'Nothing to change.';
          else say.textContent = 'Changed: ' + Object.entries(r.changes).map(([k, v]) => `${k} → ${v || 'latest'}`).join(', ');
        };
        row.append(btn, say);
        body.appendChild(row);
        body.appendChild(el('div', 'hint', 'Checking now uses the options as they are here, saved or not, and changes it straight away.'));
      }
    };
    cb.onchange = () => { cfg.enabled = cb.checked; draw(); };
    draw();
    return card;
  }

  // A "Plugins" tab for instance-settings.js, when any plugin has an
  // updater for this kind of thing.
  function settingsTabs(kind, profile, st) {
    const ups = updatersFor(kind);
    if (!ups.length) return [];
    st.plugin = st.plugin || {};
    return [{
      id: 'plugins', label: 'Plugins',
      build: (body) => {
        const f = el('div', 'ni-form');
        for (const x of ups) f.appendChild(updaterCard(x, st.plugin, { kind, id: kind === 'server' ? profile.name : profile.id }));
        f.appendChild(el('div', 'hint', 'Saved with the rest of the settings. A plugin only ever picks the version and loader; the launcher does the rest from its usual sources.'));
        body.appendChild(f);
      },
    }];
  }

  // The same cards on the creator's last page; `store` becomes the new
  // instance's pluginSettings.
  function creatorSection(kind, store) {
    const ups = updatersFor(kind);
    if (!ups.length) return null;
    const wrap = el('div', 'lp-creator');
    const l = el('label', null, 'Plugins');
    wrap.appendChild(l);
    const col = el('div', 'lp-body');
    for (const x of ups) col.appendChild(updaterCard(x, store, null));
    wrap.appendChild(col);
    return wrap;
  }

  window.LauncherPlugins = {
    ready,
    get list() { return list; },
    reload: load,
    updatersFor, settingsTabs, creatorSection,
  };
})();
