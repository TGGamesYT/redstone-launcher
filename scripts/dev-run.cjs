// `npm start` / `npm run app`: Electron, attached to this terminal -- and
// started again in this same terminal when the launcher asks to be
// restarted (it exits with 75; see app:relaunch in backend/main.js). Without
// this the restarted launcher was a process of its own, and the terminal it
// had been started from was left with nothing in it.
const { spawn } = require("child_process");
const path = require("path");
const electron = require("electron");          // the path to its binary, from node

const RESTART = 75;
function run() {
  const child = spawn(electron, [path.resolve(__dirname, ".."), ...process.argv.slice(2)], {
    stdio: "inherit",
    env: { ...process.env, RL_DEV_RUNNER: "1" },
  });
  child.on("exit", (code, signal) => {
    if (code === RESTART) { console.log("\n[dev-run] restarting the launcher...\n"); return run(); }
    process.exit(signal ? 1 : (code ?? 0));
  });
  for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => { try { child.kill(sig); } catch { } });
}
run();
