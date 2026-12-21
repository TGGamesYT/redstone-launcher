// The Developer creator: one way in for a mod project instance and for an
// instance with a dev mod in it, each from this computer or from a clone.
//
// Enter in the clone form clones (it did nothing), and a dev mod chosen here
// arrives at the page's onCreate with the instance, so it can be added once
// the instance exists.
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
const OUT = path.join(ROOT, "node_modules", ".cache", "devcreator");
fs.mkdirSync(OUT, { recursive: true });

let bad = 0;
const check = (label, got, want, note) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${label}${note ? "  — " + note : ""}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const html = `<!doctype html><html><head><meta charset="utf-8">
<link rel="stylesheet" href="${path.join(FE, "server.css")}"></head><body>
<script>
  window.__calls = [];
  window.require = () => ({ ipcRenderer: {
    on() {}, send() {}, removeListener() {},
    invoke: async (ch, a) => {
      window.__calls.push([ch, a]);
      if (ch === "get-setting") return true;
      if (ch === "loader:supported") return { success: true, offer: ["vanilla", "fabric"] };
      if (ch === "git:available") return { success: true, bin: "git", how: "system" };
      if (ch === "git:cloneTarget") return { success: true, url: a.url, name: "mymod", parent: "/p", dest: "/p/mymod", taken: false };
      if (ch === "git:clone") return { success: true, dir: "/p/mymod", project: { success: true, root: "/p/mymod", modId: "mymod", version: "1.21.4", loader: "fabric", name: "My Mod" } };
      if (ch === "presets:list") return { success: true, presets: [
        { id: "redstoner", name: "Redstoner", description: "Technical", icon: "", modrinth: "technically-enhanced", anyMod: true,
          options: [
            { id: "carpet", name: "Carpet", default: true, files: ["fabric-carpet-", "carpet-tis-addition-"] },
            { id: "shaders", name: "Shaders", default: false, files: ["iris-"] },
            { id: "nothere", name: "Not in this pack", default: true, files: ["nope-"] },
          ] },
      ] };
      if (ch === "presets:resolve") return { success: true, url: "https://cdn/te.mrpack", version: "26.3", loader: "fabric", title: "Technically Enhanced", packVersion: "3.5", icon: null };
      if (ch === "modpack:preview") return { mods: [
        { path: "mods/fabric-carpet-26.3+v1.jar", name: "Carpet", kind: "mod" },
        { path: "mods/carpet-tis-addition-v1.82.jar", name: "Carpet TIS", kind: "mod" },
        { path: "mods/iris-fabric-1.11.jar", name: "Iris", kind: "mod" },
        { path: "mods/sodium-fabric-0.9.jar", name: "Sodium", kind: "mod" },
      ] };
      if (ch === "icon:pickerVersions") return { releases: [{ id: "26.3" }], snapshots: [], latest: { release: "26.3", snapshot: "26.4-snapshot-1" } };
      if (ch === "devmod:inspect") return { picked: a.folder, folder: a.folder + "/build/libs", root: a.folder, modId: null };
      return null;
    },
  } });
  window.fetch = async () => ({ ok: false, status: 503, json: async () => ({}) });
  window.uiAlert = async () => {};
  window.ModpackInstall = { start: (...a) => { window.__mp = a; } };
  window.Onboarding = { openImport: (done, o) => { window.__importBack = o.onBack; } };
  // The two sites, for the searches: the same mod on both, and a mod with more
  // downloads than any pack.
  window.fetch = async (u, init) => {
    u = String(u);
    if (u.includes("api.modrinth.com/v2/search")) {
      const facets = decodeURIComponent(u);
      const type = /project_type:([a-z]+)/.exec(facets)[1];
      const hits = type === "modpack" ? [{ project_id: "fo", title: "Fabulously Optimized", downloads: 19e6 }]
        : type === "mod" ? [{ project_id: "sod", title: "Sodium", downloads: 60e6 }]
        : type === "resourcepack" ? [{ project_id: "fa", title: "Faithful 32x", downloads: 5e6 }] : [];
      return { ok: true, json: async () => ({ hits }) };
    }
    // Sodium needs Fabric API, as far as these tests are concerned.
    if (u.includes("api.modrinth.com/v2/project/sod/version")) {
      return { ok: true, json: async () => [{ dependencies: [{ dependency_type: "required", project_id: "fapi" }, { dependency_type: "optional", project_id: "x" }] }] };
    }
    if (u.includes("api.modrinth.com/v2/projects?ids=")) {
      return { ok: true, json: async () => [{ id: "fapi", title: "Fabric API", icon_url: null }] };
    }
    if (u.includes("/search")) {
      const body = JSON.parse(init.body);
      const data = body.classId === 4471 ? [] : body.classId === 6 ? [{ id: 1, name: "Sodium", downloadCount: 30e6 }, { id: 2, name: "JEI", downloadCount: 400e6 }] : [];
      return { ok: true, json: async () => ({ data }) };
    }
    return { ok: false, status: 503, json: async () => ({}) };
  };
<\/script>
<script src="${path.join(FE, "modalfx.js")}"><\/script>
<script src="${path.join(FE, "newinstance.js")}"><\/script>
</body></html>`;
fs.writeFileSync(path.join(OUT, "probe.html"), html);
fs.writeFileSync(path.join(OUT, "modrinth.html"), `<!doctype html><body><script>
  window.__state = null;
  addEventListener("message", (e) => { if (e.data && e.data.niCollect === "state") window.__state = e.data; });
  parent.postMessage({ niCollect: "hello" }, "*");
<\/script></body>`);

