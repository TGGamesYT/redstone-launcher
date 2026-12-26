//! Which of your instances can join one of your servers, and why not: the
//! rules of backend/server-join.js. A protocol gap is bridged only by a
//! translation mod (ViaVersion and kin) on either end; missing mods can be
//! copied in.

use serde_json::{json, Value};

pub const PLUGIN_TYPES: [&str; 5] = ["paper", "purpur", "folia", "spigot", "bukkit"];
pub const MOD_TYPES: [&str; 4] = ["fabric", "quilt", "forge", "neoforge"];
const VIA_UP: [&str; 2] = ["viaversion", "protocolsupport"];
const VIA_DOWN: [&str; 3] = ["viabackwards", "viarewind", "protocolsupport"];
const VIA_CLIENT: [&str; 5] = ["viafabricplus", "viafabric", "viaforge", "multiconnect", "viamcp"];

/// Which client loaders can join a server running `server_type`.
pub fn client_loaders(server_type: &str) -> Vec<String> {
    match server_type {
        "fabric" => vec!["fabric".into(), "quilt".into()],
        t => vec![t.to_string()],
    }
}

fn norm(s: &str) -> String { s.to_lowercase().chars().filter(|c| c.is_ascii_alphanumeric()).collect() }

/// Everything a jar might be known by: its id, its name, its file name
/// without a trailing version.
pub fn mod_keys(m: &Value) -> Vec<String> {
    let file = m["filename"].as_str().unwrap_or("");
    let file = regex::Regex::new(r"(?i)\.(jar|zip)(\.disabled)?$").unwrap().replace(file, "").into_owned();
    let file = regex::Regex::new(r"(?i)[-_ ]*(v?\d[\w.+]*|mc\d[\w.]*)$").unwrap().replace(&file, "").into_owned();
    [m["id"].as_str().unwrap_or(""), m["name"].as_str().unwrap_or(""), file.as_str()].iter()
        .filter(|s| !s.is_empty()).map(|s| norm(s)).filter(|s| !s.is_empty()).collect()
}

fn find_one_of<'a>(list: &'a [Value], names: &[&str]) -> Option<&'a Value> {
    list.iter().find(|m| mod_keys(m).iter().any(|k| names.contains(&k.as_str())))
}

pub fn server_kind(t: &str) -> &'static str {
    let t = t.to_lowercase();
    if MOD_TYPES.contains(&t.as_str()) { "mods" } else if PLUGIN_TYPES.contains(&t.as_str()) { "plugins" } else { "plain" }
}

/// Two plain release versions compared; None when either is not one.
pub fn compare_mc(a: &str, b: &str) -> Option<i32> {
    let (x, y) = (a.trim(), b.trim());
    if !x.is_empty() && x == y { return Some(0); }
    let re = regex::Regex::new(r"^\d+\.\d+(\.\d+)?$").unwrap();
    if !re.is_match(x) || !re.is_match(y) { return None; }
    let (pa, pb): (Vec<u64>, Vec<u64>) = (x.split('.').map(|s| s.parse().unwrap_or(0)).collect(), y.split('.').map(|s| s.parse().unwrap_or(0)).collect());
    for i in 0..3 {
        let (a1, b1) = (pa.get(i).copied().unwrap_or(0), pb.get(i).copied().unwrap_or(0));
        if a1 != b1 { return Some(if a1 > b1 { 1 } else { -1 }); }
    }
    Some(0)
}

fn client_side(mods: &[Value]) -> Vec<Value> {
    mods.iter().filter(|m| m["environment"].as_str().map(|e| e.to_lowercase() != "server").unwrap_or(true)).cloned().collect()
}
fn arr(v: &Value) -> Vec<Value> { v.as_array().cloned().unwrap_or_default() }
fn label(m: &Value) -> String { m["name"].as_str().filter(|s| !s.is_empty()).or(m["filename"].as_str()).unwrap_or("").to_string() }

