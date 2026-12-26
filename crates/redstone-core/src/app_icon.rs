//! The launcher's icon, built from its three layers: the rounded backing
//! (the theme's base colour, a gradient, or the very picture or block the
//! launcher's background is made of), the gem (the theme's second colour)
//! and the cog (left grey). A layer is recoloured keeping each pixel's own
//! light and shade, measured in Oklab against the colour it was drawn for.
//! backend/app-icon.js, with the picture work main.js did around it.

use image::{imageops::FilterType, RgbaImage};
use serde_json::Value;

pub const WHOLE: &[u8] = include_bytes!("../../../frontend/assets/icon/redstone_logo.png");
pub const BACKGROUND: &[u8] = include_bytes!("../../../frontend/assets/icon/redstone_logo_background.png");
pub const GEM: &[u8] = include_bytes!("../../../frontend/assets/icon/redstone_logo_gem.png");
pub const COG: &[u8] = include_bytes!("../../../frontend/assets/icon/redstone_logo_cog.png");

// ── colour ──
pub fn rgb_to_hsl(r: u8, g: u8, b: u8) -> [f64; 3] {
    let (r, g, b) = (r as f64 / 255.0, g as f64 / 255.0, b as f64 / 255.0);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let l = (max + min) / 2.0;
    if max == min { return [0.0, 0.0, l]; }
    let d = max - min;
    let s = if l > 0.5 { d / (2.0 - max - min) } else { d / (max + min) };
    let h = if max == r { (g - b) / d + if g < b { 6.0 } else { 0.0 } } else if max == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    [h * 60.0, s, l]
}
fn js_round(v: f64) -> f64 { (v + 0.5).floor() }
pub fn hsl_to_rgb(h: f64, s: f64, l: f64) -> [u8; 3] {
    let h = (((h % 360.0) + 360.0) % 360.0) / 360.0;
    if s == 0.0 { let v = js_round(l * 255.0) as u8; return [v, v, v]; }
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let hue = |mut t: f64| {
        if t < 0.0 { t += 1.0; }
        if t > 1.0 { t -= 1.0; }
        if t < 1.0 / 6.0 { p + (q - p) * 6.0 * t } else if t < 0.5 { q } else if t < 2.0 / 3.0 { p + (q - p) * (2.0 / 3.0 - t) * 6.0 } else { p }
    };
    [hue(h + 1.0 / 3.0), hue(h), hue(h - 1.0 / 3.0)].map(|v| js_round(v * 255.0).clamp(0.0, 255.0) as u8)
}
fn clamp01(v: f64) -> f64 { v.clamp(0.0, 1.0) }

pub fn hex_to_rgb(hex: &str) -> [u8; 3] {
    let s = hex.replace('#', "");
    let s = s.trim();
    let full: String = if s.chars().count() == 3 { s.chars().flat_map(|c| [c, c]).collect() } else { s.to_string() };
    if full.len() < 6 { return [0, 0, 0]; }
    // parseInt reads as far as it can.
    let digits: String = full.chars().take(6).take_while(|c| c.is_ascii_hexdigit()).collect();
    let Ok(n) = u32::from_str_radix(&digits, 16) else { return [0, 0, 0] };
    [((n >> 16) & 255) as u8, ((n >> 8) & 255) as u8, (n & 255) as u8]
}

fn srgb_to_linear(c: f64) -> f64 { if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) } }
fn linear_to_srgb(c: f64) -> f64 { if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 } }

