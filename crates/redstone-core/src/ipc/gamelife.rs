//! What the Electron launcher did around a game, outside any page's request:
//! getting an instance ready before it starts (the mod or pack it came from
//! brought up to date, its data packs into its worlds, the links it may
//! follow), watching it while it runs (the loader refusing its mods), and
//! afterwards (a crash said out loud, the shared options and servers synced
//! again, a world claim given back). And the jobs it ran by itself: keeping
//! "latest" instances on the newest version, and an old head cache cleared.

use super::{s, Backend};
use crate::profiles;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

#[derive(Default)]
pub struct State {
    /// Per instance, whether the loader's refusal has been offered this launch
    /// (false: waiting for the whole list to be printed; true: offered).
    mod_issues: Mutex<HashMap<String, bool>>,
    /// A synced world claimed by a running game: pid -> (instance, world).
    claims: Mutex<HashMap<u32, (String, String)>>,
    auto_updating: std::sync::atomic::AtomicBool,
}

// ── The loader refusing its mods (backend/mod-resolution.js) ─────────────

const GAME_IDS: [&str; 7] = ["minecraft", "java", "fabricloader", "fabric-loader", "quilt_loader", "neoforge", "forge"];

/// Whether the log has a loader's resolution failure in it.
pub fn resolution_failed(text: &str) -> bool {
    static RE: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"(?i)Mod resolution failed|Incompatible mods? found|Some of your mods are incompatible|Missing or unsupported mandatory dependencies|ModResolutionException").unwrap());
    RE.is_match(text)
}

/// Each problem the loader listed: { kind, modId, modName, modVersion, depId, depName, need, present }.
pub fn resolution_issues(text: &str) -> Vec<Value> {
    if !resolution_failed(text) { return vec![]; }
    let mut out: Vec<Value> = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut add = |x: Value| {
        let key = format!("{}|{}|{}", s(&x["kind"]), s(&x["modId"]), s(&x["depId"]));
        if seen.insert(key) { out.push(x); }
    };
    let head = r"Mod '([^']+)' \(([^)]+)\) (\S+)";
    let dep = r"(?:'([^']+)' \(([^)]+)\)|([A-Za-z0-9_.\-]+))";
    let needs = regex::Regex::new(&format!(r"{head} requires (.+?) of {dep}, (which is missing|but only the wrong version is present: ([^!\n]+))!")).unwrap();
    let breaks = regex::Regex::new(&format!(r"{head} is incompatible with (.+?) of {dep}, but a matching version is present: ([^!\n]+)!")).unwrap();
    let g = |c: &regex::Captures, i: usize| c.get(i).map(|m| m.as_str().to_string());
    for c in needs.captures_iter(text) {
        let dep_id = g(&c, 6).or(g(&c, 7)).unwrap_or_default();
        let dep_name = g(&c, 5).or(g(&c, 7)).unwrap_or_default();
        let missing = g(&c, 8).map(|h| h.contains("missing")).unwrap_or(false);
        let kind = if missing { "missing" } else if GAME_IDS.contains(&dep_id.as_str()) && dep_id == "minecraft" { "wrong-game" } else { "wrong-dep" };
        add(json!({ "kind": kind, "modId": g(&c, 2), "modName": g(&c, 1), "modVersion": g(&c, 3), "depId": dep_id, "depName": dep_name,
            "need": g(&c, 4).unwrap_or_default().trim(), "present": if missing { Value::Null } else { json!(g(&c, 9).unwrap_or_default().trim()) } }));
    }
    for c in breaks.captures_iter(text) {
        let dep_id = g(&c, 6).or(g(&c, 7)).unwrap_or_default();
        let dep_name = g(&c, 5).or(g(&c, 7)).unwrap_or_default();
        add(json!({ "kind": "conflict", "modId": g(&c, 2), "modName": g(&c, 1), "modVersion": g(&c, 3), "depId": dep_id, "depName": dep_name,
            "need": g(&c, 4).unwrap_or_default().trim(), "present": g(&c, 8).unwrap_or_default().trim() }));
    }
    let forge = regex::Regex::new(r"Mod ID: '([^']+)', Requested by: '([^']+)', Expected range: '([^']*)', Actual version: '([^']*)'").unwrap();
    for c in forge.captures_iter(text) {
        let (dep_id, mod_id, need, present) = (g(&c, 1).unwrap_or_default(), g(&c, 2).unwrap_or_default(), g(&c, 3).unwrap_or_default(), g(&c, 4).unwrap_or_default());
        let missing = present.to_uppercase().contains("MISSING");
        let kind = if missing { "missing" } else if dep_id == "minecraft" { "wrong-game" } else { "wrong-dep" };
        add(json!({ "kind": kind, "modId": mod_id, "modName": mod_id, "modVersion": Value::Null, "depId": dep_id, "depName": dep_id, "need": need, "present": if missing { Value::Null } else { json!(present) } }));
    }
    out
}

