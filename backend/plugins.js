// Launcher plugins.
//
// A plugin is a folder in <userData>/plugins with a plugin.json in it, and
// up to two other things:
//
//   styles   CSS added to every page of the launcher, after its own -- the
//            same reach as the custom style sheet in Settings.
//   script   JavaScript that adds "updaters": options on an instance or a
//            server that decide which Minecraft version, loader or loader
//            version it should be on, checked on a schedule the user picks.
//
// What a script can do is the point of this file, so it is said once here:
//
//   - It runs in a hidden, sandboxed window: no Node, no require, no file
//     system, no child processes, its own empty session. Every request that
//     window makes for itself is cancelled.
//   - It reaches the network through one door, fetchText/fetchJSON: GET,
//     https only, only the hosts its plugin.json lists under
//     permissions.hosts, a megabyte at most, read as text. Nothing it fetches
//     is ever written to disk.
//   - It cannot touch an instance or a server. An updater's check() returns
//     a DECISION -- { version, loader, loaderVersion } -- which the launcher
//     checks (a real Minecraft version, a loader it knows for that kind of
//     thing, a version string that is only a version string) and then carries
//     out itself, through the same code the settings use, downloading only
//     from the places it always downloads from. There is no way to name a
//     file, a jar or a URL for the launcher to fetch or run.
//
// docs/plugins.md is the documentation for writing one.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const __dirname = path.dirname(fileURLToPath(import.meta.url));

const ID_RE = /^[a-z0-9][a-z0-9-]{0,39}$/;
const MAX_MANIFEST = 64 * 1024;
const MAX_SCRIPT = 256 * 1024;
const MAX_STYLES = 512 * 1024;
const MAX_FETCH = 1024 * 1024;
const FETCH_TIMEOUT = 15000;
const CHECK_TIMEOUT = 30000;
const SCHEDULES = ["launch", "startup", "daily", "hours", "time"];
const LOADERS = {
  instance: ["vanilla", "fabric", "quilt", "forge", "neoforge"],
  // Not "custom": a jar of the user's own is never something a plugin picks.
  server: ["vanilla", "paper", "purpur", "folia", "fabric", "quilt", "forge", "neoforge"],
};
const OPTION_TYPES = ["text", "number", "toggle", "select"];

function readSmall(file, max) {
  const st = fs.statSync(file);
  if (!st.isFile()) throw new Error(`${path.basename(file)} is not a file`);
  if (st.size > max) throw new Error(`${path.basename(file)} is larger than ${Math.round(max / 1024)} KB`);
  return fs.readFileSync(file, "utf8");
}

// A file named by the manifest, inside the plugin's own folder and nowhere
// else ("../" and absolute paths are refused).
function inside(dir, rel) {
  if (typeof rel !== "string" || !rel || path.isAbsolute(rel)) throw new Error(`bad file name ${JSON.stringify(rel)}`);
  const full = path.resolve(dir, rel);
  if (!full.startsWith(path.resolve(dir) + path.sep)) throw new Error(`${rel} is outside the plugin's folder`);
  return full;
}

// plugin.json, checked. Throws with a reason a person can act on.
function readManifest(dir) {
  const file = path.join(dir, "plugin.json");
  if (!fs.existsSync(file)) throw new Error("no plugin.json");
  let m;
  try { m = JSON.parse(readSmall(file, MAX_MANIFEST)); } catch (e) { throw new Error("plugin.json: " + e.message); }
  if (!m || typeof m !== "object") throw new Error("plugin.json is not an object");
  if (!ID_RE.test(String(m.id || ""))) throw new Error("id must be 1-40 lowercase letters, digits and dashes");
  if (!m.name || typeof m.name !== "string") throw new Error("name is missing");
  const styles = m.styles == null ? [] : (Array.isArray(m.styles) ? m.styles : [m.styles]);
  for (const s of styles) { if (!/\.css$/i.test(String(s))) throw new Error(`${s}: styles must be .css files`); inside(dir, s); }
  if (m.script != null) { if (!/\.js$/i.test(String(m.script))) throw new Error("script must be a .js file"); inside(dir, m.script); }
  const hosts = ((m.permissions && m.permissions.hosts) || []);
  if (!Array.isArray(hosts) || hosts.some(h => typeof h !== "string" || !/^[a-z0-9.-]+\.[a-z]{2,}$/i.test(h))) {
    throw new Error("permissions.hosts must be a list of host names, like api.example.com");
  }
  return {
    id: m.id,
    name: String(m.name).slice(0, 80),
    version: String(m.version || "").slice(0, 32),
    description: String(m.description || "").slice(0, 500),
    author: String(m.author || "").slice(0, 80),
    styles,
    script: m.script || null,
    hosts: hosts.map(h => h.toLowerCase()),
  };
}

