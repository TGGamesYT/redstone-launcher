//! Resource packs the launcher makes: a Totem of Undying wearing a skin
//! (backend/totem.js, every draw in its original order), and Minecraft's GUI
//! textures recoloured to the launcher's palette (backend/gui-tint.js, with
//! its masks and lists in gui-tint-data.json).

use serde_json::{json, Value};

// ── The totem ───────────────────────────────────────────────────────────────
fn js_round(v: f64) -> f64 { (v + 0.5).floor() }

#[allow(clippy::too_many_arguments)]
fn blit(dst: &mut [u8], dw: i32, dh: i32, src: &[u8], sw_: i32, sh_: i32, sx: i32, sy: i32, sw: i32, sh: i32, dx: i32, dy: i32) {
    for y in 0..sh {
        let (syy, dyy) = (sy + y, dy + y);
        if syy < 0 || syy >= sh_ || dyy < 0 || dyy >= dh { continue; }
        for x in 0..sw {
            let (sxx, dxx) = (sx + x, dx + x);
            if sxx < 0 || sxx >= sw_ || dxx < 0 || dxx >= dw { continue; }
            let si = ((syy * sw_ + sxx) * 4) as usize;
            let di = ((dyy * dw + dxx) * 4) as usize;
            let sa = src[si + 3] as f64 / 255.0;
            if sa <= 0.0 { continue; }
            if sa >= 1.0 { dst[di..di + 3].copy_from_slice(&src[si..si + 3]); dst[di + 3] = 255; continue; }
            let da = dst[di + 3] as f64 / 255.0;
            let out = sa + da * (1.0 - sa);
            for c in 0..3 { dst[di + c] = js_round((src[si + c] as f64 * sa + dst[di + c] as f64 * da * (1.0 - sa)) / if out == 0.0 { 1.0 } else { out }) as u8; }
            dst[di + 3] = js_round(out * 255.0) as u8;
        }
    }
}
fn clear(dst: &mut [u8], x: i32, y: i32) { let i = ((y * 16 + x) * 4) as usize; dst[i..i + 4].fill(0); }

/// The 16x16 totem, as RGBA, from a skin as RGBA (64x64 or 64x32).
pub fn totem_pixels(skin: &[u8], w: i32, h: i32) -> Vec<u8> {
    let mut out = vec![0u8; 16 * 16 * 4];
    let tall = h > 32;
    let draw = |o: &mut Vec<u8>, sx, sy, sw, sh, dx, dy| blit(o, 16, 16, skin, w, h, sx, sy, sw, sh, dx, dy);
    let o = &mut out;
    draw(o, 8, 8, 8, 8, 4, 1);
    clear(o, 4, 1);
    clear(o, 11, 1);
    for (sy, dy) in [(21, 9), (23, 10), (29, 11), (31, 12)] { draw(o, 20, sy, 8, 1, 4, dy); }
    draw(o, 5, 20, 3, 2, 5, 13);
    draw(o, 6, 31, 2, 1, 6, 15);
    if tall { draw(o, 20, 52, 3, 2, 8, 13); draw(o, 20, 63, 2, 1, 8, 15); } else { draw(o, 7, 20, 3, 2, 8, 13); draw(o, 7, 31, 2, 1, 8, 15); }
    for (sx, sy, dx, dy) in [(44, 20, 3, 8), (45, 20, 3, 9), (46, 20, 3, 10), (44, 21, 2, 8), (45, 21, 2, 9), (46, 21, 2, 10), (44, 31, 1, 8), (45, 31, 1, 9)] { draw(o, sx, sy, 1, 1, dx, dy); }
    blit(o, 16, 16, &[255, 0, 0, 1], 1, 1, 0, 0, 1, 1, 10, 15);
    let left: [(i32, i32, i32, i32); 8] = if tall {
        [(39, 52, 12, 8), (38, 52, 12, 9), (37, 52, 12, 10), (39, 53, 13, 8), (38, 53, 13, 9), (37, 53, 13, 10), (37, 63, 14, 8), (38, 63, 14, 9)]
    } else {
        [(44, 20, 12, 8), (45, 20, 12, 9), (46, 20, 12, 10), (44, 21, 13, 8), (45, 21, 13, 9), (46, 21, 13, 10), (46, 31, 14, 8), (45, 31, 14, 9)]
    };
    for (sx, sy, dx, dy) in left { draw(o, sx, sy, 1, 1, dx, dy); }
    draw(o, 40, 8, 8, 8, 4, 1);
    if tall {
        for (sx, sy, dx, dy) in [(44, 36, 3, 8), (45, 36, 3, 9), (46, 36, 3, 10), (44, 37, 2, 8), (45, 37, 2, 9), (46, 37, 2, 10), (44, 47, 1, 8), (45, 47, 1, 9),
            (55, 52, 12, 8), (54, 52, 12, 9), (53, 52, 12, 10), (55, 53, 13, 8), (54, 53, 13, 9), (53, 53, 13, 10), (53, 63, 14, 8), (54, 63, 14, 9)] { draw(o, sx, sy, 1, 1, dx, dy); }
        for (sy, dy) in [(37, 9), (39, 10), (45, 11), (47, 12)] { draw(o, 20, sy, 8, 1, 4, dy); }
        draw(o, 5, 36, 3, 2, 5, 13);
        draw(o, 6, 47, 2, 1, 6, 15);
        draw(o, 4, 52, 3, 2, 8, 13);
        draw(o, 4, 63, 2, 1, 8, 15);
    }
    out
}