/// Told every log line: the first sign of the loader refusing its mods
/// waits a moment for the whole list, then offers the fixes, once a launch.
pub fn watch_mod_issues(b: &Arc<Backend>, id: &str, line: &str) {
    if !resolution_failed(line) { return; }
    {
        let mut seen = b.life.mod_issues.lock();
        if seen.contains_key(id) { return; }
        seen.insert(id.to_string(), false);
    }
    let (b, id) = (b.clone(), id.to_string());
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        b.life.mod_issues.lock().insert(id.clone(), true);
        let issues = resolution_issues(&b.runs.live_tail(&id, 2000).join("\n"));
        if issues.is_empty() { return; }
        let name = profiles::get(&b.paths, &id).and_then(|p| p["name"].as_str().map(String::from)).unwrap_or_else(|| id.clone());
        b.emit.emit("instance-mod-issues", json!({ "profileId": id, "name": name, "modIssues": issues }));
    });
}

// ── Before it starts ──────────────────────────────────────────────────────

/// A launch starts afresh: its log, and whether its mod problems were offered.
pub fn launch_begins(b: &Backend, id: &str) {
    b.runs.clear_live(id);
    b.life.mod_issues.lock().remove(id);
}

/// The instance's data packs into every world it has, where not already there.
pub fn spread_datapacks(root: &Path) -> usize {
    let from = root.join("datapacks");
    let packs: Vec<String> = std::fs::read_dir(&from).into_iter().flatten().flatten()
        .filter(|e| e.path().is_dir() || e.file_name().to_string_lossy().to_lowercase().ends_with(".zip"))
        .map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    if packs.is_empty() { return 0; }
    let mut copied = 0;
    for w in std::fs::read_dir(root.join("saves")).into_iter().flatten().flatten() {
        if !w.path().join("level.dat").exists() { continue; }
        let dest = w.path().join("datapacks");
        for n in &packs {
            let to = dest.join(n);
            if to.exists() { continue; }
            if std::fs::create_dir_all(&dest).is_ok() && copy_any(&from.join(n), &to).is_ok() { copied += 1; }
        }
    }
    copied
}

fn copy_any(from: &Path, to: &Path) -> std::io::Result<()> {
    if from.is_dir() {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)?.flatten() { copy_any(&e.path(), &to.join(e.file_name()))?; }
        Ok(())
    } else { std::fs::copy(from, to).map(|_| ()) }
}

const LINKS_START: &str = "# --- Redstone Launcher: targets of this instance's links ---";
const LINKS_END: &str = "# --- end Redstone Launcher ---";
const LINK_SCAN: [&str; 6] = ["resourcepacks", "shaderpacks", "mods", "saves", "config", "shaders"];

/// Where the instance's links lead: in its own folder, and one level into
/// the folders the game reads.
pub fn link_targets(root: &Path) -> Vec<String> {
    let mut found = std::collections::BTreeSet::new();
    fn look(dir: &Path, depth: u32, found: &mut std::collections::BTreeSet<String>) {
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let full = e.path();
            let Ok(meta) = std::fs::symlink_metadata(&full) else { continue };
            let is_link = meta.file_type().is_symlink() || is_junction(&full);
            if is_link {
                if let Ok(real) = std::fs::canonicalize(&full) {
                    let r = strip_verbatim(&real);
                    if real.is_absolute() && !r.contains(['\r', '\n']) { found.insert(r); }
                }
            } else if meta.is_dir() && depth > 0 { look(&full, depth - 1, found); }
        }
    }
    look(root, 0, &mut found);
    for sub in LINK_SCAN { look(&root.join(sub), 1, &mut found); }
    found.into_iter().collect()
}

#[cfg(windows)]
fn is_junction(p: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    std::fs::symlink_metadata(p).map(|m| m.file_attributes() & 0x400 != 0).unwrap_or(false)
}
#[cfg(not(windows))]
fn is_junction(_: &Path) -> bool { false }

