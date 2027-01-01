// The crash window: shown by the shell, over whatever page is open, when a
// game dies rather than being closed (the backends' "instance-crashed").
//
// It used to live in instances.html, so it only appeared on that page -- and
// in the Electron edition not even there, since a message sent to the window
// reaches the shell, not the page in its frame.
//
// On top: what the launcher makes of it (info.diagnosis, from crashdiag in
// either backend): a plain verdict, what to try, and the facts it rests on.
// Below: the evidence itself -- the crash report, the full log, and with dev
// logging on the game's last moments (every thread's stack, a second before
// the end).
(function () {
  if (window.top !== window) return;
  let ipc;
  try { ipc = window.require('electron').ipcRenderer; } catch { return; }

  const esc = (t) => String(t == null ? '' : t).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));

  const css = document.createElement('style');
  css.textContent = `
    .crw-overlay { position: fixed; inset: var(--content-inset); z-index: 7000; display: flex; align-items: center; justify-content: center;
      background: rgba(0,0,0,0.5); border-top-left-radius: var(--border-radius); }
    .crw-card { width: min(860px, 94%); max-height: 86%; display: flex; flex-direction: column; gap: 10px; padding: 18px 20px;
      background: var(--menu-bg, var(--secondary-color)); border: 2px solid var(--border-dark); border-radius: var(--border-radius);
      box-shadow: 0 18px 50px rgba(0,0,0,0.5); color: var(--text-color); box-sizing: border-box; }
    .crw-head { display: flex; align-items: center; gap: 10px; }
    .crw-head h2 { margin: 0; flex: 1; font-size: 1.25rem; }
    .crw-x { background: none; border: 0; color: inherit; font-size: 18px; cursor: pointer; box-shadow: none; }
    .crw-verdict { padding: 12px 14px; border-radius: calc(var(--border-radius) * 0.6);
      background: color-mix(in srgb, #e5534b 14%, var(--very-dark)); border: 1px solid color-mix(in srgb, #e5534b 45%, transparent); }
    .crw-verdict b { display: block; font-size: 1.05rem; margin-bottom: 4px; }
    .crw-verdict p { margin: 0; font-size: 13px; opacity: 0.92; }
    .crw-hints { margin: 8px 0 0; padding-left: 18px; font-size: 13px; }
    .crw-hints li { margin: 2px 0; }
    .crw-facts { display: grid; grid-template-columns: max-content 1fr; gap: 3px 12px; font-size: 12px; max-height: 30%; overflow: auto; }
    .crw-facts dt { opacity: 0.65; }
    .crw-facts dd { margin: 0; white-space: pre-wrap; word-break: break-word; font-family: ui-monospace, Consolas, monospace; font-size: 11px; }
    .crw-tip { font-size: 12px; opacity: 0.75; margin: 0; }
    .crw-tabs { display: flex; gap: 6px; flex-wrap: wrap; }
    .crw-tabs button { font-size: 12px; padding: 4px 10px; box-shadow: none; }
    .crw-tabs button.on { background: var(--accent, var(--base-color)); }
    .crw-pre { flex: 1; min-height: 120px; overflow: auto; margin: 0; padding: 10px; background: var(--very-dark); border: 1px solid var(--border-dark);
      border-radius: calc(var(--border-radius) * 0.6); font-size: 11px; line-height: 1.45; white-space: pre-wrap; word-break: break-word; }
    .crw-actions { display: flex; gap: 8px; flex-wrap: wrap; justify-content: flex-end; }
  `;
  document.head.appendChild(css);

  function show(info) {
    if (!info) return;
    const d = info.diagnosis || null;
    const why = info.reportKind === 'file' ? 'Minecraft wrote a crash report'
      : info.reportKind === 'jvm' ? "Java's own account of the crash (hs_err)"
        : info.reportKind === 'log-report' ? 'The crash report Minecraft printed to the log'
          : info.reportKind === 'log-trace' ? 'What failed, from the log'
            : info.reportKind === 'windows-event' ? "Windows' record of the fault, naming the module"
              : 'The end of the log';
    const views = [];
    if (info.report) views.push({ id: 'report', label: info.reportKind === 'windows-event' ? 'Windows record' : info.reportKind === 'jvm' ? 'Java crash file' : 'Crash report', text: info.report });
    if (info.moments) views.push({ id: 'moments', label: 'Last moments', text: info.moments });
    if ((info.tail || []).length) views.push({ id: 'log', label: 'Full log', text: info.tail.join('\n') });
    if (!views.length) views.push({ id: 'none', label: 'Log', text: '(nothing was captured)' });

    const ov = document.createElement('div');
    ov.className = 'crw-overlay';
    ov.innerHTML = `
      <div class="crw-card" role="dialog" aria-modal="true">
        <div class="crw-head"><h2>${esc(info.name)} crashed</h2><button class="crw-x" title="Close">✕</button></div>
        ${d ? `<div class="crw-verdict"><b>${esc(d.title)}</b><p>${esc(d.explain)}</p>
          ${(d.hints || []).length ? `<ul class="crw-hints">${d.hints.map(h => `<li>${esc(h)}</li>`).join('')}</ul>` : ''}</div>
          <dl class="crw-facts">${(d.facts || []).map(f => `<dt>${esc(f.k)}</dt><dd>${esc(f.v)}</dd>`).join('')}</dl>`
        : `<p class="crw-tip">It exited with code ${esc(info.code)}. ${esc(why)}:</p>`}
        ${d && !d.devLogging ? `<p class="crw-tip">For more next time, turn on Dev logging (Settings → Developer → Minecraft developer mode): it records what the game was doing up to the crash.</p>` : ''}
        <div class="crw-tabs">${views.map((v, i) => `<button data-v="${v.id}" class="${i ? '' : 'on'}">${esc(v.label)}</button>`).join('')}</div>
        <pre class="crw-pre"></pre>
        <div class="crw-actions">
          <button data-a="copy">Copy</button>
          ${info.reportPath ? '<button data-a="report">Open report</button>' : ''}
          ${info.devlogPath ? '<button data-a="devlog">Open dev log folder</button>' : ''}
          <button data-a="logs">Show logs</button>
          <button data-a="close">Close</button>
        </div>
      </div>`;
    document.body.appendChild(ov);
    const pre = ov.querySelector('.crw-pre');
    let current = views[0];
    const pick = (v) => {
      current = v;
      // textContent, not innerHTML: crash reports are full of angle brackets.
      pre.textContent = v.text || '';
      pre.scrollTop = v.id === 'log' ? pre.scrollHeight : 0;
      ov.querySelectorAll('.crw-tabs button').forEach(b => b.classList.toggle('on', b.dataset.v === v.id));
    };
    pick(current);
    ov.querySelectorAll('.crw-tabs button').forEach(b => { b.onclick = () => pick(views.find(v => v.id === b.dataset.v)); });
    const close = () => { ov.remove(); document.removeEventListener('keydown', onKey, true); };
    const onKey = (e) => { if (e.key === 'Escape') { e.stopPropagation(); close(); } };
    document.addEventListener('keydown', onKey, true);
    ov.addEventListener('mousedown', (e) => { if (e.target === ov) close(); });
    ov.querySelector('.crw-x').onclick = close;
    ov.querySelector('.crw-actions').onclick = (e) => {
      const a = e.target.closest('button') && e.target.closest('button').dataset.a;
      if (a === 'close') close();
      else if (a === 'copy') {
        const head = d ? `${d.title}\n${d.explain}\n\n${(d.facts || []).map(f => `${f.k}: ${f.v}`).join('\n')}\n\n` : '';
        try { navigator.clipboard.writeText(head + (current.text || '')); if (window.notify) window.notify('Copied', 'success'); } catch { }
      } else if (a === 'report') ipc.send('open-folder-path', { pather: info.reportPath });
      else if (a === 'devlog') ipc.send('open-folder-path', { pather: info.devlogPath });
      else if (a === 'logs') {
        close();
        const href = `instances.html?i=${encodeURIComponent(info.profileId)}&tab=Logs`;
        if (window.shellNavigate) window.shellNavigate(href); else location.href = href;
      }
    };
  }

  window.showCrashWindow = show;
  ipc.on('instance-crashed', (_e, info) => show(info));
})();
