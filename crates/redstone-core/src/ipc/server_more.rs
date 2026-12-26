//! The rest of a server's pages: its summary and a player's inventory, the
//! Join tab (which instances can get in, and building one that can), its
//! mods' names and updates, files from this computer, copying a server or
//! making one from an instance, exporting it, and setting up an instance to
//! join a server listed on Modrinth.

use super::{arg, s, Backend};
use crate::{content, local, profiles, server_join};
use anyhow::{anyhow, bail, Result};
use serde_json::{json, Map, Value};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn read_json(f: &Path) -> Option<Value> { serde_json::from_str(&std::fs::read_to_string(f).ok()?).ok() }
fn mtime_ms(p: &Path) -> i64 {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok()).and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis() as i64).unwrap_or(0)
}
fn names_in(dir: &Path) -> Vec<String> {
    std::fs::read_dir(dir).map(|r| r.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect()).unwrap_or_default()
}

pub fn parse_props(text: &str) -> HashMap<String, String> {
    text.lines().filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| { let at = l.find('=')?; (at > 0).then(|| (l[..at].trim().to_string(), l[at + 1..].trim().to_string())) }).collect()
}
fn dashed(u: &str) -> String {
    let s = u.replace('-', "").to_lowercase();
    if s.len() == 32 { format!("{}-{}-{}-{}-{}", &s[..8], &s[8..12], &s[12..16], &s[16..20], &s[20..]) } else { u.to_string() }
}
fn set_level_name(props: &Path, world: &str) {
    let text = std::fs::read_to_string(props).unwrap_or_default();
    let line = format!("level-name={world}");
    let re = regex::Regex::new(r"(?m)^level-name=.*$").unwrap();
    let out = if re.is_match(&text) { re.replace(&text, regex::NoExpand(&line)).into_owned() }
        else { format!("{text}{}{line}\n", if text.is_empty() || text.ends_with('\n') { "" } else { "\n" }) };
    let _ = std::fs::write(props, out);
}

async fn read_nbt(f: &Path) -> Option<Value> {
    let b = tokio::fs::read(f).await.ok()?;
    crate::nbt::parse(&b).ok().map(|(v, _, _)| crate::nbt::simplify(&v))
}

/// Who is on now, from this run's log.
fn online_from_log(root: &Path) -> Vec<(String, Option<String>)> {
    let mut on: Vec<(String, Option<String>)> = vec![];
    let Ok(text) = std::fs::read_to_string(root.join("logs/latest.log")) else { return on };
    let join = regex::Regex::new(r"\]: (?:\[[^\]]*\] )?([A-Za-z0-9_]{1,16}) joined the game").unwrap();
    let left = regex::Regex::new(r"\]: (?:\[[^\]]*\] )?([A-Za-z0-9_]{1,16}) left the game").unwrap();
    let time = regex::Regex::new(r"^\[(\d\d:\d\d:\d\d)\]").unwrap();
    for line in text.lines() {
        if let Some(c) = join.captures(line) {
            let n = c[1].to_string();
            on.retain(|(x, _)| x.to_lowercase() != n.to_lowercase());
            on.push((n, time.captures(line).map(|t| t[1].to_string())));
        } else if let Some(c) = left.captures(line) {
            on.retain(|(x, _)| x.to_lowercase() != c[1].to_lowercase());
        }
    }
    on
}

fn process_memory(pid: u32) -> Option<u64> {
    let mut sys = sysinfo::System::new();
    let p = sysinfo::Pid::from_u32(pid);
    sys.refresh_processes(sysinfo::ProcessesToUpdate::Some(&[p]), true);
    sys.process(p).map(|x| x.memory()).filter(|m| *m > 0)
}