// An updater as a script declared it, cut down to plain data that is safe to
// hand to the pages.
function cleanUpdater(u) {
  if (!u || typeof u !== "object") throw new Error("addUpdater needs an object");
  if (!ID_RE.test(String(u.id || ""))) throw new Error("an updater's id must be 1-40 lowercase letters, digits and dashes");
  const targets = (Array.isArray(u.targets) ? u.targets : ["instance", "server"]).filter(t => t === "instance" || t === "server");
  const schedules = (Array.isArray(u.schedules) ? u.schedules : SCHEDULES).filter(s => SCHEDULES.includes(s));
  const options = (Array.isArray(u.options) ? u.options : []).slice(0, 20).map((o) => {
    // An option's id only names a field of the saved settings, so camelCase
    // is fine there.
    if (!o || !/^[A-Za-z][A-Za-z0-9_-]{0,39}$/.test(String(o.id || ""))) throw new Error("an option's id must be 1-40 letters, digits, _ and -, starting with a letter");
    const type = OPTION_TYPES.includes(o.type) ? o.type : "text";
    const out = { id: o.id, type, label: String(o.label || o.id).slice(0, 80), hint: String(o.hint || "").slice(0, 300) };
    if (o.placeholder != null) out.placeholder = String(o.placeholder).slice(0, 120);
    if (o.default !== undefined) out.default = type === "toggle" ? !!o.default : type === "number" ? Number(o.default) : String(o.default);
    if (type === "select") out.choices = (Array.isArray(o.choices) ? o.choices : []).slice(0, 50)
      .map(c => (typeof c === "object" ? { value: String(c.value), label: String(c.label || c.value) } : { value: String(c), label: String(c) }));
    return out;
  });
  return {
    id: u.id,
    name: String(u.name || u.id).slice(0, 80),
    description: String(u.description || "").slice(0, 500),
    targets: targets.length ? targets : ["instance", "server"],
    schedules: schedules.length ? schedules : ["daily"],
    defaultSchedule: SCHEDULES.includes(u.defaultSchedule) && schedules.includes(u.defaultSchedule) ? u.defaultSchedule : (schedules[0] || "daily"),
    options,
  };
}

// What a check is allowed to come back with. Anything else is dropped, and a
// value that is not what it claims to be refuses the whole decision.
function validateDecision(d, kind, versionIds) {
  if (d == null) return null;
  if (typeof d !== "object") throw new Error("check() must return an object or null");
  const out = {};
  if (d.version != null) {
    const v = String(d.version);
    if (!versionIds.has(v)) throw new Error(`"${v}" is not a Minecraft version`);
    out.version = v;
  }
  if (d.loader != null) {
    const l = String(d.loader).toLowerCase();
    if (!LOADERS[kind].includes(l)) throw new Error(`"${l}" is not a loader ${kind === "server" ? "a server" : "an instance"} can run`);
    out.loader = l;
  }
  if (d.loaderVersion != null) {
    const lv = String(d.loaderVersion);
    if (lv && !/^[A-Za-z0-9][A-Za-z0-9.+_-]{0,63}$/.test(lv)) throw new Error(`"${lv}" is not a loader version`);
    out.loaderVersion = lv;
  }
  return Object.keys(out).length ? out : null;
}

