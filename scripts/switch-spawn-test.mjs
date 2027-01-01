// Which way of starting a background PowerShell from the launcher's main
// process survives the launcher quitting? Each variant writes a marker file
// 6 seconds in; the launcher quits after 1. Args: <installed exe> <dir>.
import { _electron } from "playwright";
const [exe, dir] = process.argv.slice(2);
const app = await _electron.launch({ executablePath: exe, timeout: 120000 });
await app.firstWindow({ timeout: 120000 });
const said = await app.evaluate(async ({ app }, dir) => {
  const { spawn } = process.getBuiltinModule("child_process");
  const ps = (name) => `Start-Sleep -Seconds 6; Set-Content -LiteralPath '${dir}\\${name}.txt' -Value ok`;
  const out = {};
  const go = (name, f) => { try { const c = f(); c.on("error", (e) => { out[name] = "error " + e.message; }); c.unref(); out[name] = "pid " + c.pid; } catch (e) { out[name] = "threw " + e.message; } };
  go("A_detached_hidden", () => spawn("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", ps("A")], { detached: true, stdio: "ignore", windowsHide: true }));
  go("B_detached_shown", () => spawn("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-WindowStyle", "Hidden", "-Command", ps("B")], { detached: true, stdio: "ignore" }));
  go("C_cmd_start", () => spawn("cmd.exe", ["/d", "/c", `start "" /min powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "${ps("C")}"`], { detached: true, stdio: "ignore", windowsHide: true, windowsVerbatimArguments: true }));
  go("D_not_detached", () => spawn("powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-Command", ps("D")], { stdio: "ignore", windowsHide: true }));
  go("E_start_process", () => spawn("powershell.exe", ["-NoProfile", "-Command", `Start-Process powershell.exe -WindowStyle Hidden -ArgumentList '-NoProfile','-ExecutionPolicy','Bypass','-Command',\\"${ps("E").replace(/'/g, "''")}\\"`], { detached: true, stdio: "ignore", windowsHide: true }));
  await new Promise((r) => setTimeout(r, 1000));
  setTimeout(() => app.quit(), 0);
  return out;
}, dir).catch((e) => ({ evalFailed: String(e) }));
console.log("spawned:", JSON.stringify(said, null, 1));
const gone = await new Promise((r) => { const t = setTimeout(() => r(false), 30000); app.process().once("exit", () => { clearTimeout(t); r(true); }); });
console.log("launcher quit:", gone);
process.exit(0);