async fn summary(b: &Arc<Backend>, name: &str) -> Result<Value> {
    let root = b.servers.root(name);
    if name.is_empty() || !root.join("serverinfo.json").exists() { bail!("No such server"); }
    let info = read_json(&root.join("serverinfo.json")).unwrap_or(json!({}));
    let props = parse_props(&std::fs::read_to_string(root.join("server.properties")).unwrap_or_default());
    let level = props.get("level-name").cloned().unwrap_or_else(|| "world".into());
    let rt = b.servers.runtime(name);
    let running = rt["running"] == true;
    let online = if running { online_from_log(&root) } else { vec![] };
    // uuid (or "name:<n>") -> { uuid, name, hasData, seen }
    let mut people: Vec<(String, Value)> = vec![];
    let put = |k: String, v: Value, people: &mut Vec<(String, Value)>| match people.iter_mut().find(|(x, _)| *x == k) { Some(e) => e.1 = v, None => people.push((k, v)) };
    for u in read_json(&root.join("usercache.json")).and_then(|v| v.as_array().cloned()).unwrap_or_default() {
        if let Some(id) = u["uuid"].as_str() { let d = dashed(id); put(d.clone(), json!({ "uuid": d, "name": u["name"] }), &mut people); }
    }
    let pd = root.join(&level).join("playerdata");
    let dat = regex::Regex::new(r"(?i)^[0-9a-f-]{36}\.dat$").unwrap();
    for f in names_in(&pd).into_iter().filter(|f| dat.is_match(f)) {
        let uuid = dashed(&f[..f.len() - 4]);
        let mut was = people.iter().find(|(k, _)| *k == uuid).map(|x| x.1.clone()).unwrap_or(json!({ "uuid": uuid, "name": null }));
        was["hasData"] = json!(true);
        was["seen"] = json!(mtime_ms(&pd.join(&f)));
        put(uuid, was, &mut people);
    }
    let list = |f: &str| read_json(&root.join(f)).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let (ops, white, banned) = (list("ops.json"), list("whitelist.json"), list("banned-players.json"));
    let has = |l: &[Value], p: &Value| l.iter().any(|x| {
        (x["uuid"].as_str().map(dashed).as_deref() == p["uuid"].as_str() && !p["uuid"].is_null())
            || (p["name"].as_str().map(|n| x["name"].as_str().map(|m| m.to_lowercase() == n.to_lowercase()).unwrap_or(false)).unwrap_or(false))
    });
    for (n, _) in &online {
        if !people.iter().any(|(_, p)| p["name"].as_str().map(|x| x.to_lowercase() == n.to_lowercase()).unwrap_or(false)) {
            put(format!("name:{n}"), json!({ "uuid": null, "name": n }), &mut people);
        }
    }
    let mut players = vec![];
    for (_, p) in &people {
        let (mut play, mut deaths) = (Value::Null, Value::Null);
        if let Some(u) = p["uuid"].as_str() {
            if let Some(st) = read_json(&root.join(&level).join("stats").join(format!("{u}.json"))) {
                let c = &st["stats"]["minecraft:custom"];
                if c.is_object() {
                    play = c.get("minecraft:play_time").or(c.get("minecraft:play_one_minute")).cloned().unwrap_or(Value::Null);
                    deaths = c.get("minecraft:deaths").cloned().unwrap_or(json!(0));
                }
            }
        }
        let on = p["name"].as_str().and_then(|n| online.iter().find(|(x, _)| x.to_lowercase() == n.to_lowercase()));
        let nm = p["name"].as_str().map(String::from).unwrap_or_else(|| p["uuid"].as_str().unwrap_or("").chars().take(8).collect());
        players.push(json!({ "uuid": p["uuid"], "name": nm, "online": on.is_some(), "onlineSince": on.and_then(|x| x.1.clone()),
            "op": has(&ops, p), "whitelisted": has(&white, p), "banned": has(&banned, p), "hasData": p["hasData"] == true,
            "lastSeen": p["seen"].as_i64().filter(|x| *x > 0), "playTicks": play, "deaths": deaths }));
    }
    players.sort_by(|a, b| (b["online"] == true).cmp(&(a["online"] == true))
        .then(b["lastSeen"].as_i64().unwrap_or(0).cmp(&a["lastSeen"].as_i64().unwrap_or(0)))
        .then(s(&a["name"]).cmp(&s(&b["name"]))));
    let mut world = json!({ "name": level, "exists": root.join(&level).join("level.dat").exists() });
    if world["exists"] == true {
        if let Some(n) = read_nbt(&root.join(&level).join("level.dat")).await {
            let d = &n["Data"];
            let seed = d["WorldGenSettings"]["seed"].as_i64().or(d["RandomSeed"].as_i64());
            let spawn = [&d["SpawnX"], &d["SpawnY"], &d["SpawnZ"]];
            world["levelName"] = d.get("LevelName").cloned().unwrap_or(json!(level));
            world["version"] = d["Version"]["Name"].clone();
            world["seed"] = seed.map(|x| json!(x.to_string())).unwrap_or(Value::Null);
            world["ticks"] = d["Time"].clone();
            world["hardcore"] = json!(d["hardcore"].as_i64().unwrap_or(0) != 0);
            world["difficulty"] = d["Difficulty"].clone();
            world["gameType"] = d["GameType"].clone();
            world["spawn"] = if spawn.iter().all(|v| !v.is_null()) { json!(spawn) } else { Value::Null };
        }
        let mut bytes = 0;
        for dir in [level.clone(), format!("{level}_nether"), format!("{level}_the_end")] { bytes += super::instance::folder_bytes(&root.join(dir), 200_000).0; }
        world["bytes"] = json!(bytes);
    }
    let jar_count = |d: &str| names_in(&root.join(d)).iter().filter(|f| f.to_lowercase().ends_with(".jar")).count();
    let args = info["launchArgs"].as_str().unwrap_or("");
    let xmx = regex::Regex::new(r"-Xmx(\d+)([mMgG])").unwrap().captures(args)
        .map(|c| c[1].parse::<u64>().unwrap_or(0) * if c[2].eq_ignore_ascii_case("g") { 1073741824 } else { 1048576 });
    let p = |k: &str| props.get(k).cloned();
    let num = |k: &str| p(k).and_then(|v| v.parse::<i64>().ok()).filter(|n| *n != 0);
    let packs = names_in(&root.join("resourcepacks")).iter().filter(|f| f.to_lowercase().ends_with(".zip")).count();
    Ok(json!({
        "success": true, "name": name, "type": info["type"], "version": info["version"], "icon": info["icon"].as_str().unwrap_or(""),
        "running": running, "startedAt": rt["startedAt"],
        "memory": if running { rt["pid"].as_u64().and_then(|pid| process_memory(pid as u32)) } else { None },
        "memoryMax": xmx, "port": num("server-port").unwrap_or(25565),
        "props": { "motd": p("motd").unwrap_or_default(), "maxPlayers": num("max-players").unwrap_or(20), "onlineMode": p("online-mode").as_deref() != Some("false"),
            "whitelist": p("white-list").as_deref() == Some("true"), "pvp": p("pvp").as_deref() != Some("false"), "difficulty": p("difficulty").filter(|x| !x.is_empty()),
            "gamemode": p("gamemode").filter(|x| !x.is_empty()), "viewDistance": num("view-distance"), "hardcore": p("hardcore").as_deref() == Some("true") },
        "world": world, "players": players, "onlineCount": online.len(),
        "content": { "mods": jar_count("mods"), "plugins": jar_count("plugins"), "resourcepacks": packs },
        "size": super::instance::folder_bytes(&root, 200_000).0,
    }))
}