fn strip_verbatim(p: &Path) -> String {
    let s = p.to_string_lossy().into_owned();
    s.strip_prefix(r"\\?\").map(String::from).unwrap_or(s)
}

/// allowed_symlinks.txt, so the game (1.20 and later) follows the instance's
/// links instead of skipping them without saying why. Lines outside the
/// launcher's own block are the user's and stay as they are.
pub fn write_allowed_symlinks(root: &Path) -> Vec<String> {
    let file = root.join("allowed_symlinks.txt");
    let targets = link_targets(root);
    let mut kept: Vec<String> = vec![];
    if let Ok(t) = std::fs::read_to_string(&file) {
        let mut inside = false;
        for l in t.lines() {
            if l.trim() == LINKS_START { inside = true; continue; }
            if l.trim() == LINKS_END { inside = false; continue; }
            if !inside { kept.push(l.to_string()); }
        }
        while kept.last().map(|l| l.trim().is_empty()).unwrap_or(false) { kept.pop(); }
    }
    if targets.is_empty() {
        if kept.is_empty() { if file.exists() { let _ = std::fs::remove_file(&file); } } else { let _ = std::fs::write(&file, kept.join("\n") + "\n"); }
        return targets;
    }
    let mut lines = kept;
    lines.push(LINKS_START.into());
    lines.extend(targets.iter().map(|t| format!("[prefix]{t}")));
    lines.push(LINKS_END.into());
    let _ = std::fs::create_dir_all(root);
    let _ = std::fs::write(&file, lines.join("\n") + "\n");
    targets
}

/// The mod or pack an instance was made from: { kind, source, id, title }.
pub fn origin_of(p: &Value) -> Option<Value> {
    if !p["fromProject"]["id"].is_null() && p["fromProject"]["id"] != "" {
        return Some(json!({ "kind": "mod", "source": p["fromProject"]["source"], "id": p["fromProject"]["id"], "title": p["fromProject"]["title"] }));
    }
    if p["modpack"].as_bool().unwrap_or(false) && !p["projectId"].is_null() && p["projectProvider"] == "modrinth" {
        let title = if p["modpackName"].is_null() { p["name"].clone() } else { p["modpackName"].clone() };
        return Some(json!({ "kind": "pack", "source": "modrinth", "id": p["projectId"], "title": title }));
    }
    None
}

/// Its newest build for a Minecraft version (and, for a mod, a loader):
/// { id, url, fileName, cf? }, or None when it has none.
pub async fn origin_build_for(origin: &Value, mc: &str, loader: &str) -> Option<Value> {
    let id = s(&origin["id"]);
    if origin["source"] == "curseforge" {
        let files = crate::curseforge::get(&format!("/files?projectID={}", urlencoding::encode(&id))).await?["data"].as_array().cloned().unwrap_or_default();
        let want = loader.to_lowercase();
        let mut fits: Vec<Value> = files.into_iter().filter(|f| {
            let gv: Vec<String> = f["gameVersions"].as_array().into_iter().flatten().filter_map(|v| v.as_str()).map(|v| v.to_lowercase()).collect();
            if !gv.contains(&mc.to_lowercase()) { return false; }
            let named: Vec<&String> = gv.iter().filter(|v| !v.starts_with(|c: char| c.is_ascii_digit())).collect();
            named.is_empty() || want == "vanilla" || named.iter().any(|n| **n == want)
        }).collect();
        fits.sort_by(|a, b| s(&b["fileDate"]).cmp(&s(&a["fileDate"])));
        let f = fits.into_iter().next()?;
        return Some(json!({ "id": f["id"].to_string().trim_matches('"'), "fileName": f["fileName"], "url": Value::Null,
            "cf": { "projectID": id, "fileID": f["id"], "fileName": f["fileName"] } }));
    }
    let mut q = format!("?game_versions={}", urlencoding::encode(&json!([mc]).to_string()));
    if !loader.is_empty() && loader != "vanilla" { q.push_str(&format!("&loaders={}", urlencoding::encode(&json!([loader]).to_string()))); }
    let vs: Value = crate::http::get_json(&format!("https://api.modrinth.com/v2/project/{}/version{q}", urlencoding::encode(&id))).await.ok()?;
    let v = vs.as_array()?.first()?.clone();
    let files = v["files"].as_array().cloned().unwrap_or_default();
    let pack = origin["kind"] == "pack";
    let f = files.iter().find(|x| if pack { s(&x["filename"]).to_lowercase().ends_with(".mrpack") && x["primary"] != false } else { x["primary"] == true }).or(files.first())?;
    Some(json!({ "id": v["id"], "url": f["url"], "fileName": f["filename"] }))
}

/// The mod or pack an instance was made from, on its newest build for the
/// instance's version, when that was asked for (keepProjectUpdated). A mod's
/// newer jar replaces the old one; a pack goes through the same file-by-file
/// update as picking a new .mrpack, keeping what you changed yourself.
pub async fn update_source_project(b: &Arc<Backend>, id: &str, log: &(dyn Fn(String) + Send + Sync)) -> anyhow::Result<Option<String>> {
    let Some(p) = profiles::get(&b.paths, id) else { return Ok(None) };
    let Some(origin) = origin_of(&p) else { return Ok(None) };
    if p["keepProjectUpdated"] != true { return Ok(None); }
    let (mc, loader) = (s(&p["version"]), p["loader"].as_str().unwrap_or("vanilla").to_string());
    let Some(build) = origin_build_for(&origin, &mc, &loader).await else { return Ok(None) };
    let root = profiles::root_of(&b.paths, &p);
    let title = origin["title"].as_str().map(String::from);
    if origin["kind"] == "mod" {
        let dir = root.join("mods");
        let name = s(&build["fileName"]);
        if !name.is_empty() && dir.join(&name).exists() { return Ok(None); }
        let url = match build["url"].as_str() {
            Some(u) => Some(u.to_string()),
            None => {
                let cf = &build["cf"];
                let (pid, fid) = (s(&cf["projectID"]).parse::<u64>().unwrap_or(0), cf["fileID"].as_u64().unwrap_or(0));
                crate::curseforge::download_url(pid, fid, &s(&cf["fileName"])).await
            }
        };
        let Some(url) = url else { return Ok(None) };
        std::fs::create_dir_all(&dir)?;
        let last = url.split('?').next().unwrap_or("").rsplit('/').next().unwrap_or("").to_string();
        let file = urlencoding::decode(&last).map(|c| c.into_owned()).unwrap_or(last);
        let bytes = crate::http::CLIENT.get(&url).send().await?.error_for_status()?.bytes().await?;
        std::fs::write(dir.join(&file), &bytes)?;
        let replaced = crate::content::replace_same_mod_id(&dir, &file);
        log(format!("[update] {}: {file}{}", title.as_deref().unwrap_or("Its mod"), if replaced.is_empty() { String::new() } else { format!(" (was {})", replaced.join(", ")) }));
        return Ok(Some(file));
    }
    if p["packVersionId"] == build["id"] { return Ok(None); }
    let tmp = crate::modpacks::download_to_temp(&s(&build["url"]), "mrpack", |_, _| {}).await?;
    let r = super::modpacks::update_pack_from(b, id, &tmp, &[], &[]).await;
    let _ = std::fs::remove_file(&tmp);
    r?;
    let mut list = profiles::load(&b.paths);
    if let Some(x) = list.iter_mut().find(|x| profiles::id_of(x) == id) { x["packVersionId"] = build["id"].clone(); }
    profiles::save(&b.paths, &list)?;
    log(format!("[update] {}: now {}", title.as_deref().unwrap_or("Its pack"), s(&build["fileName"])));
    Ok(Some(s(&build["fileName"])))
}

// ── While it runs, and after ──────────────────────────────────────────────

/// A world opened straight from a shortcut or the worlds tab is claimed in
/// the cloud while it is played.
pub fn claim_world(b: &Arc<Backend>, id: &str, pid: u32, world: &str) {
    if world.is_empty() { return; }
    b.life.claims.lock().insert(pid, (id.to_string(), world.to_string()));
    let (b, id, world) = (b.clone(), id.to_string(), world.to_string());
    tokio::spawn(async move {
        loop {
            if !b.life.claims.lock().contains_key(&pid) { return; }
            super::cloud::world_claim(&b, &id, &world, false).await;
            tokio::time::sleep(std::time::Duration::from_secs(120)).await;
        }
    });
}

/// After a game has gone: its claim given back, its shared relay tunnel
/// closed, the shared options and servers synced again (the game detached
/// servers.dat by saving it), and a crash said out loud.
pub async fn after_exit(b: &Arc<Backend>, id: &str, name: &str, pid: u32, code: Option<i32>) {
    if let Some((inst, world)) = b.life.claims.lock().remove(&pid) {
        let b2 = b.clone();
        tokio::spawn(async move { super::cloud::world_claim(&b2, &inst, &world, true).await; });
    }
    super::relay::close_share(b, &format!("instance-{id}"), "").await;
    let _ = crate::servers_dat::apply(&b.paths, &b.store);
    report_crash(b, id, name, pid, code).await;
}

// ── Dev logging ───────────────────────────────────────────────────────────

/// The Java agent that records the game's last moments (tools/devlog-agent),
/// carried in the binary and written out beside the launcher's data.
const DEVLOG_AGENT: &[u8] = include_bytes!("../../assets/devlog-agent.jar");

/// Where an instance's dev-logging sessions are kept: one folder per launch,
/// the newest few.
pub fn devlog_root(root: &Path) -> PathBuf { root.join("logs").join("redstone-dev") }

/// The JVM arguments dev logging adds: Java's own crash file (hs_err) where
/// the crash window looks for it, and the agent, writing into a new folder
/// for this launch. Nothing at all when the agent cannot be put in place:
/// the game starts as it would have.
pub fn devlog_args(p: &crate::paths::Paths, root: &Path, log: &dyn Fn(String)) -> Vec<String> {
    let jar = p.data.join("devlog").join("devlog-agent.jar");
    let current = std::fs::metadata(&jar).map(|m| m.len() == DEVLOG_AGENT.len() as u64).unwrap_or(false)
        && std::fs::read(&jar).map(|b| b == DEVLOG_AGENT).unwrap_or(false);
    if !current {
        if let Err(e) = std::fs::create_dir_all(jar.parent().unwrap()).and_then(|_| std::fs::write(&jar, DEVLOG_AGENT)) {
            log(format!("[WARN] Dev logging is off for this launch: couldn't write its agent ({e})"));
            return vec![];
        }
    }
    let sessions = devlog_root(root);
    // The newest five sessions are plenty to compare; older ones go.
    let mut old: Vec<PathBuf> = std::fs::read_dir(&sessions).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    old.sort();
    while old.len() >= 5 { let _ = std::fs::remove_dir_all(old.remove(0)); }
    let dir = sessions.join(profiles::now_ms().to_string());
    let _ = std::fs::create_dir_all(&dir);
    let _ = std::fs::create_dir_all(root.join("crash-reports"));
    log(format!("[INFO] Dev logging: recording into {}", dir.display()));
    vec![
        format!("-XX:ErrorFile={}", root.join("crash-reports").join("hs_err_pid%p.log").display()),
        format!("-javaagent:{}={}", jar.display(), dir.display()),
    ]
}

/// The newest dev-logging session's two files, when it was written during
/// this game (its timeline touched in the last `within_ms`).
fn devlog_session(root: &Path, within_ms: u128) -> (Option<String>, Option<String>) {
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(devlog_root(root)).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let Some(d) = dirs.pop() else { return (None, None) };
    let t = d.join("timeline.log");
    if !t.exists() || !recent(&t, within_ms) { return (None, None); }
    (std::fs::read_to_string(&t).ok().map(|x| cut(&x, 200_000)), std::fs::read_to_string(d.join("last-moments.txt")).ok().map(|x| head(&x, 200_000)))
}

/// The part of a log that shows the failure: the report the game printed, or
/// the last stack trace with a little context above it.
pub fn crash_from_log(lines: &[String]) -> Option<(String, &'static str)> {
    if let Some(i) = lines.iter().rposition(|l| l.contains("---- Minecraft Crash Report ----")) {
        return Some((lines[i..].join("\n"), "log-report"));
    }
    static THROW: once_cell::sync::Lazy<[regex::Regex; 3]> = once_cell::sync::Lazy::new(|| [
        regex::Regex::new(r"^\s*(Exception in thread|Caused by:)").unwrap(),
        regex::Regex::new(r"(^|\s)(java|javax|net|com|org|io|cpw)\.[\w.$]*(Exception|Error)(:|\s|$)").unwrap(),
        regex::Regex::new(r"\b[A-Za-z_$][\w$]*(Exception|Error):").unwrap(),
    ]);
    static CHAIN: once_cell::sync::Lazy<regex::Regex> = once_cell::sync::Lazy::new(|| regex::Regex::new(r"^\s*(Caused by:|\s*at |\.\.\. \d+ more)").unwrap());
    let mut start = lines.iter().rposition(|l| THROW.iter().any(|r| r.is_match(l)))?;
    while start > 0 && CHAIN.is_match(&lines[start - 1]) { start -= 1; }
    Some((lines[start.saturating_sub(12)..].join("\n"), "log-trace"))
}

fn recent(p: &Path, within_ms: u128) -> bool {
    std::fs::metadata(p).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok()).map(|e| e.as_millis() < within_ms).unwrap_or(false)
}