pub fn rgb_to_oklch(r: u8, g: u8, b: u8) -> [f64; 3] {
    let (lr, lg, lb) = (srgb_to_linear(r as f64 / 255.0), srgb_to_linear(g as f64 / 255.0), srgb_to_linear(b as f64 / 255.0));
    let l = (0.4122214708 * lr + 0.5363325363 * lg + 0.0514459929 * lb).cbrt();
    let m = (0.2119034982 * lr + 0.6806995451 * lg + 0.1073969566 * lb).cbrt();
    let s = (0.0883024619 * lr + 0.2817188376 * lg + 0.6299787005 * lb).cbrt();
    let ll = 0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s;
    let a = 1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s;
    let bb = 0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s;
    let c = a.hypot(bb);
    let h = if c < 1e-7 { 0.0 } else { (bb.atan2(a) * 180.0 / std::f64::consts::PI + 360.0) % 360.0 };
    [ll, c, h]
}
fn oklch_raw(l: f64, c: f64, h: f64) -> [f64; 3] {
    let rad = h * std::f64::consts::PI / 180.0;
    let (a, b) = (c * rad.cos(), c * rad.sin());
    let l_ = (l + 0.3963377774 * a + 0.2158037573 * b).powi(3);
    let m_ = (l - 0.1055613458 * a - 0.0638541728 * b).powi(3);
    let s_ = (l - 0.0894841775 * a - 1.2914855480 * b).powi(3);
    [
        linear_to_srgb(4.0767416621 * l_ - 3.3077115913 * m_ + 0.2309699292 * s_),
        linear_to_srgb(-1.2684380046 * l_ + 2.6097574011 * m_ - 0.3413193965 * s_),
        linear_to_srgb(-0.0041960863 * l_ - 0.7034186147 * m_ + 1.7076147010 * s_),
    ]
}
/// Oklch back to RGB, lowering the chroma (not clipping channels) until it fits.
pub fn oklch_to_rgb(l: f64, c: f64, h: f64) -> [u8; 3] {
    let fits = |rgb: &[f64; 3]| rgb.iter().all(|v| *v >= -0.0001 && *v <= 1.0001);
    let mut rgb = oklch_raw(l, c, h);
    if !fits(&rgb) {
        let (mut lo, mut hi) = (0.0, c);
        for _ in 0..14 { let mid = (lo + hi) / 2.0; if fits(&oklch_raw(l, mid, h)) { lo = mid; } else { hi = mid; } }
        rgb = oklch_raw(l, lo, h);
    }
    rgb.map(|v| { let x = js_round(v * 255.0); if x.is_nan() { 0 } else { x.clamp(0.0, 255.0) as u8 } })
}
pub fn oklch_of(hex: &str) -> [f64; 3] { let [r, g, b] = hex_to_rgb(hex); rgb_to_oklch(r, g, b) }

// ── fills ──
#[derive(Clone)]
pub enum Fill { Color { hex: String, as_is: bool }, Gradient { colors: Vec<String>, angle: f64, as_is: bool }, Texture { png: Vec<u8>, pixelated: bool } }

impl Fill {
    fn as_is(&self) -> bool { match self { Fill::Color { as_is, .. } | Fill::Gradient { as_is, .. } => *as_is, _ => false } }
    pub fn color(hex: &str) -> Fill { Fill::Color { hex: hex.into(), as_is: false } }
    /// A gradient of one colour is a colour, and of none is nothing.
    pub fn gradient(colors: &[Value], angle: &Value, as_is: bool) -> Option<Fill> {
        let colors: Vec<String> = colors.iter().filter(|c| crate::model_assets::truthy(c)).map(crate::model_assets::st).collect();
        match colors.len() {
            0 => None,
            1 => Some(Fill::Color { hex: colors[0].clone(), as_is }),
            _ => Some(Fill::Gradient { colors, angle: angle.as_f64().filter(|a| a.is_finite()).unwrap_or(180.0), as_is }),
        }
    }
}

fn gradient_t(x: f64, y: f64, w: f64, h: f64, angle: f64) -> f64 {
    let rad = angle * std::f64::consts::PI / 180.0;
    let (dx, dy) = (rad.sin(), -rad.cos());
    let len = (w * dx).abs() + (h * dy).abs();
    clamp01(((x - w / 2.0) * dx + (y - h / 2.0) * dy) / if len == 0.0 { 1.0 } else { len } + 0.5)
}
fn gradient_at(t: f64, stops: &[[u8; 3]]) -> [u8; 3] {
    let span = 1.0 / (stops.len() - 1) as f64;
    let i = ((t / span).floor() as usize).min(stops.len() - 2);
    let f = (t - i as f64 * span) / span;
    let (a, b) = (stops[i], stops[i + 1]);
    [0, 1, 2].map(|k| js_round(a[k] as f64 + (b[k] as f64 - a[k] as f64) * f) as u8)
}

