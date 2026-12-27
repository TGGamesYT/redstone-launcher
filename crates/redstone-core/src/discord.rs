//! Discord Rich Presence over Discord's local IPC socket (a Unix socket, or a
//! named pipe on Windows), as the discord-rpc package did for the Electron
//! launcher: a handshake with the app's client id, then SET_ACTIVITY frames.
//! Each frame is a little-endian opcode and length followed by JSON.
//!
//! A thread owns the connection. It retries every few seconds while Discord
//! is not running and sends the newest activity whenever it changes.

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::time::Duration;

const CLIENT_ID: &str = "1413838664185679892";

enum Msg { Enabled(bool), Activity(String, String) }

pub struct Presence { tx: Sender<Msg> }

trait Pipe: Read + Write + Send {}
impl<T: Read + Write + Send> Pipe for T {}

#[cfg(unix)]
fn connect() -> Option<Box<dyn Pipe>> {
    let mut dirs: Vec<std::path::PathBuf> = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].iter()
        .filter_map(|k| std::env::var_os(k)).map(Into::into).collect();
    dirs.push("/tmp".into());
    for d in dirs {
        for sub in ["", "app/com.discordapp.Discord", "snap.discord", ".flatpak/com.discordapp.Discord/xdg-run"] {
            for i in 0..10 {
                let p = d.join(sub).join(format!("discord-ipc-{i}"));
                if let Ok(s) = std::os::unix::net::UnixStream::connect(&p) {
                    let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
                    return Some(Box::new(s));
                }
            }
        }
    }
    None
}

#[cfg(windows)]
fn connect() -> Option<Box<dyn Pipe>> {
    for i in 0..10 {
        if let Ok(f) = std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\?\pipe\discord-ipc-{i}")) {
            return Some(Box::new(f));
        }
    }
    None
}

#[cfg(not(any(unix, windows)))]
fn connect() -> Option<Box<dyn Pipe>> { None }

