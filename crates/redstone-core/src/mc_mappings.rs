//! Mojang's obfuscation mappings (ProGuard format), which turn `gyt.a(II)`
//! back into `CubeListBuilder.texOffs(int, int)`, and the identity mapping
//! for 26.1 and later, which ship the client deobfuscated.
//! backend/mc-mappings.js, in Rust.

use parking_lot::Mutex;
use std::collections::HashMap;

pub struct MethodMap { pub name: String, pub obf: String, pub ret: String, pub args: Vec<String> }
pub struct ClassMap { pub real: String, pub obf: String, pub methods: Vec<MethodMap>, pub fields: HashMap<String, String>, pub fields_by_obf: HashMap<String, String> }

pub struct Mappings {
    pub identity: bool,
    classes: HashMap<String, usize>,
    by_obf: HashMap<String, usize>,
    list: Vec<ClassMap>,
    names: Vec<String>,
    desc: Mutex<HashMap<String, String>>,
}

fn prim(t: &str) -> Option<&'static str> {
    Some(match t { "byte" => "B", "char" => "C", "double" => "D", "float" => "F", "int" => "I", "long" => "J", "short" => "S", "boolean" => "Z", "void" => "V", _ => return None })
}

pub fn parse(text: &str) -> Mappings {
    let class_re = regex::Regex::new(r"^(\S+)\s*->\s*(\S+):\s*$").unwrap();
    let member_re = regex::Regex::new(r"^(?:\d+:\d+:)?(\S+)\s+([^\s(]+)(\(([^)]*)\))?\s*->\s*(\S+)$").unwrap();
    let mut m = Mappings { identity: false, classes: HashMap::new(), by_obf: HashMap::new(), list: vec![], names: vec![], desc: Mutex::new(HashMap::new()) };
    let mut cur: Option<usize> = None;
    for raw in text.split('\n') {
        if raw.is_empty() || raw.starts_with('#') { continue; }
        if !raw.starts_with(' ') && !raw.starts_with('\t') {
            let Some(c) = class_re.captures(raw) else { continue };
            let i = m.list.len();
            m.list.push(ClassMap { real: c[1].into(), obf: c[2].into(), methods: vec![], fields: HashMap::new(), fields_by_obf: HashMap::new() });
            m.classes.insert(c[1].into(), i);
            m.by_obf.insert(c[2].into(), i);
            cur = Some(i);
            continue;
        }
        let Some(ci) = cur else { continue };
        let Some(c) = member_re.captures(raw.trim()) else { continue };
        let cl = &mut m.list[ci];
        if c.get(3).is_none() {
            cl.fields.insert(c[2].into(), c[5].into());
            cl.fields_by_obf.insert(c[5].into(), c[2].into());
        } else {
            let args = c.get(4).map(|a| a.as_str().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect()).unwrap_or_default();
            cl.methods.push(MethodMap { name: c[2].into(), obf: c[5].into(), ret: c[1].into(), args });
        }
    }
    m
}

/// Mappings for a jar whose names are already the real ones.
pub fn identity(class_paths: &[String]) -> Mappings {
    let names = class_paths.iter().filter(|p| p.ends_with(".class") && !p.contains('$')).map(|p| p[..p.len() - 6].to_string()).collect();
    Mappings { identity: true, classes: HashMap::new(), by_obf: HashMap::new(), list: vec![], names, desc: Mutex::new(HashMap::new()) }
}

impl Mappings {
    pub fn obf_class(&self, real: &str) -> Option<String> {
        if self.identity { return Some(real.replace('.', "/")); }
        self.classes.get(real).map(|&i| self.list[i].obf.clone())
    }
    pub fn real_class(&self, obf: &str) -> Option<String> {
        if self.identity { return Some(obf.replace('/', ".")); }
        self.by_obf.get(obf).map(|&i| self.list[i].real.clone())
    }
    fn descriptor_of(&self, t: &str) -> String {
        if let Some(d) = self.desc.lock().get(t) { return d.clone(); }
        let (mut ty, mut arr) = (t, String::new());
        while let Some(s) = ty.strip_suffix("[]") { arr.push('['); ty = s; }
        let d = match prim(ty) { Some(p) => p.to_string(), None => format!("L{};", self.obf_class(ty).unwrap_or_else(|| ty.to_string()).replace('.', "/")) };
        let out = arr + &d;
        self.desc.lock().insert(t.into(), out.clone());
        out
    }
    fn method_descriptor(&self, m: &MethodMap) -> String {
        format!("({}){}", m.args.iter().map(|a| self.descriptor_of(a)).collect::<String>(), self.descriptor_of(&m.ret))
    }
    /// The real name of a method seen in bytecode; a same-named method with
    /// another descriptor is the answer when nothing matches exactly.
    pub fn method_name(&self, owner_obf: &str, name_obf: &str, descriptor: &str) -> Option<String> {
        if self.identity { return Some(name_obf.to_string()); }
        let c = &self.list[*self.by_obf.get(owner_obf)?];
        let mut loose = None;
        for m in &c.methods {
            if m.obf != name_obf { continue; }
            if self.method_descriptor(m) == descriptor { return Some(m.name.clone()); }
            if loose.is_none() { loose = Some(m.name.clone()); }
        }
        loose
    }
    pub fn field_name(&self, owner_obf: &str, name_obf: &str) -> Option<String> {
        if self.identity { return Some(name_obf.to_string()); }
        self.list[*self.by_obf.get(owner_obf)?].fields_by_obf.get(name_obf).cloned()
    }
    /// Every class whose real name starts with this prefix, as (real, obf).
    pub fn classes_under(&self, prefix: &str) -> Vec<(String, String)> {
        if self.identity {
            let p = prefix.replace('.', "/");
            return self.names.iter().filter(|n| n.starts_with(&p)).map(|n| (n.replace('/', "."), n.clone())).collect();
        }
        self.list.iter().filter(|c| c.real.starts_with(prefix)).map(|c| (c.real.clone(), c.obf.clone())).collect()
    }
}
