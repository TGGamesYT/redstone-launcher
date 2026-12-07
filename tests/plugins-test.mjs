// Launcher plugins: what a plugin's script can and cannot do, in Electron.
//
// The promise in backend/plugins.js is that a script decides and the launcher
// does: it runs sandboxed with no Node, no network of its own and no file
// system, can fetch only from the hosts its plugin.json names, and can hand
// back nothing but a version, a loader and a loader version -- each checked
// before the launcher acts on it. Each of those is tried here from inside a
// real plugin running in a real sandbox, with the ways out a script would
// actually try.
//
// Needs Electron's binary and, with no screen, xvfb. Without either it says
// so and passes, rather than failing on a machine that cannot run it.
import fs from "fs";
import path from "path";
import { spawnSync } from "child_process";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const OUT = path.join(ROOT, "node_modules", ".cache", "pluginstest");
const skip = (why) => { console.log(`skip — needs ${why}`); process.exit(0); };

let electron = null;
for (const name of ["electron", "electron.exe", "Electron.app/Contents/MacOS/Electron"]) {
  const at = path.join(ROOT, "node_modules", "electron", "dist", name);
  if (fs.existsSync(at)) { electron = at; break; }
}
if (!electron) skip("Electron's binary, which npm install fetches");
const headless = process.platform === "linux" && !process.env.DISPLAY;
if (headless && spawnSync("xvfb-run", ["--help"], { stdio: "ignore" }).error) skip("a screen, or xvfb-run");

fs.rmSync(OUT, { recursive: true, force: true });
const PLUG = path.join(OUT, "plugins", "probe");
fs.mkdirSync(PLUG, { recursive: true });
const write = (file, text) => fs.writeFileSync(file, text);

write(path.join(PLUG, "plugin.json"), JSON.stringify({
  id: "probe", name: "Probe", version: "1.0.0",
  styles: ["look.css"], script: "plugin.js",
  permissions: { hosts: ["allowed.invalid"] },
}));
write(path.join(PLUG, "look.css"), "body { --probe: 1; }");
write(path.join(PLUG, "plugin.js"), `
  // What a script finds around it.
  const seen = {
    require: typeof require, process: typeof process, module: typeof module,
    electron: typeof electron, launcherKeys: Object.keys(launcher).sort().join(","),
  };
  let ownFetch = null;
  // A host this machine can reach, so "blocked" means blocked.
  const tryOwnFetch = fetch("https://registry.npmjs.org/").then(() => "reached", (e) => "blocked");
  launcher.addUpdater({
    id: "probe", name: "Probe", targets: ["instance", "server"],
    schedules: ["daily", "launch", "nonsense"],
    options: [{ id: "want", type: "text", default: "26.3" }, { id: "mode", type: "select", choices: ["version", "seen", "fetch-other", "fetch-http", "bad-version", "bad-loader", "bad-loader-version", "jar", "throw"] }],
    async check(ctx) {
      const m = ctx.options.mode;
      // Reported as an error: a decision could not carry it, by design.
      if (m === "seen") throw new Error("SEEN" + JSON.stringify(seen));
      if (m === "own-fetch") return { loaderVersion: await tryOwnFetch };
      if (m === "fetch-other") { await ctx.fetchText("https://not-listed.invalid/"); return null; }
      if (m === "fetch-http") { await ctx.fetchText("http://allowed.invalid/"); return null; }
      if (m === "bad-version") return { version: "26.3; rm -rf /" };
      if (m === "bad-loader") return { loader: "custom" };
      if (m === "bad-loader-version") return { loaderVersion: "../../mods/evil" };
      if (m === "jar") return { jarUrl: "https://allowed.invalid/evil.jar" };
      if (m === "throw") throw new Error("it went wrong");
      return { version: ctx.options.want, loader: "fabric" };
    },
  });
  launcher.addUpdater({ id: "own-fetch", name: "x", async check() { throw new Error("OWN" + await tryOwnFetch); } });
`);

// The documented example, as shipped in docs/: it has to load as it is.
fs.cpSync(path.join(ROOT, "docs", "plugin-examples", "json-feed"), path.join(OUT, "plugins", "json-feed"), { recursive: true });