fn newest_matching(dirs: &[PathBuf], keep: impl Fn(&str) -> bool, within_ms: u128) -> Option<PathBuf> {
    let mut found: Vec<(std::time::SystemTime, PathBuf)> = vec![];
    for d in dirs {
        for e in std::fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            if !keep(&n) || !recent(&e.path(), within_ms) { continue; }
            if let Ok(t) = e.metadata().and_then(|m| m.modified()) { found.push((t, e.path())); }
        }
    }
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().next().map(|x| x.1)
}

fn cut(s: &str, n: usize) -> String { if s.len() <= n { s.to_string() } else { let mut i = s.len() - n; while !s.is_char_boundary(i) { i += 1; } s[i..].to_string() } }
fn head(s: &str, n: usize) -> String { if s.len() <= n { s.to_string() } else { let mut i = n; while !s.is_char_boundary(i) { i -= 1; } s[..i].to_string() } }

/// Windows' own record of a process that died on a bad memory access with
/// no file of the JVM's: the Application Error event naming the module.
#[cfg(windows)]
async fn windows_fault_for(pid: u32) -> Option<String> {
    let ps = "Get-WinEvent -FilterHashtable @{LogName='Application'; Id=1000; StartTime=(Get-Date).AddMinutes(-20)} -MaxEvents 30 -ErrorAction SilentlyContinue | ForEach-Object { $_.Message; '-----' }";
    let out = tokio::process::Command::new("powershell.exe").args(["-NoProfile", "-NonInteractive", "-Command", ps]).creation_flags(0x08000000).output().await.ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let re = regex::Regex::new(&format!(r"(?i)process id:\s*0x{:x}(?:[^0-9a-f]|$)", pid)).ok()?;
    text.split("-----").find(|m| re.is_match(m)).map(|m| m.trim().to_string())
}
#[cfg(not(windows))]
async fn windows_fault_for(_: u32) -> Option<String> { None }

