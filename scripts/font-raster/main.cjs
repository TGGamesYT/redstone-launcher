// How Windows actually rasterises the launcher's pixel font, measured.
//
// Electron, a real window, the same Chromium switches the launcher sets for
// "sharp" font smoothing, and the text drawn white on black at the sizes the
// launcher uses. Each pixel of the capture is either fully lit, partly lit
// (anti-aliasing: the blur) or off; the counts are printed per font file and
// size. A font with no partly lit pixels at a size is drawn as hard squares.
//
//   frontend/minecraft.ttf   the font as shipped (glyphs half a pixel in)
//   shifted.ttf              glyphs moved onto whole pixels
//   strikes.ttf              the shipped font with 1-bit bitmap strikes for
//                            8..32px (make-strikes.py), drawn as they are by
//                            a rasteriser that uses embedded bitmaps
const { app, BrowserWindow } = require("electron");
const path = require("path");
const fs = require("fs");

app.commandLine.appendSwitch("disable-lcd-text");
app.commandLine.appendSwitch("disable-font-subpixel-positioning");
// One CSS pixel to one captured pixel, whatever the runner's display says.
app.commandLine.appendSwitch("force-device-scale-factor", "1");
// Extra switches to try, as "name" or "name=value", comma-separated.
for (const sw of String(process.env.FONT_SWITCHES || "").split(",").filter(Boolean)) {
  const [k, ...v] = sw.split("=");
  if (v.length) app.commandLine.appendSwitch(k, v.join("=")); else app.commandLine.appendSwitch(k);
}

const ROOT = path.resolve(__dirname, "..", "..");
const fonts = {
  shipped: path.join(ROOT, "frontend", "minecraft.ttf"),
  shifted: path.join(__dirname, "shifted.ttf"),
  strikes: path.join(__dirname, "strikes.ttf"),
};
const SIZES = [10, 11, 12, 13, 14, 16, 18, 20, 24];
const OUT = process.env.FONT_OUT || path.join(__dirname, "out");
fs.mkdirSync(OUT, { recursive: true });

app.whenReady().then(async () => {
  const win = new BrowserWindow({ width: 700, height: 80 * SIZES.length, useContentSize: true, show: true, webPreferences: { backgroundThrottling: false } });
  const lines = [];
  for (const [name, file] of Object.entries(fonts)) {
    const url = "file:///" + file.replace(/\\/g, "/");
    const rows = SIZES.map((s, i) => `<div style="font-size:${s}px;top:${8 + i * 60}px">Wild illness HWiltg 0123</div>`).join("");
    const html = `<!doctype html><style>@font-face{font-family:T;src:url('${url}')}body{margin:0;background:#000}div{position:absolute;left:8px;font-family:T;color:#fff;white-space:nowrap}</style>${rows}`;
    const page = path.join(OUT, `${name}.html`);
    fs.writeFileSync(page, html);
    await win.loadFile(page);
    await win.webContents.executeJavaScript("document.fonts.load('10px T').then(() => document.fonts.ready).then(() => new Promise(r => setTimeout(r, 300)))");
    const img = await win.webContents.capturePage();
    fs.writeFileSync(path.join(OUT, `${name}.png`), img.toPNG());
    const { width } = img.getSize();
    const scale = img.getSize().width / 700;
    const bmp = img.toBitmap();   // BGRA
    for (let i = 0; i < SIZES.length; i++) {
      const y0 = Math.round((8 + i * 60) * scale), y1 = Math.round((8 + i * 60 + SIZES[i] * 1.6) * scale);
      let full = 0, part = 0;
      for (let y = y0; y < y1; y++) for (let x = 0; x < width; x++) {
        const v = bmp[(y * width + x) * 4 + 1];
        if (v >= 250) full++; else if (v > 5) part++;
      }
      lines.push(`${name.padEnd(8)} ${String(SIZES[i]).padStart(2)}px  full ${String(full).padStart(5)}  part ${String(part).padStart(5)}  (scale ${scale})`);
    }
  }
  const text = lines.join("\n");
  console.log("RESULT\n" + text);
  fs.writeFileSync(path.join(OUT, "result.txt"), text);
  app.quit();
});
