//! Event servers: a server described in a file (what to ask, what to build
//! from the answers, what to do at each point in its life), as
//! backend/event-server.js reads and carries them out.

use serde_json::{json, Map, Value};

pub fn phases() -> Value {
    json!([
        { "id": "oncreated", "name": "When it is created", "about": "Before anything exists: what to ask, and what server those answers describe.", "allows": ["questions", "server"] },
        { "id": "onstarted", "name": "When it starts", "about": "The moment the server process begins. Its console is not ready yet.", "allows": ["questions", "commands"] },
        { "id": "onfullystarted", "name": "When it has finished starting", "about": "After the server says \"Done\" -- the first point a command will be understood.", "allows": ["questions", "commands"] },
        { "id": "onplayerjoin", "name": "When a player joins", "about": "Each time somebody joins. ${player} is whoever it was.", "allows": ["commands"] },
    ])
}
pub fn question_types() -> Value {
    json!([
        { "id": "string", "name": "Some text", "about": "Anything typed in." },
        { "id": "yesno", "name": "Yes or no", "about": "Answers as \"yes\" or \"no\", which a condition can test." },
        { "id": "choice", "name": "One of a list", "about": "Needs `options`." },
        { "id": "number", "name": "A number" },
        { "id": "mcversion", "name": "A Minecraft version", "about": "Offered from the real version list." },
    ])
}
pub fn loaders() -> Value {
    json!([
        { "id": "vanilla", "name": "Vanilla" }, { "id": "paper-latest", "name": "Paper (newest build)" },
        { "id": "purpur-latest", "name": "Purpur (newest build)" }, { "id": "fabric-latest", "name": "Fabric (newest loader)" },
        { "id": "quilt-latest", "name": "Quilt (newest loader)" }, { "id": "forge-latest", "name": "Forge (newest)" },
        { "id": "neoforge-latest", "name": "NeoForge (newest)" },
    ])
}
pub fn content_kinds() -> Value {
    json!([
        { "id": "plugins", "name": "Plugins", "dir": "plugins" }, { "id": "mods", "name": "Mods", "dir": "mods" },
        { "id": "datapacks", "name": "Data packs", "dir": "world/datapacks" }, { "id": "resourcepacks", "name": "Resource packs", "dir": "resourcepacks" },
    ])
}
pub const PROVIDERS: [&str; 2] = ["modrinth", "curseforge"];

fn ids(v: &Value) -> Vec<String> { v.as_array().into_iter().flatten().filter_map(|x| x["id"].as_str().map(String::from)).collect() }
fn str_of(v: &Value) -> String { match v { Value::Null => String::new(), Value::String(s) => s.clone(), o => o.to_string() } }

