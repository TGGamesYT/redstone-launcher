// A dev mod's and a mod project's details, in a modal with tabs
// (openModDetail in instances.html), instead of folder / version / git
// buttons on the card -- and a way to build, which a dev mod had only from
// the Git window after a checkout.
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
const errs = [];
const P = { id: "dev", name: "Dev", version: "1.21.4", loader: "fabric", icon: null, created: 1, lastUsed: 1, project: { root: "/work/coolmod", modId: "coolmod", task: "runClient" } };
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
p.on("pageerror", e => errs.push(e.message));
await p.addInitScript(STUB);
await p.addInitScript((P) => {
  const handlers = {};
  const ipc = require("electron").ipcRenderer;
  const real = ipc.invoke;
  window.__calls = []; window.__sent = [];
  ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
  ipc.once = ipc.on;
  ipc.removeListener = (ch, fn) => { handlers[ch] = (handlers[ch] || []).filter(f => f !== fn); };
  ipc.send = (ch, a) => { window.__sent.push([ch, a]); if (ch === "get-profiles" || ch === "get-profiles-latest") setTimeout(() => (handlers["profiles-list"] || []).forEach(f => f({}, [P])), 10); };
  // Registered from its build/libs, with no project recorded.
  const devMod = { modId: "helper", folder: "/work/helper/build/libs" };
  ipc.invoke = async (ch, a) => {
    window.__calls.push([ch, a]);
    if (ch === "get-profile-by-id") return P;
    if (ch === "get-profiles-list") return [P];
    if (ch === "devmod:get") return { enabled: true, mods: [devMod] };
    if (ch === "get-instance-mods") return [{ filename: "helper-dev.jar", name: "Helper", enabled: true }, { filename: "sodium.jar", name: "Sodium", enabled: true, projectId: "AANobbMI" }];
    if (ch === "git:info") return { success: true, repo: true, git: true };
    if (ch === "devmod:listJars") return [{ name: "helper-1.1.jar", mtime: 2 }, { name: "helper-1.0.jar", mtime: 1 }];
    if (ch === "devmod:swapTo") return { success: true };
    if (ch === "devmod:inspect") return a.folder === "/nowhere" ? { folder: null } : { folder: a.folder.replace(/\/$/, ""), root: a.folder.replace(/\/build\/libs\/?$/, ""), modId: "helper" };
    if (ch === "devmod:pickFolder") return { canceled: true };
    if (ch === "devmod:remove") return { success: true };
    if (ch === "devmod:add") return { success: true, folder: a.folder, root: a.root || null, modId: a.modId };
    if (ch === "devmod:build") {
      (handlers["devmod:buildLog"] || []).forEach(f => f({}, { folder: a.folder, line: "BUILD SUCCESSFUL" }));
      return { success: true };
    }
    if (ch === "project:build") {
      (handlers["devmod:buildLog"] || []).forEach(f => f({}, { folder: "/work/coolmod", line: "> Task :build" }));
      return { success: true, jar: "coolmod-1.0.jar", libs: "/work/coolmod/build/libs" };
    }
    return real(ch, a);
  };
}, P);
await p.goto(new URL("../frontend/instances.html?i=dev", import.meta.url).href, { waitUntil: "load" });
await p.waitForTimeout(1500);
await p.evaluate(() => [...document.querySelectorAll(".instance-tab-btn")].find(x => x.textContent === "Mods").click());
await p.waitForTimeout(900);

const cards = () => p.$$eval("#instance-tab-content .profile-item", ls => ls.map(l => [l.querySelector(".profile-name").textContent.trim(), [...l.querySelectorAll(".card-action-btn")].map(b => b.title)]));
const list = await cards();
check("the dev mod's card has no folder, version or git buttons -- one for its details",
  list.find(c => /Helper/.test(c[0]))[1].filter(t => /folder|version|Git/i.test(t)), ["Details: build, versions, git"]);
check("nor does the project's card", list.find(c => /this instance/.test(c[0]))[1], ["Details: build, git"]);

