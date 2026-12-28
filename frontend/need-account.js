// "You need an account to play", where it is needed.
//
// Play used to say "Select a player first!" on its own button and do nothing
// else -- with no account at all there was nothing to select, and nothing
// said where to get one. This is what every Play button asks instead:
//
//   await NeedAccount.ensure()   -> the player id to launch as, or null
//
// No accounts: a prompt to sign in (or Later). Accounts but none picked: the
// first one is picked and used, as the sidebar would show it. Also used at the
// end of the first-run setup (onboarding.js), so it is not possible to finish
// setting up without having been asked.
(function () {
  if (window.NeedAccount) return;
  const { ipcRenderer } = require('electron');

  function style() {
    if (document.getElementById('need-account-style')) return;
    const s = document.createElement('style');
    s.id = 'need-account-style';
    s.textContent = `
      .na-overlay { position: fixed; inset: var(--bar-top,38px) 0 var(--bar-bottom,0px) var(--bar-left,70px); z-index: 9200; display: flex; align-items: center; justify-content: center;
        background: rgba(0,0,0,0.55); animation: naFade 0.15s ease; }
      @keyframes naFade { from { opacity: 0 } to { opacity: 1 } }
      .na-card { width: min(440px, 90vw); padding: 22px 24px; border-radius: var(--border-radius, 16px); text-align: center;
        background: var(--menu-bg, #2a1010); color: var(--text-color, #fff); border: 1px solid var(--border-dark, #000);
        font-family: var(--text-font, sans-serif); box-shadow: 0 10px 40px rgba(0,0,0,0.5); }
      .na-card h2 { margin: 0 0 10px; font-size: 1.15em; }
      .na-card p { margin: 0 0 18px; font-size: 13px; opacity: 0.85; line-height: 1.6; }
      .na-actions { display: flex; gap: 8px; justify-content: center; }
      .na-actions button { font-family: inherit; padding: 8px 18px; border-radius: var(--border-radius, 16px); cursor: pointer;
        border: 1px solid color-mix(in srgb, var(--text-color, #fff) 16%, transparent);
        background: color-mix(in srgb, var(--text-color, #fff) 10%, var(--menu-bg, #2a1010)); color: inherit; }
      .na-actions button.primary { background: var(--base-color, #b30c0c); border-color: transparent; }
    `;
    document.head.appendChild(s);
  }

  async function players() {
    try { return (await ipcRenderer.invoke('list-players')) || []; } catch { return []; }
  }

  // The sign-in prompt. Resolves true if they went to sign in.
  function askToSignIn({ title, body } = {}) {
    style();
    return new Promise((resolve) => {
      const ov = document.createElement('div');
      ov.className = 'na-overlay';
      ov.innerHTML = `<div class="na-card" role="dialog" aria-modal="true">
        <h2></h2><p></p>
        <div class="na-actions"><button type="button" class="na-later">Later</button><button type="button" class="na-go primary">Sign in</button></div>
      </div>`;
      ov.querySelector('h2').textContent = title || 'Add an account to play';
      ov.querySelector('p').textContent = body || 'Minecraft needs an account to start. Sign in with Microsoft once, and every instance can use it.';
      document.body.appendChild(ov);
      const done = (go) => { ov.remove(); resolve(go); if (go && window.openAccounts) window.openAccounts(true); };
      ov.querySelector('.na-later').onclick = () => done(false);
      ov.querySelector('.na-go').onclick = () => done(true);
      ov.addEventListener('mousedown', (e) => { if (e.target === ov) done(false); });
      ov.querySelector('.na-go').focus();
    });
  }

  // The account to launch as, or null (and the reason shown) if there is none.
  async function ensure() {
    let id = null;
    try { id = await ipcRenderer.invoke('get-selected-player'); } catch { }
    const list = await players();
    if (id && list.some(p => String(p.id) === String(id))) return id;
    if (list.length) {
      // Accounts, none picked (or the picked one is gone): the first one.
      id = list[0].id;
      try { ipcRenderer.send('set-selected-player', id); } catch { }
      return id;
    }
    askToSignIn();
    return null;
  }

  // At the end of setting up: asked once more if no account was added.
  async function afterSetup() {
    if ((await players()).length) return;
    await askToSignIn({
      title: 'One more thing: an account',
      body: 'No account was added during setup. You can make instances without one, but starting the game needs one. Sign in with Microsoft now?',
    });
  }

  window.NeedAccount = { ensure, askToSignIn, afterSetup };
})();
