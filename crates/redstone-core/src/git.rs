//! Git for a mod project: the computer's git (or one the launcher fetched),
//! run without prompts and with a GitHub token scoped to github.com; the
//! repository's state in one go; fetch, fast-forward pull, checkout, remotes,
//! cloning. And GitHub CLI for signing in. As backend/git.js and
//! backend/github-auth.js do it.

use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

fn re(s: &str) -> regex::Regex { regex::Regex::new(s).unwrap() }

fn on_path(names: &[&str]) -> Option<PathBuf> {
    std::env::split_paths(&std::env::var_os("PATH")?).flat_map(|d| names.iter().map(move |n| d.join(n))).find(|p| p.is_file())
}

pub fn git_on_path() -> Option<PathBuf> { on_path(if cfg!(windows) { &["git.exe", "git.cmd", "git.bat"] } else { &["git"] }) }

pub fn own_git(data: &Path) -> Option<PathBuf> {
    [["cmd", "git.exe"], ["bin", "git.exe"], ["bin", "git"]].iter().map(|r| data.join("git").join(r[0]).join(r[1])).find(|p| p.exists())
}

/// The git to run and where it came from ("system" first, then "own").
pub fn which(data: &Path) -> (Option<PathBuf>, Option<&'static str>) {
    if let Some(p) = git_on_path() { return (Some(p), Some("system")); }
    if let Some(p) = own_git(data) { return (Some(p), Some("own")); }
    (None, None)
}

pub fn host_of(url: &str) -> Option<String> { url::Url::parse(url).ok()?.host_str().map(|h| h.to_lowercase()) }

pub struct Out { pub ok: bool, pub code: i32, pub out: String, pub err: String }
impl Out {
    pub fn fail(e: impl Into<String>) -> Out { Out { ok: false, code: -1, out: String::new(), err: e.into() } }
}

#[derive(Default, Clone)]
pub struct Opts { pub cwd: Option<PathBuf>, pub token: Option<String>, pub url: Option<String>, pub timeout_s: Option<u64> }

/// Runs git once; "git said no" is an answer, not an error. `on_line`
/// hears each line (progress goes to stderr) as it comes.
pub async fn run(bin: Option<&Path>, args: &[&str], o: &Opts, on_line: Option<&(dyn Fn(&str) + Send + Sync)>) -> Out {
    Box::pin(run_inner(bin, args, o, on_line)).await
}

async fn run_inner(bin: Option<&Path>, args: &[&str], o: &Opts, on_line: Option<&(dyn Fn(&str) + Send + Sync)>) -> Out {
    use tokio::io::AsyncReadExt;
    let Some(bin) = bin else { return Out::fail("There is no Git on this computer.") };
    let mut c = tokio::process::Command::new(bin);
    c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    if let Some(d) = &o.cwd { c.current_dir(d); }
    c.env("GIT_TERMINAL_PROMPT", "0").env("GCM_INTERACTIVE", "never").env_remove("GIT_ASKPASS").env_remove("SSH_ASKPASS")
        .env("GIT_SSH_COMMAND", format!("{} -o BatchMode=yes", std::env::var("GIT_SSH_COMMAND").unwrap_or("ssh".into())));
    if let (Some(t), Some(u)) = (&o.token, &o.url) {
        if host_of(u).as_deref() == Some("github.com") {
            use base64::Engine;
            let auth = base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{t}"));
            c.env("GIT_CONFIG_COUNT", "1").env("GIT_CONFIG_KEY_0", "http.https://github.com/.extraheader").env("GIT_CONFIG_VALUE_0", format!("Authorization: Basic {auth}"));
        }
    }
    #[cfg(windows)]
    { c.creation_flags(0x08000000); }
    let mut child = match c.spawn() { Ok(ch) => ch, Err(e) => return Out::fail(e.to_string()) };
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let work = async {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let mut a = vec![0u8; 4096];
        let mut b = vec![0u8; 4096];
        let (mut a_done, mut b_done) = (false, false);
        while !(a_done && b_done) {
            tokio::select! {
                r = so.read(&mut a), if !a_done => match r { Ok(0) | Err(_) => a_done = true, Ok(n) => { out.extend_from_slice(&a[..n]); if let Some(f) = on_line { for l in String::from_utf8_lossy(&a[..n]).split(['\n', '\r']) { if !l.trim().is_empty() { f(l); } } } } },
                r = se.read(&mut b), if !b_done => match r { Ok(0) | Err(_) => b_done = true, Ok(n) => { err.extend_from_slice(&b[..n]); if let Some(f) = on_line { for l in String::from_utf8_lossy(&b[..n]).split(['\n', '\r']) { if !l.trim().is_empty() { f(l); } } } } },
            }
        }
        let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1);
        Out { ok: code == 0, code, out: String::from_utf8_lossy(&out).into_owned(), err: String::from_utf8_lossy(&err).into_owned() }
    };
    match tokio::time::timeout(std::time::Duration::from_secs(o.timeout_s.unwrap_or(120)), work).await {
        Ok(o) => o,
        Err(_) => Out { ok: false, code: -1, out: String::new(), err: "\nIt took too long and was stopped.".into() },
    }
}

