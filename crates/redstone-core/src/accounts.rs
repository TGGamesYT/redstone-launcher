//! Accounts, in players.json as the Electron launcher kept them:
//! `{ id, type: "microsoft" | "cracked", username, auth, refresh, authKind }`.
//!
//! Microsoft sign-in is the device-code flow on login.live.com with the
//! public Xbox client id (the same one the Electron app's QR sign-in used):
//! a code to type in on any device, which is also what works on a phone.
//! Then Xbox Live, XSTS, and the Minecraft services.

use crate::paths::Paths;
use crate::profiles::now_ms;
use crate::http::CLIENT;
use anyhow::{anyhow, bail, Context, Result};
use md5::{Digest, Md5};
use serde_json::{json, Value};

pub const MSA_CLIENT_ID: &str = "00000000402b5328";
const LIVE_DEVICECODE_URL: &str = "https://login.live.com/oauth20_connect.srf";
const LIVE_TOKEN_URL: &str = "https://login.live.com/oauth20_token.srf";
const LIVE_SCOPE: &str = "service::user.auth.xboxlive.com::MBI_SSL";

pub fn load(paths: &Paths) -> Vec<Value> {
    std::fs::read_to_string(paths.players()).ok()
        .and_then(|t| serde_json::from_str::<Value>(&t).ok())
        .and_then(|v| v.as_array().cloned())
        .unwrap_or_default()
}

pub fn save(paths: &Paths, list: &[Value]) -> Result<()> {
    let tmp = paths.players().with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_string_pretty(list)?)?;
    std::fs::rename(&tmp, paths.players())?;
    Ok(())
}

pub fn same_id(a: &Value, b: &Value) -> bool {
    let s = |v: &Value| match v { Value::String(s) => s.clone(), v => v.to_string() };
    s(a) == s(b)
}

/// The uuid an offline account plays as: the one the game itself gives an
/// offline player, from "OfflinePlayer:<name>".
pub fn offline_uuid(name: &str) -> String {
    let mut h: [u8; 16] = Md5::digest(format!("OfflinePlayer:{name}").as_bytes()).into();
    h[6] = (h[6] & 0x0f) | 0x30;
    h[8] = (h[8] & 0x3f) | 0x80;
    hex::encode(h)
}

/// When a JWT access token runs out (its `exp`), in ms.
pub fn access_token_expiry(token: &str) -> Option<i64> {
    use base64::Engine;
    let part = token.split('.').nth(1)?;
    let bytes = base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(part.trim_end_matches('=')).ok()?;
    let j: Value = serde_json::from_slice(&bytes).ok()?;
    j["exp"].as_f64().map(|e| (e * 1000.0) as i64)
}

/// `create-cracked-player`.
pub fn add_offline(paths: &Paths, username: &str) -> Result<Value> {
    let name = username.trim();
    if name.is_empty() || name.len() > 16 || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        bail!("An offline name is 1 to 16 letters, digits or underscores");
    }
    let mut list = load(paths);
    let p = json!({ "id": now_ms(), "type": "cracked", "username": name });
    list.push(p.clone());
    save(paths, &list)?;
    Ok(p)
}

pub fn remove(paths: &Paths, id: &Value) -> Result<Vec<Value>> {
    let mut list = load(paths);
    list.retain(|p| !same_id(&p["id"], id));
    save(paths, &list)?;
    Ok(list)
}

/// The first step: a code to show, and where to type it in.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct DeviceCode {
    pub user_code: String,
    pub device_code: String,
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    #[serde(default = "five")]
    pub interval: u64,
    #[serde(default = "fifteen_min")]
    pub expires_in: u64,
}
fn five() -> u64 { 5 }
fn fifteen_min() -> u64 { 900 }

impl DeviceCode {
    /// What a QR code should open: the link with the code already in it.
    pub fn link(&self) -> String {
        if let Some(c) = &self.verification_uri_complete { return c.clone(); }
        let sep = if self.verification_uri.contains('?') { '&' } else { '?' };
        format!("{}{}otc={}", self.verification_uri, sep, self.user_code)
    }
}

