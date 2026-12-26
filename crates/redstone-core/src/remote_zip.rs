//! Reading one file out of a zip on a web server without downloading the
//! zip: the end-of-central-directory record from the tail, the central
//! directory, then just that entry, each by an HTTP range request. A modpack
//! is often hundreds of megabytes; its index is a few kilobytes.

use crate::http::CLIENT;
use anyhow::{anyhow, bail, Result};
use std::io::Read;

struct Entry { name: String, method: u16, comp: u64, offset: u64 }

pub struct RemoteZip { url: String, entries: Vec<Entry> }

fn u16le(b: &[u8], i: usize) -> u16 { u16::from_le_bytes([b[i], b[i + 1]]) }
fn u32le(b: &[u8], i: usize) -> u32 { u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) }
fn u64le(b: &[u8], i: usize) -> u64 { u64::from_le_bytes(b[i..i + 8].try_into().unwrap()) }

async fn range(url: &str, from: u64, len: u64) -> Result<Vec<u8>> {
    let r = CLIENT.get(url).header("Range", format!("bytes={}-{}", from, from + len - 1)).send().await?;
    if r.status().as_u16() != 206 { bail!("the server does not serve parts of files (HTTP {})", r.status().as_u16()); }
    Ok(r.bytes().await?.to_vec())
}

impl RemoteZip {
    pub async fn open(url: &str) -> Result<Self> {
        // The size, from a one-byte range.
        let r = CLIENT.get(url).header("Range", "bytes=0-0").send().await?;
        let size: u64 = r.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse().ok())
            .ok_or_else(|| anyhow!("the server did not say how big the file is"))?;
        let tail_len = size.min(65_557 + 22);
        let tail = range(url, size - tail_len, tail_len).await?;
        let at = (0..=tail.len().saturating_sub(22)).rev().find(|&i| u32le(&tail, i) == 0x0605_4b50).ok_or_else(|| anyhow!("not a zip"))?;
        let (mut cd_size, mut cd_off) = (u32le(&tail, at + 12) as u64, u32le(&tail, at + 16) as u64);
        if cd_off == 0xFFFF_FFFF || cd_size == 0xFFFF_FFFF {
            // Zip64: the locator sits just before the record.
            if at < 20 || u32le(&tail, at - 20) != 0x0706_4b50 { bail!("a zip64 file without its locator"); }
            let rec = range(url, u64le(&tail, at - 20 + 8), 56).await?;
            cd_size = u64le(&rec, 40);
            cd_off = u64le(&rec, 48);
        }
        let cd = range(url, cd_off, cd_size).await?;
        let mut entries = vec![];
        let mut i = 0;
        while i + 46 <= cd.len() && u32le(&cd, i) == 0x0201_4b50 {
            let (nlen, xlen, clen) = (u16le(&cd, i + 28) as usize, u16le(&cd, i + 30) as usize, u16le(&cd, i + 32) as usize);
            let mut comp = u32le(&cd, i + 20) as u64;
            let uncomp = u32le(&cd, i + 24) as u64;
            let mut offset = u32le(&cd, i + 42) as u64;
            let name = String::from_utf8_lossy(&cd[i + 46..i + 46 + nlen]).into_owned();
            // Zip64 sizes and offset, in the order the fields overflowed.
            let mut x = i + 46 + nlen;
            let xend = x + xlen;
            while x + 4 <= xend {
                let (id, len) = (u16le(&cd, x), u16le(&cd, x + 2) as usize);
                if id == 1 {
                    let mut p = x + 4;
                    if uncomp == 0xFFFF_FFFF { p += 8; }
                    if comp == 0xFFFF_FFFF { comp = u64le(&cd, p); p += 8; }
                    if offset == 0xFFFF_FFFF { offset = u64le(&cd, p); }
                }
                x += 4 + len;
            }
            entries.push(Entry { name, method: u16le(&cd, i + 10), comp, offset });
            i += 46 + nlen + xlen + clen;
        }
        Ok(RemoteZip { url: url.into(), entries })
    }

    pub fn names(&self) -> impl Iterator<Item = &str> { self.entries.iter().map(|e| e.name.as_str()) }

    /// One entry's bytes, or None when there is no such entry.
    pub async fn get(&self, name: &str) -> Result<Option<Vec<u8>>> {
        let Some(e) = self.entries.iter().find(|e| e.name == name) else { return Ok(None) };
        // The local header and the data in one request: the header's own
        // name and extra field are rarely more than the name plus a little,
        // and a second request is made only when they turn out to be longer.
        let guess = 30 + e.name.len() as u64 + 256 + e.comp;
        let first = range(&self.url, e.offset, guess).await?;
        if first.len() < 30 || u32le(&first, 0) != 0x0403_4b50 { bail!("a damaged zip"); }
        let skip = 30 + u16le(&first, 26) as u64 + u16le(&first, 28) as u64;
        let data = if e.comp == 0 { vec![] }
            else if skip + e.comp <= first.len() as u64 { first[skip as usize..(skip + e.comp) as usize].to_vec() }
            else { range(&self.url, e.offset + skip, e.comp).await? };
        Ok(Some(match e.method {
            0 => data,
            8 => { let mut out = vec![]; flate2::read::DeflateDecoder::new(&data[..]).read_to_end(&mut out)?; out }
            m => bail!("compression method {m} is not supported"),
        }))
    }
}
