// Puts the pages Tauri serves in one folder (dist-ui): the pages from
// frontend/ as they are. The phone shows the same ones, laid out for a phone
// (frontend/phone.css).
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const out = path.join(root, "dist-ui");
fs.rmSync(out, { recursive: true, force: true });
fs.cpSync(path.join(root, "frontend"), out, { recursive: true });
console.log(`[tauri-ui] pages ready in ${path.relative(root, out)}`);
