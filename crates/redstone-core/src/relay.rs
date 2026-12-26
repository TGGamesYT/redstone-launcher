#![allow(deprecated)]
//! The Redstone Relay client (backend/relayClient.js): a TLS connection to
//! the relay, an account proved with Mojang's join/hasJoined challenge, then
//! frames of `type u8, stream u32, length u32, payload`.
//!
//! One-shot requests (themes, cloud keys, suggestions, "seen", aliases, the
//! skin sync), a kept session for the admin panel, the domain query, and the
//! tunnel that shares a server: each player connection to the relay arrives
//! as a stream piped to the local port.

use anyhow::{anyhow, bail, Result};
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::io::{AsyncReadExt, AsyncWriteExt, ReadHalf, WriteHalf};
use tokio::net::TcpStream;
use tokio_rustls::client::TlsStream;

pub const HELLO: u8 = 1; pub const CHALLENGE: u8 = 2; pub const AUTH: u8 = 3; pub const WELCOME: u8 = 4; pub const ERROR: u8 = 5;
pub const OPEN: u8 = 6; pub const DATA: u8 = 7; pub const CLOSE: u8 = 8; pub const PING: u8 = 9; pub const PONG: u8 = 10;
pub const DIRECT: u8 = 11; pub const DOMAINS: u8 = 12; pub const HTTP: u8 = 13; pub const SYNC: u8 = 14; pub const SYNC_DATA: u8 = 15;
pub const SEEN: u8 = 16; pub const SEEN_DATA: u8 = 17; pub const SUGGEST: u8 = 18; pub const SUGGEST_DATA: u8 = 19;
pub const ADMIN: u8 = 20; pub const ADMIN_DATA: u8 = 21; pub const THEME: u8 = 22; pub const THEME_DATA: u8 = 23;
pub const ALIAS: u8 = 24; pub const ALIAS_DATA: u8 = 25; pub const CLOUD: u8 = 26; pub const CLOUD_DATA: u8 = 27;

pub const DEFAULT_HOST: &str = "redstonemc.net";
pub const DEFAULT_PORT: u16 = 47238;

