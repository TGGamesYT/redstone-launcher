// The mod loader refused the mods it was given --
// one for another Minecraft version, something one of them needs is not
// there, two that will not run together. The loader says which in its log
// (backend/mod-resolution.js reads it), so rather than a crash report this
// shows each problem with what can be done about it, one click each, and a
// button that does the obvious thing for all of them.
//
//   ModResolve.open(info, { onShowLog })   info is { profileId, name, modIssues }
(function () {
  const { ipcRenderer } = require('electron');
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

  function ensureStyle() {
    if (document.getElementById('mod-resolve-style')) return;
    const s = document.createElement('style');
    s.id = 'mod-resolve-style';
    s.textContent = `
      .mrv { max-width:720px; width:92%; display:flex; flex-direction:column; max-height:84vh; }
      .mrv .mrv-sub { margin:0 0 12px; opacity:0.85; font-size:13px; }
      .mrv .mrv-list { flex:1; min-height:0; overflow:auto; display:flex; flex-direction:column; gap:8px; }
      .mrv .mrv-item { display:flex; gap:12px; align-items:flex-start; padding:10px 12px; border-radius:var(--border-radius);
        background:rgba(255,255,255,0.05); border:1px solid var(--border-dark); }
      .mrv .mrv-item > .material-icons { font-size:22px; opacity:0.9; margin-top:1px; }
      .mrv .mrv-body { flex:1; min-width:0; }
      .mrv .mrv-what { font-size:13px; line-height:1.4; }
      .mrv .mrv-what b { font-weight:700; }
      .mrv .mrv-acts { display:flex; flex-wrap:wrap; gap:6px; margin-top:8px; }
      .mrv .mrv-acts button { padding:5px 10px; font-size:12px; }
      .mrv .mrv-said { margin-top:6px; font-size:12px; opacity:0.85; }
      .mrv .mrv-said.ok { color:#7ddc7d; opacity:1; }
      .mrv .mrv-said.bad { color:#ff9b8a; opacity:1; }
      .mrv .mrv-item.done { opacity:0.6; }
      .mrv .mrv-auto { display:flex; align-items:center; gap:6px; font-size:12px; margin-top:10px; opacity:0.9; cursor:pointer; }
      @keyframes mrv-spin { to { transform: rotate(360deg); } }
      .mrv .mrv-spin { display:inline-block; animation:mrv-spin 0.9s linear infinite; }
    `;
    document.head.appendChild(s);
  }

  // "any 26.4.x version" -> "26.4.x"; "version 2.0 or later" -> "2.0 or later".
  const range = (n) => String(n || '').replace(/^any\s+/, '').replace(/\s*version$/, '').replace(/^version\s+/, '').trim() || 'any version';
  // One sentence a person can read, and the buttons for it.
  function describe(x, version) {
    const mod = `<b>${esc(x.modName || x.modId)}</b>${x.modVersion ? ' ' + esc(x.modVersion) : ''}`;
    const dep = `<b>${esc(x.depName || x.depId)}</b>`;
    switch (x.kind) {
      case 'wrong-game':
        return {
          icon: 'update',
          text: `${mod} is made for Minecraft ${esc(range(x.need))}; this instance is ${esc(x.present || version)}.`,
          acts: [['replace', 'mod', `Use its build for ${esc(x.present || version)}`], ['disable', 'mod', 'Switch it off']],
        };
      case 'missing':
        return {
          icon: 'extension_off',
          text: `${mod} needs ${dep} (${esc(range(x.need))}), which is not installed.`,
          acts: [['install', 'dep', `Install ${esc(x.depName || x.depId)}`], ['disable', 'mod', `Switch off ${esc(x.modName || x.modId)}`]],
        };
      case 'wrong-dep':
        return {
          icon: 'sync_problem',
          text: `${mod} needs ${dep} ${esc(range(x.need))}, but ${esc(x.present)} is installed.`,
          acts: [['update', 'dep', `Update ${esc(x.depName || x.depId)}`], ['replace', 'mod', `Use another build of ${esc(x.modName || x.modId)}`], ['disable', 'mod', `Switch off ${esc(x.modName || x.modId)}`]],
        };
      default:
        return {
          icon: 'block',
          text: `${mod} will not run beside ${dep} ${esc(x.present || '')}.`,
          acts: [['disable', 'mod', `Switch off ${esc(x.modName || x.modId)}`], ['disable', 'dep', `Switch off ${esc(x.depName || x.depId)}`]],
        };
    }
  }

  async function open(info, opts = {}) {
    ensureStyle();
    const issues = info.modIssues || [];
    let version = '';
    try { const p = await ipcRenderer.invoke('get-profile-by-id', info.profileId); version = (p && p.version) || ''; } catch { }
    let auto = false;
    try { auto = !!(await ipcRenderer.invoke('get-setting', 'autoFixMods')); } catch { }

    const ov = document.createElement('div');
    ov.className = 'modal-overlay active';
    ov.style.zIndex = 7000;
    ov.innerHTML = `
      <div class="modal-content mrv">
        <div class="modal-header">
          <h2>${esc(info.name)}: the mods do not fit together</h2>
          <button class="modal-close" id="mrvX">✕</button>
        </div>
        <p class="mrv-sub">The mod loader will not load them, and says why in its own window. Fix each one here, or let the launcher do it; Launch again closes that window and starts it again.</p>
        <div class="mrv-list"></div>
        <label class="mrv-auto"><input type="checkbox" id="mrvAuto"${auto ? ' checked' : ''}> Fix problems like these by myself next time, without asking</label>
        <div class="modal-actions">
          <button id="mrvLog">Show the log</button>
          <button id="mrvAll" title="Swap, install or switch off whatever each problem needs">Fix all</button>
          <button id="mrvAgain" disabled>Launch again</button>
          <button id="mrvClose">Close</button>
        </div>
      </div>`;
    document.body.appendChild(ov);
    const list = ov.querySelector('.mrv-list');
    const again = ov.querySelector('#mrvAgain');
    const rows = issues.map((x) => {
      const d = describe(x, version);
      const row = document.createElement('div');
      row.className = 'mrv-item';
      row.innerHTML = `<i class="material-icons">${d.icon}</i><div class="mrv-body"><div class="mrv-what">${d.text}</div>
        <div class="mrv-acts">${d.acts.map(([a, t, label], i) => `<button data-i="${i}">${label}</button>`).join('')}</div>
        <div class="mrv-said"></div></div>`;
      list.appendChild(row);
      const said = row.querySelector('.mrv-said');
      const buttons = [...row.querySelectorAll('.mrv-acts button')];
      const run = async (action, target) => {
        buttons.forEach(b => { b.disabled = true; });
        said.className = 'mrv-said';
        said.innerHTML = '<i class="material-icons mrv-spin" style="font-size:14px;vertical-align:-3px;">autorenew</i> Working…';
        let r;
        try { r = await ipcRenderer.invoke('mods:fixIssue', { profileId: info.profileId, issue: x, action, target }); }
        catch (e) { r = { success: false, said: e.message }; }
        said.textContent = (r && r.said) || (r && r.success ? 'Done.' : 'That did not work.');
        said.className = 'mrv-said ' + (r && r.success ? 'ok' : 'bad');
        if (r && r.success) { row.classList.add('done'); again.disabled = false; }
        else buttons.forEach(b => { b.disabled = false; });
        return r;
      };
      buttons.forEach((b) => { const [a, t] = d.acts[+b.dataset.i]; b.onclick = () => run(a, t); });
      return { row, run, issue: x };
    });

    const close = () => ov.remove();
    ov.querySelector('#mrvX').onclick = close;
    ov.querySelector('#mrvClose').onclick = close;
    ov.querySelector('#mrvAuto').onchange = (e) => ipcRenderer.invoke('set-setting', 'autoFixMods', !!e.target.checked).catch(() => { });
    ov.querySelector('#mrvLog').onclick = () => { if (opts.onShowLog) opts.onShowLog(); };
    again.onclick = () => {
      close();
      ipcRenderer.invoke('instance:relaunch', { profileId: info.profileId }).catch(() => { });
    };
    const fixAll = async () => {
      const allBtn = ov.querySelector('#mrvAll');
      allBtn.disabled = true;
      for (const r of rows) if (!r.row.classList.contains('done')) await r.run('auto');
      allBtn.disabled = false;
    };
    ov.querySelector('#mrvAll').onclick = fixAll;
    if (auto) fixAll();
    return ov;
  }

  window.ModResolve = { open, describe };
})();
