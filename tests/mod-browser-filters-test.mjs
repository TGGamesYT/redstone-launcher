// The mod browser's header, redesigned: the kind first, the search with the
// provider and target, then the filters as labelled controls -- with the
// ones that were missing (which side a mod runs on, open source) and a way
// to clear them -- and a count over the list. Its Schematic kind is not a
// search at all: shulkr has no API, so it opens shulkr itself and catches
// the downloads (main.js, shulkr:open).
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
const PAGE = new URL("../frontend/modrinth.html", import.meta.url).href;
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errs = [];
const open = async (query = "") => {
  const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
  p.on("pageerror", e => errs.push(e.message));
  await p.addInitScript(STUB);
  await p.addInitScript(() => {
    localStorage.setItem("modProvider", "modrinth");
    window.__urls = []; window.__calls = [];
    const hits = Array.from({ length: 20 }, (_, i) => ({ project_id: "p" + i, slug: "p" + i, title: "Mod " + i, author: "a", downloads: 10, versions: ["1.21.4"], categories: ["fabric"], icon_url: "" }));
    window.fetch = async (u, o) => {
      window.__urls.push(String(u));
      const body = /tag\//.test(String(u)) ? [] : { hits, total_hits: 1234, data: hits, pagination: { totalCount: 57 } };
      return { ok: true, status: 200, json: async () => body, text: async () => JSON.stringify(body) };
    };
    const ipc = require("electron").ipcRenderer;
    const real = ipc.invoke, handlers = {};
    ipc.on = (ch, fn) => { (handlers[ch] = handlers[ch] || []).push(fn); };
    window.__emit = (ch, m) => (handlers[ch] || []).forEach(f => f({}, m));
    ipc.invoke = async (ch, a) => {
      window.__calls.push([ch, a]);
      if (ch === "instance:features") return { schematicMod: { id: "litematica", name: "Litematica" }, schematicMod2: null };
      if (ch === "shulkr:open") return { success: true };
      return real(ch, a);
    };
  });
  await p.goto(PAGE + query, { waitUntil: "load" });
  await p.waitForTimeout(1200);
  return p;
};
const lastSearch = (p) => p.evaluate(() => decodeURIComponent(window.__urls.filter(u => /\/v2\/search/.test(u)).pop() || ""));
const shown = (p, sel) => p.$eval(sel, e => getComputedStyle(e).display !== "none");

let p = await open();
check("the order: kinds, then search, then filters, then the count and pages",
  await p.evaluate(() => [...document.querySelector("#searchPagination").children].map(c => c.className || c.id)),
  ["bottom-row", "top-row", "filter-row", "mb-status"]);
check("every filter is a label over its control",
  await p.$$eval("#filterRow .mb-field .mb-label", ls => ls.map(l => l.firstChild.textContent.trim())),
  ["Sort", "Version", "Loader", "Environment", "Open source"]);
check("every dropdown the same height", await p.$$eval("#filterRow select", ss => [...new Set(ss.filter(s => s.offsetParent).map(s => s.getBoundingClientRect().height))]), [34]);
check("the count over the list", await p.$eval("#resultCount", e => e.textContent), "1,234 results");
check("pages side by side, an ellipsis where some are skipped, no dashes",
  await p.$eval("#paginationControls", e => e.textContent.replace(/\s+/g, "")), "12…62>");

await p.selectOption("#envFilter", "client");
await p.waitForTimeout(300);
check("Environment: client asks Modrinth for what runs on the client", (await lastSearch(p)).includes('["client_side:required","client_side:optional"]'), true);
await p.click("#openSourceOnly");
await p.waitForTimeout(300);
check("Open source asks for open-source projects", (await lastSearch(p)).includes('["open_source:true"]'), true);
await p.selectOption("#sortSelect", "downloads");
await p.click("#clearFilters");
await p.waitForTimeout(300);
check("Clear puts every filter back", await p.evaluate(() => [sortSelect.value, envFilter.value, openSourceOnly.checked]), ["relevance", "", false]);
check("and searches without them", /client_side|open_source/.test(await lastSearch(p)), false);

await p.fill("#searchInput", "sodium");
await p.waitForTimeout(200);
check("a search shows its clear button", await p.$eval("#searchClear", e => e.classList.contains("shown")), true);
await p.click("#searchClear");
check("which empties it", await p.$eval("#searchInput", e => e.value), "");

await p.click('#typeTabs .tab[data-type="resourcepack"]');
await p.waitForTimeout(300);
check("Environment is for mods and modpacks only", await shown(p, ".env-filter"), false);
await p.click('#typeTabs .tab[data-type="mod"]');
await p.click("#apiToggle");
await p.waitForTimeout(500);
check("CurseForge has neither side nor licence filters", [await shown(p, ".env-filter"), await shown(p, ".mb-switch")], [false, false]);
await p.close();

// ── Schematic ──
p = await open("?install=1&type=schematic&instanceId=s1&name=Survival&loader=fabric&version=1.21.4");
check("Schematic is not a search: no filters, no pages, no search box", [await shown(p, "#filterRow"), await shown(p, ".mb-status"), await shown(p, ".top-row")], [false, false, false]);
check("its panel says what the instance's mod reads",
  await p.$eval(".schematic-how", e => /Litematica reads \.litematic/.test(e.textContent)), true);
check("its buttons", await p.$$eval(".schematic-btn", bs => bs.map(x => x.textContent.replace(/^\S+ /, "").trim())), ["Browse shulkr", "Into Survival -- change"]);
await p.click(".schematic-btn.primary");
await p.waitForTimeout(200);
check("Browse shulkr opens it for this instance", await p.evaluate(() => window.__calls.filter(c => c[0] === "shulkr:open").map(c => c[1])), [{ profileId: "s1" }]);
await p.evaluate(() => {
  __emit("schematics:downloaded", { profileId: "s1", ok: true, file: "castle.litematic", format: "litematic", compatible: true, mod: "Litematica" });
  __emit("schematics:downloaded", { profileId: "other", ok: true, file: "not-mine.schem", format: "schem", compatible: true });
});
await p.waitForTimeout(100);
check("what is downloaded there is listed, for this instance only", await p.$$eval(".schematic-log li", ls => ls.map(l => [l.className, l.textContent])), [["ok", "castle.litematic"]]);
await p.close();

p = await open();
await p.click('#typeTabs .tab[data-type="schematic"]');
await p.waitForTimeout(300);
check("not installing into anything: it asks for the instance first",
  await p.$$eval(".schematic-btn", bs => bs.map(x => x.textContent.replace(/^\S+ /, "").trim())), ["Choose an instance"]);
await p.close();

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
