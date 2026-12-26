//! What is being worked on (installs, version moves, servers being set up),
//! for the title bar's running pill: `activity:report` and `activity:list`,
//! told to the pages as `activity`.

use crate::events::SharedEmitter;
use parking_lot::Mutex;
use serde_json::{json, Map, Value};

#[derive(Default)]
pub struct Activities(Mutex<Vec<Value>>);

impl Activities {
    pub fn list(&self) -> Value { Value::Array(self.0.lock().clone()) }

    pub fn report(&self, a: &Value, emit: &SharedEmitter) {
        let Some(key) = a["key"].as_str().map(String::from).or_else(|| a["key"].as_i64().map(|n| n.to_string())) else { return };
        {
            let mut l = self.0.lock();
            let at = l.iter().position(|x| x["key"] == key.as_str());
            if a["done"].as_bool().unwrap_or(false) { if let Some(i) = at { l.remove(i); } }
            else {
                let mut m: Map<String, Value> = at.and_then(|i| l[i].as_object().cloned()).unwrap_or_default();
                for (k, v) in a.as_object().into_iter().flatten() { m.insert(k.clone(), v.clone()); }
                m.insert("key".into(), json!(key)); m.insert("at".into(), json!(crate::profiles::now_ms()));
                match at { Some(i) => l[i] = Value::Object(m), None => l.push(Value::Object(m)) }
            }
        }
        emit.emit("activity", self.list());
    }

    /// A version move, as the migration reports it.
    pub fn note_migrate(&self, m: &Value, emit: &SharedEmitter) {
        let id = match &m["profileId"] { Value::Null => return, Value::String(s) => s.clone(), v => v.to_string() };
        let key = format!("migrate:{id}");
        if m["done"].as_bool().unwrap_or(false) { return self.report(&json!({ "key": key, "done": true }), emit); }
        let was = self.0.lock().iter().find(|x| x["key"] == key.as_str()).cloned().unwrap_or(json!({ "items": [] }));
        let mut items: Vec<Value> = was["items"].as_array().cloned().unwrap_or_default();
        let st = m["state"].as_str().unwrap_or("");
        if let Some(file) = m["file"].as_str() {
            let state = match st { "checking" | "downloading" => "now", "updated" => "done", "failed" => "failed", "deferred" => "waiting", _ => "skipped" };
            match items.iter_mut().find(|i| i["title"] == file) { Some(i) => i["state"] = json!(state), None => items.push(json!({ "title": file, "state": state })) }
            for i in items.iter_mut() { if i["state"] == "now" && i["title"] != file { i["state"] = json!("skipped"); } }
        }
        let label = match m["file"].as_str() {
            Some(f) => format!("{} {f}", match st { "downloading" => "Downloading", "checking" => "Checking", _ => "Done" }),
            None => "Looking at its mods".into(),
        };
        let tail = items.len().saturating_sub(40);
        self.report(&json!({ "key": key, "kind": "instance", "id": id, "title": format!("Moving its mods to {}", m["version"].as_str().unwrap_or("")),
            "label": label, "current": if m["n"].is_number() { m["n"].clone() } else { was["current"].clone() },
            "total": if m["total"].is_number() { m["total"].clone() } else { was["total"].clone() }, "items": items[tail..].to_vec() }), emit);
    }
}
