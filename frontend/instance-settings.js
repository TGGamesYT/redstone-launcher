// Instance and server settings, in the new-instance creator's own look.
//
// The settings used to be the old creator's form with a different title on
// it. This is the creator's last page instead -- the icon, the name, what it
// runs as chips that open the same version and loader pages -- with every
// option the old form had on tabs beside it:
//
//   General       name, icon, Minecraft version, loader (or server kind),
//                 loader version, the jar for a server that runs its own, keeping it on
//                 the newest version (instances)
//   Java          JVM arguments, and memory for an instance
//   ...           whatever the page adds (shared config, dev mods, modpack
//                 updates) and whatever launcher plugins add
//
//   InstanceSettings.open({
//     kind: 'instance' | 'server',
//     profile,                     // as stored
//     tab,                         // which tab to open on
//     defaults: { ramMin, ramMax },// the global memory, for the placeholders
//     extraTabs: [{ id, label, build(body, st) }],
//     onSave: async (st) => ({ error }) | undefined,
//   })
//
// `st` is the edited copy: { name, icon, version, loader, loaderVersion,
// follow, launchArgs, ramMin, ramMax, jar, jarName, plugin }. Nothing is
// written until Save, and the page that opened it does the writing.
(function () {
  if (window.InstanceSettings) return;
  const { ipcRenderer } = require('electron');

  const META = {
    fabric: 'https://meta.fabricmc.net/v2/versions/loader',
    quilt: 'https://meta.quiltmc.org/v3/versions/loader',
  };
  // The loader's own versions, newest first; null when it has none to pick.
  async function loaderVersions(loader, gameVersion, server) {
    try {
      if (META[loader]) {
        const list = await (await fetch(META[loader])).json();
        return (Array.isArray(list) ? list : []).map(v => v.version).filter(Boolean);
      }
      // Forge and NeoForge builds come from Maven metadata the main process
      // sorts; a server picks its own build of those.
      if (!server && (loader === 'forge' || loader === 'neoforge')) {
        const r = await ipcRenderer.invoke('loader:versions', { loader, gameVersion });
        return (r && r.versions) || [];
      }
    } catch { /* offered as "Latest" alone */ }
    return null;
  }

  const isRelease = (v) => /^\d+\.\d+(\.\d+)?$/.test(String(v || ''));

  function ensureStyle() {
    if (document.getElementById('ni-set-style')) return;
    const s = document.createElement('style');
    s.id = 'ni-set-style';
    s.textContent = `
      .ni-set { display:flex; flex-direction:column; flex:1; min-height:0; overflow:hidden; }
      .ni-set > .ni-set-tabs { flex:0 0 auto; margin-bottom:14px; }
      .ni-set > .ni-set-body { flex:1; min-height:0; overflow-y:auto; display:flex; flex-direction:column; }
      .ni-set .ni-fin { align-items:flex-start; }
      .ni-set .ni-fin .pic { justify-content:flex-start; flex:0 1 34%; }
      .ni-set .ni-fin .pic .shot { width:min(100%, 260px); aspect-ratio:1; height:auto; }
      .ni-set .ni-form { display:flex; flex-direction:column; gap:18px; max-width:720px; width:100%;
        margin:0 auto; padding:4px 2px; }
      .ni-set label.k { display:block; font-size:11px; text-transform:uppercase; letter-spacing:0.05em;
        opacity:0.65; margin-bottom:6px; }
      .ni-set input[type=text], .ni-set input[type=number], .ni-set select {
        width:100%; box-sizing:border-box; padding:11px 13px; margin:0;
        border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--very-dark); color:var(--text-color); font-family:var(--text-font); font-size:14px; }
      .ni-set .ni-fin input[type=text].name { font-size:17px; padding:13px 14px; }
      .ni-set .pair { display:flex; gap:12px; }
      .ni-set .pair > div { flex:1; min-width:0; }
      .ni-set .hint { font-size:11.5px; opacity:0.7; margin-top:5px; line-height:1.5; }
      .ni-set .ni-switch { margin:0; }
      .ni-set .jar { display:flex; gap:10px; align-items:center; }
      .ni-set .jar span { font-size:12px; opacity:0.8; min-width:0; overflow:hidden; text-overflow:ellipsis; white-space:nowrap; }
      .ni-set button.plain { padding:9px 14px; border:1px solid var(--border-dark); border-radius:var(--border-radius);
        background:var(--menu-bg); color:var(--text-color); font-family:var(--text-font); cursor:pointer; }
      .ni-set button.plain:hover { border-color:var(--base-color); }
      .ni-set .ni-empty { text-align:center; }
    `;
    document.head.appendChild(s);
  }

  // A labelled field.
  function field(label, el, hint) {
    const w = document.createElement('div');
    const l = document.createElement('label');
    l.className = 'k';
    l.textContent = label;
    w.append(l, el);
    if (hint) { const h = document.createElement('div'); h.className = 'hint'; h.textContent = hint; w.appendChild(h); }
    return w;
  }
  // The creator's on/off row.
  function toggle(title, desc, checked, onChange) {
    const row = document.createElement('label');
    row.className = 'ni-switch';
    row.innerHTML = '<input type="checkbox"><span class="ni-sw-body"><span class="t"></span><span class="d"></span></span>';
    row.querySelector('.t').textContent = title;
    row.querySelector('.d').textContent = desc || '';
    const cb = row.querySelector('input');
    cb.checked = !!checked;
    cb.onchange = () => onChange(cb.checked);
    return row;
  }

  function stateFrom(pr, server) {
    return {
      name: pr.name || '',
      icon: pr.icon || null,
      version: pr.version || '',
      loader: (server ? pr.type : pr.loader) || 'vanilla',
      loaderVersion: pr.loaderVersion || '',
      follow: !!(pr.autoUpdateVersion ?? pr.alwaysUpdate),
      launchArgs: pr.launchArgs || '',
      ramMin: pr.ramMin || '',
      ramMax: pr.ramMax || '',
      jar: null,
      jarName: pr.customJar || null,
      plugin: JSON.parse(JSON.stringify(pr.pluginSettings || {})),
      keepProject: !!pr.keepProjectUpdated,
    };
  }

  function open(opts) {
    const N = window.NewInstance;
    if (!N || !N._parts) return false;
    const P = N._parts;
    P.ensureStyle();
    ensureStyle();
    const server = opts.kind === 'server';
    const pr = opts.profile || {};
    const st = opts.state || stateFrom(pr, server);
    // Version and loader are picked on the creator's own pages, which then
    // come back here with everything else as it was.
    const reopen = (tab) => open({ ...opts, state: st, tab });

    const { card, list, close } = P.shell(server ? 'Server settings' : 'Instance settings', pr.name || '', { wide: true });
    list.className = 'ni-set';

    // The launcher's own tab strip (tabstrip.js slides its highlight), not a
    // look of its own; each tab's contents fade in like an instance's tabs.
    const tabs = document.createElement('div');
    tabs.className = 'tabstrip ni-set-tabs';
    const body = document.createElement('div');
    body.className = 'ni-set-body';
    list.append(tabs, body);

    const TABS = [
      { id: 'general', label: 'General', build: buildGeneral },
      { id: 'java', label: 'Java', build: buildJava },
      ...(opts.extraTabs || []),
    ];
    // Options launcher plugins add for this kind of thing.
    try {
      if (window.LauncherPlugins && window.LauncherPlugins.settingsTabs) {
        TABS.push(...window.LauncherPlugins.settingsTabs(server ? 'server' : 'instance', pr, st));
      }
    } catch { /* a broken plugin does not take the settings with it */ }

    let current = null;
    const show = (id) => {
      const t = TABS.find(x => x.id === id) || TABS[0];
      current = t.id;
      tabs.querySelectorAll('button').forEach(b => b.classList.toggle('active', b.dataset.id === t.id));
      body.innerHTML = '';
      t.build(body, st);
      body.classList.remove('tab-fade-in');
      void body.offsetWidth;   // restart it
      body.classList.add('tab-fade-in');
    };
    for (const t of TABS) {
      const b = document.createElement('button');
      b.type = 'button';
      b.dataset.id = t.id;
      b.textContent = t.label;
      b.onclick = () => show(t.id);
      tabs.appendChild(b);
    }

    function buildGeneral(el) {
      const wrap = document.createElement('div');
      wrap.className = 'ni-fin';
      el.appendChild(wrap);

      // ── the icon ──
      const pic = document.createElement('div');
      pic.className = 'pic';
      const shot = document.createElement('div');
      shot.className = 'shot';
      const img = document.createElement('img');
      img.alt = '';
      shot.appendChild(img);
      const pickIcon = document.createElement('button');
      pickIcon.type = 'button';
      pickIcon.textContent = 'Change icon…';
      pic.append(shot, pickIcon);
      const showIcon = () => {
        if (st.icon) { img.src = st.icon; return; }
        img.src = window.DEFAULT_ICON || 'assets/icons/Redstone_Ore_JE4_BE3.png';
        // None of its own: what it is drawn as, its version's render.
        if (window.VersionIcon && st.version) {
          window.VersionIcon.get(st.version, server ? undefined : pr.id).then(u => { if (u && !st.icon) img.src = u; }).catch(() => { });
        }
      };
      showIcon();
      pickIcon.onclick = () => {
        if (!window.IconPicker) return;
        // Which instance or server: without it the picker had nothing of
        // its own to offer -- no mods, no packs, and none of a project's
        // blocks and items, only the game's.
        window.IconPicker.open({
          version: st.version,
          ...(server ? { serverName: pr.name } : { instanceId: pr.id }),
          currentIcon: st.icon || undefined,
          onPick: (d) => { st.icon = d; showIcon(); },
        });
      };

      // ── the fields ──
      const fields = document.createElement('div');
      fields.className = 'fields';
      const name = document.createElement('input');
      name.type = 'text';
      name.className = 'name';
      name.value = st.name;
      name.placeholder = pr.name || '';
      name.oninput = () => { st.name = name.value; };
      fields.appendChild(field('Name', name));

      const chips = document.createElement('div');
      chips.className = 'ni-chips';
      const chip = (kind, value, art, onClick) => {
        const c = document.createElement('div');
        c.className = 'ni-chip';
        if (art) { const i = document.createElement('img'); i.src = art; c.appendChild(i); }
        const t = document.createElement('div');
        const k = document.createElement('div'); k.className = 'k'; k.textContent = kind;
        const v = document.createElement('div'); v.className = 'v'; v.textContent = value;
        t.append(k, v);
        c.appendChild(t);
        c.title = 'Pick a different one';
        c.onclick = onClick;
        chips.appendChild(c);
        return c;
      };
      // A name that says the version or the loader follows a change to it,
      // here, before it is saved: "Fabric 1.21" becomes "NeoForge 1.21.4"
      // in the field as soon as they are picked. A name that says neither is
      // left as it is. The same rule the save uses (renamedForChange).
      const follow = async (next) => {
        try {
          const n = await ipcRenderer.invoke('profile:renamedFor', {
            name: st.name, before: { version: st.version, loader: st.loader }, after: next,
          });
          if (typeof n === 'string' && n) st.name = n;
        } catch { /* the name stays */ }
      };
      const vChip = chip('Minecraft', st.version || '—', null, () => N.pickVersion({
        onBack: () => reopen('general'),
        onPick: async (v) => {
          if (v !== st.version) { st.loaderVersion = ''; await follow({ version: v, loader: st.loader }); }
          st.version = v; reopen('general');
        },
      }));
      if (window.VersionIcon && st.version) {
        window.VersionIcon.get(st.version).then(u => {
          if (!u || !vChip.isConnected) return;
          const i = document.createElement('img'); i.src = u; vChip.prepend(i);
        }).catch(() => { });
      }
      const kinds = server ? [...P.LOADERS, ...P.SERVER_KINDS] : P.LOADERS;
      const kind = kinds.find(l => l.id === st.loader);
      const custom = server && st.loader === 'custom';
      chip(server ? 'Runs' : 'Loader', kind ? kind.name : st.loader, kind && kind.icon, () => N.pickLoader({
        version: st.version, server,
        onBack: () => reopen('general'),
        onPick: async (l) => {
          if (l !== st.loader) { st.loaderVersion = ''; await follow({ version: st.version, loader: l }); }
          st.loader = l; reopen('general');
        },
      }));
      fields.appendChild(field('Running', chips));

      // ── the loader's own version ──
      const lvSel = document.createElement('select');
      const lvWrap = field('Loader version', lvSel, 'Latest is whatever is newest when it starts; pin one for a mod that needs it.');
      lvWrap.style.display = 'none';
      fields.appendChild(lvWrap);
      if (st.loader !== 'vanilla' && !custom) {
        loaderVersions(st.loader, st.version, server).then((vs) => {
          if (!vs || !lvSel.isConnected) return;
          lvWrap.style.display = '';
          lvSel.innerHTML = '';
          const add = (value, text) => { const o = document.createElement('option'); o.value = value; o.textContent = text; lvSel.appendChild(o); };
          add('', 'Latest');
          vs.forEach((v, i) => add(v, i === 0 ? `${v} (latest)` : v));
          if (st.loaderVersion && !vs.includes(st.loaderVersion)) add(st.loaderVersion, st.loaderVersion);
          lvSel.value = st.loaderVersion || '';
          lvSel.onchange = () => { st.loaderVersion = lvSel.value; };
        });
      }

      // ── a server that runs a jar of your own ──
      if (server) {
        const jarRow = document.createElement('div');
        jarRow.className = 'jar';
        const jarBtn = document.createElement('button');
        jarBtn.type = 'button';
        jarBtn.className = 'plain';
        jarBtn.textContent = 'Choose a jar…';
        const jarName = document.createElement('span');
        const paintJar = () => { jarName.textContent = st.jarName ? st.jarName + (st.jar ? '' : ' (already in)') : 'nothing chosen'; };
        paintJar();
        jarBtn.onclick = async () => {
          const r = await ipcRenderer.invoke('server:pickJar');
          if (!r || r.canceled) return;
          st.jar = r.file;
          st.jarName = `${r.name} (${(r.size / 1048576).toFixed(1)} MB)`;
          paintJar();
        };
        jarRow.append(jarBtn, jarName);
        const jarField = field('Server jar', jarRow, 'Copied in as the server jar; everything else about running it is unchanged.');
        jarField.style.display = custom ? '' : 'none';
        fields.appendChild(jarField);
      }

      // ── what it was made from, kept on its newest build ──
      const madeFrom = !server && (pr.fromProject && pr.fromProject.id
        ? (pr.fromProject.title || 'the mod it was made from')
        : (pr.modpack && pr.projectId && pr.projectProvider === 'modrinth') ? (pr.modpackName || 'its modpack') : null);
      if (madeFrom) {
        fields.appendChild(toggle(`Keep ${madeFrom} up to date`,
          `Its newest build for ${st.version} goes in each time it starts; Minecraft stays on ${st.version}.`,
          st.keepProject, (on) => { st.keepProject = on; }));
      }

      // ── on the newest version ──
      if (!server) {
        const rel = isRelease(st.version);
        fields.appendChild(toggle(
          rel ? 'Keep it on the newest release' : 'Keep it on the newest snapshot',
          `It moves to each new ${rel ? 'release' : 'snapshot'} when Mojang puts one out, and its mods with it.`,
          st.follow, (on) => { st.follow = on; }));
      }

      wrap.append(pic, fields);
    }

    function buildJava(el) {
      const form = document.createElement('div');
      form.className = 'ni-form';
      el.appendChild(form);
      const args = document.createElement('input');
      args.type = 'text';
      args.placeholder = '-XX:+UseG1GC -Dfoo=bar';
      args.value = st.launchArgs;
      args.oninput = () => { st.launchArgs = args.value; };
      form.appendChild(field(server ? 'Extra Java arguments' : 'Custom JVM arguments', args,
        'Added to the ones the launcher passes. Leave it empty for none.'));
      // Every Java argument there is, with what it does (arg-picker.js).
      if (window.ArgPicker) window.ArgPicker.attach(args, 'jvm', (v) => { st.launchArgs = v; });
      if (!server) {
        const pair = document.createElement('div');
        pair.className = 'pair';
        const num = (key, min, ph) => {
          const i = document.createElement('input');
          i.type = 'number'; i.min = String(min); i.step = '256';
          i.placeholder = ph;
          i.value = st[key] || '';
          i.oninput = () => { st[key] = i.value; };
          return i;
        };
        const d = opts.defaults || {};
        pair.append(
          field('Minimum memory (MB)', num('ramMin', 256, d.ramMin ? `${d.ramMin} (the default)` : 'the default')),
          field('Maximum memory (MB)', num('ramMax', 512, d.ramMax ? `${d.ramMax} (the default)` : 'the default')),
        );
        form.appendChild(pair);
        const h = document.createElement('div');
        h.className = 'hint';
        h.textContent = 'Empty uses the memory set in Settings for every instance.';
        form.appendChild(h);
      }
    }

    // ── Save ──
    const actions = card.querySelector('.ni-actions');
    const save = document.createElement('button');
    save.type = 'button';
    save.textContent = 'Save';
    save.style.background = 'var(--base-color)';
    save.onclick = async () => {
      if (server && st.loader === 'custom' && !st.jar && !pr.customJar) {
        show('general');
        save.textContent = 'Choose the jar first';
        setTimeout(() => { save.textContent = 'Save'; }, 2000);
        return;
      }
      save.disabled = true;
      save.textContent = 'Saving…';
      let r;
      try { r = await opts.onSave(st); } catch (e) { r = { error: e.message || String(e) }; }
      if (r && r.error) {
        save.disabled = false;
        save.textContent = 'Save';
        if (window.notify) window.notify(r.error, 'error'); else alert(r.error);
        return;
      }
      close();
    };
    actions.appendChild(save);

    show(opts.tab || 'general');
    return { close, show: (id) => show(id), get tab() { return current; } };
  }

  window.InstanceSettings = { open, stateFrom };
})();
