// A server's world and players, set up.
//
// On the last page of making a server, "World & players" opens this: the
// kind of world (normal, superflat with its layers, large biomes, amplified,
// a single biome, or a mod's own world type), its seed, structures,
// hardcore, difficulty and game mode, the server's own settings, the game
// rules for the new world, and who is whitelisted and who is an operator --
// what the game's own Create World screen asks, for a server. What is picked
// is applied when the server is made (server:applySetup); game rules wait
// for its world to exist and are sent when it first says it is ready.
//
// And on a server that exists, its Summary's Players card opens the
// whitelist and operators on their own (managePlayers), changed at once.
//
//   ServerSetup.open(setup, { onSave, copy })   setup is edited and saved
//   ServerSetup.describe(setup)                  one line saying what is set
//   ServerSetup.managePlayers(name, { running }) an existing server's lists
(function () {
  if (window.ServerSetup) return;
  const { ipcRenderer } = require('electron');

  const TYPES = [
    { id: 'minecraft:normal', name: 'Normal', sub: 'The world as the game makes it.', icon: 'landscape' },
    { id: 'minecraft:flat', name: 'Superflat', sub: 'Flat layers, for building.', icon: 'layers' },
    { id: 'minecraft:large_biomes', name: 'Large biomes', sub: 'Every biome sixteen times the size.', icon: 'zoom_out_map' },
    { id: 'minecraft:amplified', name: 'Amplified', sub: 'Mountains to the build limit. Heavy on the server.', icon: 'terrain' },
    { id: 'minecraft:single_biome_surface', name: 'Single biome', sub: 'One biome, everywhere.', icon: 'forest' },
    { id: 'custom', name: 'Other', sub: "A mod's or a datapack's own world type, by its id.", icon: 'extension' },
  ];
  const L = (block, height) => ({ block, height });
  const FLAT = [
    { id: 'classic', name: 'Classic flat', biome: 'minecraft:plains', layers: [L('minecraft:bedrock', 1), L('minecraft:dirt', 2), L('minecraft:grass_block', 1)] },
    { id: 'redstone', name: 'Redstone ready', biome: 'minecraft:desert', layers: [L('minecraft:bedrock', 1), L('minecraft:stone', 3), L('minecraft:sandstone', 52)] },
    { id: 'tunnel', name: "Tunnelers' dream", biome: 'minecraft:windswept_hills', layers: [L('minecraft:bedrock', 1), L('minecraft:stone', 230), L('minecraft:dirt', 5), L('minecraft:grass_block', 1)] },
    { id: 'water', name: 'Water world', biome: 'minecraft:deep_ocean', layers: [L('minecraft:bedrock', 1), L('minecraft:stone', 5), L('minecraft:dirt', 5), L('minecraft:sand', 5), L('minecraft:water', 90)] },
    { id: 'snowy', name: 'Snowy kingdom', biome: 'minecraft:snowy_plains', layers: [L('minecraft:bedrock', 1), L('minecraft:stone', 59), L('minecraft:dirt', 3), L('minecraft:grass_block', 1), L('minecraft:snow', 1)] },
    { id: 'void', name: 'The void', biome: 'minecraft:the_void', layers: [L('minecraft:air', 1)] },
  ];
  const BIOMES = ['plains', 'forest', 'desert', 'taiga', 'snowy_plains', 'jungle', 'savanna', 'badlands', 'swamp', 'mushroom_fields', 'cherry_grove',
    'dark_forest', 'ocean', 'deep_ocean', 'windswept_hills', 'ice_spikes', 'the_void', 'nether_wastes', 'the_end'];
  // The rules worth asking about, with the game's own defaults. Only the ones
  // changed from these are sent.
  const RULES = [
    ['keepInventory', false, 'Keep inventory', 'Things are kept on death.'],
    ['doDaylightCycle', true, 'Daylight cycle', 'Time passes; off is a fixed time of day.'],
    ['doWeatherCycle', true, 'Weather cycle', 'Rain and storms come and go.'],
    ['doMobSpawning', true, 'Mobs spawn', 'Animals and monsters appear by themselves.'],
    ['mobGriefing', true, 'Mob griefing', 'Creepers break blocks, endermen move them.'],
    ['doFireTick', true, 'Fire spreads', 'Fire spreads and burns out.'],
    ['naturalRegeneration', true, 'Natural regeneration', 'Health comes back with a full hunger bar.'],
    ['doImmediateRespawn', false, 'Instant respawn', 'No death screen.'],
    ['showDeathMessages', true, 'Death messages', 'Said in chat.'],
    ['announceAdvancements', true, 'Announce advancements', 'Said in chat.'],
    ['doInsomnia', true, 'Phantoms', 'Phantoms come for players who have not slept.'],
    ['doPatrolSpawning', true, 'Pillager patrols', ''],
    ['doTraderSpawning', true, 'Wandering traders', ''],
    ['disableRaids', false, 'No raids', ''],
    ['doMobLoot', true, 'Mob drops', ''],
    ['doTileDrops', true, 'Block drops', ''],
    ['fallDamage', true, 'Fall damage', ''],
    ['fireDamage', true, 'Fire damage', ''],
    ['drowningDamage', true, 'Drowning damage', ''],
    ['commandBlockOutput', true, 'Command block output', 'Command blocks say what they do in chat.'],
    ['playersSleepingPercentage', 100, 'Players to skip the night', 'Percent of players who must sleep.'],
    ['randomTickSpeed', 3, 'Random tick speed', 'How fast crops grow and leaves decay.'],
    ['spawnRadius', 10, 'Spawn radius', 'How far from spawn a new player appears.'],
  ];
  const cap = (s) => String(s).replace(/_/g, ' ').replace(/^\w/, c => c.toUpperCase());

  function style() {
    if (document.getElementById('server-setup-style')) return;
    const s = document.createElement('style');
    s.id = 'server-setup-style';
    s.textContent = `
      .modal-content.sx { width:min(820px, 100%); max-width:none; height:min(700px, 100%); max-height:100%; padding:0; display:flex; flex-direction:column; overflow:hidden; box-sizing:border-box; }
      .sx-head { flex:0 0 auto; display:flex; align-items:center; gap:12px; padding:16px 20px 12px; border-bottom:1px solid var(--border-dark); }
      .sx-head .ic { width:38px; height:38px; border-radius:10px; display:flex; align-items:center; justify-content:center; background:var(--base-color); flex:0 0 38px; }
      .sx-head h2 { margin:0; font-size:18px; } .sx-head .sub { font-size:12px; opacity:0.7; margin-top:2px; }
      .sx-head .modal-close { margin-left:auto; position:static; }
      .sx-tabs { flex:0 0 auto; display:flex; gap:4px; margin:14px 20px 0; padding:3px; border-radius:calc(var(--border-radius) + 2px); background:rgba(0,0,0,0.22); border:1px solid var(--border-dark); }
      .sx-tab { flex:1; display:flex; align-items:center; justify-content:center; gap:7px; margin:0; padding:8px 10px; font-size:12.5px; border:none;
        border-radius:var(--border-radius); background:transparent; color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .sx-tab:hover { background:rgba(255,255,255,0.07); } .sx-tab.on { background:var(--base-color); }
      .sx-tab .material-icons { font-size:17px; }
      .sx-body { flex:1 1 auto; min-height:0; overflow-y:auto; padding:18px 20px; display:flex; flex-direction:column; gap:18px; }
      .sx-foot { flex:0 0 auto; display:flex; align-items:center; gap:8px; padding:12px 20px; margin:0 !important; border-top:1px solid var(--border-dark); }
      .sx-foot .hint { flex:1; font-size:11.5px; opacity:0.65; } .sx-foot button { flex:0 0 auto !important; min-width:100px; margin:0; }
      .sx-primary { background:var(--base-color) !important; } .sx-ghost { background:rgba(255,255,255,0.07) !important; }
      .sx-sec h4 { margin:0 0 10px; font-size:13px; font-weight:700; }
      .sx-types { display:grid; grid-template-columns:repeat(auto-fill, minmax(170px, 1fr)); gap:8px; }
      .sx-type { display:flex; gap:10px; align-items:flex-start; padding:10px 12px; border-radius:calc(var(--border-radius) + 2px); cursor:pointer;
        border:1px solid var(--border-dark); background:rgba(255,255,255,0.03); transition:border-color 0.15s, background 0.15s; }
      .sx-type:hover { background:rgba(255,255,255,0.07); }
      .sx-type.on { border-color:var(--text-color); background:color-mix(in srgb, var(--base-color) 35%, transparent); }
      .sx-type .material-icons { font-size:22px; opacity:0.85; }
      .sx-type b { display:block; font-size:13px; } .sx-type small { display:block; font-size:11px; opacity:0.7; line-height:1.3; margin-top:2px; }
      .sx-presets { display:flex; flex-wrap:wrap; gap:6px; }
      .sx-chip { margin:0; padding:6px 12px; font-size:12px; border-radius:999px; border:1px solid var(--border-dark); background:rgba(255,255,255,0.04);
        color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .sx-chip.on { background:var(--base-color); border-color:transparent; }
      .sx-layers { display:flex; flex-direction:column-reverse; gap:3px; margin-top:10px; font-size:11.5px; }
      .sx-layers div { display:flex; justify-content:space-between; padding:4px 10px; border-radius:6px; background:rgba(0,0,0,0.22); }
      .sx-grid { display:grid; grid-template-columns:repeat(auto-fill, minmax(230px, 1fr)); gap:10px 18px; }
      .sx-row { display:flex; align-items:center; gap:10px; font-size:12.5px; min-width:0; }
      .sx-row > span { flex:1; min-width:0; } .sx-row small { display:block; font-size:10.5px; opacity:0.6; }
      .sx-row input[type=text], .sx-row input[type=number], .sx-row select { margin:0; height:30px; box-sizing:border-box; }
      .sx-row input[type=number] { width:80px; }
      .sx-seg { display:flex; gap:3px; padding:3px; border-radius:var(--border-radius); background:rgba(0,0,0,0.22); border:1px solid var(--border-dark); }
      .sx-seg button { flex:1; margin:0; padding:6px 8px; font-size:12px; border:none; border-radius:calc(var(--border-radius) - 2px); background:transparent;
        color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .sx-seg button.on { background:var(--base-color); }
      .sx-rule { display:flex; align-items:center; gap:10px; padding:8px 10px; border-radius:var(--border-radius); background:rgba(255,255,255,0.03); font-size:12.5px; }
      .sx-rule.changed { background:color-mix(in srgb, var(--base-color) 22%, transparent); }
      .sx-rule > span { flex:1; min-width:0; } .sx-rule small { display:block; font-size:10.5px; opacity:0.6; }
      .sx-rule code { font-size:10px; opacity:0.5; }
      .sx-rule input[type=number] { width:72px; margin:0; height:28px; }
      .sx-people { display:flex; flex-direction:column; gap:6px; }
      .sx-add { display:flex; gap:6px; } .sx-add input { flex:1; margin:0; height:32px; } .sx-add button { margin:0; }
      .sx-person { display:flex; align-items:center; gap:10px; padding:6px 8px; border-radius:var(--border-radius); background:rgba(255,255,255,0.04); font-size:13px; }
      .sx-person img { width:26px; height:26px; border-radius:5px; image-rendering:pixelated; }
      .sx-person span { flex:1; } .sx-person button { margin:0; padding:3px 9px; font-size:11px; }
      .sx-empty { font-size:12px; opacity:0.6; padding:6px 2px; }
      .sx-cols { display:grid; grid-template-columns:repeat(auto-fit, minmax(280px, 1fr)); gap:22px; }`;
    document.head.appendChild(s);
  }

  const el = (tag, cls, text) => { const e = document.createElement(tag); if (cls) e.className = cls; if (text != null) e.textContent = text; return e; };

  function frame(title, sub, icon) {
    style();
    const ov = el('div', 'modal-overlay active');
    ov.style.zIndex = 7400;
    ov.innerHTML = `<div class="modal-content sx" role="dialog" aria-modal="true">
      <div class="sx-head"><div class="ic"><i class="material-icons">${icon}</i></div><div><h2></h2><div class="sub"></div></div><button class="modal-close" title="Close">✕</button></div>
      <div class="sx-tabs"></div><div class="sx-body"></div>
      <div class="sx-foot modal-actions"><span class="hint"></span></div></div>`;
    ov.querySelector('h2').textContent = title;
    ov.querySelector('.sub').textContent = sub;
    document.body.appendChild(ov);
    const close = () => { ov.remove(); document.removeEventListener('keydown', esc); };
    const esc = (e) => { if (e.key === 'Escape') close(); };
    document.addEventListener('keydown', esc);
    ov.querySelector('.modal-close').onclick = close;
    ov.addEventListener('mousedown', (e) => { if (e.target === ov) close(); });
    return { ov, tabs: ov.querySelector('.sx-tabs'), body: ov.querySelector('.sx-body'), foot: ov.querySelector('.sx-foot'), hint: ov.querySelector('.hint'), close };
  }
  const seg = (options, value, onPick) => {
    const s = el('div', 'sx-seg');
    for (const [v, label] of options) {
      const b = el('button', v === value ? 'on' : '', label);
      b.type = 'button';
      b.onclick = () => { for (const x of s.children) x.classList.toggle('on', x === b); onPick(v); };
      s.appendChild(b);
    }
    return s;
  };
  const row = (label, sub, control) => {
    const r = el('label', 'sx-row');
    const t = el('span', null, label);
    if (sub) t.appendChild(el('small', null, sub));
    r.append(t, control);
    return r;
  };
  const toggle = (on, onFlip) => { const c = el('input'); c.type = 'checkbox'; c.checked = !!on; c.onchange = () => onFlip(c.checked); return c; };

  // A list of player names to add, each shown with their face.
  function peopleEditor(names, { placeholder, onAdd, onRemove }) {
    const box = el('div', 'sx-people');
    const add = el('div', 'sx-add');
    const input = el('input'); input.placeholder = placeholder; input.maxLength = 16; input.spellcheck = false;
    const btn = el('button', null, 'Add'); btn.type = 'button';
    add.append(input, btn);
    const list = el('div', 'sx-people');
    const paint = () => {
      list.innerHTML = '';
      if (!names.length) list.appendChild(el('div', 'sx-empty', 'Nobody yet.'));
      for (const n of names) {
        const p = el('div', 'sx-person');
        const img = el('img'); img.alt = '';
        if (window.setPlayerHead) window.setPlayerHead(img, { name: n, size: 26 });
        const x = el('button', null, 'Remove'); x.type = 'button';
        x.onclick = async () => { if (onRemove && (await onRemove(n)) === false) return; names.splice(names.indexOf(n), 1); paint(); };
        p.append(img, el('span', null, n), x);
        list.appendChild(p);
      }
    };
    const go = async () => {
      const n = input.value.trim();
      if (!/^\w{1,16}$/.test(n)) { input.focus(); return; }
      if (names.some(x => x.toLowerCase() === n.toLowerCase())) { input.value = ''; return; }
      btn.disabled = true;
      const ok = onAdd ? await onAdd(n) : true;
      btn.disabled = false;
      if (ok === false) return;
      names.push(typeof ok === 'string' ? ok : n);
      input.value = '';
      paint();
    };
    btn.onclick = go;
    input.onkeydown = (e) => { if (e.key === 'Enter') { e.preventDefault(); go(); } };
    paint();
    box.append(add, list);
    return box;
  }

  // ── On the last page of making a server ────────────────────────────────
  function open(setup, { onSave, copy } = {}) {
    const work = JSON.parse(JSON.stringify(setup || {}));
    work.gamerules = work.gamerules || {};
    work.ops = work.ops || []; work.whitelisted = work.whitelisted || [];
    const f = frame('World & players', copy ? 'A copy keeps its world; who plays on it can still be set here.' : 'What the server makes when it first starts, and who can play on it.', 'public');
    const panes = copy ? [['players', 'group', 'Players'], ['server', 'tune', 'Server']]
      : [['world', 'landscape', 'World'], ['rules', 'rule', 'Game rules'], ['players', 'group', 'Players'], ['server', 'tune', 'Server']];
    let at = null;
    for (const [id, icon, label] of panes) {
      const b = el('button', 'sx-tab'); b.type = 'button'; b.dataset.pane = id;
      b.innerHTML = `<i class="material-icons">${icon}</i><span></span>`; b.querySelector('span').textContent = label;
      b.onclick = () => show(id);
      f.tabs.appendChild(b);
    }
    const cancel = el('button', 'sx-ghost', 'Cancel'); cancel.onclick = f.close;
    const save = el('button', 'sx-primary', 'Done'); save.id = 'sxDone';
    save.onclick = () => { if (onSave) onSave(clean(work)); f.close(); };
    f.foot.append(cancel, save);

    function show(id) {
      at = id;
      for (const b of f.tabs.children) b.classList.toggle('on', b.dataset.pane === id);
      f.body.innerHTML = '';
      ({ world, rules, players, server })[id]();
    }

    function world() {
      f.hint.textContent = 'Made the first time the server starts.';
      const t = el('section', 'sx-sec'); t.appendChild(el('h4', null, 'World type'));
      const types = el('div', 'sx-types');
      const cur = work.levelType || 'minecraft:normal';
      const isCustom = !TYPES.some(x => x.id === cur && x.id !== 'custom');
      for (const ty of TYPES) {
        const c = el('div', 'sx-type' + ((ty.id === cur) || (ty.id === 'custom' && isCustom) ? ' on' : ''));
        c.dataset.type = ty.id;
        c.innerHTML = `<i class="material-icons">${ty.icon}</i><div><b></b><small></small></div>`;
        c.querySelector('b').textContent = ty.name; c.querySelector('small').textContent = ty.sub;
        c.onclick = () => {
          if (ty.id === 'custom') work.levelType = isCustom && work.levelType ? work.levelType : '';
          else work.levelType = ty.id;
          if (ty.id === 'minecraft:flat' && !work.generatorSettings) setFlat(FLAT[0]);
          else if (ty.id === 'minecraft:single_biome_surface') work.generatorSettings = JSON.stringify({ biome: 'minecraft:plains' });
          else if (ty.id !== 'minecraft:flat') delete work.generatorSettings;
          world2();
        };
        types.appendChild(c);
      }
      t.appendChild(types);
      f.body.appendChild(t);
      const extra = el('section', 'sx-sec'); f.body.appendChild(extra);
      const world2 = () => { f.body.innerHTML = ''; world(); };
      const lt = work.levelType || 'minecraft:normal';
      if (lt === 'minecraft:flat') {
        extra.appendChild(el('h4', null, 'Layers'));
        const pr = el('div', 'sx-presets');
        const cur2 = currentFlat();
        for (const p of FLAT) {
          const b = el('button', 'sx-chip' + (cur2 && cur2.id === p.id ? ' on' : ''), p.name); b.type = 'button';
          b.onclick = () => { setFlat(p); world2(); };
          pr.appendChild(b);
        }
        extra.appendChild(pr);
        const lay = el('div', 'sx-layers');
        try {
          const g = JSON.parse(work.generatorSettings);
          for (const l of g.layers || []) { const d = el('div'); d.append(el('span', null, cap(String(l.block).replace(/^minecraft:/, ''))), el('span', null, `${l.height} high`)); lay.appendChild(d); }
          extra.appendChild(lay);
          extra.appendChild(el('div', 'sx-empty', `Biome: ${cap(String(g.biome || 'minecraft:plains').replace(/^minecraft:/, ''))} · top layer last`));
        } catch { }
      } else if (lt === 'minecraft:single_biome_surface') {
        extra.appendChild(el('h4', null, 'Biome'));
        const sel = el('select');
        let biome = 'minecraft:plains';
        try { biome = JSON.parse(work.generatorSettings).biome || biome; } catch { }
        for (const b of BIOMES) { const o = el('option', null, cap(b)); o.value = 'minecraft:' + b; sel.appendChild(o); }
        sel.value = biome;
        sel.onchange = () => { work.generatorSettings = JSON.stringify({ biome: sel.value }); };
        extra.appendChild(sel);
      } else if (!TYPES.some(x => x.id === lt) || lt === '') {
        extra.appendChild(el('h4', null, 'World type id'));
        const inp = el('input'); inp.placeholder = 'e.g. biomesoplenty:bop'; inp.value = work.levelType || ''; inp.style.width = '100%';
        inp.oninput = () => { work.levelType = inp.value.trim(); };
        extra.appendChild(inp);
        extra.appendChild(el('div', 'sx-empty', 'From the mod or datapack that adds it. Left blank, the world is a normal one.'));
      }
      const opts = el('section', 'sx-sec'); opts.appendChild(el('h4', null, 'The world'));
      const g = el('div', 'sx-grid');
      const seed = el('input'); seed.type = 'text'; seed.placeholder = 'Random'; seed.value = work.seed || ''; seed.id = 'sxSeed';
      seed.oninput = () => { work.seed = seed.value.trim(); };
      g.append(row('Seed', 'Blank for a random one.', seed));
      g.append(row('Structures', 'Villages, temples, strongholds.', toggle(work.structures !== false, (v) => { work.structures = v; })));
      g.append(row('Hardcore', 'One life; hard, always.', toggle(!!work.hardcore, (v) => { work.hardcore = v; if (v) work.difficulty = 'hard'; })));
      opts.appendChild(g);
      const d = el('div', 'sx-grid'); d.style.marginTop = '12px';
      d.append(row('Difficulty', null, seg([['peaceful', 'Peaceful'], ['easy', 'Easy'], ['normal', 'Normal'], ['hard', 'Hard']], work.difficulty || 'easy', (v) => { work.difficulty = v; })));
      d.append(row('Game mode', null, seg([['survival', 'Survival'], ['creative', 'Creative'], ['adventure', 'Adventure'], ['spectator', 'Spectator']], work.gamemode || 'survival', (v) => { work.gamemode = v; })));
      opts.appendChild(d);
      f.body.appendChild(opts);
    }
    const currentFlat = () => { try { const g = JSON.stringify(JSON.parse(work.generatorSettings)); return FLAT.find(p => JSON.stringify({ layers: p.layers, biome: p.biome }) === g) || null; } catch { return null; } };
    const setFlat = (p) => { work.generatorSettings = JSON.stringify({ layers: p.layers, biome: p.biome }); };

    function rules() {
      f.hint.textContent = 'Set in the new world when the server first starts. Only the ones changed are sent.';
      const sec = el('section', 'sx-sec');
      const grid = el('div', 'sx-grid');
      for (const [key, def, label, sub] of RULES) {
        const r = el('label', 'sx-rule');
        r.dataset.rule = key;
        const t = el('span', null, label);
        if (sub) t.appendChild(el('small', null, sub));
        t.appendChild(el('code', null, key));
        const has = Object.prototype.hasOwnProperty.call(work.gamerules, key);
        const val = has ? work.gamerules[key] : def;
        let ctl;
        const mark = () => r.classList.toggle('changed', Object.prototype.hasOwnProperty.call(work.gamerules, key));
        if (typeof def === 'boolean') {
          ctl = toggle(val, (v) => { if (v === def) delete work.gamerules[key]; else work.gamerules[key] = v; mark(); });
        } else {
          ctl = el('input'); ctl.type = 'number'; ctl.value = String(val);
          ctl.oninput = () => { const n = Number(ctl.value); if (!Number.isFinite(n) || n === def) delete work.gamerules[key]; else work.gamerules[key] = Math.round(n); mark(); };
        }
        r.append(t, ctl);
        mark();
        grid.appendChild(r);
      }
      sec.appendChild(grid);
      f.body.appendChild(sec);
    }

    function players() {
      f.hint.textContent = 'Looked up by name when the server is made.';
      const cols = el('div', 'sx-cols');
      const w = el('section', 'sx-sec'); w.appendChild(el('h4', null, 'Whitelist'));
      w.appendChild(row('Only whitelisted players can join', null, toggle(!!work.whitelist, (v) => { work.whitelist = v; })));
      w.lastChild.style.marginBottom = '10px';
      w.appendChild(peopleEditor(work.whitelisted, { placeholder: 'Add a player by name…' }));
      const o = el('section', 'sx-sec'); o.appendChild(el('h4', null, 'Operators'));
      o.appendChild(el('div', 'sx-empty', 'Operators can use every command, and join a full or whitelisted server.'));
      o.appendChild(peopleEditor(work.ops, { placeholder: 'Make a player an operator…' }));
      cols.append(w, o);
      f.body.appendChild(cols);
    }

    function server() {
      f.hint.textContent = 'Written to server.properties; the Files tab has the rest.';
      const g = el('div', 'sx-grid');
      const num = (key, def, min, max) => { const i = el('input'); i.type = 'number'; i.min = min; i.max = max; i.value = work[key] ?? def; i.oninput = () => { const n = Number(i.value); if (Number.isFinite(n)) work[key] = Math.max(min, Math.min(max, Math.round(n))); }; return i; };
      const motd = el('input'); motd.type = 'text'; motd.placeholder = 'A Minecraft Server'; motd.value = work.motd || ''; motd.oninput = () => { work.motd = motd.value; };
      g.append(row('Message of the day', 'Under its name in the server list.', motd));
      g.append(row('Max players', null, num('maxPlayers', 20, 1, 1000)));
      g.append(row('View distance', 'In chunks.', num('viewDistance', 10, 2, 32)));
      g.append(row('Spawn protection', 'Blocks around spawn only operators can change.', num('spawnProtection', 16, 0, 1000)));
      g.append(row('PvP', 'Players can hurt each other.', toggle(work.pvp !== false, (v) => { work.pvp = v; })));
      g.append(row('The Nether', null, toggle(work.allowNether !== false, (v) => { work.allowNether = v; })));
      g.append(row('Allow flight', 'For mods that fly; otherwise kicked as cheating.', toggle(!!work.allowFlight, (v) => { work.allowFlight = v; })));
      g.append(row('Online mode', 'Accounts are checked with Mojang. Off lets offline accounts join.', toggle(work.onlineMode !== false, (v) => { work.onlineMode = v; })));
      f.body.appendChild(g);
    }

    show(panes[0][0]);
    return f;
  }

  // Only what was set: nothing left at a default is written.
  function clean(w) {
    const out = {};
    for (const [k, v] of Object.entries(w)) {
      if (v === undefined || v === '' || (Array.isArray(v) && !v.length)) continue;
      if (k === 'gamerules' && !Object.keys(v).length) continue;
      out[k] = v;
    }
    return out;
  }

  function describe(s) {
    if (!s || !Object.keys(s).length) return 'Normal world · Easy · nobody whitelisted';
    const ty = TYPES.find(t => t.id === s.levelType);
    const bits = [ty ? ty.name : s.levelType ? s.levelType : 'Normal world'];
    if (s.levelType === 'minecraft:flat') { const p = (() => { try { const g = JSON.stringify(JSON.parse(s.generatorSettings)); return FLAT.find(x => JSON.stringify({ layers: x.layers, biome: x.biome }) === g); } catch { return null; } })(); if (p) bits[0] = `Superflat (${p.name})`; }
    if (s.hardcore) bits.push('Hardcore'); else bits.push(cap(s.difficulty || 'easy'));
    if (s.gamemode && s.gamemode !== 'survival') bits.push(cap(s.gamemode));
    if (s.seed) bits.push(`seed ${s.seed}`);
    const r = s.gamerules ? Object.keys(s.gamerules).length : 0;
    if (r) bits.push(`${r} rule${r === 1 ? '' : 's'}`);
    if (s.whitelist) bits.push(`whitelist (${(s.whitelisted || []).length})`);
    if ((s.ops || []).length) bits.push(`${s.ops.length} op${s.ops.length === 1 ? '' : 's'}`);
    return bits.join(' · ');
  }

  // ── An existing server's whitelist and operators ───────────────────────
  async function managePlayers(serverName, { running, whitelistOn, onChange } = {}) {
    const summary = await ipcRenderer.invoke('server:summary', { name: serverName }).catch(() => null);
    const ops = ((summary && summary.players) || []).filter(p => p.op).map(p => p.name);
    const wl = ((summary && summary.players) || []).filter(p => p.whitelisted).map(p => p.name);
    let changed = false;
    const f = frame('Whitelist & operators', running ? 'Changed on the server at once.' : 'Written to the server, read when it next starts.', 'group');
    f.tabs.remove();
    const done = el('button', 'sx-primary', 'Done'); done.onclick = () => { f.close(); if (changed && onChange) onChange(); };
    f.foot.appendChild(done);
    f.hint.textContent = 'Players are looked up by name.';
    const send = async (list, add, remove) => {
      const r = await ipcRenderer.invoke('server:setPlayers', { name: serverName, list, add, remove }).catch(e => ({ success: false, error: e.message }));
      if (!r || !r.success) { if (window.notify) window.notify(r && r.failed && r.failed.length ? `No such player: ${r.failed.join(', ')}` : ((r && r.error) || 'That did not work'), 'error'); return false; }
      changed = true;
      return (r.done && r.done[0]) || true;
    };
    const cols = el('div', 'sx-cols');
    const w = el('section', 'sx-sec'); w.appendChild(el('h4', null, 'Whitelist'));
    w.appendChild(row('Only whitelisted players can join', null, toggle(whitelistOn ?? !!(summary && summary.props && summary.props.whitelist), async (v) => {
      await ipcRenderer.invoke('server:setWhitelistOn', { name: serverName, on: v }).catch(() => { }); changed = true;
    })));
    w.lastChild.style.marginBottom = '10px';
    w.appendChild(peopleEditor(wl, { placeholder: 'Add a player by name…', onAdd: (n) => send('whitelist', [n], []), onRemove: (n) => send('whitelist', [], [n]) }));
    const o = el('section', 'sx-sec'); o.appendChild(el('h4', null, 'Operators'));
    o.appendChild(peopleEditor(ops, { placeholder: 'Make a player an operator…', onAdd: (n) => send('ops', [n], []), onRemove: (n) => send('ops', [], [n]) }));
    cols.append(w, o);
    f.body.appendChild(cols);
    return f;
  }

  window.ServerSetup = { open, describe, managePlayers, TYPES, RULES };
})();
