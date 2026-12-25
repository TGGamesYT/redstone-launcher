//! The rules in a version file ("only on macOS", "not on 32-bit", "only with
//! a custom resolution") and which operating system we are, in its words.

use serde_json::Value;

/// The OS name version files use. Android runs the Linux game (Amethyst
/// gives it a Linux-like environment), so it is "linux" there too.
pub fn os_name() -> &'static str {
    if cfg!(target_os = "windows") { "windows" } else if cfg!(target_os = "macos") { "osx" } else { "linux" }
}

pub fn arch_bits() -> &'static str {
    if cfg!(target_pointer_width = "64") { "64" } else { "32" }
}

pub fn is_arm() -> bool { cfg!(any(target_arch = "aarch64", target_arch = "arm")) }

/// Whether a list of rules lets something through. No rules means yes; with
/// rules, the last one that matches decides, and nothing matching means no.
pub fn allowed(rules: Option<&Value>, features: &[&str]) -> bool {
    let Some(Value::Array(rules)) = rules else { return true };
    let mut ok = false;
    for r in rules {
        if matches(r, features) { ok = r["action"].as_str() == Some("allow"); }
    }
    ok
}

fn matches(rule: &Value, features: &[&str]) -> bool {
    if let Some(os) = rule.get("os") {
        if let Some(n) = os["name"].as_str() { if n != os_name() { return false; } }
        if let Some(a) = os["arch"].as_str() {
            let me = if cfg!(target_arch = "x86") { "x86" } else if cfg!(target_arch = "aarch64") { "arm64" } else { "x86_64" };
            if a != me { return false; }
        }
    }
    if let Some(Value::Object(f)) = rule.get("features") {
        for (k, v) in f {
            let on = features.contains(&k.as_str());
            if v.as_bool().unwrap_or(false) != on { return false; }
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn rules() {
        assert!(allowed(None, &[]));
        let other = if os_name() == "osx" { "windows" } else { "osx" };
        let only_other = json!([{ "action": "allow", "os": { "name": other } }]);
        assert!(!allowed(Some(&only_other), &[]));
        let not_other = json!([{ "action": "allow" }, { "action": "disallow", "os": { "name": other } }]);
        assert!(allowed(Some(&not_other), &[]));
        let demo = json!([{ "action": "allow", "features": { "is_demo_user": true } }]);
        assert!(!allowed(Some(&demo), &[]) && allowed(Some(&demo), &["is_demo_user"]));
    }
}
