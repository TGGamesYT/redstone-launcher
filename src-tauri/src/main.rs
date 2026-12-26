// No console window behind the app on Windows release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Started as the e4mc helper (a world shared through e4mc runs in a copy
    // of the app that outlives the window): that, and nothing else.
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(code) = redstone_core::quiclime::helper_main(&args) { std::process::exit(code); }
    redstone_launcher_lib::run()
}
