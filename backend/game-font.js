// The game's own font, as a font file the launcher's pages can use.
//
// Minecraft's text is not a font file: it is glyph pictures (font/ascii.png
// and others), cut into cells by a JSON description of which character is in
// which cell (assets/minecraft/font/default.json, with "reference" entries
// pulling in include/default and include/space). A page cannot draw text from
// pictures, so this reads them out of the game -- the jar of a version the
// user has, or reads in place -- and writes a TrueType font whose glyphs are
// those pixels, each lit run of a row one square outline. Advances follow the
// game's rule: the glyph's width plus one pixel; spaces from its space
// provider.
//
//   await buildGameFont(get)   get(assetPath) -> Buffer | null
//     -> { ttf: Buffer, glyphs: n }
//
// Only bitmap and space providers are used; the unifont fallback (thousands
// of 16-pixel glyphs in a hex format) is left out, so characters outside the
// game's bitmaps fall back to the next font in the list.
import sharpDefault from './sharp-asar.js';

// Sized as the launcher's bundled pixel font (frontend/minecraft.ttf) is --
// 100 units a game pixel, ten pixels to the em, a line 8 above and 1 below
// the baseline -- so choosing this one changes how the text looks and not
// how big it is or how much room the pages give it.
const P = 100;                 // font units per game pixel
const EM = 10 * P;
const LINE_UP = 8 * P, LINE_DOWN = 1 * P;

// ── reading the game's description ──────────────────────────────────────────
const assetPath = (id, kind, ext) => {
  const s = String(id || '');
  const i = s.indexOf(':');
  const ns = i >= 0 ? s.slice(0, i) : 'minecraft';
  const p = i >= 0 ? s.slice(i + 1) : s;
  return `assets/${ns}/${kind}/${p}${ext}`;
};

async function providersOf(get, id, depth = 0, out = []) {
  if (depth > 4) return out;
  const buf = await get(assetPath(id, 'font', '.json'));
  if (!buf) return out;
  let json;
  try { json = JSON.parse(buf.toString('utf8')); } catch { return out; }
  for (const p of json.providers || []) {
    // Variants for the "force Unicode font" option and Japanese glyphs: the
    // default look is the one with both off.
    const f = p.filter || {};
    if (f.uniform === true || f.jp === true) continue;
    if (p.type === 'reference') await providersOf(get, p.id, depth + 1, out);
    else out.push(p);
  }
  return out;
}

async function decode(buf, sharp) {
  const { data, info } = await sharp(buf).ensureAlpha().raw().toBuffer({ resolveWithObject: true });
  return { data, width: info.width, height: info.height };
}

