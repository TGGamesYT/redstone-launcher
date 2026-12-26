// Which of the Electron backend's channels the Rust backend does not answer
// yet: every ipcMain.handle / ipcMain.on in backend/*.js, less every channel
// name that appears as a string in crates/redstone-core/src/ipc.
//
//   node scripts/unported.mjs          the count
//   node scripts/unported.mjs --list   and the channels, by file
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const ipcDir = path.join(root, "crates/redstone-core/src/ipc");
// The shim in the pages answers a few itself (the window buttons, back and forward).
const rust = fs.readdirSync(ipcDir).map(f => fs.readFileSync(path.join(ipcDir, f), "utf8")).join("\n")
  + fs.readFileSync(path.join(root, "src-tauri/src/electron-shim.js"), "utf8").replace(/'/g, '"');
// client-fs:* and server-fs:* are answered by prefix (ipc/fsbrowse.rs).
const ported = (c) => rust.includes(`"${c}"`) || /^(client|server)-fs:/.test(c);

let all = 0;
const left = {};
for (const f of fs.readdirSync(path.join(root, "backend")).filter(f => f.endsWith(".js"))) {
  const src = fs.readFileSync(path.join(root, "backend", f), "utf8");
  const chans = new Set([...src.matchAll(/ipcMain\.(?:handle|on)\(\s*["'`]([^"'`]+)["'`]/g)].map(m => m[1]));
  // The plugin sandbox's own channels live inside its hidden window.
  for (const c of chans) {
    if (c.startsWith("plugin-sandbox:")) continue;
    all++;
    if (!ported(c)) (left[f] ||= []).push(c);
  }
}
const n = Object.values(left).reduce((a, l) => a + l.length, 0);
console.log(`${all - n} of ${all} channels ported, ${n} left`);
if (process.argv.includes("--list")) {
  for (const [f, l] of Object.entries(left)) console.log(`\n${f} (${l.length}):\n  ${l.join(" ")}`);
}