// ── resizing the way sharp does: alpha premultiplied ──
fn premul(img: &RgbaImage) -> image::Rgba32FImage {
    image::Rgba32FImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y);
        // 0..1, which is the range the resampler keeps floats in.
        let a = p[3] as f32 / 255.0;
        image::Rgba([p[0] as f32 / 255.0 * a, p[1] as f32 / 255.0 * a, p[2] as f32 / 255.0 * a, a])
    })
}
fn unpremul(img: &image::Rgba32FImage) -> RgbaImage {
    RgbaImage::from_fn(img.width(), img.height(), |x, y| {
        let p = img.get_pixel(x, y);
        let a = p[3].clamp(0.0, 1.0);
        let k = if a > 0.0 { 255.0 / a } else { 0.0 };
        let c = |v: f32| (v * k).round().clamp(0.0, 255.0) as u8;
        image::Rgba([c(p[0]), c(p[1]), c(p[2]), (a * 255.0).round() as u8])
    })
}
pub fn resize(img: &RgbaImage, w: u32, h: u32, filter: FilterType) -> RgbaImage {
    if img.width() == w && img.height() == h { return img.clone(); }
    if filter == FilterType::Nearest { return image::imageops::resize(img, w, h, filter); }
    unpremul(&image::imageops::resize(&premul(img), w, h, filter))
}
/// sharp's `fit`: cover (fill and crop the middle), contain (fit and pad
/// with transparency), fill (stretch).
pub fn fit(img: &RgbaImage, w: u32, h: u32, how: &str, filter: FilterType) -> RgbaImage {
    let (iw, ih) = (img.width().max(1) as f64, img.height().max(1) as f64);
    match how {
        "fill" => resize(img, w, h, filter),
        "contain" => {
            let k = (w as f64 / iw).min(h as f64 / ih);
            let (nw, nh) = (((iw * k).round() as u32).max(1), ((ih * k).round() as u32).max(1));
            let small = resize(img, nw, nh, filter);
            let mut out = RgbaImage::new(w, h);
            image::imageops::replace(&mut out, &small, ((w - nw.min(w)) / 2) as i64, ((h - nh.min(h)) / 2) as i64);
            out
        }
        _ => {
            let k = (w as f64 / iw).max(h as f64 / ih);
            let (nw, nh) = (((iw * k).round() as u32).max(w), ((ih * k).round() as u32).max(h));
            let big = resize(img, nw, nh, filter);
            image::imageops::crop_imm(&big, (nw - w) / 2, (nh - h) / 2, w, h).to_image()
        }
    }
}
pub fn decode(png: &[u8]) -> Option<RgbaImage> { image::load_from_memory(png).ok().map(|i| i.to_rgba8()) }
pub fn encode(img: &RgbaImage) -> Vec<u8> { crate::model_assets::encode_png(img).unwrap_or_default() }

fn fill_pixels(fill: &Fill, size: u32) -> RgbaImage {
    match fill {
        Fill::Color { hex, .. } => { let [r, g, b] = hex_to_rgb(hex); RgbaImage::from_pixel(size, size, image::Rgba([r, g, b, 255])) }
        Fill::Gradient { colors, angle, .. } => {
            let stops: Vec<[u8; 3]> = colors.iter().map(|c| hex_to_rgb(c)).collect();
            RgbaImage::from_fn(size, size, |x, y| { let [r, g, b] = gradient_at(gradient_t(x as f64, y as f64, size as f64, size as f64, *angle), &stops); image::Rgba([r, g, b, 255]) })
        }
        Fill::Texture { png, pixelated } => match decode(png) {
            Some(img) => fit(&img, size, size, "cover", if *pixelated { FilterType::Nearest } else { FilterType::Lanczos3 }),
            None => RgbaImage::new(size, size),
        },
    }
}

