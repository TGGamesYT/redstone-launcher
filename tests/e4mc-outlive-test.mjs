// A server shared over e4mc keeps being shared when the launcher goes away
// -- closed, restarted, updated -- and the next launcher picks the share back
// up: it can see it, hear from it and stop it.
//
// The helper is started detached with --detached, its output going to a log
// file rather than a pipe that dies with the launcher, from a copy outside
// the install folder (so an update can replace the original while it runs).
// Here a stand-in helper prints what the real one prints; the "launcher" is
// a child process that starts the share and then is killed.
import fs from "fs";
import os from "os";
import path from "path";
import { spawn } from "child_process";
import { fileURLToPath, pathToFileURL } from "url";
const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };
const alive = (pid) => { try { process.kill(pid, 0); } catch (e) { if (e.code !== "EPERM") return false; } try { return !/^\d+ \(.*\) Z/.test(fs.readFileSync(`/proc/${pid}/stat`, "utf8")); } catch { return false; } };
const sleep = (ms) => new Promise(r => setTimeout(r, ms));

const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "e4mc-outlive-"));
// The stand-in: like the real helper, it gives up the moment its input
// closes unless it was told --detached.
const fake = path.join(tmp, "fake-quiclime");
fs.writeFileSync(fake, `#!${process.execPath}
const detached = process.argv.includes("--detached");
if (!detached) process.stdin.on("end", () => process.exit(0)), process.stdin.resume();
console.log(JSON.stringify({ type: "connected", relay: "test:1" }));
setTimeout(() => console.log(JSON.stringify({ type: "domain", domain: "abc.e4mc.link" })), 200);
let n = 0;
setInterval(() => console.log(JSON.stringify({ type: "player", state: "login", n: ++n })), 300);
`);
fs.chmodSync(fake, 0o755);

// The "launcher": shares, says what it got, and is then killed outright.
const launcher = path.join(tmp, "launcher.mjs");
fs.writeFileSync(launcher, `
setInterval(() => {}, 1000);   // the app keeps a real launcher alive
import e4mc from ${JSON.stringify(pathToFileURL(path.join(ROOT, "backend", "e4mc.js")).href)};
const s = await e4mc.shareDetached({ localPort: 25565, relay: { host: "test", port: 1 }, exe: ${JSON.stringify(fake)},
  runDir: ${JSON.stringify(path.join(tmp, "run"))}, logFile: ${JSON.stringify(path.join(tmp, "shares", "Lobby.log"))} });
console.log(JSON.stringify({ domain: s.domain, pid: s.pid }));
`);
const child = spawn(process.execPath, [launcher], { stdio: ["pipe", "pipe", "inherit"] });
let outText = "";
child.stdout.on("data", d => { outText += d; });
for (let i = 0; i < 50 && !outText.includes("domain"); i++) await sleep(100);
const got = JSON.parse(outText.trim().split("\n").pop());
check("the share comes up with its hostname", got.domain, "abc.e4mc.link");
child.kill("SIGKILL");
await sleep(1200);
check("the launcher is gone, and the share is still running", [alive(child.pid) && child.exitCode === null, alive(got.pid)], [false, true]);

// The next launcher.
const { default: e4mc } = await import(pathToFileURL(path.join(ROOT, "backend", "e4mc.js")).href);
const heard = [];
const stopFollow = e4mc.follow({ pid: got.pid, logFile: path.join(tmp, "shares", "Lobby.log"), fromEnd: true, onEvent: (e) => heard.push(e.type) });
await sleep(1000);
check("the next launcher hears from it again", heard.includes("player"), true);
e4mc.stopPid(got.pid);
await sleep(1200);
check("and can stop it, and is told it stopped", [alive(got.pid), heard.includes("stopped")], [false, true]);
stopFollow();

// An old helper that does not know --detached: told so, so the caller can
// fall back to the kind that ends with the launcher.
const old = path.join(tmp, "old-quiclime");
fs.writeFileSync(old, `#!${process.execPath}\nprocess.exit(0);\n`);
fs.chmodSync(old, 0o755);
const hold = setInterval(() => {}, 1000);   // as the app would
const err = await e4mc.shareDetached({ localPort: 1, relay: { host: "t", port: 1 }, exe: old, runDir: path.join(tmp, "run"), logFile: path.join(tmp, "shares", "old.log") }).then(() => null, e => e);
clearInterval(hold);
check("a helper too old to outlive the launcher is told apart", err && err.code, "NO_DETACH");

// The real helper accepts --detached and does not stop for a closed input.
const real = path.join(ROOT, "sidecar", "quiclime", "target", "release", "quiclime");
if (fs.existsSync(real)) {
  const src = fs.readFileSync(path.join(ROOT, "sidecar", "quiclime", "src", "main.rs"), "utf8");
  check("the real helper only watches its input when not --detached", /let detached = args\.iter\(\)\.any\(\|a\| a == "--detached"\);\s*if !detached \{ tokio::spawn/.test(src), true);
  // Nothing on its input, as when the launcher has gone: without --detached
  // it stops at once; with it, it carries on.
  const run = async (args) => {
    const c = spawn(real, args, { stdio: ["ignore", "ignore", "ignore"] });
    let exited = false; c.on("exit", () => { exited = true; });
    await sleep(2500);
    const still = !exited;
    try { c.kill(); } catch { }
    return still;
  };
  check("and the real one, with nothing on its input, stops at once unless --detached, and carries on with it",
    [await run(["--relay", "127.0.0.1:9", "--local-port", "25565"]), await run(["--relay", "127.0.0.1:9", "--local-port", "25565", "--detached"])], [false, true]);
}

// The launcher side.
const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
check("the launcher shares detached, writes the share down, and picks shares up when it starts",
  [/e4mc\.shareDetached\(/.test(main), /rememberE4mc\(k, \{ name, pid: session\.pid/.test(main), /try \{ adoptE4mcShares\(\); \}/.test(main)], [true, true, true]);
check("servers outlive the launcher, switched on once for everybody",
  [/serversOutliveLauncher: true,/.test(main), /if \(!settings\.get\("serversOutliveMigrated", false\)\) \{\s*settings\.set\("serversOutliveLauncher", true\);/.test(main)], [true, true]);

fs.rmSync(tmp, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
