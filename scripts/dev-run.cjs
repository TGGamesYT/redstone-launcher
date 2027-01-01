// `npm start` / `npm run app`: Electron, attached to this terminal -- and
// started again in this same terminal when the launcher asks to be
// restarted (it exits with 75; see app:relaunch in backend/main.js). Without
// this the restarted launcher was a process of its own, and the terminal it
// had been started from was left with nothing in it.
const { spawn } = require("child_process");
const path = require("path");
const electron = require("electron");          // the path to its binary, from node

// The e4mc helper is a Rust program built separately (npm run sidecar), and
// a release build does that every time -- but a start from a checkout never
// did, so the launcher kept running a helper older than its own source and
// fell back for anything the source had gained since (outliving the
// launcher, most recently). Built again here when its source is newer than
// what is built; not having Rust only means a warning, as before.
function freshSidecar() {
  const fs = require("fs");
  const crate = path.resolve(__dirname, "..", "sidecar", "quiclime");
  const exe = process.platform === "win32" ? "quiclime.exe" : "quiclime";
  const newest = (dir) => {
    let t = 0;
    try { for (const f of fs.readdirSync(dir, { withFileTypes: true })) {
      const p = path.join(dir, f.name);
      t = Math.max(t, f.isDirectory() ? newest(p) : fs.statSync(p).mtimeMs);
    } } catch { }
    return t;
  };
  const src = Math.max(newest(path.join(crate, "src")), (() => { try { return fs.statSync(path.join(crate, "Cargo.toml")).mtimeMs; } catch { return 0; } })());
  let built = 0;
  try { built = fs.statSync(path.join(crate, "target", "release", exe)).mtimeMs; } catch { }
  if (!src || (built && built >= src)) return;
  console.log("[dev-run] the e4mc helper is older than its source; building it...");
  const r = require("child_process").spawnSync(process.execPath, [path.resolve(__dirname, "build-sidecar.mjs")], { stdio: "inherit" });
  if (r.status !== 0) console.log("[dev-run] the e4mc helper could not be built (is Rust installed?); the launcher falls back to what it can do without it.");
}
freshSidecar();

const RESTART = 75;
const repo = path.resolve(__dirname, "..");
// Loaded now, while this branch's copy is the one on disk.
const switcher = import(require("url").pathToFileURL(path.join(__dirname, "dev-switch.mjs")).href).catch(() => null);
function run() {
  const child = spawn(electron, [path.resolve(__dirname, ".."), ...process.argv.slice(2)], {
    stdio: "inherit",
    env: { ...process.env, RL_DEV_RUNNER: "1" },
  });
  child.on("exit", async (code, signal) => {
    if (code === RESTART) { console.log("\n[dev-run] restarting the launcher...\n"); return run(); }
    // Settings > Update channel, from a checkout: the launcher left a
    // request to switch this checkout to another edition's branch and quit.
    // Done here, in the same terminal (scripts/dev-switch.mjs).
    const sw = await switcher;
    const req = sw && sw.takeRequest(repo);
    if (req) {
      const command = sw.perform(repo, req);
      if (command) return process.exit(await sw.start(repo, command));
    }
    process.exit(signal ? 1 : (code ?? 0));
  });
  for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => { try { child.kill(sig); } catch { } });
}
run();
