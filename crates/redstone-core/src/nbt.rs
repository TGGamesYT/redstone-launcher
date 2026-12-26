//! Minecraft's NBT, read into and written from the JSON shape prismarine-nbt
//! uses ("parsed"), which is what the pages edit: `{ type, name, value }` at
//! the top, each value `{ type, value }`, a list `{ type: "list", value: { type,
//! value: [...] } }`, and a long as `[high, low]` 32-bit halves.
//! Big-endian (Java) and little-endian (Bedrock) both.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};
use std::io::Read;

const NAMES: [&str; 13] = ["end", "byte", "short", "int", "long", "float", "double", "byteArray", "string", "list", "compound", "intArray", "longArray"];

fn id_of(name: &str) -> Result<u8> {
    NAMES.iter().position(|n| *n == name).map(|i| i as u8).ok_or_else(|| anyhow!("unknown NBT type {name}"))
}

struct R<'a> { b: &'a [u8], p: usize, le: bool }

impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.p + n > self.b.len() { bail!("NBT ends early"); }
        let s = &self.b[self.p..self.p + n]; self.p += n; Ok(s)
    }
    fn arr<const N: usize>(&mut self) -> Result<[u8; N]> {
        let mut a: [u8; N] = self.take(N)?.try_into().unwrap();
        if self.le { a.reverse(); }
        Ok(a)
    }
    fn u8(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }
    fn i16(&mut self) -> Result<i16> { Ok(i16::from_be_bytes(self.arr()?)) }
    fn i32(&mut self) -> Result<i32> { Ok(i32::from_be_bytes(self.arr()?)) }
    fn i64(&mut self) -> Result<i64> { Ok(i64::from_be_bytes(self.arr()?)) }
    fn f32(&mut self) -> Result<f32> { Ok(f32::from_be_bytes(self.arr()?)) }
    fn f64(&mut self) -> Result<f64> { Ok(f64::from_be_bytes(self.arr()?)) }
    fn string(&mut self) -> Result<String> {
        let n = u16::from_be_bytes(self.arr()?) as usize;
        Ok(cesu8_to_string(self.take(n)?))
    }
    fn payload(&mut self, t: u8) -> Result<Value> {
        Ok(match t {
            1 => json!(self.u8()? as i8),
            2 => json!(self.i16()?),
            3 => json!(self.i32()?),
            4 => long(self.i64()?),
            5 => json!(self.f32()?),
            6 => json!(self.f64()?),
            7 => { let n = self.i32()?.max(0) as usize; Value::Array(self.take(n)?.iter().map(|b| json!(*b as i8)).collect()) }
            8 => json!(self.string()?),
            9 => {
                let et = self.u8()?;
                let n = self.i32()?.max(0) as usize;
                let mut items = Vec::with_capacity(n.min(65536));
                for _ in 0..n { items.push(self.payload(et)?); }
                json!({ "type": NAMES.get(et as usize).copied().unwrap_or("end"), "value": items })
            }
            10 => {
                let mut m = Map::new();
                loop {
                    let ct = self.u8()?;
                    if ct == 0 { break; }
                    let name = self.string()?;
                    let v = self.payload(ct)?;
                    m.insert(name, json!({ "type": NAMES[ct as usize], "value": v }));
                }
                Value::Object(m)
            }
            11 => { let n = self.i32()?.max(0) as usize; let mut v = vec![]; for _ in 0..n { v.push(json!(self.i32()?)); } Value::Array(v) }
            12 => { let n = self.i32()?.max(0) as usize; let mut v = vec![]; for _ in 0..n { v.push(long(self.i64()?)); } Value::Array(v) }
            t => bail!("bad NBT tag {t}"),
        })
    }
}

fn long(v: i64) -> Value { json!([(v >> 32) as i32, v as i32]) }
fn unlong(v: &Value) -> i64 {
    match v {
        Value::Array(a) if a.len() == 2 => ((a[0].as_i64().unwrap_or(0) as i64) << 32) | (a[1].as_i64().unwrap_or(0) as i64 & 0xffff_ffff),
        v => v.as_i64().or_else(|| v.as_str().and_then(|s| s.parse().ok())).unwrap_or(0),
    }
}

/// Java writes strings in modified UTF-8; plain text is the same bytes.
fn cesu8_to_string(b: &[u8]) -> String {
    match std::str::from_utf8(b) { Ok(s) => s.to_string(), Err(_) => String::from_utf8_lossy(b).into_owned() }
}

/// Raw bytes (gzip, zlib or none), auto-detected as prismarine-nbt does.
pub fn parse(bytes: &[u8]) -> Result<(Value, &'static str, bool)> {
    let gzip = bytes.len() > 1 && bytes[0] == 0x1f && bytes[1] == 0x8b;
    let data: Vec<u8> = if gzip {
        let mut out = vec![]; flate2::read::GzDecoder::new(bytes).read_to_end(&mut out)?; out
    } else if bytes.len() > 1 && bytes[0] == 0x78 && matches!(bytes[1], 0x01 | 0x5e | 0x9c | 0xda) {
        let mut out = vec![]; flate2::read::ZlibDecoder::new(bytes).read_to_end(&mut out)?; out
    } else { bytes.to_vec() };
    for (le, ty) in [(false, "big"), (true, "little")] {
        let mut r = R { b: &data, p: 0, le };
        // Bedrock level.dat starts with an 8-byte header.
        if le && data.len() > 8 && data[8] == 10 && data[0] != 10 { r.p = 8; }
        let mut go = || -> Result<Value> {
            let t = r.u8()?;
            if t != 10 { bail!("not a compound"); }
            let name = r.string()?;
            let v = r.payload(10)?;
            Ok(json!({ "type": "compound", "name": name, "value": v }))
        };
        if let Ok(v) = go() { return Ok((v, ty, gzip)); }
    }
    bail!("Not an NBT file")
}

