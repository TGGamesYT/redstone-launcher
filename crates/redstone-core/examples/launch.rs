//! Make an instance and start it with an offline account, from the command
//! line, through the same router the pages use:
//!   cargo run -p redstone-core --example launch -- <data dir> <game version> [loader]
use redstone_core::{ipc::Backend, Emitter, Paths};
use serde_json::{json, Value};
use std::sync::Arc;

struct Print;
impl Emitter for Print {
    fn emit(&self, c: &str, p: Value) {
        match c {
            "launcher-log" => println!("{}", p["msg"].as_str().unwrap_or("")),
            "launch-progress" if p["done"] != true => {
                if p["current"].is_null() || p["current"].as_u64().map(|n| n % 500 == 0).unwrap_or(false) { println!("~ {} {} {}", p["label"], p["current"], p["total"]); }
            }
            "running-instances-changed" => println!("~ running: {p}"),
            _ => {}
        }
    }
}

#[tokio::main]
async fn main() {
    let a: Vec<String> = std::env::args().collect();
    let b = Backend::new(Paths::at(&a[1]), Arc::new(Print), None, false);
    let loader = a.get(3).cloned().unwrap_or("vanilla".into());
    let name = format!("{} {}", loader, a[2]);
    if b.invoke("get-profile-by-id", vec![json!(redstone_core::paths::safe_folder_name(&name))]).await.unwrap().unwrap().is_null() {
        b.send("create-profile", vec![json!({ "name": name, "version": a[2], "loader": loader })]);
    }
    if b.invoke("list-players", vec![]).await.unwrap().unwrap().as_array().unwrap().is_empty() {
        b.send("create-cracked-player", vec![json!("Tester")]);
    }
    b.clone().launch(json!({ "profileId": redstone_core::paths::safe_folder_name(&name) })).await;
    // Let the game run for a while, then stop it.
    for _ in 0..90 {
        tokio::time::sleep(std::time::Duration::from_secs(1)).await;
        if b.running.list.lock().is_empty() && b.running.snapshot() == json!([]) { }
    }
    for (_, pid) in b.running.list.lock().iter() { redstone_core::launch::stop(*pid); }
    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
}
