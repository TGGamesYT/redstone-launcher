//! The game's own font as a TrueType file the pages can use. Minecraft's text
//! is glyph pictures cut into cells by assets/minecraft/font/default.json;
//! this reads them out of a version's jar and writes a font whose glyphs are
//! those pixels (each lit run of a row a square outline), sized like the
//! launcher's bundled pixel font: 100 units a game pixel, 10 pixels an em.
//! Ported from backend/game-font.js; the same bytes come out (see the test).

use serde_json::Value;
use std::collections::BTreeMap;

const P: i64 = 100;
const EM: i64 = 10 * P;
const LINE_UP: i64 = 8 * P;
const LINE_DOWN: i64 = P;

fn js_round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

fn asset_path(id: &str, kind: &str, ext: &str) -> String {
    let (ns, p) = id.split_once(':').unwrap_or(("minecraft", id));
    format!("assets/{ns}/{kind}/{p}{ext}")
}

fn providers(get: &mut dyn FnMut(&str) -> Option<Vec<u8>>, id: &str, depth: u32, out: &mut Vec<Value>) {
    if depth > 4 { return; }
    let Some(b) = get(&asset_path(id, "font", ".json")) else { return };
    let Ok(j) = serde_json::from_slice::<Value>(&b) else { return };
    for p in j["providers"].as_array().into_iter().flatten() {
        if p["filter"]["uniform"] == true || p["filter"]["jp"] == true { continue; }
        if p["type"] == "reference" { providers(get, p["id"].as_str().unwrap_or(""), depth + 1, out); } else { out.push(p.clone()); }
    }
}

/// codepoint -> (advance, rects [x0, y0, x1, y1] in font units, y up), in the
/// order they were found (the first provider to name a character wins).
type Glyphs = (BTreeMap<u32, (i64, Vec<[i64; 4]>)>, Vec<u32>);

fn glyphs_from(get: &mut dyn FnMut(&str) -> Option<Vec<u8>>) -> Glyphs {
    let mut map = BTreeMap::new();
    let mut order = vec![];
    let mut provs = vec![];
    providers(get, "minecraft:default", 0, &mut provs);
    if provs.is_empty() {
        let rows: Vec<String> = (0..16).map(|r| (0..16).map(|c| { let code = r * 16 + c; if (32..127).contains(&code) { char::from(code as u8) } else { '\0' } }).collect()).collect();
        provs = vec![serde_json::json!({ "type": "bitmap", "file": "minecraft:font/ascii.png", "ascent": 7, "chars": rows }), serde_json::json!({ "type": "space", "advances": { " ": 4 } })];
    }
    for p in provs {
        if p["type"] == "space" {
            for (ch, adv) in p["advances"].as_object().into_iter().flatten() {
                let Some(cp) = ch.chars().next().map(|c| c as u32) else { continue };
                if !map.contains_key(&cp) { map.insert(cp, (js_round(adv.as_f64().unwrap_or(0.0) * P as f64), vec![])); order.push(cp); }
            }
            continue;
        }
        if p["type"] != "bitmap" { continue; }
        let Some(lines) = p["chars"].as_array().filter(|a| !a.is_empty()) else { continue };
        let Some(buf) = get(&asset_path(p["file"].as_str().unwrap_or(""), "textures", "")) else { continue };
        let Some((data, iw, ih)) = crate::skin_pixels::decode(&buf) else { continue };
        let lines: Vec<Vec<char>> = lines.iter().map(|l| l.as_str().unwrap_or("").chars().collect()).collect();
        let cols = lines.iter().map(|l| l.len()).max().unwrap_or(0);
        if cols == 0 { continue; }
        let (cw, chh) = (iw as f64 / cols as f64, ih as f64 / lines.len() as f64);
        if !(cw >= 1.0 && chh >= 1.0) { continue; }
        let height = p["height"].as_f64().unwrap_or(8.0);
        let ascent = p["ascent"].as_f64().unwrap_or(0.0);
        let scale = height / chh;
        let lit = |x: usize, y: usize| data[(y * iw + x) * 4 + 3] >= 128;
        for (row, line) in lines.iter().enumerate() {
            for (col, ch) in line.iter().enumerate() {
                let cp = *ch as u32;
                if cp == 0 || map.contains_key(&cp) { continue; }
                let (ox, oy) = (js_round(col as f64 * cw) as usize, js_round(row as f64 * chh) as usize);
                let (w, h) = (cw.floor() as usize, chh.floor() as usize);
                let mut right = 0;
                for x in 0..w { for y in 0..h { if lit(ox + x, oy + y) { right = x + 1; break; } } }
                let runs_of = |y: usize| { let mut r = vec![]; let mut x = 0; while x < w { if !lit(ox + x, oy + y) { x += 1; continue; } let s = x; while x < w && lit(ox + x, oy + y) { x += 1; } r.push((s, x)); } r };
                let mut rects: Vec<[usize; 4]> = vec![];
                let mut open: Vec<(usize, usize, usize)> = vec![];
                for y in 0..=h {
                    let runs = if y < h { runs_of(y) } else { vec![] };
                    let same = runs.len() == open.len() && runs.iter().zip(&open).all(|(r, o)| r.0 == o.0 && r.1 == o.1);
                    if same { continue; }
                    for o in &open { rects.push([o.0, o.2, o.1, y]); }
                    open = runs.iter().map(|r| (r.0, r.1, y)).collect();
                }
                let u = |v: usize| js_round(v as f64 * scale * P as f64);
                let yy = |r: usize| js_round((ascent - r as f64 * scale) * P as f64);
                let advance = if right > 0 { (js_round(right as f64 * scale) + 1) * P } else { js_round(cw * scale * P as f64 / 2.0) };
                map.insert(cp, (advance, rects.iter().map(|&[x0, r0, x1, r1]| [u(x0), yy(r1), u(x1), yy(r0)]).collect()));
                order.push(cp);
            }
        }
    }
    (map, order)
}

