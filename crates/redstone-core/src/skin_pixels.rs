//! Skin textures by their pixels: converting between the wide and slim arm
//! models, telling which model a skin is, and screening browsed skins for a
//! swastika or a nude body. Ported as they are from backend/skin-model.js and
//! backend/skinFilter.js, where the reasoning behind each number is written
//! down; the same answers come out (see the tests).

const fn idx(w: usize, x: usize, y: usize) -> usize { (y * w + x) * 4 }

// ── Wide <-> slim ──

fn arm_faces(u: usize, v: usize, w: usize) -> [(&'static str, [usize; 4]); 6] {
    [("top", [u + 4, v, w, 4]), ("bottom", [u + 4 + w, v, w, 4]), ("right", [u, v + 4, 4, 12]),
     ("front", [u + 4, v + 4, w, 12]), ("left", [u + 4 + w, v + 4, 4, 12]), ("back", [u + 8 + w, v + 4, w, 12])]
}
fn face(f: &[(&'static str, [usize; 4]); 6], name: &str) -> [usize; 4] { f.iter().find(|x| x.0 == name).unwrap().1 }

const ARMS: [(usize, usize, bool); 4] = [(40, 16, true), (40, 32, true), (32, 48, false), (48, 48, false)];

/// Which end of a narrowing face is dropped (true: its first column).
fn drops_first(right: bool, f: &str) -> bool {
    match (right, f) {
        (true, "top") | (true, "front") | (true, "bottom") => true,
        (true, _) => false,
        (false, "bottom") | (false, "back") => true,
        (false, _) => false,
    }
}

/// RGBA of a 64x64 skin converted to `to` ("slim" or "classic"); None for a
/// 64x32 skin, which has no slim form.
pub fn convert(data: &[u8], width: usize, height: usize, to: &str) -> Option<Vec<u8>> {
    if width != 64 || height < 64 { return None; }
    let slim = to == "slim";
    let mut out = data.to_vec();
    for (u, v, right) in ARMS {
        let wide = arm_faces(u, v, 4);
        let narrow = arm_faces(u, v, 3);
        let (from, to_) = if slim { (&wide, &narrow) } else { (&narrow, &wide) };
        // Every source column is read first: the faces move past each other.
        let mut held: Vec<(&str, Vec<Vec<u8>>)> = vec![];
        for name in ["top", "bottom", "right", "front", "left", "back"] {
            let [sx, sy, fw, fh] = face(from, name);
            let cols = (0..fw).map(|i| (0..fh).flat_map(|y| { let o = idx(width, sx + i, sy + y); data[o..o + 4].to_vec() }).collect()).collect();
            held.push((name, cols));
        }
        let col = |name: &str, i: usize| -> Vec<u8> { held.iter().find(|h| h.0 == name).unwrap().1[i].clone() };
        let put = |out: &mut Vec<u8>, c: &[u8], dx: usize, dy: usize, fh: usize| {
            for y in 0..fh { let o = idx(width, dx, dy + y); out[o..o + 4].copy_from_slice(&c[y * 4..y * 4 + 4]); }
        };
        if slim {
            let clear = |out: &mut Vec<u8>, x: usize, y: usize, rw: usize, rh: usize| {
                for j in 0..rh { for i in 0..rw { let o = idx(width, x + i, y + j); out[o..o + 4].fill(0); } }
            };
            clear(&mut out, u + 10, v, 2, 4);
            clear(&mut out, u + 14, v + 4, 2, 12);
        }
        for name in ["right", "left"] {
            let [_, _, fw, fh] = face(from, name);
            let [dx, dy, _, _] = face(to_, name);
            for i in 0..fw { put(&mut out, &col(name, i), dx + i, dy, fh); }
        }
        for name in ["top", "bottom", "front", "back"] {
            let [_, _, sw, fh] = face(from, name);
            let [dx, dy, dw, _] = face(to_, name);
            let first = drops_first(right, name);
            if slim {
                let skip = if first { 0 } else { sw - 1 };
                let mut k = 0;
                for i in 0..sw { if i == skip { continue; } put(&mut out, &col(name, i), dx + k, dy, fh); k += 1; }
            } else {
                for i in 0..dw {
                    let si = if first { i.saturating_sub(1) } else { i.min(sw - 1) };
                    put(&mut out, &col(name, si), dx + i, dy, fh);
                }
            }
        }
    }
    Some(out)
}

/// A slim skin leaves the last column of the right arm's back face empty.
pub fn slim_from_pixels(data: &[u8], w: usize, h: usize) -> bool {
    if w < 64 || h < 64 { return false; }
    let transparent = (20..32).filter(|&y| data[idx(w, 55, y) + 3] < 8).count();
    transparent as f64 / 12.0 > 0.75
}

/// A PNG decoded to RGBA, with its size.
pub fn decode(png: &[u8]) -> Option<(Vec<u8>, usize, usize)> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    let (w, h) = img.dimensions();
    Some((img.into_raw(), w as usize, h as usize))
}

pub fn encode(rgba: Vec<u8>, w: usize, h: usize) -> Option<Vec<u8>> {
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)?;
    let mut out = std::io::Cursor::new(vec![]);
    img.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

// ── Screening ──

/// JavaScript's Math.round: halves go up, so -0.5 is 0.
fn js_round(x: f64) -> i64 { (x + 0.5).floor() as i64 }

fn draw_line(g: &mut [Vec<u8>], x0: f64, y0: f64, x1: f64, y1: f64) {
    let n = g.len() as i64;
    let steps = ((x1 - x0).abs().max((y1 - y0).abs()) * 2.0 + 1.0) as f64;
    let mut i = 0.0;
    while i <= steps {
        let t = i / steps;
        let (x, y) = (js_round(x0 + (x1 - x0) * t), js_round(y0 + (y1 - y0) * t));
        if x >= 0 && y >= 0 && x < n && y < n { g[y as usize][x as usize] = 1; }
        i += 1.0;
    }
}

fn raster_swastika(size: usize, angle: f64, mirror: bool) -> Vec<Vec<u8>> {
    let mut g = vec![vec![0u8; size]; size];
    let c = (size as f64 - 1.0) / 2.0;
    let bend = (js_round(size as f64 * 0.42)).max(2) as f64;
    for k in 0..4 {
        let a = angle + k as f64 * std::f64::consts::PI / 2.0;
        let (tx, ty) = (c + a.cos() * c, c + a.sin() * c);
        draw_line(&mut g, c, c, tx, ty);
        let b = a + if mirror { -std::f64::consts::PI / 2.0 } else { std::f64::consts::PI / 2.0 };
        draw_line(&mut g, tx, ty, tx + b.cos() * bend, ty + b.sin() * bend);
    }
    g
}

pub struct Template { pub n: usize, pub on: Vec<usize>, pub off: Vec<usize> }

pub static TEMPLATES: once_cell::sync::Lazy<Vec<Template>> = once_cell::sync::Lazy::new(|| {
    let d = std::f64::consts::PI / 180.0;
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for size in [5usize, 7, 9, 11, 13] {
        let angles: &[f64] = if size >= 9 { &[0.0, 30.0, 45.0, 60.0] } else { &[0.0, 30.0, 45.0] };
        for &angle in angles {
            for mirror in [false, true] {
                let g = raster_swastika(size, angle * d, mirror);
                let key = format!("{size}:{}", g.iter().map(|r| r.iter().map(|c| c.to_string()).collect::<String>()).collect::<String>());
                if !seen.insert(key) { continue; }
                let (mut on, mut off) = (vec![], vec![]);
                for y in 0..size { for x in 0..size { if g[y][x] == 1 { on.push(y * size + x) } else { off.push(y * size + x) } } }
                if on.len() >= 12 { out.push(Template { n: size, on, off }); }
            }
        }
    }
    out
});

fn mask_has_swastika(mask: &[u8], w: usize, h: usize) -> bool {
    let ww = w + 1;
    let mut sat = vec![0i32; (w + 1) * (h + 1)];
    for y in 0..h {
        let mut row = 0;
        for x in 0..w { row += mask[y * w + x] as i32; sat[(y + 1) * ww + x + 1] = sat[y * ww + x + 1] + row; }
    }
    let boxed = |x: usize, y: usize, n: usize| sat[(y + n) * ww + x + n] - sat[y * ww + x + n] - sat[(y + n) * ww + x] + sat[y * ww + x];
    let mut total = boxed(0, 0, w.min(h));
    if total == 0 { total = mask.iter().map(|&b| b as i32).sum(); }
    if total < 12 { return false; }
    for t in TEMPLATES.iter() {
        let n = t.n;
        if n > w || n > h { continue; }
        let need = t.on.len() as f64;
        let lo = (need * 0.90).ceil() as i32;
        let off_max = (t.off.len() as f64 * 0.25).floor() as i32;
        let hi = t.on.len() as i32 + off_max;
        for y in 0..=(h - n) {
            for x in 0..=(w - n) {
                let count = boxed(x, y, n);
                if count < lo || count > hi { continue; }
                let on_hit: i32 = t.on.iter().map(|&i| mask[(y + i / n) * w + x + i % n] as i32).sum();
                if on_hit < lo { continue; }
                let mut off_hit = 0;
                for &i in &t.off {
                    off_hit += mask[(y + i / n) * w + x + i % n] as i32;
                    if off_hit > off_max { break; }
                }
                if off_hit <= off_max { return true; }
            }
        }
    }
    false
}

fn color_key(r: u8, g: u8, b: u8) -> u32 { ((r as u32 >> 3) << 10) | ((g as u32 >> 3) << 5) | (b as u32 >> 3) }

pub fn has_hate_symbol(rgba: &[u8], w: usize, h: usize) -> bool {
    let mut counts: Vec<(u32, usize)> = vec![];
    let mut at: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for i in 0..w * h {
        let p = i * 4;
        if rgba[p + 3] < 128 { continue; }
        let k = color_key(rgba[p], rgba[p + 1], rgba[p + 2]);
        match at.get(&k) { Some(&j) => counts[j].1 += 1, None => { at.insert(k, counts.len()); counts.push((k, 1)); } }
    }
    for (key, n) in counts {
        if n < 12 || n as f64 > (w * h) as f64 * 0.5 { continue; }
        let mask: Vec<u8> = (0..w * h).map(|i| { let p = i * 4; (rgba[p + 3] >= 128 && color_key(rgba[p], rgba[p + 1], rgba[p + 2]) == key) as u8 }).collect();
        if mask_has_swastika(&mask, w, h) { return true; }
    }
    false
}

type Rect = (usize, usize, usize, usize);
fn region(rgba: &[u8], w: usize, (rx, ry, rw, rh): Rect) -> (usize, usize, Option<[f64; 3]>) {
    let (mut n, mut opaque, mut s) = (0, 0, [0f64; 3]);
    for y in ry..ry + rh { for x in rx..rx + rw {
        let p = idx(w, x, y);
        n += 1;
        if rgba[p + 3] < 128 { continue; }
        opaque += 1;
        for c in 0..3 { s[c] += rgba[p + c] as f64; }
    } }
    (n, opaque, if opaque > 0 { Some(s.map(|v| v / opaque as f64)) } else { None })
}
fn fraction_near(rgba: &[u8], w: usize, (rx, ry, rw, rh): Rect, tone: [f64; 3], tol: f64) -> f64 {
    let (mut hit, mut n) = (0, 0);
    for y in ry..ry + rh { for x in rx..rx + rw {
        let p = idx(w, x, y);
        if rgba[p + 3] < 128 { continue; }
        n += 1;
        let d: f64 = (0..3).map(|c| (rgba[p + c] as f64 - tone[c]).abs()).sum();
        if d <= tol { hit += 1; }
    } }
    if n > 0 { hit as f64 / n as f64 } else { 0.0 }
}

pub fn is_nude(rgba: &[u8], w: usize, h: usize) -> bool {
    if w < 64 || h < 32 { return false; }
    let Some(face) = region(rgba, w, (8, 8, 8, 3)).2 else { return false };
    let jacket = region(rgba, w, (20, 36, 8, 12));
    if jacket.1 as f64 > jacket.0 as f64 * 0.5 { return false; }
    if h >= 64 {
        let (a, b) = (region(rgba, w, (4, 36, 4, 7)), region(rgba, w, (4, 52, 4, 7)));
        if a.1 as f64 > a.0 as f64 * 0.5 || b.1 as f64 > b.0 as f64 * 0.5 { return false; }
    }
    if fraction_near(rgba, w, (20, 20, 8, 12), face, 60.0) < 0.85 { return false; }
    let legs = if h >= 64 { fraction_near(rgba, w, (4, 20, 4, 7), face, 60.0).max(fraction_near(rgba, w, (20, 52, 4, 7), face, 60.0)) }
        else { fraction_near(rgba, w, (4, 20, 4, 7), face, 60.0) };
    legs >= 0.85
}

/// None when the skin is fine, or "hate-symbol" / "nudity".
pub fn screen(rgba: &[u8], w: usize, h: usize) -> Option<&'static str> {
    if rgba.len() < w * h * 4 { return None; }
    if has_hate_symbol(rgba, w, h) { return Some("hate-symbol"); }
    if is_nude(rgba, w, h) { return Some("nudity"); }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha1::{Digest, Sha1};

    #[test]
    fn templates_match_the_js() {
        // node: SWASTIKA_TEMPLATES.map(x => x.n + ":" + x.on.join(".")).join("|"), sha1
        let s = TEMPLATES.iter().map(|t| format!("{}:{}", t.n, t.on.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("."))).collect::<Vec<_>>().join("|");
        assert_eq!(TEMPLATES.len(), 34);
        assert_eq!(hex::encode(Sha1::digest(s.as_bytes())), "feeaa1404db762a003e0c4a659110c31bab4dfbb");
    }

    #[test]
    fn finds_a_drawn_symbol() {
        let (w, h) = (64usize, 64usize);
        let mut rgba = vec![0u8; w * h * 4];
        let t = &TEMPLATES[TEMPLATES.len() - 1];
        for &i in &t.on { let p = idx(w, 30 + i % t.n, 30 + i / t.n); rgba[p..p + 4].copy_from_slice(&[200, 0, 0, 255]); }
        assert!(has_hate_symbol(&rgba, w, h));
        let blank = vec![0u8; w * h * 4];
        assert!(!has_hate_symbol(&blank, w, h));
    }

    #[test]
    fn slim_round_trip() {
        let (w, h) = (64usize, 64usize);
        let mut rgba = vec![0u8; w * h * 4];
        for (i, b) in rgba.iter_mut().enumerate() { *b = if i % 4 == 3 { 255 } else { (i * 7 % 251) as u8 }; }
        assert!(!slim_from_pixels(&rgba, w, h));
        let slim = convert(&rgba, w, h, "slim").unwrap();
        assert!(slim_from_pixels(&slim, w, h));
        let back = convert(&slim, w, h, "classic").unwrap();
        assert_eq!(convert(&back, w, h, "slim").unwrap(), slim);
        // The same input through backend/skin-model.js, hashed with node.
        assert_eq!(hex::encode(Sha1::digest(&slim)), "95fa391eafb00220f23e214992cdea7b15799b82");
        assert_eq!(hex::encode(Sha1::digest(&back)), "387f0028b89adaa9aa2309bedb90931dfd448289");
    }
}
