//! Sharing a world through e4mc's relays: the host side of their
//! "quiclime" protocol over QUIC. The host dials a relay, the relay hands
//! back a public hostname, and each player who connects to it arrives down
//! the same QUIC connection as a new stream, spliced onto the local game.
//!
//! This was sidecar/quiclime, a separate program the Electron launcher ran
//! because Node cannot speak QUIC. Here it is a module: run in the app
//! itself, or -- for a share that has to outlive the launcher -- in a copy of
//! the app started with `--quiclime` (helper_main), which reports what
//! happens as one JSON object per line on stdout, exactly as the sidecar did.
//!
//! The wire format: the first bidirectional stream the host opens is the
//! control stream. The host's messages on it are a varint length then JSON;
//! the relay's are ONE RAW BYTE of length then JSON. Each player is a
//! bidirectional stream the relay opens, beginning with the Minecraft
//! handshake packet that player sent, then raw bytes both ways. Written from
//! the relay's own source (vgskye/e4mc-quiclime, Apache-2.0 OR MIT) and the
//! mod's client (MIT); the protocol is theirs, this code is not a copy.

use quinn::{ClientConfig, Connection, Endpoint, RecvStream, SendStream, TransportConfig};
use serde_json::{json, Value};
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncWriteExt;
use tokio::net::TcpStream;
use tokio::sync::Mutex;

pub const BROKER_URL: &str = "https://broker.e4mc.link/getBestRelay";
pub const FALLBACK_RELAY: (&str, u16) = ("test.e4mc.link", 25575);
const KEEPALIVE: Duration = Duration::from_secs(15);
const MISSED_ALLOWED: u32 = 3;
const MAX_REPLY: usize = 255;
const PROBE: &str = r#"{"kind":"probe_capabilities"}"#;
const REQUEST_DOMAIN: &str = r#"{"kind":"request_domain_assignment"}"#;

pub type Emit = Arc<dyn Fn(Value) + Send + Sync>;

fn write_varint(out: &mut Vec<u8>, mut value: u32) {
    loop {
        if value & !0x7f == 0 { out.push(value as u8); return; }
        out.push(((value & 0x7f) | 0x80) as u8);
        value >>= 7;
    }
}
pub fn control_frame(json: &str) -> Vec<u8> {
    let body = json.as_bytes();
    let mut out = Vec::with_capacity(body.len() + 5);
    write_varint(&mut out, body.len() as u32);
    out.extend_from_slice(body);
    out
}

/// One reply: a single unsigned byte of length, then that much JSON.
async fn read_reply(recv: &mut RecvStream) -> Option<Value> {
    let mut len = [0u8; 1];
    recv.read_exact(&mut len).await.ok()?;
    let want = len[0] as usize;
    if want == 0 { return Some(Value::Null); }
    let mut body = vec![0u8; want.min(MAX_REPLY)];
    recv.read_exact(&mut body).await.ok()?;
    Some(serde_json::from_slice(&body).unwrap_or_else(|_| json!({ "kind": "__unparseable" })))
}

fn take_varint(buf: &[u8], at: &mut usize) -> Option<u32> {
    let mut value: u32 = 0;
    for i in 0..5 {
        let byte = *buf.get(*at + i)?;
        value |= ((byte & 0x7f) as u32) << (7 * i);
        if byte & 0x80 == 0 { *at += i + 1; return Some(value); }
    }
    None
}

/// Who arrived, read off the handshake a player's stream opens with.
pub fn peek_handshake(buf: &[u8]) -> Option<(String, &'static str)> {
    let mut at = 0usize;
    let _total = take_varint(buf, &mut at)?;
    if take_varint(buf, &mut at)? != 0 { return None; }
    let _protocol = take_varint(buf, &mut at)?;
    let addr_len = take_varint(buf, &mut at)? as usize;
    let addr = buf.get(at..at + addr_len)?;
    at += addr_len;
    at = at.checked_add(2)?;
    let state = take_varint(buf, &mut at)?;
    let mut address = String::from_utf8_lossy(addr).to_string();
    for marker in ["\0FML3\0", "\0FML2\0", "\0FML\0"] {
        if let Some(stripped) = address.strip_suffix(marker) { address = stripped.to_string(); break; }
    }
    Some((address, if state == 1 { "status" } else { "login" }))
}

