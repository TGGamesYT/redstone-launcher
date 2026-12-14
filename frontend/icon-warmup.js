// Every version's icon, drawn in the background soon after the launcher
// starts, so the version picker (and a new instance's icon) has them ready.
//
// They were only drawn when a picker first asked for them -- dozens at once,
// each reading that version's game files -- which is why the first picker
// opened after installing showed blanks and crawled. Here they are drawn one
// at a time, while nothing else is going on, by the shell, which stays open
// across pages. Most versions share an icon (the block of the newest listed
// version at or before them), so this is a few dozen drawings, each kept on
// disk; on later starts every one of them is already there and this only
// confirms it. In warm mode the main process reads the few files each icon
// needs and does not download whole game jars (icon-models.js).
(function () {
  if (window.__iconWarmup) return;
  window.__iconWarmup = true;
  let ipcRenderer = null;
  try { ({ ipcRenderer } = require('electron')); } catch { return; }

  // Snapshots go back years and are rarely picked; the newest few cover the
  // ones that are.
  const SNAPSHOTS = 40;
  const idle = () => new Promise((res) => (window.requestIdleCallback ? requestIdleCallback(() => res(), { timeout: 1500 }) : setTimeout(res, 50)));

  async function run() {
    if (!window.VersionIcon) return;
    let pv = null;
    try { pv = await ipcRenderer.invoke('icon:pickerVersions'); } catch { return; }
    if (!pv) return;
    const versions = [
      ...(pv.releases || []).map(x => x.id),
      ...(pv.snapshots || []).slice(0, SNAPSHOTS).map(x => x.id),
    ].filter(Boolean);
    let drawn = 0;
    for (const v of versions) {
      await idle();
      try {
        const url = await window.VersionIcon.get(v, null, { warm: true });
        if (url) drawn++;
      } catch { /* the picker will try again */ }
    }
    window.__iconWarmupDone = { versions: versions.length, drawn };
  }

  // After the first page has had its turn.
  window.addEventListener('load', () => setTimeout(run, 4000), { once: true });
})();
