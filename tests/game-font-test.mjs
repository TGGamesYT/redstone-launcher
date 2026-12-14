// "From the game": Minecraft's own font, read out of a version's files and
// written as a TrueType font (backend/game-font.js). Reads Mojang's real
// files, so it needs the network.
import { chromium } from "playwright";
import fs from "fs";
import os from "os";
import path from "path";
import * as IM from "../backend/icon-models.js";
import { buildGameFont } from "../backend/game-font.js";

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const dir = fs.mkdtempSync(path.join(os.tmpdir(), "game-font-"));
IM.configure({ dataDir: dir, log: () => { }, findClientJar: () => null, downloadedVersions: () => [] });
const build = async (v) => { const jar = await IM.jarSource(v); return buildGameFont((p) => jar.get(p), { family: `Minecraft ${v}` }); };
const modern = await build("1.21.4");
const old = await build("1.12.2");
fs.writeFileSync(path.join(dir, "modern.ttf"), modern.ttf);
fs.writeFileSync(path.join(dir, "old.ttf"), old.ttf);
fs.copyFileSync(new URL("../frontend/minecraft.ttf", import.meta.url), path.join(dir, "bundled.ttf"));
check("a modern version's font: its bitmaps, accents and all", modern.glyphs > 2000, true);
check("an old one with no font description: plain ASCII from ascii.png", old.glyphs, 95);

fs.writeFileSync(path.join(dir, "page.html"), `<style>
@font-face{font-family:M;src:url('modern.ttf')} @font-face{font-family:O;src:url('old.ttf')} @font-face{font-family:B;src:url('bundled.ttf')}
span{font-size:100px;line-height:normal;white-space:nowrap}</style>
<span id=m style="font-family:M">Wild illness</span><br><span id=o style="font-family:O">Wild illness</span><br><span id=b style="font-family:B">Wild illness</span><br><span id=a style="font-family:M">é</span>`);
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const p = await b.newPage();
await p.goto("file://" + path.join(dir, "page.html"));
const r = await p.evaluate(async () => {
  await document.fonts.ready;
  const box = (id) => document.getElementById(id).getBoundingClientRect();
  return { loaded: [...document.fonts].map(f => f.status), m: [box("m").width, box("m").height], o: box("o").width, b: box("b").height };
});
check("Chromium takes both (it refuses a malformed font outright)", r.loaded, ["loaded", "loaded", "loaded"]);
check("glyphs as wide as the game makes them: Wild illness is 53 game pixels", [r.m[0], r.o], [530, 530]);
check("and the line as high as the bundled pixel font's, so the pages fit the same", r.m[1], r.b);
await b.close();

const main = fs.readFileSync(new URL("../backend/main.js", import.meta.url), "utf8");
check("reading the game's font waits on the Minecraft EULA",
  /ipcMain\.handle\('font:fromGame'[\s\S]{0,120}if \(!eulaAccepted\(\)\) return \{ success: false, needsEula: true \}/.test(main), true);
fs.rmSync(dir, { recursive: true, force: true });
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