// When an updater is next due. `last` is the last time it ran (ms).
function isDue(cfg, last, now, event) {
  const s = cfg.schedule;
  if (s === "launch") return event === "launch";
  if (s === "startup") return event === "startup";
  if (event !== "tick" && event !== "startup") return false;
  if (s === "daily") return !last || now - last >= 24 * 3600e3;
  if (s === "hours") {
    const h = Math.max(1, Math.min(24 * 7, Number(cfg.hours) || 6));
    return !last || now - last >= h * 3600e3;
  }
  if (s === "time") {
    const m = /^(\d{1,2}):(\d{2})$/.exec(String(cfg.time || ""));
    if (!m) return false;
    const at = new Date(now);
    at.setHours(Number(m[1]), Number(m[2]), 0, 0);
    return now >= at.getTime() && (!last || last < at.getTime());
  }
  return false;
}

/**
 * The plugin system, given what it needs from the launcher.
 *
 *   electron         { BrowserWindow, ipcMain, session, net }
 *   dir              where plugins live
 *   storage          the launcher's settings store (enabled list, last runs)
 *   hooks.targets()  [{ kind, id, name, version, loader, loaderVersion, pluginSettings, running }]
 *   hooks.apply(kind, id, decision)   carry a checked decision out
 *   hooks.versions() { latest: { release, snapshot }, ids: [...] }
 *   hooks.log(msg)
 *   hooks.changed()  the plugins were (re)loaded: pages re-read them
 */
