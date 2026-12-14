// An instance made for a mod gets that mod's required dependencies without
// being asked. It used to show the "Install dependencies?" popup that an
// install into an existing instance shows -- for an instance that exists only
// to run that mod.
import { chromium } from "playwright";
import fs from "fs";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
const errs = [];
p.on("pageerror", e => errs.push(e.message + " @ " + String(e.stack).split("\n").slice(1, 3).join(" ")));
await p.addInitScript(STUB);
await p.addInitScript(() => {
  const handlers = {};
  const ipc = require("electron").ipcRenderer;
  const real = ipc.invoke;
  window.__downloads = [];
  window.__emit = (ch, m) => (handlers[ch] || []).forEach(f => f({}, m));
  ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
  ipc.once = ipc.on;
  ipc.invoke = async (ch, a) => {
    if (ch === "mod-download") { window.__downloads.push(a.fileUrl); return { success: true }; }
    if (ch === "check-file-exists") return false;
    if (ch === "get-instance-mods") return [];
    return real(ch, a);
  };
  const json = (body) => ({ ok: true, status: 200, json: async () => body });
  window.fetch = async (u) => {
    u = String(u);
    if (/\/project\/coolmod\/version/.test(u)) return json([{ id: "v1", project_id: "coolmod", files: [{ primary: true, url: "https://cdn/coolmod.jar" }],
      dependencies: [{ project_id: "lib", dependency_type: "required" }, { project_id: "extra", dependency_type: "optional" }] }]);
    if (/\/project\/lib\/version/.test(u)) return json([{ id: "l1", project_id: "lib", files: [{ primary: true, url: "https://cdn/lib.jar" }], dependencies: [] }]);
    if (/\/project\/extra\/version/.test(u)) return json([{ id: "e1", project_id: "extra", files: [{ primary: true, url: "https://cdn/extra.jar" }], dependencies: [] }]);
    if (/\/project\/lib$/.test(u)) return json({ id: "lib", title: "Lib" });
    if (/\/project\/extra$/.test(u)) return json({ id: "extra", title: "Extra" });
    if (/\/projects\?/.test(u)) return json([{ id: "lib", title: "Lib" }, { id: "extra", title: "Extra" }]);
    if (/version_manifest/.test(u)) return json({ latest: { release: "1.21.4", snapshot: "1.21.4" }, versions: [{ id: "1.21.4", type: "release" }] });
    return json([]);
  };
});
await p.goto(new URL("../frontend/instances.html", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1200);
await p.evaluate(() => {
  document.getElementById("modalCreateBtn")._prefillProject = { source: "modrinth", projectId: "coolmod", curseId: null };
  window.__emit("profile-created", { id: "new", name: "Cool", version: "1.21.4", loader: "fabric" });
});
await p.waitForTimeout(1500);
check("the mod and its required dependency go in; the optional one does not",
  await p.evaluate(() => window.__downloads.slice().sort()), ["https://cdn/coolmod.jar", "https://cdn/lib.jar"]);
check("without asking", await p.evaluate(() => [...document.querySelectorAll(".modal-header h2")].some(h => /Install dependencies/.test(h.textContent))), false);
check("no page errors", errs.filter(e => !/filebrowser/.test(e)), []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
