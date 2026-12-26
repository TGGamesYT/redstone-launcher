// Redstone Launcher's pages were written for Electron: they call
// require("electron").ipcRenderer to talk to the backend. In the Tauri app
// this runs first in every page and gives them the same ipcRenderer, backed
// by the Rust backend's channels (crates/redstone-core/src/ipc.rs), so the
// pages run unchanged.
(function () {
  if (window.__redstoneShim) return;
  window.__redstoneShim = true;
  // The pages run inside the shell's frame, and Tauri's bridge must be the
  // top window's. WebView2 (Windows) runs Tauri's scripts in every frame, so
  // a frame has a bridge of its own too -- but Tauri delivers events to the
  // top window only, where a frame's listener id is unknown: the frame never
  // heard an event ("Couldn't find callback id" on the console instead), and
  // everything that waits for one (the instance lists, the skins page) waited
  // for ever. So a frame always uses the top window's bridge.
  const T = () => {
    try { if (window.top !== window && window.top.__TAURI_INTERNALS__) return window.top.__TAURI_INTERNALS__; } catch { }
    return window.__TAURI_INTERNALS__;
  };
  const ready = async () => { while (!T() || !T().invoke) await new Promise(r => setTimeout(r, 5)); return T(); };
  const call = async (cmd, args) => (await ready()).invoke(cmd, args);

  // channel -> [{ fn, once }]
  const listeners = new Map();
  const unported = new Set();
  const say = (c) => { if (!unported.has(c)) { unported.add(c); console.warn(`[redstone] "${c}" is not in the Rust backend yet`); } };
  let listening = null;
  const listen = () => {
    if (listening) return listening;
    listening = (async () => {
      // Waits for Tauri's own script, which may run after this one.
      await ready();
      const handler = T().transformCallback((ev) => {
        const { channel, payload } = ev.payload || {};
        const list = listeners.get(channel);
        if (!list) return;
        for (const l of [...list]) {
          if (l.once) list.splice(list.indexOf(l), 1);
          try { l.fn({ sender: ipcRenderer }, payload); } catch (e) { console.error(e); }
        }
      });
      const eventId = await call("plugin:event|listen", { event: "ipc", target: { kind: "Any" }, handler });
      // A frame's page goes when the shell shows another one; its listener
      // goes with it, or the top window keeps calling into a page that is gone.
      window.addEventListener("pagehide", () => {
        try { T().unregisterCallback(handler); } catch { }
        call("plugin:event|unlisten", { event: "ipc", eventId }).catch(() => { });
      });
    })();
    return listening;
  };

  const ipcRenderer = {
    async invoke(channel, ...args) {
      const r = await call("ipc_invoke", { channel, args: args.map(a => a === undefined ? null : a) });
      if (r && r.ported === false) { say(channel); return null; }
      return r ? r.value : null;
    },
    send(channel, ...args) {
      if (channel === "go-back" || channel === "go-forward") {
        try { window.top.history[channel === "go-back" ? "back" : "forward"](); } catch { }
        return;
      }
      const win = { "min-app": "minimize", "max-app": "maximize", "close-app": "close" }[channel]
        || (channel === "admin:window" ? { min: "minimize", max: "maximize", close: "close" }[args[0]] : undefined);
      if (win) { call("window_control", { action: win }).catch(() => { }); return; }
      call("ipc_send", { channel, args: args.map(a => a === undefined ? null : a) })
        .then(ok => { if (ok === false) say(channel); }).catch(e => console.error(e));
    },
    sendSync(channel) { say(channel); return null; },
    on(channel, fn) {
      if (!listeners.has(channel)) listeners.set(channel, []);
      listeners.get(channel).push({ fn, once: false });
      // What the window was opened with (an admin panel's session), handed
      // to the first listener as if it had been sent.
      const sticky = window.__ipcSticky;
      if (sticky && channel in sticky) { const v = sticky[channel]; delete sticky[channel]; setTimeout(() => { try { fn({ sender: ipcRenderer }, v); } catch (e) { console.error(e); } }, 0); }
      listen();
      return ipcRenderer;
    },
    once(channel, fn) {
      if (!listeners.has(channel)) listeners.set(channel, []);
      listeners.get(channel).push({ fn, once: true });
      listen();
      return ipcRenderer;
    },
    removeListener(channel, fn) {
      const l = listeners.get(channel);
      if (l) { const i = l.findIndex(x => x.fn === fn); if (i >= 0) l.splice(i, 1); }
      return ipcRenderer;
    },
    off(channel, fn) { return ipcRenderer.removeListener(channel, fn); },
    removeAllListeners(channel) { if (channel) listeners.delete(channel); else listeners.clear(); return ipcRenderer; },
  };
  const shell = {
    openExternal: (url) => call("open_external", { url: String(url) }),
    openPath: (p) => call("open_external", { url: String(p) }),
    showItemInFolder: (p) => call("open_external", { url: String(p).replace(/[\\/][^\\/]*$/, "") }),
  };
  // The one page that used Node's https (events.html) only fetches JSON.
  const https = {
    get(url, opts, cb) {
      if (typeof opts === "function") { cb = opts; }
      const handlers = {};
      const res = { statusCode: 0, on(ev, fn) { handlers[ev] = fn; return res; }, setEncoding() { } };
      fetch(String(url)).then(async r => {
        res.statusCode = r.status;
        cb && cb(res);
        const text = await r.text();
        handlers.data && handlers.data(text);
        handlers.end && handlers.end();
      }).catch(e => req._err && req._err(e));
      const req = { on(ev, fn) { if (ev === "error") req._err = fn; return req; }, end() { } };
      return req;
    },
  };
  const modules = { electron: { ipcRenderer, shell }, https };
  window.require = function (name) {
    if (name in modules) return modules[name];
    throw new Error(`require("${name}") is not available in the Tauri app`);
  };
  window.process = window.process || { platform: navigator.userAgent.includes("Windows") ? "win32" : navigator.userAgent.includes("Mac") ? "darwin" : "linux", env: {}, versions: {} };
  listen();

  // The settings page lists the computer's fonts with queryLocalFonts(),
  // which Electron answered silently and a webview asks permission for. The
  // backend reads them instead.
  window.queryLocalFonts = async () => {
    const r = await ipcRenderer.invoke("font:systemFamilies");
    return (Array.isArray(r) ? r : []).map(family => ({ family, fullName: family, postscriptName: family, style: "Regular" }));
  };

  // A few pages make file:// URLs for pictures on disk (custom backgrounds,
  // icons). The webview cannot load those; Tauri's asset protocol serves the
  // same files, so they are rewritten as they are set.
  const assetBase = /Windows|Android/.test(navigator.userAgent) ? "http://asset.localhost/" : "asset://localhost/";
  const fixUrl = (u) => {
    if (typeof u !== "string" || !/^file:/i.test(u)) return u;
    let p = decodeURIComponent(u.replace(/^file:\/\//i, ""));
    if (/^\/[A-Za-z]:/.test(p)) p = p.slice(1);
    return assetBase + encodeURIComponent(p);
  };
  const fixCss = (v) => typeof v === "string" ? v.replace(/url\((['"]?)(file:[^'")]+)\1\)/gi, (m, q, u) => `url(${q}${fixUrl(u)}${q})`) : v;
  window.__redstoneFileUrl = fixUrl;
  for (const [proto, prop] of [[HTMLImageElement.prototype, "src"], [HTMLSourceElement.prototype, "src"], [HTMLVideoElement.prototype, "src"], [HTMLLinkElement.prototype, "href"]]) {
    const d = Object.getOwnPropertyDescriptor(proto, prop);
    if (d && d.set) Object.defineProperty(proto, prop, { ...d, set(v) { d.set.call(this, fixUrl(v)); } });
  }
  const setAttr = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (n, v) {
    if ((n === "src" || n === "href") && typeof v === "string") v = fixUrl(v);
    else if (n === "style") v = fixCss(v);
    return setAttr.call(this, n, v);
  };
  const setProp = CSSStyleDeclaration.prototype.setProperty;
  CSSStyleDeclaration.prototype.setProperty = function (n, v, pr) { return setProp.call(this, n, fixCss(v), pr); };
  for (const prop of ["background", "backgroundImage", "content", "listStyleImage", "borderImage", "maskImage"]) {
    const d = Object.getOwnPropertyDescriptor(CSSStyleDeclaration.prototype, prop);
    if (d && d.set) Object.defineProperty(CSSStyleDeclaration.prototype, prop, { ...d, set(v) { d.set.call(this, fixCss(v)); } });
  }

  // WebKit (Linux, macOS) draws a <select> as a native control and ignores
  // the page's colours on it -- the white dropdowns Electron's Chromium never
  // had. Without the native look it takes the theme, and gets its arrow back
  // as a picture. WebView2 on Windows is Chromium and is left alone.
  if (!/Chrome\//.test(navigator.userAgent)) {
    const st = document.createElement("style");
    st.textContent = `select:not([multiple]):not([size]) {
      -webkit-appearance: none; appearance: none;
      background-image: url("data:image/svg+xml;utf8,<svg xmlns='http://www.w3.org/2000/svg' width='10' height='6'><path d='M0 0h10L5 6z' fill='%23cccccc'/></svg>");
      background-repeat: no-repeat; background-position: right 10px center; padding-right: 26px; }`;
    (document.head || document.documentElement).appendChild(st);
  }

  // Electron's draggable title bar was CSS (-webkit-app-region: drag), which
  // WebKitGTK and WebView2 drop. The rules are read from the stylesheets'
  // text, and a press on such an area (and not on a no-drag one, or a
  // control) moves the window.
  const drag = [], noDrag = [];
  const scan = (css) => {
    const re = /([^{}]+)\{([^}]*)\}/g; let m;
    while ((m = re.exec(css))) {
      const sel = m[1].trim(), body = m[2];
      if (/-webkit-app-region\s*:\s*drag/.test(body)) drag.push(sel);
      else if (/-webkit-app-region\s*:\s*no-drag/.test(body)) noDrag.push(sel);
    }
  };
  const collect = async () => {
    for (const st of document.querySelectorAll("style")) scan(st.textContent || "");
    for (const l of document.querySelectorAll('link[rel="stylesheet"]')) {
      try { scan(await (await fetch(l.href)).text()); } catch { }
    }
    for (const el of document.querySelectorAll("[style*='app-region']")) {
      if (/app-region\s*:\s*drag/.test(el.getAttribute("style"))) el.dataset.rlDrag = "1";
    }
  };
  if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", collect); else collect();
  const matches = (el, list) => list.some(sel => { try { return el.closest(sel); } catch { return false; } });
  document.addEventListener("mousedown", (e) => {
    if (e.button !== 0 || e.detail > 1) return;
    const t = e.target;
    if (!(t instanceof Element)) return;
    if (t.closest("button, a, input, select, textarea, [role=button], [contenteditable]")) return;
    if (matches(t, noDrag)) return;
    if (!(t.closest("[data-rl-drag]") || matches(t, drag))) return;
    call("window_control", { action: "drag" }).catch(() => { });
  });
  document.addEventListener("dblclick", (e) => {
    const t = e.target;
    if (t instanceof Element && !matches(t, noDrag) && (t.closest("[data-rl-drag]") || matches(t, drag))) call("window_control", { action: "maximize" }).catch(() => { });
  });
})();
