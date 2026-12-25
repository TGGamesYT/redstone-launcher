// The phone's launcher. The same Rust backend as the desktop app, reached
// the same way (the shim gives this page Electron's ipcRenderer); only the
// screens are the phone's own.
const { ipcRenderer, shell } = require('electron');
const $ = (id) => document.getElementById(id);
const DEFAULT_ICON = '../assets/icons/Java_Edition_icon.png';
const LOADER_ICON = { fabric: '../assets/loaders/fabric.png', quilt: '../assets/loaders/quilt.png', forge: '../assets/loaders/forge.png', neoforge: '../assets/loaders/neoforge.png' };
const LOADER_NAME = { vanilla: 'Vanilla', fabric: 'Fabric', quilt: 'Quilt', forge: 'Forge', neoforge: 'NeoForge' };
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' }[c]));
const iconOf = (p) => (p && p.icon) || LOADER_ICON[String(p && p.loader || '').toLowerCase()] || DEFAULT_ICON;
const loaderOf = (p) => LOADER_NAME[String(p.loader || 'vanilla').toLowerCase()] || p.loader;

let profiles = [];
let selected = null;
let players = [];
let selectedPlayer = null;
let settings = {};
const logs = new Map();   // profile id -> lines
const busy = new Set();   // profile ids being got ready

// ── tabs ──
function go(tab) {
  document.querySelectorAll('.tab').forEach(t => t.classList.toggle('on', t.id === 'tab-' + tab));
  document.querySelectorAll('nav.bottom button').forEach(b => b.classList.toggle('on', b.dataset.go === tab));
  if (tab === 'new') loadVersions();
  if (tab === 'mods') { showInstalled(); if (!$('mods').children.length) searchMods(); }
  $('playbar').style.display = tab === 'play' || tab === 'mods' ? '' : 'none';
}
document.addEventListener('click', (e) => { const b = e.target.closest('[data-go]'); if (b) go(b.dataset.go); });

// ── theme: the account colour the desktop app has chosen ──
async function loadSettings() {
  settings = await ipcRenderer.invoke('get-settings') || {};
  if (settings.baseColor) document.documentElement.style.setProperty('--base', settings.baseColor);
  const ram = Number(settings.ramInstancesMax) || 2048;
  $('ram').value = Math.min(ram, 8192); $('ramLabel').textContent = `${(+$('ram').value / 1024).toFixed(2).replace(/\.?0+$/, '')} GB`;
  $('verify').checked = settings.verifyGameFiles !== false;
  const info = await ipcRenderer.invoke('app:info') || {};
  $('about').textContent = `Redstone Launcher ${info.version || ''} · ${info.os || ''} ${info.arch || ''}`;
}
$('ram').oninput = () => { $('ramLabel').textContent = `${(+$('ram').value / 1024).toFixed(2).replace(/\.?0+$/, '')} GB`; };
$('ram').onchange = () => {
  const max = +$('ram').value;
  ipcRenderer.invoke('set-setting', 'ramInstancesMax', max);
  ipcRenderer.invoke('set-setting', 'ramInstancesMin', Math.min(max, 1024));
};
$('verify').onchange = () => ipcRenderer.invoke('set-setting', 'verifyGameFiles', $('verify').checked);

