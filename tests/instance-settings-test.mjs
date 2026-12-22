// Instance and server settings in the creator's look (instance-settings.js).
//
// The settings were the old creator's form with another title on it. They
// are the creator's last page now, with every option the old form had on
// tabs beside it -- so what is checked here is that none fell off, that the
// version and loader open the creator's own pages and come back with the rest
// as it was, and that Save hands the page exactly what was changed.
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
const OUT = path.join(ROOT, "node_modules", ".cache", "instsettings");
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
  window.require = () => ({ ipcRenderer: {
    on() {}, send() {}, removeListener() {},
    invoke: async (ch, a) => {
      if (ch === "icon:pickerVersions") return { releases: [{ id: "26.3" }, { id: "1.21.4" }], snapshots: [], latest: { release: "26.3", snapshot: "26.4-snapshot-1" } };
      if (ch === "loader:supported") return { success: true, offer: ["vanilla", "fabric", "forge"] };
      if (ch === "loader:versions") return { versions: ["52.0.1", "52.0.0"] };
      if (ch === "server:pickJar") return { file: "/tmp/my.jar", name: "my.jar", size: 2097152 };
      if (ch === "plugins:list") return window.__plugins || [];
      if (ch === "profile:renamedFor") return window.__renamed ? window.__renamed(a) : a.name;
      if (ch === "plugins:checkNow") { window.__checked = a; return { success: true, changed: true, changes: { version: "26.3" } }; }
      return null;
    },
  } });
  window.fetch = async (u) => ({ ok: true, json: async () => String(u).includes("fabricmc") ? [{ version: "0.17.2" }, { version: "0.16.9" }] : [] });
