//! Each instance's recent runs and their logs, and how long it has been
//! played. A run is one start of the game; the last six are kept with their
//! output, and a run that has ended is reused by the next start, as before.

use crate::paths::Paths;
use parking_lot::Mutex;
use serde_json::{json, Value};
use std::collections::HashMap;

const RUNS_KEPT: usize = 6;
const LIVE_KEPT: usize = 2000;

#[derive(Clone)]
pub struct Run { pub run: String, pub pid: Option<u32>, pub started_at: i64, pub ended_at: Option<i64>, pub lines: Vec<String> }

#[derive(Default)]
pub struct Runs {
    runs: Mutex<HashMap<String, Vec<Run>>>,
    live: Mutex<HashMap<String, Vec<String>>>,
    seq: Mutex<u64>,
}

impl Runs {
    pub fn begin(&self, id: &str) -> String {
        let mut all = self.runs.lock();
        let list = all.entry(id.to_string()).or_default();
        if let Some(f) = list.iter_mut().find(|r| r.ended_at.is_some()) {
            f.pid = None; f.started_at = crate::profiles::now_ms(); f.ended_at = None;
            if !f.lines.is_empty() { f.lines.push(String::new()); f.lines.push("[Started again]".into()); }
            return f.run.clone();
        }
        let mut s = self.seq.lock(); *s += 1;
        let run = format!("r{}{}", radix36(crate::profiles::now_ms() as u64), radix36(*s));
        list.push(Run { run: run.clone(), pid: None, started_at: crate::profiles::now_ms(), ended_at: None, lines: vec![] });
        while list.len() > RUNS_KEPT { list.remove(0); }
        run
    }
    pub fn started(&self, id: &str, run: &str, pid: u32) { if let Some(mut r) = self.find(id, run) { r.pid = Some(pid); } }
    pub fn ended(&self, id: &str, run: &str) {
        let mut all = self.runs.lock();
        if let Some(r) = all.get_mut(id).and_then(|l| l.iter_mut().find(|r| r.run == run)) { if r.ended_at.is_none() { r.ended_at = Some(crate::profiles::now_ms()); } }
    }
    fn find(&self, id: &str, run: &str) -> Option<parking_lot::MappedMutexGuard<'_, Run>> {
        let g = self.runs.lock();
        parking_lot::MutexGuard::try_map(g, |all| all.get_mut(id).and_then(|l| l.iter_mut().find(|r| r.run == run))).ok()
    }
    pub fn line(&self, id: &str, run: Option<&str>, text: &str) {
        let mut live = self.live.lock();
        let l = live.entry(id.to_string()).or_default();
        l.push(text.to_string());
        if l.len() > LIVE_KEPT { let cut = l.len() - LIVE_KEPT; l.drain(..cut); }
        drop(live);
        if let Some(run) = run { if let Some(mut r) = self.find(id, run) { r.lines.push(text.to_string()); } }
    }
    /// A launch starts the instance's own log afresh (each run keeps its own).
    pub fn clear_live(&self, id: &str) { self.live.lock().remove(id); }
    /// The last `n` lines the instance has said since its newest launch.
    pub fn live_tail(&self, id: &str, n: usize) -> Vec<String> {
        self.live.lock().get(id).map(|l| l[l.len().saturating_sub(n)..].to_vec()).unwrap_or_default()
    }
    pub fn list(&self, id: &str, running: &[u32]) -> Value {
        let all = self.runs.lock();
        Value::Array(all.get(id).into_iter().flatten().map(|r| json!({ "run": r.run, "pid": r.pid, "startedAt": r.started_at, "endedAt": r.ended_at,
            "running": r.pid.map(|p| running.contains(&p)).unwrap_or(false), "lines": r.lines.len() })).collect())
    }
    /// A run's lines; with no run, what this session has seen, or the end of
    /// logs/latest.log.
    pub fn logs(&self, id: &str, run: Option<&str>, game_dir: &std::path::Path) -> Value {
        if let Some(run) = run { return json!(self.find(id, run).map(|r| r.lines.clone()).unwrap_or_default()); }
        if let Some(l) = self.live.lock().get(id).filter(|l| !l.is_empty()) { return json!(l); }
        if let Ok(t) = std::fs::read_to_string(game_dir.join("logs").join("latest.log")) {
            let lines: Vec<&str> = t.lines().collect();
            let tail = &lines[lines.len().saturating_sub(1500)..];
            let mut out = vec!["[Loaded from latest.log]".to_string()];
            out.extend(tail.iter().map(|s| s.to_string()));
            return json!(out);
        }
        json!([])
    }
}

fn radix36(mut n: u64) -> String {
    const D: &[u8] = b"0123456789abcdefghijklmnopqrstuvwxyz";
    if n == 0 { return "0".into(); }
    let mut s = vec![];
    while n > 0 { s.push(D[(n % 36) as usize]); n /= 36; }
    s.reverse(); String::from_utf8(s).unwrap()
}

// ── Play time, in playtime.json ──

fn file(p: &Paths) -> std::path::PathBuf { p.data.join("playtime.json") }
fn load(p: &Paths) -> serde_json::Map<String, Value> { std::fs::read_to_string(file(p)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default() }

/// A session's length, if it was a real one (10 s to 14 days).
pub fn add_playtime(p: &Paths, id: &str, ms: i64) {
    if !(10_000..=14 * 24 * 3600 * 1000).contains(&ms) { return; }
    let mut s = load(p);
    let was = s.get(id).cloned().unwrap_or(json!({ "total": 0, "sessions": 0, "last": null }));
    s.insert(id.into(), json!({ "total": was["total"].as_i64().unwrap_or(0) + ms, "sessions": was["sessions"].as_i64().unwrap_or(0) + 1, "last": crate::profiles::now_ms() }));
    let _ = std::fs::write(file(p), serde_json::to_string_pretty(&s).unwrap_or_default());
}

pub fn playtime(p: &Paths, id: Option<&str>) -> Value {
    let s = load(p);
    match id {
        Some(id) => { let mut v = s.get(id).cloned().unwrap_or(json!({ "total": 0, "sessions": 0, "last": null })); v["success"] = json!(true); v }
        None => {
            let total: i64 = s.values().map(|v| v["total"].as_i64().unwrap_or(0)).sum();
            let sessions: i64 = s.values().map(|v| v["sessions"].as_i64().unwrap_or(0)).sum();
            json!({ "success": true, "total": total, "sessions": sessions, "instances": s })
        }
    }
}
