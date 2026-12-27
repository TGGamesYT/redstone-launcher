//! Downloads: one shared client, files checked against the hash they were
//! published with, written beside and moved into place, many at once.

use anyhow::{anyhow, bail, Context, Result};
use futures::{stream, StreamExt};
use once_cell::sync::Lazy;
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

pub static CLIENT: Lazy<reqwest::Client> = Lazy::new(|| {
    reqwest::Client::builder()
        .user_agent(crate::user_agent())
        .connect_timeout(Duration::from_secs(20))
        .timeout(Duration::from_secs(600))
        .build()
        .expect("http client")
});

pub async fn get_json<T: serde::de::DeserializeOwned>(url: &str) -> Result<T> {
    let r = CLIENT.get(url).send().await.with_context(|| format!("GET {url}"))?;
    if !r.status().is_success() { bail!("GET {url}: HTTP {}", r.status()); }
    Ok(r.json::<T>().await.with_context(|| format!("reading {url}"))?)
}

pub fn sha1_file(p: &Path) -> Option<String> {
    let bytes = std::fs::read(p).ok()?;
    Some(hex::encode(Sha1::digest(&bytes)))
}

/// One file to have on disk: where from, where to, and what it should hash to
/// (when that is published).
#[derive(Clone, Debug)]
pub struct Fetch {
    pub url: String,
    pub dest: PathBuf,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

/// Whether the file on disk is already the right one. With `verify` off, any
/// file of the right size (or any file, with no size known) counts.
pub fn have(f: &Fetch, verify: bool) -> bool {
    let Ok(meta) = std::fs::metadata(&f.dest) else { return false };
    if let Some(sz) = f.size { if meta.len() != sz { return false; } }
    if !verify { return true; }
    match &f.sha1 { Some(h) => sha1_file(&f.dest).map(|x| x.eq_ignore_ascii_case(h)).unwrap_or(false), None => true }
}

pub async fn download(f: &Fetch) -> Result<()> {
    let mut last = None;
    for attempt in 0..4u32 {
        match download_once(f).await {
            Ok(()) => return Ok(()),
            Err(e) => { last = Some(e); tokio::time::sleep(Duration::from_millis(600 * 2u64.pow(attempt))).await; }
        }
    }
    Err(last.unwrap_or_else(|| anyhow!("download failed")))
}

async fn download_once(f: &Fetch) -> Result<()> {
    if let Some(d) = f.dest.parent() { tokio::fs::create_dir_all(d).await?; }
    let r = CLIENT.get(&f.url).send().await.with_context(|| format!("GET {}", f.url))?;
    if !r.status().is_success() { bail!("GET {}: HTTP {}", f.url, r.status()); }
    let bytes = r.bytes().await?;
    if let Some(h) = &f.sha1 {
        let got = hex::encode(Sha1::digest(&bytes));
        if !got.eq_ignore_ascii_case(h) { bail!("{} arrived damaged (sha1 {got}, wanted {h})", f.url); }
    }
    let part = f.dest.with_extension("part");
    tokio::fs::write(&part, &bytes).await?;
    tokio::fs::rename(&part, &f.dest).await?;
    Ok(())
}

/// Progress through a batch: files done of files wanted.
pub type OnProgress = Arc<dyn Fn(usize, usize, &str) + Send + Sync>;

/// Everything in `list` that is not already on disk, `parallel` at a time.
pub async fn download_all(list: Vec<Fetch>, verify: bool, parallel: usize, on: Option<OnProgress>) -> Result<()> {
    // Which are here already: with verify, every file hashed -- thousands of
    // them for the assets -- so on a blocking thread of its own, in parts at
    // once, not on the threads that answer the launcher's pages.
    let todo: Vec<Fetch> = tokio::task::spawn_blocking(move || {
        let parts = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(4).clamp(1, 8);
        let size = list.len().div_ceil(parts).max(1);
        let chunks: Vec<Vec<Fetch>> = list.chunks(size).map(|c| c.to_vec()).collect();
        std::thread::scope(|s| {
            let hs: Vec<_> = chunks.into_iter().map(|c| s.spawn(move || c.into_iter().filter(|f| !have(f, verify)).collect::<Vec<_>>())).collect();
            hs.into_iter().flat_map(|h| h.join().unwrap_or_default()).collect()
        })
    }).await?;
    let total = todo.len();
    let done = Arc::new(AtomicUsize::new(0));
    let bytes = Arc::new(AtomicU64::new(0));
    let results: Vec<Result<()>> = stream::iter(todo.into_iter().map(|f| {
        let done = done.clone(); let on = on.clone(); let bytes = bytes.clone();
        async move {
            let r = download(&f).await;
            bytes.fetch_add(f.size.unwrap_or(0), Ordering::Relaxed);
            let n = done.fetch_add(1, Ordering::Relaxed) + 1;
            if let Some(cb) = on { cb(n, total, f.dest.file_name().and_then(|x| x.to_str()).unwrap_or("")); }
            r
        }
    })).buffer_unordered(parallel.max(1)).collect().await;
    let failed: Vec<String> = results.into_iter().filter_map(|r| r.err().map(|e| e.to_string())).collect();
    if !failed.is_empty() { bail!("{} file(s) could not be downloaded: {}", failed.len(), failed.into_iter().take(3).collect::<Vec<_>>().join("; ")); }
    Ok(())
}
