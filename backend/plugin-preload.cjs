// The one thing a plugin's script is given: `launcher`. This runs in the
// sandboxed window's preload, which can reach the main process; the script
// runs in the page and can only reach what is exposed here. See plugins.js.
"use strict";
const { contextBridge, ipcRenderer } = require("electron");

const checks = new Map();

async function fetchText(url) {
  const r = await ipcRenderer.invoke("plugin-sandbox:fetch", String(url));
  if (!r.ok) throw new Error(`${url} answered ${r.status}`);
  return r.text;
}
async function fetchJSON(url) {
  return JSON.parse(await fetchText(url));
}

contextBridge.exposeInMainWorld("launcher", {
  // An option on instances and/or servers that decides their version, loader
  // or loader version. `check` stays here; the rest is described to the
  // launcher.
  addUpdater(def) {
    if (!def || typeof def.check !== "function") throw new Error("addUpdater needs a check() function");
    checks.set(String(def.id), def.check);
    const meta = {};
    for (const k of ["id", "name", "description", "targets", "schedules", "defaultSchedule", "options"]) {
      if (def[k] !== undefined) meta[k] = JSON.parse(JSON.stringify(def[k]));
    }
    ipcRenderer.send("plugin-sandbox:register", meta);
  },
  fetchText,
  fetchJSON,
  _failed(msg) { ipcRenderer.send("plugin-sandbox:failed", String(msg)); },
});

ipcRenderer.on("plugin-sandbox:check", async (_e, { id, updater, ctx }) => {
  try {
    const fn = checks.get(updater);
    if (!fn) throw new Error(`no updater "${updater}"`);
    const value = await fn({ ...ctx, fetchText, fetchJSON });
    ipcRenderer.send("plugin-sandbox:result", { id, ok: true, value: value == null ? null : JSON.parse(JSON.stringify(value)) });
  } catch (e) {
    ipcRenderer.send("plugin-sandbox:result", { id, ok: false, error: String((e && e.message) || e) });
  }
});
