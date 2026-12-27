/**
 * The shell: the title bar and the sidebar, once, for the whole launcher.
 *
 * Every page used to carry its own copy of both, so navigating anywhere threw
 * them away and built them again -- the window controls flickered, the
 * instance list was fetched afresh, the running-instances pill restarted its
 * poll, and the sidebar's highlight flashed off and on. Now the bars are the
 * shell's and the page you are on lives in a frame underneath them.
 *
 * What this file does is small, because the design is doing the work: the
 * frame covers the whole window and the bars are drawn over it, so no page's
 * layout changes at all. What is left is
 *
 *   - sending the sidebar's links to the frame instead of the shell, which is
 *     the one thing that would otherwise navigate the shell away and leave
 *     nothing behind,
 *   - marking which page is open, since the shell's own URL never changes and
 *     so cannot say,
 *   - keeping the window title the frame's title.
 *
 * Back and forward need nothing: they go through the main process, and a
 * frame's navigations are part of the window's own session history.
 */
(function () {
  const frame = document.getElementById("view");
  if (!frame) return;

  // Only the launcher's own pages, and only by file name. A sidebar link is
  // ours by definition, but this is also what `shellNavigate` accepts from a
  // page, so it is checked rather than trusted.
  const ourPage = (href) => {
    const name = String(href || "").trim();
    if (!name || /^[a-z]+:/i.test(name) && !/^\.?\//.test(name)) {
      // Anything with a scheme (http:, mailto:, …) is not one of ours.
      if (/^[a-z][a-z0-9+.-]*:/i.test(name)) return null;
    }
    // A bare page, optionally with a query or a hash.
    return /^[\w.-]+\.html(\?[^#]*)?(#.*)?$/.test(name) ? name : null;
  };

  // ── the loading screen ────────────────────────────────────────────────────
  //
  // The shell's, not the page's. Up when a change starts, down when the page
  // asked for says it is ready. See the #shell-loading comment in shell.html
  // for why, and hideLoadingOverlay in sidebar.js for the other half.
  const overlay = document.getElementById("shell-loading");
  let settleTimer = 0, capTimer = 0, upAt = 0;

  // Long enough that a slow page is covered, short enough that a stuck one
  // does not hide the launcher. The page's own loading screen takes over if
  // it really is still loading.
  const LOADING_CAP = 6000;
  // Up for at least this long once it is up, so a page that arrives in a
  // frame or two does not flash it.
  const LOADING_MIN = 260;

  const FADE_IN = 180;     // matches #shell-loading.arriving.on
  function loadingUp(what, fade) {
    if (!overlay) return 0;
    const sub = overlay.querySelector(".loading-subtext");
    if (sub) sub.textContent = what || "Loading...";
    clearTimeout(settleTimer); clearTimeout(capTimer);
    upAt = Date.now();
    const wasUp = overlay.classList.contains("on");
    let wait = 0;
    if (fade && !wasUp) {
      // From wherever it is: nothing, or partway through fading out.
      const from = overlay.classList.contains("going") ? parseFloat(getComputedStyle(overlay).opacity) || 0 : 0;
      overlay.classList.remove("going", "on");
      overlay.classList.add("arriving");
      overlay.style.opacity = String(from);
      void overlay.offsetWidth;          // start the transition from there
      overlay.style.opacity = "";
      overlay.classList.add("on");
      wait = Math.round(FADE_IN * (1 - from));
    } else {
      overlay.classList.remove("going", "arriving");
      overlay.classList.add("on");
    }
    capTimer = setTimeout(() => loadingDown(true), LOADING_CAP);
    return wait;
  }

  function loadingDown(now) {
    if (!overlay || !overlay.classList.contains("on")) return;
    const left = now ? 0 : Math.max(0, LOADING_MIN - (Date.now() - upAt));
    clearTimeout(settleTimer); clearTimeout(capTimer);
    settleTimer = setTimeout(() => {
      overlay.classList.remove("on", "arriving");
      overlay.classList.add("going");
      // Off the paint path once it has faded, so it cannot sit over the page
      // eating clicks.
      settleTimer = setTimeout(() => overlay.classList.remove("going"), 340);
    }, left);
  }

  // Raising the loading screen, reachable from the page itself.
  //
  // A page asks for it with postMessage, which is delivered in a LATER task
  // -- and the page carries on and changes what it is showing in this one.
  // So the change could be painted before the curtain was over it, which is
  // the whole complaint. Called straight, it is up before the page's next
  // line runs. The message is still listened for, for anything that cannot
  // reach us directly.
  //
  // Underscored so it is plainly not part of any page's API, and so the
  // command mirroring below leaves it alone.
  window.__shellLoadingUp = loadingUp;
  // Up from the first paint (it is "on" in the markup): the bars used to be
  // drawn over an empty window for a moment before anything asked for it.
  // The same cap as any other time it is up, should the page never say.
  if (overlay && overlay.classList.contains("on")) { upAt = Date.now(); capTimer = setTimeout(() => loadingDown(true), LOADING_CAP); }

  /** Show a page in the frame. */
  function navigate(href) {
    const page = ourPage(href);
    if (!page) return false;
    // The page that is already open, asked for again: reloaded, which is what
    // its button is for -- it is also how Instances and the Server Manager
    // get back to their list from inside one instance or server. Setting the
    // frame's src to the value it already has is not guaranteed to load it
    // again, so it is told to.
    const file = page.split(/[?#]/)[0].toLowerCase();
    if (file === here && (frame.getAttribute("src") || "") === page) {
      const wait = loadingUp(label(page), true);
      // The button's own page, not whatever the page's address became since:
      // inside an instance the address carries ?i=..., and reloading THAT
      // stayed inside the instance instead of going back to the list.
      clearTimeout(pendingNav);
      const go = () => {
        pendingNav = 0;
        try { frame.contentWindow.location.assign(page); }
        catch { frame.setAttribute("src", page); }
      };
      if (wait > 0) pendingNav = setTimeout(go, wait); else go();
      markCurrent(file);
      return true;
    }
    // Same page, different query: still a navigation, because that is how
    // these pages are told which instance or server to open.
    //
    // The loading screen fades in first and the page is changed once it is
    // fully over it. A second click during the fade replaces the first.
    const wait = loadingUp(label(page), true);
    clearTimeout(pendingNav);
    const go = () => { pendingNav = 0; frame.setAttribute("src", page); };
    if (wait > 0) pendingNav = setTimeout(go, wait); else go();
    // Marked now rather than waiting to be told, so the sidebar answers the
    // click immediately instead of a beat later.
    markCurrent(page.split(/[?#]/)[0]);
    return true;
  }
  let pendingNav = 0;

  // What the loading screen says it is doing. The sidebar already has a name
  // for every page it links to -- its tooltip -- so the words come from there
  // rather than from a second list that could disagree with it.
  // What each page is called.
  //
  // Taken from the sidebar's own tooltips at first, which was neat and
  // wrong: the accounts button's tooltip is the name of whoever is signed
  // in, so opening it announced "Opening Steve…". A page's name is a fixed
  // thing and is written down as one; the tooltip is only a fallback for a
  // page this list does not know.
  const PAGE_NAMES = {
    "index.html": "Home",
    "instances.html": "Instances",
    "modrinth.html": "the Mod Browser",
    "modrinth_user.html": "a profile",
    "modrinth_project.html": "a project",
    "curseforge_project.html": "a project",
    "server.html": "Server Manager",
    "profile-manager.html": "Skins",
    "skin-editor.html": "the Skin Editor",
    "settings.html": "Settings",
    "events.html": "Events",
  };

  function label(page) {
    const file = String(page).split(/[?#]/)[0].toLowerCase();
    if (PAGE_NAMES[file]) return "Opening " + PAGE_NAMES[file] + "…";
    for (const a of document.querySelectorAll(".sidebar a[href]")) {
      if ((a.getAttribute("href") || "").split("/").pop().toLowerCase() !== file) continue;
      const li = a.querySelector("li") || a.closest("li");
      const span = (li || a).querySelector("span:not(.provider-icon)");
      const name = span && span.textContent && span.textContent.trim();
      if (name) return "Opening " + name + "…";
    }
    return "Loading...";
  }
  window.shellNavigate = navigate;

  // The sidebar's links, which are ordinary anchors so that each page still
  // works on its own. In the shell they must move the FRAME: left alone they
  // would navigate the shell to the page and the bars would go with it, which
  // is the whole thing this is here to stop.
  //
  // Captured, so this runs before the handler sidebar.js puts on the link for
  // the in-page case.
  document.addEventListener("click", (e) => {
    if (!e.target || !e.target.closest) return;
    // The button, not just the icon in it.
    //
    // Three of the sidebar's buttons have the link INSIDE the <li> and around
    // the icon alone -- the instance shortcuts, Skins and Settings -- so a
    // 24-pixel icon was the only part of a 50-pixel button that did anything,
    // and clicking the button next to its icon did nothing at all. Where a
    // click lands in a sidebar button that holds a link, the link is what was
    // meant.
    const a = e.target.closest("a[href]")
      || (() => {
        const li = e.target.closest(".sidebar li");
        return li ? li.querySelector("a[href]") : null;
      })();
    if (!a) return;
    const href = a.getAttribute("href");
    if (!ourPage(href)) return;                 // let the browser deal with it
    e.preventDefault();
    e.stopPropagation();
    navigate(href);
  }, true);

  // Which page is open.
  //
  // The shell cannot look: these are file:// documents, and a file:// page is
  // its own opaque origin, so reading a frame's location is not allowed --
  // in Electron as much as in a browser. So the page says, through a message
  // (see theme-boot.js), and the shell also remembers what it last navigated
  // to, for the moment before the page has had a chance to speak.
  let here = "";

  function markCurrent(page) {
    if (page) here = String(page).toLowerCase();
    if (!here) return;
    for (const a of document.querySelectorAll(".sidebar a[href]")) {
      const target = (a.getAttribute("href") || "").split("/").pop().toLowerCase();
      const button = a.querySelector("li")
        || (a.parentElement && a.parentElement.tagName === "LI" ? a.parentElement : null);
      if (!button) continue;
      button.classList.toggle("current", !!target && target === here);
    }
  }

  // The page tells us what it is and what it is called, for the same reason.
  window.addEventListener("message", (e) => {
    const m = e.data;
    if (!m) return;
    if (m.rsShell === "page") {
      if (m.page) markCurrent(m.page);
      if (m.title) document.title = m.title;
      return;
    }
    // "I have finished loading" -- the moment the page would have taken its
    // own loading screen down, so it is the moment to take ours down.
    if (m.rsShell === "ready") loadingDown();
    // A page asking for the loading screen for something it is doing in
    // place -- going into an instance and back, say. Same screen, so what it
    // looks like and where it is never changes.
    if (m.rsShell === "loading") loadingUp(m.text || "Loading...");
    // A page changing page on its own, which the shell cannot see coming.
    // Only if the loading screen is not already up, so this does not restart
    // one the shell itself raised a moment ago and lose what it says.
    if (m.rsShell === "leaving" && overlay && !overlay.classList.contains("on")) loadingUp();
  });

  // ── the page's console commands, from the shell's console ────────────────
  //
  // The launcher is one window with the page in a frame, so devtools opens on
  // the shell -- and every helper a page defines for the console
  // (playerRenderAnimPlay, viewAdmin, and the rest) lives one frame down.
  // Typing one gave "undefined", which is true and useless: you were on the
  // skins page, just not in the frame the skins page is in.
  //
  // So whatever the page puts on its own window is mirrored here, as a
  // forwarder, for as long as that page is the one open. `page` is the same
  // thing without the guesswork: page.whatever(...) always reaches the frame.
  const mirrored = new Set();

  function dropMirrors() {
    for (const name of mirrored) {
      try { delete window[name]; } catch { /* not ours to remove after all */ }
    }
    mirrored.clear();
  }

  /** The frame's window, or null when it cannot be reached. */
  function frameWindow() {
    try {
      const w = frame.contentWindow;
      // Touching a property is the only way to find out whether it is
      // reachable; a page from somewhere else throws here.
      return w && w.document ? w : null;
    } catch { return null; }
  }

  // Anything a page would not have meant as a command. The page's own
  // globals are what is wanted; the ones every document has are not.
  const NOT_COMMANDS = new Set([
    "window", "self", "document", "location", "history", "navigator", "parent",
    "top", "frames", "length", "opener", "closed", "name", "status", "console",
    "require", "module", "exports", "process", "global", "Buffer", "__dirname",
    "__filename", "onload", "onerror", "onmessage", "alert", "confirm", "prompt",
    "fetch", "localStorage", "sessionStorage", "crypto", "performance",
  ]);

  function mirrorCommands() {
    dropMirrors();
    const w = frameWindow();
    if (!w) return;
    let names = [];
    try { names = Object.keys(w); } catch { return; }
    for (const name of names) {
      if (NOT_COMMANDS.has(name) || name.startsWith("_")) continue;
      // Never shadow something the shell has of its own: the shell's copy is
      // the one that works on the shell.
      if (Object.prototype.hasOwnProperty.call(window, name)) continue;
      let value;
      try { value = w[name]; } catch { continue; }
      if (typeof value !== "function") continue;
      try {
        Object.defineProperty(window, name, {
          configurable: true,
          // Looked up at call time rather than captured, so a page that
          // replaces one of its own functions is still the one that runs.
          value: function (...args) {
            const live = frameWindow();
            const fn = live && live[name];
            if (typeof fn !== "function") {
              throw new Error(`${name}() belongs to the page in the frame, and that page has gone.`);
            }
            return fn.apply(live, args);
          },
        });
        mirrored.add(name);
      } catch { /* a name that will not take a definition is not worth one */ }
    }
  }

  // Everything the page has, under one name, whether or not it was mirrored.
  try {
    Object.defineProperty(window, "page", {
      configurable: true,
      get() {
        const w = frameWindow();
        if (!w) return null;
        return new Proxy(w, {
          get(target, prop) {
            const v = target[prop];
            return typeof v === "function" ? v.bind(target) : v;
          },
          set(target, prop, v) { target[prop] = v; return true; },
          has(target, prop) { return prop in target; },
        });
      },
    });
  } catch { /* something already owns `page`; the mirrors still work */ }

  frame.addEventListener("load", mirrorCommands);

  // A page that came up without Node.
  //
  // Every page here starts with require('electron'), and the frame is given
  // Node by nodeIntegrationInSubFrames -- which, now and then, a frame
  // loading in the same moment as something else does not get. The page's
  // scripts then all fail on their first line and it sits there empty (the
  // home page, most often, since it loads with the shell), and the main
  // process's messages to it fail with "Attempted to get the 'ipcNative'
  // object but it was missing". So each page is checked as it loads, and one
  // without Node is loaded again -- twice at most in a row, so a page that
  // really cannot have it is not reloaded for ever.
  let bindinglessTries = 0;
  frame.addEventListener("load", () => {
    let w = null;
    try { w = frame.contentWindow; } catch { return; }
    // A frame whose address cannot be read is not one this check is for
    // (reading it throws, rather than answering, where frames are separate).
    try { if (!w || !/^file:/i.test(String(w.location && w.location.href || ""))) return; } catch { return; }
    let hasNode = false;
    try { hasNode = typeof w.require === "function" && !!w.require("electron").ipcRenderer; } catch { hasNode = false; }
    if (hasNode) { bindinglessTries = 0; return; }
    if (bindinglessTries >= 2) { console.error("[shell] the page came up without Node twice; leaving it"); return; }
    bindinglessTries++;
    console.warn("[shell] the page came up without Node; loading it again");
    try { w.location.reload(); } catch { frame.setAttribute("src", frame.getAttribute("src") || "index.html"); }
  });
  // The frame may already be up by the time this runs.
  mirrorCommands();

  markCurrent();

  // ── A page that did not arrive ────────────────────────────────────────────
  //
  // The shell is the window: the bars are its, and everything else is the
  // frame. So a frame that fails to load is not a blank area, it is the
  // whole launcher looking empty, with the bars drawn over nothing and no
  // way back -- there is nothing to click that would reload it.
  //
  // It was reported happening once, on a first open, and I could not make it
  // happen again, so this does not claim to know why. What it does is
  // notice: if the frame has no page in it a few seconds in, it is loaded
  // again, once. A reload that was not needed costs nothing, because this
  // only ever runs when there is nothing on screen to disturb.
  function framePage() {
    try {
      const doc = frame.contentDocument;
      // Cross-origin would throw; ours never is. A document with no body,
      // or a body with nothing in it, is a page that did not arrive.
      return doc && doc.body && doc.body.childElementCount > 0 ? doc : null;
    } catch { return null; }        // mid-navigation: not an answer either way
  }
  let triedAgain = false;
  function checkFrameArrived() {
    if (triedAgain || framePage()) return;
    triedAgain = true;
    const want = frame.getAttribute("src") || "index.html";
    console.warn("[shell] nothing loaded in the frame; asking for", want, "again");
    try {
      // `src` set to what it already is does not navigate, so it is cleared
      // first. location.replace would also do it, but there may be no
      // location to ask.
      frame.src = "about:blank";
      setTimeout(() => { frame.src = want; }, 0);
    } catch { /* nothing more to try from here */ }
  }
  setTimeout(checkFrameArrived, 5000);

  // ── Being told to show something ──────────────────────────────────────────
  //
  // A desktop shortcut or a redstonelauncher:// link names a page and some
  // parameters. The main process used to load that straight into the window,
  // which now would replace the shell; it asks for it to be framed instead.
  //
  // Asked for as well as listened for, because on a cold start the link is
  // dispatched while this page is still loading, and a message sent to a
  // window that is not listening yet goes nowhere.
  try {
    const { ipcRenderer } = require("electron");
    ipcRenderer.on("shell-navigate", (_e, page) => { navigate(page); });
    ipcRenderer.invoke("shell:pending").then((page) => { if (page) navigate(page); }).catch(() => { });
  } catch { /* not in the app */ }

  // ── Plugin scripts, on a phone ───────────────────────────────────────────
  //
  // A desktop runs each plugin's script in a hidden webview of its own; a
  // phone has one webview, so they run here, in Web Workers (a worker gets
  // none of the app's own scripts). The backend sends the code with its own
  // ways out removed (WORKER_SHIM_JS); what a worker says is passed to the
  // backend under the token it was started with, never anything it names
  // itself, so it can only ever speak as its own plugin.
  if (window.__redstonePhone) {
    try {
      const { ipcRenderer } = require("electron");
      const workers = new Map();   // token -> Worker
      const stop = (token) => { const w = workers.get(token); if (w) { try { w.terminate(); } catch { } workers.delete(token); } };
      const start = async (token) => {
        stop(token);
        const src = await ipcRenderer.invoke("plugins:workerSource", { token }).catch(() => null);
        if (!src || !src.code) return;
        const url = URL.createObjectURL(new Blob([src.code], { type: "text/javascript" }));
        const w = new Worker(url);
        URL.revokeObjectURL(url);
        w.onmessage = async (e) => {
          const m = e.data || {};
          if (typeof m.what !== "string") return;
          const value = await ipcRenderer.invoke("plugins:workerMessage", { token, what: m.what, body: String(m.body ?? "") }).catch((err) => ({ error: String(err) }));
          if (m.id && workers.get(token) === w) w.postMessage({ reply: m.id, value });
        };
        w.onerror = (e) => { ipcRenderer.invoke("plugins:workerMessage", { token, what: "failed", body: String(e.message || "the script stopped") }).catch(() => { }); };
        workers.set(token, w);
      };
      ipcRenderer.on("plugin-host:start", (_e, m) => { if (m && m.token) start(m.token); });
      ipcRenderer.on("plugin-host:stopAll", () => { for (const t of [...workers.keys()]) stop(t); });
      ipcRenderer.on("plugin-host:check", (_e, m) => { const w = m && workers.get(m.token); if (w) w.postMessage({ rlCheck: m.check }); });
      ipcRenderer.invoke("plugins:hosts").then((list) => { for (const t of list || []) if (!workers.has(t)) start(t); }).catch(() => { });
    } catch { /* not in the app */ }
  }
})();