/// The totem as a PNG, from a skin PNG.
pub fn totem_png(skin_png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory(skin_png).ok()?.to_rgba8();
    let px = totem_pixels(img.as_raw(), img.width() as i32, img.height() as i32);
    crate::model_assets::encode_png(&image::RgbaImage::from_raw(16, 16, px)?)
}

pub fn pack_mcmeta(description: &str) -> Value {
    json!({ "pack": { "description": description, "pack_format": 15, "supported_formats": { "min_inclusive": 15, "max_inclusive": 999 }, "min_format": 15, "max_format": 999 } })
}
pub const TOTEM_DESCRIPTION: &str = "§7Custom Java §cTotem of Undying§7 Pack!";
pub const TOTEM_TEXTURE_PATH: &str = "assets/minecraft/textures/item/totem_of_undying.png";

/// JSON.stringify(value, null, n): the pretty form Node writes.
pub fn js_pretty(v: &Value, indent: usize) -> String {
    let ind = vec![b' '; indent];
    let mut buf = Vec::new();
    let f = serde_json::ser::PrettyFormatter::with_indent(&ind);
    let mut ser = serde_json::Serializer::with_formatter(&mut buf, f);
    serde::Serialize::serialize(v, &mut ser).ok();
    String::from_utf8(buf).unwrap_or_default()
}

// ── The GUI colour pack ─────────────────────────────────────────────────────
const DATA: &str = include_str!("../../../backend/gui-tint-data.json");
pub const GUI: &str = "assets/minecraft/textures/gui/";
const REF: f64 = 198.0;
fn data() -> &'static Value { static D: std::sync::OnceLock<Value> = std::sync::OnceLock::new(); D.get_or_init(|| serde_json::from_str(DATA).unwrap_or(Value::Null)) }
pub fn texture_count() -> usize { data()["textures"].as_array().map(|a| a.len()).unwrap_or(0) }

fn rgb(hex: &str) -> [f64; 3] {
    let t = hex.trim();
    let h = t.strip_prefix('#').unwrap_or(t);
    let v = if h.len() == 6 && h.chars().all(|c| c.is_ascii_hexdigit()) { h } else { "c6c6c6" };
    [0, 2, 4].map(|i| u8::from_str_radix(&v[i..i + 2], 16).unwrap_or(0) as f64)
}
fn mix(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] { [0, 1, 2].map(|q| a[q] + (b[q] - a[q]) * t) }
fn to_hex(c: [f64; 3]) -> String { format!("#{}", c.iter().map(|v| format!("{:02x}", js_round(v.clamp(0.0, 255.0)) as u8)).collect::<String>()) }

pub struct Palette { pub ramp: Vec<(f64, [f64; 3])>, pub hex: (String, String, String) }

