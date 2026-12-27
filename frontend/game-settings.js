// Settings > Game: how every instance is run -- the window, the Java, and
// arguments for all of them. (Memory and "verify" are the page's own
// controls, moved here from Advanced; a phone's Amethyst settings are
// amethyst-settings.js.)
(() => {
  const { ipcRenderer } = require('electron');
  const $ = (id) => document.getElementById(id);
  const save = (o) => ipcRenderer.send('save-settings', o);

  async function fill() {
    const s = await ipcRenderer.invoke('get-settings').catch(() => ({})) || {};
    const num = (v) => (Number(v) > 0 ? String(Number(v)) : '');
    if ($('game-width')) $('game-width').value = num(s.gameWidth);
    if ($('game-height')) $('game-height').value = num(s.gameHeight);
    if ($('game-fullscreen')) $('game-fullscreen').checked = s.gameFullscreen === true;
    if ($('game-java')) $('game-java').value = s.customJavaPath || '';
    if ($('game-jvm-args')) $('game-jvm-args').value = s.jvmArgs || '';
    if ($('game-game-args')) $('game-game-args').value = s.gameArgs || '';
  }

  function wire() {
    // The size is saved as a pair: one side alone means nothing to the game.
    const size = () => {
      const w = Number($('game-width').value), h = Number($('game-height').value);
      if (w > 0 && h > 0) save({ gameWidth: Math.round(w), gameHeight: Math.round(h) });
      else if (!$('game-width').value && !$('game-height').value) save({ gameWidth: 0, gameHeight: 0 });
    };
    $('game-width')?.addEventListener('change', size);
    $('game-height')?.addEventListener('change', size);
    $('game-size-reset')?.addEventListener('click', () => { $('game-width').value = ''; $('game-height').value = ''; size(); });
    $('game-fullscreen')?.addEventListener('change', (e) => save({ gameFullscreen: e.target.checked }));

    const said = $('game-java-said'), plain = said ? said.textContent : '';
    $('game-java-pick')?.addEventListener('click', async () => {
      const r = await ipcRenderer.invoke('game:pickJava');
      if (!r || r.cancelled) return;
      if (r.error) { alert(r.error); return; }
      $('game-java').value = r.path;
      if (said) said.textContent = r.version ? `Using ${r.version}, for every version.` : plain;
      save({ customJavaPath: r.path });
    });
    $('game-java-auto')?.addEventListener('click', () => {
      $('game-java').value = '';
      if (said) said.textContent = plain;
      save({ customJavaPath: '' });
    });
    // Arguments saved as written, once you leave the box.
    $('game-jvm-args')?.addEventListener('change', (e) => save({ jvmArgs: e.target.value.trim() }));
    $('game-game-args')?.addEventListener('change', (e) => save({ gameArgs: e.target.value.trim() }));
  }

  // The pickers under the two argument boxes (arg-picker.js).
  if (window.ArgPicker) {
    window.ArgPicker.attach($('game-game-args'), 'game', (v) => save({ gameArgs: v }), { id: 'game-args-add-game', className: 'game-btn' });
    window.ArgPicker.attach($('game-jvm-args'), 'jvm', (v) => save({ jvmArgs: v }), { id: 'game-args-add-jvm', className: 'game-btn' });
  }

  const css = document.createElement('style');
  css.textContent = `
    #game .game-hint { font-size: 12px; opacity: .75; margin: 6px 0 14px; max-width: 640px; line-height: 1.5; }
    #game .game-row { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
    #game .game-num { width: 96px; }
    #game .game-text { flex: 1 1 260px; min-width: 0; width: 100%; max-width: 640px; box-sizing: border-box; font-family: inherit; }
    #game textarea.game-text { display: block; resize: vertical; }
    #game .game-label { display: block; margin: 12px 0 6px; font-size: 13px; }
    #game .game-btn { white-space: nowrap; }
  `;
  document.head.appendChild(css);
  wire();
  fill();
})();