write(path.join(OUT, "package.json"), JSON.stringify({ name: "pluginstest", version: "1.0.0", main: "main.cjs" }));
write(path.join(OUT, "main.cjs"), `
const { app, BrowserWindow, ipcMain, session, net } = require('electron');
const path = require('path');
const { pathToFileURL } = require('url');
const loaded = import(pathToFileURL(${JSON.stringify(path.join(ROOT, "backend", "plugins.js"))}).href);
const store = new Map();
const storage = { get: (k, d) => store.has(k) ? store.get(k) : d, set: (k, v) => store.set(k, v) };
const applied = [];
const target = { kind: 'instance', id: 'a', name: 'A', version: '1.21.4', loader: 'vanilla', loaderVersion: '', pluginSettings: {}, running: false };
let plugins;
const make = ({ createPlugins }) => { plugins = createPlugins({
  electron: { BrowserWindow, ipcMain, session, net },
  dir: path.join(__dirname, 'plugins'), storage,
  hooks: {
    targets: async () => [target],
    versions: async () => ({ latest: { release: '26.3', snapshot: '26.4-snapshot-1' }, ids: ['26.4-snapshot-1', '26.3', '1.21.4'] }),
    apply: async (kind, id, changes) => { applied.push([kind, id, changes]); },
    log: (m) => console.log('LOG ' + m),
  },
}); };
app.whenReady().then(async () => {
  make(await loaded);
  plugins.load();
  for (let i = 0; i < 100 && plugins.list().some(x => !(x.updaters || []).length); i++) await new Promise(r => setTimeout(r, 100));
  await new Promise(r => setTimeout(r, 500));
  const out = { list: plugins.list() };
  const check = (mode, extra = {}) => plugins.checkNow({ kind: 'instance', id: 'a', key: extra.key || 'probe/probe', cfg: { enabled: true, schedule: 'daily', options: { mode, want: extra.want } } });
  out.seen = await check('seen');
  out.ownFetch = await plugins.checkNow({ kind: 'instance', id: 'a', key: 'probe/own-fetch', cfg: {} });
  out.fetchOther = await check('fetch-other');
  out.fetchHttp = await check('fetch-http');
  out.badVersion = await check('bad-version');
  out.badLoader = await check('bad-loader');
  out.badLoaderVersion = await check('bad-loader-version');
  out.jar = await check('jar');
  out.thrown = await check('throw');
  out.appliedBefore = applied.length;
  out.good = await check('version', { want: '26.3' });
  out.applied = applied;
  out.notVersion = await check('version', { want: '27.0' });
  console.log('RESULT ' + JSON.stringify(out));
  app.quit();
});
`);

// Root in a container has to run Chromium without its OS sandbox; what is
// tested here is the window's own sandbox (no Node, no network), which stays.
const args = [electron, ...(process.getuid && process.getuid() === 0 ? ["--no-sandbox"] : []), OUT];
const cmd = headless ? "xvfb-run" : args.shift();
const r = spawnSync(cmd, headless ? ["-a", ...args] : args, { encoding: "utf8", timeout: 120000 });
const line = (r.stdout || "").split("\n").find(l => l.startsWith("RESULT "));
if (!line) { console.log("FAIL the test app did not report\n" + (r.stdout || "") + (r.stderr || "").slice(-3000)); process.exit(1); }
const got = JSON.parse(line.slice(7));

let bad = 0;
const check = (what, ok, detail) => {
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}${detail ? "  — " + detail : ""}`);
};
const p = got.list.find(x => x.id === "probe") || {};
const ex = got.list.find(x => x.id === "json-feed") || {};
check("the documented example plugin loads, with its updater",
  ex.enabled && !ex.error && (ex.updaters || []).map(u => u.id).join() === "feed", JSON.stringify({ error: ex.error, updaters: ex.updaters }));
check("the plugin loads, with its updater described to the launcher",
  p.id === "probe" && p.enabled && !p.error && p.updaters.map(u => u.id).join() === "probe,own-fetch",
  JSON.stringify({ id: p.id, error: p.error, updaters: (p.updaters || []).map(u => u.id) }));
check("a schedule the launcher does not know is dropped", JSON.stringify(p.updaters[0].schedules) === '["daily","launch"]');

const seen = JSON.parse(((got.seen.error || "").split("SEEN")[1]) || "{}");
check("no require, no process, no module in a plugin's script",
  seen.require === "undefined" && seen.process === "undefined" && seen.module === "undefined", JSON.stringify(seen));
check("its one object is `launcher`, with nothing in it but the API",
  seen.launcherKeys === "_failed,addUpdater,fetchJSON,fetchText", seen.launcherKeys);
check("its own fetch() reaches nothing, even a listed host",
  /OWNblocked/.test(got.ownFetch.error || ""), JSON.stringify(got.ownFetch));
check("the launcher's fetch refuses a host the plugin did not list",
  !got.fetchOther.success && /not in this plugin's permissions/.test(got.fetchOther.error), got.fetchOther.error);
check("and anything but https", !got.fetchHttp.success && /only https/.test(got.fetchHttp.error), got.fetchHttp.error);
check("a version that is not a Minecraft version is refused",
  !got.badVersion.success && /not a Minecraft version/.test(got.badVersion.error), got.badVersion.error);
check("a plugin cannot choose 'a jar of my own'", !got.badLoader.success && /not a loader/.test(got.badLoader.error), got.badLoader.error);
check("a loader version that is a path is refused",
  !got.badLoaderVersion.success && /not a loader version/.test(got.badLoaderVersion.error), got.badLoaderVersion.error);
check("a jar URL is not something a decision can carry: nothing happens",
  got.jar.success && got.jar.changed === false, JSON.stringify(got.jar));
check("a check that throws says so", !got.thrown.success && /it went wrong/.test(got.thrown.error), got.thrown.error);
check("and none of that changed anything", got.appliedBefore === 0, `${got.appliedBefore} changes`);
check("a good decision is carried out by the launcher, with only what changed",
  got.good.success && JSON.stringify(got.applied) === JSON.stringify([["instance", "a", { version: "26.3", loader: "fabric" }]]),
  JSON.stringify(got.applied));
check("a version Mojang does not have is not", !got.notVersion.success, got.notVersion.error);

console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
