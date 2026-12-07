# Add 1-bit bitmap strikes to the pixel font, one per pixel size, made from
# the glyphs' own outlines: a rasteriser that has a bitmap for the size it is
# drawing draws that, with no smoothing. Each glyph's font pixels are read off
# the outline (100 units to a font pixel), then scaled nearest-neighbour to
# the size -- uneven where the size is not a multiple of ten, as Minecraft's
# own GUI is at a scale that does not divide, but every pixel hard.
import sys, math
from fontTools.ttLib import TTFont
from fontTools.pens.pointInsidePen import PointInsidePen
from xml.sax.saxutils import quoteattr

src, out = sys.argv[1:3]
SIZES = list(range(8, 33))
f = TTFont(src)
gs = f.getGlyphSet()
order = f.getGlyphOrder()
hmtx = f['hmtx']
UNIT = 100           # font units to a font pixel (upem 1000 = 10 font px)

def font_pixels(name):
    g = f['glyf'][name]
    if g.numberOfContours == 0:
        return None
    g.recalcBounds(f['glyf'])
    x0 = math.floor(g.xMin / UNIT * 2) / 2      # outlines start on half pixels
    cols = []
    xs = []
    x = x0
    while x * UNIT < g.xMax:
        xs.append(x); x += 1
    ys = list(range(math.floor(g.yMin / UNIT), math.ceil(g.yMax / UNIT)))
    grid = []
    for y in reversed(ys):                       # top row first
        row = []
        for x in xs:
            pen = PointInsidePen(f['glyf'], ((x + 0.5) * UNIT, (y + 0.5) * UNIT))
            gs[name].draw(pen)
            row.append(1 if pen.getResult() else 0)
        grid.append(row)
    return {'x0': x0, 'top': ys[-1] + 1, 'grid': grid}

px = {}
for name in order:
    try:
        p = font_pixels(name)
    except Exception:
        p = None
    if p and any(any(r) for r in p['grid']):
        px[name] = p

def strike(ppem):
    s = ppem / 10.0
    glyphs = {}
    for name, p in px.items():
        g = p['grid']
        fw, fh = len(g[0]), len(g)
        w, h = max(1, round(fw * s)), max(1, round(fh * s))
        rows = []
        for dy in range(h):
            fy = min(fh - 1, int((dy + 0.5) / s))
            rows.append(''.join(str(g[fy][min(fw - 1, int((dx + 0.5) / s))]) for dx in range(w)))
        adv = round(hmtx[name][0] / UNIT * s)
        glyphs[name] = dict(w=w, h=h, bx=round(p['x0'] * s), by=round(p['top'] * s), adv=adv, rows=rows)
    return glyphs

ids = {n: i for i, n in enumerate(order)}
named = sorted(px, key=lambda n: ids[n])
runs = []                                         # consecutive glyph id runs
for n in named:
    if runs and ids[n] == ids[runs[-1][-1]] + 1: runs[-1].append(n)
    else: runs.append([n])

asc = round(f['hhea'].ascent / UNIT); desc = round(f['hhea'].descent / UNIT)
ebdt = ['<EBDT>', '<header version="2.0"/>']
eblc = ['<EBLC>', '<header version="2.0"/>']
for si, ppem in enumerate(SIZES):
    s = ppem / 10.0
    gl = strike(ppem)
    ebdt.append(f'<strikedata index="{si}">')
    for n in named:
        g = gl[n]
        ebdt.append(f'<ebdt_bitmap_format_1 name={quoteattr(n)}><SmallGlyphMetrics>'
                    f'<height value="{g["h"]}"/><width value="{g["w"]}"/><BearingX value="{g["bx"]}"/>'
                    f'<BearingY value="{g["by"]}"/><Advance value="{g["adv"]}"/></SmallGlyphMetrics>'
                    f'<bitwiseimagedata bitDepth="1" width="{g["w"]}" height="{g["h"]}">'
                    + ''.join(f'<row value="{r}"/>' for r in g['rows']) + '</bitwiseimagedata></ebdt_bitmap_format_1>')
    ebdt.append('</strikedata>')
    lm = lambda d: (f'<sbitLineMetrics direction="{d}"><ascender value="{round(asc * s)}"/><descender value="{round(desc * s)}"/>'
                    f'<widthMax value="{max(g["w"] for g in gl.values())}"/><caretSlopeNumerator value="0"/><caretSlopeDenominator value="0"/>'
                    f'<caretOffset value="0"/><minOriginSB value="0"/><minAdvanceSB value="0"/><maxBeforeBL value="{round(asc * s)}"/>'
                    f'<minAfterBL value="{round(desc * s)}"/><pad1 value="0"/><pad2 value="0"/></sbitLineMetrics>')
    eblc.append(f'<strike index="{si}"><bitmapSizeTable>{lm("hori")}{lm("vert")}<colorRef value="0"/>'
                f'<startGlyphIndex value="{ids[named[0]]}"/><endGlyphIndex value="{ids[named[-1]]}"/>'
                f'<ppemX value="{ppem}"/><ppemY value="{ppem}"/><bitDepth value="1"/><flags value="1"/></bitmapSizeTable>')
    for run in runs:
        eblc.append(f'<eblc_index_sub_table_1 imageFormat="1" firstGlyphIndex="{ids[run[0]]}" lastGlyphIndex="{ids[run[-1]]}">'
                    + ''.join(f'<glyphLoc name={quoteattr(n)}/>' for n in run) + '</eblc_index_sub_table_1>')
    eblc.append('</strike>')
ebdt.append('</EBDT>'); eblc.append('</EBLC>')
import io, tempfile, os
xml = '<?xml version="1.0" encoding="UTF-8"?><ttFont sfntVersion="\\x00\\x01\\x00\\x00" ttLibVersion="4.55">' + ''.join(ebdt) + ''.join(eblc) + '</ttFont>'
tmp = os.path.join(os.path.dirname(out), 'strikes.ttx')
open(tmp, 'w').write(xml)
f.importXML(tmp)
# Ask for bitmaps at these sizes and no smoothing.
f['gasp'].gaspRange = {65535: 0}
f['name'].setName('Pixel Sharp', 1, 3, 1, 0x409)
f.save(out)
print('glyphs', len(named), 'strikes', len(SIZES), 'runs', len(runs))
