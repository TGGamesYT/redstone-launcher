// The launcher GUI colour pack: Minecraft's own GUI textures, recoloured to
// a theme's colour, as a resource pack.
//
// The way it recolours is the GUI Tint tool's (gui-tint-dev): a pixel keeps
// its brightness and takes its colour from the theme -- a pixel the grey of
// vanilla's panels (#c6c6c6) comes out exactly the theme colour, a lighter
// or darker one lighter or darker in the same proportion. Some pixels keep
// their own colour (gui-tint-data.json's masks, drawn in that tool), a few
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

// One texture, recoloured as the pack recolours it.
async function tintOne(sharp, buf, key, color) {
  const { data, info } = await sharp(buf).ensureAlpha().raw().toBuffer({ resolveWithObject: true });
  const keep = unmask(DATA.masks[key], info.width * info.height);
  tintRgba(data, info.width, info.height, { colors: [DATA.ownColour[key] || color], keep });
  return sharp(data, { raw: { width: info.width, height: info.height, channels: 4 } }).png().toBuffer();
}

/** A preview: the inventory, as the pack would draw it. */
export async function previewPng(get, color, sharp) {
  const key = 'container/inventory.png';
  const buf = await get(GUI + key);
  if (!buf) return null;
  const png = await tintOne(sharp, buf, key, color);
  // The inventory is drawn in the top-left 176x166 of its sheet.
  return sharp(png).extract({ left: 0, top: 0, width: 176, height: 166 }).png().toBuffer().catch(() => png);
}

/**
 * The pack, as a zip. `get(path)` reads a file out of the game's jar;
 * `icon` is the pack's picture (the theme's app icon), `name` its
 * description (the theme's name).
 */
export async function buildGuiPack({ get, color, name, icon, sharp, onProgress }) {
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
      zip.addFile(GUI + key, await tintOne(sharp, buf, key, color));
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