/// A game that died rather than was closed: what the game and Java wrote
/// about it, for the crash window (instance-crashed).
pub async fn report_crash(b: &Arc<Backend>, id: &str, name: &str, pid: u32, code: Option<i32>) {
    let Some(code) = code else { return };
    if code == 0 || code == 143 || code == 130 { return; }
    let tail = b.runs.live_tail(id, 400);
    let said = tail.join("\n");
    // The loader refusing its mods is offered while its window is up, not here.
    if resolution_failed(&said) { return; }
    if code == 1 {
        let crashed = regex::Regex::new(r"(?i)Exception in thread|FATAL|displayFatalErrorAndExit|Caused by:|\bERROR\b.*(?:failed|cannot|could not)").unwrap().is_match(&said);
        if !crashed { return; }
    }
    let dir = profiles::get(&b.paths, id).map(|p| profiles::root_of(&b.paths, &p)).unwrap_or_else(|| b.paths.instance_root(id, None));
    const TEN_MIN: u128 = 10 * 60 * 1000;
    let (mut report, mut kind, mut path): (Option<String>, Option<&str>, Option<PathBuf>) = (None, None, None);
    if let Some(f) = newest_matching(&[dir.join("crash-reports")], |n| n.ends_with(".txt"), TEN_MIN) {
        if let Ok(t) = std::fs::read_to_string(&f) { report = Some(head(&t, 60000)); kind = Some("file"); path = Some(f); }
    }
    let crash_file = report.clone();
    // Java's own crash file, read whether or not the game wrote a report too:
    // the diagnosis wants the module it names.
    let hs = regex::Regex::new(r"(?i)^hs_err_pid\d+\.log$").unwrap();
    let hs_err = newest_matching(&[dir.clone(), dir.join("crash-reports")], |n| hs.is_match(n), TEN_MIN)
        .and_then(|f| std::fs::read_to_string(&f).ok().map(|t| (f, t)));
    if report.is_none() {
        if let Some((f, t)) = &hs_err {
            let lines: Vec<&str> = t.lines().collect();
            let stop = lines.iter().position(|l| l.starts_with("---------------  P R O C E S S  ---------------")).filter(|&i| i > 0).unwrap_or(lines.len().min(120));
            report = Some(head(&lines[..stop].join("\n"), 60000)); kind = Some("jvm"); path = Some(f.clone());
        }
    }
    let win_event = if hs_err.is_none() && (code == -1073741819 || code as u32 == 3221225477) { windows_fault_for(pid).await } else { None };
    if report.is_none() {
        if let Some(ev) = &win_event { report = Some(ev.clone()); kind = Some("windows-event"); }
    }
    if report.is_none() {
        let all = b.runs.live_tail(id, 2000);
        if let Some((t, k)) = crash_from_log(&all) { report = Some(cut(&t, 60000)); kind = Some(k); }
    }
    let only_reporter = report.as_ref().map(|r| r.contains("displayFatalErrorAndExit") || r.contains("rendererFuture")).unwrap_or(true);
    if only_reporter {
        for log in ["logs/latest.log", "logs/debug.log", "logs/fml-client-latest.log"] {
            let at = dir.join(log);
            if !at.exists() || !recent(&at, TEN_MIN) { continue; }
            let Ok(t) = std::fs::read_to_string(&at) else { continue };
            let lines: Vec<String> = t.lines().map(String::from).collect();
            let own = lines[lines.len().saturating_sub(120)..].to_vec();
            let text = cut(&crash_from_log(&own).map(|x| x.0).unwrap_or_else(|| own.join("\n")), 60000);
            if !text.trim().is_empty() {
                report = Some(format!("{}--- {log} ---\n{text}", report.map(|r| r + "\n\n").unwrap_or_default()));
                kind = kind.or(Some("game-log"));
            }
            break;
        }
    }
    // What it all adds up to, with the dev-logging record when there is one.
    let (timeline, moments) = devlog_session(&dir, TEN_MIN);
    let log_text = b.runs.live_tail(id, 2000).join("\n");
    let diagnosis = crate::crashdiag::diagnose(&crate::crashdiag::Inputs {
        code, hs_err: hs_err.as_ref().map(|x| x.1.as_str()), win_event: win_event.as_deref(), crash_report: crash_file.as_deref(),
        log: &log_text, timeline: timeline.as_deref(), moments: moments.as_deref(),
    });
    let dev_dir = timeline.is_some().then(|| {
        let mut d: Vec<PathBuf> = std::fs::read_dir(devlog_root(&dir)).into_iter().flatten().flatten().map(|e| e.path()).collect();
        d.sort(); d.pop()
    }).flatten();
    b.emit.emit("instance-crashed", json!({ "profileId": id, "name": if name.is_empty() { id } else { name }, "code": code, "tail": tail,
        "report": report, "reportKind": kind, "reportPath": path, "at": profiles::now_ms(),
        "diagnosis": diagnosis, "devlogPath": dev_dir, "moments": moments }));
}