/// Everything wrong with a file, and what it says.
pub fn parse(input: &Value) -> (bool, Vec<String>, Value) {
    let mut problems: Vec<String> = vec![];
    let raw = match input {
        Value::String(t) => match serde_json::from_str::<Value>(t) {
            Ok(v) => v,
            Err(e) => return (false, vec![format!("That is not valid JSON -- {e}")], Value::Null),
        },
        v => v.clone(),
    };
    let Some(obj) = raw.as_object() else { return (false, vec!["The file has to be a JSON object.".into()], Value::Null) };
    let name = { let n = str_of(&raw["name"]); let n = n.trim(); if n.is_empty() { "Event server".to_string() } else { n.to_string() } };
    let mut out = json!({ "name": name, "description": str_of(&raw["description"]).trim(), "phases": {} });
    let phase_list = phases();
    let phase_ids = ids(&phase_list);
    for k in obj.keys() {
        if k == "name" || k == "description" { continue; }
        if !phase_ids.contains(k) { problems.push(format!("{k}: not a stage. The stages are {}.", phase_ids.join(", "))); }
    }
    let qtypes = ids(&question_types());
    let lds = ids(&loaders());
    let kinds = ids(&content_kinds());
    let var_re = regex::Regex::new(r"^[a-zA-Z_]\w*$").unwrap();
    let ref_re = regex::Regex::new(r"(?i)^([a-z]+):(.+)$").unwrap();
    for phase in phase_list.as_array().unwrap() {
        let pid = phase["id"].as_str().unwrap();
        let allows: Vec<String> = phase["allows"].as_array().unwrap().iter().map(|x| x.as_str().unwrap().to_string()).collect();
        let block = &raw[pid];
        if block.is_null() { continue; }
        let Some(bo) = block.as_object() else { problems.push(format!("{pid}: has to be an object.")); continue };
        let mut got = json!({ "questions": [], "commands": [], "server": null });
        for k in bo.keys() {
            if !allows.contains(k) { problems.push(format!("{pid}.{k}: is not used at this stage. It takes {}.", allows.join(" and "))); }
        }
        if !block["questions"].is_null() {
            match block["questions"].as_array() {
                None => problems.push(format!("{pid}.questions: has to be a list.")),
                Some(list) => for (i, q) in list.iter().enumerate() {
                    let at = format!("{pid}.questions[{i}]");
                    if !q.is_object() { problems.push(format!("{at}: has to be an object.")); continue; }
                    if str_of(&q["ask"]).trim().is_empty() { problems.push(format!("{at}: needs an `ask` -- the question to put.")); }
                    if !var_re.is_match(&str_of(&q["var"])) { problems.push(format!("{at}: needs a `var` -- a name for the answer, letters and digits only.")); }
                    let ty = if q["type"].is_null() { "string".to_string() } else { str_of(&q["type"]) };
                    if !qtypes.contains(&ty) { problems.push(format!("{at}: has type \"{ty}\", which is not one of {}.", qtypes.join(", "))); }
                    if ty == "choice" && q["options"].as_array().map(|a| a.is_empty()).unwrap_or(true) { problems.push(format!("{at}: is a choice, so it needs `options`.")); }
                    got["questions"].as_array_mut().unwrap().push(json!({
                        "ask": str_of(&q["ask"]), "var": str_of(&q["var"]), "type": ty,
                        "options": q["options"].as_array().map(|a| a.iter().map(str_of).collect::<Vec<_>>()).unwrap_or_default(),
                        "default": str_of(&q["default"]), "when": if q["when"].is_null() { Value::Null } else { json!(str_of(&q["when"])) },
                    }));
                },
            }
        }
        if !block["commands"].is_null() {
            match block["commands"].as_array() {
                None => problems.push(format!("{pid}.commands: has to be a list.")),
                Some(list) => for (i, c) in list.iter().enumerate() {
                    let at = format!("{pid}.commands[{i}]");
                    if let Some(t) = c.as_str() { got["commands"].as_array_mut().unwrap().push(json!({ "run": t, "when": null })); continue; }
                    if !c.is_object() { problems.push(format!("{at}: has to be an object or a string.")); continue; }
                    if str_of(&c["run"]).trim().is_empty() { problems.push(format!("{at}: needs a `run` -- the command to send.")); }
                    got["commands"].as_array_mut().unwrap().push(json!({ "run": str_of(&c["run"]), "when": if c["when"].is_null() { Value::Null } else { json!(str_of(&c["when"])) } }));
                },
            }
        }
        if !block["server"].is_null() {
            let sv = &block["server"];
            if !sv.is_object() { problems.push(format!("{pid}.server: has to be an object.")); }
            else {
                let loader = if sv["loader"].is_null() || sv["loader"] == "" { "vanilla".to_string() } else { str_of(&sv["loader"]) };
                if !loader.contains("${") && !lds.contains(&loader) { problems.push(format!("{pid}.server.loader: \"{loader}\" is not one of {}.", lds.join(", "))); }
                if str_of(&sv["version"]).trim().is_empty() { problems.push(format!("{pid}.server.version: is needed.")); }
                let mut content = Map::new();
                if !sv["content"].is_null() {
                    match sv["content"].as_object() {
                        None => problems.push(format!("{pid}.server.content: has to be an object.")),
                        Some(c) => for (kind, list) in c {
                            if !kinds.contains(kind) { problems.push(format!("{pid}.server.content.{kind}: is not one of {}.", kinds.join(", "))); continue; }
                            let items: Vec<String> = match list.as_array() {
                                Some(a) => a.iter().map(str_of).collect(),
                                None => str_of(list).split(';').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect(),
                            };
                            for it in &items {
                                let ok = ref_re.captures(it).map(|m| PROVIDERS.contains(&m[1].to_lowercase().as_str())).unwrap_or(false);
                                if !ok { problems.push(format!("{pid}.server.content.{kind}: \"{it}\" should look like {}.", PROVIDERS.iter().map(|p| format!("{p}:id")).collect::<Vec<_>>().join(" or "))); }
                            }
                            content.insert(kind.clone(), json!(items));
                        },
                    }
                }
                let flag = |k: &str| if sv[k].is_null() { json!(false) } else { sv[k].clone() };
                got["server"] = json!({ "name": if sv["name"].is_null() || sv["name"] == "" { out["name"].clone() } else { json!(str_of(&sv["name"])) },
                    "loader": loader, "version": str_of(&sv["version"]), "autoEula": flag("autoEula"), "autoStart": flag("autoStart"), "autoShare": flag("autoShare"), "content": content });
            }
        }
        out["phases"][pid] = got;
    }
    if out["phases"]["oncreated"]["server"].is_null() { problems.push("oncreated.server: is needed -- without it there is no server to make.".into()); }
    (problems.is_empty(), problems, out)
}

pub type Vars = Map<String, Value>;

/// `${name}` becomes the answer that named it; anything unanswered, nothing.
pub fn fill(text: &str, vars: &Vars) -> String {
    regex::Regex::new(r"\$\{(\w+)\}").unwrap().replace_all(text, |c: &regex::Captures| vars.get(&c[1]).map(str_of).unwrap_or_default()).into_owned()
}

