// The launcher GUI colour pack: Minecraft's own GUI textures, recoloured to
// a theme's colour, as a resource pack.
//
// Vanilla's GUI is drawn in a few greys -- panel, slot, shadow, highlight,
// outline -- and each becomes the colour the launcher paints the same part
// in (launcherPalette): panels its third colour, slots and buttons its
// secondary half-way to black, shadows its dark page colour. A single tint of
// the secondary colour, which this was first, made everything the light
// salmon the launcher never actually shows. Some pixels keep their own
// colour (gui-tint-data.json's masks, drawn in the GUI Tint tool), a few
// textures are left alone, and the experience bar stays green.
//
// The textures come out of the game's own jar on this computer -- the same
// way the "From the game" font does -- and never ship with the launcher.

import fs from 'fs';
import path from 'path';
import { fileURLToPath } from 'url';
import AdmZip from 'adm-zip';

const DATA = JSON.parse(fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), 'gui-tint-data.json'), 'utf8'));
const GUI = 'assets/minecraft/textures/gui/';
const REF = 0xc6;   // vanilla's panel grey: what comes out as the colour itself

// Played on everything from 1.20 (format 15) to whatever comes next: both the
// old and the new way of saying which versions a pack is for.
export const PACK_MCMETA = (description) => ({
  pack: {
    description,
    pack_format: 15,
    supported_formats: { min_inclusive: 15, max_inclusive: 999 },
    min_format: 15,
    max_format: 999,
  },
});

const rgb = (hex) => {
  const m = /^#?([0-9a-f]{6})$/i.exec(String(hex || '').trim());
  const v = m ? m[1] : 'c6c6c6';
  return [0, 2, 4].map(i => parseInt(v.slice(i, i + 2), 16));
};

const mix = (a, b, t) => [0, 1, 2].map(q => a[q] + (b[q] - a[q]) * t);   // t of b over a
const toHex = (c) => '#' + c.map(v => Math.round(Math.max(0, Math.min(255, v))).toString(16).padStart(2, '0')).join('');

/**
 * The launcher's own colours, the way its pages are painted with them
 * (theme-boot.js and the --menu-bg / --very-dark / --border-dark mixes in
 * the stylesheets): panels in the third colour, buttons and slots in the
 * secondary half-way to black, the page behind in it 30% of the way, borders
 * and highlights lighter. `secondary` alone is enough: the rest is worked
 * out from it the way the launcher does.
 */
export function launcherPalette({ base, secondary, third } = {}) {
  const sec = rgb(secondary || '#ff4d4d');
  const bas = base ? rgb(base) : mix([0, 0, 0], sec, 0.7);
  const thi = third ? rgb(third) : mix(bas, sec, 0.5);
  const black = [0, 0, 0], white = [255, 255, 255];
  return {
    // Vanilla's GUI is drawn in a handful of greys; each is the launcher's
    // colour for the same part.
    ramp: [
      [0, mix(black, sec, 0.12)],     // outlines
      [55, mix(black, sec, 0.3)],     // the darkest shading: --very-dark
      [85, mix(black, sec, 0.4)],     // shadows
      [139, mix(black, sec, 0.5)],    // slots and button faces: --menu-bg
      [198, thi],                     // panels: what the launcher's modals are
      [255, mix(thi, white, 0.45)],   // highlights
    ].map(([l, c]) => [l, c.map(v => Math.round(v))]),
    hex: { base: toHex(bas), secondary: toHex(sec), third: toHex(thi) },
  };
}

// The palette colour for a grey of brightness `l`, between the two shades
// either side of it.
function onRamp(ramp, l) {
  if (l <= ramp[0][0]) return ramp[0][1];
  for (let i = 1; i < ramp.length; i++) {
    if (l <= ramp[i][0]) {
      const [l0, c0] = ramp[i - 1], [l1, c1] = ramp[i];
      return mix(c0, c1, (l - l0) / (l1 - l0));
    }
  }
  return ramp[ramp.length - 1][1];
}

/** Recolours RGBA pixels in place onto a palette's ramp, by brightness. */
export function paletteRgba(data, w, h, { ramp, keep = null } = {}) {
  for (let i = 0; i < w * h; i++) {
    const o = i * 4;
    if (!data[o + 3] || (keep && keep[i] === 1)) continue;
    // Every pixel by its brightness, as the GUI Tint tool does: what keeps
    // its own colour (a furnace's flame) is what the masks say keeps it, not
    // a guess from the pixel. A rule here that left anything colourful alone
    // overrode the masks for every pixel they did not cover.
    const c = onRamp(ramp, (data[o] + data[o + 1] + data[o + 2]) / 3);
    data[o] = Math.round(c[0]); data[o + 1] = Math.round(c[1]); data[o + 2] = Math.round(c[2]);
  }
  return data;
}