// ── instances ──
ipcRenderer.on('profiles-list', (_e, list) => { profiles = list || []; drawInstances(); });
ipcRenderer.on('profiles-updated', (_e, list) => { profiles = list || []; drawInstances(); });
function drawInstances() {
  const box = $('instances');
  box.innerHTML = '';
  $('noInstances').hidden = profiles.length > 0;
  if (!profiles.some(p => String(p.id) === String(selected))) selected = profiles[0] ? String(profiles[0].id) : null;
  for (const p of profiles) {
    const b = document.createElement('div');
    b.className = 'item' + (String(p.id) === selected ? ' on' : '');
    b.innerHTML = `<img src="${esc(iconOf(p))}" alt=""><span class="t"><b>${esc(p.name)}</b><small>${esc(p.version)} · ${esc(loaderOf(p))}</small></span>
      <button class="act" aria-label="More"><i class="material-icons">more_vert</i></button>`;
    b.onclick = (e) => {
      if (e.target.closest('.act')) return instanceMenu(p);
      selected = String(p.id); try { localStorage.setItem('mobileSelected', selected); } catch { }
      drawInstances();
    };
    box.appendChild(b);
  }
  drawPlaybar();
}
function current() { return profiles.find(p => String(p.id) === selected) || null; }
function drawPlaybar() {
  const p = current();
  $('selIcon').src = p ? iconOf(p) : DEFAULT_ICON;
  $('selName').textContent = p ? p.name : 'Pick an instance';
  $('selInfo').textContent = p ? `${p.version} · ${loaderOf(p)}` : '';
  $('modsFor').textContent = p ? `for ${p.name}` : '';
  const isBusy = p && busy.has(String(p.id));
  $('play').disabled = !p;
  $('play').classList.toggle('busy', !!isBusy);
  $('play').querySelector('span').textContent = isBusy ? 'Cancel' : 'Play';
}
function instanceMenu(p) {
  sheet(`<h2>${esc(p.name)}</h2>
    <div class="list">
      <button class="item" id="mRename"><i class="material-icons">edit</i><span class="t"><b>Rename</b></span></button>
      <button class="item" id="mMods"><i class="material-icons">extension</i><span class="t"><b>Mods and packs</b></span></button>
      <button class="item" id="mDelete"><i class="material-icons">delete</i><span class="t"><b>Delete</b><small>Its worlds and mods go with it</small></span></button>
    </div>`);
  $('mRename').onclick = () => {
    const name = prompt('New name', p.name);
    if (name && name.trim()) ipcRenderer.send('edit-profile', { id: p.id, name: name.trim() });
    closeSheet();
  };
  $('mMods').onclick = () => { selected = String(p.id); closeSheet(); drawInstances(); go('mods'); };
  $('mDelete').onclick = () => {
    if (confirm(`Delete "${p.name}" and everything in it?`)) ipcRenderer.send('delete-profile', p.id);
    closeSheet();
  };
}

// ── making one ──
let manifest = null, loader = 'vanilla';
async function loadVersions() {
  if (!manifest) {
    $('newVersion').innerHTML = '<option>Loading…</option>';
    try { manifest = await ipcRenderer.invoke('versions:list'); } catch (e) { $('newVersion').innerHTML = `<option>${esc(e)}</option>`; return; }
  }
  const snaps = $('newSnapshots').checked;
  const list = (manifest.versions || []).filter(v => v.type === 'release' || (snaps && v.type === 'snapshot'));
  $('newVersion').innerHTML = list.map(v => `<option value="${esc(v.id)}">${esc(v.id)}${v.type === 'snapshot' ? ' (snapshot)' : ''}</option>`).join('');
}
$('newSnapshots').onchange = loadVersions;
$('newLoader').onclick = (e) => {
  const b = e.target.closest('button'); if (!b) return;
  loader = b.dataset.l;
  $('newLoader').querySelectorAll('button').forEach(x => x.classList.toggle('on', x === b));
};
$('create').onclick = () => {
  const version = $('newVersion').value;
  if (!version) return;
  const name = $('newName').value.trim() || `${LOADER_NAME[loader]} ${version}`;
  ipcRenderer.once('profile-created', (_e, p) => {
    selected = String(p.id); $('newName').value = '';
    go('play'); drawInstances();
  });
  ipcRenderer.send('create-profile', { name, version, loader });
};
ipcRenderer.on('create-profile-error', (_e, m) => alert(m));