fn frame(p: &mut dyn Pipe, op: u32, body: &Value) -> std::io::Result<Value> {
    let data = serde_json::to_vec(body)?;
    let mut buf = Vec::with_capacity(8 + data.len());
    buf.extend_from_slice(&op.to_le_bytes());
    buf.extend_from_slice(&(data.len() as u32).to_le_bytes());
    buf.extend_from_slice(&data);
    p.write_all(&buf)?;
    p.flush()?;
    let mut head = [0u8; 8];
    p.read_exact(&mut head)?;
    let op = u32::from_le_bytes(head[..4].try_into().unwrap());
    let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
    if len > 1 << 20 { return Err(std::io::Error::other("frame too large")); }
    let mut body = vec![0u8; len];
    p.read_exact(&mut body)?;
    if op == 2 { return Err(std::io::Error::other("closed by Discord")); }
    Ok(serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// Discord's answer: `evt: "ERROR"` when it did not take it.
fn set(p: &mut dyn Pipe, activity: Value) -> std::io::Result<Value> {
    frame(p, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": uuid::Uuid::new_v4().to_string() }))
}

impl Presence {
    /// Starts the thread. Nothing connects until it is enabled.
    pub fn start(log: impl Fn(&str) + Send + 'static) -> Self {
        let (tx, rx) = channel::<Msg>();
        let started = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        std::thread::Builder::new().name("discord-presence".into()).spawn(move || {
            let mut enabled = false;
            let mut want = ("In launcher".to_string(), "Idle".to_string());
            let mut sent: Option<(String, String)> = None;
            let mut pipe: Option<Box<dyn Pipe>> = None;
            // Discord takes five activity updates in twenty seconds and turns
            // the rest away (an ERROR reply). Those were counted as sent, so a
            // status changed a few times in a row stayed on the wrong one
            // until it changed again. Now they wait their turn, and only the
            // newest is sent.
            let mut times: std::collections::VecDeque<std::time::Instant> = Default::default();
            const PER: usize = 5;
            const WINDOW: Duration = Duration::from_secs(20);
            let mut retry_at: Option<std::time::Instant> = None;
            loop {
                let now = std::time::Instant::now();
                while times.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) { times.pop_front(); }
                let owed = enabled && pipe.is_some() && sent.as_ref() != Some(&want);
                let wait = if owed && retry_at.is_some_and(|r| r > now) {
                    retry_at.unwrap().saturating_duration_since(now).max(Duration::from_millis(50))
                } else if owed && times.len() >= PER {
                    (times[0] + WINDOW).saturating_duration_since(now).max(Duration::from_millis(50))
                } else if owed {
                    Duration::from_millis(0)
                } else if enabled && pipe.is_none() { Duration::from_secs(15) } else { Duration::from_secs(3600) };
                let mut take = |m: Msg| match m { Msg::Enabled(e) => enabled = e, Msg::Activity(d, s) => want = (d, s) };
                if !wait.is_zero() {
                    match rx.recv_timeout(wait) {
                        Ok(m) => take(m),
                        Err(RecvTimeoutError::Timeout) => {}
                        Err(RecvTimeoutError::Disconnected) => return,
                    }
                }
                // Whatever else came meanwhile: only the newest matters.
                while let Ok(m) = rx.try_recv() { take(m); }
                if !enabled {
                    if let Some(mut p) = pipe.take() { let _ = set(p.as_mut(), Value::Null); log("[Discord RPC] Disconnected"); }
                    sent = None;
                    continue;
                }
                if pipe.is_none() {
                    let Some(mut p) = connect() else { continue };
                    match frame(p.as_mut(), 0, &json!({ "v": 1, "client_id": CLIENT_ID })) {
                        Ok(_) => { log("[Discord RPC] Connected"); pipe = Some(p); sent = None; }
                        Err(e) => { log(&format!("[Discord RPC] Not connected: {e}")); continue; }
                    }
                }
                let now = std::time::Instant::now();
                while times.front().is_some_and(|t| now.duration_since(*t) >= WINDOW) { times.pop_front(); }
                if sent.as_ref() != Some(&want) && times.len() < PER && !retry_at.is_some_and(|r| r > now) {
                    let a = json!({ "details": want.0, "state": want.1, "timestamps": { "start": started }, "instance": false });
                    times.push_back(now);
                    match set(pipe.as_mut().unwrap().as_mut(), a) {
                        Err(e) => {
                            log(&format!("[Discord RPC] Lost the connection: {e}"));
                            pipe = None;
                        }
                        Ok(reply) if reply["evt"] == "ERROR" => {
                            // Turned away (too many too fast): tried again when allowed.
                            log(&format!("[Discord RPC] Not taken: {}", reply["data"]["message"].as_str().unwrap_or("error")));
                            retry_at = Some(now + Duration::from_secs(3));
                        }
                        Ok(_) => { sent = Some(want.clone()); retry_at = None; }
                    }
                }
            }
        }).expect("thread");
        Presence { tx }
    }

    pub fn set_enabled(&self, on: bool) { let _ = self.tx.send(Msg::Enabled(on)); }
    pub fn set_activity(&self, details: &str, state: &str) { let _ = self.tx.send(Msg::Activity(details.into(), state.into())); }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::{Read, Write};

    /// A Discord that turns the first activity away: what it ends up showing
    /// is the newest one asked for, and none older is sent after it.
    #[test]
    fn newest_status_arrives_after_a_refusal() {
        let dir = std::env::temp_dir().join(format!("rl-discord-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::env::set_var("XDG_RUNTIME_DIR", &dir);
        let listener = std::os::unix::net::UnixListener::bind(dir.join("discord-ipc-0")).unwrap();
        let shown = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let shown2 = shown.clone();
        std::thread::spawn(move || {
            let (mut s, _) = listener.accept().unwrap();
            let mut n = 0;
            loop {
                let mut head = [0u8; 8];
                if s.read_exact(&mut head).is_err() { return; }
                let len = u32::from_le_bytes(head[4..].try_into().unwrap()) as usize;
                let mut body = vec![0u8; len];
                s.read_exact(&mut body).unwrap();
                let v: Value = serde_json::from_slice(&body).unwrap();
                let reply = if v["cmd"] == "SET_ACTIVITY" {
                    n += 1;
                    if n == 1 { json!({ "evt": "ERROR", "data": { "message": "rate limited" } }) }
                    else { shown2.lock().unwrap().push(v["args"]["activity"]["details"].as_str().unwrap_or("").to_string()); json!({ "evt": null }) }
                } else { json!({ "evt": "READY" }) };
                let data = serde_json::to_vec(&reply).unwrap();
                let mut out = 1u32.to_le_bytes().to_vec();
                out.extend_from_slice(&(data.len() as u32).to_le_bytes());
                out.extend_from_slice(&data);
                s.write_all(&out).unwrap();
            }
        });
        let p = Presence::start(|_| {});
        p.set_enabled(true);
        p.set_activity("A", "a");
        std::thread::sleep(Duration::from_millis(300));
        p.set_activity("B", "b");
        p.set_activity("C", "c");
        std::thread::sleep(Duration::from_millis(4500));
        let got = shown.lock().unwrap().clone();
        assert_eq!(got.last().map(String::as_str), Some("C"), "shown: {got:?}");
        assert!(!got.contains(&"A".to_string()) && !got.contains(&"B".to_string()), "older sent: {got:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