function unmask(rle, n) {
  if (!Array.isArray(rle)) return null;
  const m = new Uint8Array(n);
  let p = 0;
  for (let i = 0; i + 1 < rle.length; i += 2) { m.fill(rle[i], p, p + rle[i + 1]); p += rle[i + 1]; }
  return p === n ? m : null;   // drawn for a texture of another size: not used
}

/**
 * Recolours RGBA pixels in place. `colors` is one colour or a gradient
 * (top to bottom over the texture's drawn area, or left to right with
 * dir 'h'). `keep` is a mask of pixels left as they are.
 */
export function tintRgba(data, w, h, { colors, dir = 'v', strength = 1, opacity = 1, keep = null } = {}) {
  const cs = (Array.isArray(colors) && colors.length ? colors : [colors || '#c6c6c6']).map(rgb);
  // Where anything is drawn, so a gradient runs over the picture and not the
  // empty canvas around it.
  let x0 = w, y0 = h, x1 = -1, y1 = -1;
  for (let i = 0; i < w * h; i++) if (data[i * 4 + 3]) {
    const x = i % w, y = (i / w) | 0;
    if (x < x0) x0 = x; if (x > x1) x1 = x; if (y < y0) y0 = y; if (y > y1) y1 = y;
  }
  if (x1 < 0) return data;
  const at = (u) => {
    if (cs.length === 1) return cs[0];
    const s = u * (cs.length - 1), j = Math.min(s | 0, cs.length - 2), f = s - j;
    return [0, 1, 2].map(q => cs[j][q] + (cs[j + 1][q] - cs[j][q]) * f);
  };
  for (let i = 0; i < w * h; i++) {
    const o = i * 4, a = data[o + 3];
    if (!a || (keep && keep[i] === 1)) continue;
    const x = i % w, y = (i / w) | 0;
    const u = dir === 'h' ? (x - x0) / Math.max(x1 - x0, 1) : (y - y0) / Math.max(y1 - y0, 1);
    const c = at(Math.min(1, Math.max(0, u)));
    const mm = (data[o] + data[o + 1] + data[o + 2]) / 3;
    for (let q = 0; q < 3; q++) data[o + q] = Math.max(0, Math.min(255, Math.round(mm * c[q] * strength / REF)));
    data[o + 3] = Math.round(a * opacity);
  }
  return data;
}

// One texture, recoloured as the pack recolours it. `palette` is
// launcherPalette()'s; a texture with a colour of its own (the XP bar) is
// tinted that colour instead.
async function tintOne(sharp, buf, key, palette) {
  const { data, info } = await sharp(buf).ensureAlpha().raw().toBuffer({ resolveWithObject: true });
  const keep = unmask(DATA.masks[key], info.width * info.height);
  if (DATA.ownColour[key]) tintRgba(data, info.width, info.height, { colors: [DATA.ownColour[key]], keep });
  else paletteRgba(data, info.width, info.height, { ramp: palette.ramp, keep });
  return sharp(data, { raw: { width: info.width, height: info.height, channels: 4 } }).png().toBuffer();
}

/** A preview: the inventory, as the pack would draw it. */
export async function previewPng(get, palette, sharp) {
  const key = 'container/inventory.png';
  const buf = await get(GUI + key);
  if (!buf) return null;
  const png = await tintOne(sharp, buf, key, palette);
  // The inventory is drawn in the top-left 176x166 of its sheet.
  return sharp(png).extract({ left: 0, top: 0, width: 176, height: 166 }).png().toBuffer().catch(() => png);
}

/**
 * The pack, as a zip. `get(path)` reads a file out of the game's jar;
 * `icon` is the pack's picture (the theme's app icon), `name` its
 * description (the theme's name).
 */
export async function buildGuiPack({ get, palette, name, icon, sharp, onProgress }) {
  const zip = new AdmZip();
  zip.addFile('pack.mcmeta', Buffer.from(JSON.stringify(PACK_MCMETA(name || 'Redstone Launcher'), null, 2)));
  if (icon) zip.addFile('pack.png', icon);
  const skip = new Set(DATA.skip);
  let n = 0, done = 0;
  for (const key of DATA.textures) {
    done++;
    if (skip.has(key)) continue;
    const buf = await get(GUI + key);
    if (!buf) continue;                       // not in this version
    try {
      zip.addFile(GUI + key, await tintOne(sharp, buf, key, palette));
      // A sprite's nine-slice and animation settings are read from the
      // pack that supplies the sprite, so they come along with it.
      const meta = await get(GUI + key + '.mcmeta');
      if (meta) zip.addFile(GUI + key + '.mcmeta', meta);
      n++;
    } catch { /* a texture that will not decode is left to the game */ }
    if (onProgress) onProgress(done, DATA.textures.length);
  }
  if (!n) throw new Error("None of the GUI textures were found in that version's files");
  return { zip: zip.toBuffer(), count: n };
}

export const TEXTURE_COUNT = DATA.textures.length;
