// A modpack being installed, as it shows: on the page it was started from,
// and in the title bar's pill, from the first second to the last.
//
// The instance does not exist until the pack has been downloaded and opened.
// Until then the page showed nothing (its waiting view was drawn only on a
// redraw that never came) and the pill showed nothing at all: a pack install
// never reported itself to it. The events are sent as the main process sends
// them (runModpackInstall's emit).
import { chromium } from "playwright";
import fs from "fs";
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(() => { const ipc = require("electron").ipcRenderer; const real = ipc.invoke; window.__h = {};
  const keep = (ch, fn) => { (window.__h[ch] = window.__h[ch] || []).push(fn); }; ipc.on = keep; ipc.once = keep;
  window.__profiles = [{ id: "old", name: "Survival", version: "1.21.4", loader: "fabric" }];
  ipc.invoke = async (c, a, v) => { if (c === "modpack:installState") return null; if (c === "get-instance-mods") return []; return real(c, a, v); };
  window.__fire = (ch, ...x) => (window.__h[ch] || []).forEach(f => f({}, ...x)); });
await p.goto(new URL("../frontend/instances.html?installing=mp-1", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(500);
await p.evaluate(() => window.__fire("profiles-list", window.__profiles));
await p.waitForTimeout(400);
const st = { ticket: "mp-1", name: "All the Mods 10", phase: "download", done: 0, total: 0, detail: "", profileId: null, error: null, finished: false };
const LABELS = { download: "Downloading the modpack", extract: "Extracting", mods: "Downloading mods" };
const send = async (patch, prog) => {
  Object.assign(st, patch);
  const act = { key: "mp:mp-1", kind: "instance", id: st.profileId || "", link: st.profileId ? null : "instances.html?installing=mp-1", title: "Installing " + st.name, label: LABELS[st.phase], current: st.done, total: st.total, bytes: !!st.bytes };
  await p.evaluate(([s, pr, a]) => { window.__fire("modpack-install", s); if (pr) window.__fire("launch-progress", pr); window.__fire("activity", [a]); }, [st, prog, act]);
  await p.waitForTimeout(600);
};
await send({});
await send({ phase: "download", done: 14.2 * 1048576, total: 61.5 * 1048576, bytes: true });

const pill = () => p.evaluate(() => { const ib = document.querySelector("#instance-processes"); return ib ? ib.innerText.replace(/\s+/g, " ").trim().slice(0, 140) : null; });
check("while the pack itself downloads, before there is an instance, the page shows it, in MB",
  await p.evaluate(() => document.querySelector(".mp-install-bar")?.innerText.replace(/\s+/g, " ").trim()), "Downloading the modpack file — All the Mods 10 14.2 of 61.5 MB");
check("and the title bar's pill shows it, by the pack's name", (await pill()).replace(" expand_more", ""), "All the Mods 10");
check("its row leads to the install's page while there is no instance to open", await p.evaluate(() => { const r = [...document.querySelectorAll("#instance-processes *")].find(x => x._entry); return r ? r._entry.link : null; }), "instances.html?installing=mp-1");
// onCreated: the instance exists (saved with installing: true) and the profiles go out.
await p.evaluate(() => { window.__profiles.push({ id: "My ATM", name: "My ATM", version: "1.21.1", loader: "neoforge", modpack: true, installing: true }); window.__fire("profiles-list", window.__profiles); });
await send({ profileId: "My ATM", name: "My ATM", phase: "extract", done: 0, total: 0, bytes: false }, { profileId: "My ATM", label: "Extracting", current: 0, total: 0 });
await send({ phase: "extract", done: 1200, total: 3100 }, { profileId: "My ATM", label: "Extracting", current: 1200, total: 3100 });

await send({ phase: "mods", done: 120, total: 452, detail: "mod 120/452" }, { profileId: "My ATM", label: "Downloading mods", current: 120, total: 452 });
check("once the instance exists the page is its page, with its progress", [await p.evaluate(() => new URLSearchParams(location.search).get("i")), await p.evaluate(() => document.querySelector("#launch-progress")?.textContent?.trim().slice(0, 40))], ["My ATM", "Downloading mods (120/452)"]);
check("and the pill goes by the instance's name, its row leading to it", [(await pill()).replace(" expand_more", ""), await p.evaluate(() => { const r = [...document.querySelectorAll("#instance-processes *")].find(x => x._entry); return r ? [r._entry.id, r._entry.link] : null; })], ["My ATM", ["My ATM", null]]);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