// ── By itself ─────────────────────────────────────────────────────────────

/// Instances set to follow the newest release (or snapshot) moved onto it:
/// never under a running game, only ever forward, and one made from a mod
/// or pack only once that has a build for the new version. Their mods move
/// with them.
pub async fn auto_update_tracked(b: &Arc<Backend>) {
    use std::sync::atomic::Ordering;
    if b.life.auto_updating.swap(true, Ordering::SeqCst) { return; }
    let r: anyhow::Result<()> = async {
        let m = crate::versions::manifest().await?;
        let all = m["versions"].as_array().cloned().unwrap_or_default();
        let by_id = |v: &str| all.iter().find(|x| x["id"] == v).cloned();
        let mut list = profiles::load(&b.paths);
        let running: Vec<String> = b.running.list.lock().iter().map(|x| x.0.clone()).collect();
        let mut changed = vec![];
        for p in list.iter_mut() {
            if !p["autoUpdateVersion"].as_bool().or(p["alwaysUpdate"].as_bool()).unwrap_or(false) { continue; }
            let id = profiles::id_of(p);
            if running.contains(&id) { continue; }
            let Some(cur) = by_id(&s(&p["version"])) else { continue };
            let target = if cur["type"] == "release" { s(&m["latest"]["release"]) } else { s(&m["latest"]["snapshot"]) };
            let Some(tgt) = by_id(&target) else { continue };
            if target == s(&p["version"]) || s(&tgt["releaseTime"]) <= s(&cur["releaseTime"]) { continue; }
            if let Some(origin) = origin_of(p) {
                if origin_build_for(&origin, &target, p["loader"].as_str().unwrap_or("vanilla")).await.is_none() {
                    b.devlog(format!("[auto-update] {id} stays on {}: {} has no {target} build yet", s(&p["version"]), s(&origin["title"])));
                    continue;
                }
            }
            let before = p.clone();
            p["version"] = json!(target);
            p["name"] = json!(crate::migrate::renamed_for_change(&before, p));
            changed.push((id, target, p["loader"].as_str().unwrap_or("vanilla").to_string(), profiles::root_of(&b.paths, p)));
        }
        if changed.is_empty() { return Ok(()); }
        profiles::save(&b.paths, &list)?;
        b.profiles_updated();
        for (id, version, loader, root) in changed {
            b.devlog(format!("[auto-update] instance {id} -> {version}"));
            let tell = |m: Value| {
                let mut x = json!({ "profileId": id, "version": version });
                for (k, v) in m.as_object().into_iter().flatten() { x[k] = v.clone(); }
                b.emit.emit("instance-migrate", x);
            };
            tell(json!({ "start": true }));
            let report = crate::migrate::migrate(&root, &version, &loader, &tell).await;
            tell(json!({ "done": true, "report": report }));
            b.emit.emit("mods-changed", json!({ "type": "instance", "id": id }));
        }
        b.profiles_updated();
        Ok(())
    }.await;
    if let Err(e) = r { b.devlog(format!("[auto-update] {e:#}")); }
    b.life.auto_updating.store(false, Ordering::SeqCst);
}

