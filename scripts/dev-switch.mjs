// Switching editions from a checkout (Settings > General > Update channel,
// when the launcher runs from source, either edition).
//
// The launcher itself only checks and asks: it makes sure the tree has no
// uncommitted changes, fetches the other branch, leaves a request in
// .git/redstone-switch.json (inside .git, so the tree stays clean) and quits.
// Then, with nothing of it running any more:
//
//   * started by a dev runner (npm start on main, npm run dev on tauri),
//     that runner finds the request and does the switch in the same
//     terminal;
//   * started any other way, the launcher started this script on its own
//     (`node dev-switch.mjs --wait <pid> <repo>`), which waits for it to be
//     gone and does the same.
//
// The switch: git checkout <branch>, fast-forward it to what was fetched,
// npm install, and the other edition's dev command. If the checkout fails
// (a file in the way), the edition that was running is started again instead
// and the reason is printed, so there is never nothing running.
import fs from "fs";
import path from "path";
import { spawnSync, spawn } from "child_process";
import { fileURLToPath } from "url";

const REQUEST = "redstone-switch.json";

function gitDir(repo) {
  const r = spawnSync("git", ["rev-parse", "--git-dir"], { cwd: repo, encoding: "utf8" });
  return r.status === 0 ? path.resolve(repo, r.stdout.trim()) : null;
}

/** The request the launcher left, taken (so it is acted on once), or null. */
export function takeRequest(repo) {
  const dir = gitDir(repo);
  if (!dir) return null;
  const file = path.join(dir, REQUEST);
  try {
    const req = JSON.parse(fs.readFileSync(file, "utf8"));
    fs.rmSync(file, { force: true });
    return req && req.branch && req.dev ? req : null;
  } catch { return null; }
}

const run = (cmd, args, cwd) => spawnSync(cmd, args, { cwd, stdio: "inherit", shell: process.platform === "win32" }).status === 0;

/** Does the switch; returns the dev command to start now. */
export function perform(repo, req) {
  const say = (m) => console.log(`[switch] ${m}`);
  say(`switching this checkout to ${req.branch}...`);
  if (!run("git", ["checkout", req.branch], repo)) {
    say(`git checkout ${req.branch} failed (see above); starting ${req.back?.branch || "the same edition"} again instead.`);
    return req.back?.dev || null;
  }
  // Up to date with what the launcher fetched; a branch with commits of its
  // own that are not on the remote is left as it is.
  if (!run("git", ["merge", "--ff-only", "--quiet", `origin/${req.branch}`], repo)) {
    say(`${req.branch} has commits the remote does not; left as it is.`);
  }
  say("npm install...");
  if (!run("npm", ["install"], repo)) say("npm install failed (see above); starting anyway.");
  return req.dev;
}

/** Starts a dev command attached to this terminal; resolves with its exit code. */
export function start(repo, command) {
  console.log(`[switch] ${command}`);
  return new Promise((resolve) => {
    const child = spawn(command, { cwd: repo, stdio: "inherit", shell: true, env: process.env });
    child.on("exit", (code) => resolve(code ?? 0));
    child.on("error", () => resolve(1));
  });
}

const alive = (pid) => { try { process.kill(pid, 0); return true; } catch (e) { return e.code === "EPERM"; } };

// On its own: node dev-switch.mjs --wait <pid> <repo>
if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const pid = Number(args[args.indexOf("--wait") + 1]);
  const repo = path.resolve(args[args.length - 1]);
  const t0 = Date.now();
  while (pid && alive(pid) && Date.now() - t0 < 60000) await new Promise(r => setTimeout(r, 300));
  await new Promise(r => setTimeout(r, 1500)); // its dev tools let go too
  const req = takeRequest(repo);
  if (!req) { console.log("[switch] nothing to do"); process.exit(0); }
  const command = perform(repo, req);
  process.exit(command ? await start(repo, command) : 1);
}
