// The launcher's font: "System" (an installed font, by name) and "Custom" (a
// font file the user picked). "Custom (system)" used to set the font to the
// word "Custom", which named no font, so the text silently fell back.
// theme-boot.js turns the setting into --text-font on every page; a custom
// file is loaded with an @font-face from wherever the launcher copied it.
import { chromium } from "playwright";
import fs from "fs";
import path from "path";
import { fileURLToPath } from "url";

const ROOT = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const FE = path.join(ROOT, "frontend");
const OUT = path.join(ROOT, "node_modules", ".cache", "font-choice");
fs.mkdirSync(path.join(OUT, "fonts dir"), { recursive: true });
// A font file somewhere else on disk, as the launcher's data folder is.
const FILE = path.join(OUT, "fonts dir", "my font.ttf");
fs.copyFileSync(path.join(FE, "minecraft.ttf"), FILE);
fs.writeFileSync(path.join(OUT, "page.html"), `<!doctype html><html><head><script src="${path.join(FE, "theme-boot.js")}"></script></head>
<body><p id="t" style="font-family:var(--text-font)">Wild illness</p></body></html>`);

let bad = 0;
const check = (what, got, want) => {
  const ok = JSON.stringify(got) === JSON.stringify(want);
  if (!ok) bad++;
  console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`));
};
const b = await chromium.launch({ executablePath: "/opt/pw-browsers/chromium", args: ["--no-sandbox"] });
const errors = [];
const open = async (theme) => {
  const p = await b.newPage();
  p.on("pageerror", e => errors.push(e.message));
  // A cached theme always has its colours; the font is applied with them.
  await p.addInitScript((t) => localStorage.setItem("launcherTheme", JSON.stringify({ baseColor: "#b30c0c", secondaryColor: "#ff4d4d", textColor: "#ffffff", ...t })), theme);
  await p.goto("file://" + path.join(OUT, "page.html"));
  await p.evaluate(() => document.fonts.ready);
  await p.waitForTimeout(300);
  return p;
};

let p = await open({ font: "System", systemFont: "DejaVu Sans" });
check("System uses the installed font named", await p.evaluate(() => getComputedStyle(document.getElementById("t")).fontFamily), '"DejaVu Sans", sans-serif');
await p.close();

p = await open({ font: "Game", gameFontFile: FILE, gameFontVersion: "1.21.4" });
check("From the game uses the font read out of the game, with the bundled pixel face behind it",
  await p.evaluate(async () => { await document.fonts.load("16px LauncherCustomFont"); return [getComputedStyle(document.getElementById("t")).fontFamily, document.fonts.check("16px LauncherCustomFont")]; }),
  ["LauncherCustomFont, Pixel, sans-serif", true]);
await p.close();
p = await open({ font: "Game" });
check("and the bundled pixel face until it has been read", await p.evaluate(() => getComputedStyle(document.getElementById("t")).fontFamily), "Pixel");
await p.close();

p = await open({ font: "Custom", customFontFile: FILE, customFontName: "my font" });
check("Custom loads the chosen file, from another folder, with a space in its path",
  await p.evaluate(async () => { await document.fonts.load("16px LauncherCustomFont"); return [getComputedStyle(document.getElementById("t")).fontFamily, document.fonts.check("16px LauncherCustomFont")]; }),
  ["LauncherCustomFont, sans-serif", true]);
const width = await p.evaluate(() => document.getElementById("t").getBoundingClientRect().width);
await p.close();
// The file is a copy of the launcher's own Pixel font, so if it is what is
// drawn the same text is exactly as wide as it is in Pixel.
p = await open({ font: "Pixel" });
fs.writeFileSync(path.join(OUT, "pixel.html"), `<!doctype html><html><head><style>@font-face{font-family:Pixel;src:url('${path.join(FE, "minecraft.ttf")}')}</style><script src="${path.join(FE, "theme-boot.js")}"></script></head><body><p id="t" style="font-family:var(--text-font)">Wild illness</p></body></html>`);
await p.goto("file://" + path.join(OUT, "pixel.html"));
await p.evaluate(() => document.fonts.load("16px Pixel"));
await p.waitForTimeout(200);
check("and it is that file that is drawn: it measures exactly as the same font does",
  Math.round(await p.evaluate(() => document.getElementById("t").getBoundingClientRect().width)), Math.round(width));
await p.close();

p = await open({ font: "Custom" });
check("an old \"Custom (system)\" with no file is a system font, not a font named Custom",
  await p.evaluate(() => getComputedStyle(document.getElementById("t")).fontFamily), "sans-serif");
await p.close();

check("no page errors", errors, []);
await b.close();
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
