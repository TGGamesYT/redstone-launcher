// The launcher GUI colour pack (backend/gui-tint.js): vanilla's panel grey
// comes out as the theme colour, lighter and darker greys keep their shade,
// masked pixels keep their own colour, the XP bar stays green, and the pack
// carries the theme's name, icon and the sprites' own .mcmeta.
import sharp from "sharp";
import AdmZip from "adm-zip";
import { tintRgba, buildGuiPack, launcherPalette, paletteRgba } from "../backend/gui-tint.js";
let bad = 0;
const check = (what, got, want) => { const ok = JSON.stringify(got) === JSON.stringify(want); if (!ok) bad++; console.log(`${ok ? "ok  " : "FAIL"} ${what}` + (ok ? "" : `\n       got  ${JSON.stringify(got)}\n       want ${JSON.stringify(want)}`)); };

const px = (...rgba) => Uint8Array.from(rgba.flat());
let d = px([0xc6, 0xc6, 0xc6, 255], [0x63, 0x63, 0x63, 255], [0, 0, 0, 0], [0xc6, 0xc6, 0xc6, 255]);
tintRgba(d, 4, 1, { colors: ["#ff8000"], keep: Uint8Array.from([0, 0, 0, 1]) });
check("panel grey becomes the colour", [...d.slice(0, 4)], [255, 128, 0, 255]);
check("a darker grey a darker shade of it", [...d.slice(4, 8)], [128, 64, 0, 255]);
check("empty stays empty", [...d.slice(8, 12)], [0, 0, 0, 0]);
check("a kept pixel keeps its own colour", [...d.slice(12, 16)], [0xc6, 0xc6, 0xc6, 255]);

// The pack's own mapping: vanilla's greys onto the colours the launcher paints
// the same parts in (panels its third colour, slots its --menu-bg).
const pal = launcherPalette({ base: "#b30c0c", secondary: "#ff4d4d" });
check("the palette is the launcher's: third colour, and secondary half-way to black",
  [pal.hex.third, pal.ramp.find(r => r[0] === 139)[1], pal.ramp.find(r => r[0] === 55)[1]], ["#d92d2d", [128, 39, 39], [77, 23, 23]]);
d = px([0xc6, 0xc6, 0xc6, 255], [0x8b, 0x8b, 0x8b, 255], [0xff, 0x80, 0x00, 255], [0xff, 0x80, 0x00, 255]);
paletteRgba(d, 4, 1, { ramp: pal.ramp, keep: Uint8Array.from([0, 0, 0, 1]) });
check("panel grey becomes the panel colour, slot grey the button colour; a coloured pixel is recoloured by its brightness unless the mask keeps it",
  [[...d.slice(0, 3)], [...d.slice(4, 7)], [...d.slice(8, 11)], [...d.slice(12, 15)]], [[0xd9, 0x2d, 0x2d], [128, 39, 39], [123, 37, 37], [255, 128, 0]]);

const tex = async (w, h) => sharp(Buffer.alloc(w * h * 4, 0xc6), { raw: { width: w, height: h, channels: 4 } }).png().toBuffer();
const files = {
  "assets/minecraft/textures/gui/sprites/widget/button.png": await tex(200, 20),
  "assets/minecraft/textures/gui/sprites/widget/button.png.mcmeta": Buffer.from('{"gui":{"scaling":{"type":"nine_slice","width":200,"height":20,"border":3}}}'),
  "assets/minecraft/textures/gui/sprites/hud/experience_bar_progress.png": await tex(182, 5),
  "assets/minecraft/textures/gui/title/edition.png": await tex(8, 8),
};
const icon = await tex(16, 16);
const { zip, count } = await buildGuiPack({ get: async (p) => files[p] || null, palette: launcherPalette({ secondary: "#3366ff" }), name: "Lapis", icon, sharp });
const z = new AdmZip(zip);
const names = z.getEntries().map(e => e.entryName).sort();
check("only what the game has, and not the skipped ones", [count, names], [2, ["assets/minecraft/textures/gui/sprites/hud/experience_bar_progress.png",
  "assets/minecraft/textures/gui/sprites/widget/button.png", "assets/minecraft/textures/gui/sprites/widget/button.png.mcmeta", "pack.mcmeta", "pack.png"]]);
check("named after the theme", JSON.parse(z.readAsText("pack.mcmeta")).pack.description, "Lapis");
const pixel = async (n, x, y, w) => { const r = await sharp(z.readFile(n)).ensureAlpha().raw().toBuffer(); return [...r.slice((y * w + x) * 4, (y * w + x) * 4 + 3)]; };
const first = (n) => pixel(n, 0, 0, 1);
check("the button in the theme's panel colour (its middle; its outline is masked)",
  await pixel("assets/minecraft/textures/gui/sprites/widget/button.png", 100, 10, 200), launcherPalette({ secondary: "#3366ff" }).ramp.find(r => r[0] === 198)[1]);
check("the experience bar still green", await first("assets/minecraft/textures/gui/sprites/hud/experience_bar_progress.png"), [0xae, 0xee, 0x7a]);
console.log(bad ? `\n${bad} FAILURES` : "\nall pass");
process.exit(bad ? 1 : 0);
