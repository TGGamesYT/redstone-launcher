//! How the backend talks back to the pages: a channel name and a payload,
//! the same pairs the Electron main process sent with webContents.send.

use serde_json::Value;
use std::sync::Arc;

pub trait Emitter: Send + Sync {
    fn emit(&self, channel: &str, payload: Value);
}

pub struct NullEmitter;
impl Emitter for NullEmitter { fn emit(&self, _: &str, _: Value) {} }

pub type SharedEmitter = Arc<dyn Emitter>;

/// Collects what was sent, for tests.
#[derive(Default)]
pub struct Recorder(pub parking_lot::Mutex<Vec<(String, Value)>>);
impl Emitter for Recorder {
    fn emit(&self, c: &str, p: Value) { self.0.lock().push((c.to_string(), p)); }
}
