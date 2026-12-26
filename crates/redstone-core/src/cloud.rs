//! Cloud sync through the person's own Google Drive: what the Electron
//! launcher's cloud-*.js files do, in the same formats, so either launcher
//! reads what the other wrote.
//!
//! - `crypto`: the accounts file sealed with AES-256-GCM under a key made
//!   (HKDF-SHA256) from a half kept by the relay and a half kept in the Drive.
//! - `google`: signing in (PKCE, a one-off loopback page), refreshing, revoking.
//! - `Drive`: the launcher's folder in it (drive.file scope).
//! - `Syncer`: a manifest of what is there, at which version, from which computer.
//! - packs of instances (mods recorded by hash, settings carried) and worlds.
//! - locks: which computer has a world open.
//! - the merges of settings, accounts, themes and skins.

use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};
use sha2::Digest;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;

fn now() -> i64 { crate::profiles::now_ms() }
fn re(s: &str) -> regex::Regex { regex::Regex::new(s).unwrap() }
fn st(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), o => o.to_string() } }
pub fn sha256_hex(b: &[u8]) -> String { hex::encode(sha2::Sha256::digest(b)) }
fn rand_bytes(n: usize) -> Vec<u8> { use rand::RngCore; let mut v = vec![0u8; n]; rand::thread_rng().fill_bytes(&mut v); v }
fn b64url(b: &[u8]) -> String { use base64::Engine; base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b) }

// ── crypto ─────────────────────────────────────────────────────────────────

pub const SCHEME: &str = "rl-cloud-v1";

pub fn new_drive_half() -> String { hex::encode(rand_bytes(32)) }

fn half(s: &str, what: &str) -> Result<Vec<u8>> {
    let s = s.trim();
    if s.len() != 64 || !s.chars().all(|c| c.is_ascii_hexdigit()) { bail!("The {what} is not a key."); }
    Ok(hex::decode(s)?)
}

pub fn key_for(relay_half: &str, drive_half: &str, kind: &str) -> Result<[u8; 32]> {
    if kind.is_empty() { bail!("Nothing says what this key is for."); }
    let mut ikm = half(relay_half, "relay's key half")?;
    ikm.extend(half(drive_half, "Drive key half")?);
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(format!("{SCHEME}:{kind}").as_bytes()), &ikm);
    let mut out = [0u8; 32];
    hk.expand(format!("{SCHEME}:key:{kind}").as_bytes(), &mut out).map_err(|_| anyhow!("key derivation failed"))?;
    Ok(out)
}

/// [header length][header json][nonce 12][tag 16][ciphertext], the header as additional data.
pub fn seal(relay_half: &str, drive_half: &str, kind: &str, plain: &[u8]) -> Result<Vec<u8>> {
    use aes_gcm::{aead::{Aead, KeyInit, Payload}, Aes256Gcm, Nonce};
    let key = key_for(relay_half, drive_half, kind)?;
    let nonce = rand_bytes(12);
    let header = serde_json::to_vec(&json!({ "scheme": SCHEME, "kind": kind }))?;
    if header.len() > 255 { bail!("That kind of thing has too long a name."); }
    let ct = Aes256Gcm::new_from_slice(&key)?.encrypt(Nonce::from_slice(&nonce), Payload { msg: plain, aad: &header }).map_err(|_| anyhow!("could not seal"))?;
    let (body, tag) = ct.split_at(ct.len() - 16);
    let mut out = vec![header.len() as u8];
    out.extend(&header); out.extend(&nonce); out.extend(tag); out.extend(body);
    Ok(out)
}

pub fn open(relay_half: &str, drive_half: &str, kind: Option<&str>, sealed: &[u8]) -> Result<Vec<u8>> {
    use aes_gcm::{aead::{Aead, KeyInit, Payload}, Aes256Gcm, Nonce};
    if sealed.len() < 29 { bail!("That is not a synced file."); }
    let at = 1 + sealed[0] as usize;
    if sealed.len() < at + 28 { bail!("That is not a synced file."); }
    let header = &sealed[1..at];
    let said: Value = serde_json::from_slice(header).map_err(|_| anyhow!("That is not a synced file."))?;
    if said["scheme"] != SCHEME { bail!("This was written by a different version ({}).", st(&said["scheme"])); }
    let skind = st(&said["kind"]);
    if let Some(k) = kind { if skind != k { bail!("That is a {skind} file, not a {k} one."); } }
    let (nonce, tag, body) = (&sealed[at..at + 12], &sealed[at + 12..at + 28], &sealed[at + 28..]);
    let key = key_for(relay_half, drive_half, &skind)?;
    let mut ct = body.to_vec();
    ct.extend(tag);
    Aes256Gcm::new_from_slice(&key)?.decrypt(Nonce::from_slice(nonce), Payload { msg: &ct, aad: header })
        .map_err(|_| anyhow!("This could not be opened with the keys for this account."))
}

// ── Google ─────────────────────────────────────────────────────────────────

#[derive(Clone, Debug)]
pub struct Client { pub id: String, pub secret: String }
pub struct Tokens { pub refresh: Option<String>, pub access: String, pub id_token: Option<String>, pub expires_at: i64 }

const TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
const SCOPES: &str = "openid https://www.googleapis.com/auth/drive.file https://www.googleapis.com/auth/userinfo.email";

async fn post_form(form: &[(&str, &str)]) -> Result<Value> {
    let r = crate::http::CLIENT.post(TOKEN_URL).form(form).send().await?;
    let ok = r.status().is_success();
    let text = r.text().await.unwrap_or_default();
    let j: Value = serde_json::from_str(&text).unwrap_or(Value::Null);
    if !ok { bail!("Google said: {}", j["error_description"].as_str().or(j["error"].as_str()).map(String::from).unwrap_or_else(|| text.chars().take(200).collect())); }
    Ok(j)
}
fn tokens(j: &Value) -> Tokens {
    Tokens { refresh: j["refresh_token"].as_str().map(String::from), access: st(&j["access_token"]), id_token: j["id_token"].as_str().map(String::from),
        expires_at: now() + j["expires_in"].as_i64().filter(|x| *x > 0).unwrap_or(3600) * 1000 }
}

fn done_page(title: &str, body: &str) -> String {
    format!("<!doctype html><html><head><meta charset=\"utf-8\">\n<title>{title}</title><style>\n html,body{{height:100%;margin:0;display:flex;align-items:center;justify-content:center;\n  background:#141414;color:#eee;font:16px/1.5 system-ui,sans-serif;text-align:center}}\n div{{max-width:28rem;padding:2rem}}h1{{font-size:1.3rem;margin:0 0 .5rem}}p{{opacity:.75;margin:0}}\n</style></head><body><div><h1>{title}</h1><p>{body}</p></div></body></html>")
}