// The dev mod's details.
await p.evaluate(() => [...document.querySelectorAll("#instance-tab-content .profile-item")].find(l => /Helper/.test(l.textContent)).click());
await p.waitForTimeout(400);
const tabs = () => p.$$eval(".mod-detail-tabs > button", bs => bs.map(x => x.textContent + (x.classList.contains("active") ? "*" : "")));
check("clicking it opens its details, in tabs", await tabs(), ["Overview*", "Build", "Versions", "Git"]);
const heights = [];
for (const t of ["overview", "build", "versions", "git", "overview"]) {
  await p.click(`.mod-detail-tabs > button[data-tab="${t}"]`);
  await p.waitForTimeout(250);
  heights.push(await p.$eval(".mod-detail-box", e => Math.round(e.getBoundingClientRect().height)));
}
check("the window stays the same height whichever tab is showing", new Set(heights).size, 1);
check("added from its build/libs, its project is worked out from that folder and it can be built",
  await p.evaluate(() => [window.__calls.some(c => c[0] === "devmod:inspect" && c[1].folder === "/work/helper/build/libs"),
    !document.querySelector('.mod-detail-pane .mod-detail-btn.primary').disabled]), [true, true]);
check("the overview says where it is built from",
  await p.$$eval(".mod-detail-pane .mod-detail-row", rs => rs.map(r => r.querySelector(".k").textContent)), ["Mod id", "Built jars from", "Sources", "Loaded build"]);
await p.click('.mod-detail-tabs > button[data-tab="build"]');
await p.click(".mod-detail-pane .mod-detail-btn.primary");
await p.waitForTimeout(300);
check("Build builds it and shows Gradle's output",
  [await p.evaluate(() => window.__calls.filter(c => c[0] === "devmod:build").map(c => c[1])), await p.$eval(".mod-detail-log", e => e.textContent.trim())],
  [[{ type: "instance", id: "dev", folder: "/work/helper/build/libs" }], "BUILD SUCCESSFUL"]);
await p.click('.mod-detail-tabs > button[data-tab="versions"]');
await p.waitForTimeout(200);
await p.click(".mod-detail-jar:nth-child(2)");
await p.waitForTimeout(200);
check("Versions picks a build to load", [await p.evaluate(() => window.__calls.filter(c => c[0] === "devmod:swapTo").map(c => c[1].jar)), await p.$$eval(".mod-detail-jar.on", x => x.map(e => e.querySelector(".n").textContent))],
  [["helper-1.0.jar"], ["helper-1.0.jar"]]);
await p.click('.mod-detail-tabs > button[data-tab="git"]');
check("Git is the launcher's Git manager, on its sources", await p.$eval('.mod-detail-pane:last-child', e => /Branches/.test(e.textContent) && /Pull/.test(e.textContent)), true);
// The folder: a text field, and the picker.
await p.click('.mod-detail-tabs > button[data-tab="overview"]');
check("where its jars come from is a field you can type in", await p.$eval(".mod-detail-path input", i => i.value), "/work/helper/build/libs");
await p.click('.mod-detail-path .card-action-btn[title="Pick the folder"]');
await p.waitForTimeout(200);
check("closing the folder picker leaves the details open", await p.$$eval(".mod-detail", x => x.length), 1);
await p.fill(".mod-detail-path input", "/nowhere");
await p.press(".mod-detail-path input", "Enter");
await p.waitForTimeout(200);
check("a folder with nothing in it is said so, and nothing changes",
  [await p.$eval(".mod-detail-path .p-note", e => e.textContent), await p.evaluate(() => window.__calls.some(c => c[0] === "devmod:add"))], ["There is nothing there.", false]);
await p.fill(".mod-detail-path input", "/work/helper2/build/libs");
await p.press(".mod-detail-path input", "Enter");
await p.waitForTimeout(400);
check("a typed folder is used, and the details reopen on it",
  [await p.evaluate(() => window.__calls.filter(c => c[0] === "devmod:add").map(c => c[1].folder)), await p.$eval(".mod-detail-path input", i => i.value), await p.$$eval(".mod-detail", x => x.length)],
  [["/work/helper2/build/libs"], "/work/helper2/build/libs", 1]);
await p.click(".mod-detail-close");
await p.waitForTimeout(300);

// The project's.
await p.evaluate(() => [...document.querySelectorAll("#instance-tab-content .profile-item")].find(l => /this instance/.test(l.textContent)).click());
await p.waitForTimeout(400);
check("the project opens its details too", await tabs(), ["Overview*", "Build", "Git"]);
await p.click('.mod-detail-tabs > button[data-tab="build"]');
await p.click(".mod-detail-pane .mod-detail-btn.primary");
await p.waitForTimeout(300);
check("and builds a jar of it", [await p.evaluate(() => window.__calls.some(c => c[0] === "project:build")), /Built coolmod-1\.0\.jar/.test(await p.$eval(".mod-detail-log", e => e.textContent))], [true, true]);

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