/// One layer recoloured to `fill`, keeping its own light and shade.
pub fn shade_layer(layer: &[u8], fill: Option<&Fill>, size: u32, anchor: Option<&str>) -> RgbaImage {
    let base = decode(layer).map(|i| fit(&i, size, size, "contain", FilterType::Lanczos3)).unwrap_or_else(|| RgbaImage::new(size, size));
    let Some(want) = fill else { return base };
    let (mut sum, mut n) = (0.0, 0.0);
    for p in base.pixels() { if p[3] < 8 { continue; } sum += rgb_to_hsl(p[0], p[1], p[2])[2]; n += 1.0; }
    let mean = if n > 0.0 { sum / n } else { 0.5 };
    let anchor = anchor.filter(|_| !want.as_is()).map(oklch_of);
    let px = fill_pixels(want, size);
    let mut out = base;
    if let Fill::Texture { .. } = want {
        for (o, f) in out.pixels_mut().zip(px.pixels()) {
            if o[3] < 8 { continue; }
            o[0] = f[0]; o[1] = f[1]; o[2] = f[2];
            o[3] = js_round(o[3] as f64 * (f[3] as f64 / 255.0)) as u8;
        }
        return out;
    }
    for (o, f) in out.pixels_mut().zip(px.pixels()) {
        if o[3] < 8 { continue; }
        let rgb = if let Some(a) = anchor {
            let [fl, fc, fh] = rgb_to_oklch(f[0], f[1], f[2]);
            let (dl, dc, dh) = (fl - a[0], fc - a[1], fh - a[2]);
            if dl.abs() < 1e-6 && dc.abs() < 1e-6 && dh.abs() < 1e-6 { continue; }
            let [l, c, _] = rgb_to_oklch(o[0], o[1], o[2]);
            oklch_to_rgb((l + dl).clamp(0.0, 1.0), (c + dc).max(0.0), fh)
        } else {
            let l = rgb_to_hsl(o[0], o[1], o[2])[2];
            let [fh, fs, fl] = rgb_to_hsl(f[0], f[1], f[2]);
            hsl_to_rgb(fh, fs, clamp01(fl + (l - mean)))
        };
        o[0] = rgb[0]; o[1] = rgb[1]; o[2] = rgb[2];
    }
    out
}

/// One RGBA picture laid over another, in place.
pub fn over(under: &mut RgbaImage, above: &RgbaImage) {
    for (u, a) in under.pixels_mut().zip(above.pixels()) {
        let aa = a[3] as f64 / 255.0;
        if aa <= 0.0 { continue; }
        if aa >= 1.0 { *u = image::Rgba([a[0], a[1], a[2], 255]); continue; }
        let b = u[3] as f64 / 255.0;
        let out_a = aa + b * (1.0 - aa);
        for k in 0..3 { u[k] = js_round((a[k] as f64 * aa + u[k] as f64 * b * (1.0 - aa)) / if out_a == 0.0 { 1.0 } else { out_a }) as u8; }
        u[3] = js_round(out_a * 255.0) as u8;
    }
}

pub struct Fills { pub background: Option<Fill>, pub gem: Option<Fill> }

/// The whole icon: the backing, then the gem, then the cog over both.
pub fn build_icon(parts: bool, fills: &Fills, size: u32, anchors: (&str, &str)) -> Vec<u8> {
    let mut bg = shade_layer(BACKGROUND, fills.background.as_ref(), size, Some(anchors.0));
    if parts {
        over(&mut bg, &shade_layer(GEM, fills.gem.as_ref(), size, Some(anchors.1)));
        over(&mut bg, &shade_layer(COG, None, size, None));
    }
    encode(&bg)
}

/// The logo as drawn, at icon size.
pub fn plain(size: u32) -> Vec<u8> { decode(WHOLE).map(|i| encode(&fit(&i, size, size, "contain", FilterType::Lanczos3))).unwrap_or_default() }

