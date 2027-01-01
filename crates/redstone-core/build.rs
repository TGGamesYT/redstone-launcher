// The launcher's version is package.json's, the one the repository's owner
// bumps (and the one the release workflow tags). Read here so the Rust side
// never reports another number; Cargo's own version is only for Cargo.
//
// Also which update channel this build is (betas.json): REDSTONE_CHANNEL and
// REDSTONE_CHANNEL_PREFIX when the release workflow sets them, otherwise the
// channel whose branch the checkout is on -- so `npm run dev` on the tauri
// branch knows it is the Rust beta -- and Stable when neither says.
use std::path::Path;
use std::process::Command;

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let pkg = root.join("package.json");
    println!("cargo:rerun-if-changed={}", pkg.display());
    let version = std::fs::read_to_string(&pkg).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j["version"].as_str().map(String::from))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=REDSTONE_VERSION={version}");

    println!("cargo:rerun-if-env-changed=REDSTONE_CHANNEL");
    println!("cargo:rerun-if-env-changed=REDSTONE_CHANNEL_PREFIX");
    let given = std::env::var("REDSTONE_CHANNEL").ok().filter(|c| !c.is_empty());
    let (channel, prefix) = match given {
        Some(c) => (c, std::env::var("REDSTONE_CHANNEL_PREFIX").unwrap_or_default()),
        None => from_branch(&root).unwrap_or_else(|| ("stable".into(), String::new())),
    };
    println!("cargo:rustc-env=REDSTONE_CHANNEL_BUILT={channel}");
    println!("cargo:rustc-env=REDSTONE_PREFIX_BUILT={prefix}");
}

fn from_branch(root: &Path) -> Option<(String, String)> {
    let git = |args: &[&str]| Command::new("git").args(args).current_dir(root).output().ok()
        .filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string());
    if let Some(head) = git(&["rev-parse", "--git-path", "HEAD"]) {
        println!("cargo:rerun-if-changed={}", root.join(head).display());
    }
    let branch = git(&["rev-parse", "--abbrev-ref", "HEAD"])?;
    let betas = root.join("betas.json");
    println!("cargo:rerun-if-changed={}", betas.display());
    let j: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(betas).ok()?).ok()?;
    let c = j["channels"].as_array()?.iter().find(|c| c["branch"].as_str() == Some(branch.as_str()))?;
    Some((c["id"].as_str()?.to_string(), c["prefix"].as_str().unwrap_or("").to_string()))
}