const browser = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await (await browser.newContext({ viewport: { width: 1100, height: 760 } })).newPage();
const errors = [];
p.on("pageerror", (e) => errors.push(e.message));
await p.goto("file://" + path.join(OUT, "probe.html"), { waitUntil: "domcontentloaded" });
await p.waitForTimeout(150);

const rows = () => p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-row .t, .ni-overlay:not([data-rlm-closing]) .ni-row-title", els => els.map(e => e.textContent.trim()));
const title = () => p.$eval(".ni-overlay:not([data-rlm-closing]) .ni-card h2", e => e.textContent);

await p.evaluate(() => {
  window.__created = null;
  window.NewInstance.choose({ target: "instance", onCreate: (profile, from) => { window.__created = { profile, from }; }, onCustom() {} });
});
await p.waitForTimeout(400);
const kinds = await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-tile .n", els => els.map(e => e.textContent));
check("a new instance starts with its kinds, as cards, Import among them", kinds, ["Preset", "Modded", "Custom", "Import", "Dev"]);
await p.screenshot({ path: path.join(OUT, "kinds.png") });

const clickTile = (name) => p.evaluate((n) => {
  [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-tile")].find(t => t.querySelector(".n").textContent === n).click();
}, name);

// ── Modded is the search alone; importing is a card of its own ──
await clickTile("Modded");
await p.waitForTimeout(500);
const moddedButtons = await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-actions button", bs => bs.map(b => b.textContent.trim()));
check("Modded is the search, without the import buttons it used to have",
  [moddedButtons.some(t => /Import a file/.test(t)), moddedButtons.some(t => /another launcher/.test(t))], [false, false]);
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate() {}, onCustom() {} }));
await p.waitForTimeout(400);
await clickTile("Import");
await p.waitForTimeout(500);
check("Import offers files from this computer, a pack or instance file, and another launcher",
  await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-row", rs => rs.map(r => r.textContent.includes("from this computer") || r.textContent.includes("Prism Launcher / MultiMC instance") || r.textContent.includes("From another launcher"))), [true, true, true]);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-row")].find(r => /another launcher/.test(r.textContent)).click());
await p.waitForTimeout(300);
await p.evaluate(() => window.__importBack());
await p.waitForTimeout(600);
check("Back from another launcher returns to Import", await p.$eval(".ni-overlay:not([data-rlm-closing]) h2", e => e.textContent), "Import");

