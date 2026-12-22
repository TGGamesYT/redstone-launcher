// CurseForge files the launcher cannot download for you (the author has
// switched off downloads by other apps): which they are, a button to open
// each one's page in the browser, and the launcher watching the Downloads
// folder for them -- or a button to point at the file yourself. Lives in the
// shell, so it shows whichever page you are on; backend/main.js has the
// queue and the watching ("curse-manual").
(function () {
  const { ipcRenderer } = require('electron');
  const esc = (s) => String(s == null ? '' : s).replace(/[&<>"]/g, c => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  let ov = null, items = [], dismissed = false;

  function ensureStyle() {
    if (document.getElementById('curse-manual-style')) return;
    const s = document.createElement('style');
    s.id = 'curse-manual-style';
    s.textContent = `
      .cmx { max-width:640px; width:92%; display:flex; flex-direction:column; max-height:84vh; }
      .cmx .cmx-sub { margin:0 0 12px; opacity:0.85; font-size:13px; line-height:1.45; }
      .cmx .cmx-list { flex:1; min-height:0; overflow:auto; display:flex; flex-direction:column; gap:8px; }
      .cmx .cmx-item { display:flex; gap:12px; align-items:flex-start; padding:10px 12px; border-radius:var(--border-radius);
        background:rgba(255,255,255,0.05); border:1px solid var(--border-dark); }
      .cmx .cmx-item > .material-icons { font-size:22px; margin-top:1px; }
      .cmx .cmx-body { flex:1; min-width:0; }
      .cmx .cmx-t { font-weight:700; font-size:13px; }
      .cmx .cmx-f { font-size:12px; opacity:0.75; word-break:break-all; }
      .cmx .cmx-acts { display:flex; flex-wrap:wrap; gap:6px; margin-top:8px; }
      .cmx .cmx-acts button { padding:5px 10px; font-size:12px; }
      .cmx .cmx-state { font-size:12px; margin-top:6px; opacity:0.85; }
      .cmx .cmx-state.ok { color:#7ddc7d; opacity:1; }
      .cmx .cmx-state.bad { color:#ff9b8a; opacity:1; }
      @keyframes cmx-spin { to { transform: rotate(360deg); } }
      .cmx .cmx-spin { display:inline-block; animation:cmx-spin 1.2s linear infinite; font-size:14px; vertical-align:-3px; }
    `;
    document.head.appendChild(s);
  }

  function close() { if (ov) { ov.remove(); ov = null; } }

  function draw() {
    const waiting = items.filter(i => i.state === 'waiting');
    if (!items.length || (!waiting.length && !ov)) { close(); return; }
    if (!ov) {
      if (dismissed && waiting.length) dismissed = false;
      ensureStyle();
      ov = document.createElement('div');
      ov.className = 'modal-overlay active';
      ov.style.zIndex = 7100;
      ov.innerHTML = `
        <div class="modal-content cmx">
          <div class="modal-header"><h2>Download these yourself</h2><button class="modal-close" id="cmxX">✕</button></div>
          <p class="cmx-sub">These projects do not allow downloads from other apps, so CurseForge will not hand them to the launcher.
            Open each one's page and download it there: the launcher is watching your Downloads folder and puts each in
            place as soon as it has finished downloading. Or select the file, wherever it is.</p>
          <div class="cmx-list"></div>
          <div class="modal-actions"><button id="cmxDone">Close</button></div>
        </div>`;
      document.body.appendChild(ov);
      const hide = () => {
        dismissed = true;
        ipcRenderer.invoke('curse-manual:clear').catch(() => { });
        close();
      };
      ov.querySelector('#cmxX').onclick = hide;
      ov.querySelector('#cmxDone').onclick = hide;
    }
    const list = ov.querySelector('.cmx-list');
    list.innerHTML = '';
    for (const i of items) {
      const row = document.createElement('div');
      row.className = 'cmx-item';
      const icon = i.state === 'done' ? 'check_circle' : i.state === 'skipped' ? 'remove_circle_outline' : 'download';
      const state = i.state === 'done' ? '<div class="cmx-state ok">Got it, and put it in place.</div>'
        : i.state === 'skipped' ? '<div class="cmx-state">Skipped.</div>'
          : `<div class="cmx-state"><i class="material-icons cmx-spin">autorenew</i> Waiting for it in your Downloads folder…</div>`;
      row.innerHTML = `<i class="material-icons">${icon}</i><div class="cmx-body">
        <div class="cmx-t">${esc(i.title)}${i.where ? ` <span style="opacity:0.7;font-weight:400;">for ${esc(i.where)}</span>` : ''}</div>
        <div class="cmx-f">${esc(i.fileName || '')}</div>
        ${i.state === 'waiting' ? `<div class="cmx-acts"><button data-a="open">Open its page</button><button data-a="pick">Select the file…</button><button data-a="skip">Skip</button></div>` : ''}
        ${state}<div class="cmx-err cmx-state bad"${i.error ? '' : ' style="display:none"'}>${esc(i.error || '')}</div></div>`;
      const err = row.querySelector('.cmx-err');
      const say = (t) => { err.textContent = t; err.style.display = t ? '' : 'none'; };
      row.querySelectorAll('button[data-a]').forEach((b) => {
        b.onclick = async () => {
          const a = b.dataset.a;
          if (a === 'open') ipcRenderer.invoke('curse-manual:open', { key: i.key });
          else if (a === 'skip') ipcRenderer.invoke('curse-manual:skip', { key: i.key });
          else {
            const r = await ipcRenderer.invoke('curse-manual:pick', { key: i.key }).catch(e => ({ success: false, error: e.message }));
            if (r && r.mismatch) {
              const go = window.uiConfirm
                ? await window.uiConfirm(`${r.error}\n\nUse it anyway?`, { title: 'A different file', ok: 'Use it anyway' })
                : confirm(`${r.error}\n\nUse it anyway?`);
              if (go) {
                const u = await ipcRenderer.invoke('curse-manual:useAnyway', { key: i.key, file: r.file });
                if (!u || !u.success) say((u && u.error) || 'It could not be put in place.');
              }
            } else if (r && !r.success && !r.canceled) say(r.error || 'It could not be put in place.');
          }
        };
      });
      list.appendChild(row);
    }
  }

  ipcRenderer.on('curse-manual', (e, list) => {
    const before = new Set(items.filter(i => i.state === 'waiting').map(i => i.key));
    items = Array.isArray(list) ? list : [];
    // Something new to fetch opens it again after it was closed.
    if (items.some(i => i.state === 'waiting' && !before.has(i.key))) dismissed = false;
    if (dismissed && !ov) return;
    draw();
  });
  ipcRenderer.invoke('curse-manual:list').then((list) => { items = Array.isArray(list) ? list : []; if (items.some(i => i.state === 'waiting')) draw(); }).catch(() => { });

  window.CurseManual = { show: () => { dismissed = false; draw(); } };
})();