pub async fn device_code_start() -> Result<DeviceCode> {
    let r = CLIENT.post(LIVE_DEVICECODE_URL)
        .form(&[("client_id", MSA_CLIENT_ID), ("scope", LIVE_SCOPE), ("response_type", "device_code")])
        .send().await.context("Microsoft sign-in is unreachable")?;
    if r.status().is_server_error() { bail!("Microsoft auth servers are unreachable (HTTP {})", r.status()); }
    let v: Value = r.json().await.unwrap_or(Value::Null);
    serde_json::from_value(v.clone()).map_err(|_| anyhow!("Device code request failed: {v}"))
}

/// Waits for the code to be entered. `aborted` is checked between polls.
pub async fn device_code_poll(dc: &DeviceCode, aborted: impl Fn() -> bool) -> Result<(String, Option<String>)> {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(dc.expires_in);
    let mut wait = dc.interval.max(1);
    while std::time::Instant::now() < deadline {
        tokio::time::sleep(std::time::Duration::from_secs(wait)).await;
        if aborted() { bail!("__aborted__"); }
        let r = CLIENT.post(LIVE_TOKEN_URL)
            .form(&[("grant_type", "urn:ietf:params:oauth:grant-type:device_code"), ("client_id", MSA_CLIENT_ID), ("device_code", dc.device_code.as_str())])
            .send().await?;
        let v: Value = r.json().await.unwrap_or(Value::Null);
        if let Some(t) = v["access_token"].as_str() {
            return Ok((t.to_string(), v["refresh_token"].as_str().map(String::from)));
        }
        match v["error"].as_str().unwrap_or("") {
            "authorization_pending" => continue,
            "slow_down" => { wait += 5; continue; }
            "authorization_declined" => bail!("Login was declined"),
            "expired_token" => bail!("The login code expired, please try again"),
            _ => bail!("{}", v["error_description"].as_str().or(v["error"].as_str()).unwrap_or("Login failed")),
        }
    }
    bail!("Login timed out")
}

async fn post_json(url: &str, body: Value, bearer: Option<&str>) -> Result<(u16, Value)> {
    let mut rq = CLIENT.post(url).header("Accept", "application/json").json(&body);
    if let Some(b) = bearer { rq = rq.bearer_auth(b); }
    let r = rq.send().await.with_context(|| format!("POST {url}"))?;
    let st = r.status().as_u16();
    Ok((st, r.json().await.unwrap_or(Value::Null)))
}

/// Microsoft token -> Xbox Live -> XSTS -> Minecraft -> profile, as the
/// `auth` object the launcher stores (minecraft-launcher-core's shape).
pub async fn complete_live_login(ms_token: &str, client_token: Option<&str>) -> Result<Value> {
    // login.live.com tokens are RPS tickets ("t="); a token from the Azure
    // flow the Electron app's other sign-in used takes "d=". Try the first,
    // then the other, so both kinds of stored account refresh.
    let mut xbl = None;
    for prefix in ["t=", "d="] {
        let (st, v) = post_json("https://user.auth.xboxlive.com/user/authenticate", json!({
            "Properties": { "AuthMethod": "RPS", "SiteName": "user.auth.xboxlive.com", "RpsTicket": format!("{prefix}{ms_token}") },
            "RelyingParty": "http://auth.xboxlive.com", "TokenType": "JWT" }), None).await?;
        if st < 300 && v["Token"].is_string() { xbl = Some(v); break; }
    }
    let xbl = xbl.ok_or_else(|| anyhow!("Xbox Live sign-in failed"))?;
    let (st, xsts) = post_json("https://xsts.auth.xboxlive.com/xsts/authorize", json!({
        "Properties": { "SandboxId": "RETAIL", "UserTokens": [xbl["Token"]] },
        "RelyingParty": "rp://api.minecraftservices.com/", "TokenType": "JWT" }), None).await?;
    if st >= 300 {
        let why = match xsts["XErr"].as_u64() {
            Some(2148916233) => "This Microsoft account has no Xbox profile yet: sign in at xbox.com once, then try again".to_string(),
            Some(2148916238) => "This is a child account: an adult has to add it to a Microsoft family first".to_string(),
            _ => format!("XSTS authorization failed (HTTP {st}): {xsts}"),
        };
        bail!(why);
    }
    let uhs = xsts.pointer("/DisplayClaims/xui/0/uhs").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let (st, mc) = post_json("https://api.minecraftservices.com/authentication/login_with_xbox",
        json!({ "identityToken": format!("XBL3.0 x={uhs};{}", xsts["Token"].as_str().unwrap_or("")) }), None).await?;
    let mc_token = mc["access_token"].as_str().ok_or_else(|| anyhow!("Minecraft auth failed (HTTP {st}): {mc}"))?.to_string();
    let r = CLIENT.get("https://api.minecraftservices.com/minecraft/profile").bearer_auth(&mc_token).send().await?;
    let st = r.status();
    let prof: Value = r.json().await.unwrap_or(Value::Null);
    let (Some(id), Some(name)) = (prof["id"].as_str(), prof["name"].as_str()) else {
        bail!("Could not load the Minecraft profile (HTTP {st}); the account may not own Minecraft");
    };
    Ok(json!({
        "access_token": mc_token,
        "client_token": client_token.map(String::from).unwrap_or_else(|| uuid::Uuid::new_v4().simple().to_string()),
        "uuid": id, "name": name, "user_properties": "{}",
        "meta": { "type": "msa", "demo": false, "xuid": xbl.pointer("/DisplayClaims/xui/0/xid").cloned().unwrap_or(Value::Null) },
    }))
}