#[derive(Default)]
struct W(Vec<u8>);
impl W {
    fn u8(&mut self, v: i64) -> &mut Self { self.0.push(v as u8); self }
    fn u16(&mut self, v: i64) -> &mut Self { self.0.extend_from_slice(&((v & 0xffff) as u16).to_be_bytes()); self }
    fn i16(&mut self, v: i64) -> &mut Self { self.0.extend_from_slice(&(v.clamp(-32768, 32767) as i16).to_be_bytes()); self }
    fn u32(&mut self, v: i64) -> &mut Self { self.0.extend_from_slice(&(v as u32).to_be_bytes()); self }
    fn bytes(&mut self, b: &[u8]) -> &mut Self { self.0.extend_from_slice(b); self }
}
fn pad4(b: &[u8]) -> Vec<u8> { let mut v = b.to_vec(); while v.len() % 4 != 0 { v.push(0); } v }
fn checksum(b: &[u8]) -> u32 { pad4(b).chunks(4).fold(0u32, |s, c| s.wrapping_add(u32::from_be_bytes([c[0], c[1], c[2], c[3]]))) }

struct Entry { data: Vec<u8>, x_min: i64, y_min: i64, x_max: i64, y_max: i64, points: i64, contours: i64 }

fn glyf_entry(rects: &[[i64; 4]]) -> Entry {
    if rects.is_empty() { return Entry { data: vec![], x_min: 0, y_min: 0, x_max: 0, y_max: 0, points: 0, contours: 0 }; }
    let xs: Vec<i64> = rects.iter().flat_map(|r| [r[0], r[2]]).collect();
    let ys: Vec<i64> = rects.iter().flat_map(|r| [r[1], r[3]]).collect();
    let (x_min, y_min, x_max, y_max) = (*xs.iter().min().unwrap(), *ys.iter().min().unwrap(), *xs.iter().max().unwrap(), *ys.iter().max().unwrap());
    let mut w = W::default();
    w.i16(rects.len() as i64).i16(x_min).i16(y_min).i16(x_max).i16(y_max);
    for i in 0..rects.len() { w.u16(i as i64 * 4 + 3); }
    w.u16(0);
    let pts: Vec<(i64, i64)> = rects.iter().flat_map(|&[x0, y0, x1, y1]| [(x0, y1), (x1, y1), (x1, y0), (x0, y0)]).collect();
    for _ in &pts { w.u8(1); }
    let (mut px, mut py) = (0, 0);
    for &(x, _) in &pts { w.i16(x - px); px = x; }
    for &(_, y) in &pts { w.i16(y - py); py = y; }
    Entry { data: w.0, x_min, y_min, x_max, y_max, points: pts.len() as i64, contours: rects.len() as i64 }
}