struct W { b: Vec<u8>, le: bool }
impl W {
    fn put(&mut self, mut a: Vec<u8>) { if self.le { a.reverse(); } self.b.extend(a); }
    fn string(&mut self, s: &str) { let b = s.as_bytes(); self.put((b.len() as u16).to_be_bytes().to_vec()); self.b.extend_from_slice(b); }
    fn payload(&mut self, t: u8, v: &Value) -> Result<()> {
        let n = |v: &Value| v.as_f64().unwrap_or(0.0);
        match t {
            1 => self.b.push(n(v) as i64 as i8 as u8),
            2 => self.put((n(v) as i64 as i16).to_be_bytes().to_vec()),
            3 => self.put((n(v) as i64 as i32).to_be_bytes().to_vec()),
            4 => self.put(unlong(v).to_be_bytes().to_vec()),
            5 => self.put((n(v) as f32).to_be_bytes().to_vec()),
            6 => self.put(n(v).to_be_bytes().to_vec()),
            7 => { let a = v.as_array().cloned().unwrap_or_default(); self.put((a.len() as i32).to_be_bytes().to_vec()); for x in a { self.b.push(n(&x) as i64 as i8 as u8); } }
            8 => self.string(v.as_str().unwrap_or("")),
            9 => {
                let et = id_of(v["type"].as_str().unwrap_or("end"))?;
                let items = v["value"].as_array().cloned().unwrap_or_default();
                self.b.push(if items.is_empty() && et == 0 { 0 } else { et });
                self.put((items.len() as i32).to_be_bytes().to_vec());
                for x in &items { self.payload(et, x)?; }
            }
            10 => {
                for (k, c) in v.as_object().ok_or_else(|| anyhow!("a compound must be an object"))? {
                    let ct = id_of(c["type"].as_str().unwrap_or(""))?;
                    self.b.push(ct); self.string(k); self.payload(ct, &c["value"])?;
                }
                self.b.push(0);
            }
            11 => { let a = v.as_array().cloned().unwrap_or_default(); self.put((a.len() as i32).to_be_bytes().to_vec()); for x in a { self.put((n(&x) as i64 as i32).to_be_bytes().to_vec()); } }
            12 => { let a = v.as_array().cloned().unwrap_or_default(); self.put((a.len() as i32).to_be_bytes().to_vec()); for x in a { self.put(unlong(&x).to_be_bytes().to_vec()); } }
            t => bail!("bad NBT tag {t}"),
        }
        Ok(())
    }
}

/// prismarine's `writeUncompressed(value, type)`.
pub fn write(root: &Value, ty: &str) -> Result<Vec<u8>> {
    let mut w = W { b: vec![], le: ty == "little" };
    w.b.push(10);
    w.string(root["name"].as_str().unwrap_or(""));
    w.payload(10, &root["value"])?;
    Ok(w.b)
}

pub fn gzip(b: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::GzEncoder::new(vec![], flate2::Compression::default());
    let _ = e.write_all(b);
    e.finish().unwrap_or_default()
}

/// The plain value of a parsed tag (`{type, value}` -> value), with compounds
/// and lists unwrapped all the way down: prismarine-nbt's `simplify`.
pub fn simplify(v: &Value) -> Value {
    match v["type"].as_str() {
        Some("compound") => Value::Object(v["value"].as_object().map(|m| m.iter().map(|(k, c)| (k.clone(), simplify(c))).collect()).unwrap_or_default()),
        Some("list") => {
            let et = v["value"]["type"].clone();
            Value::Array(v["value"]["value"].as_array().map(|a| a.iter().map(|x| simplify(&json!({ "type": et, "value": x }))).collect()).unwrap_or_default())
        }
        Some("long") => json!(unlong(&v["value"])),
        Some(_) => v["value"].clone(),
        None => v.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn round_trip() {
        let v = json!({ "type": "compound", "name": "", "value": {
            "servers": { "type": "list", "value": { "type": "compound", "value": [
                { "name": { "type": "string", "value": "Hypixel" }, "ip": { "type": "string", "value": "mc.hypixel.net" }, "hidden": { "type": "byte", "value": 0 } } ] } },
            "Time": { "type": "long", "value": [1, 5] }, "f": { "type": "float", "value": 1.5 },
            "ints": { "type": "intArray", "value": [1, -2] } } });
        let b = write(&v, "big").unwrap();
        let (back, ty, gz) = parse(&b).unwrap();
        assert_eq!((back, ty, gz), (v.clone(), "big", false));
        let (g, _, gz) = parse(&gzip(&b)).unwrap();
        assert!(gz && g == v);
        assert_eq!(simplify(&v)["servers"][0]["ip"], "mc.hypixel.net");
        assert_eq!(simplify(&v)["Time"], json!((1i64 << 32) | 5));
    }
}
