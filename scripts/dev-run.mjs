// `npm start` / `npm run app` / `npm run dev`: tauri dev, attached to this terminal, with one addition:
// when the launcher is asked (Settings > Update channel) to switch this
// checkout to another edition's branch, it leaves a request and quits, and
// this does the switch -- checkout, npm install, that edition's dev command
// -- in the same terminal (scripts/dev-switch.mjs).
import path from "path";
import fs from "fs";
import { spawn, spawnSync } from "child_process";
import { fileURLToPath } from "url";
import { takeRequest, perform, start } from "./dev-switch.mjs";

const repo = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const child = spawn("npx tauri dev " + process.argv.slice(2).join(" "), {
  cwd: repo, stdio: "inherit", shell: true, env: { ...process.env, RL_DEV_RUNNER: "1" },
});
for (const sig of ["SIGINT", "SIGTERM"]) process.once(sig, () => { try { child.kill(sig); } catch { } });

// tauri dev should end when the app quits. If it lingers once a switch was
// asked for, it is stopped, so the switch is not left waiting.
const gitDir = (() => { const r = spawnSync("git", ["rev-parse", "--git-dir"], { cwd: repo, encoding: "utf8" }); return r.status === 0 ? path.resolve(repo, r.stdout.trim()) : null; })();
let askedAt = 0;
const watch = setInterval(() => {
  if (!gitDir || !fs.existsSync(path.join(gitDir, "redstone-switch.json"))) return;
  askedAt ||= Date.now();
  if (Date.now() - askedAt < 8000 || child.exitCode !== null) return;
  if (process.platform === "win32") spawnSync("taskkill", ["/pid", String(child.pid), "/T", "/F"], { stdio: "ignore" });
  else try { child.kill("SIGTERM"); } catch { }
}, 1000);

child.on("exit", async (code, signal) => {
  clearInterval(watch);
  const req = takeRequest(repo);
  if (req) {
    const command = perform(repo, req);
    if (command) process.exit(await start(repo, command));
  }
  process.exit(signal ? 1 : (code ?? 0));
});