// ── glyphs ──────────────────────────────────────────────────────────────────
// A glyph: { advance, rects: [[x0, y0, x1, y1]] } in font units, y up.
async function glyphsFrom(get, sharp) {
  const glyphs = new Map();
  let provs = await providersOf(get, 'minecraft:default');
  // Before 1.13 there is no description: ascii.png, 16x16 cells, the cell
  // number being the character's code for plain ASCII.
  if (!provs.length) {
    const rows = [];
    for (let r = 0; r < 16; r++) {
      let line = '';
      for (let c = 0; c < 16; c++) {
        const code = r * 16 + c;
        line += code >= 32 && code < 127 ? String.fromCharCode(code) : '\u0000';
      }
      rows.push(line);
    }
    provs = [{ type: 'bitmap', file: 'minecraft:font/ascii.png', ascent: 7, chars: rows },
      { type: 'space', advances: { ' ': 4 } }];
  }
  for (const p of provs) {
    if (p.type === 'space') {
      for (const [ch, adv] of Object.entries(p.advances || {})) {
        const cp = ch.codePointAt(0);
        if (!glyphs.has(cp)) glyphs.set(cp, { advance: Math.round(Number(adv) * P), rects: [] });
      }
      continue;
    }
    if (p.type !== 'bitmap' || !Array.isArray(p.chars) || !p.chars.length) continue;
    const buf = await get(assetPath(p.file, 'textures', ''));
    if (!buf) continue;
    let img;
    try { img = await decode(buf, sharp); } catch { continue; }
    const lines = p.chars.map(l => Array.from(l));
    const cols = Math.max(...lines.map(l => l.length));
    const cellW = img.width / cols, cellH = img.height / lines.length;
    if (!(cellW >= 1 && cellH >= 1)) continue;
    const height = Number.isFinite(p.height) ? p.height : 8;
    const ascent = Number(p.ascent) || 0;
    const scale = height / cellH;                       // game pixels per texture pixel
    const lit = (x, y) => img.data[(y * img.width + x) * 4 + 3] >= 128;
    lines.forEach((line, row) => {
      line.forEach((ch, col) => {
        const cp = ch.codePointAt(0);
        if (!cp || glyphs.has(cp)) return;               // \0 is "nothing here"; first provider wins
        const ox = Math.round(col * cellW), oy = Math.round(row * cellH);
        const w = Math.floor(cellW), h = Math.floor(cellH);
        // Width: up to the last lit column, as the game measures it.
        let right = 0;
        for (let x = 0; x < w; x++) for (let y = 0; y < h; y++) if (lit(ox + x, oy + y)) { right = x + 1; break; }
        const runsOf = (y) => {
          const runs = [];
          for (let x = 0; x < w;) {
            if (!lit(ox + x, oy + y)) { x++; continue; }
            const s = x;
            while (x < w && lit(ox + x, oy + y)) x++;
            runs.push([s, x]);
          }
          return runs;
        };
        // Rows with the same runs as the row above extend those rectangles
        // down rather than adding new ones.
        const rects = [];
        let open = [];                                  // [x0, x1, topRow]
        const close = (o, endRow) => rects.push([o[0], o[2], o[1], endRow]);
        for (let y = 0; y <= h; y++) {
          const runs = y < h ? runsOf(y) : [];
          const same = runs.length === open.length && runs.every((r, i) => r[0] === open[i][0] && r[1] === open[i][1]);
          if (same) continue;
          for (const o of open) close(o, y);
          open = runs.map(r => [r[0], r[1], y]);
        }
        const U = (v) => Math.round(v * scale * P);
        const Y = (r) => Math.round((ascent - r * scale) * P);
        glyphs.set(cp, {
          // The game's advance: the scaled width, rounded, and a pixel of gap.
          advance: right ? (Math.round(right * scale) + 1) * P : Math.round((cellW * scale) * P / 2),
          rects: rects.map(([x0, r0, x1, r1]) => [U(x0), Y(r1), U(x1), Y(r0)]),
        });
      });
    });
  }
  return glyphs;
}

// ── TrueType ────────────────────────────────────────────────────────────────
class W {
  constructor() { this.parts = []; this.len = 0; }
  u8(v) { const b = Buffer.alloc(1); b.writeUInt8(v & 0xff); return this.push(b); }
  u16(v) { const b = Buffer.alloc(2); b.writeUInt16BE(v & 0xffff); return this.push(b); }
  i16(v) { const b = Buffer.alloc(2); b.writeInt16BE(Math.max(-32768, Math.min(32767, Math.round(v)))); return this.push(b); }
  u32(v) { const b = Buffer.alloc(4); b.writeUInt32BE(v >>> 0); return this.push(b); }
  bytes(b) { return this.push(Buffer.from(b)); }
  push(b) { this.parts.push(b); this.len += b.length; return this; }
  buf() { return Buffer.concat(this.parts); }
}
const pad4 = (b) => b.length % 4 ? Buffer.concat([b, Buffer.alloc(4 - b.length % 4)]) : b;
const checksum = (b) => { const p = pad4(b); let s = 0; for (let i = 0; i < p.length; i += 4) s = (s + p.readUInt32BE(i)) >>> 0; return s; };