fn cmap4(pairs: &[(i64, i64)]) -> Vec<u8> {
    let mut segs: Vec<(i64, i64, i64)> = pairs.iter().map(|&(c, g)| (c, c, (g - c) & 0xffff)).collect();
    segs.push((0xffff, 0xffff, 1));
    let n = segs.len() as i64;
    let (mut sr, mut es) = (1i64, 0i64);
    while sr * 2 <= n { sr *= 2; es += 1; }
    let mut w = W::default();
    w.u16(4).u16(16 + n * 8).u16(0).u16(n * 2).u16(sr * 2).u16(es).u16((n - sr) * 2);
    for s in &segs { w.u16(s.1); }
    w.u16(0);
    for s in &segs { w.u16(s.0); }
    for s in &segs { w.u16(s.2); }
    for _ in &segs { w.u16(0); }
    let mut t = W::default();
    t.u16(0).u16(1).u16(3).u16(1).u32(12);
    t.bytes(&w.0);
    t.0
}

fn name_table(family: &str) -> Vec<u8> {
    let ps: String = family.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let recs: [(i64, String); 5] = [(1, family.into()), (2, "Regular".into()), (3, format!("{family} Regular")), (4, family.into()), (6, ps)];
    let strs: Vec<Vec<u8>> = recs.iter().map(|(_, s)| s.encode_utf16().flat_map(|u| u.to_be_bytes()).collect()).collect();
    let mut w = W::default();
    w.u16(0).u16(recs.len() as i64).u16(6 + recs.len() as i64 * 12);
    let mut off = 0;
    for (i, (id, _)) in recs.iter().enumerate() { w.u16(3).u16(1).u16(0x409).u16(*id).u16(strs[i].len() as i64).u16(off); off += strs[i].len() as i64; }
    for s in &strs { w.bytes(s); }
    w.0
}