/// The launcher's colours as its pages are painted with them; `secondary`
/// alone is enough, the rest are worked out from it as the launcher does.
pub fn launcher_palette(base: Option<&str>, secondary: Option<&str>, third: Option<&str>) -> Palette {
    let sec = rgb(secondary.filter(|s| !s.is_empty()).unwrap_or("#ff4d4d"));
    let bas = match base.filter(|s| !s.is_empty()) { Some(b) => rgb(b), None => mix([0.0; 3], sec, 0.7) };
    let thi = match third.filter(|s| !s.is_empty()) { Some(t) => rgb(t), None => mix(bas, sec, 0.5) };
    let (black, white) = ([0.0; 3], [255.0; 3]);
    let ramp = vec![(0.0, mix(black, sec, 0.12)), (55.0, mix(black, sec, 0.3)), (85.0, mix(black, sec, 0.4)), (139.0, mix(black, sec, 0.5)), (198.0, thi), (255.0, mix(thi, white, 0.45))]
        .into_iter().map(|(l, c)| (l, c.map(js_round))).collect();
    Palette { ramp, hex: (to_hex(bas), to_hex(sec), to_hex(thi)) }
}
fn on_ramp(ramp: &[(f64, [f64; 3])], l: f64) -> [f64; 3] {
    if l <= ramp[0].0 { return ramp[0].1; }
    for i in 1..ramp.len() {
        if l <= ramp[i].0 { let ((l0, c0), (l1, c1)) = (ramp[i - 1], ramp[i]); return mix(c0, c1, (l - l0) / (l1 - l0)); }
    }
    ramp[ramp.len() - 1].1
}
fn palette_rgba(data: &mut [u8], ramp: &[(f64, [f64; 3])], keep: Option<&[u8]>) {
    for i in 0..data.len() / 4 {
        let o = i * 4;
        if data[o + 3] == 0 || keep.map(|k| k[i] == 1).unwrap_or(false) { continue; }
        let c = on_ramp(ramp, (data[o] as f64 + data[o + 1] as f64 + data[o + 2] as f64) / 3.0);
        for q in 0..3 { data[o + q] = js_round(c[q]).clamp(0.0, 255.0) as u8; }
    }
}
fn tint_rgba(data: &mut [u8], w: usize, h: usize, colors: &[[f64; 3]], keep: Option<&[u8]>) {
    let (mut x0, mut y0, mut x1, mut y1) = (w as i64, h as i64, -1i64, -1i64);
    for i in 0..w * h { if data[i * 4 + 3] != 0 { let (x, y) = ((i % w) as i64, (i / w) as i64); x0 = x0.min(x); x1 = x1.max(x); y0 = y0.min(y); y1 = y1.max(y); } }
    if x1 < 0 { return; }
    let _ = (x0, x1);
    let at = |u: f64| -> [f64; 3] {
        if colors.len() == 1 { return colors[0]; }
        let sc = u * (colors.len() - 1) as f64;
        let j = (sc as usize).min(colors.len() - 2);
        let f = sc - j as f64;
        mix(colors[j], colors[j + 1], f)
    };
    for i in 0..w * h {
        let o = i * 4;
        let a = data[o + 3];
        if a == 0 || keep.map(|k| k[i] == 1).unwrap_or(false) { continue; }
        let y = (i / w) as i64;
        let u = (y - y0) as f64 / ((y1 - y0).max(1)) as f64;
        let c = at(u.clamp(0.0, 1.0));
        let mm = (data[o] as f64 + data[o + 1] as f64 + data[o + 2] as f64) / 3.0;
        for q in 0..3 { data[o + q] = js_round(mm * c[q] / REF).clamp(0.0, 255.0) as u8; }
        data[o + 3] = js_round(a as f64) as u8;
    }
}
fn unmask(rle: &Value, n: usize) -> Option<Vec<u8>> {
    let a = rle.as_array()?;
    let mut m = vec![0u8; n];
    let mut p = 0usize;
    let mut i = 0;
    while i + 1 < a.len() {
        let (v, len) = (a[i].as_u64().unwrap_or(0) as u8, a[i + 1].as_u64().unwrap_or(0) as usize);
        let end = (p + len).min(n);
        if p < end { m[p..end].fill(v); }
        p += len;
        i += 2;
    }
    (p == n).then_some(m)
}

/// One texture recoloured as the pack recolours it.
pub fn tint_one(buf: &[u8], key: &str, palette: &Palette) -> Option<Vec<u8>> {
    let mut img = image::load_from_memory(buf).ok()?.to_rgba8();
    let (w, h) = (img.width() as usize, img.height() as usize);
    let keep = unmask(&data()["masks"][key], w * h);
    match data()["ownColour"][key].as_str() {
        Some(c) => tint_rgba(&mut img, w, h, &[rgb(c)], keep.as_deref()),
        None => palette_rgba(&mut img, &palette.ramp, keep.as_deref()),
    }
    crate::model_assets::encode_png(&img)
}

/// The inventory as the pack would draw it, cut to the part that is drawn.
pub fn preview_png(inventory: &[u8], palette: &Palette) -> Option<Vec<u8>> {
    let png = tint_one(inventory, "container/inventory.png", palette)?;
    let img = image::load_from_memory(&png).ok()?.to_rgba8();
    if img.width() < 176 || img.height() < 166 { return Some(png); }
    crate::model_assets::encode_png(&image::imageops::crop_imm(&img, 0, 0, 176, 166).to_image())
}

/// The textures to recolour (with their .mcmeta), in the order the pack lists them.
pub fn gui_textures() -> Vec<String> {
    let skip: Vec<&str> = data()["skip"].as_array().map(|a| a.iter().filter_map(|v| v.as_str()).collect()).unwrap_or_default();
    data()["textures"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).filter(|k| !skip.contains(k)).map(String::from).collect()
}

/// A zip with the given files, compressed as AdmZip does.
pub fn zip(files: &[(String, Vec<u8>)]) -> anyhow::Result<Vec<u8>> {
    let mut w = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let opt = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, data) in files { w.start_file(name.as_str(), opt)?; std::io::Write::write_all(&mut w, data)?; }
    Ok(w.finish()?.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn palette_follows_the_secondary_colour() {
        let p = launcher_palette(None, Some("#ff4d4d"), None);
        assert_eq!(p.hex.1, "#ff4d4d");
        assert_eq!(p.ramp[3].1, [128.0, 39.0, 39.0]);
        assert!(texture_count() > 50);
    }
}