/// `server`: { type, version, mods, plugins }; `instance`: { loader, version, mods }.
pub fn judge(server: &Value, instance: &Value) -> Value {
    let (mut reasons, mut notes): (Vec<String>, Vec<String>) = (vec![], vec![]);
    let stype_raw = server["type"].as_str().unwrap_or("");
    let kind = server_kind(stype_raw);
    let stype = stype_raw.to_lowercase();
    let iloader_raw = instance["loader"].as_str().unwrap_or("vanilla");
    let loader = iloader_raw.to_lowercase();
    let (s_mods, s_plugins, i_mods) = (arr(&server["mods"]), arr(&server["plugins"]), arr(&instance["mods"]));
    let (iv, sv) = (instance["version"].as_str().unwrap_or(""), server["version"].as_str().unwrap_or(""));
    let mut missing = vec![];
    let mut loader_fits = true;
    if kind == "mods" {
        if !client_loaders(&stype).contains(&loader) {
            loader_fits = false;
            reasons.push(if loader == "vanilla" { format!("This server runs {stype_raw} mods, and this instance has no mod loader.") }
                else { format!("This server runs {stype_raw} mods, which {iloader_raw} cannot load.") });
        } else if loader != stype {
            notes.push(format!("{iloader_raw} can load this server's {stype_raw} mods."));
        }
    }
    let cmp = compare_mc(iv, sv);
    if cmp != Some(0) {
        let names: Vec<&str> = match cmp { None => VIA_UP.iter().chain(VIA_DOWN.iter()).copied().collect(), Some(c) if c > 0 => VIA_UP.to_vec(), _ => VIA_DOWN.to_vec() };
        let both: Vec<Value> = s_plugins.iter().chain(s_mods.iter()).cloned().collect();
        if let Some(on) = find_one_of(&both, &names) { notes.push(format!("{iv} to the server's {sv}, through {} on the server.", label(on))); }
        else if let Some(on) = find_one_of(&i_mods, &VIA_CLIENT) { notes.push(format!("{iv} to the server's {sv}, through {} in this instance.", label(on))); }
        else {
            reasons.push(match cmp { None => format!("This instance is on {iv} and the server is on {sv}."),
                Some(c) => format!("This instance is {} than the server: {iv} against {sv}.", if c > 0 { "newer" } else { "older" }) });
        }
    }
    if kind == "mods" && loader_fits {
        let have: std::collections::HashSet<String> = i_mods.iter().flat_map(mod_keys).collect();
        missing = client_side(&s_mods).into_iter().filter(|m| !mod_keys(m).iter().any(|k| have.contains(k))).collect();
        if !missing.is_empty() {
            let shown: Vec<String> = missing.iter().take(3).map(label).collect();
            let shown = shown.join(", ");
            reasons.push(if missing.len() > 3 { format!("{} of the server's mods are not in this instance: {shown}, and {} more.", missing.len(), missing.len() - 3) }
                else { format!("The server has {} this instance has not got: {shown}.", if missing.len() == 1 { "a mod" } else { "mods" }) });
        }
    }
    json!({ "level": if reasons.is_empty() { "ok" } else { "no" }, "reasons": reasons, "notes": notes, "missing": missing })
}

/// What to build when none of the instances can join.
pub fn plan_for(server: &Value) -> Value {
    let t = server["type"].as_str().unwrap_or("");
    let v = server["version"].as_str().unwrap_or("");
    let modded = server_kind(t) == "mods";
    let mods: Vec<Value> = if modded { client_side(&arr(&server["mods"])) } else { vec![] };
    let files: Vec<String> = mods.iter().filter_map(|m| m["filename"].as_str().map(String::from)).collect();
    json!({
        "loader": if modded { t.to_lowercase() } else { "vanilla".into() },
        "version": v,
        "loaderVersion": if modded { server["loaderVersion"].as_str().unwrap_or("") } else { "" },
        "mods": files,
        "describe": if modded { format!("{t} {v}{}", if mods.is_empty() { String::new() } else { format!(" with the server's {} mod{}", mods.len(), if mods.len() == 1 { "" } else { "s" }) }) } else { format!("vanilla {v}") },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn verdicts() {
        let server = json!({ "type": "fabric", "version": "1.21.4", "mods": [
            { "filename": "sodium-0.6.jar", "id": "sodium", "name": "Sodium", "environment": "client" },
            { "filename": "lithium-0.14.jar", "id": "lithium", "name": "Lithium", "environment": "*" },
            { "filename": "ServerCore-1.5.jar", "id": "servercore", "environment": "server" } ], "plugins": [] });
        let ok = judge(&server, &json!({ "loader": "quilt", "version": "1.21.4", "mods": [{ "filename": "lithium-mc1.21.4-0.14.jar" }, { "id": "sodium" }] }));
        // As the JavaScript has it: "lithium-mc1.21.4-0.14" loses only "-0.14".
        assert_eq!(ok["level"], "no");
        assert_eq!(ok["reasons"], json!(["The server has a mod this instance has not got: Lithium."]));
        assert_eq!(ok["notes"][0], "quilt can load this server's fabric mods.");
        let no = judge(&server, &json!({ "loader": "fabric", "version": "1.21.1", "mods": [] }));
        assert_eq!(no["reasons"][0], "This instance is older than the server: 1.21.1 against 1.21.4.");
        assert_eq!(no["reasons"][1], "The server has mods this instance has not got: Sodium, Lithium.");
        let via = judge(&json!({ "type": "paper", "version": "1.21.4", "plugins": [{ "filename": "ViaVersion-5.0.1.jar" }] }), &json!({ "loader": "vanilla", "version": "1.21.5" }));
        assert_eq!(via["notes"][0], "1.21.5 to the server's 1.21.4, through ViaVersion-5.0.1.jar on the server.");
        assert_eq!(plan_for(&server)["describe"], "fabric 1.21.4 with the server's 2 mods");
        assert_eq!(compare_mc("26w04a", "1.21"), None);
    }
}