function glyfEntry(g) {
  if (!g.rects.length) return { data: Buffer.alloc(0), xMin: 0, yMin: 0, xMax: 0, yMax: 0, points: 0, contours: 0 };
  const xs = g.rects.flatMap(r => [r[0], r[2]]), ys = g.rects.flatMap(r => [r[1], r[3]]);
  const box = { xMin: Math.min(...xs), yMin: Math.min(...ys), xMax: Math.max(...xs), yMax: Math.max(...ys) };
  const w = new W();
  w.i16(g.rects.length).i16(box.xMin).i16(box.yMin).i16(box.xMax).i16(box.yMax);
  g.rects.forEach((_, i) => w.u16(i * 4 + 3));         // endPtsOfContours
  w.u16(0);                                            // no instructions
  const pts = [];
  // Clockwise with y up: top-left, top-right, bottom-right, bottom-left.
  for (const [x0, y0, x1, y1] of g.rects) pts.push([x0, y1], [x1, y1], [x1, y0], [x0, y0]);
  for (let i = 0; i < pts.length; i++) w.u8(0x01);     // on-curve, 16-bit deltas
  let px = 0, py = 0;
  for (const [x] of pts) { w.i16(x - px); px = x; }
  for (const [, y] of pts) { w.i16(y - py); py = y; }
  return { data: w.buf(), ...box, points: pts.length, contours: g.rects.length };
}

function cmap4(pairs) {
  // pairs: [codepoint, glyphIndex], sorted, BMP only. One segment per code.
  const segs = pairs.map(([c, g]) => ({ start: c, end: c, delta: (g - c) & 0xffff }));
  segs.push({ start: 0xffff, end: 0xffff, delta: 1 });
  const n = segs.length;
  let sr = 1, es = 0;
  while (sr * 2 <= n) { sr *= 2; es++; }
  const w = new W();
  w.u16(4).u16(16 + n * 8).u16(0).u16(n * 2).u16(sr * 2).u16(es).u16((n - sr) * 2);
  segs.forEach(s => w.u16(s.end));
  w.u16(0);
  segs.forEach(s => w.u16(s.start));
  segs.forEach(s => w.u16(s.delta));
  segs.forEach(() => w.u16(0));
  const sub = w.buf();
  const t = new W();
  t.u16(0).u16(1).u16(3).u16(1).u32(12);               // one table: Windows, Unicode BMP
  return Buffer.concat([t.buf(), sub]);
}

function nameTable(family) {
  const recs = [[1, family], [2, 'Regular'], [3, `${family} Regular`], [4, family], [6, family.replace(/[^A-Za-z0-9-]/g, '')]];
  const strs = recs.map(([, s]) => Buffer.from(String(s), 'utf16le').swap16());
  const w = new W();
  w.u16(0).u16(recs.length).u16(6 + recs.length * 12);
  let off = 0;
  recs.forEach(([id], i) => { w.u16(3).u16(1).u16(0x409).u16(id).u16(strs[i].length).u16(off); off += strs[i].length; });
  strs.forEach(s => w.bytes(s));
  return w.buf();
}

