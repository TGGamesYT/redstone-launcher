// The launcher's version is package.json's, the one the repository's owner
// bumps (and the one the release workflow tags). Read here so the Rust side
// never reports another number; Cargo's own version is only for Cargo.
fn main() {
    let pkg = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../package.json");
    println!("cargo:rerun-if-changed={}", pkg.display());
    let version = std::fs::read_to_string(&pkg).ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|j| j["version"].as_str().map(String::from))
        .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_string());
    println!("cargo:rustc-env=REDSTONE_VERSION={version}");
    println!("cargo:rerun-if-env-changed=REDSTONE_CHANNEL");
    println!("cargo:rerun-if-env-changed=REDSTONE_CHANNEL_PREFIX");
}
