// Reading Windows' record of a crashed game (main.js faultEventFor).
//
// A game that dies with 0xC0000005 on a thread Java does not watch leaves no
// hs_err file; Windows logs it as event 1000 with the faulting module. The
// launcher reads the recent ones and must pick the one for THIS game's
// process id -- not another program's, and not a pid that merely starts
// with the same digits.
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const src = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
const a = src.indexOf("function faultEventFor(out, pid) {");
const b = src.indexOf("\n}\n", a) + 3;
if (a < 0) { console.log("FAIL faultEventFor not found"); process.exit(1); }
const faultEventFor = new Function(src.slice(a, b) + "\nreturn faultEventFor;")();

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
// The shape Windows writes (event 1000, "Application Error").
const ev = (name, pidHex, module) => `Faulting application name: ${name}, version: 21.0.5.0, time stamp: 0x67000000
Faulting module name: ${module}, version: 31.0.15.5222, time stamp: 0x66d1a2b3
Exception code: 0xc0000005
Fault offset: 0x0000000000a1b2c3
Faulting process id: ${pidHex}
Faulting application start time: 0x01db48a1b2c3d4e5
Faulting application path: C:\\\\Users\\\\x\\\\java\\\\bin\\\\javaw.exe
Faulting module path: C:\\\\Windows\\\\System32\\\\DriverStore\\\\${module}`;
const out = [ev("chrome.exe", "0x1a2b0", "chrome.dll"), ev("javaw.exe", "0x1a2b", "nvoglv64.dll"), ev("javaw.exe", "0x9f", "OpenAL64.dll")].join("\r\n-----\r\n") + "\r\n-----\r\n";

check("the event for the game's own pid", (faultEventFor(out, 0x1a2b) || "").includes("nvoglv64.dll"), true);
check("not another pid that starts with the same digits", (faultEventFor(out, 0x1a2b) || "").includes("chrome.dll"), false);
check("and none when no event names it", faultEventFor(out, 0x4444), null);
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