// ── accounts ──
ipcRenderer.on('players-updated', (_e, list) => { players = list || []; drawAccount(); });
ipcRenderer.on('selected-player-changed', (_e, id) => { selectedPlayer = id; drawAccount(); });
function account() { return players.find(p => String(p.id) === String(selectedPlayer)) || players[0] || null; }
function headOf(p) {
  const uuid = p && p.auth && p.auth.uuid;
  return uuid ? `https://mc-heads.net/avatar/${uuid}/64` : `https://mc-heads.net/avatar/MHF_Steve/64`;
}
function drawAccount() {
  const a = account();
  $('accountName').textContent = a ? (a.username || (a.auth && a.auth.name)) : 'Add an account';
  $('accountKind').textContent = a ? (a.type === 'microsoft' ? 'Microsoft' : 'Offline') : 'Tap to sign in';
  $('accountHead').src = a ? headOf(a) : '../assets/icon/redstone_logo.png';
}
$('account').onclick = () => {
  const rows = players.map(p => `<button class="item${String(p.id) === String((account() || {}).id) ? ' on' : ''}" data-id="${esc(p.id)}">
      <img src="${esc(headOf(p))}" alt=""><span class="t"><b>${esc(p.username)}</b><small>${p.type === 'microsoft' ? 'Microsoft' : 'Offline'}</small></span>
      <span class="act" data-del="${esc(p.id)}"><i class="material-icons">close</i></span></button>`).join('');
  sheet(`<h2>Accounts</h2><div class="list">${rows}</div>
    <div class="row" style="margin-top:14px">
      <button class="primary" id="msLogin">Sign in with Microsoft</button>
      <button class="ghost" id="offline">Offline</button>
    </div>`);
  $('sheetBody').querySelectorAll('[data-id]').forEach(b => b.onclick = (e) => {
    const del = e.target.closest('[data-del]');
    if (del) { if (confirm('Remove this account?')) ipcRenderer.send('delete-player', { id: Number(del.dataset.del) || del.dataset.del }); closeSheet(); return; }
    ipcRenderer.send('set-selected-player', Number(b.dataset.id) || b.dataset.id); closeSheet();
  });
  $('msLogin').onclick = microsoftLogin;
  $('offline').onclick = () => {
    const n = prompt('Offline name (letters, digits and _)');
    if (n) ipcRenderer.send('create-cracked-player', n.trim());
    closeSheet();
  };
};
function microsoftLogin() {
  sheet(`<h2>Sign in with Microsoft</h2><p class="hint">Getting a code…</p>`);
  ipcRenderer.removeAllListeners('qr-login-update');
  ipcRenderer.on('qr-login-update', (_e, u) => {
    if (!u) return;
    if (u.status === 'pending') {
      sheet(`<h2>Sign in with Microsoft</h2>
        <p class="hint">Open the link, sign in, and type in this code when asked. It can be on this phone or any other device.</p>
        <div class="code">${esc(u.userCode)}</div>
        <img class="qr" src="${esc(u.qr)}" alt="">
        <div class="row"><button class="primary" id="openLink">Open the sign-in page</button><button class="ghost" id="copyCode">Copy code</button></div>
        <button class="ghost wide" id="cancelLogin">Cancel</button>`);
      $('openLink').onclick = () => shell.openExternal(u.link || u.verificationUri);
      $('copyCode').onclick = () => navigator.clipboard && navigator.clipboard.writeText(u.userCode);
      $('cancelLogin').onclick = () => { ipcRenderer.send('cancel-qr-login'); closeSheet(); };
    } else if (u.status === 'success') {
      closeSheet(); toast(`Signed in as ${u.username}`);
    } else if (u.status === 'error') {
      sheet(`<h2>Could not sign in</h2><p class="hint">${esc(u.error)}</p><button class="primary wide" id="retry">Try again</button>`);
      $('retry').onclick = microsoftLogin;
    }
  });
  ipcRenderer.send('login-microsoft-qr');
}

// ── playing ──
$('play').onclick = () => {
  const p = current(); if (!p) return;
  const id = String(p.id);
  if (busy.has(id)) { ipcRenderer.invoke('cancel-launch', { profileId: id }); return; }
  if (!players.length) { $('account').click(); return; }
  busy.add(id); logs.set(id, []);
  setProgress(id, { label: 'Getting ready' });
  drawPlaybar();
  ipcRenderer.send('launch-profile', { profileId: id, playerId: (account() || {}).id });
};
function setProgress(id, p) {
  if (String(id) !== selected) return;
  const bar = $('progressFill').parentElement;
  if (!p || p.done) { bar.classList.remove('guess'); $('progressFill').style.width = '0'; $('progressText').textContent = ''; return; }
  const known = Number.isFinite(p.current) && Number.isFinite(p.total) && p.total > 0;
  bar.classList.toggle('guess', !known);
  $('progressFill').style.width = known ? `${(100 * p.current / p.total).toFixed(1)}%` : '';
  $('progressText').textContent = known ? `${p.label} — ${p.current} of ${p.total}` : (p.label || '');
}
ipcRenderer.on('launch-progress', (_e, p) => {
  if (!p) return;
  const id = String(p.profileId);
  if (p.done) { busy.delete(id); setProgress(id, null); drawPlaybar(); if (p.error) toast(p.error); return; }
  setProgress(id, p);
});
ipcRenderer.on('launcher-log', (_e, m) => {
  if (!m) return;
  const id = String(m.profileId);
  const l = logs.get(id) || []; l.push(m.msg); if (l.length > 1500) l.shift(); logs.set(id, l);
  const pre = document.querySelector('#sheetBody pre.log[data-id]');
  if (pre && pre.dataset.id === id) { pre.textContent += m.msg + '\n'; pre.scrollTop = pre.scrollHeight; }
});
$('logBtn').onclick = () => {
  const id = selected; if (!id) return;
  sheet(`<h2>Log</h2><pre class="log" data-id="${esc(id)}">${esc((logs.get(id) || ['Nothing yet.']).join('\n'))}</pre>`);
  const pre = document.querySelector('pre.log'); pre.scrollTop = pre.scrollHeight;
};

