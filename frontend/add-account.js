// Adding an account, from anywhere: "Add account" in the accounts drop-down
// and every "Sign in" a page offers (openAccounts(true) in sidebar.js) open
// it, over whatever page is showing. Loaded by the shell.
//
// One window, three ways in, chosen along the top:
//
//   Microsoft          a QR code and a code to type at microsoft.com/link on
//                      any phone or computer -- started the moment the tab
//                      is shown, given up when it is left -- or a browser
//                      window on this one.
//   On this computer   accounts already signed in to another launcher here,
//                      a card each with the skin standing in it; first when
//                      there are any, because signing in again for an
//                      account the launcher can see is work for nothing.
//   Offline            a name, with the head it will have, where offline
//                      accounts are allowed.
(function () {
  if (window.AddAccount) return;
  const { ipcRenderer, shell } = require('electron');
  let win = null;

  async function open() {
    if (!window.AccountUI) return;
    if (win && win.ov.isConnected) return;
    const f = window.AccountUI.frame({ icon: 'person_add', title: 'Add an account', sub: 'Sign in with Microsoft, bring one in from another launcher, or play offline.' });
    win = f;
    f.ov.id = 'acxAdd';
    const tabs = document.createElement('div');
    tabs.className = 'acx-tabs';
    const body = document.createElement('div');
    body.className = 'acx-body';
    const foot = document.createElement('div');
    foot.className = 'acx-foot modal-actions';
    foot.innerHTML = '<span class="hint"></span><button class="acx-ghost" id="acxCancel">Cancel</button>';
    f.card.append(tabs, body, foot);
    foot.querySelector('#acxCancel').onclick = f.close;
    const hint = foot.querySelector('.hint');

    let pane = null, qr = { active: false };
    const stopQr = () => { if (qr.active) { qr.active = false; ipcRenderer.send('cancel-qr-login'); } };
    f.onClose = () => { stopQr(); ipcRenderer.removeListener('qr-login-update', onQr); viewers.forEach(v => { try { v.dispose(); } catch { } }); win = null; };

    let offlineAllowed = false, found = [];
    try { offlineAllowed = !!(await ipcRenderer.invoke('are-crackeds-allowed')); } catch { }
    try { found = ((await ipcRenderer.invoke('import:accounts')) || []).filter(a => a && a.username && !a.already); } catch { }
    if (!f.ov.isConnected) return;

    const PANES = [
      { id: 'ms', icon: 'window', label: 'Microsoft' },
      ...(found.length ? [{ id: 'found', icon: 'devices', label: 'On this computer', n: found.length }] : []),
      ...(offlineAllowed ? [{ id: 'offline', icon: 'person_off', label: 'Offline' }] : []),
    ];
    for (const p of PANES) {
      const b = document.createElement('button');
      b.className = 'acx-tab';
      b.dataset.pane = p.id;
      b.innerHTML = `<i class="material-icons">${p.icon}</i><span></span>${p.n ? `<span class="n">${p.n}</span>` : ''}`;
      b.querySelector('span').textContent = p.label;
      b.onclick = () => show(p.id);
      tabs.appendChild(b);
    }
    if (PANES.length < 2) tabs.style.display = 'none';

    function show(id) {
      if (pane === id) return;
      if (pane === 'ms') stopQr();
      pane = id;
      for (const b of tabs.children) b.classList.toggle('on', b.dataset.pane === id);
      body.innerHTML = '';
      viewers.forEach(v => { try { v.dispose(); } catch { } });
      viewers = [];
      if (id === 'ms') paneMicrosoft();
      else if (id === 'found') paneFound();
      else paneOffline();
    }

    // ── Microsoft ──
    let ms = null;
    function paneMicrosoft() {
      hint.textContent = 'Nothing is typed into the launcher: you sign in on Microsoft\'s own page.';
      body.innerHTML = `<div class="acx-ms">
          <div class="acx-qr" id="acxQr"><div class="spin"></div></div>
          <ol class="acx-steps">
            <li><div class="what">Scan the code, or on any phone or computer open
              <span class="acx-chip" id="acxLink" title="Open it here"><i class="material-icons">open_in_new</i><span>microsoft.com/link</span></span></div></li>
            <li><div class="what">Enter this code
              <span class="acx-chip" id="acxCodeChip" title="Copy"><span class="acx-code" id="acxCode">········</span><i class="material-icons">content_copy</i></span></div></li>
            <li><div class="what">Sign in, and this window finishes by itself.
              <div class="acx-status" id="acxStatus"><span class="spin"></span><span class="t">Getting a code…</span></div></div></li>
          </ol>
        </div>
        <div class="acx-or">or</div>
        <button class="acx-wide acx-ghost" id="acxBrowser"><i class="material-icons">open_in_browser</i> Sign in with a browser window on this computer</button>`;
      ms = {
        qr: body.querySelector('#acxQr'), link: body.querySelector('#acxLink'), code: body.querySelector('#acxCode'),
        codeChip: body.querySelector('#acxCodeChip'), status: body.querySelector('#acxStatus'),
      };
      body.querySelector('#acxBrowser').onclick = () => { stopQr(); ipcRenderer.send('login-microsoft'); f.close(); };
      startQr();
    }
    function startQr() {
      stopQr();
      qr = { active: true };
      setStatus('busy', 'Getting a code…');
      ipcRenderer.send('login-microsoft-qr');
    }
    function setStatus(kind, text, retry) {
      if (!ms) return;
      ms.status.className = 'acx-status' + (kind === 'ok' ? ' ok' : kind === 'bad' ? ' bad' : '');
      ms.status.innerHTML = kind === 'busy' ? '<span class="spin"></span><span class="t"></span>'
        : `<i class="material-icons" style="font-size:16px;">${kind === 'ok' ? 'check_circle' : 'error'}</i><span class="t"></span>`;
      ms.status.querySelector('.t').textContent = text;
      if (retry) {
        const b = document.createElement('button');
        b.textContent = 'Try again';
        b.style.cssText = 'margin:0 0 0 6px; padding:3px 10px; font-size:11px;';
        b.onclick = startQr;
        ms.status.appendChild(b);
      }
    }
    function onQr(_e, d) {
      if (!d || pane !== 'ms' || !ms) return;
      if (!qr.active && d.status !== 'success') return;
      if (d.status === 'pending') {
        ms.qr.innerHTML = '';
        const img = document.createElement('img'); img.src = d.qr; img.alt = 'Sign-in code';
        ms.qr.appendChild(img);
        ms.link.querySelector('span').textContent = String(d.verificationUri || 'microsoft.com/link').replace(/^https?:\/\/(www\.)?/, '');
        ms.link.onclick = () => { try { shell.openExternal(d.link || d.verificationUri); } catch { } };
        ms.code.textContent = d.userCode;
        ms.codeChip.onclick = () => { try { navigator.clipboard.writeText(d.userCode); if (window.notify) window.notify('Code copied', 'success'); } catch { } };
        setStatus('busy', 'Waiting for you to sign in…');
      } else if (d.status === 'success') {
        qr.active = false;
        setStatus('ok', `Signed in as ${d.username}`);
        ipcRenderer.send('get-players');
        if (window.notify) window.notify(`Signed in as ${d.username}`, 'success');
        setTimeout(f.close, 900);
      } else if (d.status === 'error') {
        qr.active = false;
        setStatus('bad', 'Could not sign in: ' + (d.error || 'unknown error'), true);
      } else if (d.status === 'cancelled') {
        qr.active = false;
      }
    }
    ipcRenderer.on('qr-login-update', onQr);

    // ── On this computer ──
    let viewers = [];
    function paneFound() {
      hint.textContent = 'Signed in to another launcher on this computer. Click one to add it.';
      const grid = document.createElement('div');
      grid.className = 'acx-found';
      body.appendChild(grid);
      for (const a of found) {
        const card = document.createElement('div');
        card.className = 'acx-card';
        card.innerHTML = '<span class="add">Add</span><div class="shot"><img alt=""></div><div class="nm"></div><div class="src"></div>';
        card.querySelector('.nm').textContent = a.username;
        card.querySelector('.src').textContent = [a.source, a.offline ? 'offline' : null].filter(Boolean).join(' · ');
        const face = card.querySelector('.shot img');
        if (window.setPlayerHead) window.setPlayerHead(face, { uuid: a.uuid || null, name: a.username, size: 64, offline: !!a.offline });
        card.onclick = async () => {
          card.classList.add('busy');
          const r = await ipcRenderer.invoke('import:accountsAdd', { accounts: [a] }).catch(e => ({ success: false, error: e.message }));
          if (!r || !r.success) {
            card.classList.remove('busy');
            if (window.notify) window.notify('That account could not be added: ' + ((r && r.error) || 'unknown error'), 'error');
            return;
          }
          if (window.notify) window.notify(`Added ${a.username}`, 'success');
          ipcRenderer.send('get-players');
          f.close();
        };
        grid.appendChild(card);
        // The skin, standing, once there is one to show.
        (async () => {
          try {
            const [skin] = await Promise.all([ipcRenderer.invoke('head:skin', { uuid: a.uuid || null, name: a.username }), window.AccountUI.loadRenderer()]);
            if (!card.isConnected || !skin || !skin.base64 || typeof skinview3d === 'undefined') return;
            const canvas = document.createElement('canvas');
            const v = new skinview3d.SkinViewer({ canvas, width: 110, height: 190 });
            if (window.GenderRender) window.GenderRender.attach(v, { uuid: a.uuid || null, name: a.username });
            viewers.push(v);
            v.zoom = 0.9; v.autoRotate = false;
            try { v.controls.enabled = false; } catch { }
            try { v.playerObject.rotation.y = -0.4; } catch { }
            await v.loadSkin('data:image/png;base64,' + skin.base64, { model: skin.slim ? 'slim' : 'default' });
            if (skin.capeUrl) { try { await v.loadCape(skin.capeUrl); } catch { } }
            if (card.isConnected) face.replaceWith(canvas); else v.dispose();
          } catch { /* the face will do */ }
        })();
      }
    }

    // ── Offline ──
    function paneOffline() {
      hint.textContent = 'An offline account plays singleplayer and servers that do not check accounts.';
      body.innerHTML = `<div class="acx-off">
          <img alt="" id="acxOfflineHead">
          <div class="what">
            <input id="acxOfflineName" placeholder="Name" maxlength="16" autocomplete="off" spellcheck="false">
            <div class="rule" id="acxOfflineRule">3 to 16 letters, numbers or underscores.</div>
            <button class="acx-primary" id="acxOfflineAdd" style="align-self:flex-start; margin:0;" disabled>Add offline account</button>
          </div>
        </div>`;
      const input = body.querySelector('#acxOfflineName');
      const head = body.querySelector('#acxOfflineHead');
      const rule = body.querySelector('#acxOfflineRule');
      const add = body.querySelector('#acxOfflineAdd');
      const paintHead = () => { if (window.setPlayerHead) window.setPlayerHead(head, { name: input.value.trim() || 'Steve', size: 84, offline: true }); };
      paintHead();
      let t = 0;
      input.oninput = () => {
        const ok = /^\w{3,16}$/.test(input.value.trim());
        add.disabled = !ok;
        rule.classList.toggle('bad', !!input.value.trim() && !ok);
        clearTimeout(t); t = setTimeout(paintHead, 250);
      };
      const go = () => {
        const name = input.value.trim();
        if (!/^\w{3,16}$/.test(name)) { rule.classList.add('bad'); input.focus(); return; }
        ipcRenderer.send('create-cracked-player', name);
        if (window.notify) window.notify(`Added ${name}`, 'success');
        f.close();
      };
      add.onclick = go;
      input.onkeydown = (e) => { if (e.key === 'Enter') go(); };
      setTimeout(() => input.focus(), 30);
    }

    show(found.length ? 'found' : 'ms');
  }

  window.AddAccount = { open, close() { if (win) win.close(); } };
})();
