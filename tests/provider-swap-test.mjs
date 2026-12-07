// The Modrinth/CurseForge logo changing over, in the sidebar and on the mod
// browser's own switch.
//
// It swapped the picture first and then spun, so the new logo just appeared
// and the turn after it was decoration. Now the old logo turns until it is
// edge-on, the picture is swapped while it cannot be seen, and the new one
// turns in. Checked by what is in the element at each point of the turn.
import { chromium } from "playwright";
import fs from "fs";

const src = fs.readFileSync(new URL("./pages-baseline.mjs", import.meta.url), "utf8");
let STUB = src.slice(src.indexOf("const STUB = `") + 14, src.indexOf("`;", src.indexOf("const STUB = `")));
// The baseline freezes animations for its photographs; this is about one.
STUB = STUB.replace("if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', hold);\n  else hold();", "");
const PAGE = new URL("../frontend/modrinth.html", import.meta.url).href;

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};

const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage({ viewport: { width: 1280, height: 800 } });
await p.addInitScript(STUB);
await p.addInitScript(() => {
  window.fetch = async () => ({ ok: true, json: async () => ({ hits: [], total_hits: 0, data: [] }) });
  localStorage.setItem("modProvider", "modrinth");
});
const errs = [];
p.on("pageerror", e => errs.push(e.message));
await p.goto(PAGE, { waitUntil: "load" });
await p.waitForTimeout(500);

const which = (sel) => p.evaluate((s) => {
  const el = document.querySelector(s);
  const html = el ? el.innerHTML : "";
  const norm = (svg) => { const d = document.createElement("div"); d.innerHTML = svg; return d.innerHTML; };
  return html === norm(window.PROVIDER_SVG.modrinth) ? "modrinth" : html === norm(window.PROVIDER_SVG.curseforge) ? "curseforge" : "?";
}, sel);
const SIDE = ".sidebar a.modrinth .provider-icon";

check("both start on Modrinth", [await which(SIDE), await which("#apiToggle")], ["modrinth", "modrinth"]);
await p.click("#apiToggle");
await p.waitForTimeout(60);
check("mid-turn, before edge-on, both still show the OLD logo", [await which(SIDE), await which("#apiToggle")], ["modrinth", "modrinth"]);
await p.waitForTimeout(400);
check("once turned back in, both show the new one", [await which(SIDE), await which("#apiToggle")], ["curseforge", "curseforge"]);
check("and no turn is left running", await p.evaluate((s) => [document.querySelector(s).className, document.querySelector("#apiToggle").className], SIDE),
  ["provider-icon", "api-toggle"]);

check("no page errors", errs, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
