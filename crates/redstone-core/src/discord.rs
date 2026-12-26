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

fn set(p: &mut dyn Pipe, activity: Value) -> std::io::Result<()> {
    frame(p, 1, &json!({ "cmd": "SET_ACTIVITY", "args": { "pid": std::process::id(), "activity": activity }, "nonce": uuid::Uuid::new_v4().to_string() })).map(|_| ())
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
            loop {
                match rx.recv_timeout(Duration::from_secs(if enabled && pipe.is_none() { 15 } else { 3600 })) {
                    Ok(Msg::Enabled(e)) => enabled = e,
                    Ok(Msg::Activity(d, s)) => want = (d, s),
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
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
                if sent.as_ref() != Some(&want) {
                    let a = json!({ "details": want.0, "state": want.1, "timestamps": { "start": started }, "instance": false });
                    if let Err(e) = set(pipe.as_mut().unwrap().as_mut(), a) {
                        log(&format!("[Discord RPC] Lost the connection: {e}"));
                        pipe = None;
                        continue;
                    }
                    sent = Some(want.clone());
                }
            }
        }).expect("thread");
        Presence { tx }
    }

    pub fn set_enabled(&self, on: bool) { let _ = self.tx.send(Msg::Enabled(on)); }
    pub fn set_activity(&self, details: &str, state: &str) { let _ = self.tx.send(Msg::Activity(details.into(), state.into())); }
}
