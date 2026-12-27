// Puts the pages Tauri serves in one folder (dist-ui): the pages from
// frontend/ as they are. The phone shows the same ones, laid out for a phone
// (frontend/phone.css).
//
// Only what changed is written. `tauri dev` serves this folder itself and
// reloads the window when anything in it changes -- and this used to delete
// the folder and copy it all again on every start, so the change notices
// (which Windows can deliver late) reloaded the launcher a second or so after
// it had opened, in the middle of loading. A start with nothing changed now
// writes nothing at all.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const src = path.join(root, "frontend");
const out = path.join(root, "dist-ui");

let written = 0, removed = 0;
function same(a, b) {
  try {
    const sa = fs.statSync(a), sb = fs.statSync(b);
    if (sa.size !== sb.size) return false;
    if (Math.abs(sa.mtimeMs - sb.mtimeMs) < 1) return true;
    return fs.readFileSync(a).equals(fs.readFileSync(b));
  } catch { return false; }
}
function sync(from, to) {
  fs.mkdirSync(to, { recursive: true });
  const want = new Set();
  for (const e of fs.readdirSync(from, { withFileTypes: true })) {
    want.add(e.name);
    const a = path.join(from, e.name), b = path.join(to, e.name);
    if (e.isDirectory()) {
      if (fs.existsSync(b) && !fs.statSync(b).isDirectory()) { fs.rmSync(b, { force: true }); removed++; }
      sync(a, b);
    } else if (e.isFile()) {
      if (fs.existsSync(b) && fs.statSync(b).isDirectory()) { fs.rmSync(b, { recursive: true, force: true }); removed++; }
      if (!same(a, b)) {
        fs.copyFileSync(a, b);
        const st = fs.statSync(a);
        fs.utimesSync(b, st.atime, st.mtime);   // so the next start can tell it is the same
        written++;
      }
    }
  }
  for (const name of fs.readdirSync(to)) {
    if (!want.has(name)) { fs.rmSync(path.join(to, name), { recursive: true, force: true }); removed++; }
  }
}
sync(src, out);
console.log(`[tauri-ui] pages ready in ${path.relative(root, out)} (${written} written, ${removed} removed)`);