/// Per-size head files an older build left in the head cache.
pub fn prune_sized_heads(data: &Path) {
    let re = regex::Regex::new(r"-\d+\.png$").unwrap();
    let dir = data.join("textures").join("heads");
    let mut gone = 0;
    for e in std::fs::read_dir(&dir).into_iter().flatten().flatten() {
        if re.is_match(&e.file_name().to_string_lossy()) && std::fs::remove_file(e.path()).is_ok() { gone += 1; }
    }
    if gone > 0 { eprintln!("head cache: dropped {gone} per-size head file(s)"); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_loader_refusals() {
        let fabric = "Mod resolution failed\nMore details:\n - Mod 'Sodium' (sodium) 0.9.4+mc26.4 requires any 26.4.x version of 'Minecraft' (minecraft), but only the wrong version is present: 26.3!\n - Mod 'X' (x) 1.0 requires any version of fabric-api, which is missing!\n - Mod 'X' (x) 1.0 requires any version of fabric-api, which is missing!\n - Mod 'A' (a) 1.0 is incompatible with any version of 'B' (b), but a matching version is present: 2.0!";
        let i = resolution_issues(fabric);
        assert_eq!(i.len(), 3);
        assert_eq!(i[0]["kind"], "wrong-game");
        assert_eq!(i[0]["present"], "26.3");
        assert_eq!(i[1]["kind"], "missing");
        assert_eq!(i[1]["depId"], "fabric-api");
        assert_eq!(i[2]["kind"], "conflict");
        let forge = "Missing or unsupported mandatory dependencies:\n\tMod ID: 'architectury', Requested by: 'rei', Expected range: '[13,)', Actual version: '[MISSING]'";
        let f = resolution_issues(forge);
        assert_eq!(f[0]["kind"], "missing");
        assert_eq!(f[0]["modId"], "rei");
        assert!(resolution_issues("all fine").is_empty());
    }

    #[test]
    fn finds_the_failure_in_a_log() {
        let lines: Vec<String> = ["boot", "[main/ERROR]: oops", "java.lang.IllegalStateException: bad", "\tat a.b(c)", "\tat d.e(f)"].iter().map(|s| s.to_string()).collect();
        let (t, k) = crash_from_log(&lines).unwrap();
        assert_eq!(k, "log-trace");
        assert!(t.contains("IllegalStateException"));
        assert!(crash_from_log(&["fine".to_string()]).is_none());
    }

    #[test]
    fn datapacks_and_links() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        std::fs::create_dir_all(r.join("datapacks/dp")).unwrap();
        std::fs::write(r.join("datapacks/dp/pack.mcmeta"), "{}").unwrap();
        std::fs::write(r.join("datapacks/z.zip"), "z").unwrap();
        std::fs::create_dir_all(r.join("saves/W")).unwrap();
        std::fs::write(r.join("saves/W/level.dat"), "x").unwrap();
        std::fs::create_dir_all(r.join("saves/notaworld")).unwrap();
        assert_eq!(spread_datapacks(r), 2);
        assert!(r.join("saves/W/datapacks/dp/pack.mcmeta").exists());
        assert_eq!(spread_datapacks(r), 0);
        std::fs::write(r.join("allowed_symlinks.txt"), "mine\n").unwrap();
        assert!(write_allowed_symlinks(r).is_empty());
        assert_eq!(std::fs::read_to_string(r.join("allowed_symlinks.txt")).unwrap(), "mine\n");
        #[cfg(unix)]
        {
            let other = tempfile::tempdir().unwrap();
            std::fs::create_dir_all(r.join("resourcepacks")).unwrap();
            std::os::unix::fs::symlink(other.path(), r.join("resourcepacks/linked")).unwrap();
            let t = write_allowed_symlinks(r);
            assert_eq!(t.len(), 1);
            let text = std::fs::read_to_string(r.join("allowed_symlinks.txt")).unwrap();
            assert!(text.starts_with("mine\n# --- Redstone"));
            assert!(text.contains(&format!("[prefix]{}", std::fs::canonicalize(other.path()).unwrap().display())));
        }
    }
}