/// A picture of the person's own, whole, at icon size.
pub fn whole_picture(png: &[u8], size: u32) -> Option<Vec<u8>> { decode(png).map(|i| encode(&fit(&i, size, size, "contain", FilterType::Lanczos3))) }

/// Corners rounded to radius `r`, antialiased (what an SVG mask did).
pub fn round_corners(png: &[u8], r: u32) -> Vec<u8> {
    let Some(mut img) = decode(png) else { return png.to_vec() };
    if r == 0 { return png.to_vec(); }
    let (w, h) = (img.width() as f64, img.height() as f64);
    let rr = (r as f64).min(w / 2.0).min(h / 2.0);
    let inside = |x: f64, y: f64| {
        let cx = if x < rr { rr } else if x > w - rr { w - rr } else { x };
        let cy = if y < rr { rr } else if y > h - rr { h - rr } else { y };
        (x - cx).powi(2) + (y - cy).powi(2) <= rr * rr
    };
    for (x, y, p) in img.enumerate_pixels_mut() {
        let mut hit = 0;
        for sy in 0..4 { for sx in 0..4 { if inside(x as f64 + (sx as f64 + 0.5) / 4.0, y as f64 + (sy as f64 + 0.5) / 4.0) { hit += 1; } } }
        if hit < 16 { p[3] = js_round(p[3] as f64 * hit as f64 / 16.0) as u8; }
    }
    encode(&img)
}

/// The pictures behind the launcher as one square, bottom first, each
/// covered, fitted or stretched the way the window draws it.
pub fn background_stack_png(images: &[(Vec<u8>, String)], size: u32) -> Option<Vec<u8>> {
    let mut layers = vec![];
    for (raw, fit_how) in images.iter().rev() {
        let how = match fit_how.as_str() { "stretch" => "fill", "contain" => "contain", _ => "cover" };
        if let Some(img) = decode(raw) { layers.push(fit(&img, size, size, how, FilterType::Lanczos3)); }
    }
    if layers.is_empty() { return None; }
    let mut out = RgbaImage::new(size, size);
    for l in &layers { image::imageops::overlay(&mut out, l, 0, 0); }
    Some(encode(&out))
}

/// A tiled block background as the icon's backing, at the size the window shows its blocks.
pub fn block_backing_png(raw: &[u8], size: f64, cells: f64, render: bool, square: u32) -> Option<Vec<u8>> {
    let img = decode(raw)?;
    let size = if size.is_finite() && size != 0.0 { size } else { 64.0 }.clamp(8.0, 512.0) as u32;
    let cells = if cells.is_finite() && cells != 0.0 { cells } else { 1.0 }.clamp(1.0, 32.0) as u32;
    let filter = if render { FilterType::Lanczos3 } else { FilterType::Nearest };
    if cells <= 1 { return Some(encode(&resize(&img, square, square, filter))); }
    let at = size * cells;
    let tile = resize(&img, at, at, filter);
    if at >= square { return Some(encode(&image::imageops::crop_imm(&tile, 0, 0, square, square).to_image())); }
    let mut out = RgbaImage::new(square, square);
    let mut y = 0;
    while y < square { let mut x = 0; while x < square { image::imageops::overlay(&mut out, &tile, x as i64, y as i64); x += at; } y += at; }
    Some(encode(&out))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colours_round_trip() {
        assert_eq!(hex_to_rgb("#b30c0c"), [0xb3, 0x0c, 0x0c]);
        assert_eq!(hex_to_rgb("abc"), [0xaa, 0xbb, 0xcc]);
        let [l, c, h] = rgb_to_oklch(179, 12, 12);
        assert_eq!(oklch_to_rgb(l, c, h), [179, 12, 12]);
        let [h, s, l] = rgb_to_hsl(10, 200, 30);
        assert_eq!(hsl_to_rgb(h, s, l), [10, 200, 30]);
    }
}