pub fn host() -> String { std::env::var("REDSTONE_RELAY_HOST").unwrap_or_else(|_| DEFAULT_HOST.into()) }
pub fn port() -> u16 { std::env::var("REDSTONE_RELAY_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(DEFAULT_PORT) }

/// A verified premium account: what the relay proves with Mojang.
#[derive(Clone, Debug)]
pub struct Account { pub access_token: String, pub uuid: String, pub name: String }

pub fn frame(kind: u8, stream: u32, payload: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(9 + payload.len());
    v.push(kind);
    v.extend_from_slice(&stream.to_be_bytes());
    v.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    v.extend_from_slice(payload);
    v
}

type Tls = TlsStream<TcpStream>;

#[derive(Debug)]
struct NoVerify;
impl tokio_rustls::rustls::client::danger::ServerCertVerifier for NoVerify {
    fn verify_server_cert(&self, _: &tokio_rustls::rustls::pki_types::CertificateDer<'_>, _: &[tokio_rustls::rustls::pki_types::CertificateDer<'_>], _: &tokio_rustls::rustls::pki_types::ServerName<'_>, _: &[u8], _: tokio_rustls::rustls::pki_types::UnixTime) -> Result<tokio_rustls::rustls::client::danger::ServerCertVerified, tokio_rustls::rustls::Error> {
        Ok(tokio_rustls::rustls::client::danger::ServerCertVerified::assertion())
    }
    fn verify_tls12_signature(&self, _: &[u8], _: &tokio_rustls::rustls::pki_types::CertificateDer<'_>, _: &tokio_rustls::rustls::DigitallySignedStruct) -> Result<tokio_rustls::rustls::client::danger::HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        Ok(tokio_rustls::rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn verify_tls13_signature(&self, _: &[u8], _: &tokio_rustls::rustls::pki_types::CertificateDer<'_>, _: &tokio_rustls::rustls::DigitallySignedStruct) -> Result<tokio_rustls::rustls::client::danger::HandshakeSignatureValid, tokio_rustls::rustls::Error> {
        Ok(tokio_rustls::rustls::client::danger::HandshakeSignatureValid::assertion())
    }
    fn supported_verify_schemes(&self) -> Vec<tokio_rustls::rustls::SignatureScheme> {
        tokio_rustls::rustls::crypto::ring::default_provider().signature_verification_algorithms.supported_schemes()
    }
}

/// The relay, over TLS. `verify` false is the relayVerifyTls setting turned off.
pub async fn connect(verify: bool) -> Result<Tls> {
    use tokio_rustls::rustls;
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let builder = rustls::ClientConfig::builder_with_provider(provider).with_safe_default_protocol_versions()?;
    let cfg = if verify {
        let mut roots = rustls::RootCertStore::empty();
        roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
        builder.with_root_certificates(roots).with_no_client_auth()
    } else {
        builder.dangerous().with_custom_certificate_verifier(Arc::new(NoVerify)).with_no_client_auth()
    };
    let h = host();
    let tcp = tokio::time::timeout(std::time::Duration::from_secs(15), TcpStream::connect((h.as_str(), port()))).await.map_err(|_| anyhow!("Relay connection timed out"))??;
    let _ = tcp.set_nodelay(true);
    let name = rustls::pki_types::ServerName::try_from(h.clone())?;
    Ok(tokio_rustls::TlsConnector::from(Arc::new(cfg)).connect(name, tcp).await?)
}

async fn read_frame(r: &mut ReadHalf<Tls>) -> Result<(u8, u32, Vec<u8>)> {
    let mut head = [0u8; 9];
    r.read_exact(&mut head).await?;
    let len = u32::from_be_bytes(head[5..9].try_into().unwrap()) as usize;
    if len > 64 << 20 { bail!("a relay frame too large"); }
    let mut p = vec![0u8; len];
    r.read_exact(&mut p).await?;
    Ok((head[0], u32::from_be_bytes(head[1..5].try_into().unwrap()), p))
}

fn parse(p: &[u8]) -> Value { serde_json::from_slice(p).unwrap_or(json!({})) }
fn relay_error(p: &[u8]) -> anyhow::Error { anyhow!(parse(p)["message"].as_str().unwrap_or("relay error").to_string()) }

/// Mojang's join: tells the session server we mean to join `server_id`, which
/// the relay then checks with hasJoined.
pub async fn mojang_join(a: &Account, server_id: &str) -> bool {
    crate::http::CLIENT.post("https://sessionserver.mojang.com/session/minecraft/join")
        .json(&json!({ "accessToken": a.access_token, "selectedProfile": a.uuid.replace('-', ""), "serverId": server_id }))
        .send().await.map(|r| r.status().as_u16() == 204 || r.status().as_u16() == 200).unwrap_or(false)
}

/// Says hello, answers the challenge and waits for `until` (WELCOME, or
/// DOMAINS for a domain query). Returns the halves and that frame's payload.
async fn authed(account: &Account, hello: Value, until: u8, verify: bool, auth_uuid: bool) -> Result<(ReadHalf<Tls>, WriteHalf<Tls>, Vec<u8>)> {
    let s = connect(verify).await?;
    let (mut r, mut w) = tokio::io::split(s);
    w.write_all(&frame(HELLO, 0, hello.to_string().as_bytes())).await?;
    loop {
        let (t, _, p) = tokio::time::timeout(std::time::Duration::from_secs(30), read_frame(&mut r)).await.map_err(|_| anyhow!("Relay timed out"))??;
        match t {
            CHALLENGE => {
                if !mojang_join(account, parse(&p)["serverId"].as_str().unwrap_or("")).await { bail!("Could not verify your Minecraft account"); }
                let mut body = json!({ "username": account.name });
                if auth_uuid { body["uuid"] = json!(account.uuid); }
                w.write_all(&frame(AUTH, 0, body.to_string().as_bytes())).await?;
            }
            ERROR => return Err(relay_error(&p)),
            t if t == until => return Ok((r, w, p)),
            _ => {}
        }
    }
}

/// One request and its answer over a verified connection.
pub async fn ask(account: &Account, ask: u8, reply: u8, req: &Value, verify: bool) -> Result<Value> {
    let (mut r, mut w, _) = authed(account, json!({ "sync": true }), WELCOME, verify, false).await?;
    w.write_all(&frame(ask, 0, req.to_string().as_bytes())).await?;
    loop {
        let (t, _, p) = tokio::time::timeout(std::time::Duration::from_secs(30), read_frame(&mut r)).await.map_err(|_| anyhow!("Relay timed out"))??;
        if t == reply { let _ = w.shutdown().await; return Ok(parse(&p)); }
        if t == ERROR { return Err(relay_error(&p)); }
    }
}

/// Whether an account is an admin and which domains it may use.
pub async fn query(account: &Account, verify: bool) -> Result<Value> {
    let (_, mut w, p) = authed(account, json!({ "queryDomains": true }), DOMAINS, verify, false).await?;
    let _ = w.shutdown().await;
    let i = parse(&p);
    Ok(json!({ "isAdmin": i["isAdmin"] == true, "domains": if i["domains"].is_array() { i["domains"].clone() } else { json!([]) } }))
}

/// The Google client for Cloud syncing, asked without an account.
pub async fn cloud_config_anonymous(req: &Value, verify: bool) -> Result<Value> {
    let s = connect(verify).await?;
    let (mut r, mut w) = tokio::io::split(s);
    w.write_all(&frame(CLOUD, 1, req.to_string().as_bytes())).await?;
    loop {
        let (t, _, p) = tokio::time::timeout(std::time::Duration::from_secs(15), read_frame(&mut r)).await
            .map_err(|_| anyhow!("Relay timed out"))?.map_err(|_| anyhow!("The relay would not say without an account"))?;
        if t == CLOUD_DATA { return Ok(parse(&p)); }
        if t == ERROR { return Err(relay_error(&p)); }
    }
}

/// One verified connection kept for asking many things (the admin panel):
/// verified once, asked one thing at a time, reconnected once if it dropped.
pub struct Session {
    account: Account,
    verify: bool,
    conn: tokio::sync::Mutex<Option<(ReadHalf<Tls>, WriteHalf<Tls>)>>,
}
impl Session {
    pub fn new(account: Account, verify: bool) -> Self { Session { account, verify, conn: Default::default() } }
    pub fn is_for(&self, uuid: &str) -> bool { self.account.uuid == uuid }
    pub async fn ask(&self, ask: u8, reply: u8, req: &Value) -> Result<Value> {
        let mut g = self.conn.lock().await;
        for attempt in 0..2 {
            let had = g.is_some();
            if g.is_none() {
                let (r, w, _) = authed(&self.account, json!({ "sync": true }), WELCOME, self.verify, false).await?;
                *g = Some((r, w));
            }
            let (r, w) = g.as_mut().unwrap();
            let res: Result<Result<Value>> = async {
                w.write_all(&frame(ask, 0, req.to_string().as_bytes())).await?;
                loop {
                    let (t, _, p) = tokio::time::timeout(std::time::Duration::from_secs(30), read_frame(r)).await.map_err(|_| anyhow!("Relay timed out"))??;
                    if t == reply { return Ok(Ok(parse(&p))); }
                    // A refusal answers this request; the connection stays good.
                    if t == ERROR { return Ok(Err(relay_error(&p))); }
                }
            }.await;
            match res {
                Ok(answer) => return answer,
                Err(e) => { *g = None; if attempt > 0 || !had { return Err(e); } }
            }
        }
        bail!("Could not reach the relay.")
    }
    pub async fn close(&self) { *self.conn.lock().await = None; }
}

/// A shared server: its public address, and the connection that carries
/// its players. Dropping `close` ends it.
pub struct Tunnel {
    pub address: String,
    pub port: u16,
    tx: tokio::sync::mpsc::UnboundedSender<Vec<u8>>,
    http_wait: Arc<Mutex<Option<tokio::sync::oneshot::Sender<Option<u16>>>>>,
    task: tokio::task::JoinHandle<()>,
}
impl Tunnel {
    pub fn close(&self) { self.task.abort(); }
    /// Hosts a local HTTP port (the server's resource pack) under `token`;
    /// the relay answers its shared public HTTP port.
    pub async fn open_http(&self, local: u16, token: &str) -> Option<u16> {
        let (tx, rx) = tokio::sync::oneshot::channel();
        *self.http_wait.lock() = Some(tx);
        let _ = self.tx.send(frame(HTTP, 0, json!({ "localHttpPort": local, "token": token }).to_string().as_bytes()));
        tokio::time::timeout(std::time::Duration::from_secs(15), rx).await.ok().and_then(|r| r.ok()).flatten()
    }
}
impl Drop for Tunnel { fn drop(&mut self) { self.task.abort(); } }

/// Shares a local server through the relay under `subdomain` (of `domain`).
pub async fn open(account: &Account, subdomain: &str, domain: Option<&str>, local_port: u16, direct_ip: Option<&str>, verify: bool) -> Result<Tunnel> {
    let hello = json!({ "subdomain": subdomain, "domain": domain, "localPort": local_port });
    let (mut r, mut w, p) = authed(account, hello, WELCOME, verify, true).await?;
    let info = parse(&p);
    let (Some(address), Some(port)) = (info["address"].as_str().map(String::from), info["port"].as_u64()) else { bail!("Relay did not assign an address") };
    if let Some(ip) = direct_ip { w.write_all(&frame(DIRECT, 0, json!({ "ip": ip, "port": local_port }).to_string().as_bytes())).await?; }
    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Vec<u8>>();
    let http_wait: Arc<Mutex<Option<tokio::sync::oneshot::Sender<Option<u16>>>>> = Default::default();
    let hw = http_wait.clone();
    let tx2 = tx.clone();
    let task = tokio::spawn(async move {
        // Writer: everything going to the relay, plus a ping every 20 s.
        let writer = tokio::spawn(async move {
            let mut ping = tokio::time::interval(std::time::Duration::from_secs(20));
            loop {
                tokio::select! {
                    m = rx.recv() => match m { Some(b) => { if w.write_all(&b).await.is_err() { return; } } None => return },
                    _ = ping.tick() => { if w.write_all(&frame(PING, 0, &[])).await.is_err() { return; } }
                }
            }
        });
        let streams: Arc<Mutex<HashMap<u32, tokio::sync::mpsc::UnboundedSender<Option<Vec<u8>>>>>> = Default::default();
        while let Ok((t, id, p)) = read_frame(&mut r).await {
            match t {
                HTTP => { if let Some(s) = hw.lock().take() { let _ = s.send(parse(&p)["port"].as_u64().map(|x| x as u16)); } }
                OPEN => {
                    let target = if p.is_empty() { local_port } else { parse(&p)["port"].as_u64().map(|x| x as u16).unwrap_or(local_port) };
                    let (stx, mut srx) = tokio::sync::mpsc::unbounded_channel::<Option<Vec<u8>>>();
                    streams.lock().insert(id, stx);
                    let (tx3, streams2) = (tx2.clone(), streams.clone());
                    tokio::spawn(async move {
                        let Ok(local) = TcpStream::connect(("127.0.0.1", target)).await else {
                            if streams2.lock().remove(&id).is_some() { let _ = tx3.send(frame(CLOSE, id, &[])); }
                            return;
                        };
                        let _ = local.set_nodelay(true);
                        let (mut lr, mut lw) = local.into_split();
                        let tx4 = tx3.clone();
                        let up = tokio::spawn(async move {
                            let mut buf = vec![0u8; 32 * 1024];
                            loop { match lr.read(&mut buf).await { Ok(0) | Err(_) => break, Ok(n) => { if tx4.send(frame(DATA, id, &buf[..n])).is_err() { break; } } } }
                        });
                        while let Some(Some(d)) = srx.recv().await { if lw.write_all(&d).await.is_err() { break; } }
                        let _ = lw.shutdown().await;
                        let _ = up.await;
                        if streams2.lock().remove(&id).is_some() { let _ = tx3.send(frame(CLOSE, id, &[])); }
                    });
                }
                DATA => { if let Some(s) = streams.lock().get(&id) { let _ = s.send(Some(p)); } }
                CLOSE => { if let Some(s) = streams.lock().remove(&id) { let _ = s.send(None); } }
                _ => {}
            }
        }
        writer.abort();
        for (_, s) in streams.lock().drain() { let _ = s.send(None); }
    });
    Ok(Tunnel { address, port: port as u16, tx, http_wait, task })
}

#[cfg(test)]
mod tests {
    #[test]
    fn frames() {
        let f = super::frame(super::HELLO, 7, b"{}");
        assert_eq!(f, vec![1, 0, 0, 0, 7, 0, 0, 0, 2, b'{', b'}']);
    }
}