// ── mods ──
let modTimer = null;
$('modQuery').oninput = () => { clearTimeout(modTimer); modTimer = setTimeout(searchMods, 350); };
$('modKind').onchange = searchMods;
async function searchMods() {
  const p = current();
  const box = $('mods');
  box.innerHTML = '<p class="hint">Searching…</p>';
  try {
    const r = await ipcRenderer.invoke('modrinth:search', { query: $('modQuery').value, type: $('modKind').value,
      version: p ? p.version : '', loader: p ? p.loader : '', limit: 25 });
    box.innerHTML = '';
    for (const h of (r && r.hits) || []) {
      const row = document.createElement('div');
      row.className = 'item';
      row.innerHTML = `<img src="${esc(h.icon_url || DEFAULT_ICON)}" alt=""><span class="t"><b>${esc(h.title)}</b><small>${esc(h.description)}</small></span>
        <button class="act" aria-label="Install"><i class="material-icons">download</i></button>`;
      row.querySelector('.act').onclick = async (e) => {
        const btn = e.currentTarget;
        if (!p) return toast('Pick an instance first');
        btn.innerHTML = '<i class="material-icons">hourglass_top</i>';
        const res = await ipcRenderer.invoke('modrinth:install', { profileId: p.id, projectId: h.project_id, type: $('modKind').value });
        btn.innerHTML = `<i class="material-icons">${res && res.success ? 'check' : 'error'}</i>`;
        if (res && !res.success) toast(res.error);
        showInstalled();
      };
      box.appendChild(row);
    }
    if (!box.children.length) box.innerHTML = '<p class="hint">Nothing found for this version.</p>';
  } catch (e) { box.innerHTML = `<p class="hint">${esc(e)}</p>`; }
}
async function showInstalled() {
  const p = current(); const box = $('installed');
  if (!p) { box.innerHTML = ''; return; }
  const c = await ipcRenderer.invoke('instance:content', { profileId: p.id }) || {};
  const all = [...(c.mods || []), ...(c.resourcepacks || []), ...(c.shaderpacks || []), ...(c.datapacks || [])];
  box.innerHTML = all.length ? all.map(f => `<div class="item"><i class="material-icons">${f.enabled ? 'inventory_2' : 'block'}</i><span class="t"><b>${esc(f.name)}</b><small>${(f.size / 1048576).toFixed(1)} MB</small></span></div>`).join('')
    : '<p class="hint">Nothing added yet.</p>';
}

// ── bits ──
function sheet(html) { $('sheetBody').innerHTML = html; $('sheet').hidden = false; }
function closeSheet() { $('sheet').hidden = true; $('sheetBody').innerHTML = ''; }
$('sheet').onclick = (e) => { if (e.target === $('sheet')) closeSheet(); };
function toast(msg) {
  const t = document.createElement('div');
  t.textContent = msg;
  Object.assign(t.style, { position: 'fixed', left: '50%', bottom: '140px', transform: 'translateX(-50%)', background: '#000c', color: '#fff',
    padding: '10px 14px', borderRadius: '12px', zIndex: 20, maxWidth: '86%', fontSize: '13px' });
  document.body.appendChild(t);
  setTimeout(() => t.remove(), 3500);
}

(async () => {
  try { selected = localStorage.getItem('mobileSelected'); } catch { }
  await loadSettings();
  players = await ipcRenderer.invoke('get-players') || [];
  selectedPlayer = await ipcRenderer.invoke('get-selected-player');
  drawAccount();
  ipcRenderer.send('get-profiles');
})();