/// A condition: absent, "true"/"false", "${a} == x", "${a} != x", or a bare
/// value (anything non-empty).
pub fn test(when: &Value, vars: &Vars) -> bool {
    if when.is_null() || when == "" { return true; }
    let s = fill(&str_of(when), vars);
    let s = s.trim();
    if s.eq_ignore_ascii_case("true") { return true; }
    if s.eq_ignore_ascii_case("false") { return false; }
    match regex::Regex::new(r"^(.*?)\s*(==|!=)\s*(.*)$").unwrap().captures(s) {
        None => !s.is_empty(),
        Some(m) => { let (a, b) = (m[1].trim().to_lowercase(), m[3].trim().to_lowercase()); if &m[2] == "==" { a == b } else { a != b } }
    }
}

pub fn next_question(def: &Value, phase: &str, vars: &Vars) -> Option<Value> {
    def["phases"][phase]["questions"].as_array()?.iter().find(|q| !vars.contains_key(q["var"].as_str().unwrap_or("")) && test(&q["when"], vars)).cloned()
}

pub fn commands_for(def: &Value, phase: &str, vars: &Vars) -> Vec<String> {
    def["phases"][phase]["commands"].as_array().into_iter().flatten().filter(|c| test(&c["when"], vars)).map(|c| fill(&str_of(&c["run"]), vars)).collect()
}

pub fn server_spec(def: &Value, vars: &Vars) -> Option<Value> {
    let sv = &def["phases"]["oncreated"]["server"];
    if sv.is_null() { return None; }
    let mut content = Map::new();
    for (k, items) in sv["content"].as_object().into_iter().flatten() {
        content.insert(k.clone(), json!(items.as_array().into_iter().flatten().map(|i| fill(&str_of(i), vars)).filter(|x| !x.is_empty()).collect::<Vec<_>>()));
    }
    let flag = |k: &str| match &sv[k] { Value::Bool(b) => *b, v => test(v, vars) };
    let or = |s: String, d: &str| if s.trim().is_empty() { d.to_string() } else { s.trim().to_string() };
    Some(json!({ "name": or(fill(&str_of(&sv["name"]), vars), "Event server"), "loader": or(fill(&str_of(&sv["loader"]), vars), "vanilla"),
        "version": fill(&str_of(&sv["version"]), vars).trim(), "autoEula": flag("autoEula"), "autoStart": flag("autoStart"), "autoShare": flag("autoShare"), "content": content }))
}

pub fn split_ref(r: &str) -> Option<(String, String)> {
    let m = regex::Regex::new(r"(?i)^([a-z]+):(.+)$").unwrap().captures(r.trim())?;
    let p = m[1].to_lowercase();
    PROVIDERS.contains(&p.as_str()).then(|| (p, m[2].trim().to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reads_and_runs() {
        let (ok, problems, def) = parse(&json!(r#"{ "name": "Party", "oncreated": { "questions": [
            { "ask": "Version?", "var": "v", "type": "mcversion" }, { "ask": "Op you?", "var": "op", "type": "yesno" },
            { "ask": "Name?", "var": "who", "when": "${op} == yes" } ],
            "server": { "loader": "paper-latest", "version": "${v}", "autoStart": "${op} == yes", "content": { "plugins": "modrinth:viaversion; curseforge:123" } } },
            "onfullystarted": { "commands": [ { "run": "op ${who}", "when": "${op} == yes" }, "say hi" ] },
            "onplayerjoin": { "commands": [ "tell ${player} welcome" ] } }"#));
        assert!(ok, "{problems:?}");
        let mut vars = Vars::new();
        assert_eq!(next_question(&def, "oncreated", &vars).unwrap()["var"], "v");
        vars.insert("v".into(), json!("1.21.4"));
        vars.insert("op".into(), json!("no"));
        assert!(next_question(&def, "oncreated", &vars).is_none());
        let spec = server_spec(&def, &vars).unwrap();
        assert_eq!(spec["version"], "1.21.4");
        assert_eq!(spec["autoStart"], false);
        assert_eq!(spec["content"]["plugins"], json!(["modrinth:viaversion", "curseforge:123"]));
        assert_eq!(commands_for(&def, "onfullystarted", &vars), vec!["say hi"]);
        let (ok, problems, _) = parse(&json!(r#"{ "oncreated": { "commands": [], "server": { "loader": "bukkit" } }, "later": {} }"#));
        assert!(!ok);
        assert_eq!(problems, vec![
            "later: not a stage. The stages are oncreated, onstarted, onfullystarted, onplayerjoin.",
            "oncreated.commands: is not used at this stage. It takes questions and server.",
            "oncreated.server.loader: \"bukkit\" is not one of vanilla, paper-latest, purpur-latest, fabric-latest, quilt-latest, forge-latest, neoforge-latest.",
            "oncreated.server.version: is needed.",
        ]);
    }
}