// ── Preset ──
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate() {}, onCustom() {} }));
await p.waitForTimeout(400);
await clickTile("Preset");
await p.waitForTimeout(500);
check("Preset lists the presets as cards", await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-tile .n", els => els.map(e => e.textContent)), ["Redstoner"]);
await clickTile("Redstoner");
await p.waitForTimeout(600);
const sws = () => p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-switch", rs => rs.map(r => [r.querySelector(".t").textContent, r.querySelector("input").checked]));
const got = await sws();
check("its options are switches, a default-off one off, one matching nothing left out",
  got.slice(0, 2), [["Carpet", true], ["Shaders", false]]);
check("and every mod in it has a switch of its own", got.slice(2), [["Carpet", true], ["Carpet TIS", true], ["Iris", false], ["Sodium", true]]);
await p.screenshot({ path: path.join(OUT, "preset.png") });
// Switch Carpet off: both of its files go.
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-switch")][0].querySelector("input").click());
await p.waitForTimeout(100);
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-actions button")].find(b => b.textContent === "Continue").click());
await p.waitForTimeout(600);
await p.evaluate(() => {
  const card = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-card")].pop();
  [...card.querySelectorAll("button")].find(b => /^Install/i.test(b.textContent.trim())).click();
});
await p.waitForTimeout(400);
const mp = await p.evaluate(() => window.__mp && { url: window.__mp[0], skip: [...window.__mp[4].skip].sort(), rename: window.__mp[4].rename });
check("installing leaves out what was switched off, under the chosen name", mp,
  { url: "https://cdn/te.mrpack", skip: ["mods/carpet-tis-addition-v1.82.jar", "mods/fabric-carpet-26.3+v1.jar", "mods/iris-fabric-1.11.jar"], rename: "Redstoner" });

// ── Dev ──
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate: (profile, from) => { window.__created = { profile, from }; }, onCustom() {} }));
await p.waitForTimeout(400);
await clickTile("Dev");
await p.waitForTimeout(500);
check("it opens the Developer creator", await title(), "Developer");
const tabs = await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-dev-tabs button", bs => bs.map(b => [b.textContent, b.classList.contains("active")]));
check("with Project and Dev mod tabs, Project first", tabs, [["Project", true], ["Dev mod", false]]);
const projText = await p.$eval(".ni-overlay:not([data-rlm-closing]) .ni-list", e => e.innerText);
check("Project offers a project on this computer and a clone", [/on this computer/.test(projText), /Clone one from Git/.test(projText)], [true, true]);
await p.screenshot({ path: path.join(OUT, "project-tab.png") });

await p.click(".ni-overlay:not([data-rlm-closing]) .ni-dev-tabs button[data-id=devmod]");
await p.waitForTimeout(100);
const devText = await p.$eval(".ni-overlay:not([data-rlm-closing]) .ni-list", e => e.innerText);
check("Dev mod offers sources on this computer and a clone", [/Mod sources on this computer/.test(devText), /Clone one from Git/.test(devText)], [true, true]);
await p.screenshot({ path: path.join(OUT, "devmod-tab.png") });

// Dev mod -> clone -> Enter in the URL box.
await p.evaluate(() => {
  const leaf = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-list *")].find(e => e.children.length === 0 && /Clone one from Git/.test(e.textContent));
  leaf.closest(".ni-row, [class*=row]").click();
});
await p.waitForTimeout(500);
check("the clone step says it is for a dev mod", await title(), "Clone a dev mod");
await p.fill(".ni-url", "someone/mymod");
await p.press(".ni-url", "Enter");
await p.waitForTimeout(600);
const cloned = await p.evaluate(() => window.__calls.filter(c => c[0] === "git:clone").length);
check("Enter in the repository box clones it", cloned, 1);
// It moves on to the version/loader flow with the project's version and
// loader already decided, so it lands on the last page.
await p.waitForTimeout(600);
await p.screenshot({ path: path.join(OUT, "after-clone.png") });
const after = await title().catch(() => null);
check("and goes on to making the instance", typeof after === "string" && after !== "Clone a dev mod", true, after);