<\/script>
<script src="${path.join(FE, "modalfx.js")}"><\/script>
<script src="${path.join(FE, "tabstrip.js")}"><\/script>
<script src="${path.join(FE, "newinstance.js")}"><\/script>
<script src="${path.join(FE, "plugins.js")}"><\/script>
<script src="${path.join(FE, "instance-settings.js")}"><\/script>
</body></html>`;
fs.writeFileSync(path.join(OUT, "probe.html"), html);

const browser = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await (await browser.newContext({ viewport: { width: 1100, height: 760 } })).newPage();
const errors = [];
p.on("pageerror", (e) => errors.push(e.message));
// The launcher's own renaming rule, out of main.js, behind the IPC the page asks.
{
  const main = fs.readFileSync(path.join(ROOT, "backend", "main.js"), "utf8");
  const cut = (start) => { const i = main.indexOf(start); return main.slice(i, main.indexOf("\n}\n", i) + 3); };
  const line = (start) => { const i = main.indexOf(start); return main.slice(i, main.indexOf("\n", i) + 1); };
  const src = line("const LOADER_LABEL =") + cut("const loaderLabel = (p) =>").replace(/\n}\n$/, "\n};\n") + cut("\nfunction matchCase(") + line("const escapeRe =") + cut("\nfunction renamedForChange(");
  const renamedForChange = new Function(src + "\nreturn renamedForChange;")();
  await p.exposeFunction("__renamedNode", (a) => renamedForChange(a.before || {}, { ...(a.after || {}), name: a.name }));
  await p.addInitScript(() => { window.__renamed = (a) => window.__renamedNode(a); });
}
await p.goto("file://" + path.join(OUT, "probe.html"), { waitUntil: "domcontentloaded" });
await p.waitForTimeout(150);

const top = ".ni-overlay:not([data-rlm-closing])";
const title = () => p.$eval(`${top} .ni-card h2`, e => e.textContent);
const tabs = () => p.$$eval(`${top} .ni-set-tabs button`, bs => bs.map(b => b.textContent + (b.classList.contains("active") ? "*" : "")));
const tab = (name) => p.evaluate(([t, n]) => [...document.querySelectorAll(`${t} .ni-set-tabs button`)].find(b => b.textContent === n).click(), [top, name]);
const labels = () => p.$$eval(`${top} .ni-set-body label.k`, ls => ls.filter(l => l.offsetParent).map(l => l.textContent));
const switches = () => p.$$eval(`${top} .ni-set-body .ni-switch`, rs => rs.map(r => [r.querySelector(".t").textContent, r.querySelector("input").checked]));

// ── an instance ──
await p.evaluate(() => {
  window.__saved = null;
  window.InstanceSettings.open({
    kind: "instance",
    profile: { id: "a", name: "My pack", version: "1.21.4", loader: "fabric", loaderVersion: "0.16.9", autoUpdateVersion: false, launchArgs: "-Xss2m", ramMin: 1024, ramMax: null, icon: null },
    defaults: { ramMin: 2048, ramMax: 4096 },
    extraTabs: [{ id: "dev", label: "Developer", build: (el) => { el.textContent = "dev tab"; } }],
    onSave: async (st) => { window.__saved = JSON.parse(JSON.stringify(st)); },
  });
});
await p.waitForTimeout(600);
check("instance settings open in the creator's card", await title(), "Instance settings");
check("with tabs for every part of the old form, and the page's own", await tabs(), ["General*", "Java", "Developer"]);
check("General: name, what it runs, the loader's version", await labels(), ["Name", "Running", "Loader version"]);
check("the loader version is the one it has, among the loader's own",
  await p.$eval(`${top} .ni-set-body select`, s => [s.value, [...s.options].map(o => o.value)]), ["0.16.9", ["", "0.17.2", "0.16.9"]]);
check("and the newest-release switch, off as it was", await switches(), [["Keep it on the newest release", false]]);
await p.screenshot({ path: path.join(OUT, "general.png") });

await p.fill(`${top} .ni-set-body input.name`, "Renamed");
await p.click(`${top} .ni-set-body .ni-switch input`);
// The version is the creator's own page, and comes back with the rest kept.
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-chip`)][0].click(), top);
await p.waitForTimeout(500);
check("the Minecraft chip opens the creator's version page", await title(), "Which Minecraft version?");
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-tile`)].find(x => /26\.3/.test(x.textContent) && !/snapshot/i.test(x.textContent)).click(), top);
await p.waitForTimeout(600);
check("picking one comes back to the settings", await title(), "Instance settings");
check("with the name and switch as they were left",
  [await p.$eval(`${top} .ni-set-body input.name`, i => i.value), (await switches())[0][1]], ["Renamed", true]);
check("and the chip saying the new version", await p.$$eval(`${top} .ni-chip .v`, vs => vs.map(v => v.textContent)), ["26.3", "Fabric"]);

const xAt = () => p.$eval(`${top} .ni-set-tabs`, t => t.style.getPropertyValue("--tab-x"));
const xBefore = await xAt();
await tab("Java");
await p.waitForTimeout(100);
check("the tabs are the launcher's own strip: its highlight moves to the tab chosen",
  [await p.$eval(`${top} .ni-set-tabs`, t => t.classList.contains("tabstrip") && t.classList.contains("measured")), (await xAt()) !== xBefore],
  [true, true]);
check("and the tab's contents fade in as an instance's do", await p.$eval(`${top} .ni-set-body`, b => b.classList.contains("tab-fade-in")), true);
check("Java: the arguments and both memory fields", await labels(), ["Custom JVM arguments", "Minimum memory (MB)", "Maximum memory (MB)"]);
check("filled in as they were, the defaults as placeholders",
  await p.$$eval(`${top} .ni-set-body input`, is => is.map(i => i.value || i.placeholder)), ["-Xss2m", "1024", "4096 (the default)"]);
await p.fill(`${top} .ni-set-body input[type=number] >> nth=1`, "6144");
await tab("Developer");
check("a tab the page adds is drawn by the page", await p.$eval(`${top} .ni-set-body`, b => b.textContent), "dev tab");
await p.waitForTimeout(300);   // the tabs fade their colour over 0.15s
await p.screenshot({ path: path.join(OUT, "java.png") });

await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-actions button`)].find(b => b.textContent === "Save").click(), top);
await p.waitForTimeout(400);
const saved = await p.evaluate(() => window.__saved);
check("Save hands over everything as it now stands",
  saved && [saved.name, saved.version, saved.loader, saved.follow, saved.launchArgs, saved.ramMin, String(saved.ramMax)],
  ["Renamed", "26.3", "fabric", true, "-Xss2m", 1024, "6144"]);
check("the version change cleared a loader version pinned for the old one", saved && saved.loaderVersion, "");
check("and the card closes", await p.$$eval(top, e => e.length), 0);

