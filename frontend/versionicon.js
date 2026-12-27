/**
 * The default icon for an instance, from the Minecraft version it runs.
 *
 * A manually created instance used to get the generic launcher icon whatever
 * version it was. Instead it gets the block or item that version is remembered
 * for, drawn as an isometric render — or, where there is no such block, the
 * snapshot mark, the plain release mark, or the old launcher icon. Which of
 * those applies is decided in the main process (backend/version-icons.js);
 * this draws the answer and remembers it.
 *
 *   await VersionIcon.get("1.21.9")        -> a data: URL, or null
 *   await VersionIcon.get(v, instanceId)   -> the same, with that instance's
 *                                             packs and mods in the picture
 *
 * Drawing happens once per version: the main process keeps the PNG and hands
 * back a file: URL to it afterwards, so a second look costs nothing at all --
 * no drawing, nothing sent between the processes, and the window's own cache
 * holds the picture across pages.
 */
(function () {
  if (window.VersionIcon) return;
  let ipcRenderer = null;
  try { ({ ipcRenderer } = require('electron')); } catch { /* not in the app */ }

  // The marks for the cases with no block of their own. Bundled rather than
  // hot-linked, so an instance can be made with no connection.
  const FALLBACK = {
    snapshot: 'assets/icons/Snapshot_icon.png',
    release: 'assets/icons/Java_Edition_icon.png',
    legacy: 'assets/icons/Launcher_Icon.png',
  };

  const pending = new Map();
  const drawing = new Map();
  // What each version resolved to, kept for the session so going back to a
  // page does not ask the main process all over again. sessionStorage rather
  // than memory: every page change is a new window, and the answer -- a file:
  // URL or a bundled path -- is a short string that does not go stale while
  // the launcher is open.
  const STORE = 'versionIconUrls';
  // Kept across starts (localStorage), not just for the session: each start
  // used to draw every instance as the redstone ore first and swap the real
  // icon in a moment later. The kept answer is drawn at once and checked
  // behind it (see instanceIconInto).
  const remembered = (() => {
    try { return JSON.parse(localStorage.getItem(STORE) || sessionStorage.getItem(STORE) || '{}') || {}; }
    catch { return {}; }
  })();
  const remember = (key, url) => {
    try {
      // Only a reference. A data: URL is the whole picture and has no
      // business in a 5 MB store.
      if (!url || url.startsWith('data:')) return;
      if (remembered[key] === url) return;
      remembered[key] = url;
      localStorage.setItem(STORE, JSON.stringify(remembered));
    } catch { /* full or unavailable; it only costs a lookup */ }
  };
  // The kept render's path on disk, as the main process spells it. Turning a
  // file: URL back into a path is platform-dependent string surgery, and the
  // answer is already to hand.
  const filePaths = new Map();

  // What was answered last time, without asking: for drawing at once.
  function peek(version, instanceId = null) {
    const v = String(version || '').trim();
    return (v && remembered[`${v}|${instanceId ?? ''}`]) || null;
  }

  async function get(version, instanceId = null, { warm = false, fresh = false } = {}) {
    const v = String(version || '').trim();
    if (!v || !ipcRenderer) return null;
    const key = `${v}|${instanceId ?? ''}`;
    if (pending.has(key)) return pending.get(key);
    if (remembered[key] && !fresh) return remembered[key];
    const p = (async () => {
      let r;
      try { r = await ipcRenderer.invoke('icon:versionIcon', { version: v, profileId: instanceId, warm }); }
      catch { return null; }
      if (!r) return null;
      // Drawn before: a file: URL to the picture on disk, which the window
      // reads directly and keeps in its own cache, so coming back to a page
      // costs nothing. (`dataUrl` is still honoured for an older main
      // process, and for anything that hands the bytes over itself.)
      if (r.fileUrl) { if (r.file) filePaths.set(key, r.file); return r.fileUrl; }
      if (r.dataUrl) return r.dataUrl;
      if (r.kind !== 'model' || !r.draw) return FALLBACK[r.kind] || FALLBACK.release;
      if (!window.BlockRender) return FALLBACK.release;
      // One drawing per icon: versions that show the same block (r.cacheAs)
      // wait for the one already being drawn instead of each drawing it.
      const src = r.cacheAs || v;
      if (drawing.has(src)) return drawing.get(src);
      const job = (async () => {
        const d = r.draw;
        const url = await window.BlockRender.render(d, {
          size: 256, rotX: d.rotX || 0, rotY: d.rotY || 0, uvlock: !!d.uvlock,
        });
        if (!url) return FALLBACK.release;
        // Kept under the version it was drawn from, which every version
        // showing the same block shares.
        try { await ipcRenderer.invoke('icon:storeVersionIcon', { version: src, dataUrl: url }); } catch { }
        return url;
      })();
      drawing.set(src, job);
      try { return await job; } finally { drawing.delete(src); }
    })();
    pending.set(key, p);
    p.then(url => remember(key, url)).catch(() => { });
    return p;
  }

  /** What an instance on this version should start with, as a stored icon. */
  async function forNewInstance(version, instanceId = null) {
    const url = await get(version, instanceId);
    // A bundled fallback is a path and a kept render is a file: URL; an
    // instance icon has to be self-contained, because it ends up in
    // serverinfo.json and in desktop shortcuts.
    if (!url || url.startsWith('data:')) return url;
    // A kept render is read by the main process rather than fetched here:
    // Chromium will not fetch the file scheme from a page, so asking for the
    // bytes that way would quietly answer nothing and the instance would be
    // made with no icon at all.
    const onDisk = filePaths.get(`${String(version || '').trim()}|${instanceId ?? ''}`);
    if (onDisk) {
      try {
        const data = await ipcRenderer.invoke('icon:dataUrl', { filePath: onDisk });
        if (data) return data;
      } catch { /* fall through to the fetch below */ }
    }
    try {
      const blob = await (await fetch(url)).blob();
      return await new Promise((res, rej) => {
        const fr = new FileReader();
        fr.onload = () => res(fr.result);
        fr.onerror = rej;
        fr.readAsDataURL(blob);
      });
    } catch { return null; }
  }

  window.VersionIcon = { get, peek, forNewInstance, FALLBACK };
})();
