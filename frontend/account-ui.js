// What the account and friends windows share: the look (one frame -- a
// header, a body, a footer that stays put -- the same as the icon editor's)
// and loading the skin renderer, which the shell does not otherwise need.
// Loaded by the shell before add-account.js and friend-detail.js.
(function () {
  if (window.AccountUI) return;

  function style() {
    if (document.getElementById('account-ui-style')) return;
    const s = document.createElement('style');
    s.id = 'account-ui-style';
    s.textContent = `
      .acx-ov { z-index:7300 !important; }
      .modal-content.acx { width:min(720px, 100%); max-width:none; max-height:100%; padding:0; display:flex; flex-direction:column; overflow:hidden; box-sizing:border-box; }
      .acx-head { flex:0 0 auto; display:flex; align-items:center; gap:12px; padding:16px 20px 14px; border-bottom:1px solid var(--border-dark); }
      .acx-head .ic { width:38px; height:38px; border-radius:10px; display:flex; align-items:center; justify-content:center; background:var(--base-color); flex:0 0 38px; }
      .acx-head .ic .material-icons { font-size:22px; }
      .acx-head h2 { margin:0; font-size:18px; }
      .acx-head .sub { font-size:12px; opacity:0.7; margin-top:2px; }
      .acx-head .modal-close { margin-left:auto; position:static; }
      .acx-tabs { flex:0 0 auto; display:flex; gap:4px; margin:14px 20px 0; padding:3px; border-radius:calc(var(--border-radius) + 2px);
        background:rgba(0,0,0,0.22); border:1px solid var(--border-dark); }
      .acx-tab { flex:1; display:flex; align-items:center; justify-content:center; gap:7px; margin:0; padding:8px 10px; font-size:12.5px;
        border:none; border-radius:var(--border-radius); background:transparent; color:var(--text-color); text-transform:none; box-shadow:none; cursor:pointer; }
      .acx-tab:hover { background:rgba(255,255,255,0.07); }
      .acx-tab.on { background:var(--base-color); }
      .acx-tab .material-icons { font-size:17px; }
      .acx-tab .n { font-size:10.5px; padding:1px 7px; border-radius:999px; background:rgba(255,255,255,0.18); }
      .acx-body { flex:1 1 auto; min-height:0; overflow-y:auto; padding:18px 20px; }
      .acx-foot { flex:0 0 auto; display:flex; align-items:center; gap:8px; padding:12px 20px; margin:0 !important; border-top:1px solid var(--border-dark); }
      .acx-foot .hint { flex:1; font-size:11.5px; opacity:0.65; }
      .acx-foot button { flex:0 0 auto !important; min-width:100px; margin:0; }
      .acx-primary { background:var(--base-color) !important; }
      .acx-ghost { background:rgba(255,255,255,0.07) !important; }
      /* Microsoft, with a code */
      .acx-ms { display:grid; grid-template-columns:220px 1fr; gap:22px; align-items:center; }
      .acx-qr { width:220px; height:220px; border-radius:14px; background:#fff; display:flex; align-items:center; justify-content:center; position:relative; overflow:hidden;
        box-shadow:0 10px 30px rgba(0,0,0,0.35); }
      .acx-qr img { width:196px; height:196px; image-rendering:pixelated; }
      .acx-qr .spin { width:34px; height:34px; border-radius:50%; border:3px solid #ddd; border-top-color:#555; animation:acx-spin 0.8s linear infinite; }
      @keyframes acx-spin { to { transform:rotate(360deg); } }
      .acx-steps { display:flex; flex-direction:column; gap:14px; margin:0; padding:0; list-style:none; counter-reset:s; }
      .acx-steps li { display:flex; gap:12px; align-items:flex-start; font-size:13px; }
      .acx-steps li::before { counter-increment:s; content:counter(s); flex:0 0 24px; height:24px; border-radius:50%; display:flex; align-items:center; justify-content:center;
        font-size:12px; font-weight:700; background:rgba(255,255,255,0.12); }
      .acx-steps .what { display:flex; flex-direction:column; gap:6px; min-width:0; }
      .acx-chip { display:inline-flex; align-items:center; gap:8px; padding:7px 12px; border-radius:var(--border-radius); background:rgba(0,0,0,0.28);
        border:1px solid var(--border-dark); cursor:pointer; width:max-content; max-width:100%; }
      .acx-chip:hover { border-color:var(--text-color); }
      .acx-chip .material-icons { font-size:16px; opacity:0.8; }
      .acx-code { font:700 22px/1.2 ui-monospace, Consolas, monospace; letter-spacing:3px; }
      .acx-status { display:flex; align-items:center; gap:8px; font-size:12.5px; opacity:0.85; }
      .acx-status .spin { width:14px; height:14px; border-radius:50%; border:2px solid rgba(255,255,255,0.25); border-top-color:var(--text-color); animation:acx-spin 0.8s linear infinite; }
      .acx-status.ok { color:#6ee08a; opacity:1; } .acx-status.bad { color:#ff8a8a; opacity:1; }
      .acx-or { display:flex; align-items:center; gap:12px; margin:22px 0 14px; font-size:11px; text-transform:uppercase; letter-spacing:0.08em; opacity:0.55; }
      .acx-or::before, .acx-or::after { content:""; flex:1; height:1px; background:currentColor; opacity:0.4; }
      .acx-wide { width:100%; display:flex; align-items:center; justify-content:center; gap:8px; margin:0; }
      /* Found on this computer */
      .acx-found { display:grid; grid-template-columns:repeat(auto-fill, minmax(150px, 1fr)); gap:12px; }
      .acx-card { position:relative; display:flex; flex-direction:column; align-items:center; gap:6px; padding:12px 10px 14px; cursor:pointer;
        border-radius:calc(var(--border-radius) + 2px); border:1px solid var(--border-dark);
        background:linear-gradient(180deg, rgba(255,255,255,0.06), rgba(0,0,0,0.18)); transition:border-color 0.15s, transform 0.15s; }
      .acx-card:hover { border-color:var(--base-color); transform:translateY(-2px); }
      .acx-card .shot { width:110px; height:190px; display:flex; align-items:center; justify-content:center; }
      .acx-card .shot img { width:64px; height:64px; image-rendering:pixelated; border-radius:8px; }
      .acx-card .nm { font-size:14px; font-weight:600; }
      .acx-card .src { font-size:10.5px; opacity:0.6; text-transform:uppercase; letter-spacing:0.05em; }
      .acx-card .add { position:absolute; top:8px; right:8px; font-size:11px; padding:2px 8px; border-radius:999px; background:var(--base-color); opacity:0; transition:opacity 0.15s; }
      .acx-card:hover .add { opacity:1; }
      .acx-card.busy { opacity:0.5; pointer-events:none; }
      /* Offline */
      .acx-off { display:flex; gap:20px; align-items:center; }
      .acx-off img { width:84px; height:84px; border-radius:12px; image-rendering:pixelated; background:rgba(0,0,0,0.25); flex:0 0 84px; }
      .acx-off .what { flex:1; display:flex; flex-direction:column; gap:8px; }
      .acx-off input { width:100%; box-sizing:border-box; height:40px; font-size:15px; margin:0; padding:0 12px; }
      .acx-off .rule { font-size:11.5px; opacity:0.7; }
      .acx-off .rule.bad { color:#ff8a8a; opacity:1; }
      .acx-empty { font-size:13px; opacity:0.7; text-align:center; padding:30px 10px; }
      /* A friend */
      .modal-content.acx.fd { width:min(640px, 100%); }
      .fd-body { display:grid; grid-template-columns:230px 1fr; min-height:0; }
      .fd-render { position:relative; margin:16px 0 16px 16px; border-radius:calc(var(--border-radius) + 4px); border:1px solid var(--border-dark);
        background-color:var(--very-dark, #111);
        background-image:radial-gradient(circle at 50% 85%, rgba(255,255,255,0.12), transparent 60%);
        display:flex; align-items:center; justify-content:center; min-height:340px; overflow:hidden; }
      .fd-render canvas { display:block; cursor:grab; }
      .fd-render canvas:active { cursor:grabbing; }
      .fd-render img { width:96px; height:96px; image-rendering:pixelated; border-radius:10px; }
      .fd-side { padding:20px 20px 16px; display:flex; flex-direction:column; gap:12px; min-width:0; }
      .fd-name { font-size:22px; font-weight:700; line-height:1.1; overflow:hidden; text-overflow:ellipsis; }
      .fd-pill { display:inline-flex; align-items:center; gap:7px; width:max-content; padding:4px 10px; border-radius:999px; font-size:12px; background:rgba(255,255,255,0.08); }
      .fd-pill .dot { width:8px; height:8px; border-radius:50%; background:#888; }
      .fd-pill.on .dot { background:#4fd66a; box-shadow:0 0 0 3px rgba(79,214,106,0.2); }
      .fd-pill.server .dot { background:#7fb7ff; }
      .fd-used { font-size:12px; opacity:0.75; display:flex; align-items:center; gap:6px; }
      .fd-used.yes { color:#6ee08a; opacity:1; }
      .fd-used .material-icons { font-size:16px; }
      .fd-acts { display:flex; flex-wrap:wrap; gap:6px; margin-top:4px; }
      .fd-acts button { margin:0; font-size:12px; padding:7px 14px; }
      .fd-acts button.danger:hover { background:rgba(255,0,0,0.6) !important; }
      .fd-uuid { margin-top:auto; font:11px ui-monospace, Consolas, monospace; opacity:0.55; cursor:copy; word-break:break-all; }
      .fd-uuid:hover { opacity:0.9; }
      @media (max-width: 640px) {
        .acx-ms { grid-template-columns:1fr; justify-items:center; }
        .fd-body { grid-template-columns:1fr; }
        .fd-render { margin:16px 16px 0; min-height:260px; }
      }`;
    document.head.appendChild(s);
  }

  // skinview3d, and what makes a render behave like the launcher's others.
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
      if (!window.SkinAnimations) await load('skin-animations.js');
      if (!window.CapeCloth) await load('cape-cloth.js');
    })();
    return renderer;
  }

  // A window in the shared frame. Returns its parts and a close().
  function frame({ icon, title, sub, cls }) {
    style();
    const ov = document.createElement('div');
    ov.className = 'modal-overlay active acx-ov';
    ov.innerHTML = `<div class="modal-content acx ${cls || ''}" role="dialog" aria-modal="true">
      <div class="acx-head">${icon ? `<div class="ic"><i class="material-icons">${icon}</i></div>` : ''}<div class="who"><h2></h2><div class="sub"></div></div><button class="modal-close" title="Close">✕</button></div>
    </div>`;
    ov.querySelector('h2').textContent = title || '';
    ov.querySelector('.sub').textContent = sub || '';
    if (!sub) ov.querySelector('.sub').remove();
    document.body.appendChild(ov);
    const card = ov.querySelector('.acx');
    let onClose = null;
    const close = () => { if (!ov.isConnected) return; ov.remove(); document.removeEventListener('keydown', esc); if (onClose) onClose(); };
    const esc = (e) => { if (e.key === 'Escape') close(); };
    document.addEventListener('keydown', esc);
    ov.addEventListener('mousedown', (e) => { if (e.target === ov) close(); });
    ov.querySelector('.modal-close').onclick = close;
    return { ov, card, head: ov.querySelector('.acx-head'), close, set onClose(f) { onClose = f; } };
  }

  window.AccountUI = { style, loadRenderer, frame };
})();