pub async fn refresh_live_token(refresh: &str) -> Result<(String, String)> {
    let r = CLIENT.post(LIVE_TOKEN_URL)
        .form(&[("client_id", MSA_CLIENT_ID), ("grant_type", "refresh_token"), ("scope", LIVE_SCOPE), ("refresh_token", refresh)])
        .send().await?;
    let v: Value = r.json().await.unwrap_or(Value::Null);
    let at = v["access_token"].as_str().ok_or_else(|| {
        let e = v["error"].as_str().unwrap_or("");
        if e == "invalid_grant" { anyhow!("invalid_grant: this account must sign in again") } else { anyhow!("Live token refresh failed: {v}") }
    })?;
    Ok((at.to_string(), v["refresh_token"].as_str().unwrap_or(refresh).to_string()))
}

/// Puts a finished sign-in in the list: the same account again replaces its
/// old entry rather than being added twice. Returns the account's id.
pub fn store_login(paths: &Paths, auth: Value, refresh: Option<String>) -> Result<Value> {
    let mut list = load(paths);
    let name = auth["name"].as_str().unwrap_or("").to_string();
    let uuid = auth["uuid"].as_str().unwrap_or("").to_string();
    let found = list.iter_mut().find(|p| p["type"] == "microsoft"
        && (p["username"].as_str() == Some(&name) || p.pointer("/auth/uuid").and_then(|v| v.as_str()) == Some(&uuid)));
    let id = match found {
        Some(p) => {
            p["auth"] = auth; p["authKind"] = json!("live"); p["username"] = json!(name);
            if let Some(r) = refresh { p["refresh"] = json!(r); }
            p["lastRefresh"] = json!(now_ms());
            if let Some(o) = p.as_object_mut() { o.remove("needsReauth"); }
            p["id"].clone()
        }
        None => {
            let id = json!(now_ms());
            list.push(json!({ "id": id, "type": "microsoft", "authKind": "live", "username": name, "auth": auth, "refresh": refresh, "lastRefresh": now_ms() }));
            id
        }
    };
    save(paths, &list)?;
    Ok(id)
}

