// Drives the installed launcher's Switch path (download-and-install with
// switching = true) the way Settings > Update channel does, for the
// switch-test workflow. Args: <installed exe> <asset url>.
import { _electron } from "playwright";
const [exe, url] = process.argv.slice(2);
const app = await _electron.launch({ executablePath: exe, timeout: 120000 });
const page = await app.firstWindow({ timeout: 120000 });
await page.waitForLoadState("domcontentloaded");
console.log("window:", await page.title(), "pid:", app.process().pid);
const res = await page.evaluate(async (u) => {
  const ipc = window.require("electron").ipcRenderer;
  try { return await ipc.invoke("download-and-install", u, "Redstone-Launcher.exe", true); }
  catch (e) { return { thrown: String(e) }; }
}, url).catch((e) => ({ evalFailed: String(e) }));
console.log("download-and-install answered:", JSON.stringify(res));
const gone = await new Promise((r) => { const t = setTimeout(() => r(false), 30000); app.process().once("exit", () => { clearTimeout(t); r(true); }); });
console.log("launcher quit within 30s:", gone);
process.exit(0);