fn at(dir: &Path) -> Opts { Opts { cwd: Some(dir.to_path_buf()), ..Default::default() } }
fn first_line(s: &str) -> String { s.lines().next().unwrap_or("").trim().to_string() }

pub async fn top_level(bin: Option<&Path>, dir: &Path) -> Option<PathBuf> {
    let r = run(bin, &["rev-parse", "--show-toplevel"], &Opts { timeout_s: Some(15), ..at(dir) }, None).await;
    let t = r.out.trim();
    (r.ok && !t.is_empty()).then(|| PathBuf::from(t))
}

fn commits(text: &str) -> Vec<Value> {
    text.lines().filter(|l| !l.is_empty()).map(|l| {
        let p: Vec<&str> = l.split('\x1f').collect();
        json!({ "hash": p.first(), "short": p.get(1), "subject": p.get(2), "author": p.get(3), "when": p.get(4) })
    }).collect()
}

/// Everything the Git tab shows about a repository.
pub async fn info(bin: Option<&Path>, dir: &Path) -> Value {
    let Some(top) = top_level(bin, dir).await else { return json!({ "repo": false }) };
    let o = Opts { timeout_s: Some(20), ..at(&top) };
    let fmt = "--pretty=%H%x1f%h%x1f%s%x1f%an%x1f%aI";
    let (a1, a2) = (["log", "-1", fmt], ["log", "-15", fmt]);
    let (br, head, status, remotes, up, log, tag) = tokio::join!(
        run(bin, &["rev-parse", "--abbrev-ref", "HEAD"], &o, None),
        run(bin, &a1, &o, None),
        run(bin, &["status", "--porcelain"], &o, None),
        run(bin, &["remote", "-v"], &o, None),
        run(bin, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{upstream}"], &o, None),
        run(bin, &a2, &o, None),
        run(bin, &["describe", "--tags", "--exact-match"], &o, None),
    );
    let branch = first_line(&br.out);
    let detached = branch == "HEAD" || branch.is_empty();
    let upstream = if up.ok { Some(first_line(&up.out)) } else { None };
    let (mut ahead, mut behind) = (0i64, 0i64);
    if let Some(u) = &upstream {
        let c = run(bin, &["rev-list", "--left-right", "--count", &format!("{u}...HEAD")], &o, None).await;
        if c.ok {
            let n: Vec<i64> = first_line(&c.out).split_whitespace().map(|x| x.parse().unwrap_or(0)).collect();
            behind = n.first().copied().unwrap_or(0);
            ahead = n.get(1).copied().unwrap_or(0);
        }
    }
    let mut rem = Map::new();
    let rre = re(r"^(\S+)\s+(\S+)\s+\((fetch|push)\)$");
    for l in remotes.out.lines() {
        if let Some(c) = rre.captures(l.trim()) {
            let e = rem.entry(c[1].to_string()).or_insert(json!({}));
            e[&c[3]] = json!(&c[2]);
        }
    }
    let changes: Vec<Value> = status.out.lines().filter(|l| !l.is_empty()).map(|l| {
        let st = l.get(..2).unwrap_or("").trim();
        json!({ "state": if st.is_empty() { "?" } else { st }, "file": l.get(3..).unwrap_or("") })
    }).collect();
    json!({ "repo": true, "dir": top, "branch": if detached { Value::Null } else { json!(branch) }, "detached": detached,
        "tag": if tag.ok { json!(first_line(&tag.out)) } else { Value::Null }, "head": commits(&head.out).into_iter().next(),
        "upstream": upstream, "ahead": ahead, "behind": behind, "remotes": rem,
        "changes": changes.iter().take(40).collect::<Vec<_>>(), "changeCount": changes.len(), "commits": commits(&log.out) })
}

pub async fn branches(bin: Option<&Path>, dir: &Path) -> Value {
    let local = run(bin, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)%09%(upstream:short)", "refs/heads"], &at(dir), None).await;
    let remote = run(bin, &["for-each-ref", "--sort=-committerdate", "--format=%(refname:short)%09%(symref)", "refs/remotes"], &at(dir), None).await;
    let mine: Vec<Value> = local.out.lines().filter(|l| !l.is_empty()).map(|l| { let mut p = l.split('\t'); json!({ "name": p.next(), "upstream": p.next().filter(|s| !s.is_empty()) }) }).collect();
    let have: Vec<String> = mine.iter().filter_map(|b| b["name"].as_str().map(String::from)).collect();
    let mut theirs = vec![];
    for l in remote.out.lines().filter(|l| !l.is_empty()) {
        let mut p = l.split('\t');
        let (name, symref) = (p.next().unwrap_or(""), p.next().unwrap_or(""));
        if !symref.is_empty() || name.ends_with("/HEAD") || !name.contains('/') { continue; }
        let bare = name.split_once('/').map(|x| x.1).unwrap_or(name);
        if have.iter().any(|h| h == bare) { continue; }
        theirs.push(json!({ "name": name, "makes": bare }));
    }
    json!({ "local": mine, "remote": theirs })
}

pub async fn checkout(bin: Option<&Path>, dir: &Path, r: &str, as_branch: bool, o: &Opts) -> Out {
    let want = r.trim();
    if want.is_empty() { return Out::fail("Nothing to check out"); }
    let mut args = vec!["checkout".to_string()];
    if as_branch { if let Some(c) = re(r"^([^/\s]+)/(.+)$").captures(want) { args.extend(["-B".into(), c[2].to_string(), "--track".into()]); } }
    args.extend([want.to_string(), "--".into()]);
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    run(bin, &a, &Opts { cwd: Some(dir.into()), timeout_s: Some(120), ..o.clone() }, None).await
}
pub async fn fetch_all(bin: Option<&Path>, dir: &Path, o: &Opts) -> Out { run(bin, &["fetch", "--all", "--prune", "--tags"], &Opts { cwd: Some(dir.into()), timeout_s: Some(180), ..o.clone() }, None).await }
pub async fn pull(bin: Option<&Path>, dir: &Path, o: &Opts) -> Out { run(bin, &["pull", "--ff-only"], &Opts { cwd: Some(dir.into()), timeout_s: Some(180), ..o.clone() }, None).await }

pub async fn set_remote(bin: Option<&Path>, dir: &Path, name: &str, url: &str, o: &Opts) -> Out {
    let who = if name.trim().is_empty() { "origin" } else { name.trim() };
    let where_ = url.trim();
    if !re(r"^[\w.-]+$").is_match(who) { return Out::fail("That is not a remote's name"); }
    if where_.is_empty() { return Out::fail("Give it a URL"); }
    if !re(r"^(https?://|git@|ssh://|git://)").is_match(where_) { return Out::fail("A remote is an https:// or ssh URL"); }
    let have = run(bin, &["remote"], &at(dir), None).await;
    let known = have.out.lines().any(|l| l.trim() == who);
    let args = if known { ["remote", "set-url", who, where_] } else { ["remote", "add", who, where_] };
    run(bin, &args, &Opts { cwd: Some(dir.into()), ..o.clone() }, None).await
}

/// Whether something can be cloned, and the folder it would make:
/// Ok((url, name, host)).
pub fn read_clone_url(url: &str) -> Result<(String, String, String), String> {
    let raw = url.trim();
    if raw.is_empty() { return Err("Paste the repository's address".into()); }
    if let Some(c) = re(r"^([\w.-]+)/([\w.-]+?)(?:\.git)?$").captures(raw) {
        if !re(r"^[a-z]+:").is_match(raw) { return Ok((format!("https://github.com/{}/{}.git", &c[1], &c[2]), c[2].to_string(), "github.com".into())); }
    }
    if let Some(c) = re(r"^git@([\w.-]+):([\w./-]+?)(?:\.git)?$").captures(raw) {
        return Ok((raw.into(), c[2].rsplit('/').next().unwrap_or("").into(), c[1].to_lowercase()));
    }
    let u = url::Url::parse(raw).map_err(|_| "That is not a repository address".to_string())?;
    if !["https", "http", "ssh", "git"].contains(&u.scheme()) { return Err("A repository is an https:// or ssh address".into()); }
    let name = u.path().trim_end_matches('/').rsplit('/').next().unwrap_or("").trim_end_matches(".git").to_string();
    if name.is_empty() { return Err("That address has no repository in it".into()); }
    Ok((u.to_string(), name, u.host_str().unwrap_or("").to_lowercase()))
}

pub fn same_repository(a: &str, b: &str) -> bool {
    let norm = |u: &str| -> String {
        let mut s = u.trim().to_string();
        if s.is_empty() { return s; }
        if let Some(c) = re(r"^[\w.-]+@([\w.-]+):(.+)$").captures(&s) { s = format!("{}/{}", &c[1], &c[2]); }
        else if let (Some(c), false) = (re(r"^([\w.-]+)/([\w.-]+?)(?:\.git)?$").captures(&s), re(r"(?i)^[a-z]+:").is_match(&s)) { s = format!("github.com/{}/{}", &c[1], &c[2]); }
        else if let Ok(x) = url::Url::parse(&s) { s = format!("{}{}", x.host_str().unwrap_or(""), x.path()); }
        let s = s.trim_end_matches('/').to_string();
        let s = re(r"(?i)\.git$").replace(&s, "").into_owned();
        s.trim_end_matches('/').to_lowercase()
    };
    let (x, y) = (norm(a), norm(b));
    !x.is_empty() && x == y
}

pub async fn origin_of(bin: Option<&Path>, dir: &Path) -> Option<String> {
    if !dir.join(".git").exists() { return None; }
    let r = run(bin, &["remote", "get-url", "origin"], &at(dir), None).await;
    r.ok.then(|| r.out.trim().to_string())
}

/// Clones into `<parent>/<name>`, never on top of something else (the same
/// repository already there is used as it is). Ok((dest, url, host, reused)).
pub async fn clone(bin: Option<&Path>, url: &str, parent: &Path, name: Option<&str>, branch: Option<&str>, token: Option<String>, on_line: &(dyn Fn(&str) + Send + Sync)) -> Result<(PathBuf, String, String, bool), (String, Option<String>)> {
    let (u, n, host) = read_clone_url(url).map_err(|e| (e, None))?;
    let dest = parent.join(name.filter(|x| !x.is_empty()).unwrap_or(&n));
    if dest.exists() && std::fs::read_dir(&dest).map(|mut r| r.next().is_some()).unwrap_or(false) {
        if same_repository(&origin_of(bin, &dest).await.unwrap_or_default(), &u) { return Ok((dest, u, host, true)); }
        return Err((format!("There is already something else in {}", dest.display()), Some(host)));
    }
    let mut args = vec!["clone".to_string(), "--progress".into()];
    if let Some(b) = branch.filter(|b| !b.is_empty()) { args.extend(["--branch".into(), b.into()]); }
    args.extend(["--".into(), u.clone(), dest.to_string_lossy().into()]);
    let a: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let r = run(bin, &a, &Opts { token, url: Some(u.clone()), timeout_s: Some(900), ..Default::default() }, Some(on_line)).await;
    if r.ok { Ok((dest, u, host, false)) } else { Err((r.err.trim().to_string(), Some(host))) }
}

pub fn no_git_advice() -> Value {
    if cfg!(windows) { json!({ "canFetch": true, "say": "The launcher can fetch a small copy of Git for itself." }) }
    else if cfg!(target_os = "macos") { json!({ "canFetch": false, "say": "Install Git first — `xcode-select --install` in a terminal is the quickest way." }) }
    else { json!({ "canFetch": false, "say": "Install Git with your package manager — `sudo apt install git`, or whatever yours is." }) }
}

pub fn min_git_asset(release: &Value) -> Option<Value> {
    let bits = match std::env::consts::ARCH { "aarch64" => "arm64", "x86_64" => "64-bit", _ => "32-bit" };
    let want: Vec<&Value> = release["assets"].as_array()?.iter().filter(|a| { let n = a["name"].as_str().unwrap_or(""); n.starts_with("MinGit-") && n.ends_with(".zip") && !n.to_lowercase().contains("busybox") }).collect();
    want.iter().find(|a| a["name"].as_str().unwrap_or("").contains(bits)).or_else(|| want.iter().find(|a| a["name"].as_str().unwrap_or("").contains("64-bit"))).map(|v| (*v).clone())
}

// ── GitHub CLI, for signing in ─────────────────────────────────────────────

pub fn gh_exe_in(dir: &Path) -> Option<PathBuf> {
    let exe = if cfg!(windows) { "gh.exe" } else { "gh" };
    let mut stack = vec![dir.to_path_buf()];
    let mut n = 0;
    while let Some(d) = stack.pop() {
        n += 1;
        if n > 4000 { break; }
        for e in std::fs::read_dir(&d).into_iter().flatten().flatten() {
            let p = e.path();
            if p.is_dir() { stack.push(p); } else if e.file_name() == exe && p.parent().and_then(|x| x.file_name()).map(|x| x == "bin").unwrap_or(false) { return Some(p); }
        }
    }
    None
}
pub fn own_gh(data: &Path) -> Option<PathBuf> { gh_exe_in(&data.join("gh")) }
pub fn gh_on_path() -> Option<PathBuf> {
    if let Some(p) = on_path(if cfg!(windows) { &["gh.exe", "gh.cmd"] } else { &["gh"] }) { return Some(p); }
    if cfg!(windows) {
        for p in [PathBuf::from(std::env::var("ProgramFiles").unwrap_or("C:\\Program Files".into())).join("GitHub CLI/gh.exe"), PathBuf::from(std::env::var("LOCALAPPDATA").unwrap_or_default()).join("Programs/GitHub CLI/gh.exe")] {
            if p.exists() { return Some(p); }
        }
    }
    None
}
pub fn gh_bin(data: &Path) -> Option<PathBuf> { own_gh(data).or_else(gh_on_path) }

pub fn gh_asset(release: &Value) -> Option<Value> {
    let cpu = match std::env::consts::ARCH { "aarch64" => "arm64", "x86" => "386", _ => "amd64" };
    let assets = release["assets"].as_array()?;
    let ranked: Vec<regex::Regex> = if cfg!(target_os = "macos") { vec![re(r"_macOS_universal\.zip$"), re(&format!(r"_macOS_{cpu}\.zip$"))] }
        else if cfg!(windows) { vec![re(&format!(r"_windows_{cpu}\.zip$"))] } else { vec![re(&format!(r"_linux_{cpu}\.tar\.gz$"))] };
    ranked.iter().find_map(|r| assets.iter().find(|a| r.is_match(a["name"].as_str().unwrap_or(""))).cloned())
}

/// gh, run with the launcher's own config folder (so the sign-in is the
/// launcher's), unless `system`.
pub async fn gh(data: &Path, bin: &Path, args: &[&str], input: Option<&str>, system: bool, timeout_s: u64, on_text: Option<&(dyn Fn(&str) + Send + Sync)>) -> Out {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut c = tokio::process::Command::new(bin);
    c.args(args).env("GH_PROMPT_DISABLED", "1").env("NO_COLOR", "1").env("GH_NO_UPDATE_NOTIFIER", "1")
        .stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    if !system {
        let cfg = data.join("gh-config");
        let _ = std::fs::create_dir_all(&cfg);
        c.env("GH_CONFIG_DIR", cfg).env_remove("GH_TOKEN").env_remove("GITHUB_TOKEN");
    }
    #[cfg(windows)]
    { c.creation_flags(0x08000000); }
    let mut child = match c.spawn() { Ok(ch) => ch, Err(e) => return Out::fail(e.to_string()) };
    if let Some(mut si) = child.stdin.take() { if let Some(i) = input { let _ = si.write_all(i.as_bytes()).await; } drop(si); }
    let (mut so, mut se) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    let work = async {
        let (mut out, mut err) = (String::new(), String::new());
        let (mut a, mut b) = (vec![0u8; 2048], vec![0u8; 2048]);
        let (mut ad, mut bd) = (false, false);
        while !(ad && bd) {
            tokio::select! {
                r = so.read(&mut a), if !ad => match r { Ok(0) | Err(_) => ad = true, Ok(n) => { let t = String::from_utf8_lossy(&a[..n]).into_owned(); if let Some(f) = on_text { f(&t); } out.push_str(&t); } },
                r = se.read(&mut b), if !bd => match r { Ok(0) | Err(_) => bd = true, Ok(n) => { let t = String::from_utf8_lossy(&b[..n]).into_owned(); if let Some(f) = on_text { f(&t); } err.push_str(&t); } },
            }
        }
        let code = child.wait().await.ok().and_then(|s| s.code()).unwrap_or(-1);
        Out { ok: code == 0, code, out, err }
    };
    tokio::time::timeout(std::time::Duration::from_secs(timeout_s), work).await.unwrap_or_else(|_| Out::fail("timed out"))
}

pub fn code_from_gh(text: &str) -> Option<String> { re(r"(?i)one-time code:\s*([A-Z0-9]{4}-[A-Z0-9]{4})").captures(text).map(|c| c[1].to_uppercase()) }

pub fn login_from_status(text: &str) -> Option<String> {
    let mut accounts: Vec<(String, bool)> = vec![];
    let lr = re(r"Logged in to \S+ (?:account|as) ([A-Za-z0-9-]+)");
    let ar = re(r"(?i)Active account:\s*true");
    for l in text.lines() {
        if let Some(c) = lr.captures(l) { accounts.push((c[1].to_string(), false)); continue; }
        if ar.is_match(l) { if let Some(last) = accounts.last_mut() { last.1 = true; } }
    }
    accounts.iter().find(|a| a.1).or(accounts.first()).map(|a| a.0.clone())
}

/// The computer's gh sign-in taken over, once. Some(token) when it was.
pub async fn adopt_system_sign_in(data: &Path) -> Option<String> {
    let cfg = data.join("gh-config");
    let marker = cfg.join(".adopted-system-sign-in");
    if marker.exists() { return None; }
    let mark = || { let _ = std::fs::create_dir_all(&cfg); let _ = std::fs::write(&marker, crate::profiles::now_ms().to_string()); };
    let (system, mine) = (gh_on_path()?, gh_bin(data)?);
    if gh(data, &mine, &["auth", "status", "--hostname", "github.com"], None, false, 20, None).await.ok { mark(); return None; }
    let tok = gh(data, &system, &["auth", "token", "--hostname", "github.com"], None, true, 20, None).await;
    let token = if tok.ok { tok.out.trim().to_string() } else { String::new() };
    if token.is_empty() { mark(); return None; }
    let r = gh(data, &mine, &["auth", "login", "--hostname", "github.com", "--git-protocol", "https", "--with-token", "--insecure-storage"], Some(&format!("{token}\n")), false, 30, None).await;
    mark();
    r.ok.then_some(token)
}

pub async fn gh_account(data: &Path) -> Value {
    let Some(bin) = gh_bin(data) else { return json!({ "gh": false, "own": false, "login": null }) };
    let r = gh(data, &bin, &["auth", "status", "--hostname", "github.com"], None, false, 20, None).await;
    json!({ "gh": true, "own": own_gh(data).as_ref() == Some(&bin), "login": if r.ok { login_from_status(&format!("{}\n{}", r.out, r.err)) } else { None } })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(read_clone_url("TGGamesYT/redstone-launcher").unwrap(), ("https://github.com/TGGamesYT/redstone-launcher.git".into(), "redstone-launcher".into(), "github.com".into()));
        assert_eq!(read_clone_url("git@github.com:me/mod.git").unwrap().1, "mod");
        assert!(read_clone_url("ext::sh -c evil").is_err());
        assert!(same_repository("git@github.com:Me/Mod.git", "https://github.com/me/mod"));
        assert!(!same_repository("https://github.com/me/mod", "https://github.com/me/other"));
        assert_eq!(code_from_gh("! First copy your one-time code: ab12-CD34\n"), Some("AB12-CD34".into()));
        assert_eq!(login_from_status("github.com\n  ✓ Logged in to github.com account alice (keyring)\n  - Active account: false\n  ✓ Logged in to github.com account bob (keyring)\n  - Active account: true\n"), Some("bob".into()));
    }
}