function createPlugins({ electron, dir, storage, hooks }) {
  const { BrowserWindow, ipcMain, session, net } = electron;
  fs.mkdirSync(dir, { recursive: true });
  const plugins = new Map();     // id -> { manifest, dir, error, win, updaters: Map, styles }
  const bySender = new Map();    // webContents id -> plugin id
  const pending = new Map();     // request id -> { resolve, reject, timer }
  let seq = 0;

  const disabled = () => new Set(storage.get("pluginsDisabled", []) || []);
  const runs = () => storage.get("pluginRuns", {}) || {};
  const setRun = (key, t) => { const r = runs(); r[key] = t; storage.set("pluginRuns", r); };

  // ── the sandbox ──
  let sandboxSession = null;
  function sandbox() {
    if (sandboxSession) return sandboxSession;
    sandboxSession = session.fromPartition("launcher-plugins-sandbox", { cache: false });
    const host = "file://" + path.join(__dirname, "plugin-host.html").replace(/\\/g, "/");
    // Nothing leaves the window by itself: not a fetch, not an <img>, not a
    // WebSocket. Only the empty page it is loaded into.
    sandboxSession.webRequest.onBeforeRequest((details, cb) => {
      const u = String(details.url).replace(/\\/g, "/");
      cb({ cancel: !(u === host || u.startsWith(host + "?") || u.startsWith("devtools:")) });
    });
    sandboxSession.setPermissionRequestHandler((_wc, _perm, cb) => cb(false));
    try { sandboxSession.setPermissionCheckHandler(() => false); } catch { /* older Electron */ }
    return sandboxSession;
  }

  function startScript(p) {
    let code;
    try { code = readSmall(inside(p.dir, p.manifest.script), MAX_SCRIPT); }
    catch (e) { p.error = e.message; return; }
    const win = new BrowserWindow({
      show: false, width: 200, height: 200,
      webPreferences: {
        sandbox: true, nodeIntegration: false, contextIsolation: true,
        nodeIntegrationInSubFrames: false, webviewTag: false, javascript: true,
        session: sandbox(),
        preload: path.join(__dirname, "plugin-preload.cjs"),
        additionalArguments: ["--launcher-plugin=" + p.manifest.id],
      },
    });
    p.win = win;
    const wcId = win.webContents.id;
    bySender.set(wcId, p.manifest.id);
    win.webContents.setWindowOpenHandler(() => ({ action: "deny" }));
    win.webContents.on("will-navigate", (e) => e.preventDefault());
    win.webContents.on("console-message", (_e, level, message) => {
      if (level >= 2) hooks.log(`[plugin ${p.manifest.id}] ${message}`);
    });
    win.on("closed", () => { bySender.delete(wcId); if (p.win === win) p.win = null; });
    win.loadFile(path.join(__dirname, "plugin-host.html")).then(() => {
      // Run in the page itself, beside the one `launcher` object the preload
      // gives it -- not in the preload, which can reach the IPC.
      return win.webContents.executeJavaScript(`(()=>{try{${code}\n}catch(e){launcher._failed(String(e&&e.stack||e))}})();0`, true);
    }).catch((e) => { p.error = "the script did not start: " + e.message; });
  }

  function load() {
    for (const p of plugins.values()) { try { if (p.win && !p.win.isDestroyed()) p.win.destroy(); } catch { } }
    plugins.clear();
    const off = disabled();
    let entries = [];
    try { entries = fs.readdirSync(dir, { withFileTypes: true }).filter(d => d.isDirectory()); } catch { }
    for (const d of entries) {
      const pdir = path.join(dir, d.name);
      const p = { dir: pdir, folder: d.name, manifest: null, error: null, win: null, updaters: new Map(), styles: "" };
      try {
        p.manifest = readManifest(pdir);
        if (plugins.has(p.manifest.id)) throw new Error(`another plugin already has the id "${p.manifest.id}"`);
      } catch (e) {
        p.error = e.message;
        plugins.set("folder:" + d.name, p);
        continue;
      }
      p.enabled = !off.has(p.manifest.id);
      plugins.set(p.manifest.id, p);
      if (!p.enabled) continue;
      try {
        p.styles = p.manifest.styles.map(s => `/* ${p.manifest.id}: ${s} */\n` + readSmall(inside(pdir, s), MAX_STYLES)).join("\n");
      } catch (e) { p.error = e.message; }
      if (p.manifest.script) startScript(p);
    }
    // The pages re-read the style sheets and the options. A script's
    // updaters register a moment after it starts, so they are told again.
    if (hooks.changed) { hooks.changed(); setTimeout(() => hooks.changed(), 1500); }
  }

  // ── what the sandboxed scripts may ask for ──
  const pluginOf = (event) => plugins.get(bySender.get(event.sender.id));

  ipcMain.on("plugin-sandbox:register", (event, raw) => {
    const p = pluginOf(event);
    if (!p) return;
    try {
      const u = cleanUpdater(raw);
      p.updaters.set(u.id, u);
    } catch (e) { p.error = e.message; hooks.log(`[plugin ${p.manifest.id}] ${e.message}`); }
  });
  ipcMain.on("plugin-sandbox:failed", (event, msg) => {
    const p = pluginOf(event);
    if (p) { p.error = String(msg).slice(0, 500); hooks.log(`[plugin ${p.manifest.id}] ${p.error}`); }
  });
  ipcMain.on("plugin-sandbox:result", (event, { id, ok, value, error }) => {
    const w = pending.get(id);
    if (!w || w.sender !== event.sender.id) return;
    pending.delete(id);
    clearTimeout(w.timer);
    if (ok) w.resolve(value); else w.reject(new Error(String(error || "the check failed")));
  });
  ipcMain.handle("plugin-sandbox:fetch", async (event, url) => {
    const p = pluginOf(event);
    if (!p) throw new Error("not a plugin");
    let u;
    try { u = new URL(String(url)); } catch { throw new Error("not a URL"); }
    if (u.protocol !== "https:") throw new Error("only https:// addresses");
    if (!p.manifest.hosts.includes(u.hostname.toLowerCase())) {
      throw new Error(`${u.hostname} is not in this plugin's permissions.hosts`);
    }
    const ctl = new AbortController();
    const timer = setTimeout(() => ctl.abort(), FETCH_TIMEOUT);
    try {
      const res = await net.fetch(u.href, { method: "GET", redirect: "error", signal: ctl.signal, headers: { "User-Agent": "RedstoneLauncher-Plugin" } });
      const reader = res.body && res.body.getReader ? res.body.getReader() : null;
      let size = 0; const parts = [];
      if (reader) {
        for (;;) {
          const { done, value } = await reader.read();
          if (done) break;
          size += value.length;
          if (size > MAX_FETCH) { try { ctl.abort(); } catch { } throw new Error("the answer is larger than 1 MB"); }
          parts.push(Buffer.from(value));
        }
      }
      return { status: res.status, ok: res.ok, text: Buffer.concat(parts).toString("utf8") };
    } finally { clearTimeout(timer); }
  });

  // Ask a plugin's sandbox to run one updater's check.
  function askCheck(p, updaterId, ctx) {
    if (!p.win || p.win.isDestroyed()) return Promise.reject(new Error("the plugin is not running"));
    const id = ++seq;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { pending.delete(id); reject(new Error("the check took longer than 30 seconds")); }, CHECK_TIMEOUT);
      pending.set(id, { resolve, reject, timer, sender: p.win.webContents.id });
      p.win.webContents.send("plugin-sandbox:check", { id, updater: updaterId, ctx });
    });
  }

  // One updater on one target: ask, check the answer, carry it out.
  async function runOne(target, key, cfg, why) {
    const [pid, uid] = key.split("/");
    const p = plugins.get(pid);
    if (!p || !p.enabled) throw new Error("the plugin is not installed or is turned off");
    const u = p.updaters.get(uid);
    if (!u) throw new Error("the plugin has no such updater");
    if (!u.targets.includes(target.kind)) throw new Error(`it is not for ${target.kind}s`);
    const mc = await hooks.versions();
    const options = {};
    for (const o of u.options) options[o.id] = (cfg.options && cfg.options[o.id] !== undefined) ? cfg.options[o.id] : o.default;
    const raw = await askCheck(p, uid, {
      target: { kind: target.kind, name: target.name, version: target.version, loader: target.loader, loaderVersion: target.loaderVersion || "" },
      options, reason: why,
      minecraft: { latest: mc.latest, versions: mc.ids.slice(0, 1500) },
    });
    const decision = validateDecision(raw, target.kind, new Set(mc.ids));
    setRun(`${target.kind}:${target.id}:${key}`, Date.now());
    if (!decision) return { changed: false };
    const changes = {};
    if (decision.version && decision.version !== target.version) changes.version = decision.version;
    if (decision.loader && decision.loader !== target.loader) changes.loader = decision.loader;
    if (decision.loaderVersion !== undefined && decision.loaderVersion !== (target.loaderVersion || "")) changes.loaderVersion = decision.loaderVersion;
    if (!Object.keys(changes).length) return { changed: false };
    await hooks.apply(target.kind, target.id, changes, `${p.manifest.name}: ${u.name}`);
    return { changed: true, changes };
  }

  // Every enabled updater on every target that is due for this event.
  async function run(event, only) {
    const now = Date.now();
    let targets = [];
    try { targets = await hooks.targets(); } catch { return; }
    const r = runs();
    for (const t of targets) {
      if (only && !(only.kind === t.kind && String(only.id) === String(t.id))) continue;
      for (const [key, cfg] of Object.entries(t.pluginSettings || {})) {
        if (!cfg || !cfg.enabled) continue;
        if (!isDue(cfg, r[`${t.kind}:${t.id}:${key}`], now, event)) continue;
        // A running game or server is never changed under it; it is tried
        // again on the next tick once it has stopped.
        if (t.running && event !== "launch") continue;
        try {
          const out = await runOne(t, key, cfg, event);
          if (out.changed) hooks.log(`[plugins] ${t.kind} ${t.name}: ${JSON.stringify(out.changes)} (${key})`);
        } catch (e) {
          hooks.log(`[plugins] ${t.kind} ${t.name}, ${key}: ${e.message}`);
          setRun(`${t.kind}:${t.id}:${key}`, now);   // not again every minute
        }
      }
    }
  }

  // ── what the pages may ask for ──
  const listForPages = () => [...plugins.values()].map(p => ({
    id: p.manifest ? p.manifest.id : null,
    folder: p.folder,
    name: p.manifest ? p.manifest.name : p.folder,
    version: p.manifest ? p.manifest.version : "",
    description: p.manifest ? p.manifest.description : "",
    author: p.manifest ? p.manifest.author : "",
    hosts: p.manifest ? p.manifest.hosts : [],
    hasStyles: !!(p.manifest && p.manifest.styles.length),
    hasScript: !!(p.manifest && p.manifest.script),
    enabled: !!p.enabled,
    error: p.error,
    updaters: [...p.updaters.values()],
  }));

  ipcMain.handle("plugins:list", () => listForPages());
  ipcMain.handle("plugins:styles", () => [...plugins.values()].filter(p => p.enabled && p.styles).map(p => p.styles).join("\n"));
  ipcMain.handle("plugins:dir", () => dir);
  ipcMain.handle("plugins:reload", () => { load(); return listForPages(); });
  ipcMain.handle("plugins:setEnabled", (_e, { id, enabled }) => {
    const off = disabled();
    if (enabled) off.delete(id); else off.add(id);
    storage.set("pluginsDisabled", [...off]);
    load();
    return listForPages();
  });
  // Installing copies a folder in after checking its plugin.json; nothing in
  // it is run by installing it.
  function install(from) {
    try {
      const m = readManifest(from);
      const dest = path.join(dir, m.id);
      if (path.resolve(from) === path.resolve(dest)) return { success: true, list: listForPages() };
      fs.rmSync(dest, { recursive: true, force: true });
      fs.cpSync(from, dest, { recursive: true, filter: (src) => !/[\\/](node_modules|\.git)([\\/]|$)/.test(src) });
      load();
      return { success: true, id: m.id, list: listForPages() };
    } catch (e) { return { success: false, error: e.message }; }
  }
  ipcMain.handle("plugins:install", (_e, { from } = {}) => install(from));
  ipcMain.handle("plugins:remove", (_e, { id, folder }) => {
    const p = plugins.get(id) || plugins.get("folder:" + folder);
    if (!p) return { success: false, error: "not installed" };
    try { if (p.win && !p.win.isDestroyed()) p.win.destroy(); } catch { }
    fs.rmSync(p.dir, { recursive: true, force: true });
    load();
    return { success: true, list: listForPages() };
  });
  // "Check now", from an instance's or server's settings.
  async function checkNow({ kind, id, key, cfg }) {
    try {
      const t = (await hooks.targets()).find(x => x.kind === kind && String(x.id) === String(id));
      if (!t) return { success: false, error: "not found" };
      if (t.running) return { success: false, error: `Stop the ${kind === "server" ? "server" : "game"} first` };
      const out = await runOne(t, key, cfg || (t.pluginSettings || {})[key] || {}, "manual");
      return { success: true, ...out };
    } catch (e) { return { success: false, error: e.message }; }
  }
  ipcMain.handle("plugins:checkNow", (_e, a) => checkNow(a || {}));

  return {
    load,
    run,
    checkNow,
    install,
    list: listForPages,
    startTimer() {
      setTimeout(() => run("startup").catch(() => { }), 20000);
      setInterval(() => run("tick").catch(() => { }), 60000);
    },
    // Before a launch or a server start, for the "each time it starts" schedule.
    beforeStart: (kind, id) => run("launch", { kind, id }).catch(() => { }),
  };
}

export { createPlugins, readManifest, cleanUpdater, validateDecision, isDue, SCHEDULES };