fn stack(it: &Value) -> Value {
    if it.is_null() || it["id"].is_null() { return Value::Null; }
    let comp = &it["components"];
    let tag = &it["tag"];
    let custom = comp.get("minecraft:custom_name").or(tag.pointer("/display/Name")).filter(|v| !v.is_null());
    let label = custom.map(|c| {
        let t = match c { Value::String(s) => s.clone(), o => o.to_string() };
        match serde_json::from_str::<Value>(&t) { Ok(Value::String(s)) => json!(s), Ok(j) => j["text"].clone(), Err(_) => json!(t) }
    }).unwrap_or(Value::Null);
    let ench = comp.get("minecraft:enchantments").or(tag.get("Enchantments")).or(tag.get("StoredEnchantments")).or(comp.get("minecraft:stored_enchantments"));
    let enchanted = ench.map(|e| {
        if let Some(l) = e.get("levels").and_then(|l| l.as_object()) { !l.is_empty() }
        else if let Some(a) = e.as_array() { !a.is_empty() }
        else { e.as_object().map(|o| !o.is_empty()).unwrap_or(false) }
    }).unwrap_or(false);
    let count = it.get("count").or(it.get("Count")).and_then(|c| c.as_f64()).filter(|c| *c != 0.0).unwrap_or(1.0);
    json!({ "id": s(&it["id"]), "count": count as i64, "label": label, "enchanted": enchanted })
}

async fn player(b: &Arc<Backend>, name: &str, uuid: &str) -> Result<Value> {
    let root = b.servers.root(name);
    let props = parse_props(&std::fs::read_to_string(root.join("server.properties")).unwrap_or_default());
    let level = props.get("level-name").cloned().unwrap_or_else(|| "world".into());
    let id = dashed(uuid);
    if !regex::Regex::new(r"(?i)^[0-9a-f-]{36}$").unwrap().is_match(&id) { bail!("No such player"); }
    let file = root.join(&level).join("playerdata").join(format!("{id}.dat"));
    if !file.exists() { bail!("This player has no file in the world yet"); }
    let d = read_nbt(&file).await.ok_or_else(|| anyhow!("The player's file could not be read"))?;
    let mut slots: HashMap<i64, Value> = HashMap::new();
    for it in d["Inventory"].as_array().into_iter().flatten() {
        let st = stack(it);
        if !st.is_null() { slots.insert(it["Slot"].as_i64().unwrap_or(0), st); }
    }
    let eq = &d["equipment"];
    let or_slot = |v: Value, n: i64| if v.is_null() { slots.get(&n).cloned().unwrap_or(Value::Null) } else { v };
    let armor = json!({ "head": or_slot(stack(&eq["head"]), 103), "chest": or_slot(stack(&eq["chest"]), 102), "legs": or_slot(stack(&eq["legs"]), 101), "feet": or_slot(stack(&eq["feet"]), 100) });
    let offhand = or_slot(stack(&eq["offhand"]), -106);
    let main: Vec<Value> = (0..36).map(|i| slots.get(&i).cloned().unwrap_or(Value::Null)).collect();
    let mut ender = vec![Value::Null; 27];
    for it in d["EnderItems"].as_array().into_iter().flatten() {
        let st = stack(it);
        let sl = it["Slot"].as_i64().unwrap_or(-1);
        if !st.is_null() && (0..27).contains(&sl) { ender[sl as usize] = st; }
    }
    let pos = d["Pos"].as_array().map(|a| a.iter().map(|v| ((v.as_f64().unwrap_or(0.0) * 10.0).round()) / 10.0).collect::<Vec<_>>());
    let dim_raw = match &d["Dimension"] { Value::Null => "minecraft:overworld".to_string(), Value::String(s) => s.clone(), o => o.to_string() };
    let dim = dim_raw.trim_start_matches("minecraft:").to_string();
    let dim = match dim.as_str() { "0" => "overworld".to_string(), "-1" => "the_nether".to_string(), "1" => "the_end".to_string(), _ => dim };
    let or_null = |k: &str| d.get(k).cloned().unwrap_or(Value::Null);
    Ok(json!({ "success": true, "health": or_null("Health"), "food": or_null("foodLevel"), "saturation": or_null("foodSaturationLevel"),
        "xpLevel": d.get("XpLevel").cloned().unwrap_or(json!(0)), "xpProgress": d.get("XpP").cloned().unwrap_or(json!(0)), "gameMode": or_null("playerGameType"),
        "pos": pos, "dimension": dim, "selected": d.get("SelectedItemSlot").cloned().unwrap_or(json!(0)), "main": main, "armor": armor, "offhand": offhand, "ender": ender,
        "version": or_null("DataVersion") }))
}

fn zip_dir(root: &Path, dest: &Path, skip_top: &[&str]) -> Result<()> {
    use std::io::Write;
    let tmp = dest.with_extension("zip.part");
    let mut z = zip::ZipWriter::new(std::fs::File::create(&tmp)?);
    let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).large_file(true);
    fn walk(z: &mut zip::ZipWriter<std::fs::File>, dir: &Path, rel: &str, skip: &[&str], o: zip::write::SimpleFileOptions) -> Result<()> {
        for e in std::fs::read_dir(dir)?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            if rel.is_empty() && skip.contains(&n.to_lowercase().as_str()) { continue; }
            if n == "session.lock" { continue; }
            let ft = e.file_type()?;
            if ft.is_dir() { walk(z, &e.path(), &r, skip, o)?; }
            else if ft.is_file() {
                let Ok(data) = std::fs::read(e.path()) else { continue };
                z.start_file(r.as_str(), o)?;
                z.write_all(&data)?;
            }
        }
        Ok(())
    }
    walk(&mut z, root, "", skip_top, opts)?;
    z.finish()?;
    std::fs::rename(tmp, dest)?;
    Ok(())
}