// The last page's create, whatever it is called here.
await p.evaluate(() => {
  const card = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-card")].pop();
  const btn = [...card.querySelectorAll("button")].find(b => /^Create/i.test(b.textContent.trim()));
  btn && btn.click();
});
await p.waitForTimeout(400);
const created = await p.evaluate(() => window.__created && window.__created.from && window.__created.from.devMod);
check("the dev mod comes with the new instance to the page", created, { folder: "/p/mymod/build/libs", root: "/p/mymod", modId: "mymod" });

// Enter in the branch box too, on the project path.
await p.evaluate(() => { window.__calls = []; window.NewInstance.closeAll(); });
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate() {}, onCustom() {} }));
await p.waitForTimeout(400);
await clickTile("Dev");
await p.waitForTimeout(400);
await p.evaluate(() => {
  const leaf = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-list *")].find(e => e.children.length === 0 && /Clone one from Git/.test(e.textContent));
  leaf.closest(".ni-row, [class*=row]").click();
});
await p.waitForTimeout(400);
check("the project clone step is the old one", await title(), "Clone a mod project");
await p.fill(".ni-url", "someone/mymod");
await p.fill(".ni-branch", "dev");
await p.press(".ni-branch", "Enter");
await p.waitForTimeout(500);
const withBranch = await p.evaluate(() => (window.__calls.find(c => c[0] === "git:clone") || [])[1]);
check("Enter in the branch box clones that branch", withBranch && withBranch.branch, "dev");

// ── one button layout: never Back and Cancel side by side ──
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate() {}, onCustom() {}, onImportFile() {} }));
await p.waitForTimeout(400);
await clickTile("Modded");
await p.waitForTimeout(800);
const bar = () => p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-actions button", bs => bs.filter(b => b.offsetParent).map(b => b.textContent.trim()));
const modBar = await bar();
check("a step with a way back has Back and no Cancel", [modBar[0], modBar.includes("Cancel")], ["Back", false]);
const searchRows = await rows();
check("the search is one list, most downloaded first, a mod above a pack with fewer",
  searchRows, ["JEI", "Sodium", "Fabulously Optimized"]);
const tags = await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-row .tag", ts => ts.map(t => t.textContent));
check("and a mod on both sites under one name is one row", tags[1], "mod · Modrinth + CurseForge");

// ── the last page: newest-release toggle and an install section ──
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.pickFinalize({ version: "26.3", loader: "fabric", prefill: {}, onBack() {},
  onCreate: (profile, from) => { window.__fin = { profile, from }; } }));
await p.waitForTimeout(800);
check("the newest release offers to keep it on the newest release",
  await p.$eval(".ni-autoupdate .t", e => e.textContent).catch(() => null), "Keep it on the newest release");
const finBar = await bar();
check("the last page has Back on the left and no Cancel", [finBar[0], finBar.includes("Cancel")], ["Back", false]);
// Adding is the mod browser's install-into page, opened over this one for
// this version and loader, whose buttons add to the list instead of
// downloading (the page's side is tests/mod-browser-mode-test.mjs).
check("no search of its own on the page any more",
  await p.$$eval(".ni-addbar, .ni-addresults", e => e.length), 0);
await p.click(".ni-addbtn");
await p.waitForTimeout(200);
const src = await p.$eval(".ni-collect iframe", f => f.getAttribute("src")).catch(() => null);
const params = src && Object.fromEntries(new URLSearchParams(src.split("?")[1]));
check("the add button opens the browser in collect mode for this version and loader",
  params && [src.split("?")[0], params.install, params.collect, params.version, params.loader, params.type],
  ["modrinth.html", "1", "1", "26.3", "fabric", "mod"]);
// What the browser's buttons send. A stand-in for the browser page, at the
// address the frame opens, that does what the real one does: says hello,
// keeps the state it is sent, and asks for toggles -- by message, because the
// launcher's file pages cannot reach each other's windows.
const stage = (it) => p.frame({ url: /modrinth\.html/ }).evaluate((x) => window.parent.postMessage({ niCollect: "toggle", item: x }, "*"), it);
const seen = () => p.frame({ url: /modrinth\.html/ }).evaluate(() => window.__state);
await stage({ source: "curseforge", id: 2, type: "mod", title: "JEI" });
await stage({ source: "modrinth", id: "fa", type: "resourcepack", title: "Faithful 32x" });
await stage({ source: "modrinth", id: "sod", type: "mod", title: "Sodium" });
await p.waitForTimeout(300);
const st = await seen();
check("the browser is told what is staged, with what a mod needs staged beside it",
  st && st.items.map(x => [x.title, x.depOf]), [["JEI", null], ["Faithful 32x", null], ["Sodium", null], ["Fabric API", "Sodium"]]);