// ── the name follows the version and loader, on the page ──
await p.evaluate(() => {
  window.InstanceSettings.open({
    kind: "instance", profile: { id: "n", name: "Fabric 1.21.4 Survival", version: "1.21.4", loader: "fabric" },
    onSave: async (st) => { window.__saved = JSON.parse(JSON.stringify(st)); },
  });
});
await p.waitForTimeout(500);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-chip`)][0].click(), top);
await p.waitForTimeout(500);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-tile`)].find(x => /26\.3/.test(x.textContent) && !/snapshot/i.test(x.textContent)).click(), top);
await p.waitForTimeout(600);
check("a name with the version in it says the new one as soon as it is picked", await p.$eval(`${top} .ni-set-body input.name`, i => i.value), "Fabric 26.3 Survival");
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-chip`)][1].click(), top);
await p.waitForTimeout(500);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-tile`)].find(x => /^\s*Forge/.test(x.textContent)).click(), top);
await p.waitForTimeout(600);
check("and the loader too", await p.$eval(`${top} .ni-set-body input.name`, i => i.value), "Forge 26.3 Survival");
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-actions button`)].find(b => b.textContent === "Save").click(), top);
await p.waitForTimeout(400);
check("which is what is saved", await p.evaluate(() => window.__saved && window.__saved.name), "Forge 26.3 Survival");

// ── a server ──
await p.evaluate(() => {
  window.__saved = null;
  window.InstanceSettings.open({
    kind: "server",
    profile: { name: "Survival", version: "26.3", type: "paper", launchArgs: "", icon: null },
    onSave: async (st) => { window.__saved = JSON.parse(JSON.stringify(st)); },
  });
});
await p.waitForTimeout(500);
check("a server gets the same settings", [await title(), await tabs()], ["Server settings", ["General*", "Java"]]);
check("what it runs is a chip, Paper among them", await p.$$eval(`${top} .ni-chip .v`, vs => vs.map(v => v.textContent)), ["26.3", "Paper"]);
await tab("Java");
check("Java on a server is its arguments only", await labels(), ["Extra Java arguments"]);
await tab("General");
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-chip`)][1].click(), top);
await p.waitForTimeout(500);
check("the kind chip opens the creator's server kinds, a jar of your own among them",
  await p.$$eval(`${top} .ni-tile .n`, ns => ns.map(n => n.textContent).includes("Your own jar")), true);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-tile`)].find(x => /Your own jar/.test(x.textContent)).click(), top);
await p.waitForTimeout(600);
check("your own jar asks for the jar", await labels(), ["Name", "Running", "Server jar"]);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-actions button`)].find(b => b.textContent === "Save").click(), top);
await p.waitForTimeout(200);
check("and will not save without one", [await p.evaluate(() => window.__saved), await p.$eval(`${top} .ni-actions button:last-child`, b => b.textContent)],
  [null, "Choose the jar first"]);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .jar button`)][0].click(), top);
await p.waitForTimeout(200);
await p.screenshot({ path: path.join(OUT, "server.png") });
await p.waitForTimeout(2000);
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-actions button`)].find(b => b.textContent === "Save").click(), top);
await p.waitForTimeout(300);
check("with one, it saves as your own jar", await p.evaluate(() => window.__saved && [window.__saved.loader, window.__saved.jar]), ["custom", "/tmp/my.jar"]);

// ── a plugin's updater ──
await p.evaluate(async () => {
  window.__plugins = [{ id: "feed", name: "Feed", enabled: true, hosts: ["api.example.com"], updaters: [{
    id: "pick", name: "Version from a feed", description: "", targets: ["instance"], schedules: ["daily", "time"], defaultSchedule: "daily",
    options: [{ id: "url", type: "text", label: "Feed URL" }, { id: "snap", type: "toggle", label: "Snapshots too", default: false }],
  }] }];
  await window.LauncherPlugins.reload();
  window.__saved = null;
  window.InstanceSettings.open({ kind: "instance", profile: { id: "a", name: "P", version: "26.3", loader: "vanilla" },
    onSave: async (st) => { window.__saved = JSON.parse(JSON.stringify(st)); } });
});
await p.waitForTimeout(500);
check("a plugin with an updater for instances adds a Plugins tab", await tabs(), ["General*", "Java", "Plugins"]);
await tab("Plugins");
await p.click(`${top} .lp-card .ni-switch input`);
check("switched on, it shows when it checks and its own options",
  await labels(), ["When it checks", "Feed URL"]);
await p.selectOption(`${top} .lp-card select`, "time");
await p.fill(`${top} .lp-card input[type=text]`, "https://api.example.com/v");
await p.screenshot({ path: path.join(OUT, "plugins.png") });
await p.evaluate((t) => [...document.querySelectorAll(`${t} .lp-check button`)][0].click(), top);
await p.waitForTimeout(200);
check("Check now asks for this instance with the options as they are",
  await p.evaluate(() => [window.__checked.kind, window.__checked.id, window.__checked.key, window.__checked.cfg.options.url]),
  ["instance", "a", "feed/pick", "https://api.example.com/v"]);
check("and says what changed", await p.$eval(`${top} .lp-check span`, s => s.textContent), "Changed: version → 26.3");
await p.evaluate((t) => [...document.querySelectorAll(`${t} .ni-actions button`)].find(b => b.textContent === "Save").click(), top);
await p.waitForTimeout(300);
check("Save carries the plugin's settings", await p.evaluate(() => window.__saved && window.__saved.plugin["feed/pick"]),
  { enabled: true, schedule: "time", options: { url: "https://api.example.com/v" }, time: "06:00" });

check("no page errors", errors, []);
await browser.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