/// Signs in through the browser: Google sends the browser back to a page on
/// this computer with the code.
pub async fn sign_in(client: &Client, open_browser: impl Fn(&str) -> bool) -> Result<(Tokens, Option<String>)> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let verifier = b64url(&rand_bytes(64));
    let challenge = b64url(&sha2::Sha256::digest(verifier.as_bytes()));
    let state = b64url(&rand_bytes(24));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let redirect = format!("http://127.0.0.1:{}", listener.local_addr()?.port());
    let mut u = url::Url::parse("https://accounts.google.com/o/oauth2/v2/auth")?;
    u.query_pairs_mut().extend_pairs([("client_id", client.id.as_str()), ("redirect_uri", &redirect), ("response_type", "code"), ("scope", SCOPES),
        ("code_challenge", &challenge), ("code_challenge_method", "S256"), ("state", &state), ("access_type", "offline"), ("prompt", "consent")]);
    if !open_browser(u.as_str()) { bail!("The browser could not be opened."); }
    let wait = async {
        loop {
            let (mut sock, _) = listener.accept().await?;
            let mut buf = vec![0u8; 8192];
            let n = sock.read(&mut buf).await.unwrap_or(0);
            let head = String::from_utf8_lossy(&buf[..n]).into_owned();
            let path = head.split_whitespace().nth(1).unwrap_or("").to_string();
            let reply = |code: u16, t: &str, b: &str| { let body = done_page(t, b); format!("HTTP/1.1 {code} OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()) };
            let Ok(q) = url::Url::parse(&format!("http://127.0.0.1{path}")) else { continue };
            if q.path() != "/" { let _ = sock.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n").await; continue; }
            let get = |k: &str| q.query_pairs().find(|(a, _)| a == k).map(|(_, v)| v.into_owned());
            if get("state").as_deref() != Some(&state) { let _ = sock.write_all(reply(400, "That did not come from here", "Start signing in again from the launcher.").as_bytes()).await; continue; }
            if let Some(e) = get("error") {
                let _ = sock.write_all(reply(200, "Not signed in", "You can close this tab.").as_bytes()).await;
                bail!(if e == "access_denied" { "You did not give the launcher access.".to_string() } else { format!("Google said: {e}") });
            }
            let Some(code) = get("code") else { let _ = sock.write_all(reply(400, "Something is missing", "Start signing in again from the launcher.").as_bytes()).await; continue };
            let _ = sock.write_all(reply(200, "Signed in", "You can close this tab and go back to the launcher.").as_bytes()).await;
            return Ok::<String, anyhow::Error>(code);
        }
    };
    let code = tokio::time::timeout(std::time::Duration::from_secs(300), wait).await.map_err(|_| anyhow!("Signing in took too long."))??;
    let mut form = vec![("code", code.as_str()), ("client_id", client.id.as_str()), ("code_verifier", verifier.as_str()), ("grant_type", "authorization_code"), ("redirect_uri", redirect.as_str())];
    if !client.secret.is_empty() { form.push(("client_secret", client.secret.as_str())); }
    let t = tokens(&post_form(&form).await?);
    if t.refresh.is_none() { bail!("Google did not send a refresh token. Remove the launcher at myaccount.google.com/permissions and sign in again."); }
    let email = email_of(&t.access).await.ok().flatten();
    Ok((t, email))
}

pub async fn refresh(client: &Client, refresh_token: &str) -> Result<Tokens> {
    let mut form = vec![("client_id", client.id.as_str()), ("refresh_token", refresh_token), ("grant_type", "refresh_token")];
    if !client.secret.is_empty() { form.push(("client_secret", client.secret.as_str())); }
    Ok(tokens(&post_form(&form).await?))
}

pub async fn email_of(access: &str) -> Result<Option<String>> {
    let r = crate::http::CLIENT.get("https://www.googleapis.com/oauth2/v3/userinfo").bearer_auth(access).send().await?;
    if !r.status().is_success() { bail!("Google said {} when asked who this is.", r.status().as_u16()); }
    Ok(r.json::<Value>().await?["email"].as_str().map(String::from))
}

pub async fn revoke(refresh_token: &str) {
    let _ = crate::http::CLIENT.post(format!("https://oauth2.googleapis.com/revoke?token={}", urlencoding::encode(refresh_token))).header("Content-Type", "application/x-www-form-urlencoded").send().await;
}

// ── Drive ──────────────────────────────────────────────────────────────────

pub type TokenFn = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<String>> + Send>> + Send + Sync>;

#[derive(Debug)]
pub struct DriveError { pub status: u16, pub msg: String }
impl std::fmt::Display for DriveError { fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result { f.write_str(&self.msg) } }
impl std::error::Error for DriveError {}
pub fn signed_out(e: &anyhow::Error) -> bool { e.downcast_ref::<DriveError>().map(|d| d.status == 401).unwrap_or(false) || e.to_string() == "Not signed in to Google." }

pub const ROOT_FOLDER: &str = "Redstone Launcher";
const FOLDER_MIME: &str = "application/vnd.google-apps.folder";
const API: &str = "https://www.googleapis.com/drive/v3";
const UPLOAD: &str = "https://www.googleapis.com/upload/drive/v3";
const RESUMABLE_OVER: usize = 4 * 1024 * 1024;
const CHUNK: usize = 8 * 1024 * 1024;

pub struct Drive { token: TokenFn, root: tokio::sync::Mutex<Option<String>> }

fn esc(s: &str) -> String { s.replace('\\', "\\\\").replace('\'', "\\'") }
fn q(s: &str) -> String { urlencoding::encode(s).into_owned() }

impl Drive {
    pub fn new(token: TokenFn) -> Self { Drive { token, root: Default::default() } }
    pub async fn forget_root(&self) { *self.root.lock().await = None; }

    async fn call(&self, method: reqwest::Method, url: &str, headers: &[(&str, String)], body: Option<Vec<u8>>) -> Result<reqwest::Response> {
        let mut r = crate::http::CLIENT.request(method, url).bearer_auth((self.token)().await?);
        for (k, v) in headers { r = r.header(*k, v); }
        if let Some(b) = body { r = r.body(b); }
        let res = r.send().await?;
        let status = res.status().as_u16();
        if status == 401 { return Err(DriveError { status, msg: "Google would not accept the sign-in.".into() }.into()); }
        if !res.status().is_success() {
            let why: String = res.text().await.unwrap_or_default().chars().take(300).collect();
            return Err(DriveError { status, msg: format!("Drive said {status}{}", if why.is_empty() { String::new() } else { format!(": {why}") }) }.into());
        }
        Ok(res)
    }
    async fn json(&self, url: &str) -> Result<Value> { Ok(self.call(reqwest::Method::GET, url, &[], None).await?.json().await?) }

    pub async fn folder(&self, name: &str, parent: &str) -> Result<String> {
        let found = self.json(&format!("{API}/files?q={}&fields=files(id,name)&pageSize=2", q(&format!("name='{}' and mimeType='{FOLDER_MIME}' and '{}' in parents and trashed=false", esc(name), esc(parent))))).await?;
        if let Some(id) = found["files"][0]["id"].as_str() { return Ok(id.into()); }
        let made: Value = self.call(reqwest::Method::POST, &format!("{API}/files?fields=id"), &[("Content-Type", "application/json".into())],
            Some(serde_json::to_vec(&json!({ "name": name, "mimeType": FOLDER_MIME, "parents": [parent] }))?)).await?.json().await?;
        Ok(st(&made["id"]))
    }
    pub async fn root(&self) -> Result<String> {
        let mut g = self.root.lock().await;
        if let Some(r) = g.as_ref() { return Ok(r.clone()); }
        let id = self.folder(ROOT_FOLDER, "root").await?;
        *g = Some(id.clone());
        Ok(id)
    }
    pub async fn list(&self, parent: &str) -> Result<Vec<Value>> {
        let mut out = vec![];
        let mut page = String::new();
        loop {
            let p = self.json(&format!("{API}/files?q={}&fields=nextPageToken,files(id,name,size,modifiedTime,mimeType,appProperties)&pageSize=200{}",
                q(&format!("'{}' in parents and trashed=false", esc(parent))), if page.is_empty() { String::new() } else { format!("&pageToken={}", q(&page)) })).await?;
            out.extend(p["files"].as_array().cloned().unwrap_or_default());
            page = st(&p["nextPageToken"]);
            if page.is_empty() { break; }
        }
        Ok(out)
    }
    pub async fn find(&self, parent: &str, name: &str) -> Result<Option<Value>> {
        let r = self.json(&format!("{API}/files?q={}&fields=files(id,name,size,modifiedTime,appProperties)&pageSize=2", q(&format!("name='{}' and '{}' in parents and trashed=false", esc(name), esc(parent))))).await?;
        Ok(r["files"].get(0).cloned())
    }
    pub async fn get(&self, id: &str) -> Result<Vec<u8>> { Ok(self.call(reqwest::Method::GET, &format!("{API}/files/{}?alt=media", q(id)), &[], None).await?.bytes().await?.to_vec()) }
    pub async fn remove(&self, id: &str) -> Result<()> { self.call(reqwest::Method::DELETE, &format!("{API}/files/{}", q(id)), &[], None).await?; Ok(()) }

    pub async fn put(&self, parent: &str, name: &str, body: &[u8], props: Value) -> Result<Value> {
        let existing = self.find(parent, name).await?;
        let meta = if existing.is_some() { json!({ "name": name, "appProperties": props }) } else { json!({ "name": name, "parents": [parent], "appProperties": props }) };
        let target = existing.as_ref().map(|e| format!("/{}", q(&st(&e["id"])))).unwrap_or_default();
        let method = if existing.is_some() { reqwest::Method::PATCH } else { reqwest::Method::POST };
        if body.len() <= RESUMABLE_OVER {
            let boundary = format!("rl{}{}", now(), hex::encode(rand_bytes(6)));
            let mut b = format!("--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{}\r\n--{boundary}\r\nContent-Type: application/octet-stream\r\n\r\n", meta).into_bytes();
            b.extend(body);
            b.extend(format!("\r\n--{boundary}--\r\n").as_bytes());
            return Ok(self.call(method, &format!("{UPLOAD}/files{target}?uploadType=multipart&fields=id,size,modifiedTime"), &[("Content-Type", format!("multipart/related; boundary={boundary}"))], Some(b)).await?.json().await?);
        }
        let start = self.call(method, &format!("{UPLOAD}/files{target}?uploadType=resumable&fields=id,size,modifiedTime"),
            &[("Content-Type", "application/json; charset=UTF-8".into()), ("X-Upload-Content-Length", body.len().to_string())], Some(serde_json::to_vec(&meta)?)).await?;
        let session = start.headers().get("location").and_then(|v| v.to_str().ok()).map(String::from).ok_or_else(|| anyhow!("Drive did not offer a resumable upload."))?;
        let mut at = 0;
        while at < body.len() {
            let end = (at + CHUNK).min(body.len());
            let res = crate::http::CLIENT.put(&session).header("Content-Range", format!("bytes {at}-{}/{}", end - 1, body.len())).body(body[at..end].to_vec()).send().await?;
            match res.status().as_u16() {
                200 | 201 => return Ok(res.json().await?),
                308 => {
                    let got = res.headers().get("range").and_then(|v| v.to_str().ok()).and_then(|r| re(r"bytes=0-(\d+)").captures(r).and_then(|c| c[1].parse::<usize>().ok()));
                    at = got.map(|g| g + 1).unwrap_or(end);
                }
                s => { let why: String = res.text().await.unwrap_or_default().chars().take(200).collect(); bail!("Drive said {s} part way through{}", if why.is_empty() { String::new() } else { format!(": {why}") }); }
            }
        }
        bail!("The upload ended without Drive saying it was done.")
    }
    pub async fn room(&self) -> Result<Value> {
        let a = self.json(&format!("{API}/about?fields=storageQuota,user(emailAddress)")).await?;
        let qd = &a["storageQuota"];
        let num = |v: &Value| v.as_str().and_then(|s| s.parse::<f64>().ok()).or(v.as_f64());
        Ok(json!({ "email": a["user"]["emailAddress"], "used": num(&qd["usage"]).unwrap_or(0.0), "limit": num(&qd["limit"]) }))
    }
}

// ── the manifest sync ──────────────────────────────────────────────────────

pub const SINGLE: [&str; 5] = ["settings", "themes", "servers", "accounts", "skins"];
const KEY_NOW: &str = "google-v1";
fn is_secret(kind: &str) -> bool { kind == "accounts" }
fn is_single(kind: &str) -> bool { SINGLE.contains(&kind) }
pub fn ext_for(kind: &str) -> &'static str { if is_secret(kind) { ".rlc" } else if kind == "worlds" { ".zip" } else { ".json" } }
pub fn readable_name(kind: &str, id: &str, name: &str) -> String {
    let src = if !name.is_empty() { name } else if !id.is_empty() { id } else { kind };
    let b: String = re(r"\s+").replace_all(&re(r#"[\\/:*?"<>|\x00-\x1f]+"#).replace_all(src, " "), " ").trim().chars().take(80).collect();
    format!("{}{}", if b.is_empty() { if id.is_empty() { kind } else { id } } else { &b }, ext_for(kind))
}
pub fn key_of(kind: &str, id: Option<&str>) -> String { if is_single(kind) { kind.into() } else { format!("{kind}/{}", id.unwrap_or("")) } }

pub type HalfFn = Arc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<String>> + Send>> + Send + Sync>;

pub struct Syncer {
    pub drive: Arc<Drive>,
    pub relay_half: HalfFn,
    pub legacy_half: HalfFn,
    pub device_id: String,
    pub device_name: String,
    drive_half: tokio::sync::Mutex<Option<String>>,
    folders: tokio::sync::Mutex<std::collections::HashMap<String, String>>,
    sealed_legacy: parking_lot::Mutex<std::collections::HashSet<String>>,
    opened_legacy: parking_lot::Mutex<std::collections::HashSet<String>>,
}

fn pretty(v: &Value) -> Vec<u8> { serde_json::to_string_pretty(v).unwrap_or_default().into_bytes() }

impl Syncer {
    pub fn new(drive: Arc<Drive>, relay_half: HalfFn, legacy_half: HalfFn, device_id: String, device_name: String) -> Self {
        Syncer { drive, relay_half, legacy_half, device_id, device_name, drive_half: Default::default(), folders: Default::default(), sealed_legacy: Default::default(), opened_legacy: Default::default() }
    }
    pub async fn reset(&self) { *self.drive_half.lock().await = None; self.folders.lock().await.clear(); self.drive.forget_root().await; }

    async fn folder_for(&self, kind: &str) -> Result<String> {
        let root = self.drive.root().await?;
        if is_single(kind) { return Ok(root); }
        let mut f = self.folders.lock().await;
        if let Some(id) = f.get(kind) { return Ok(id.clone()); }
        let id = self.drive.folder(kind, &root).await?;
        f.insert(kind.into(), id.clone());
        Ok(id)
    }

    pub async fn drive_half(&self) -> Result<String> {
        let mut g = self.drive_half.lock().await;
        if let Some(h) = g.as_ref() { return Ok(h.clone()); }
        let root = self.drive.root().await?;
        if let Some(f) = self.drive.find(&root, "key.json").await? {
            let said: Value = serde_json::from_slice(&self.drive.get(&st(&f["id"])).await?).unwrap_or(Value::Null);
            let h = said["half"].as_str().map(String::from).ok_or_else(|| anyhow!("key.json in the Drive folder is not readable. Nothing can be opened without it; take the folder out of the bin if it was deleted."))?;
            *g = Some(h.clone());
            return Ok(h);
        }
        let h = new_drive_half();
        let made = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true);
        self.drive.put(&root, "key.json", &pretty(&json!({ "half": h, "note": "Half of the key Redstone Launcher's synced data is encrypted with. The other half never leaves the launcher's relay. Deleting this makes everything in this folder unreadable, including on your other computers.", "made": made })), json!({})).await?;
        *g = Some(h.clone());
        Ok(h)
    }

    pub async fn seal(&self, kind: &str, plain: &[u8]) -> Result<Vec<u8>> {
        if !is_secret(kind) { return Ok(plain.to_vec()); }
        let dh = self.drive_half().await?;
        match (self.relay_half)().await {
            Ok(rh) => { self.sealed_legacy.lock().remove(kind); seal(&rh, &dh, kind, plain) }
            Err(e) => match (self.legacy_half)().await { Ok(lh) => { self.sealed_legacy.lock().insert(kind.into()); seal(&lh, &dh, kind, plain) } Err(_) => Err(e) },
        }
    }
    pub async fn open(&self, kind: &str, bytes: &[u8]) -> Result<Vec<u8>> {
        if !is_secret(kind) { return Ok(bytes.to_vec()); }
        let dh = self.drive_half().await?;
        let first = match (self.relay_half)().await { Ok(rh) => match open(&rh, &dh, Some(kind), bytes) { Ok(v) => return Ok(v), Err(e) => e }, Err(e) => e };
        let Ok(lh) = (self.legacy_half)().await else { return Err(first) };
        let out = open(&lh, &dh, Some(kind), bytes)?;
        self.opened_legacy.lock().insert(kind.into());
        Ok(out)
    }

    pub async fn read_manifest(&self) -> Result<Value> {
        let root = self.drive.root().await?;
        let empty = json!({ "version": 1, "items": {}, "devices": {} });
        let Some(f) = self.drive.find(&root, "manifest.json").await? else { return Ok(empty) };
        let mut got: Value = serde_json::from_slice(&self.drive.get(&st(&f["id"])).await?)?;
        if !got["items"].is_object() { got["items"] = json!({}); }
        if !got["devices"].is_object() { got["devices"] = json!({}); }
        if got["version"].is_null() { got["version"] = json!(1); }
        for k in SINGLE { for s in ["null", "undefined"] { got["items"].as_object_mut().unwrap().remove(&format!("{k}/{s}")); } }
        Ok(got)
    }
    async fn write_manifest(&self, mut m: Value) -> Result<Value> {
        let root = self.drive.root().await?;
        m["devices"][&self.device_id] = json!({ "name": if self.device_name.is_empty() { &self.device_id } else { &self.device_name }, "at": now() });
        self.drive.put(&root, "manifest.json", &pretty(&m), json!({ "kind": "manifest", "device": self.device_id })).await?;
        Ok(m)
    }

    pub async fn on_old_key(&self, kind: &str) -> Result<bool> {
        if !is_secret(kind) { return Ok(false); }
        let it = &self.read_manifest().await?["items"][key_of(kind, None)];
        Ok(!it.is_null() && it["key"] != KEY_NOW)
    }

    /// `base`: { version, hash } this computer last agreed with, if any.
    pub fn compare(mine: Option<&str>, theirs: &Value, base: &Value) -> Value {
        let t = theirs["version"].as_i64().unwrap_or(0);
        let (bv, bh) = if base.is_object() { (base["version"].as_i64().unwrap_or(0), base["hash"].as_str()) } else { (base.as_i64().unwrap_or(0), None) };
        let Some(mine) = mine else { return if t == 0 { json!({ "do": "nothing", "why": "there is nothing on either side" }) } else { json!({ "do": "pull", "why": "it is not on this computer" }) } };
        if t == 0 { return json!({ "do": "push", "why": "it is not in the Drive yet" }); }
        if theirs["hash"].as_str() == Some(mine) { return json!({ "do": "nothing", "why": "both sides are the same", "version": t }); }
        if bv == 0 && bh.is_none() { return json!({ "do": "pull", "first": true, "why": "this computer has not synced this before" }); }
        let i_changed = bh.map(|h| h != mine).unwrap_or(true);
        let they = t != bv;
        match (i_changed, they) {
            (false, false) => json!({ "do": "nothing", "why": "neither has changed" }),
            (false, true) => json!({ "do": "pull", "why": "it changed on another computer" }),
            (true, false) => json!({ "do": "push", "why": "it changed here" }),
            _ => json!({ "do": "conflict", "why": format!("it changed here and on {}", theirs["deviceName"].as_str().unwrap_or("another computer")), "mine": { "hash": mine }, "theirs": theirs }),
        }
    }

    pub async fn push(&self, kind: &str, id: Option<&str>, body: &[u8], name: Option<&str>, base: Option<&Value>) -> Result<Value> {
        let mut m = self.read_manifest().await?;
        let k = key_of(kind, id);
        let theirs = m["items"][&k].clone();
        let next = theirs["version"].as_i64().unwrap_or(0) + 1;
        let hash = sha256_hex(body);
        if let Some(b) = base {
            let bv = if b.is_object() { b["version"].as_i64().unwrap_or(0) } else { b.as_i64().unwrap_or(0) };
            if !theirs.is_null() && theirs["version"].as_i64() != Some(bv) {
                return Ok(json!({ "ok": false, "conflict": true, "theirs": theirs, "why": Self::compare(Some(&hash), &theirs, b)["why"] }));
            }
        }
        let folder = self.folder_for(kind).await?;
        let taken: Vec<String> = m["items"].as_object().unwrap().iter().filter(|(o, _)| **o != k).filter_map(|(_, v)| v["file"].as_str().map(String::from)).collect();
        let mut file = if is_single(kind) { format!("{kind}{}", ext_for(kind)) } else { readable_name(kind, id.unwrap_or(""), name.unwrap_or("")) };
        if taken.contains(&file) {
            let ext = ext_for(kind);
            let stem = file[..file.len() - ext.len()].to_string();
            let mut n = 2;
            while taken.contains(&format!("{stem} ({n}){ext}")) { n += 1; }
            file = format!("{stem} ({n}){ext}");
        }
        let was = theirs["file"].as_str().map(String::from);
        self.drive.put(&folder, &file, &self.seal(kind, body).await?, json!({ "kind": kind, "device": self.device_id, "version": next.to_string() })).await?;
        if let Some(w) = was.filter(|w| *w != file) { if let Ok(Some(old)) = self.drive.find(&folder, &w).await { let _ = self.drive.remove(&st(&old["id"])).await; } }
        let mut item = json!({ "kind": kind, "id": id.unwrap_or(kind), "version": next, "hash": hash, "size": body.len(), "name": name.or(id).unwrap_or(kind),
            "file": file, "at": now(), "deviceId": self.device_id, "deviceName": if self.device_name.is_empty() { &self.device_id } else { &self.device_name } });
        if is_secret(kind) && !self.sealed_legacy.lock().contains(kind) { item["key"] = json!(KEY_NOW); }
        m["items"][&k] = item;
        self.write_manifest(m).await?;
        Ok(json!({ "ok": true, "version": next, "hash": hash }))
    }

    /// Ok((bytes, version, meta, opened with the legacy key)) or the reason it is not there.
    pub async fn pull(&self, kind: &str, id: Option<&str>) -> Result<std::result::Result<(Vec<u8>, i64, Value, bool), Value>> {
        let m = self.read_manifest().await?;
        let theirs = m["items"][key_of(kind, id)].clone();
        if theirs.is_null() { return Ok(Err(json!({ "ok": false, "missing": true }))); }
        let folder = self.folder_for(kind).await?;
        let file = theirs["file"].as_str().map(String::from).unwrap_or_else(|| readable_name(kind, id.unwrap_or(""), theirs["name"].as_str().unwrap_or("")));
        let Some(f) = self.drive.find(&folder, &file).await? else { return Ok(Err(json!({ "ok": false, "missing": true, "inManifest": true }))) };
        let body = self.open(kind, &self.drive.get(&st(&f["id"])).await?).await?;
        if let Some(h) = theirs["hash"].as_str() { if sha256_hex(&body) != h { bail!("{} in the Drive is not what the manifest says it is.", st(&theirs["name"])); } }
        let legacy = self.opened_legacy.lock().contains(kind);
        Ok(Ok((body, theirs["version"].as_i64().unwrap_or(0), theirs, legacy)))
    }

    pub async fn list(&self) -> Result<Vec<Value>> {
        let m = self.read_manifest().await?;
        Ok(m["items"].as_object().unwrap().iter().map(|(k, v)| { let mut x = v.clone(); x["key"] = json!(k); x }).collect())
    }

    pub async fn unsync(&self, kind: &str, id: Option<&str>) -> Result<Value> {
        let mut m = self.read_manifest().await?;
        let k = key_of(kind, id);
        let it = m["items"][&k].clone();
        if it.is_null() { return Ok(json!({ "ok": true, "already": true })); }
        let folder = self.folder_for(kind).await?;
        let file = it["file"].as_str().map(String::from).unwrap_or_else(|| readable_name(kind, id.unwrap_or(""), it["name"].as_str().unwrap_or("")));
        if let Some(f) = self.drive.find(&folder, &file).await? { self.drive.remove(&st(&f["id"])).await?; }
        m["items"].as_object_mut().unwrap().remove(&k);
        self.write_manifest(m).await?;
        Ok(json!({ "ok": true }))
    }

    pub async fn unsync_all(&self) -> Result<Value> {
        let root = self.drive.root().await?;
        let m = self.read_manifest().await.unwrap_or(json!({ "items": {} }));
        let mut gone = 0;
        for k in m["items"].as_object().cloned().unwrap_or_default().keys() {
            let (kind, id) = k.split_once('/').map(|(a, b)| (a.to_string(), Some(b.to_string()))).unwrap_or((k.clone(), None));
            if self.unsync(&kind, id.as_deref()).await.is_ok() { gone += 1; }
        }
        for n in ["manifest.json", "key.json"] { if let Some(f) = self.drive.find(&root, n).await? { self.drive.remove(&st(&f["id"])).await?; } }
        for left in self.drive.list(&root).await.unwrap_or_default() { let _ = self.drive.remove(&st(&left["id"])).await; }
        let _ = self.drive.remove(&root).await;
        self.reset().await;
        Ok(json!({ "ok": true, "removed": gone }))
    }

    // ── locks ──
    async fn locks_folder(&self) -> Result<String> { let root = self.drive.root().await?; self.drive.folder("locks", &root).await }
    fn lock_file(key: &str) -> String { format!("{}.rlc", re(r"[^\w.-]+").replace_all(key, "_")) }
    pub async fn lock_who(&self, key: &str) -> Result<Value> {
        let Some(f) = self.drive.find(&self.locks_folder().await?, &Self::lock_file(key)).await? else { return Ok(Value::Null) };
        let claim: Value = match self.drive.get(&st(&f["id"])).await { Ok(b) => match self.open("lock", &b).await { Ok(p) => serde_json::from_slice(&p).unwrap_or(Value::Null), Err(_) => return Ok(Value::Null) }, Err(_) => return Ok(Value::Null) };
        if claim["deviceId"].is_null() { return Ok(Value::Null); }
        let mut c = claim.clone();
        c["stale"] = json!(now() - claim["at"].as_i64().unwrap_or(0) > 10 * 60 * 1000);
        c["mine"] = json!(claim["deviceId"] == self.device_id.as_str());
        Ok(c)
    }
    pub async fn lock_take(&self, key: &str, name: &str) -> Result<Value> {
        let was = self.lock_who(key).await?;
        let since = if was["mine"] == true { was["since"].as_i64().unwrap_or(now()) } else { now() };
        let claim = json!({ "deviceId": self.device_id, "deviceName": self.device_name, "name": if name.is_empty() { key } else { name }, "at": now(), "since": since });
        let sealed = self.seal("lock", &serde_json::to_vec(&claim)?).await?;
        self.drive.put(&self.locks_folder().await?, &Self::lock_file(key), &sealed, json!({ "kind": "lock", "device": self.device_id })).await?;
        Ok(json!({ "ok": true, "was": if !was.is_null() && was["mine"] != true && was["stale"] != true { was } else { Value::Null } }))
    }
    pub async fn lock_give(&self, key: &str) -> Result<Value> {
        let folder = self.locks_folder().await?;
        let Some(f) = self.drive.find(&folder, &Self::lock_file(key)).await? else { return Ok(json!({ "ok": true })) };
        let was = self.lock_who(key).await?;
        if !was.is_null() && was["mine"] != true { return Ok(json!({ "ok": false, "notMine": true })); }
        self.drive.remove(&st(&f["id"])).await?;
        Ok(json!({ "ok": true }))
    }
    pub async fn lock_all(&self) -> Result<Vec<Value>> {
        let mut out = vec![];
        for f in self.drive.list(&self.locks_folder().await?).await.unwrap_or_default() {
            let key = st(&f["name"]).trim_end_matches(".rlc").to_string();
            if let Ok(w) = self.lock_who(&key).await { if !w.is_null() { let mut x = w; x["key"] = json!(key); out.push(x); } }
        }
        Ok(out)
    }
}

// ── packs ──────────────────────────────────────────────────────────────────

const BY_HASH: [&str; 5] = ["mods", "resourcepacks", "shaderpacks", "datapacks", "plugins"];
const CARRIED: [&str; 5] = ["config", "defaultconfigs", "kubejs", "scripts", "emotes"];
const CARRIED_FILES: [&str; 4] = ["options.txt", "servers.dat", "optionsof.txt", "optionsshaders.txt"];
const NEVER: [&str; 11] = ["saves", "logs", "crash-reports", "screenshots", "versions", "assets", "libraries", "natives", ".fabric", ".mixin.out", "realms-persistence.json"];
const CARRY_LIMIT: u64 = 1024 * 1024;
const PACK_LIMIT: usize = 48 * 1024 * 1024;

fn walk(dir: &Path) -> Vec<String> {
    fn go(d: &Path, base: &Path, out: &mut Vec<String>) {
        let mut es: Vec<std::fs::DirEntry> = std::fs::read_dir(d).map(|r| r.flatten().collect()).unwrap_or_default();
        es.sort_by_key(|e| e.file_name());
        for e in es {
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() { go(&p, base, out); } else if ft.is_file() { out.push(p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/")); }
        }
    }
    let mut out = vec![];
    go(dir, dir, &mut out);
    out
}
fn gzip(b: &[u8]) -> Vec<u8> { use std::io::Write; let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()); let _ = e.write_all(b); e.finish().unwrap_or_default() }
fn gunzip(b: &[u8]) -> Result<Vec<u8>> { use std::io::Read; let mut out = vec![]; flate2::read::GzDecoder::new(b).read_to_end(&mut out)?; Ok(out) }
fn b64(b: &[u8]) -> String { use base64::Engine; base64::engine::general_purpose::STANDARD.encode(b) }
fn unb64(s: &str) -> Vec<u8> { use base64::Engine; base64::engine::general_purpose::STANDARD.decode(s).unwrap_or_default() }

/// An instance as a pack: mods and packs recorded by hash (fetched again on
/// the other side), its settings carried, everything else left behind.
pub fn pack_instance(profile: &Value, dir: &Path, carry: &dyn Fn(&Value) -> bool, worlds: &[String]) -> Value {
    let mut ws: Vec<String> = worlds.to_vec(); ws.sort(); ws.dedup();
    let mut pack = json!({ "pack": 1, "name": profile["name"].as_str().unwrap_or("Instance"), "minecraft": profile["version"], "loader": profile["loader"].as_str().unwrap_or("vanilla"),
        "loaderVersion": profile["loaderVersion"].as_str().unwrap_or(""), "icon": profile["icon"], "at": now(), "files": [], "carried": [], "skipped": [], "worlds": ws });
    let mut carried_bytes = 0usize;
    for rel in walk(dir) {
        let top = rel.split('/').next().unwrap_or("").to_string();
        if NEVER.contains(&top.as_str()) || top.starts_with('.') { continue; }
        let full = dir.join(&rel);
        let Ok(meta) = std::fs::metadata(&full) else { continue };
        let carryable = CARRIED.contains(&top.as_str()) || (rel == top && CARRIED_FILES.contains(&rel.as_str()));
        let hashable = BY_HASH.contains(&top.as_str());
        if !carryable && !hashable { continue; }
        if hashable {
            let Ok(bytes) = std::fs::read(&full) else { continue };
            let mut entry = json!({ "path": rel, "size": meta.len(), "sha1": hex::encode(sha1::Sha1::digest(&bytes)), "sha512": hex::encode(sha2::Sha512::digest(&bytes)), "fingerprint": crate::content::fingerprint(&bytes) });
            if rel.ends_with(".disabled") { entry["disabled"] = json!(true); }
            if carry(&entry) {
                let gz = gzip(&bytes);
                if carried_bytes + gz.len() > PACK_LIMIT { pack["skipped"].as_array_mut().unwrap().push(json!({ "path": rel, "size": meta.len(), "why": "nothing can fetch it again and the pack was already as large as it may get" })); continue; }
                carried_bytes += gz.len();
                pack["carried"].as_array_mut().unwrap().push(json!({ "path": rel, "gzip": b64(&gz) }));
                continue;
            }
            pack["files"].as_array_mut().unwrap().push(entry);
            continue;
        }
        if meta.len() > CARRY_LIMIT { pack["skipped"].as_array_mut().unwrap().push(json!({ "path": rel, "size": meta.len(), "why": "too big to carry, and not something that can be fetched again" })); continue; }
        if carried_bytes + meta.len() as usize > PACK_LIMIT { pack["skipped"].as_array_mut().unwrap().push(json!({ "path": rel, "size": meta.len(), "why": "the pack was already as large as it may get" })); continue; }
        let Ok(bytes) = std::fs::read(&full) else { continue };
        let gz = gzip(&bytes);
        carried_bytes += gz.len();
        pack["carried"].as_array_mut().unwrap().push(json!({ "path": rel, "gzip": b64(&gz) }));
    }
    pack
}

pub fn describe(pack: &Value) -> Value {
    let carried = pack["carried"].as_array().cloned().unwrap_or_default();
    let files = pack["files"].as_array().cloned().unwrap_or_default();
    json!({ "name": pack["name"], "minecraft": pack["minecraft"], "loader": pack["loader"], "files": files.len(), "carried": carried.len(),
        "carriedBytes": carried.iter().map(|c| unb64(c["gzip"].as_str().unwrap_or("")).len()).sum::<usize>(),
        "recordedBytes": files.iter().map(|f| f["size"].as_u64().unwrap_or(0)).sum::<u64>(), "skipped": pack["skipped"], "worlds": if pack["worlds"].is_array() { pack["worlds"].clone() } else { json!([]) } })
}

/// Writes a pack into an instance folder, fetching what it recorded; writes
/// nothing unless every recorded file came back as the same bytes.
pub async fn unpack_instance(pack: &Value, dir: &Path) -> Result<Value> {
    if pack["pack"] != 1 { bail!("This pack was made by a different version ({}).", st(&pack["pack"])); }
    let mut got = vec![];
    let mut missing = vec![];
    for e in pack["files"].as_array().cloned().unwrap_or_default() {
        match fetch_file(&e).await {
            Some(b) if e["sha1"].as_str().map(|h| hex::encode(sha1::Sha1::digest(&b)) == h).unwrap_or(true) => got.push((st(&e["path"]), b)),
            Some(_) => { let mut x = e.clone(); x["why"] = json!("what came back was not the file that was packed"); missing.push(x); }
            None => missing.push(e),
        }
    }
    if !missing.is_empty() { return Ok(json!({ "ok": false, "missing": missing, "wrote": 0 })); }
    std::fs::create_dir_all(dir)?;
    let write = |rel: &str, b: &[u8]| -> Result<()> {
        let full = crate::paths::inside(dir, rel).ok_or_else(|| anyhow!("This pack tries to write outside the instance ({rel})."))?;
        if let Some(p) = full.parent() { std::fs::create_dir_all(p)?; }
        std::fs::write(full, b)?;
        Ok(())
    };
    for (p, b) in &got { write(p, b)?; }
    let carried = pack["carried"].as_array().cloned().unwrap_or_default();
    for c in &carried { write(&st(&c["path"]), &gunzip(&unb64(c["gzip"].as_str().unwrap_or("")))?)?; }
    Ok(json!({ "ok": true, "wrote": got.len() + carried.len(),
        "profile": { "name": pack["name"], "version": pack["minecraft"], "loader": pack["loader"], "loaderVersion": pack["loaderVersion"], "icon": pack["icon"] },
        "skipped": if pack["skipped"].is_array() { pack["skipped"].clone() } else { json!([]) }, "worlds": if pack["worlds"].is_array() { pack["worlds"].clone() } else { json!([]) } }))
}

/// Whether each recorded file can be fetched again (Modrinth by sha1,
/// CurseForge by fingerprint).
pub async fn knows_files(entries: &[Value]) -> Vec<bool> {
    let mut out: Vec<bool> = entries.iter().map(|e| !e["url"].is_null() || !e["modrinth"].is_null() || !e["curseforge"].is_null()).collect();
    let by_sha: Vec<usize> = (0..entries.len()).filter(|i| !out[*i] && entries[*i]["sha1"].is_string()).collect();
    if !by_sha.is_empty() {
        if let Ok(r) = crate::http::CLIENT.post("https://api.modrinth.com/v2/version_files").json(&json!({ "hashes": by_sha.iter().map(|i| &entries[*i]["sha1"]).collect::<Vec<_>>(), "algorithm": "sha1" })).send().await {
            if let Ok(found) = r.json::<Value>().await { for i in &by_sha { if !found[st(&entries[*i]["sha1"])].is_null() { out[*i] = true; } } }
        }
    }
    let by_print: Vec<usize> = (0..entries.len()).filter(|i| !out[*i] && entries[*i]["fingerprint"].is_number()).collect();
    if !by_print.is_empty() {
        if let Ok(r) = crate::http::CLIENT.post(format!("{}/fingerprints", crate::content::WORKER_URL)).json(&json!({ "fingerprints": by_print.iter().map(|i| &entries[*i]["fingerprint"]).collect::<Vec<_>>() })).send().await {
            if let Ok(d) = r.json::<Value>().await {
                let hit: Vec<u64> = d["data"]["exactMatches"].as_array().into_iter().flatten().filter_map(|m| m["file"]["fileFingerprint"].as_u64().or(m["file"]["fingerprint"].as_u64())).collect();
                for i in &by_print { if hit.contains(&entries[*i]["fingerprint"].as_u64().unwrap_or(u64::MAX)) { out[*i] = true; } }
            }
        }
    }
    out
}

async fn fetch_file(e: &Value) -> Option<Vec<u8>> {
    async fn try_url(u: Option<&str>) -> Option<Vec<u8>> {
        let r = crate::http::CLIENT.get(u?).send().await.ok()?;
        if !r.status().is_success() { return None; }
        r.bytes().await.ok().map(|b| b.to_vec())
    }
    if let Some(b) = try_url(e["url"].as_str()).await { return Some(b); }
    if let Some(h) = e["sha1"].as_str() {
        if let Ok(v) = crate::http::get_json::<Value>(&format!("https://api.modrinth.com/v2/version_file/{h}")).await {
            let files = v["files"].as_array().cloned().unwrap_or_default();
            let f = files.iter().find(|f| f["hashes"]["sha1"] == h).or(files.first());
            if let Some(b) = try_url(f.and_then(|f| f["url"].as_str())).await { return Some(b); }
        }
    }
    if let Some(fp) = e["fingerprint"].as_u64() {
        if let Ok(r) = crate::http::CLIENT.post(format!("{}/fingerprints", crate::content::WORKER_URL)).json(&json!({ "fingerprints": [fp] })).send().await {
            if let Ok(d) = r.json::<Value>().await { if let Some(b) = try_url(d["data"]["exactMatches"][0]["file"]["downloadUrl"].as_str()).await { return Some(b); } }
        }
    }
    None
}

pub fn pack_world(dir: &Path, name: &str) -> Result<Vec<u8>> {
    use std::io::Write;
    let mut z = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    for rel in walk(dir) { z.start_file(format!("{name}/{rel}"), o)?; z.write_all(&std::fs::read(dir.join(&rel))?)?; }
    Ok(z.finish()?.into_inner())
}

pub fn unpack_world(bytes: &[u8], dir: &Path) -> Result<Value> {
    let mut z = zip::ZipArchive::new(std::io::Cursor::new(bytes))?;
    let names: Vec<String> = (0..z.len()).filter_map(|i| z.by_index_raw(i).ok().filter(|e| !e.is_dir()).map(|e| e.name().replace('\\', "/"))).collect();
    if names.is_empty() { bail!("That zip has nothing in it."); }
    for n in &names { if n.starts_with('/') || re(r"(^|/)\.\.(/|$)").is_match(n) || re(r"^[a-zA-Z]:").is_match(n) { bail!("This world tries to write outside its folder ({n})."); } }
    let tops: std::collections::HashSet<&str> = names.iter().map(|n| n.split('/').next().unwrap()).collect();
    let strip = if tops.len() == 1 && names.iter().any(|n| n.contains('/')) { format!("{}/", tops.iter().next().unwrap()) } else { String::new() };
    std::fs::create_dir_all(dir)?;
    let mut wrote = 0;
    for i in 0..z.len() {
        let mut e = z.by_index(i)?;
        if e.is_dir() { continue; }
        let n = e.name().replace('\\', "/");
        let rel = n.strip_prefix(&strip).unwrap_or(&n).to_string();
        if rel.is_empty() { continue; }
        let full = crate::paths::inside(dir, &rel).ok_or_else(|| anyhow!("This world tries to write outside its folder ({n})."))?;
        if let Some(p) = full.parent() { std::fs::create_dir_all(p)?; }
        std::io::copy(&mut e, &mut std::fs::File::create(&full)?)?;
        wrote += 1;
    }
    Ok(json!({ "ok": true, "wrote": wrote }))
}

// ── merges ─────────────────────────────────────────────────────────────────

const NOT_SETTINGS: [&str; 23] = ["themeSigningKey", "pendingUpdate", "javaPath", "javaPaths", "dataDir", "instancesDir", "ramInstancesMin", "ramInstancesMax", "ramServersMin", "ramServersMax",
    "relayBackend", "relayVerifyTls", "baseColor", "secondaryColor", "thirdColor", "autoThird", "textColor", "font", "borderRadius", "themeBrightness", "background", "homeLayout", "appIcon"];

pub fn looks_secret(k: &str, v: &Value) -> bool {
    let name = re(r"(?i)token|secret|password|refresh|credential|private.?key|api.?key|sign(ing)?.?key");
    if name.is_match(k) { return true; }
    if let Some(s) = v.as_str() { if s.chars().count() > 120 && !s.chars().any(char::is_whitespace) { return true; } if re(r"-----BEGIN (?:[A-Z ]+ )?PRIVATE KEY-----").is_match(s) { return true; } }
    if let Some(o) = v.as_object() { if o.keys().any(|x| name.is_match(x)) { return true; } }
    false
}
fn ours(k: &str) -> bool { k.len() > 5 && k.starts_with("cloud") && k.as_bytes()[5].is_ascii_uppercase() }
pub fn settings_for(all: &Map<String, Value>) -> Value {
    Value::Object(all.iter().filter(|(k, v)| !NOT_SETTINGS.contains(&k.as_str()) && !ours(k) && !looks_secret(k, v)).map(|(k, v)| (k.clone(), v.clone())).collect())
}
pub fn settings_to_apply(incoming: &Value) -> Vec<(String, Value)> {
    incoming.as_object().into_iter().flatten().filter(|(k, v)| !NOT_SETTINGS.contains(&k.as_str()) && !ours(k) && !looks_secret(k, v)).map(|(k, v)| (k.clone(), v.clone())).collect()
}

pub fn accounts_for(players: &[Value]) -> Value {
    Value::Array(players.iter().map(|p| { let mut x = p.clone(); if let Some(o) = x.as_object_mut() { o.remove("needsReauth"); o.remove("lastRefresh"); } x }).collect())
}
pub fn account_identity(p: &Value) -> Option<String> {
    if !p.is_object() { return None; }
    let uuid = st(if p["auth"]["uuid"].is_null() { &p["uuid"] } else { &p["auth"]["uuid"] }).replace('-', "").to_lowercase();
    if p["type"] != "cracked" && uuid.len() == 32 && uuid.chars().all(|c| c.is_ascii_hexdigit()) { return Some(format!("uuid:{uuid}")); }
    let name = st(if p["username"].is_null() || p["username"] == "" { &p["auth"]["name"] } else { &p["username"] }).trim().to_lowercase();
    if name.is_empty() { return if p["id"].is_null() { None } else { Some(format!("id:{}", st(&p["id"]))) }; }
    Some(format!("{}{name}", if p["type"] == "cracked" { "offline:" } else { "name:" }))
}
fn works(p: &Value) -> bool { p["auth"]["access_token"].as_str().map(|t| !t.is_empty() && t != "0").unwrap_or(false) && p["needsReauth"] != true }
/// (players, folded: old id -> kept id)
pub fn merge_accounts(local: &[Value], incoming: &[Value]) -> (Vec<Value>, Map<String, Value>) {
    let mut order: Vec<Value> = vec![];
    let mut by: std::collections::HashMap<String, usize> = Default::default();
    let mut folded = Map::new();
    let absorb = |keep: &mut Value, other: &Value| -> bool {
        if !works(keep) && works(other) {
            keep["auth"] = other["auth"].clone();
            if !other["refresh"].is_null() { keep["refresh"] = other["refresh"].clone(); }
            if !other["authKind"].is_null() { keep["authKind"] = other["authKind"].clone(); }
            if let Some(o) = keep.as_object_mut() { o.remove("needsReauth"); }
            true
        } else { false }
    };
    for p in local {
        let Some(k) = account_identity(p) else { order.push(p.clone()); continue };
        match by.get(&k) {
            None => { by.insert(k, order.len()); order.push(p.clone()); }
            Some(&i) => { absorb(&mut order[i], p); if !p["id"].is_null() && st(&p["id"]) != st(&order[i]["id"]) { folded.insert(st(&p["id"]), order[i]["id"].clone()); } }
        }
    }
    for p in incoming {
        let Some(k) = account_identity(p) else { continue };
        match by.get(&k) {
            None => {
                let mut c = p.clone();
                if order.iter().any(|x| st(&x["id"]) == st(&c["id"])) { c["id"] = json!(now() + order.len() as i64); }
                by.insert(k, order.len()); order.push(c);
            }
            Some(&i) => {
                absorb(&mut order[i], p);
                if p["username"].is_string() && p["username"] != order[i]["username"] && order[i]["type"] != "cracked" { order[i]["username"] = p["username"].clone(); }
            }
        }
    }
    (order, folded)
}
pub fn merge_themes(local: &[Value], incoming: &[Value]) -> Vec<Value> {
    let key = |t: &Value| { let n = st(&t["name"]); if n.is_empty() { st(&t["id"]) } else { n } };
    let mut out: Vec<Value> = local.to_vec();
    for t in incoming {
        let k = key(t);
        if k.is_empty() { continue; }
        match out.iter().position(|x| key(x) == k) {
            None => out.push(t.clone()),
            Some(i) => if t["at"].as_f64().unwrap_or(0.0) > out[i]["at"].as_f64().unwrap_or(0.0) { out[i] = t.clone(); },
        }
    }
    out
}
pub fn merge_skins(local: &Value, incoming: &Value) -> Value {
    let (order_key, del_key) = ("__pool_order__", "__deleted__");
    let skin_key = |s: &Value| s["pixelHash"].as_str().map(String::from).or_else(|| if s["id"].is_null() { None } else { Some(format!("id:{}", st(&s["id"]))) });
    let mut graves: Map<String, Value> = Map::new();
    for side in [local, incoming] {
        for (uuid, m) in side[del_key].as_object().into_iter().flatten() {
            let g = graves.entry(uuid.clone()).or_insert(json!({}));
            for (k, at) in m.as_object().into_iter().flatten() {
                let when = at.as_f64().unwrap_or(0.0);
                if g[k].as_f64().map(|x| when > x).unwrap_or(true) { g[k] = json!(when as i64); }
            }
        }
    }
    let mut uuids: Vec<String> = vec![];
    for side in [local, incoming] { for (k, v) in side.as_object().into_iter().flatten() { if k != order_key && k != del_key && v.is_array() && !uuids.contains(k) { uuids.push(k.clone()); } } }
    let mut out = Map::new();
    for uuid in uuids {
        let mut kept: Vec<(String, Value)> = vec![];
        for side in [incoming, local] {
            for s in side[&uuid].as_array().into_iter().flatten() {
                let Some(k) = skin_key(s) else { continue };
                if let Some(gone) = graves.get(&uuid).and_then(|g| g[&k].as_f64()) { if gone >= s["addedAt"].as_f64().unwrap_or(0.0) { continue; } }
                match kept.iter().position(|x| x.0 == k) {
                    None => kept.push((k, s.clone())),
                    Some(i) => if s["addedAt"].as_f64().unwrap_or(0.0) > kept[i].1["addedAt"].as_f64().unwrap_or(0.0) { kept[i].1 = s.clone(); },
                }
            }
        }
        out.insert(uuid, Value::Array(kept.into_iter().map(|x| x.1).collect()));
    }
    let order = if incoming[order_key].as_array().map(|a| !a.is_empty()).unwrap_or(false) { Some(incoming[order_key].clone()) } else if local[order_key].is_array() { Some(local[order_key].clone()) } else { None };
    if let Some(o) = order { out.insert(order_key.into(), o); }
    if !graves.is_empty() { out.insert(del_key.into(), Value::Object(graves)); }
    Value::Object(out)
}

pub fn host_name() -> String {
    sysinfo::System::host_name().map(|h| h.trim_end_matches(".local").chars().take(40).collect()).filter(|h: &String| !h.is_empty()).unwrap_or_else(|| "This computer".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seals_and_opens() {
        let (r, d) = (new_drive_half(), new_drive_half());
        let s = seal(&r, &d, "accounts", b"hello").unwrap();
        assert_eq!(open(&r, &d, Some("accounts"), &s).unwrap(), b"hello");
        assert!(open(&new_drive_half(), &d, Some("accounts"), &s).is_err());
        assert!(open(&r, &d, Some("lock"), &s).is_err());
        let c = Syncer::compare(Some("h2"), &json!({ "version": 3, "hash": "h3", "deviceName": "Laptop" }), &json!({ "version": 2, "hash": "h1" }));
        assert_eq!(c["do"], "conflict");
        assert_eq!(readable_name("instances", "x", "My: Pack"), "My Pack.json");
    }
}