check("the bar says so", await p.$eval(".ni-collect-bar .t", e => e.textContent),
  "3 to add, and 1 mod they need — installed once Fabric 26.3 is created");
await stage({ source: "modrinth", id: "sod", type: "mod", title: "Sodium" });
await p.waitForTimeout(200);
check("taking a mod off takes what it needed with it", (await seen()).items.map(x => x.title), ["JEI", "Faithful 32x"]);
// The same project from the other site is the same thing: pressing it (it
// reads "Added" there) takes the one that is staged off.
await stage({ source: "modrinth", id: "jei-mr", type: "mod", title: "JEI" });
await p.waitForTimeout(200);
check("the same project from the other site is the same one", (await seen()).items.map(x => x.title), ["Faithful 32x"]);
// Cancel leaves the page as it was.
await p.evaluate(() => [...document.querySelectorAll(".ni-collect-bar button")].find(b => b.textContent === "Cancel").click());
await p.waitForTimeout(150);
check("Cancel closes it and adds nothing",
  [await p.$$eval(".ni-collect", e => e.length), await p.$$eval(".ni-contents .list li .t", ts => ts.map(t => t.textContent))],
  [0, []]);
// Again, and this time confirmed.
await p.click(".ni-addbtn");
await p.waitForTimeout(400);
await stage({ source: "curseforge", id: 2, type: "mod", title: "JEI" });
await stage({ source: "modrinth", id: "fa", type: "resourcepack", title: "Faithful 32x" });
await p.waitForTimeout(200);
await p.evaluate(() => [...document.querySelectorAll(".ni-collect-bar button")].find(b => /^Add to/.test(b.textContent)).click());
await p.waitForTimeout(200);
check("Add to <name> puts them on the last page and comes back to it",
  [await p.$$eval(".ni-collect", e => e.length), await p.$$eval(".ni-contents .list li .t", ts => ts.map(t => t.textContent))],
  [0, ["JEI", "Faithful 32x"]]);
await p.click(".ni-autoupdate input");
await p.screenshot({ path: path.join(OUT, "finalize.png") });
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-actions button")].find(b => b.textContent === "Create").click());
await p.waitForTimeout(300);
const fin = await p.evaluate(() => window.__fin && { auto: window.__fin.profile.autoUpdateVersion, extras: (window.__fin.from.extras || []).map(x => [x.source, x.type, x.title]) });
check("what was added and the toggle go with the new instance", fin,
  { auto: true, extras: [["curseforge", "mod", "JEI"], ["modrinth", "resourcepack", "Faithful 32x"]] });

// ── made from a mod: keep it on its newest build ──
await p.evaluate(() => window.NewInstance.closeAll());
await p.evaluate(() => window.NewInstance.pickFinalize({ version: "1.21.4", loader: "fabric",
  prefill: { projectId: "sod", projectTitle: "Sodium", source: "modrinth" }, onBack() {},
  onCreate: (profile) => { window.__fin2 = profile; } }));
await p.waitForTimeout(600);
check("an instance made from a mod offers to keep that mod up to date",
  await p.$eval(".ni-keepproject .t", e => e.textContent).catch(() => null), "Keep Sodium up to date");
await p.click(".ni-keepproject input");
await p.evaluate(() => [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) .ni-actions button")].find(b => b.textContent === "Create").click());
await p.waitForTimeout(300);
check("and the new instance says what it was made from, and to keep it updated",
  await p.evaluate(() => window.__fin2 && [window.__fin2.fromProject, window.__fin2.keepProjectUpdated]),
  [{ source: "modrinth", id: "sod", title: "Sodium" }, true]);

check("no page errors", errors, []);
await browser.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