/// Copies a tree (session.lock left out, locked files skipped).
fn copy_tree(a: &Path, b: &Path) -> Result<()> {
    if a.is_dir() {
        std::fs::create_dir_all(b)?;
        for e in std::fs::read_dir(a)?.flatten() {
            if e.file_name() == "session.lock" { continue; }
            copy_tree(&e.path(), &b.join(e.file_name()))?;
        }
    } else {
        if let Some(p) = b.parent() { std::fs::create_dir_all(p)?; }
        let _ = std::fs::copy(a, b);
    }
    Ok(())
}

fn copy_from(b: &Backend, from_name: &str, to_name: &str, keep: &Value) -> Result<Value> {
    let (from, to) = (b.servers.root(from_name), b.servers.root(to_name));
    if from_name.is_empty() || to_name.is_empty() || from_name == to_name { bail!("Nothing to copy"); }
    let src = read_json(&from.join("serverinfo.json")).ok_or_else(|| anyhow!("The original server is gone"))?;
    let mut dst = read_json(&to.join("serverinfo.json")).ok_or_else(|| anyhow!("The new server is not there"))?;
    const SKIP: [&str; 14] = ["serverinfo.json", "server.jar", "installer.jar", "installer.jar.log", "libraries", "versions", "logs", "crash-reports", "cache", ".fabric", ".quilt", "run.sh", "run.bat", "user_jvm_args.txt"];
    let kept: std::collections::HashSet<String> = keep.as_array().into_iter().flatten().filter_map(|k| k.as_str()).map(|k| k.replace('\\', "/")).collect();
    let jar = regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap();
    fn walk(a: &Path, b: &Path, rel: &str, kept: &std::collections::HashSet<String>, jar: &regex::Regex) -> Result<()> {
        for e in std::fs::read_dir(a)?.flatten() {
            let n = e.file_name().to_string_lossy().into_owned();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            let top = r.split('/').next().unwrap_or("").to_lowercase();
            if rel.is_empty() && (SKIP.contains(&top.as_str()) || top == "bundler") { continue; }
            if n == "session.lock" { continue; }
            let ft = e.file_type()?;
            if ft.is_dir() { std::fs::create_dir_all(b.join(&n))?; walk(&e.path(), &b.join(&n), &r, kept, jar)?; }
            else if ft.is_file() {
                if (top == "mods" || top == "plugins") && r.split('/').count() == 2 && jar.is_match(&n) && !kept.contains(&r) { continue; }
                let _ = std::fs::copy(e.path(), b.join(&n));
            }
        }
        Ok(())
    }
    walk(&from, &to, "", &kept, &jar)?;
    for k in ["launchArgs", "pluginSettings"] {
        if !src[k].is_null() && (dst[k].is_null() || dst[k] == "") { dst[k] = src[k].clone(); }
    }
    dst["copiedFrom"] = src["name"].clone();
    std::fs::write(to.join("serverinfo.json"), serde_json::to_string_pretty(&dst)?)?;
    b.emit.emit("mods-changed", json!({ "type": "server", "id": to_name }));
    let moved = src["version"] != dst["version"] || s(&src["type"]).to_lowercase() != s(&dst["type"]).to_lowercase();
    Ok(json!({ "success": true, "moved": moved }))
}

fn server_plan(b: &Backend, id: &str) -> Result<Value> {
    let p = profiles::get(&b.paths, id).ok_or_else(|| anyhow!("No such instance"))?;
    let root = profiles::root_of(&b.paths, &p);
    let mut mods = vec![];
    let mut files = names_in(&root.join("mods"));
    files.sort();
    for f in files.into_iter().filter(|f| f.to_lowercase().ends_with(".jar")) {
        let full = root.join("mods").join(&f);
        if !full.is_file() { continue; }
        let m = content::jar_meta(&full);
        mods.push(json!({ "file": format!("mods/{f}"), "title": m["name"].as_str().unwrap_or(&f), "clientOnly": m["environment"] == "client" }));
    }
    let mut worlds: Vec<Value> = names_in(&root.join("saves")).into_iter().filter(|w| root.join("saves").join(w).join("level.dat").exists()).map(|w| json!({ "file": format!("saves/{w}"), "title": w })).collect();
    worlds.sort_by_key(|w| s(&w["title"]));
    let mut packs: Vec<Value> = names_in(&root.join("resourcepacks")).into_iter().filter(|f| f.to_lowercase().ends_with(".zip") && root.join("resourcepacks").join(f).is_file())
        .map(|f| json!({ "file": format!("resourcepacks/{f}"), "title": f[..f.len() - 4].to_string() })).collect();
    packs.sort_by_key(|w| s(&w["title"]));
    Ok(json!({ "success": true, "id": p["id"], "name": p["name"], "icon": p["icon"], "version": p["version"],
        "loader": p["loader"].as_str().unwrap_or("vanilla").to_lowercase(), "loaderVersion": p["loaderVersion"].as_str().unwrap_or(""),
        "mods": mods, "worlds": worlds, "packs": packs }))
}