/// A Microsoft account's sign-in made current, if it is more than an hour
/// old. Returns the account as it now is. An offline account is returned as
/// it is.
pub async fn refresh(paths: &Paths, id: &Value, force: bool) -> Result<Value> {
    let list = load(paths);
    let p = list.iter().find(|p| same_id(&p["id"], id)).cloned().ok_or_else(|| anyhow!("No such account"))?;
    if p["type"] != "microsoft" { return Ok(p); }
    let last = p["lastRefresh"].as_i64().unwrap_or(0);
    if !force && now_ms() - last < 60 * 60 * 1000 && p.pointer("/auth/access_token").is_some() { return Ok(p); }
    let Some(rt) = p["refresh"].as_str().filter(|r| !r.is_empty()) else {
        // Imported with an access token and no refresh token (Lunar keeps only
        // the access token): good until that token runs out.
        let token = p.pointer("/auth/access_token").and_then(|v| v.as_str()).unwrap_or("");
        let until = p["tokenExpiresAt"].as_i64().or_else(|| access_token_expiry(token));
        if !token.is_empty() && token != "0" && until.map(|u| u > now_ms() + 60_000).unwrap_or(false) { return Ok(p); }
        match p["importedFrom"].as_str() {
            Some(from) => bail!("This account came from {} without a way to renew its sign-in, and the one it had has run out — please sign in again", if from == "lunar" { "Lunar Client" } else { "another launcher" }),
            None => bail!("This account has no refresh token — please sign in again"),
        }
    };
    match refresh_live_token(rt).await {
        Ok((at, new_rt)) => {
            let auth = complete_live_login(&at, p.pointer("/auth/client_token").and_then(|v| v.as_str())).await?;
            store_login(paths, auth, Some(new_rt))?;
            load(paths).into_iter().find(|x| same_id(&x["id"], id)).ok_or_else(|| anyhow!("account vanished"))
        }
        Err(e) => {
            if e.to_string().contains("invalid_grant") {
                let mut list = load(paths);
                let mut told = None;
                if let Some(x) = list.iter_mut().find(|x| same_id(&x["id"], id)) { x["needsReauth"] = json!(true); told = Some(x.clone()); }
                let _ = save(paths, &list);
                if let (Some(x), Some(f)) = (told, ON_REAUTH.get()) { f(&x); }
            }
            Err(e)
        }
    }
}

/// Told when an account's sign-in is found to be gone for good, so the user
/// is told once rather than everything quietly failing (set by the backend).
pub static ON_REAUTH: std::sync::OnceLock<Box<dyn Fn(&Value) + Send + Sync>> = std::sync::OnceLock::new();

/// What the game is started as: name, uuid, token, and the user type.
#[derive(Debug, Clone)]
pub struct GameAuth {
    pub name: String,
    pub uuid: String,
    pub access_token: String,
    pub xuid: String,
    pub user_type: &'static str,
}

pub fn game_auth(p: &Value) -> GameAuth {
    if p["type"] == "microsoft" {
        let a = &p["auth"];
        GameAuth {
            name: a["name"].as_str().or(p["username"].as_str()).unwrap_or("Player").to_string(),
            uuid: a["uuid"].as_str().unwrap_or("").to_string(),
            access_token: a["access_token"].as_str().unwrap_or("0").to_string(),
            xuid: a.pointer("/meta/xuid").and_then(|v| v.as_str()).unwrap_or("0").to_string(),
            user_type: "msa",
        }
    } else {
        let name = p["username"].as_str().unwrap_or("Player").to_string();
        GameAuth { uuid: offline_uuid(&name), name, access_token: "0".into(), xuid: "0".into(), user_type: "legacy" }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn offline_uuid_matches_the_game() {
        // The game's own UUID.nameUUIDFromBytes("OfflinePlayer:Notch").
        assert_eq!(offline_uuid("Notch"), "b50ad385829d3141a2167e7d7539ba7f");
    }
    #[test]
    fn same_account_is_replaced_not_added() {
        let d = tempfile::tempdir().unwrap();
        let paths = Paths::at(d.path());
        save(&paths, &[json!({ "id": 1, "type": "microsoft", "username": "Steve", "auth": { "uuid": "u1" }, "refresh": "old" })]).unwrap();
        let id = store_login(&paths, json!({ "name": "Steve", "uuid": "u1", "access_token": "t" }), Some("new".into())).unwrap();
        let l = load(&paths);
        assert_eq!((l.len(), id, l[0]["refresh"].as_str()), (1, json!(1), Some("new")));
    }
}