async fn serve_player(mut send: SendStream, mut recv: RecvStream, local_port: u16, emit: Emit) {
    let mut opening = Vec::new();
    let mut chunk = [0u8; 2048];
    for _ in 0..4 {
        match recv.read(&mut chunk).await {
            Ok(Some(0)) | Ok(None) => break,
            Ok(Some(n)) => {
                opening.extend_from_slice(&chunk[..n]);
                if peek_handshake(&opening).is_some() || opening.len() >= 512 { break; }
            }
            Err(_) => return,
        }
    }
    match peek_handshake(&opening) {
        Some((address, state)) => emit(json!({ "type": "player", "state": state, "address": address })),
        None => emit(json!({ "type": "player", "state": "unknown" })),
    }
    let target: SocketAddr = ([127, 0, 0, 1], local_port).into();
    let mut game = match TcpStream::connect(target).await {
        Ok(s) => s,
        Err(e) => {
            emit(json!({ "type": "refused", "error": format!("the game is not listening on {local_port}: {e}") }));
            let _ = send.finish();
            return;
        }
    };
    let _ = game.set_nodelay(true);
    if !opening.is_empty() && game.write_all(&opening).await.is_err() { return; }
    let joined = tokio::io::join(recv, send);
    let mut joined = std::pin::pin!(joined);
    let _ = tokio::io::copy_bidirectional(&mut *joined, &mut game).await;
}

#[allow(deprecated)]
/// The public roots, plus one more authority when asked (a self-hosted
/// relay, or a test); verification is never turned off.
fn client_config(extra_ca: Option<&str>) -> Result<ClientConfig, String> {
    let _ = rustls::crypto::ring::default_provider().install_default();
    let mut roots = rustls::RootCertStore::empty();
    roots.extend(webpki_roots::TLS_SERVER_ROOTS.iter().cloned());
    if let Some(path) = extra_ca {
        let pem = std::fs::read(path).map_err(|e| format!("{path} could not be read: {e}"))?;
        let mut added = 0usize;
        for cert in rustls_pemfile::certs(&mut pem.as_slice()) {
            let c = cert.map_err(|e| format!("{path} is not a certificate: {e}"))?;
            if roots.add(c).is_ok() { added += 1; }
        }
        if added == 0 { return Err(format!("{path} held no certificates")); }
    }
    let mut crypto = rustls::ClientConfig::builder().with_root_certificates(roots).with_no_client_auth();
    crypto.alpn_protocols = vec![b"quiclime".to_vec()];
    let quic = quinn::crypto::rustls::QuicClientConfig::try_from(crypto).map_err(|e| format!("TLS could not be set up: {e}"))?;
    let mut config = ClientConfig::new(Arc::new(quic));
    let mut transport = TransportConfig::default();
    transport.max_concurrent_bidi_streams(512u32.into());
    transport.max_concurrent_uni_streams(0u32.into());
    transport.keep_alive_interval(Some(Duration::from_secs(5)));
    transport.max_idle_timeout(Some(Duration::from_secs(15).try_into().unwrap()));
    config.transport_config(Arc::new(transport));
    Ok(config)
}