async fn from_instance(b: &Arc<Backend>, from_id: &str, name: &str, keep: &Value) -> Result<Value> {
    let p = profiles::get(&b.paths, from_id).ok_or_else(|| anyhow!("The instance is gone"))?;
    let (from, to) = (profiles::root_of(&b.paths, &p), b.servers.root(name));
    if !to.join("serverinfo.json").exists() { bail!("The new server is not there"); }
    let ok = regex::Regex::new(r"^(mods|saves|resourcepacks)/[^/]+$").unwrap();
    let kept: Vec<String> = keep.as_array().into_iter().flatten().filter_map(|k| k.as_str()).map(|k| k.replace('\\', "/")).filter(|k| ok.is_match(k) && !k.contains("..")).collect();
    let group = |d: &str| match d { "mods" => "mods", "saves" => "worlds", _ => "packs" };
    let tell = |x: Value| { let mut v = x; v["to"] = json!(name); b.emit.emit("server:fromInstance:progress", v); };
    let mut totals: HashMap<&str, usize> = HashMap::new();
    for k in &kept { *totals.entry(group(k.split('/').next().unwrap())).or_default() += 1; }
    let mut counts: HashMap<&str, usize> = HashMap::new();
    let (mut done, mut failed) = (vec![], vec![]);
    let mut first_world: Option<String> = None;
    let mut last_tell = std::time::Instant::now() - std::time::Duration::from_secs(1);
    let cfg_path = content::meta_dir(&b.paths, "servers", name).join("resourcepack-config.json");
    let mut cfg = read_json(&cfg_path).unwrap_or(json!({}));
    if !cfg["order"].is_array() { cfg["order"] = json!([]); }
    for k in &kept {
        let (dir, file) = k.split_once('/').unwrap();
        let g = group(dir);
        let src = from.join(dir).join(file);
        tell(json!({ "group": g, "name": file, "at": counts.get(g).copied().unwrap_or(0), "total": totals[g] }));
        let r: Result<()> = async {
            if !src.exists() { bail!("not there any more"); }
            match dir {
                "mods" => { let (s2, d2) = (src.clone(), to.join("mods").join(file)); tokio::task::spawn_blocking(move || copy_tree(&s2, &d2)).await??; }
                "saves" => {
                    let base = regex::Regex::new(r#"[\\/:*?"<>|]"#).unwrap().replace_all(file, "_").into_owned();
                    let (mut world, mut n) = (base.clone(), 1);
                    while to.join(&world).exists() { n += 1; world = format!("{file} ({n})"); }
                    let (s2, d2) = (src.clone(), to.join(&world));
                    tokio::task::spawn_blocking(move || copy_tree(&s2, &d2)).await??;
                    if first_world.is_none() { first_world = Some(world); }
                }
                _ => {
                    let pd = to.join("resourcepacks");
                    std::fs::create_dir_all(&pd)?;
                    std::fs::copy(&src, pd.join(file))?;
                    let order = cfg["order"].as_array_mut().unwrap();
                    if !order.iter().any(|x| x == file) { order.push(json!(file)); }
                }
            }
            Ok(())
        }.await;
        match r { Ok(()) => done.push(file.to_string()), Err(e) => failed.push(format!("{file} ({e})")) }
        let c = { let c = counts.entry(g).or_default(); *c += 1; *c };
        tell(json!({ "group": g, "name": file, "at": c, "total": totals[g], "done": c == totals[g] }));
        if dir == "mods" && last_tell.elapsed().as_millis() > 500 { last_tell = std::time::Instant::now(); b.emit.emit("mods-changed", json!({ "type": "server", "id": name })); }
    }
    let _ = std::fs::create_dir_all(cfg_path.parent().unwrap());
    let _ = std::fs::write(&cfg_path, cfg.to_string());
    let dirs: Vec<&str> = ["config", "defaultconfigs", "kubejs", "scripts"].into_iter().filter(|d| from.join(d).exists()).collect();
    for (i, d) in dirs.iter().enumerate() {
        tell(json!({ "group": "settings", "name": d, "at": i, "total": dirs.len() }));
        let (s2, d2) = (from.join(d), to.join(d));
        let _ = tokio::task::spawn_blocking(move || copy_tree(&s2, &d2)).await;
        tell(json!({ "group": "settings", "name": d, "at": i + 1, "total": dirs.len(), "done": i + 1 == dirs.len() }));
    }
    if let Some(w) = &first_world { set_level_name(&to.join("server.properties"), w); }
    if let Some(mut info) = read_json(&to.join("serverinfo.json")) {
        info["madeFromInstance"] = p["id"].clone();
        let _ = std::fs::write(to.join("serverinfo.json"), serde_json::to_string_pretty(&info)?);
    }
    b.emit.emit("mods-changed", json!({ "type": "server", "id": name }));
    Ok(json!({ "success": failed.is_empty(), "done": done, "failed": failed, "world": first_world }))
}

fn add_local_files(b: &Backend, name: &str, files: &Value) -> Value {
    let root = b.servers.root(name);
    let (mut added, mut failed) = (vec![], vec![]);
    if name.is_empty() || !root.exists() { return json!({ "success": false, "added": added, "failed": ["no such server"] }); }
    let props = root.join("server.properties");
    let level = || parse_props(&std::fs::read_to_string(&props).unwrap_or_default()).get("level-name").cloned().unwrap_or_else(|| "world".into());
    for f in files.as_array().into_iter().flatten() {
        let src = PathBuf::from(s(&f["path"]));
        let fname = src.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let r = (|| -> Result<()> {
            if !b.picked.lock().contains(&src) || !src.exists() { bail!("not a file picked here"); }
            let k = local::kind_of(&src).ok_or_else(|| anyhow!("not something a server can take"))?;
            match k["type"].as_str().unwrap_or("") {
                t @ ("mod" | "plugin") => {
                    let d = root.join(if t == "plugin" { "plugins" } else { "mods" });
                    std::fs::create_dir_all(&d)?;
                    std::fs::copy(&src, d.join(&fname))?;
                }
                "world" => {
                    let world = local::unzip_world(&src, &root)?;
                    if !root.join(level()).join("level.dat").exists() { set_level_name(&props, &world); }
                }
                "datapack" => {
                    let d = root.join(level()).join("datapacks");
                    std::fs::create_dir_all(&d)?;
                    std::fs::copy(&src, d.join(&fname))?;
                }
                t => bail!("a {} is for players, not a server", match t { "shader" => "shader pack", "resourcepack" => "resource pack", o => o }),
            }
            Ok(())
        })();
        match r { Ok(()) => added.push(fname), Err(e) => failed.push(format!("{fname} ({e})")) }
    }
    b.emit.emit("mods-changed", json!({ "type": "server", "id": name }));
    json!({ "success": failed.is_empty(), "added": added, "failed": failed })
}

/// Jars in a folder with what each says it is (disabled ones left out).
fn jars_in(dir: &Path) -> Vec<Value> {
    let mut out = vec![];
    let mut files = names_in(dir);
    files.sort();
    for f in files.into_iter().filter(|f| f.to_lowercase().ends_with(".jar")) {
        let full = dir.join(&f);
        if !full.is_file() { continue; }
        let m = content::jar_meta(&full);
        out.push(json!({ "filename": f, "id": m["id"], "name": m["name"], "version": m["version"], "environment": m["environment"] }));
    }
    out
}

fn copy_server_jars(b: &Backend, name: &str, profile_id: &str, files: &[String]) -> (Vec<String>, Vec<String>) {
    let from = b.servers.root(name).join("mods");
    let to = super::local_files::content_dir(b, "instance", profile_id, "mods");
    let _ = std::fs::create_dir_all(&to);
    let (mut copied, mut failed) = (vec![], vec![]);
    for f in files {
        if f.is_empty() || f.contains('/') || f.contains('\\') || f == ".." { continue; }
        match std::fs::copy(from.join(f), to.join(f)) { Ok(_) => copied.push(f.clone()), Err(_) => failed.push(f.clone()) }
    }
    (copied, failed)
}

async fn join_options(b: &Arc<Backend>, name: &str) -> Result<Value> {
    let info = b.servers.info_full(name);
    let version = s(&info["version"]);
    if version.is_empty() { bail!("No such server"); }
    let root = b.servers.root(name);
    let (r1, r2) = (root.clone(), root.clone());
    let mods = tokio::task::spawn_blocking(move || jars_in(&r1.join("mods"))).await?;
    let plugins = tokio::task::spawn_blocking(move || jars_in(&r2.join("plugins"))).await?;
    let stype = s(&info["type"]);
    let server = json!({ "name": info["name"], "type": stype, "version": version, "loaderVersion": info["loaderVersion"].as_str().unwrap_or(""), "mods": mods, "plugins": plugins });
    let kind = server_join::server_kind(&stype);
    let fits = |loader: &str| kind == "mods" && !mods.is_empty() && server_join::client_loaders(&stype.to_lowercase()).contains(&loader.to_lowercase());
    let mut instances = vec![];
    for p in profiles::load(&b.paths) {
        if p["id"].is_null() { continue; }
        let loader = p["loader"].as_str().unwrap_or("vanilla").to_string();
        let imods = if fits(&loader) { let d = profiles::root_of(&b.paths, &p).join("mods"); tokio::task::spawn_blocking(move || jars_in(&d)).await? } else { vec![] };
        let v = server_join::judge(&server, &json!({ "loader": loader, "version": p["version"].as_str().unwrap_or(""), "mods": imods }));
        instances.push(json!({ "id": p["id"], "name": p["name"], "icon": p["icon"], "loader": loader, "version": p["version"].as_str().unwrap_or(""),
            "level": v["level"], "reasons": v["reasons"], "notes": v["notes"],
            "missing": v["missing"].as_array().into_iter().flatten().map(|m| json!({ "name": m["name"].as_str().filter(|x| !x.is_empty()).unwrap_or(m["filename"].as_str().unwrap_or("")), "filename": m["filename"] })).collect::<Vec<_>>() }));
    }
    instances.sort_by(|a, b| (a["level"] == "no").cmp(&(b["level"] == "no")).then(s(&a["name"]).cmp(&s(&b["name"]))));
    let port = info["port"].as_u64().unwrap_or(25565);
    Ok(json!({ "success": true,
        "server": { "name": info["name"], "type": info["type"], "version": version, "port": port, "status": info["status"], "icon": info["icon"],
            "kind": kind, "mods": mods.len(), "plugins": plugins.len() },
        "address": format!("localhost:{port}"), "plan": server_join::plan_for(&server), "instances": instances }))
}

async fn join_make(b: &Arc<Backend>, name: &str, instance_name: &str) -> Result<Value> {
    let info = b.servers.info_full(name);
    if s(&info["version"]).is_empty() { bail!("No such server"); }
    let root = b.servers.root(name);
    let mods = tokio::task::spawn_blocking(move || jars_in(&root.join("mods"))).await?;
    let plan = server_join::plan_for(&json!({ "type": info["type"], "version": info["version"], "loaderVersion": info["loaderVersion"].as_str().unwrap_or(""), "mods": mods }));
    let wanted = if instance_name.trim().is_empty() { format!("{} (join)", s(&info["name"])) } else { instance_name.trim().to_string() };
    let id = profiles::unique_id(&b.paths, &wanted);
    std::fs::create_dir_all(b.paths.clients().join(&id))?;
    let mut list = profiles::load(&b.paths);
    list.push(json!({ "id": id, "name": wanted, "version": plan["version"], "loader": plan["loader"], "loaderVersion": plan["loaderVersion"],
        "icon": info["icon"].as_str().filter(|x| !x.is_empty()), "alwaysUpdate": false, "autoUpdateVersion": false, "launchArgs": "", "ramMin": null, "ramMax": null,
        "joinServer": info["name"], "created": profiles::now_ms(), "lastUsed": profiles::now_ms() }));
    profiles::save(&b.paths, &list)?;
    let files: Vec<String> = plan["mods"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
    let (copied, failed) = copy_server_jars(b, name, &id, &files);
    b.profiles_updated();
    Ok(json!({ "success": true, "profileId": id, "copied": copied.len(), "failed": failed }))
}

async fn mod_updates(b: &Backend, name: &str, dir: &str) -> Value {
    let folder = b.servers.root(name).join(if dir.is_empty() { "mods" } else { dir });
    let info = b.servers.info(name).unwrap_or(json!({}));
    let (game, loader) = (s(&info["version"]), s(&info["type"]).to_lowercase());
    if game.is_empty() || !["forge", "neoforge", "fabric", "quilt"].contains(&loader.as_str()) { return json!({}); }
    let jar = regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap();
    let mut by_hash: HashMap<String, String> = HashMap::new();
    for f in names_in(&folder).into_iter().filter(|f| jar.is_match(f)) {
        if let Some(h) = content::sha1_of(&folder.join(&f)) { by_hash.insert(h, f); }
    }
    if by_hash.is_empty() { return json!({}); }
    let body = json!({ "hashes": by_hash.keys().collect::<Vec<_>>(), "algorithm": "sha1", "loaders": [loader], "game_versions": [game] });
    let Ok(r) = crate::http::CLIENT.post("https://api.modrinth.com/v2/version_files/update").json(&body).send().await else { return json!({}) };
    if !r.status().is_success() { return json!({}); }
    let data: Value = r.json().await.unwrap_or(json!({}));
    let mut out = Map::new();
    for (hash, v) in data.as_object().into_iter().flatten() {
        let Some(filename) = by_hash.get(hash) else { continue };
        let files = v["files"].as_array().cloned().unwrap_or_default();
        let Some(file) = files.iter().find(|f| f["primary"] == true).or(files.first()) else { continue };
        if file["hashes"]["sha1"].as_str() == Some(hash) { continue; }
        out.insert(filename.clone(), json!({ "available": true, "url": file["url"], "latestNumber": v["version_number"], "versionId": v["id"] }));
    }
    Value::Object(out)
}

async fn mod_update(b: &Backend, name: &str, dir: &str, filename: &str, url: &str) -> Result<Value> {
    if filename.is_empty() || url.is_empty() { bail!("missing filename or url"); }
    let folder = b.servers.root(name).join(if dir.is_empty() { "mods" } else { dir });
    let base = reqwest::Url::parse(url)?.path_segments().and_then(|mut x| x.next_back().map(String::from)).unwrap_or_default();
    let base = urlencoding::decode(&base).map(|c| c.into_owned()).unwrap_or(base);
    if base.is_empty() || base.contains('/') || base.contains('\\') || base == ".." { bail!("bad target path"); }
    let target = folder.join(&base);
    crate::http::download(&crate::http::Fetch { url: url.into(), dest: target.clone(), sha1: None, size: None }).await?;
    if std::fs::metadata(&target).map(|m| m.len() == 0).unwrap_or(true) { bail!("download produced no file"); }
    let old = folder.join(filename);
    if old != target && old.exists() && !filename.contains('/') && !filename.contains('\\') { let _ = std::fs::remove_file(old); }
    Ok(json!({ "success": true, "filename": base }))
}

fn mod_info(b: &Backend, name: &str, dir: &str) -> Value {
    let sub = if dir == "plugins" { "plugins" } else { "mods" };
    let base = b.servers.root(name).join(sub);
    let icons = content::meta_dir(&b.paths, "servers", name).join(format!("{sub}.icons"));
    let jar = regex::Regex::new(r"(?i)\.jar(\.disabled)?$").unwrap();
    let mut out = Map::new();
    let mut keep = std::collections::HashSet::new();
    for f in names_in(&base).into_iter().filter(|f| jar.is_match(f)) {
        let full = base.join(&f);
        if full.is_dir() { continue; }
        let m = content::jar_meta(&full);
        let st = std::fs::metadata(&full).ok();
        let key = hex::encode(<sha1::Sha1 as sha1::Digest>::digest(format!("{f}:{}:{}", st.as_ref().map(|x| x.len()).unwrap_or(0), mtime_ms(&full)).as_bytes()));
        let icon = content::extract_icon(&full, m["icon"].as_str(), &icons, &key);
        if let Some(i) = &icon { keep.insert(i.clone()); }
        out.insert(f, json!({ "name": m["name"], "version": m["version"], "author": m["authors"],
            "icon": icon.as_ref().map(|i| crate::paths::file_url(&icons.join(i))), "iconPath": icon.as_ref().map(|i| icons.join(i)) }));
    }
    for f in names_in(&icons) { if !keep.contains(&f) { let _ = std::fs::remove_file(icons.join(f)); } }
    Value::Object(out)
}

async fn setup_server_instance(b: &Arc<Backend>, o: &Value) -> Result<Value> {
    const KEY: &str = "server-setup";
    let project = s(&o["projectId"]);
    if let Some(p) = profiles::load(&b.paths).into_iter().find(|p| !p["serverProjectId"].is_null() && s(&p["serverProjectId"]) == project) {
        return Ok(json!({ "success": true, "profileId": p["id"], "existed": true }));
    }
    let name = o["name"].as_str().filter(|n| !n.is_empty()).unwrap_or("Server").to_string();
    let progress = |v: Value| { let mut v = v; v["profileId"] = json!(KEY); b.emit.emit("launch-progress", v); };
    let id = if let Some(url) = o["mrpackUrl"].as_str().filter(|u| !u.is_empty()) {
        progress(json!({ "label": "Downloading modpack", "current": 0, "total": 1 }));
        let tmp = crate::modpacks::download_to_temp(url, "mrpack", |_, _| {}).await?;
        let me = b.clone();
        let label = format!("Installing {name}");
        let hooks = crate::modpacks::Hooks { on_progress: Some(Arc::new(move |d, t, _l: &str| { me.emit.emit("launch-progress", json!({ "profileId": KEY, "label": label, "current": d, "total": t })); })), ..Default::default() };
        let r = crate::modpacks::install_mrpack(&b.paths, &tmp, &hooks).await;
        let _ = std::fs::remove_file(&tmp);
        s(&r?["id"])
    } else {
        let id = profiles::unique_id(&b.paths, &name);
        std::fs::create_dir_all(b.paths.clients().join(&id))?;
        let mut list = profiles::load(&b.paths);
        list.push(json!({ "id": id, "name": name, "version": o["version"].as_str().filter(|v| !v.is_empty()).unwrap_or("1.21"), "loader": "vanilla", "created": profiles::now_ms(), "lastUsed": profiles::now_ms() }));
        profiles::save(&b.paths, &list)?;
        id
    };
    let mut list = profiles::load(&b.paths);
    if let Some(p) = list.iter_mut().find(|p| s(&p["id"]) == id) {
        p["serverProjectId"] = o["projectId"].clone();
        p["serverAddress"] = o["address"].clone();
        p["lastUsed"] = json!(profiles::now_ms());
        let is_default = p["icon"].as_str().map(|i| i.is_empty() || i == "https://tggamesyt.dev/assets/redstone_launcher_defaulticon.png").unwrap_or(true);
        if let Some(icon) = o["iconUrl"].as_str().filter(|_| is_default) { p["icon"] = json!(icon); }
    }
    profiles::save(&b.paths, &list)?;
    progress(json!({ "done": true, "label": "Ready" }));
    b.profiles_updated();
    Ok(json!({ "success": true, "profileId": id, "existed": false }))
}

pub async fn invoke(b: &Arc<Backend>, ch: &str, a: &[Value]) -> Result<Option<Value>> {
    let o = arg(a, 0);
    let fail = |e: anyhow::Error| json!({ "success": false, "error": e.to_string() });
    Ok(Some(match ch {
        "server:summary" => summary(b, &s(&o["name"])).await.unwrap_or_else(fail),
        "server:player" => player(b, &s(&o["name"]), &s(&o["uuid"])).await.unwrap_or_else(fail),
        "server:export" => {
            let name = s(&o["name"]);
            let root = b.servers.root(&name);
            if name.is_empty() || !root.join("serverinfo.json").exists() { return Ok(Some(json!({ "success": false, "error": "No such server" }))); }
            let safe = regex::Regex::new(r#"[\\/:*?"<>|]"#).unwrap().replace_all(&name, "_").into_owned();
            let Some(dest) = b.ui.save_as("Export server", &format!("{safe}.zip"), &crate::ui::filters(&[("Zip", &["zip"])])) else { return Ok(Some(json!({ "canceled": true }))) };
            let d2 = dest.clone();
            match tokio::task::spawn_blocking(move || zip_dir(&root, &d2, &["logs", "crash-reports", "cache"])).await?.and_then(|_| b.ui.finish_save(&dest).map_err(anyhow::Error::msg)) {
                Ok(()) => json!({ "success": true, "file": dest }),
                Err(e) => fail(e),
            }
        }
        "server:copyFrom" => copy_from(b, &s(&o["from"]), &s(&o["to"]), &o["keep"]).unwrap_or_else(fail),
        "instance:serverPlan" => server_plan(b, &s(&o["profileId"])).unwrap_or_else(fail),
        "server:fromInstance" => from_instance(b, &s(&o["fromId"]), &s(&o["to"]), &o["keep"]).await.unwrap_or_else(fail),
        "server:addLocalFiles" => add_local_files(b, &s(&o["name"]), &o["files"]),
        "server-mods:updates" => mod_updates(b, &s(&o["name"]), &s(&o["dir"])).await,
        "server-mods:update" => mod_update(b, &s(&o["name"]), &s(&o["dir"]), &s(&o["filename"]), &s(&o["url"])).await.unwrap_or_else(fail),
        "server-mods:info" => mod_info(b, &s(&o["name"]), &s(&o["dir"])),
        "join:options" => join_options(b, &s(&o["name"])).await.unwrap_or_else(fail),
        "join:make" => join_make(b, &s(&o["name"]), &s(&o["instanceName"])).await.unwrap_or_else(fail),
        "join:addMods" => {
            let files: Vec<String> = o["filenames"].as_array().into_iter().flatten().filter_map(|x| x.as_str().map(String::from)).collect();
            let (copied, failed) = copy_server_jars(b, &s(&o["name"]), &s(&o["profileId"]), &files);
            json!({ "success": true, "copied": copied.len(), "failed": failed })
        }
        "setup-server-instance" => setup_server_instance(b, &o).await.unwrap_or_else(|e| {
            b.emit.emit("launch-progress", json!({ "profileId": "server-setup", "done": true }));
            fail(e)
        }),
        _ => return Ok(None),
    }))
}