export function writeTtf(glyphMap, family = 'Minecraft') {
  const codes = [...glyphMap.keys()].filter(c => c <= 0xffff && c !== 0xffff).sort((a, b) => a - b);
  const list = [{ advance: 4 * P, rects: [] }, ...codes.map(c => glyphMap.get(c))];   // 0 is .notdef
  const entries = list.map(glyfEntry);

  const glyfParts = [], loca = new W();
  let at = 0;
  for (const e of entries) { loca.u32(at); const d = pad4(e.data); glyfParts.push(d); at += d.length; }
  loca.u32(at);
  const glyf = Buffer.concat(glyfParts);

  const drawn = entries.filter(e => e.contours);
  const bb = drawn.length
    ? { xMin: Math.min(...drawn.map(e => e.xMin)), yMin: Math.min(...drawn.map(e => e.yMin)), xMax: Math.max(...drawn.map(e => e.xMax)), yMax: Math.max(...drawn.map(e => e.yMax)) }
    : { xMin: 0, yMin: 0, xMax: 0, yMax: 0 };
  // The line is the bundled font's; the Windows clipping box takes in the
  // accents above it as well, or their tops are cut off.
  const ascender = LINE_UP, descender = -LINE_DOWN;
  const winUp = Math.max(LINE_UP, bb.yMax), winDown = Math.max(LINE_DOWN, -bb.yMin);
  const advMax = Math.max(...list.map(g => g.advance));

  const head = new W();
  head.u32(0x00010000).u32(0x00010000).u32(0).u32(0x5F0F3CF5).u16(0x000B).u16(EM)
    .u32(0).u32(0).u32(0).u32(0)                          // created, modified
    .i16(bb.xMin).i16(bb.yMin).i16(bb.xMax).i16(bb.yMax)
    .u16(0).u16(8).i16(2).i16(1).i16(0);                  // macStyle, lowestRecPPEM, dir hint, long loca, glyf format

  const hhea = new W();
  hhea.u32(0x00010000).i16(ascender).i16(descender).i16(0).u16(advMax)
    .i16(Math.min(0, ...entries.map(e => e.xMin))).i16(0).i16(bb.xMax)
    .i16(1).i16(0).i16(0).i16(0).i16(0).i16(0).i16(0).i16(0).u16(list.length);

  const maxp = new W();
  maxp.u32(0x00010000).u16(list.length)
    .u16(Math.max(0, ...entries.map(e => e.points))).u16(Math.max(0, ...entries.map(e => e.contours)))
    .u16(0).u16(0).u16(2).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0);

  const hmtx = new W();
  list.forEach((g, i) => hmtx.u16(g.advance).i16(entries[i].xMin));

  const os2 = new W();
  const avg = Math.round(list.reduce((s, g) => s + g.advance, 0) / list.length);
  os2.u16(4).i16(avg).u16(400).u16(5).u16(0)
    .i16(5 * P).i16(5 * P).i16(0).i16(P).i16(5 * P).i16(5 * P).i16(0).i16(4 * P)
    .i16(P).i16(3 * P).i16(0)
    .bytes(Buffer.alloc(10))
    .u32(1).u32(0).u32(0).u32(0)                          // Basic Latin
    .bytes(Buffer.from('NONE'))
    .u16(0x40).u16(codes[0] || 32).u16(codes[codes.length - 1] || 126)
    .i16(ascender).i16(descender).i16(0).u16(winUp).u16(winDown)
    .u32(1).u32(0)                                        // Latin 1
    .i16(5 * P).i16(7 * P).u16(0).u16(32).u16(1);

  const post = new W();
  post.u32(0x00030000).u32(0).i16(-P).i16(P).u32(0).u32(0).u32(0).u32(0).u32(0);

  const tables = {
    'OS/2': os2.buf(), cmap: cmap4(codes.map((c, i) => [c, i + 1])), glyf, head: head.buf(), hhea: hhea.buf(),
    hmtx: hmtx.buf(), loca: loca.buf(), maxp: maxp.buf(), name: nameTable(family), post: post.buf(),
  };
  const tags = Object.keys(tables).sort();
  const n = tags.length;
  let sr = 1, es = 0;
  while (sr * 2 <= n) { sr *= 2; es++; }
  const dir = new W();
  dir.u32(0x00010000).u16(n).u16(sr * 16).u16(es).u16((n - sr) * 16);
  let off = 12 + n * 16;
  const body = [];
  for (const t of tags) {
    const b = tables[t];
    dir.bytes(Buffer.from(t.padEnd(4, ' '))).u32(checksum(b)).u32(off).u32(b.length);
    const p = pad4(b);
    body.push(p);
    off += p.length;
  }
  const font = Buffer.concat([dir.buf(), ...body]);
  // head.checkSumAdjustment: what makes the whole file sum to 0xB1B0AFBA.
  const headAt = 12 + n * 16 + tags.slice(0, tags.indexOf('head')).reduce((s, t) => s + pad4(tables[t]).length, 0);
  font.writeUInt32BE((0xB1B0AFBA - checksum(font)) >>> 0, headAt + 8);
  return font;
}

export async function buildGameFont(get, { family = 'Minecraft', sharp = sharpDefault } = {}) {
  const glyphs = await glyphsFrom(get, sharp);
  if (!glyphs.size) throw new Error("No font was found in the game's files");
  return { ttf: writeTtf(glyphs, family), glyphs: glyphs.size };
}
