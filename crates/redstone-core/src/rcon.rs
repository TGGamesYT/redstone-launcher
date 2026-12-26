//! RCON: talking to a server the launcher does not hold the pipes to (one
//! that outlives the launcher). Packets are little-endian length, id, type
//! (3 login, 2 command, 0 reply), body and two NULs; a refused login answers
//! with id -1. Ported from backend/rcon.js.

use anyhow::{anyhow, bail, Result};
use base64::Engine;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

fn packet(id: i32, kind: i32, body: &str) -> Vec<u8> {
    let b = body.as_bytes();
    let mut v = Vec::with_capacity(14 + b.len());
    v.extend_from_slice(&(10 + b.len() as i32).to_le_bytes());
    v.extend_from_slice(&id.to_le_bytes());
    v.extend_from_slice(&kind.to_le_bytes());
    v.extend_from_slice(b);
    v.extend_from_slice(&[0, 0]);
    v
}

async fn read_packet(s: &mut tokio::net::TcpStream) -> Result<(i32, i32, String)> {
    let len = s.read_i32_le().await?;
    if !(10..=1 << 20).contains(&len) { bail!("a bad RCON packet"); }
    let mut buf = vec![0u8; len as usize];
    s.read_exact(&mut buf).await?;
    let id = i32::from_le_bytes(buf[0..4].try_into().unwrap());
    let kind = i32::from_le_bytes(buf[4..8].try_into().unwrap());
    Ok((id, kind, String::from_utf8_lossy(&buf[8..buf.len() - 2]).into_owned()))
}

/// One command on a connection opened and closed around it.
pub async fn once(port: u16, password: &str, cmd: &str) -> Result<String> {
    let t = Duration::from_secs(5);
    let mut s = tokio::time::timeout(t, tokio::net::TcpStream::connect(("127.0.0.1", port))).await.map_err(|_| anyhow!("RCON did not answer"))??;
    s.write_all(&packet(0, 3, password)).await?;
    let (id, _, _) = tokio::time::timeout(t, read_packet(&mut s)).await.map_err(|_| anyhow!("RCON did not answer"))??;
    if id == -1 { bail!("The RCON password was refused"); }
    s.write_all(&packet(1, 2, cmd)).await?;
    // A reply can come in several packets; read what arrives for this id.
    let mut out = String::new();
    loop {
        match tokio::time::timeout(Duration::from_millis(if out.is_empty() { 5000 } else { 300 }), read_packet(&mut s)).await {
            Ok(Ok((1, 0, body))) => { out.push_str(&body); if body.len() < 4000 { break; } }
            Ok(Ok(_)) => continue,
            Ok(Err(_)) | Err(_) => break,
        }
    }
    Ok(out)
}

pub fn new_password() -> String {
    let bytes: [u8; 12] = rand_bytes();
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes)
}
fn rand_bytes() -> [u8; 12] {
    let u = uuid::Uuid::new_v4();
    let mut b = [0u8; 12];
    b.copy_from_slice(&u.as_bytes()[..12]);
    b
}

/// server.properties with RCON on: a port and password already there are
/// kept; otherwise the port is the game's plus ten and the password new.
/// rcon.ip is pinned to the loopback.
pub fn rcon_props(text: &str, port: Option<u16>, password: Option<&str>) -> (String, u16, String) {
    let mut out = text.to_string();
    let read = |out: &str, k: &str| -> Option<String> {
        regex::Regex::new(&format!(r"(?m)^{}\s*=\s*(.*)$", regex::escape(k))).unwrap().captures(out).map(|c| c[1].trim().to_string())
    };
    let write = |out: &mut String, k: &str, v: &str| {
        let re = regex::Regex::new(&format!(r"(?m)^{}\s*=.*$", regex::escape(k))).unwrap();
        if re.is_match(out) { *out = re.replace(out, regex::NoExpand(&format!("{k}={v}"))).into_owned(); }
        else { if !out.is_empty() && !out.ends_with('\n') { out.push('\n'); } out.push_str(&format!("{k}={v}\n")); }
    };
    let game: u16 = read(&out, "server-port").and_then(|p| p.parse().ok()).filter(|p| *p > 0).unwrap_or(25565);
    let use_port = port.filter(|p| *p > 0).or_else(|| read(&out, "rcon.port").and_then(|p| p.parse().ok()).filter(|p| *p > 0)).unwrap_or(game.saturating_add(10));
    let use_pw = password.filter(|p| !p.is_empty()).map(String::from).or_else(|| read(&out, "rcon.password").filter(|p| !p.is_empty())).unwrap_or_else(new_password);
    write(&mut out, "enable-rcon", "true");
    write(&mut out, "rcon.port", &use_port.to_string());
    write(&mut out, "rcon.password", &use_pw);
    if read(&out, "rcon.ip").map(|v| v.is_empty()).unwrap_or(true) { write(&mut out, "rcon.ip", "127.0.0.1"); }
    (out, use_port, use_pw)
}

#[cfg(test)]
mod tests {
    #[test]
    fn props() {
        let (t, p, pw) = super::rcon_props("server-port=25570\nmotd=x\n", None, None);
        assert_eq!(p, 25580);
        assert!(t.contains("enable-rcon=true\n") && t.contains(&format!("rcon.password={pw}\n")) && t.contains("rcon.ip=127.0.0.1"));
        let (t2, p2, pw2) = super::rcon_props(&t, None, None);
        assert_eq!((p2, pw2), (p, pw.clone()));
        assert_eq!(t2, t);
    }
}
