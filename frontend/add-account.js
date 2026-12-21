// Adding an account: the accounts page's own dialog, now that there is no
// accounts page. Loaded by the shell, so it opens over whatever page is in
// the frame -- from "Add account" in the accounts drop-down, and from every
// "Sign in" a page offers (openAccounts(true) in sidebar.js reaches it).
//
// The same two steps the page had. First, accounts already signed in to
// another launcher on this computer, a card each with the skin standing in
// it: somebody who has used another launcher should not have to sign in again
// for an account the launcher can see. Then, or with none of those, the
// sign-in itself: Premium (a QR code and a code to enter, or a browser
// window) or Offline where offline accounts are allowed.
(function () {
  if (window.AddAccount) return;
  const { ipcRenderer, shell } = require('electron');

  const style = document.createElement('style');
  style.id = 'add-account-style';
  style.textContent = `
    .playerModal {
      display: none; position: fixed;
      /* Content area only -- the title bar and sidebar stay sharp and usable. */
      top: 38px; left: 70px; right: 0; bottom: 0;
      background: rgba(0, 0, 0, 0.5);
      backdrop-filter: blur(5px); -webkit-backdrop-filter: blur(5px);
      z-index: 7300;
      justify-content: center; align-items: center;
      border-top-left-radius: var(--border-radius);
    }
    .playerModal.show { display: flex; }
    .playerModal .modal-content {
      background: var(--third-color); padding: 20px; border-radius: var(--border-radius);
      /* Wide enough for the QR code from the start, so the dialog does not
         jump sideways the moment the code arrives. */
      width: 340px; box-sizing: border-box;
    }
    /* The premium half keeps the room the QR code needs whether it is
       showing or not, for the same reason. */
    #premInfo { min-height: 312px; }
    #premInfo[style*="display: none"] { min-height: 0; }
    #qrContainer { display: flex; flex-direction: column; align-items: center; justify-content: center; }
    #qrStatus { min-height: 18px; }
    .playerModal .modal-content > .modal-actions { margin-top: 14px; flex-wrap: wrap; }
    .playerModal .modal-content > .modal-actions button { flex: 1 1 auto; min-width: 96px; white-space: nowrap; }
    .playerModal label { display: block; margin-top: 10px; }
    .playerModal button { margin-top: 15px; }
    .playerModal .account-type-choice { display: flex; flex-direction: column; gap: 6px; margin: 10px 0; }
    .playerModal .type-option {
      display: flex; justify-content: space-between; align-items: center; cursor: pointer;
      padding: 8px 12px; margin: 0; background: var(--secondary-color); border-radius: var(--border-radius);
    }
    /* A plain radio: the launcher's text-field look (full width, a track
       under it) is for typing into, and stretched these into sliders. */
    .playerModal .type-option input[type="radio"] { margin: 0; width: 16px; height: 16px; flex: 0 0 16px; padding: 0;
      border: none; background: none; box-shadow: none; appearance: auto; -webkit-appearance: radio; accent-color: var(--base-color); }
    .ip-cards {
      display: grid; grid-template-columns: repeat(auto-fit, minmax(150px, 1fr)); gap: 12px;
      max-height: 54vh; overflow-y: auto; padding: 2px;
    }
    .ip-card {
      display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 12px 10px; cursor: pointer;
      background: linear-gradient(135deg, color-mix(in srgb, var(--secondary-color) 50%, black) 0%, var(--menu-bg) 100%);
      border: 2px solid var(--border-dark); border-radius: var(--border-radius); transition: var(--smooth-transition);
    }
    .ip-card:hover { border-color: var(--base-color); }
    /* A player render is about twice as tall as it is wide; skinview3d owns
       the canvas's size, so it is not forced from here. */
    .ip-card .ip-shot { width: 110px; height: 210px; flex: 0 0 210px; display: flex; align-items: center; justify-content: center; }
    .ip-card .ip-shot canvas { display: block; }
    .ip-card .ip-shot:empty { display: none; }
    .ip-card .ip-name { font-size: 14px; word-break: break-word; text-align: center; }
    .ip-card .ip-from { font-size: 10px; opacity: 0.6; text-transform: uppercase; letter-spacing: 0.04em; }`;
  document.head.appendChild(style);

  const host = document.createElement('div');
  host.innerHTML = `
  <div id="playerModal" class="playerModal">
    <div class="modal-content" role="dialog" aria-modal="true">
      <h3>Add New Player</h3>
      <div class="account-type-choice">
        <label class="type-option"><span>Premium</span>
          <input type="radio" name="playerType" value="premium" checked></label>
        <label class="type-option" id="offlineOption"><span>Offline</span>
          <input type="radio" name="playerType" value="cracked"></label>
      </div>
      <div id="crackedNameContainer">
        <label>Username:
          <input type="text" id="crackedNameInput" placeholder="Steve" maxlength="16">
        </label>
      </div>
      <div id="premInfo">
        <div id="qrStartArea">
          <label>Sign in with your Microsoft account by scanning a QR code, or use a browser window.</label>
        </div>
        <div id="qrContainer" style="display:none; text-align:center;">
          <img id="qrImage" alt="Login QR code"
            style="width:200px; height:200px; background:#fff; padding:6px; border-radius:6px; object-fit:contain;" />
          <p style="margin:8px 0 2px;">Scan the QR code, or open
            <a id="qrLink" href="#" style="color:var(--text-color); text-decoration:underline; cursor:pointer;"></a>
          </p>
          <p style="margin:2px 0;">and enter code: <strong id="qrCode"></strong></p>
          <p id="qrStatus" style="opacity:0.8; font-size:13px; margin-top:8px;"></p>
        </div>
      </div>
      <div class="modal-actions">
        <button id="submitPlayerBtn">Add Player</button>
        <button id="useBrowserLogin">Browser</button>
        <button id="cancelPlayerBtn">Cancel</button>
      </div>
    </div>
  </div>
  <div id="importPlayerModal" class="playerModal">
    <div class="modal-content" role="dialog" aria-modal="true" style="width:min(640px, 92vw); max-width:none;">
      <h3 id="importPlayerTitle">Sign in as</h3>
      <p id="importPlayerSub" style="opacity:0.8; font-size:13px; margin:0 0 12px;"></p>
      <div id="importPlayerList" class="ip-cards"></div>
      <div class="modal-actions">
        <button id="importPlayerOther">Use another account</button>
        <button id="importPlayerCancel">Cancel</button>
      </div>
    </div>
  </div>`;
  const $ = (id) => host.querySelector('#' + id) || document.getElementById(id);
  const playerModal = $('playerModal');
  const importModal = $('importPlayerModal');
  const crackedNameContainer = $('crackedNameContainer');
  const premInfo = $('premInfo');
  const crackedNameInput = $('crackedNameInput');
  const submitPlayerBtn = $('submitPlayerBtn');
  const typeNow = () => (playerModal.querySelector('input[name="playerType"]:checked') || {}).value || 'premium';
  let qrLoginActive = false;

  function resetQrUi() {
    $('qrStartArea').style.display = 'block';
    $('qrContainer').style.display = 'none';
    $('qrImage').src = '';
  }

  function stopQr() {
    if (qrLoginActive) { qrLoginActive = false; ipcRenderer.send('cancel-qr-login'); }
  }

  function startQrLogin() {
    qrLoginActive = true;
    $('qrStartArea').style.display = 'none';
    $('qrContainer').style.display = '';
    $('qrImage').src = '';
    $('qrCode').textContent = '';
    $('qrStatus').textContent = 'Generating a sign-in code...';
    ipcRenderer.send('login-microsoft-qr');
  }

  // Premium shows the QR code straight away, Offline the username.
  function applyTypeUI() {
    if (typeNow() === 'premium') {
      crackedNameContainer.style.display = 'none';
      premInfo.style.display = 'block';
      submitPlayerBtn.style.display = 'none';
      if (!qrLoginActive) startQrLogin();
    } else {
      crackedNameContainer.style.display = 'block';
      premInfo.style.display = 'none';
      submitPlayerBtn.style.display = '';
      stopQr();
      resetQrUi();
      setTimeout(() => crackedNameInput.focus(), 0);
    }
  }

  async function updatePlayerModal() {
    let allowed = false;
    try { allowed = !!(await ipcRenderer.invoke('are-crackeds-allowed')); } catch { }
    $('offlineOption').style.display = allowed ? '' : 'none';
    if (!allowed) playerModal.querySelector('input[name="playerType"][value="premium"]').checked = true;
    resetQrUi();
    applyTypeUI();
  }

  function closePlayerModal() {
    stopQr();
    resetQrUi();
    playerModal.classList.remove('show');
    crackedNameInput.value = '';
  }

  async function openSignInModal() {
    playerModal.querySelector('input[name="playerType"][value="premium"]').checked = true;
    playerModal.classList.add('show');
    await updatePlayerModal();
  }

  ipcRenderer.on('qr-login-update', (_e, data) => {
    if (!data || (!qrLoginActive && data.status !== 'success')) return;
    const status = $('qrStatus');
    if (data.status === 'pending') {
      $('qrImage').src = data.qr;
      const link = $('qrLink');
      link.textContent = data.verificationUri;
      link.onclick = (ev) => { ev.preventDefault(); try { shell.openExternal(data.link); } catch { } };
      $('qrCode').textContent = data.userCode;
      status.textContent = 'Waiting for you to finish signing in...';
    } else if (data.status === 'success') {
      if (!playerModal.classList.contains('show')) return;
      qrLoginActive = false;
      status.textContent = `Signed in as ${data.username}!`;
      ipcRenderer.send('get-players');
      setTimeout(() => closePlayerModal(), 900);
    } else if (data.status === 'error') {
      status.textContent = 'Error: ' + data.error;
    } else if (data.status === 'cancelled') {
      qrLoginActive = false;
    }
  });

  host.querySelectorAll('input[name="playerType"]').forEach(r => r.addEventListener('change', applyTypeUI));
  $('useBrowserLogin').onclick = (e) => {
    e.preventDefault();
    stopQr();
    ipcRenderer.send('login-microsoft');
    closePlayerModal();
  };
  $('cancelPlayerBtn').onclick = closePlayerModal;
  const addOffline = () => {
    const name = crackedNameInput.value.trim();
    if (!/^\w{3,16}$/.test(name)) {
      crackedNameInput.style.borderColor = '#e04040';
      crackedNameInput.focus();
      if (window.notify) window.notify('3 to 16 letters, numbers or underscores', 'error');
      return;
    }
    crackedNameInput.style.borderColor = '';
    ipcRenderer.send('create-cracked-player', name);
    closePlayerModal();
  };
  submitPlayerBtn.onclick = () => { if (typeNow() === 'cracked') addOffline(); else startQrLogin(); };
  crackedNameInput.onkeydown = (e) => { if (e.key === 'Enter') addOffline(); };

  // ── Accounts already signed in elsewhere ──────────────────────────────────
  let viewers = [];
  function closeImportPlayerModal() {
    for (const v of viewers) { try { v.dispose(); } catch { } }
    viewers = [];
    importModal.classList.remove('show');
    $('importPlayerList').innerHTML = '';
  }

  // The skin renderer, loaded the first time a card wants it: the shell does
  // not otherwise need it.
  let renderer = null;
  function loadRenderer() {
    if (renderer) return renderer;
    const load = (src) => new Promise((res) => {
      if (document.querySelector(`script[src="${src}"]`)) return res();
      const s = document.createElement('script');
      s.src = src; s.onload = res; s.onerror = res;
      document.head.appendChild(s);
    });
    renderer = (async () => {
      if (typeof skinview3d === 'undefined') await load('skinview3d.bundle.js');
      if (!window.GenderRender) await load('gender-render.js');
    })();
    return renderer;
  }

  function openImportPlayerModal(accounts) {
    const list = $('importPlayerList');
    const one = accounts.length === 1;
    $('importPlayerTitle').textContent = one ? `Sign in as ${accounts[0].username}?` : 'Sign in as';
    $('importPlayerSub').textContent = one
      ? 'This account is already signed in elsewhere on this computer.'
      : `${accounts.length} accounts are already signed in elsewhere on this computer.`;
    list.innerHTML = '';
    for (const a of accounts) {
      const card = document.createElement('div');
      card.className = 'ip-card';
      const shot = document.createElement('div');
      shot.className = 'ip-shot';
      const name = document.createElement('div');
      name.className = 'ip-name';
      name.textContent = a.username;
      card.append(shot, name);
      if (a.source) {
        const from = document.createElement('div');
        from.className = 'ip-from';
        from.textContent = a.source;
        card.appendChild(from);
      }
      card.onclick = async () => {
        card.style.opacity = '0.5';
        card.style.pointerEvents = 'none';
        const r = await ipcRenderer.invoke('import:accountsAdd', { accounts: [a] }).catch(e => ({ success: false, error: e.message }));
        closeImportPlayerModal();
        if (!r || !r.success) {
          const msg = 'That account could not be brought in: ' + ((r && r.error) || 'unknown error');
          if (window.uiAlert) await window.uiAlert(msg, { title: 'Could not sign in' });
          else if (window.notify) window.notify(msg, 'error');
          return openSignInModal();
        }
        if (window.notify) window.notify(`Signed in as ${a.username}`, 'success');
        ipcRenderer.send('get-players');
      };
      list.appendChild(card);
      // The skin, standing in the card, looked up after the card exists so
      // one slow lookup does not hold the list up.
      (async () => {
        try {
          const skin = await ipcRenderer.invoke('head:skin', { uuid: a.uuid || null, name: a.username });
          if (!shot.isConnected || !skin || !skin.base64) return;
          await loadRenderer();
          if (!shot.isConnected || typeof skinview3d === 'undefined') return;
          const canvas = document.createElement('canvas');
          shot.appendChild(canvas);
          const v = new skinview3d.SkinViewer({ canvas, width: 110, height: 210 });
          if (window.GenderRender) window.GenderRender.attach(v, { uuid: a.uuid || null, name: a.username });
          viewers.push(v);
          v.zoom = 0.9;
          v.autoRotate = false;
          // The card is one button: the figure is a picture, not something
          // to drag.
          try { v.controls.enabled = false; } catch { }
          try { v.playerObject.rotation.y = -0.4; } catch { }
          await v.loadSkin('data:image/png;base64,' + skin.base64, { model: skin.slim ? 'slim' : 'default' });
          if (skin.capeUrl) { try { await v.loadCape(skin.capeUrl); } catch { } }
        } catch { /* a card without a figure is still a card */ }
      })();
    }
    $('importPlayerOther').onclick = () => { closeImportPlayerModal(); openSignInModal(); };
    $('importPlayerCancel').onclick = closeImportPlayerModal;
    importModal.classList.add('show');
  }

  // Click outside the dialog, or Escape: closed, as the page's were.
  for (const m of [playerModal, importModal]) {
    m.addEventListener('mousedown', (e) => {
      if (e.target !== m) return;
      if (m === playerModal) closePlayerModal(); else closeImportPlayerModal();
    });
  }
  document.addEventListener('keydown', (e) => {
    if (e.key !== 'Escape') return;
    if (playerModal.classList.contains('show')) closePlayerModal();
    else if (importModal.classList.contains('show')) closeImportPlayerModal();
  });

  // Accounts already signed in elsewhere first; the sign-in when there are
  // none (or none not added already).
  async function open() {
    if (playerModal.classList.contains('show') || importModal.classList.contains('show')) return;
    let importable = [];
    try {
      const found = await ipcRenderer.invoke('import:accounts');
      importable = (found || []).filter(a => a && a.username && !a.already);
    } catch { }
    if (importable.length) return openImportPlayerModal(importable);
    await openSignInModal();
  }

  const mount = () => document.body.append(...host.children);
  if (document.body) mount(); else document.addEventListener('DOMContentLoaded', mount);
  window.AddAccount = { open, close() { closePlayerModal(); closeImportPlayerModal(); } };
})();
