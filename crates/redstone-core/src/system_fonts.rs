//! The font families installed on the computer, for the settings page's
//! "System font" box. Electron answered `queryLocalFonts()` without asking; a
//! webview asks the user for permission first, so the families are read here
//! from the font files' own name tables instead.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    let home = dirs::home_dir();
    if cfg!(windows) {
        let win = std::env::var_os("WINDIR").map(PathBuf::from).unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        v.push(win.join("Fonts"));
        if let Some(l) = dirs::data_local_dir() { v.push(l.join("Microsoft").join("Windows").join("Fonts")); }
    } else if cfg!(target_os = "macos") {
        v.extend(["/System/Library/Fonts", "/Library/Fonts", "/Network/Library/Fonts"].map(PathBuf::from));
        if let Some(h) = &home { v.push(h.join("Library/Fonts")); }
    } else {
        v.extend(["/usr/share/fonts", "/usr/local/share/fonts"].map(PathBuf::from));
        if let Some(h) = &home { v.push(h.join(".local/share/fonts")); v.push(h.join(".fonts")); }
    }
    v
}

fn be16(b: &[u8], at: usize) -> Option<u16> { Some(u16::from_be_bytes(b.get(at..at + 2)?.try_into().ok()?)) }
fn be32(b: &[u8], at: usize) -> Option<u32> { Some(u32::from_be_bytes(b.get(at..at + 4)?.try_into().ok()?)) }

fn read_at(f: &mut File, at: u64, len: usize) -> Option<Vec<u8>> {
    f.seek(SeekFrom::Start(at)).ok()?;
    let mut b = vec![0; len];
    f.read_exact(&mut b).ok()?;
    Some(b)
}

/// The family of the font whose table directory starts at `at`: the
/// typographic family (name 16) if it has one, else the family (name 1),
/// English first.
fn family_at(f: &mut File, at: u64) -> Option<String> {
    let head = read_at(f, at, 12)?;
    let n = be16(&head, 4)? as usize;
    let dir = read_at(f, at + 12, n * 16)?;
    let (off, len) = (0..n).find(|i| &dir[i * 16..i * 16 + 4] == b"name").map(|i| (be32(&dir, i * 16 + 8).unwrap_or(0), be32(&dir, i * 16 + 12).unwrap_or(0)))?;
    if len == 0 || len > 4 << 20 { return None; }
    let t = read_at(f, off as u64, len as usize)?;
    let count = be16(&t, 2)? as usize;
    let strings = be16(&t, 4)? as usize;
    let mut best: Option<(u32, String)> = None;
    for i in 0..count {
        let r = 6 + i * 12;
        let (plat, enc, lang, id, l, o) = (be16(&t, r)?, be16(&t, r + 2)?, be16(&t, r + 4)?, be16(&t, r + 6)?, be16(&t, r + 8)? as usize, be16(&t, r + 10)? as usize);
        if id != 1 && id != 16 { continue; }
        let Some(raw) = t.get(strings + o..strings + o + l) else { continue };
        let text = match (plat, enc) {
            (3, _) | (0, _) => String::from_utf16_lossy(&raw.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect::<Vec<_>>()),
            (1, 0) => raw.iter().map(|&c| c as char).collect(),
            _ => continue,
        };
        let text = text.trim().to_string();
        if text.is_empty() { continue; }
        let english = (plat == 3 && lang == 0x409) || (plat == 1 && lang == 0);
        let rank = (if id == 16 { 0 } else { 2 }) + if english { 0 } else { 1 };
        if best.as_ref().map(|(b, _)| rank < *b).unwrap_or(true) { best = Some((rank, text)); }
    }
    best.map(|(_, s)| s)
}

fn families_in(p: &Path, out: &mut Vec<String>) {
    let Ok(mut f) = File::open(p) else { return };
    let Some(tag) = read_at(&mut f, 0, 12) else { return };
    if &tag[..4] == b"ttcf" {
        let n = be32(&tag, 8).unwrap_or(0).min(64) as usize;
        let Some(offs) = read_at(&mut f, 12, n * 4) else { return };
        for i in 0..n { if let Some(s) = family_at(&mut f, be32(&offs, i * 4).unwrap_or(0) as u64) { out.push(s); } }
    } else if let Some(s) = family_at(&mut f, 0) {
        out.push(s);
    }
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<String>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        if p.is_dir() { if depth < 4 { walk(&p, depth + 1, out); } continue; }
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
        if matches!(ext.as_str(), "ttf" | "otf" | "ttc" | "otc") { families_in(&p, out); }
    }
}

/// Every family, sorted, each once. Read the first time it is asked for.
pub fn families() -> &'static [String] {
    static ALL: OnceLock<Vec<String>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut v = vec![];
        for d in dirs() { walk(&d, 0, &mut v); }
        v.sort_by_key(|s| s.to_lowercase());
        v.dedup();
        v
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn reads_installed_fonts() {
        let f = super::families();
        // The build machines all have some fonts; each name is readable text.
        assert!(f.iter().all(|s| !s.is_empty() && !s.contains('\0')));
    }
}
