// The mod browser's install-into-an-instance mode, and what it remembers.
//
// - Opened to install into an instance, every kind the instance can take is a
//   tab (it used to be only the one it was opened from), and switching tab
//   switches what installs, with that kind's filters.
// - A page opened on CurseForge for one thing (an instance's "Browse worlds")
//   must not leave the browser on CurseForge afterwards: only clicking the
//   switch is a choice to remember. The window's load event used to call the
//   redraw with itself as the "remember" argument.
import { chromium } from "playwright";
import fs from "fs";

const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
const STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
const PAGE = new URL("../frontend/modrinth.html", import.meta.url).href;
let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

// No --allow-file-access-from-files: in the launcher file pages are each
// their own origin, and collect mode has to work like that.
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  window.fetch = async () => ({ ok: true, json: async () => ({ hits: [], total_hits: 0, data: [] }) });
  if (!sessionStorage.getItem("seeded")) { localStorage.setItem("modProvider", "modrinth"); sessionStorage.setItem("seeded", "1"); }
});
const errs = [];
p.on("pageerror", e => errs.push(e.message));
const visible = () => p.$$eval("#typeTabs .tab", ts => ts.filter(t => getComputedStyle(t).display !== "none").map(t => t.dataset.type + (t.classList.contains("active") ? "*" : "")));

await p.goto(PAGE + "?install=1&type=resourcepack&instanceId=x&loader=fabric&version=1.21.4&name=Test", { waitUntil: "load" });
await p.waitForTimeout(700);
check("installing into an instance offers every kind it takes (Modrinth)", await visible(), ["mod", "resourcepack*", "datapack", "shader", "schematic"]);
check("a resource pack is not held to the instance's version", await p.$eval("h1", h => h.textContent), "Install into Test");
await p.click('#typeTabs .tab[data-type="mod"]');
await p.waitForTimeout(300);
check("switching to Mods installs mods, held to the instance's version and loader",
  [await p.$eval("h1", h => h.textContent), await p.$eval("#loaderFilter", s => s.value)],
  ["Install into Test (fabric 1.21.4)", "fabric"]);
await p.click("#apiToggle");
await p.waitForTimeout(300);
check("on CurseForge, worlds too", await visible(), ["mod*", "resourcepack", "datapack", "shader", "world", "schematic"]);
check("and clicking the switch is remembered", await p.evaluate(() => localStorage.getItem("modProvider")), "curseforge");
check("the button names the instance being installed into", await p.$eval("#pickTarget .target-name", e => e.textContent), "Test");

await p.evaluate(() => localStorage.setItem("modProvider", "modrinth"));
await p.goto(PAGE + "?install=1&type=world&instanceId=x&loader=fabric&version=1.21.4&name=Test&provider=curseforge", { waitUntil: "load" });
await p.waitForTimeout(700);
check("Browse worlds opens on CurseForge, on the World tab",
  [await p.$eval("#apiSelector", s => s.value), (await visible()).find(t => t.endsWith("*"))], ["curseforge", "world*"]);
check("without leaving the browser on CurseForge afterwards", await p.evaluate(() => localStorage.getItem("modProvider")), "modrinth");

// ── collect mode: the new-instance creator's list ──
// Opened over the creator's last page before the instance exists. Nothing
// downloads: Add asks the creator (by message) to stage the project, and the
// creator's answer -- the staged list, and what is coming anyway -- is what
// the buttons show.
{
  const host = new URL("../node_modules/.cache/collect-host.html", import.meta.url);
  fs.mkdirSync(new URL("../node_modules/.cache/", import.meta.url), { recursive: true });
  fs.writeFileSync(host, `<!doctype html><body style="margin:0"><script>
    window.__list = [];
    const locked = [{ source: "modrinth", id: "fapi", type: "mod", title: "Fabric API", why: "Needed by Sodium" }];
    const send = () => document.getElementById("f").contentWindow.postMessage({ niCollect: "state", items: window.__list, locked }, "*");
    addEventListener("message", (e) => {
      if (!e.data) return;
      if (e.data.niCollect === "hello") send();
      if (e.data.niCollect === "toggle") {
        const it = e.data.item, i = window.__list.findIndex(x => x.source === it.source && String(x.id) === String(it.id));
        if (i >= 0) window.__list.splice(i, 1); else window.__list.push(it);
        send();
      }
    });
  <\/script><iframe id="f" style="width:1280px;height:780px;border:0"
    src="${PAGE}?install=1&collect=1&type=mod&loader=fabric&version=1.21.4&name=New"></iframe></body>`);
  await p.addInitScript(() => {
    const hit = { project_id: "sod", title: "Sodium", author: "jelly", downloads: 5, versions: ["1.21.4"], categories: ["fabric"], icon_url: "" };
    // Another project with the same name, by someone else: not the same mod.
    const twin = { project_id: "sod2", title: "Sodium", author: "someone", downloads: 2, versions: ["1.21.4"], categories: ["fabric"], icon_url: "" };
    const api = { project_id: "fapi", title: "Fabric API", author: "fabric", downloads: 9, versions: ["1.21.4"], categories: ["fabric"], icon_url: "" };
    const off = { project_id: "old", title: "Old Mod", author: "x", downloads: 1, versions: ["1.12.2"], categories: ["forge"], icon_url: "" };
    window.fetch = async () => ({ ok: true, json: async () => ({ hits: [hit, twin, api, off], total_hits: 4, data: [] }) });
  });
  await p.goto(host.href, { waitUntil: "load" });
  await p.waitForTimeout(1200);
  const f = p.frame({ url: /modrinth\.html/ });
  const btns = () => f.$$eval(".project-card .install-here-btn", bs => bs.map(b => b.textContent + (b.disabled ? "(off)" : "")));
  check("collect mode: the heading says it adds to the new instance", await f.$eval("h1", h => h.textContent), "Add to New (fabric 1.21.4)");
  check("its buttons add; what is coming anyway is included; what does not fit says so",
    await btns(), ["Add", "Add", "Included(off)", "Incompatible(off)"]);
  check("and there is no instance to pick", await f.$eval("#pickTarget", e => getComputedStyle(e).display), "none");
  check("data packs and schematics are among what it can add",
    await f.$$eval("#typeTabs .tab", ts => ts.filter(t => getComputedStyle(t).display !== "none").map(t => t.dataset.type)),
    ["mod", "resourcepack", "datapack", "shader", "schematic"]);
  await f.click(".project-card .install-here-btn");
  await p.waitForTimeout(150);
  check("Add asks the creator, and reads Added once it says so -- that project only, not another of the same name",
    [await p.evaluate(() => window.__list.map(x => [x.source, x.id, x.type, x.title])), await btns()],
    [[["modrinth", "sod", "mod", "Sodium"]], ["Added", "Add", "Included(off)", "Incompatible(off)"]]);
  await f.click(".project-card .install-here-btn");
  await p.waitForTimeout(150);
  check("a second press takes it off", [await p.evaluate(() => window.__list.length), await btns()], [0, ["Add", "Add", "Included(off)", "Incompatible(off)"]]);
}

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
