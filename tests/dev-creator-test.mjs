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
      if (ch === "devmod:inspect") return { picked: a.folder, folder: a.folder + "/build/libs", root: a.folder, modId: null };
      return null;
    },
  } });
  window.fetch = async () => ({ ok: false, status: 503, json: async () => ({}) });
  window.uiAlert = async () => {};
<\/script>
<script src="${path.join(FE, "modalfx.js")}"><\/script>
<script src="${path.join(FE, "newinstance.js")}"><\/script>
</body></html>`;
fs.writeFileSync(path.join(OUT, "probe.html"), html);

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
const titles = await rows();
check("the chooser has one Developer row, not two",
  [titles.includes("Developer"), titles.some(t => /^A mod project/.test(t))], [true, false]);

await p.evaluate(() => window.NewInstance.closeAll());
// Straight into the creator through the chooser's row.
await p.evaluate(() => window.NewInstance.choose({ target: "instance", onCreate: (profile, from) => { window.__created = { profile, from }; }, onCustom() {} }));
await p.waitForTimeout(400);
await p.evaluate(() => {
  const all = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) *")].filter(e => e.children.length === 0 && /^Developer$/.test(e.textContent.trim()));
  all[0].closest(".ni-row, [class*=row]").click();
});
await p.waitForTimeout(500);
check("it opens the Developer creator", await title(), "Developer");
const tabs = await p.$$eval(".ni-overlay:not([data-rlm-closing]) .ni-tabs button", bs => bs.map(b => [b.textContent, b.classList.contains("active")]));
check("with Project and Dev mod tabs, Project first", tabs, [["Project", true], ["Dev mod", false]]);
const projText = await p.$eval(".ni-overlay:not([data-rlm-closing]) .ni-list", e => e.innerText);
check("Project offers a project on this computer and a clone", [/on this computer/.test(projText), /Clone one from Git/.test(projText)], [true, true]);
await p.screenshot({ path: path.join(OUT, "project-tab.png") });

await p.click(".ni-overlay:not([data-rlm-closing]) .ni-tabs button[data-id=devmod]");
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
await p.evaluate(() => {
  const leaf = [...document.querySelectorAll(".ni-overlay:not([data-rlm-closing]) *")].find(e => e.children.length === 0 && /^Developer$/.test(e.textContent.trim()));
  leaf.closest(".ni-row, [class*=row]").click();
});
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

check("no page errors", errors, []);
await browser.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