/// Dials `relay`, asks for a hostname and serves players on `local_port`
/// until the connection ends. Everything that happens goes to `emit`.
pub async fn run(relay: String, sni: String, local_port: u16, extra_ca: Option<String>, emit: Emit) -> Result<(), String> {
    let addr = tokio::net::lookup_host(&relay).await.map_err(|e| format!("{relay} could not be looked up: {e}"))?
        .next().ok_or_else(|| format!("{relay} resolved to nothing"))?;
    let bind: SocketAddr = if addr.is_ipv6() { "[::]:0".parse().unwrap() } else { "0.0.0.0:0".parse().unwrap() };
    let mut endpoint = Endpoint::client(bind).map_err(|e| format!("no local UDP socket: {e}"))?;
    endpoint.set_default_client_config(client_config(extra_ca.as_deref())?);
    let connection: Connection = endpoint.connect(addr, &sni).map_err(|e| format!("could not start the connection: {e}"))?
        .await.map_err(|e| format!("the relay refused the connection: {e}"))?;
    emit(json!({ "type": "connected", "relay": relay }));
    let (send, mut recv) = connection.open_bi().await.map_err(|e| format!("the control stream could not be opened: {e}"))?;
    let send = Arc::new(Mutex::new(send));
    {
        let mut first = control_frame(PROBE);
        first.extend_from_slice(&control_frame(REQUEST_DOMAIN));
        send.lock().await.write_all(&first).await.map_err(|e| format!("the relay would not take the request: {e}"))?;
    }
    let missed = Arc::new(std::sync::atomic::AtomicU32::new(0));
    {
        let (send, missed, connection) = (send.clone(), missed.clone(), connection.clone());
        tokio::spawn(async move {
            let mut ticker = tokio::time::interval(KEEPALIVE);
            ticker.tick().await;
            loop {
                ticker.tick().await;
                if missed.load(std::sync::atomic::Ordering::Relaxed) >= MISSED_ALLOWED { connection.close(0u32.into(), b"relay stopped answering"); return; }
                if send.lock().await.write_all(&control_frame(PROBE)).await.is_err() { return; }
                missed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        });
    }
    {
        let (missed, connection, emit) = (missed.clone(), connection.clone(), emit.clone());
        tokio::spawn(async move {
            loop {
                match read_reply(&mut recv).await {
                    Some(value) => {
                        missed.store(0, std::sync::atomic::Ordering::Relaxed);
                        match value.get("kind").and_then(|k| k.as_str()) {
                            Some("domain_assignment_complete") => emit(json!({ "type": "domain", "domain": value.get("domain").and_then(|d| d.as_str()).unwrap_or("") })),
                            Some("has_capabilities") => emit(json!({ "type": "capabilities", "caps": value.get("caps").cloned().unwrap_or(json!([])) })),
                            Some("request_message_broadcast") => emit(json!({ "type": "broadcast", "message": value.get("message").and_then(|m| m.as_str()).unwrap_or("") })),
                            Some("ticket_registered") => emit(json!({ "type": "ticket_registered" })),
                            Some(other) => emit(json!({ "type": "control", "kind": other })),
                            None => {}
                        }
                    }
                    None => { connection.close(0u32.into(), b"control stream ended"); return; }
                }
            }
        });
    }
    loop {
        match connection.accept_bi().await {
            Ok((s, r)) => { tokio::spawn(serve_player(s, r, local_port, emit.clone())); }
            Err(e) => { emit(json!({ "type": "closed", "reason": e.to_string() })); return Ok(()); }
        }
    }
}

fn arg(args: &[String], name: &str) -> Option<String> { args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned() }

/// The app started as the e4mc helper (`--quiclime --relay host:port
/// --local-port n [--detached] [--sni name] [--ca file]`): runs the share,
/// one JSON object per line on stdout, and returns the exit code. None when
/// the arguments are not the helper's, and the app should start as itself.
pub fn helper_main(args: &[String]) -> Option<i32> {
    if !args.iter().any(|a| a == "--quiclime") { return None; }
    let out = |v: Value| { use std::io::Write; println!("{v}"); let _ = std::io::stdout().flush(); };
    let fail = |m: String| { out(json!({ "type": "error", "error": m })); Some(1) };
    let Some(relay) = arg(args, "--relay") else { return fail("no --relay was given".into()) };
    let Some(local_port) = arg(args, "--local-port").and_then(|p| p.parse::<u16>().ok()).filter(|p| *p > 0) else { return fail("no usable --local-port was given".into()) };
    let sni = arg(args, "--sni").unwrap_or_else(|| relay.rsplit_once(':').map(|(h, _)| h.to_string()).unwrap_or_else(|| relay.clone()));
    let detached = args.iter().any(|a| a == "--detached");
    let rt = match tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build() { Ok(r) => r, Err(e) => return fail(e.to_string()) };
    let code = rt.block_on(async move {
        if !detached {
            // Stdin closing means whoever started it has gone.
            std::thread::spawn(|| {
                use std::io::Read;
                let mut stdin = std::io::stdin();
                let mut buf = [0u8; 256];
                loop { match stdin.read(&mut buf) { Ok(0) | Err(_) => std::process::exit(0), Ok(_) => {} } }
            });
        }
        match run(relay, sni, local_port, arg(args, "--ca"), Arc::new(out)).await { Ok(()) => 0, Err(e) => { out(json!({ "type": "error", "error": e })); 1 } }
    });
    Some(code)
}

/// The relay to dial: the broker's answer, checked, or the fixed one.
pub async fn pick_relay() -> Value {
    let r: anyhow::Result<Value> = async {
        let res = crate::http::CLIENT.get(BROKER_URL).header("accept", "application/json").timeout(Duration::from_secs(8)).send().await?;
        if !res.status().is_success() { anyhow::bail!("the broker said HTTP {}", res.status().as_u16()); }
        let j: Value = res.json().await?;
        let host = j["host"].as_str().filter(|h| !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-')).ok_or_else(|| anyhow::anyhow!("the broker named no usable relay"))?;
        let port = j["port"].as_u64().filter(|p| *p > 0 && *p < 65536).ok_or_else(|| anyhow::anyhow!("the broker named no usable port"))?;
        Ok(json!({ "host": host, "port": port, "id": j["id"], "from": "broker" }))
    }.await;
    r.unwrap_or_else(|e| json!({ "host": FALLBACK_RELAY.0, "port": FALLBACK_RELAY.1, "id": null, "from": "fallback", "why": e.to_string() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn frames_and_handshakes() {
        assert_eq!(control_frame(PROBE)[0] as usize, PROBE.len());
        let mut long = vec![];
        write_varint(&mut long, 300);
        assert_eq!(long, vec![0xac, 0x02]);
        // A handshake: length, id 0, protocol 769, "abc.e4mc.link", port, state 2.
        let mut p = vec![0x00];
        write_varint(&mut p, 769);
        p.push(13); p.extend_from_slice(b"abc.e4mc.link"); p.extend_from_slice(&[0x63, 0xdd]); p.push(2);
        let mut pkt = vec![];
        write_varint(&mut pkt, p.len() as u32);
        pkt.extend_from_slice(&p);
        assert_eq!(peek_handshake(&pkt), Some(("abc.e4mc.link".into(), "login")));
    }
}
