// Puts the pages Tauri serves in one folder (dist-ui): the desktop pages from
// frontend/ as they are, and the phone's own pages from mobile/ under mobile/.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const out = path.join(root, "dist-ui");
fs.rmSync(out, { recursive: true, force: true });
fs.cpSync(path.join(root, "frontend"), out, { recursive: true });
fs.cpSync(path.join(root, "mobile"), path.join(out, "mobile"), { recursive: true });
console.log(`[tauri-ui] pages ready in ${path.relative(root, out)}`);
