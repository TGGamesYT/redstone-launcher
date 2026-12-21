// A friend, opened: their skin as a figure you can turn, whether they are
// on and what they are doing, whether they use Redstone Launcher, and what
// you can do -- remove them, answer their request, cancel yours, send one --
// plus their NameMC page and their UUID to copy.
//
// It was the accounts page's; that page is gone, and the friends drop-down
// in the title bar (title-pills.js) and the friends on Home open it now.
//
//   FriendDetail.open(friend, { status, relation, act })
//     friend    { profileId, name }
//     status    their presence (ONLINE, PLAYING_SERVER, ...), for a friend
//     relation  'friend' | 'incoming' | 'outgoing' | null
//     act(type) sends ADD or REMOVE for them; resolves true when it worked
(function () {
  if (window.FriendDetail) return;
  const { ipcRenderer, shell } = require('electron');
  const STATUS = { ONLINE: 'Online', OFFLINE: 'Offline', PLAYING_OFFLINE: 'In singleplayer', PLAYING_SERVER: 'On a server', PLAYING_HOSTED_SERVER: 'On a server', PLAYING_REALMS: 'On a realm' };
  const undash = (u) => String(u || '').replace(/-/g, '').toLowerCase();
  const DAY = (ms) => { try { return new Date(ms).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' }); } catch { return ''; } };
  let current = null;

  async function open(friend, ctx = {}) {
    if (!window.AccountUI) return;
    if (current) current.close();
    const uuid = undash(friend.profileId);
    const name = friend.name || uuid.slice(0, 8);
    const f = window.AccountUI.frame({ cls: 'fd', title: name });
    current = f;
    // The header is the figure's name on the right; this frame has none.
    f.head.style.display = 'none';
    const body = document.createElement('div');
    body.className = 'fd-body';
    body.innerHTML = `<div class="fd-render"><img alt=""></div>
      <div class="fd-side">
        <div style="display:flex; align-items:flex-start; gap:10px;"><div class="fd-name"></div><button class="modal-close fd-x" title="Close" style="margin-left:auto; position:static;">✕</button></div>
        <div class="fd-pill"><span class="dot"></span><span class="t"></span></div>
        <div class="fd-used"><i class="material-icons">hourglass_empty</i><span>Checking for Redstone Launcher…</span></div>
        <div class="fd-acts"></div>
        <div class="fd-uuid" title="Click to copy"></div>
      </div>`;
    f.card.appendChild(body);
    body.querySelector('.fd-x').onclick = f.close;
    body.querySelector('.fd-name').textContent = name;
    const st = ctx.status || 'OFFLINE';
    const pill = body.querySelector('.fd-pill');
    const rel = ctx.relation || null;
    pill.querySelector('.t').textContent = rel === 'friend' ? (STATUS[st] || st)
      : rel === 'incoming' ? 'Wants to be your friend'
        : rel === 'outgoing' ? 'You have asked to be friends' : 'Not in your friends list';
    if (rel === 'friend' && st !== 'OFFLINE') pill.classList.add(/SERVER|REALMS/.test(st) ? 'server' : 'on');
    const face = body.querySelector('.fd-render img');
    if (window.setPlayerHead) window.setPlayerHead(face, { uuid, name, size: 96 });
    const idLine = body.querySelector('.fd-uuid');
    idLine.textContent = uuid;
    idLine.onclick = () => { try { navigator.clipboard.writeText(uuid); if (window.notify) window.notify('UUID copied', 'success'); } catch { } };

    // What you can do.
    const acts = body.querySelector('.fd-acts');
    const act = (label, cls, run) => {
      const b = document.createElement('button');
      b.textContent = label;
      if (cls) b.className = cls;
      b.onclick = async () => { b.disabled = true; try { await run(); } finally { b.disabled = false; } };
      acts.appendChild(b);
    };
    const send = async (type) => (ctx.act ? ctx.act(type) : false);
    if (rel === 'friend') {
      act('Remove friend', 'danger', async () => {
        const ok = window.uiConfirm ? await window.uiConfirm(`Remove ${name} from your friends?`, { title: 'Remove friend', ok: 'Remove', danger: true }) : true;
        if (ok && await send('REMOVE')) f.close();
      });
    } else if (rel === 'incoming') {
      act('Accept', 'acx-primary', async () => { if (await send('ADD')) f.close(); });
      act('Decline', 'danger', async () => { if (await send('REMOVE')) f.close(); });
    } else if (rel === 'outgoing') {
      act('Cancel request', 'danger', async () => { if (await send('REMOVE')) f.close(); });
    } else {
      act('Send friend request', 'acx-primary', async () => { if (await send('ADD')) f.close(); });
    }
    act('NameMC', '', () => { try { shell.openExternal(`https://namemc.com/profile/${uuid}`); } catch { } });

    // Have they used Redstone Launcher? Only the relay knows; a failure
    // says so rather than claiming they have not.
    const used = body.querySelector('.fd-used');
    const say = (icon, text, cls, title) => { used.className = 'fd-used' + (cls ? ' ' + cls : ''); used.querySelector('.material-icons').textContent = icon; used.querySelector('span').textContent = text; used.title = title || ''; };
    ipcRenderer.invoke('friends:seen', { uuids: [uuid] }).then((r) => {
      if (!f.ov.isConnected) return;
      const hit = r && r.success && r.users && r.users[uuid];
      if (hit && hit.last) say('verified', `Uses Redstone Launcher · last seen ${DAY(hit.last)}`, 'yes', hit.first ? `First seen ${DAY(hit.first)}` : '');
      else if (!r || !r.success || r.partial) say('help_outline', 'Could not check Redstone Launcher use', '', (r && r.reason) || '');
      else say('remove_circle_outline', 'Has not used Redstone Launcher');
    }).catch(() => { if (f.ov.isConnected) say('help_outline', 'Could not check Redstone Launcher use'); });

    // Their skin, standing, to turn round with the same feel as every other
    // render in the launcher.
    let viewer = null, physics = null;
    f.onClose = () => { try { if (physics && physics.dispose) physics.dispose(); } catch { } try { if (viewer) viewer.dispose(); } catch { } if (current === f) current = null; };
    try {
      const [skin] = await Promise.all([ipcRenderer.invoke('head:skin', { uuid, name }), window.AccountUI.loadRenderer()]);
      if (!f.ov.isConnected || !skin || !skin.base64 || typeof skinview3d === 'undefined') return;
      const canvas = document.createElement('canvas');
      viewer = new skinview3d.SkinViewer({ canvas, width: 214, height: 340 });
      if (window.GenderRender) window.GenderRender.attach(viewer, { uuid, name });
      viewer.zoom = 0.9;
      viewer.autoRotate = false;
      try {
        viewer.controls.minPolarAngle = Math.PI / 2 - 0.55;
        viewer.controls.maxPolarAngle = Math.PI / 2 + 0.55;
        viewer.controls.enableZoom = false;
      } catch { }
      await viewer.loadSkin('data:image/png;base64,' + skin.base64, { model: skin.slim ? 'slim' : 'default' });
      if (skin.capeUrl) { try { await viewer.loadCape(skin.capeUrl); } catch { } }
      if (!f.ov.isConnected) { viewer.dispose(); return; }
      const SA = window.SkinAnimations;
      if (SA && SA.orbitPhysics) { try { physics = SA.orbitPhysics(viewer, { onSpin: () => { } }); } catch { } }
      if (SA && SA.spinOnly) { try { viewer.animation = SA.spinOnly(() => (physics ? physics.rate() : 0)); } catch { } }
      face.replaceWith(canvas);
    } catch { /* the face stays */ }
  }

  window.FriendDetail = { open };
})();
