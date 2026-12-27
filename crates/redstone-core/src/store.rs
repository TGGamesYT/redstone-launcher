//! electron-store's file, read and written the same way: one JSON object in
//! `config.json`. Settings and other remembered values (the selected account,
//! the sort order...) all live in it, as they did.

use parking_lot::Mutex;
use serde_json::{Map, Value};
use std::path::PathBuf;

pub struct Store {
    file: PathBuf,
    lock: Mutex<()>,
}

/// The settings a fresh install starts with, copied from the Electron app's
/// DEFAULT_SETTINGS so the pages get a complete object.
pub fn default_settings() -> Map<String, Value> {
    serde_json::from_str(include_str!("default-settings.json")).unwrap_or_default()
}

impl Store {
    pub fn new(file: PathBuf) -> Self { Self { file, lock: Mutex::new(()) } }

    pub fn all(&self) -> Map<String, Value> {
        let _g = self.lock.lock();
        self.read()
    }

    fn read(&self) -> Map<String, Value> {
        std::fs::read_to_string(&self.file).ok()
            .and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.as_object().cloned())
            .unwrap_or_default()
    }

    fn write(&self, m: &Map<String, Value>) -> anyhow::Result<()> {
        if let Some(d) = self.file.parent() { std::fs::create_dir_all(d)?; }
        // Written beside and moved over, so a crash mid-write cannot leave
        // half a file where every setting was.
        let tmp = self.file.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_string_pretty(&Value::Object(m.clone()))?)?;
        std::fs::rename(&tmp, &self.file)?;
        Ok(())
    }

    /// A key, with electron-store's dotted paths ("a.b") reaching into objects.
    pub fn get(&self, key: &str) -> Option<Value> {
        let m = self.all();
        let mut cur = m.get(key.split('.').next()?)?.clone();
        for part in key.split('.').skip(1) { cur = cur.get(part)?.clone(); }
        Some(cur)
    }

    pub fn get_or(&self, key: &str, default: Value) -> Value { self.get(key).unwrap_or(default) }

    /// Several keys in one read and one write of the file.
    pub fn set_many(&self, pairs: impl IntoIterator<Item = (String, Value)>) -> anyhow::Result<()> {
        let _g = self.lock.lock();
        let mut m = self.read();
        for (key, value) in pairs {
            let parts: Vec<&str> = key.split('.').collect();
            set_path(&mut m, &parts, value);
        }
        self.write(&m)
    }

    pub fn set(&self, key: &str, value: Value) -> anyhow::Result<()> {
        let _g = self.lock.lock();
        let mut m = self.read();
        let parts: Vec<&str> = key.split('.').collect();
        set_path(&mut m, &parts, value);
        self.write(&m)
    }

    pub fn delete(&self, key: &str) -> anyhow::Result<()> {
        let _g = self.lock.lock();
        let mut m = self.read();
        m.remove(key);
        self.write(&m)
    }
}

fn set_path(m: &mut Map<String, Value>, parts: &[&str], value: Value) {
    if parts.len() == 1 { m.insert(parts[0].to_string(), value); return; }
    let child = m.entry(parts[0].to_string()).or_insert_with(|| Value::Object(Map::new()));
    if !child.is_object() { *child = Value::Object(Map::new()); }
    set_path(child.as_object_mut().unwrap(), &parts[1..], value);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dotted_keys_round_trip() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::new(d.path().join("config.json"));
        s.set("a.b", Value::from(3)).unwrap();
        s.set("x", Value::from("y")).unwrap();
        assert_eq!(s.get("a.b"), Some(Value::from(3)));
        assert_eq!(s.get("x"), Some(Value::from("y")));
        s.delete("x").unwrap();
        assert_eq!(s.get("x"), None);
        assert!(default_settings().contains_key("baseColor"));
    }
}