pub fn write_ttf(glyphs: &BTreeMap<u32, (i64, Vec<[i64; 4]>)>, family: &str) -> Vec<u8> {
    let codes: Vec<u32> = glyphs.keys().copied().filter(|c| *c < 0xffff).collect();
    let mut list: Vec<(i64, Vec<[i64; 4]>)> = vec![(4 * P, vec![])];
    list.extend(codes.iter().map(|c| glyphs[c].clone()));
    let entries: Vec<Entry> = list.iter().map(|g| glyf_entry(&g.1)).collect();
    let (mut glyf, mut loca) = (vec![], W::default());
    for e in &entries { loca.u32(glyf.len() as i64); glyf.extend(pad4(&e.data)); }
    loca.u32(glyf.len() as i64);
    let drawn: Vec<&Entry> = entries.iter().filter(|e| e.contours > 0).collect();
    let (bx0, by0, bx1, by1) = if drawn.is_empty() { (0, 0, 0, 0) } else {
        (drawn.iter().map(|e| e.x_min).min().unwrap(), drawn.iter().map(|e| e.y_min).min().unwrap(), drawn.iter().map(|e| e.x_max).max().unwrap(), drawn.iter().map(|e| e.y_max).max().unwrap())
    };
    let (asc, desc) = (LINE_UP, -LINE_DOWN);
    let (win_up, win_down) = (LINE_UP.max(by1), LINE_DOWN.max(-by0));
    let adv_max = list.iter().map(|g| g.0).max().unwrap_or(0);
    let mut head = W::default();
    head.u32(0x00010000).u32(0x00010000).u32(0).u32(0x5F0F3CF5).u16(0x000B).u16(EM).u32(0).u32(0).u32(0).u32(0)
        .i16(bx0).i16(by0).i16(bx1).i16(by1).u16(0).u16(8).i16(2).i16(1).i16(0);
    let mut hhea = W::default();
    hhea.u32(0x00010000).i16(asc).i16(desc).i16(0).u16(adv_max).i16(entries.iter().map(|e| e.x_min).min().unwrap_or(0).min(0)).i16(0).i16(bx1)
        .i16(1).i16(0).i16(0).i16(0).i16(0).i16(0).i16(0).i16(0).u16(list.len() as i64);
    let mut maxp = W::default();
    maxp.u32(0x00010000).u16(list.len() as i64).u16(entries.iter().map(|e| e.points).max().unwrap_or(0).max(0)).u16(entries.iter().map(|e| e.contours).max().unwrap_or(0).max(0))
        .u16(0).u16(0).u16(2).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0).u16(0);
    let mut hmtx = W::default();
    for (i, g) in list.iter().enumerate() { hmtx.u16(g.0).i16(entries[i].x_min); }
    let avg = js_round(list.iter().map(|g| g.0).sum::<i64>() as f64 / list.len() as f64);
    let mut os2 = W::default();
    os2.u16(4).i16(avg).u16(400).u16(5).u16(0).i16(5 * P).i16(5 * P).i16(0).i16(P).i16(5 * P).i16(5 * P).i16(0).i16(4 * P).i16(P).i16(3 * P).i16(0)
        .bytes(&[0; 10]).u32(1).u32(0).u32(0).u32(0).bytes(b"NONE")
        .u16(0x40).u16(codes.first().map(|c| *c as i64).unwrap_or(32)).u16(codes.last().map(|c| *c as i64).unwrap_or(126))
        .i16(asc).i16(desc).i16(0).u16(win_up).u16(win_down).u32(1).u32(0).i16(5 * P).i16(7 * P).u16(0).u16(32).u16(1);
    let mut post = W::default();
    post.u32(0x00030000).u32(0).i16(-P).i16(P).u32(0).u32(0).u32(0).u32(0).u32(0);
    let pairs: Vec<(i64, i64)> = codes.iter().enumerate().map(|(i, c)| (*c as i64, i as i64 + 1)).collect();
    let mut tables: BTreeMap<&str, Vec<u8>> = BTreeMap::new();
    tables.insert("OS/2", os2.0); tables.insert("cmap", cmap4(&pairs)); tables.insert("glyf", glyf); tables.insert("head", head.0);
    tables.insert("hhea", hhea.0); tables.insert("hmtx", hmtx.0); tables.insert("loca", loca.0); tables.insert("maxp", maxp.0);
    tables.insert("name", name_table(family)); tables.insert("post", post.0);
    let n = tables.len() as i64;
    let (mut sr, mut es) = (1i64, 0i64);
    while sr * 2 <= n { sr *= 2; es += 1; }
    let mut dir = W::default();
    dir.u32(0x00010000).u16(n).u16(sr * 16).u16(es).u16((n - sr) * 16);
    let mut off = 12 + n * 16;
    let mut body = vec![];
    let mut head_at = 0;
    for (t, b) in &tables {
        if *t == "head" { head_at = off as usize; }
        dir.bytes(format!("{t:<4}").as_bytes()).u32(checksum(b) as i64).u32(off).u32(b.len() as i64);
        let p = pad4(b);
        off += p.len() as i64;
        body.extend(p);
    }
    let mut font = dir.0;
    font.extend(body);
    let adj = 0xB1B0AFBAu32.wrapping_sub(checksum(&font));
    font[head_at + 8..head_at + 12].copy_from_slice(&adj.to_be_bytes());
    font
}

/// The font out of a version's jar: (ttf, number of glyphs).
pub fn build(jar: &std::path::Path, family: &str) -> anyhow::Result<(Vec<u8>, usize)> {
    let mut z = zip::ZipArchive::new(std::fs::File::open(jar)?)?;
    let mut get = |p: &str| -> Option<Vec<u8>> { let mut e = z.by_name(p).ok()?; let mut b = vec![]; std::io::Read::read_to_end(&mut e, &mut b).ok()?; Some(b) };
    let (g, _) = glyphs_from(&mut get);
    if g.is_empty() { anyhow::bail!("No font was found in the game's files"); }
    Ok((write_ttf(&g, family), g.len()))
}
