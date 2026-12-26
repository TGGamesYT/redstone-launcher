//! Entity models, read out of Minecraft's own code. A block's shape is a
//! JSON file; an entity's is Java, a `createBodyLayer()` that builds a tree
//! of boxes through a builder API. So this runs the method: a small bytecode
//! interpreter executing against stand-ins for the builder classes, whose
//! result is flattened into the element list the block renderer draws.
//! Also the mobs an instance's mods add: GeckoLib geometry files, and on
//! 26.1+ mod models written in Java. backend/entity-models.js and
//! backend/mod-entities.js, in Rust.
//!
//! Everything here runs synchronously on one blocking thread: values are
//! `Rc`s, which is what lets the interpreter keep JavaScript's object
//! identity (a `new` + `dup`, a builder returned from its own method).

use crate::classfile::{self, Class, Const, Ins, Member};
use crate::mc_mappings::Mappings;
use crate::model_assets::Source;
use serde_json::{json, Map, Value};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;
use std::rc::Rc;
use std::sync::Arc;

// ── Values ──────────────────────────────────────────────────────────────────
pub type Obj = Rc<RefCell<O>>;

#[derive(Clone)]
pub enum V { Undef, Null, N(f64), S(Rc<str>), O(Obj) }

pub struct O { k: K, fields: Option<HashMap<String, V>> }

#[derive(Clone, Copy)]
pub struct Pose { x: f64, y: f64, z: f64, xr: f64, yr: f64, zr: f64, sx: f64, sy: f64, sz: f64 }
const ZERO: Pose = Pose { x: 0.0, y: 0.0, z: 0.0, xr: 0.0, yr: 0.0, zr: 0.0, sx: 1.0, sy: 1.0, sz: 1.0 };

#[derive(Clone)]
pub struct BoxD { x: f64, y: f64, z: f64, w: f64, h: f64, d: f64, u: f64, v: f64, mirror: bool, grow: [f64; 3], su: f64, sv: f64, face_uv: Option<Vec<(&'static str, [f64; 4])>> }

/// `children` is keyed the way a JavaScript Map is: by value for strings
/// and numbers, by identity for objects (a name built by string
/// concatenation is an opaque lambda here, and each one is its own child).
pub struct Part { cubes: Vec<BoxD>, pose: V, children: Vec<(V, Obj)> }

pub enum K {
    Pose(Pose), Deform([f64; 3]), Cubes { u: f64, v: f64, mirror: bool, boxes: Vec<BoxD> }, Part(Part), Mesh(Obj),
    Layer { mesh: V, tw: V, th: V }, Array(Vec<V>), Lambda { imp: Option<Const>, captured: Vec<V> }, Opaque(String),
    Loc { model: V, layer: V }, Map(Vec<(V, V)>), MapBuilder(Vec<(V, V)>), Pending, Void,
    /// A seeded RandomSource: the ghast's tentacle lengths come from one.
    Random(u64),
}

fn obj(k: K) -> V { V::O(Rc::new(RefCell::new(O { k, fields: None }))) }
fn opaque(s: impl Into<String>) -> V { obj(K::Opaque(s.into())) }
fn new_part(cubes: Vec<BoxD>, pose: V) -> Obj { Rc::new(RefCell::new(O { k: K::Part(Part { cubes, pose, children: vec![] }), fields: None })) }

impl V {
    fn num(&self) -> f64 {
        match self { V::N(n) => *n, V::Null => 0.0, V::S(s) => { let t = s.trim(); if t.is_empty() { 0.0 } else { t.parse().unwrap_or(f64::NAN) } } _ => f64::NAN }
    }
    fn truthy(&self) -> bool { match self { V::Undef | V::Null => false, V::N(n) => *n != 0.0 && !n.is_nan(), V::S(s) => !s.is_empty(), V::O(_) => true } }
    fn js(&self) -> String {
        match self { V::Undef => "undefined".into(), V::Null => "null".into(), V::N(n) => js_num(*n), V::S(s) => s.to_string(), V::O(o) => match &o.borrow().k { K::Loc { .. } => loc_string(self), _ => "[object Object]".into() } }
    }
    fn is_str(&self) -> bool { matches!(self, V::S(_)) }
    fn is_num(&self) -> bool { matches!(self, V::N(_)) }
    fn kind<R>(&self, f: impl FnOnce(&K) -> R) -> Option<R> { if let V::O(o) = self { Some(f(&o.borrow().k)) } else { None } }
    fn is(&self, f: impl FnOnce(&K) -> bool) -> bool { self.kind(f).unwrap_or(false) }
}
fn js_num(n: f64) -> String {
    if n.is_nan() { "NaN".into() } else if n.is_infinite() { if n > 0.0 { "Infinity".into() } else { "-Infinity".into() } }
    else if n == n.trunc() && n.abs() < 1e21 { format!("{}", n as i64) } else { format!("{n}") }
}
fn same_key(a: &V, b: &V) -> bool { strict_eq(a, b) || matches!((a, b), (V::N(x), V::N(y)) if x.is_nan() && y.is_nan()) }
fn strict_eq(a: &V, b: &V) -> bool {
    match (a, b) { (V::Undef, V::Undef) | (V::Null, V::Null) => true, (V::N(x), V::N(y)) => x == y, (V::S(x), V::S(y)) => x == y, (V::O(x), V::O(y)) => Rc::ptr_eq(x, y), _ => false }
}
fn to_i32(n: f64) -> i32 { if !n.is_finite() { 0 } else { (n.trunc().rem_euclid(4294967296.0) as u64 as u32) as i32 } }
fn loc_string(v: &V) -> String {
    v.kind(|k| if let K::Loc { model, layer } = k {
        let m = if let V::S(s) = model { s.to_string() } else { String::new() };
        let l = if let V::S(s) = layer { s.to_string() } else { "main".into() };
        if l == "main" { m } else { format!("{m}/{l}") }
    } else { String::new() }).unwrap_or_default()
}
fn describe(v: &V) -> String {
    match v {
        V::Null => "null".into(), V::Undef => "nothing".into(), V::N(n) => format!("number {}", js_num(*n)), V::S(s) => format!("string {s}"),
        V::O(o) => match &o.borrow().k {
            K::Opaque(w) => format!("JOpaque({w})"), K::Pose(_) => "JPose".into(), K::Deform(_) => "JDeform".into(), K::Cubes { .. } => "JCubes".into(),
            K::Part(_) => "JPart".into(), K::Mesh(_) => "JMesh".into(), K::Layer { .. } => "JLayer".into(), K::Array(_) => "JArray".into(),
            K::Lambda { .. } => "JLambda".into(), K::Loc { .. } => "JLoc".into(), K::Map(_) => "JMap".into(), K::MapBuilder(_) => "JMapBuilder".into(),
            K::Pending => "Pending".into(), K::Void => "Symbol".into(), K::Random(_) => "RandomSource".into(),
        },
    }
}

/// Why a run stopped: a `Bail` is "this is not something modelled" and is
/// caught where a partial answer is still useful; a `Fatal` is what a type
/// error was in the JavaScript and ends the whole walk.
pub enum E { Bail(String, bool), Fatal(String) }
fn bail<T>(m: impl Into<String>) -> Result<T, E> { Err(E::Bail(m.into(), false)) }
fn fatal<T>(m: impl Into<String>) -> Result<T, E> { Err(E::Fatal(m.into())) }

fn pose_of(v: &V) -> Pose { v.kind(|k| if let K::Pose(p) = k { *p } else { nan_pose() }).unwrap_or_else(nan_pose) }
fn nan_pose() -> Pose { let n = f64::NAN; Pose { x: n, y: n, z: n, xr: n, yr: n, zr: n, sx: n, sy: n, sz: n } }
fn pose_args(a: &[V]) -> Pose {
    let g = |i: usize, d: f64| match a.get(i) { None | Some(V::Undef) => d, Some(v) => v.num() };
    Pose { x: g(0, 0.0), y: g(1, 0.0), z: g(2, 0.0), xr: g(3, 0.0), yr: g(4, 0.0), zr: g(5, 0.0), sx: g(6, 1.0), sy: g(7, 1.0), sz: g(8, 1.0) }
}

// ── Matrices, column-major ─────────────────────────────────────────────────
type M4 = [f64; 16];
const IDENT: M4 = [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.];
pub fn mmul(a: &M4, b: &M4) -> M4 {
    let mut o = [0.0; 16];
    for c in 0..4 { for r in 0..4 { let mut s = 0.0; for k in 0..4 { s += a[k * 4 + r] * b[c * 4 + k]; } o[c * 4 + r] = s; } }
    o
}
fn mtrans(x: f64, y: f64, z: f64) -> M4 { [1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., x, y, z, 1.] }
fn mscale(x: f64, y: f64, z: f64) -> M4 { [x, 0., 0., 0., 0., y, 0., 0., 0., 0., z, 0., 0., 0., 0., 1.] }
fn mrotx(a: f64) -> M4 { let (c, s) = (a.cos(), a.sin()); [1., 0., 0., 0., 0., c, s, 0., 0., -s, c, 0., 0., 0., 0., 1.] }
fn mroty(a: f64) -> M4 { let (c, s) = (a.cos(), a.sin()); [c, 0., -s, 0., 0., 1., 0., 0., s, 0., c, 0., 0., 0., 0., 1.] }
fn mrotz(a: f64) -> M4 { let (c, s) = (a.cos(), a.sin()); [c, s, 0., 0., -s, c, 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.] }
pub fn apply(m: &M4, p: [f64; 3]) -> [f64; 3] {
    [m[0] * p[0] + m[4] * p[1] + m[8] * p[2] + m[12], m[1] * p[0] + m[5] * p[1] + m[9] * p[2] + m[13], m[2] * p[0] + m[6] * p[1] + m[10] * p[2] + m[14]]
}

// ── Descriptors ─────────────────────────────────────────────────────────────
pub fn arg_count(desc: &str) -> usize {
    let (Some(a), Some(b)) = (desc.find('('), desc.find(')')) else { return 0 };
    let s = desc[a + 1..b].as_bytes();
    let (mut n, mut i) = (0, 0);
    while i < s.len() {
        while i < s.len() && s[i] == b'[' { i += 1; }
        if i < s.len() && s[i] == b'L' { i = s[i..].iter().position(|c| *c == b';').map(|p| i + p + 1).unwrap_or(s.len()); } else { i += 1; }
        n += 1;
    }
    n
}
fn default_args(desc: &str) -> Option<Vec<V>> {
    let (a, b) = (desc.find('(')?, desc.find(')')?);
    let s = desc[a + 1..b].as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < s.len() {
        if s[i] == b'L' { out.push(obj(K::Deform([0.0; 3]))); i = s[i..].iter().position(|c| *c == b';').map(|p| i + p + 1).unwrap_or(s.len()); }
        else if b"FIJDS BCZ".contains(&s[i]) { out.push(V::N(0.0)); i += 1; }
        else { return None; }
    }
    Some(out)
}

const MAX_STEPS: usize = 200_000;
const MAX_DEPTH: usize = 12;

pub struct EntityModels {
    sources: Vec<Arc<Source>>,
    pub maps: Arc<Mappings>,
    classes: HashMap<String, Option<Rc<Class>>>,
    statics: HashMap<String, HashMap<String, V>>,
    enum_size: HashMap<String, Option<usize>>,
    builders: Vec<Obj>,
    lenient: bool,
    vague: Vec<(String, usize)>,
    log: Box<dyn Fn(&str)>,
}

enum Nat { Push(V), Nothing }

impl EntityModels {
    pub fn new(sources: Vec<Arc<Source>>, maps: Arc<Mappings>, log: Box<dyn Fn(&str)>) -> Self {
        EntityModels { sources, maps, classes: HashMap::new(), statics: HashMap::new(), enum_size: HashMap::new(), builders: vec![], lenient: false, vague: vec![], log }
    }
    fn vague(&mut self, what: String) { match self.vague.iter_mut().find(|x| x.0 == what) { Some(x) => x.1 += 1, None => self.vague.push((what, 1)) } }

    pub fn load_class(&mut self, obf: &str) -> Option<Rc<Class>> {
        if let Some(c) = self.classes.get(obf) { return c.clone(); }
        let path = format!("{}.class", obf.replace('.', "/"));
        let mut parsed = None;
        for s in &self.sources {
            if let Some(b) = s.get_blocking(&path) {
                match classfile::read_class(&b) { Ok(c) => parsed = Some(Rc::new(c)), Err(e) => (self.log)(&format!("entity models: could not read {obf}: {e}")) }
                break;
            }
        }
        self.classes.insert(obf.into(), parsed.clone());
        parsed
    }

    /// Every entity layer LayerDefinitions.createRoots registers, by name.
    pub fn layers(&mut self) -> Result<Vec<(String, Value)>, String> {
        let mut out: Vec<(String, Value)> = vec![];
        let Some(obf) = self.maps.obf_class("net.minecraft.client.model.geom.LayerDefinitions") else { return Ok(out) };
        let Some(cls) = self.load_class(&obf) else { return Ok(out) };
        let Some(mi) = cls.methods.iter().position(|x| x.code.is_some() && self.maps.method_name(&obf, &x.name, &x.descriptor).as_deref() == Some("createRoots")) else { return Ok(out) };
        self.builders.clear();
        self.vague.clear();
        self.lenient = true;
        let r = self.exec(&cls, mi, vec![], 0);
        self.lenient = false;
        let result = match r {
            Ok(v) => v,
            Err(E::Bail(m, _)) => { (self.log)(&format!("entity models: createRoots stopped early — {m}")); V::Undef }
            Err(E::Fatal(m)) => return Err(m),
        };
        if !self.vague.is_empty() {
            let what = self.vague.iter().map(|(k, n)| format!("{k} x{n}")).collect::<Vec<_>>().join(", ");
            (self.log)(&format!("entity models: carried on past {what}"));
        }
        let mut entries: Vec<(V, V)> = result.kind(|k| if let K::Map(e) = k { e.clone() } else { vec![] }).unwrap_or_default();
        for b in &self.builders { if let K::MapBuilder(e) = &b.borrow().k { if e.len() > entries.len() { entries = e.clone(); } } }
        let mut unnamed = 0;
        for (k, v) in entries {
            if !k.is(|k| matches!(k, K::Loc { .. })) || !v.is(|k| matches!(k, K::Layer { .. })) { continue; }
            let name = loc_string(&k);
            if name.is_empty() || name.starts_with('/') { unnamed += 1; continue; }
            if let Some(mut f) = flatten_layer(&v, pose_for(&name)) {
                f["name"] = json!(name);
                match out.iter().position(|x| x.0 == name) { Some(i) => out[i].1 = f, None => out.push((name, f)) }
            }
        }
        if unnamed > 0 { (self.log)(&format!("entity models: {unnamed} layer(s) had no name the interpreter could read")); }
        Ok(out)
    }

    /// Run a model class's layer method and flatten what it returns.
    pub fn layer(&mut self, real_class: &str, method: &str) -> Result<Option<Value>, String> {
        let Some(obf) = self.maps.obf_class(real_class) else { return Ok(None) };
        let Some(cls) = self.load_class(&obf) else { return Ok(None) };
        let mut cands: Vec<usize> = cls.methods.iter().enumerate().filter(|(_, m)| m.is_static && m.code.is_some() && self.maps.method_name(&obf, &m.name, &m.descriptor).as_deref() == Some(method)).map(|(i, _)| i).collect();
        if cands.is_empty() { return Ok(None); }
        cands.sort_by_key(|&i| arg_count(&cls.methods[i].descriptor));
        for mi in cands {
            let Some(args) = default_args(&cls.methods[mi].descriptor) else { continue };
            match self.exec(&cls, mi, args, 0) {
                Ok(v) => {
                    let layer = if v.is(|k| matches!(k, K::Layer { .. })) { v } else if v.is(|k| matches!(k, K::Mesh(_))) { obj(K::Layer { mesh: v, tw: V::N(64.0), th: V::N(32.0) }) } else { continue };
                    return Ok(flatten_layer(&layer, None));
                }
                Err(E::Bail(m, _)) => (self.log)(&format!("entity models: {real_class}.{method} — {m}")),
                Err(E::Fatal(m)) => return Err(m),
            }
        }
        Ok(None)
    }

    fn static_field(&mut self, obf: &str, field: &str, depth: usize) -> Result<V, E> {
        if !self.statics.contains_key(obf) {
            self.statics.insert(obf.into(), HashMap::new());
            if let Some(cls) = self.load_class(obf) {
                if let Some(ci) = cls.methods.iter().position(|m| m.name == "<clinit>" && m.code.is_some()) {
                    match self.exec(&cls, ci, vec![], depth + 1) { Ok(_) | Err(E::Bail(..)) => {} Err(e) => return Err(e) }
                }
            }
        }
        Ok(self.statics.get(obf).and_then(|m| m.get(field).cloned()).unwrap_or(V::Undef))
    }
    fn has_static(&self, obf: &str, field: &str) -> bool { self.statics.get(obf).map(|m| m.contains_key(field)).unwrap_or(false) }

    fn exec(&mut self, cls: &Rc<Class>, mi: usize, args: Vec<V>, depth: usize) -> Result<V, E> {
        match self.run(cls, mi, args, depth) {
            Err(E::Bail(m, false)) => {
                let wh = format!("{}.{}", self.maps.real_class(&cls.name).unwrap_or_else(|| cls.name.clone()), cls.methods[mi].name);
                Err(E::Bail(format!("{m} in {wh}"), true))
            }
            r => r,
        }
    }

    fn run(&mut self, cls: &Rc<Class>, mi: usize, args: Vec<V>, depth: usize) -> Result<V, E> {
        if depth > MAX_DEPTH { return bail("too deep"); }
        let method: &Member = &cls.methods[mi];
        let Some(code) = &method.code else { return bail(format!("{} has no code", method.name)) };
        let ins = &code.instructions;
        let pc_index: HashMap<i64, usize> = ins.iter().enumerate().map(|(i, x)| (x.pc as i64, i)).collect();
        let mut locals = args;
        let mut stack: Vec<V> = vec![];
        let mut widths: Vec<u8> = vec![];
        let (mut i, mut steps) = (0usize, 0usize);
        while i < ins.len() {
            steps += 1;
            if steps > MAX_STEPS { return bail("ran too long"); }
            let x = &ins[i];
            let op = x.op;
            if op == "return" { return Ok(V::Undef); }
            if matches!(op, "areturn" | "ireturn" | "freturn" | "lreturn" | "dreturn") { widths.pop(); return Ok(stack.pop().unwrap_or(V::Undef)); }
            if let Some(taken) = branch_taken(op, &mut stack, &mut widths) {
                if taken {
                    match x.branch.and_then(|b| pc_index.get(&b)) { Some(&t) => i = t, None => return bail(format!("branch to nowhere from {op}@{}", x.pc)) }
                } else { i += 1; }
                continue;
            }
            let mut next = Some(i + 1);
            macro_rules! push { ($v:expr) => {{ stack.push($v); widths.push(1); }}; ($v:expr, $w:expr) => {{ stack.push($v); widths.push($w); }}; }
            let get_local = |l: &Vec<V>, n: usize| l.get(n).cloned().unwrap_or(V::Undef);
            match op {
                "nop" => {}
                "aconst_null" => push!(V::Null),
                "iconst_m1" => push!(V::N(-1.0)),
                "iconst_0" | "iconst_1" | "iconst_2" | "iconst_3" | "iconst_4" | "iconst_5" => push!(V::N((op.as_bytes()[7] - b'0') as f64)),
                "lconst_0" | "dconst_0" => push!(V::N(0.0), 2),
                "lconst_1" | "dconst_1" => push!(V::N(1.0), 2),
                "fconst_0" => push!(V::N(0.0)),
                "fconst_1" => push!(V::N(1.0)),
                "fconst_2" => push!(V::N(2.0)),
                "bipush" | "sipush" => push!(V::N(x.value.unwrap_or(0) as f64)),
                "ldc" | "ldc_w" | "ldc2_w" => {
                    let Some(c) = &x.cst else { return bail("bad ldc") };
                    if c.kind == "String" { push!(c.str_value.as_deref().map(|s| V::S(s.into())).unwrap_or(V::Null)); }
                    else if c.kind == "Long" || c.kind == "Double" { push!(V::N(c.num.unwrap_or(0.0)), 2); }
                    else if let Some(n) = c.num { push!(V::N(n)); }
                    else if c.kind == "Utf8" { push!(c.str_value.as_deref().map(|s| V::S(s.into())).unwrap_or(V::Undef)); }
                    else { push!(opaque(c.kind)); }
                }
                "iload" | "fload" | "aload" => push!(get_local(&locals, x.index.unwrap_or(0) as usize)),
                "lload" | "dload" => push!(get_local(&locals, x.index.unwrap_or(0) as usize), 2),
                "istore" | "fstore" | "astore" | "lstore" | "dstore" => {
                    let v = { widths.pop(); stack.pop().unwrap_or(V::Undef) };
                    let n = x.index.unwrap_or(0) as usize;
                    if locals.len() <= n { locals.resize(n + 1, V::Undef); }
                    locals[n] = v;
                }
                _ if short_ls(op).is_some() => {
                    let (t, load, slot) = short_ls(op).unwrap();
                    if load {
                        push!(get_local(&locals, slot), if t == b'l' || t == b'd' { 2 } else { 1 });
                    } else {
                        let v = { widths.pop(); stack.pop().unwrap_or(V::Undef) };
                        if locals.len() <= slot { locals.resize(slot + 1, V::Undef); }
                        locals[slot] = v;
                    }
                }
                _ => {
                    let jump = self.step(x, &mut stack, &mut widths, &mut locals, cls, depth)?;
                    if let Some(t) = jump { next = pc_index.get(&t).copied(); }
                }
            }
            match next { Some(n) => i = n, None => return bail(format!("branch to nowhere from {op}@{}", x.pc)) }
        }
        Ok(V::Undef)
    }

    #[allow(clippy::too_many_arguments)]
    fn step(&mut self, x: &Ins, stack: &mut Vec<V>, widths: &mut Vec<u8>, locals: &mut Vec<V>, cls: &Rc<Class>, depth: usize) -> Result<Option<i64>, E> {
        let op = x.op;
        macro_rules! pop { () => {{ widths.pop(); stack.pop().unwrap_or(V::Undef) }}; }
        macro_rules! push { ($v:expr) => {{ stack.push($v); widths.push(1); }}; ($v:expr, $w:expr) => {{ stack.push($v); widths.push($w); }}; }
        macro_rules! bin { ($f:expr) => {{ let b = pop!().num(); let a = pop!().num(); push!(V::N($f(a, b))); }}; }
        macro_rules! ibin { ($f:expr) => {{ let b = to_i32(pop!().num()); let a = to_i32(pop!().num()); push!(V::N($f(a, b) as f64)); }}; }
        match op {
            "pop" => { pop!(); }
            "pop2" => { if widths.last() == Some(&2) { pop!(); } else { pop!(); pop!(); } }
            "dup" => { let v = pop!(); push!(v.clone()); push!(v); }
            "dup_x1" => { let a = pop!(); let b = pop!(); push!(a.clone()); push!(b); push!(a); }
            "dup2" => {
                if widths.last() == Some(&2) { let v = pop!(); push!(v.clone(), 2); push!(v, 2); }
                else { let a = pop!(); let b = pop!(); push!(b.clone()); push!(a.clone()); push!(b); push!(a); }
            }
            "swap" => { let a = pop!(); let b = pop!(); push!(a); push!(b); }
            "iadd" | "fadd" | "ladd" | "dadd" => bin!(|a: f64, b: f64| a + b),
            "isub" | "fsub" | "lsub" | "dsub" => bin!(|a: f64, b: f64| a - b),
            "imul" | "fmul" | "lmul" | "dmul" => bin!(|a: f64, b: f64| a * b),
            "idiv" => bin!(|a: f64, b: f64| (a / b).trunc()),
            "fdiv" | "ddiv" | "ldiv" => bin!(|a: f64, b: f64| a / b),
            "irem" | "lrem" | "frem" | "drem" => bin!(|a: f64, b: f64| a % b),
            "ineg" | "fneg" | "lneg" | "dneg" => { let a = pop!().num(); push!(V::N(-a)); }
            "ishl" => ibin!(|a: i32, b: i32| a.wrapping_shl(b as u32 & 31)),
            "ishr" => ibin!(|a: i32, b: i32| a.wrapping_shr(b as u32 & 31)),
            "iushr" => { let b = to_i32(pop!().num()); let a = to_i32(pop!().num()); push!(V::N(((a as u32) >> (b as u32 & 31)) as f64)); }
            "iand" => ibin!(|a: i32, b: i32| a & b),
            "ior" => ibin!(|a: i32, b: i32| a | b),
            "ixor" => ibin!(|a: i32, b: i32| a ^ b),
            "iinc" | "wide iinc" => {
                let n = x.index.unwrap_or(0) as usize;
                if locals.len() <= n { locals.resize(n + 1, V::Undef); }
                let cur = locals[n].num();
                let base = if cur != 0.0 && !cur.is_nan() { cur } else { 0.0 };
                locals[n] = V::N(base + x.inc.unwrap_or(0) as f64);
            }
            "i2f" | "i2l" | "i2d" | "l2i" | "l2f" | "l2d" | "f2d" | "f2l" | "d2f" | "d2l" => {}
            "f2i" | "d2i" => { let a = pop!().num(); push!(V::N(a.trunc())); }
            "i2b" => { let a = to_i32(pop!().num()); push!(V::N((a << 24 >> 24) as f64)); }
            "i2s" => { let a = to_i32(pop!().num()); push!(V::N((a << 16 >> 16) as f64)); }
            "i2c" => { let a = to_i32(pop!().num()); push!(V::N((a & 0xffff) as f64)); }
            "lcmp" | "fcmpl" | "fcmpg" | "dcmpl" | "dcmpg" => { let b = pop!().num(); let a = pop!().num(); push!(V::N(if a > b { 1.0 } else if a < b { -1.0 } else { 0.0 })); }
            "arraylength" => {
                let a = pop!();
                if let Some(n) = a.kind(|k| if let K::Array(v) = k { Some(v.len()) } else { None }).flatten() { push!(V::N(n as f64)); }
                else if self.lenient { self.vague(format!("length of {}", describe(&a))); push!(V::N(0.0)); }
                else { return bail(format!("length of a non-array ({})", describe(&a))); }
            }
            "newarray" | "anewarray" => {
                let n = pop!().num();
                if !(n >= 0.0 && n == n.trunc() && n < 1e7) { return fatal("Invalid array length"); }
                push!(obj(K::Array(vec![if op == "newarray" { V::N(0.0) } else { V::Null }; n as usize])));
            }
            "multianewarray" => return bail("multianewarray"),
            "iaload" | "faload" | "aaload" | "baload" | "saload" | "caload" | "laload" | "daload" => {
                let idx = pop!().num();
                let arr = pop!();
                if let Some(v) = arr.kind(|k| if let K::Array(v) = k { Some(if idx >= 0.0 && idx == idx.trunc() { v.get(idx as usize).cloned().unwrap_or(V::Undef) } else { V::Undef }) } else { None }).flatten() { push!(v); }
                else if self.lenient { self.vague(format!("load from {}", describe(&arr))); push!(opaque("array element")); }
                else { return bail(format!("load from a non-array ({})", describe(&arr))); }
            }
            "iastore" | "fastore" | "aastore" | "bastore" | "sastore" | "castore" | "lastore" | "dastore" => {
                let v = pop!();
                let idx = pop!().num();
                let arr = pop!();
                let done = if let V::O(o) = &arr {
                    if let K::Array(a) = &mut o.borrow_mut().k {
                        if idx >= 0.0 && idx == idx.trunc() && idx < 1e7 { let n = idx as usize; if a.len() <= n { a.resize(n + 1, V::Undef); } a[n] = v; }
                        true
                    } else { false }
                } else { false };
                if !done {
                    if self.lenient { self.vague(format!("store to {}", describe(&arr))); } else { return bail(format!("store to a non-array ({})", describe(&arr))); }
                }
            }
            "new" => push!(obj(K::Pending)),
            "checkcast" => {}
            "instanceof" => { pop!(); push!(V::N(1.0)); }
            "getstatic" => {
                let c = x.cst.clone().unwrap_or_default();
                let (owner, name, desc) = (c.owner.unwrap_or_default(), c.name.unwrap_or_default(), c.descriptor.unwrap_or_default());
                if let Some(v) = self.native_static(&owner, &name) { push!(v); return Ok(None); }
                let v = self.static_field(&owner, &name, depth)?;
                let had = self.has_static(&owner, &name);
                if v.is(|k| matches!(k, K::Array(_))) { push!(v); return Ok(None); }
                if desc == format!("[L{owner};") {
                    if let Some(n) = self.enum_size_of(&owner) { let what = self.maps.real_class(&owner).unwrap_or_else(|| owner.clone()); push!(enum_array(n, &what)); return Ok(None); }
                }
                if had { push!(v); } else { push!(opaque(format!("{owner}.{name}"))); }
            }
            "putstatic" => {
                let c = x.cst.clone().unwrap_or_default();
                let v = pop!();
                self.statics.entry(c.owner.unwrap_or_default()).or_default().insert(c.name.unwrap_or_default(), v);
            }
            "getfield" => {
                let o = pop!();
                let name = x.cst.as_ref().and_then(|c| c.name.clone()).unwrap_or_default();
                let got = if let V::O(ob) = &o { ob.borrow().fields.as_ref().map(|f| f.get(&name).cloned().unwrap_or(V::Undef)) } else { None };
                push!(got.unwrap_or_else(|| opaque("field")));
            }
            "putfield" => {
                let v = pop!();
                let o = pop!();
                if let V::O(ob) = &o { ob.borrow_mut().fields.get_or_insert_with(HashMap::new).insert(x.cst.as_ref().and_then(|c| c.name.clone()).unwrap_or_default(), v); }
            }
            "invokestatic" | "invokevirtual" | "invokespecial" | "invokeinterface" => self.invoke(x, stack, widths, depth)?,
            "invokedynamic" => {
                let c = x.cst.clone().unwrap_or_default();
                let n = arg_count(c.descriptor.as_deref().unwrap_or(""));
                let mut captured = vec![];
                for _ in 0..n { captured.insert(0, pop!()); }
                let imp = cls.bootstrap.get(c.bootstrap as usize).and_then(|b| b.args.get(1).cloned().flatten()).and_then(|a| a.r#ref.map(|r| *r));
                push!(obj(K::Lambda { imp, captured }));
            }
            "athrow" => return bail("the method threw"),
            "monitorenter" | "monitorexit" => { pop!(); }
            "tableswitch" | "lookupswitch" => {
                let k = pop!();
                let hit = x.targets.iter().find(|t| matches!(k, V::N(n) if n == t.0 as f64)).map(|t| t.1);
                return Ok(Some(hit.or(x.default).unwrap_or(-1)));
            }
            _ => return bail(format!("unsupported opcode {op}")),
        }
        Ok(None)
    }

    fn native_static(&self, owner: &str, field: &str) -> Option<V> {
        let real = self.maps.real_class(owner)?;
        let f = self.maps.field_name(owner, field)?;
        match (real.as_str(), f.as_str()) {
            ("net.minecraft.client.model.geom.PartPose", "ZERO") => Some(obj(K::Pose(ZERO))),
            ("net.minecraft.client.model.geom.builders.CubeDeformation", "NONE") => Some(obj(K::Deform([0.0; 3]))),
            ("net.minecraft.client.model.geom.builders.MeshTransformer", "IDENTITY") => Some(opaque("identity")),
            _ => None,
        }
    }

    fn invoke(&mut self, x: &Ins, stack: &mut Vec<V>, widths: &mut Vec<u8>, depth: usize) -> Result<(), E> {
        macro_rules! pop { () => {{ widths.pop(); stack.pop().unwrap_or(V::Undef) }}; }
        macro_rules! push { ($v:expr) => {{ stack.push($v); widths.push(1); }}; }
        let c = x.cst.clone().unwrap_or_default();
        let (owner, cname, desc) = (c.owner.clone().unwrap_or_default(), c.name.clone().unwrap_or_default(), c.descriptor.clone().unwrap_or_default());
        let n = arg_count(&desc);
        let mut args = vec![];
        for _ in 0..n { args.insert(0, pop!()); }
        let is_static = x.op == "invokestatic";
        let me = if is_static { V::Null } else { pop!() };
        let real_owner = self.maps.real_class(&owner).unwrap_or_else(|| owner.replace('/', "."));
        let real_name = self.maps.method_name(&owner, &cname, &desc).unwrap_or_else(|| cname.clone());

        if real_name == "<init>" && me.is(|k| matches!(k, K::Pending)) {
            let made = construct(&real_owner, &args);
            for v in stack.iter_mut() { if strict_eq(v, &me) { *v = made.clone(); } }
            return Ok(());
        }
        let lambda = me.kind(|k| if let K::Lambda { imp, captured } = k { Some((imp.clone(), captured.clone())) } else { None }).flatten();
        if let Some((imp, captured)) = lambda {
            if ["apply", "accept", "get", "test", "applyAsInt"].contains(&real_name.as_str()) {
                let Some(imp) = imp else { push!(args.first().cloned().unwrap_or(V::Undef)); return Ok(()) };
                let Some((fc, fm)) = self.find_method(imp.owner.as_deref().unwrap_or(""), imp.name.as_deref().unwrap_or(""), imp.descriptor.as_deref().unwrap_or("")) else {
                    push!(args.first().cloned().unwrap_or(V::Undef)); return Ok(())
                };
                let mut all = captured;
                all.extend(args);
                let r = self.exec(&fc, fm, all, depth + 1)?;
                push!(r);
                return Ok(());
            }
        }
        if let Some(r) = self.native(&real_owner, &real_name, n, &me, &args)? {
            if let Nat::Push(v) = r {
                if let V::O(o) = &v { if matches!(o.borrow().k, K::MapBuilder(_)) && !self.builders.iter().any(|b| Rc::ptr_eq(b, o)) { self.builders.push(o.clone()); } }
                push!(v);
            }
            return Ok(());
        }
        if is_static && desc == format!("()[L{owner};") {
            if let Some(n) = self.enum_size_of(&owner) { push!(enum_array(n, &real_owner)); return Ok(()); }
        }
        if !is_static && real_name == "clone" {
            if let Some(v) = me.kind(|k| if let K::Array(v) = k { Some(v.clone()) } else { None }).flatten() { push!(obj(K::Array(v))); return Ok(()); }
        }
        match jdk_call(&real_owner, &real_name, &args) {
            Some(Some(v)) => { push!(v); return Ok(()); }
            Some(None) => return Ok(()),
            None => {}
        }
        if let Some((fc, fm)) = self.find_method(&owner, &cname, &desc) {
            let mut locals = if is_static { vec![] } else { vec![me] };
            locals.extend(args);
            let r = self.exec(&fc, fm, locals, depth + 1)?;
            if !desc.ends_with(")V") { push!(r); }
            return Ok(());
        }
        if self.lenient {
            if !desc.ends_with(")V") { push!(opaque(format!("{real_owner}.{real_name}"))); }
            return Ok(());
        }
        bail(format!("unmodelled call {real_owner}.{real_name}{desc}"))
    }

    fn enum_size_of(&mut self, owner: &str) -> Option<usize> {
        if let Some(n) = self.enum_size.get(owner) { return *n; }
        let want = format!("L{owner};");
        let n = self.load_class(owner).map(|c| c.fields.iter().filter(|f| f.is_static && f.descriptor == want).count()).filter(|n| *n > 0);
        self.enum_size.insert(owner.into(), n);
        n
    }

    fn find_method(&mut self, owner: &str, name: &str, desc: &str) -> Option<(Rc<Class>, usize)> {
        let mut at = owner.to_string();
        for _ in 0..10 {
            if at.is_empty() { return None; }
            let cls = self.load_class(&at)?;
            if let Some(i) = cls.methods.iter().position(|m| m.name == name && m.descriptor == desc && m.code.is_some()) { return Some((cls, i)); }
            at = cls.super_class.clone().unwrap_or_default();
            if at == "java/lang/Object" { return None; }
        }
        None
    }

    fn native(&mut self, owner: &str, name: &str, n: usize, me: &V, a: &[V]) -> Result<Option<Nat>, E> {
        const P: &str = "net.minecraft.client.model.geom.";
        let arg = |i: usize| a.get(i).cloned().unwrap_or(V::Undef);
        let (cls, b) = if let Some(r) = owner.strip_prefix(P) { if let Some(r2) = r.strip_prefix("builders.") { (r2, true) } else { (r, false) } } else { (owner, false) };
        let push = |v: V| Ok(Some(Nat::Push(v)));
        let mut_obj = |v: &V| -> Result<Obj, E> { if let V::O(o) = v { Ok(o.clone()) } else { fatal(format!("Cannot call a method on {}", describe(v))) } };
        match (b, cls, name, n) {
            (true, "CubeListBuilder", "create", 0) => push(obj(K::Cubes { u: 0.0, v: 0.0, mirror: false, boxes: vec![] })),
            (true, "CubeListBuilder", "texOffs", 2) => {
                let o = mut_obj(me)?;
                if let K::Cubes { u, v, .. } = &mut o.borrow_mut().k { *u = arg(0).num(); *v = arg(1).num(); } else { return fatal("self.texOffs is not a function"); }
                push(me.clone())
            }
            (true, "CubeListBuilder", "mirror", 0 | 1) => {
                let o = mut_obj(me)?;
                let m = if n == 0 { true } else { arg(0).truthy() };
                if let K::Cubes { mirror, .. } = &mut o.borrow_mut().k { *mirror = m; } else { return fatal("self.setMirror is not a function"); }
                push(me.clone())
            }
            (true, "CubeListBuilder", "getCubes", 0) => push(opaque("cubes")),
            (true, "CubeListBuilder", "addBox", 6..=11) => {
                let o = mut_obj(me)?;
                let start = if a.first().map(|v| v.is_str() || matches!(v, V::Null)).unwrap_or(false) { 1 } else { 0 };
                let g = |k: usize| a.get(start + k).map(|v| v.num()).unwrap_or(f64::NAN);
                let rest: Vec<V> = a.iter().skip(start + 6).cloned().collect();
                let mut grow = [0.0; 3];
                for r in &rest { if let Some(d) = r.kind(|k| if let K::Deform(d) = k { Some(*d) } else { None }).flatten() { grow = d; } }
                let mut ob = o.borrow_mut();
                let K::Cubes { u, v, mirror, boxes } = &mut ob.k else { return fatal("self.addBox is not a function") };
                if start == 1 && rest.len() >= 2 && rest[rest.len() - 2].is_num() && rest[rest.len() - 1].is_num() {
                    *u = rest[rest.len() - 2].num(); *v = rest[rest.len() - 1].num();
                }
                let (mut su, mut sv) = (1.0, 1.0);
                if start == 0 && rest.len() == 3 && rest[0].is(|k| matches!(k, K::Deform(_))) {
                    let (x1, x2) = (rest[1].num(), rest[2].num());
                    su = if rest[1].truthy() { x1 } else { 1.0 };
                    sv = if rest[2].truthy() { x2 } else { 1.0 };
                }
                boxes.push(BoxD { x: g(0), y: g(1), z: g(2), w: g(3), h: g(4), d: g(5), u: *u, v: *v, mirror: *mirror, grow, su, sv, face_uv: None });
                drop(ob);
                push(me.clone())
            }
            (true, "MeshDefinition", "getRoot", 0) => {
                if matches!(me, V::Null | V::Undef) { return fatal("Cannot read properties of null"); }
                match me.kind(|k| if let K::Mesh(r) = k { Some(r.clone()) } else { None }).flatten() { Some(r) => push(V::O(r)), None => Ok(Some(Nat::Nothing)) }
            }
            (true, "MeshDefinition", "transformed" | "apply", 1) | (true, "PartDefinition", "transformed", 1) | (true, "LayerDefinition", "apply", 1) => {
                if matches!(me, V::Undef) { Ok(Some(Nat::Nothing)) } else { push(me.clone()) }
            }
            (true, "PartDefinition", "addOrReplaceChild", 2 | 3) => {
                let o = mut_obj(me)?;
                let key = arg(0);
                let src = arg(1);
                let child: Obj = match &src {
                    V::O(p) if matches!(p.borrow().k, K::Part(_)) => p.clone(),
                    _ => {
                        let cubes = match &src {
                            V::Undef | V::Null => vec![],
                            V::O(c) => match &c.borrow().k { K::Cubes { boxes, .. } => boxes.clone(), _ => return fatal("cubes.boxes is undefined") },
                            _ => return fatal("cubes.boxes is undefined"),
                        };
                        let pose = arg(2);
                        new_part(cubes, if pose.truthy() { pose } else { obj(K::Pose(ZERO)) })
                    }
                };
                let mut ob = o.borrow_mut();
                let K::Part(p) = &mut ob.k else { return fatal("self.addOrReplaceChild is not a function") };
                match p.children.iter().position(|c| same_key(&c.0, &key)) { Some(i) => p.children[i].1 = child.clone(), None => p.children.push((key, child.clone())) }
                drop(ob);
                push(V::O(child))
            }
            (true, "PartDefinition", "getChild", 1) => {
                let o = mut_obj(me)?;
                let key = arg(0);
                let lenient = self.lenient;
                let mut ob = o.borrow_mut();
                let K::Part(p) = &mut ob.k else { return fatal("self.getChild is not a function") };
                if let Some(c) = p.children.iter().find(|c| same_key(&c.0, &key)) { return push(V::O(c.1.clone())); }
                if !lenient { return bail(format!("no child \"{}\"", key.js())); }
                let made = new_part(vec![], obj(K::Pose(ZERO)));
                p.children.push((key, made.clone()));
                drop(ob);
                push(V::O(made))
            }
            (true, "PartDefinition", "clearChild", 1) => {
                let o = mut_obj(me)?;
                let key = arg(0);
                let mut ob = o.borrow_mut();
                let K::Part(p) = &mut ob.k else { return fatal("self.clearChild is not a function") };
                let pose = p.children.iter().find(|c| same_key(&c.0, &key)).map(|c| match &c.1.borrow().k { K::Part(q) => q.pose.clone(), _ => V::Undef }).unwrap_or(V::Undef);
                let made = new_part(vec![], if pose.truthy() { pose } else { obj(K::Pose(ZERO)) });
                match p.children.iter().position(|c| same_key(&c.0, &key)) { Some(i) => p.children[i].1 = made.clone(), None => p.children.push((key, made.clone())) }
                drop(ob);
                push(V::O(made))
            }
            (true, "PartDefinition", "clearRecursively", 0) => {
                let o = mut_obj(me)?;
                fn clear(o: &Obj) { if let K::Part(p) = &mut o.borrow_mut().k { p.cubes.clear(); for c in &p.children { clear(&c.1); } } }
                if !matches!(o.borrow().k, K::Part(_)) { return fatal("self.clearRecursively is not a function"); }
                clear(&o);
                push(me.clone())
            }
            (true, "PartDefinition", "retainPartsAndChildren" | "retainExactParts", 1) => push(obj(K::Void)),
            (true, "LayerDefinition", "create", 3) => push(obj(K::Layer { mesh: arg(0), tw: arg(1), th: arg(2) })),
            (true, "MeshTransformer", "scaling", 1) => push(opaque("scaling")),
            (false, "PartPose", "offset", 3) => push(obj(K::Pose(pose_args(&[arg(0), arg(1), arg(2)])))),
            (false, "PartPose", "rotation", 3) => push(obj(K::Pose(pose_args(&[V::N(0.0), V::N(0.0), V::N(0.0), arg(0), arg(1), arg(2)])))),
            (false, "PartPose", "offsetAndRotation", 6) => push(obj(K::Pose(pose_args(&a[..6.min(a.len())])))),
            (false, "PartPose", "translated", 3) => { let p = pose_of(me); push(obj(K::Pose(Pose { x: p.x + arg(0).num(), y: p.y + arg(1).num(), z: p.z + arg(2).num(), ..p }))) }
            (false, "PartPose", "withScale", 1) => { let p = pose_of(me); let s = arg(0).num(); push(obj(K::Pose(Pose { sx: s, sy: s, sz: s, ..p }))) }
            (false, "PartPose", "scaled", 1) => { let p = pose_of(me); let s = arg(0).num(); push(obj(K::Pose(Pose { sx: p.sx * s, sy: p.sy * s, sz: p.sz * s, ..p }))) }
            (false, "PartPose", "scaled", 3) => { let p = pose_of(me); push(obj(K::Pose(Pose { sx: p.sx * arg(0).num(), sy: p.sy * arg(1).num(), sz: p.sz * arg(2).num(), ..p }))) }
            (true, "CubeDeformation", "extend", 1 | 3) => {
                let Some(d) = me.kind(|k| if let K::Deform(d) = k { Some(*d) } else { None }).flatten() else { return fatal("self.extend is not a function") };
                if n == 1 { let e = arg(0).num(); push(obj(K::Deform([d[0] + e, d[1] + e, d[2] + e]))) }
                else { push(obj(K::Deform([d[0] + arg(0).num(), d[1] + arg(1).num(), d[2] + arg(2).num()]))) }
            }
            _ if owner == "net.minecraft.util.RandomSource" && n == 1 && (name == "create" || name == "createThreadLocalInstance") => {
                let seed = arg(0).num();
                if !seed.is_finite() { return Ok(None); }
                push(obj(K::Random((seed as i64 as u64 ^ 0x5DEECE66D) & ((1u64 << 48) - 1))))
            }
            _ if (name == "nextInt" && n == 1 || name == "nextFloat" && n == 0) && me.is(|k| matches!(k, K::Random(_))) => {
                let V::O(o) = me else { return Ok(None) };
                let mut ob = o.borrow_mut();
                let K::Random(seed) = &mut ob.k else { return Ok(None) };
                let mut next = |bits: u32| -> i32 { *seed = (seed.wrapping_mul(0x5DEECE66D).wrapping_add(0xB)) & ((1u64 << 48) - 1); (*seed >> (48 - bits)) as i64 as i32 };
                if name == "nextFloat" { let v = next(24) as f64 / (1u64 << 24) as f64; return push(V::N(v)); }
                let bound = arg(0).num() as i64 as i32;
                if bound <= 0 { return Ok(None); }
                if bound & bound.wrapping_neg() == bound { let v = ((bound as i64 * next(31) as i64) >> 31) as i32; return push(V::N(v as f64)); }
                loop {
                    let bits = next(31);
                    let val = bits % bound;
                    if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 { return push(V::N(val as f64)); }
                }
            }
            (false, "ModelLayers", "register", 1) => push(loc(arg(0), V::Undef)),
            (false, "ModelLayers", "register" | "createLocation", 2) => push(loc(arg(0), arg(1))),
            (false, "ModelLayers", "registerArmorSet", 1) => push(opaque(format!("armor:{}", arg(0).js()))),
            (false, "ModelLayerLocation", "<init>", 2) => push(loc(arg(0), arg(1))),
            _ => {
                let builder_cls = owner == "com.google.common.collect.ImmutableMap" || owner == "com.google.common.collect.ImmutableMap$Builder";
                if builder_cls && ((name == "builder" && n == 0) || (name == "builderWithExpectedSize" && n == 1)) { return push(obj(K::MapBuilder(vec![]))); }
                if owner == "net.minecraft.client.renderer.entity.ArmorModelSet" && name == "map" && n == 1 { return push(opaque("armorset")); }
                if owner == "com.google.common.collect.ImmutableMap$Builder" && name == "put" && n == 2 {
                    let o = mut_obj(me)?;
                    if let K::MapBuilder(e) = &mut o.borrow_mut().k { e.push((arg(0), arg(1))); } else { return fatal("self.put is not a function"); }
                    return push(me.clone());
                }
                if owner == "com.google.common.collect.ImmutableMap$Builder" && n == 0 && ["build", "buildOrThrow", "buildKeepingLast"].contains(&name) {
                    let Some(e) = me.kind(|k| if let K::MapBuilder(e) = k { Some(e.clone()) } else { None }).flatten() else { return fatal("self.build is not a function") };
                    return push(obj(K::Map(e)));
                }
                if owner == "java.util.Map" && name == "put" && n == 2 {
                    if let V::O(o) = me { if let K::MapBuilder(e) = &mut o.borrow_mut().k { e.push((arg(0), arg(1))); return push(me.clone()); } }
                    return push(opaque("map"));
                }
                Ok(None)
            }
        }
    }
}

/// `iload_2`, `astore_0` and the like: (type letter, is a load, slot).
fn short_ls(op: &str) -> Option<(u8, bool, usize)> {
    let b = op.as_bytes();
    if b.len() < 7 || !b"ilfda".contains(&b[0]) || b[b.len() - 2] != b'_' || !b[b.len() - 1].is_ascii_digit() { return None; }
    let mid = &op[1..op.len() - 2];
    let load = match mid { "load" => true, "store" => false, _ => return None };
    Some((b[0], load, (b[b.len() - 1] - b'0') as usize))
}

fn loc(model: V, layer: V) -> V { let layer = if layer.truthy() { layer } else { V::S("main".into()) }; obj(K::Loc { model, layer }) }

fn construct(owner: &str, a: &[V]) -> V {
    match owner {
        "net.minecraft.client.model.geom.builders.MeshDefinition" => {
            let root = match a.first() { Some(V::O(o)) if matches!(o.borrow().k, K::Part(_)) => o.clone(), _ => new_part(vec![], obj(K::Pose(ZERO))) };
            obj(K::Mesh(root))
        }
        "net.minecraft.client.model.geom.builders.CubeListBuilder" => obj(K::Cubes { u: 0.0, v: 0.0, mirror: false, boxes: vec![] }),
        "net.minecraft.client.model.geom.builders.CubeDeformation" => {
            let g = |i: usize| match a.get(i) { None | Some(V::Undef) => 0.0, Some(v) => v.num() };
            if a.len() == 1 { obj(K::Deform([g(0), g(0), g(0)])) } else { obj(K::Deform([g(0), g(1), g(2)])) }
        }
        "net.minecraft.client.model.geom.PartPose" => obj(K::Pose(pose_args(a))),
        o => opaque(o),
    }
}

fn enum_array(n: usize, what: &str) -> V { obj(K::Array((0..n).map(|_| opaque(format!("{what} constant"))).collect())) }

/// java.lang.Math and Mth, and a few calls that are known to mean nothing.
/// Some(None) is "handled, nothing to push".
fn jdk_call(owner: &str, name: &str, a: &[V]) -> Option<Option<V>> {
    let x = a.first().map(|v| v.num()).unwrap_or(f64::NAN);
    if owner == "java.lang.Math" || owner == "net.minecraft.util.Mth" {
        let r = match name { "sin" => Some(x.sin()), "cos" => Some(x.cos()), "sqrt" => Some(x.sqrt()), "abs" => Some(x.abs()), "floor" => Some(x.floor()), "ceil" => Some(x.ceil()), _ => None };
        if let Some(r) = r { return Some(Some(V::N(r))); }
    }
    if owner == "java.lang.String" && name == "valueOf" { return Some(Some(V::S(a.first().cloned().unwrap_or(V::Undef).js().into()))); }
    if owner == "java.lang.StringBuilder" { return Some(None); }
    if owner == "java.util.Set" && name == "of" { return Some(Some(opaque("set"))); }
    if owner == "java.lang.Object" && name == "<init>" { return Some(None); }
    None
}

/// Whether a jump is taken: None when `op` is not a jump at all.
fn branch_taken(op: &str, stack: &mut Vec<V>, widths: &mut Vec<u8>) -> Option<bool> {
    let mut pop = || { widths.pop(); stack.pop().unwrap_or(V::Undef) };
    Some(match op {
        "goto" | "goto_w" => true,
        "ifnull" => matches!(pop(), V::Null),
        "ifnonnull" => !matches!(pop(), V::Null),
        "if_icmpeq" | "if_acmpeq" | "if_icmpne" | "if_acmpne" | "if_icmplt" | "if_icmpge" | "if_icmpgt" | "if_icmple" => {
            let b = pop();
            let a = pop();
            match &op[op.find("cmp").unwrap() + 3..] {
                "eq" => strict_eq(&a, &b), "ne" => !strict_eq(&a, &b),
                "lt" => a.num() < b.num(), "ge" => a.num() >= b.num(), "gt" => a.num() > b.num(), _ => a.num() <= b.num(),
            }
        }
        "ifeq" | "ifne" | "iflt" | "ifge" | "ifgt" | "ifle" => {
            let a = pop();
            let zero = matches!(a, V::N(n) if n == 0.0);
            match &op[2..] { "eq" => zero, "ne" => !zero, "lt" => a.num() < 0.0, "ge" => a.num() >= 0.0, "gt" => a.num() > 0.0, _ => a.num() <= 0.0 }
        }
        _ => return None,
    })
}

// ── From a part tree to something that can be drawn ─────────────────────────
type FaceUv = Vec<(&'static str, [f64; 4])>;
fn box_uv(b: &BoxD) -> FaceUv {
    if let Some(f) = &b.face_uv { return f.clone(); }
    let (u, v, w, h, d) = (b.u, b.v, b.w, b.h, b.d);
    let (su, sv) = (if b.su != 0.0 && !b.su.is_nan() { b.su } else { 1.0 }, if b.sv != 0.0 && !b.sv.is_nan() { b.sv } else { 1.0 });
    let uu = |n: f64| n / su;
    let vv = |n: f64| n / sv;
    vec![
        ("up", [uu(u + d), vv(v), uu(u + d + w), vv(v + d)]),
        ("down", [uu(u + d + w), vv(v + d), uu(u + d + w + w), vv(v)]),
        ("west", [uu(u), vv(v + d), uu(u + d), vv(v + d + h)]),
        ("north", [uu(u + d), vv(v + d), uu(u + d + w), vv(v + d + h)]),
        ("east", [uu(u + d + w), vv(v + d), uu(u + d + w + d), vv(v + d + h)]),
        ("south", [uu(u + d + w + d), vv(v + d), uu(u + d + w + d + w), vv(v + d + h)]),
    ]
}
fn box_fits(b: &BoxD, tw: f64, th: f64) -> bool {
    if b.face_uv.is_some() { return true; }
    let (su, sv) = (if b.su != 0.0 && !b.su.is_nan() { b.su } else { 1.0 }, if b.sv != 0.0 && !b.sv.is_nan() { b.sv } else { 1.0 });
    let right = (b.u + 2.0 * (b.w + b.d)) / su;
    let bottom = (b.v + b.h + b.d) / sv;
    const EPS: f64 = 0.01;
    b.u / su >= -EPS && b.v / sv >= -EPS && right <= tw + EPS && bottom <= th + EPS
}

/// A few mobs are never seen at rest: the zombie family hold their arms out.
pub fn pose_for(name: &str) -> Option<Vec<(&'static str, f64)>> {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::Regex::new(r"^(zombie|husk|drowned|frostbite|parched|giant|zombie_villager)(_baby|_no_hat|_baby_no_hat)?(/|$)").unwrap());
    re.is_match(name).then(|| vec![("right_arm", -PI / 2.0), ("left_arm", -PI / 2.0)])
}

fn num_or(v: &V, d: f64) -> f64 { if v.truthy() { v.num() } else { d } }
fn jf(n: f64) -> Value { serde_json::Number::from_f64(n).map(Value::Number).unwrap_or(Value::Null) }

fn flatten_layer(layer: &V, poses: Option<Vec<(&'static str, f64)>>) -> Option<Value> {
    let (mesh, tw, th) = layer.kind(|k| if let K::Layer { mesh, tw, th } = k { Some((mesh.clone(), tw.clone(), th.clone())) } else { None }).flatten()?;
    let root = mesh.kind(|k| if let K::Mesh(r) = k { Some(r.clone()) } else { None }).flatten()?;
    Some(flatten(&root, num_or(&tw, 64.0), num_or(&th, 32.0), poses))
}

struct El { from: [f64; 3], to: [f64; 3], faces: Map<String, Value>, m: M4, part: String, fits: bool }

pub fn flatten(root: &Obj, tw: f64, th: f64, poses: Option<Vec<(&'static str, f64)>>) -> Value {
    let mut els: Vec<El> = vec![];
    fn walk(part: &Obj, parent: &M4, name: Option<&str>, path: &str, tw: f64, th: f64, poses: &Option<Vec<(&'static str, f64)>>, els: &mut Vec<El>) {
        let o = part.borrow();
        let K::Part(p) = &o.k else { return };
        let pose = p.pose.kind(|k| if let K::Pose(p) = k { Some(*p) } else { None }).flatten().unwrap_or(ZERO);
        let extra = poses.as_ref().and_then(|ps| name.and_then(|n| ps.iter().find(|x| x.0 == n).map(|x| x.1))).unwrap_or(0.0);
        let mut m = mmul(parent, &mtrans(pose.x, pose.y, pose.z));
        let (zr, yr, xr) = (pose.zr, pose.yr, pose.xr + extra);
        if zr != 0.0 && !zr.is_nan() { m = mmul(&m, &mrotz(zr)); }
        if yr != 0.0 && !yr.is_nan() { m = mmul(&m, &mroty(yr)); }
        if xr != 0.0 && !xr.is_nan() { m = mmul(&m, &mrotx(xr)); }
        if pose.sx != 1.0 || pose.sy != 1.0 || pose.sz != 1.0 { m = mmul(&m, &mscale(pose.sx, pose.sy, pose.sz)); }
        for b in &p.cubes {
            let g = b.grow;
            let uv = box_uv(b);
            let mut faces: Map<String, Value> = Map::new();
            for dir in ["up", "down", "north", "south", "east", "west"] {
                let Some(&(_, [mut u0, mut v0, mut u1, mut v1])) = uv.iter().find(|x| x.0 == dir) else { continue };
                if matches!(dir, "north" | "south" | "east" | "west") { std::mem::swap(&mut u0, &mut u1); std::mem::swap(&mut v0, &mut v1); }
                let slot = match dir { "up" => "down", "down" => "up", d => d };
                faces.insert(slot.into(), json!({ "texture": "#0", "uv": [jf(u0 / tw * 16.0), jf(v0 / th * 16.0), jf(u1 / tw * 16.0), jf(v1 / th * 16.0)] }));
            }
            if b.mirror {
                for dir in ["up", "down", "north", "south"] {
                    if let Some(f) = faces.get_mut(dir) { let uv = f["uv"].as_array_mut().unwrap(); uv.swap(0, 2); }
                }
                let (w, e) = (faces.remove("west"), faces.remove("east"));
                if let Some(e) = e { faces.insert("west".into(), e); }
                if let Some(w) = w { faces.insert("east".into(), w); }
            }
            els.push(El { from: [b.x - g[0], b.y - g[1], b.z - g[2]], to: [b.x + b.w + g[0], b.y + b.h + g[1], b.z + b.d + g[2]], faces, m, part: if !path.is_empty() { path.into() } else { name.unwrap_or("").into() }, fits: box_fits(b, tw, th) });
        }
        for (key, child) in &p.children {
            let cn = key.js();
            let np = if path.is_empty() { cn.clone() } else { format!("{path}/{cn}") };
            walk(child, &m, Some(&cn), &np, tw, th, poses, els);
        }
    }
    walk(root, &IDENT, None, "", tw, th, &poses, &mut els);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for el in &els {
        for cx in [el.from[0], el.to[0]] { for cy in [el.from[1], el.to[1]] { for cz in [el.from[2], el.to[2]] {
            let p = apply(&el.m, [cx, cy, cz]);
            for i in 0..3 { lo[i] = lo[i].min(p[i]); hi[i] = hi[i].max(p[i]); }
        } } }
    }
    const EPS: f64 = 0.01;
    let block_space = !els.is_empty() && lo.iter().all(|v| *v >= -EPS) && hi[0] <= 16.0 + EPS && hi[2] <= 16.0 + EPS;
    let root_turn = mrotz(PI);
    let elements: Vec<Value> = els.into_iter().map(|el| {
        let m = if block_space { el.m } else { mmul(&root_turn, &el.m) };
        json!({ "from": el.from.iter().map(|v| jf(*v)).collect::<Vec<_>>(), "to": el.to.iter().map(|v| jf(*v)).collect::<Vec<_>>(), "faces": el.faces,
            "transform": m.iter().map(|v| jf(*v)).collect::<Vec<_>>(), "part": el.part, "fits": el.fits })
    }).collect();
    json!({ "elements": elements, "texWidth": jf(tw), "texHeight": jf(th), "blockSpace": block_space })
}

// ── The mobs mods add ───────────────────────────────────────────────────────
fn jnum(v: &Value) -> f64 {
    match v { Value::Number(n) => n.as_f64().unwrap_or(f64::NAN), Value::Null => 0.0, Value::Bool(b) => *b as i32 as f64,
        Value::String(s) => { let t = s.trim(); if t.is_empty() { 0.0 } else { t.parse().unwrap_or(f64::NAN) } }
        Value::Array(a) if a.is_empty() => 0.0, Value::Array(a) if a.len() == 1 => jnum(&a[0]), _ => f64::NAN }
}
fn or_d(n: f64, d: f64) -> f64 { if n == 0.0 || n.is_nan() { d } else { n } }
fn v3(a: &Value, d: f64) -> [f64; 3] { match a.as_array() { Some(a) => [or_d(jnum(a.first().unwrap_or(&Value::Null)), d), or_d(jnum(a.get(1).unwrap_or(&Value::Null)), d), or_d(jnum(a.get(2).unwrap_or(&Value::Null)), d)], None => [d; 3] } }
fn rad(deg: f64) -> f64 { or_d(deg, 0.0) * PI / 180.0 }
fn jtruthy(v: &Value) -> bool { match v { Value::Null => false, Value::Bool(b) => *b, Value::Number(n) => n.as_f64().map(|f| f != 0.0 && !f.is_nan()).unwrap_or(true), Value::String(s) => !s.is_empty(), _ => true } }
fn nullish<'a>(a: &'a Value, b: &'a Value) -> &'a Value { if a.is_null() { b } else { a } }

struct Geo { id: String, tw: Value, th: Value, bones: Vec<Value> }
fn geometries(j: &Value) -> Vec<Geo> {
    let mut out = vec![];
    if let Some(gs) = j["minecraft:geometry"].as_array() {
        for g in gs {
            let d = &g["description"];
            out.push(Geo { id: d["identifier"].as_str().unwrap_or("").into(), tw: d["texture_width"].clone(), th: d["texture_height"].clone(), bones: g["bones"].as_array().cloned().unwrap_or_default() });
        }
    } else if let Some(o) = j.as_object() {
        for (k, g) in o {
            if !k.starts_with("geometry.") || !g.is_object() { continue; }
            out.push(Geo { id: k.split(':').next().unwrap_or("").into(), tw: g["texturewidth"].clone(), th: g["textureheight"].clone(), bones: g["bones"].as_array().cloned().unwrap_or_default() });
        }
    }
    out
}

fn geo_to_layer(geo: &Geo) -> Value {
    let (tw, th) = (or_d(jnum(&geo.tw), 64.0), or_d(jnum(&geo.th), 64.0));
    let root = new_part(vec![], obj(K::Pose(ZERO)));
    let bones: Vec<&Value> = geo.bones.iter().filter(|b| jtruthy(&b["name"])).collect();
    let mut kids: Vec<(String, Vec<&Value>)> = vec![];
    for b in &bones {
        let p = if jtruthy(&b["parent"]) { crate::model_assets::st(&b["parent"]) } else { String::new() };
        match kids.iter_mut().find(|k| k.0 == p) { Some(k) => k.1.push(b), None => kids.push((p, vec![b])) }
    }
    let names: HashSet<String> = bones.iter().map(|b| crate::model_assets::st(&b["name"])).collect();
    let to_java = |p: [f64; 3]| [p[0], 24.0 - p[1], p[2]];
    let box_for = |cube: &Value, bone: &Value, rf: [f64; 3]| -> BoxD {
        let (o, s) = (v3(&cube["origin"], 0.0), v3(&cube["size"], 0.0));
        let inf = or_d(jnum(nullish(&cube["inflate"], &bone["inflate"])), 0.0);
        let min = [o[0], 24.0 - (o[1] + s[1]), o[2]];
        let mut b = BoxD { x: min[0] - rf[0], y: min[1] - rf[1], z: min[2] - rf[2], w: s[0], h: s[1], d: s[2], u: 0.0, v: 0.0,
            mirror: jtruthy(nullish(&cube["mirror"], &bone["mirror"])), grow: [inf; 3], su: 1.0, sv: 1.0, face_uv: None };
        if let Some(uv) = cube["uv"].as_array() { b.u = or_d(jnum(uv.first().unwrap_or(&Value::Null)), 0.0); b.v = or_d(jnum(uv.get(1).unwrap_or(&Value::Null)), 0.0); }
        else if cube["uv"].is_object() {
            let mut f: FaceUv = vec![];
            for dir in ["north", "south", "east", "west", "up", "down"] {
                let fc = &cube["uv"][dir];
                let Some(uv) = fc["uv"].as_array() else { continue };
                let (u, v) = (jnum(uv.first().unwrap_or(&Value::Null)), jnum(uv.get(1).unwrap_or(&Value::Null)));
                let (w, h) = match fc["uv_size"].as_array() {
                    Some(sz) => (jnum(sz.first().unwrap_or(&Value::Null)), jnum(sz.get(1).unwrap_or(&Value::Null))),
                    None => if dir == "up" || dir == "down" { (s[0], s[2]) } else if dir == "east" || dir == "west" { (s[2], s[1]) } else { (s[0], s[1]) },
                };
                let slot = match dir { "east" => "west", "west" => "east", d => d };
                f.push((slot, [u, v, u + w, v + h]));
            }
            b.face_uv = Some(f);
            b.mirror = false;
        }
        b
    };
    fn build(bone: &Value, parent: &Obj, pref: [f64; 3], kids: &[(String, Vec<&Value>)], to_java: &dyn Fn([f64; 3]) -> [f64; 3], box_for: &dyn Fn(&Value, &Value, [f64; 3]) -> BoxD) {
        let pj = to_java(v3(&bone["pivot"], 0.0));
        let r = v3(&bone["rotation"], 0.0);
        let name = crate::model_assets::st(&bone["name"]);
        let part = new_part(vec![], obj(K::Pose(Pose { x: pj[0] - pref[0], y: pj[1] - pref[1], z: pj[2] - pref[2], xr: rad(r[0]), yr: rad(r[1]), zr: rad(r[2]), ..ZERO })));
        if let K::Part(p) = &mut parent.borrow_mut().k { let key = V::S(name.as_str().into()); match p.children.iter().position(|c| same_key(&c.0, &key)) { Some(i) => p.children[i].1 = part.clone(), None => p.children.push((key, part.clone())) } }
        for cube in bone["cubes"].as_array().into_iter().flatten() {
            if !cube.is_object() || !cube["size"].is_array() { continue; }
            let cr = v3(&cube["rotation"], 0.0);
            if cr[0] != 0.0 || cr[1] != 0.0 || cr[2] != 0.0 {
                let cp = to_java(if jtruthy(&cube["pivot"]) { v3(&cube["pivot"], 0.0) } else { v3(&bone["pivot"], 0.0) });
                let sub = new_part(vec![box_for(cube, bone, cp)], obj(K::Pose(Pose { x: cp[0] - pj[0], y: cp[1] - pj[1], z: cp[2] - pj[2], xr: rad(cr[0]), yr: rad(cr[1]), zr: rad(cr[2]), ..ZERO })));
                if let K::Part(p) = &mut part.borrow_mut().k { let k = format!("{name}~{}", p.children.len()); p.children.push((V::S(k.into()), sub)); }
            } else {
                let bx = box_for(cube, bone, pj);
                if let K::Part(p) = &mut part.borrow_mut().k { p.cubes.push(bx); }
            }
        }
        if let Some((_, ks)) = kids.iter().find(|k| k.0 == name) { for c in ks { build(c, &part, pj, kids, to_java, box_for); } }
    }
    for b in &bones {
        let p = crate::model_assets::st(&b["parent"]);
        if !jtruthy(&b["parent"]) || !names.contains(&p) { build(b, &root, [0.0; 3], &kids, &to_java, &box_for); }
    }
    flatten(&root, tw, th, None)
}

fn words(s: &str) -> Vec<String> { s.to_lowercase().split(|c: char| !c.is_ascii_lowercase() && !c.is_ascii_digit()).filter(|w| !w.is_empty()).map(String::from).collect() }

/// The likeliest textures for a layer called `name`, best first, as (path, score).
pub fn texture_candidates(pngs: &[String], ns: &str, name: &str, hint_dir: &str) -> Vec<(String, i64)> {
    let prefix = format!("assets/{ns}/textures/");
    let stem = name.to_lowercase();
    let squashed = stem.replace('_', "");
    let want: HashSet<String> = words(&stem).into_iter().collect();
    let base_re = regex::Regex::new(r"^(texture|skin|default|normal|base)$").unwrap();
    let ent_re = regex::Regex::new(r"(^|/)entity/").unwrap();
    let glow_re = regex::Regex::new(r"(_glow\w*|_emissive|_eyes|_overlay|_layer|_highlight)$").unwrap();
    let mut scored: Vec<(String, i64)> = vec![];
    for p in pngs {
        let Some(rel) = p.strip_prefix(&prefix) else { continue };
        let file_full = &rel[rel.rfind('/').map(|i| i + 1).unwrap_or(0)..];
        let file = file_full.strip_suffix(".png").unwrap_or(file_full).to_lowercase();
        let dir = rel.rfind('/').map(|i| &rel[..i]).unwrap_or("");
        let mut score: i64 = 0;
        if file == stem { score = 100; }
        else if file.replace('_', "") == squashed { score = 95; }
        else if dir.rsplit('/').next() == Some(stem.as_str()) && base_re.is_match(&file) { score = 85; }
        else {
            let fw = words(&file);
            let shared = fw.iter().filter(|w| want.contains(*w)).count() as i64;
            if shared > 0 && shared as usize == want.len() { score = 70 - (fw.len() as i64 - shared) * 5; }
            else if shared > 0 { score = 30 + shared * 5; }
        }
        if score == 0 { continue; }
        if ent_re.is_match(rel) || rel.starts_with("entity") { score += 10; }
        if !hint_dir.is_empty() && dir == hint_dir { score += 8; }
        if glow_re.is_match(&file) { score -= 40; }
        scored.push((p.clone(), score));
    }
    let mut out: Vec<(String, i64)> = scored.into_iter().filter(|x| x.1 >= 60).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1));
    out
}

fn snake(s: &str) -> String {
    let a = regex::Regex::new(r"([a-z0-9])([A-Z])").unwrap().replace_all(s, "${1}_${2}").into_owned();
    regex::Regex::new(r"([A-Z])([A-Z][a-z])").unwrap().replace_all(&a, "${1}_${2}").to_lowercase()
}
fn java_layer_name(class_name: &str, method: &str) -> String {
    let simple0 = class_name.rsplit('/').next().unwrap_or(class_name);
    let simple = simple0.split('$').next().unwrap_or(simple0);
    let trimmed = regex::Regex::new(r"(Entity)?Model$").unwrap().replace(simple, "").into_owned();
    let mut base = snake(if trimmed.is_empty() { simple } else { &trimmed });
    let m1 = regex::Regex::new(r"^(create|get)").unwrap().replace(method, "").into_owned();
    let m = regex::Regex::new(r"(Body)?(Layer|Model|ModelData|TexturedModelData|Mesh)$").unwrap().replace(&m1, "").into_owned();
    if !m.is_empty() && !["body", "textured"].contains(&m.to_lowercase().as_str()) { base += &format!("_{}", snake(&m)); }
    base
}
fn jar_namespace(names: &[String]) -> Option<String> {
    let re = regex::Regex::new(r"^assets/([a-z0-9_.-]+)/textures/(entity|entities|mob)/").unwrap();
    let mut all: Vec<(String, usize)> = vec![];
    for n in names { if let Some(m) = re.captures(n) { match all.iter_mut().find(|x| x.0 == m[1]) { Some(x) => x.1 += 1, None => all.push((m[1].into(), 1)) } } }
    let mut best: Vec<&(String, usize)> = all.iter().filter(|x| x.0 != "minecraft").collect();
    best.sort_by(|a, b| b.1.cmp(&a.1));
    if let Some(b) = best.first() { return Some(b.0.clone()); }
    let re2 = regex::Regex::new(r"^assets/([a-z0-9_.-]+)/").unwrap();
    names.iter().filter_map(|n| re2.captures(n).map(|m| m[1].to_string())).find(|n| n != "minecraft")
}

/// Every mob the given mod sources add, keyed "<ns>:<name>".
pub fn mod_entity_layers(sources: &[Arc<Source>], client_jar: Option<&Arc<Source>>, log: &dyn Fn(&str)) -> Vec<(String, Value)> {
    let geo_re = regex::Regex::new(r"^assets/([a-z0-9_.-]+)/(?:geo|geckolib/models)/(.+)\.geo\.json$").unwrap();
    let not_mob = regex::RegexBuilder::new(r"(^|/)(items?|blocks?|armou?r|armor|equipment|gui)/").case_insensitive(true).build().unwrap();
    let entity_tex = regex::Regex::new(r"^assets/[a-z0-9_.-]+/textures/(entity|entities|mob|mobs)/").unwrap();
    let entity_dir = regex::Regex::new(r"(^|/)entit(y|ies)(/|$)").unwrap();
    let mut out: Vec<(String, Value)> = vec![];
    let has = |out: &Vec<(String, Value)>, k: &str| out.iter().any(|x| x.0 == k);
    let mods: Vec<&Arc<Source>> = sources.iter().filter(|s| s.kind == "mod").collect();
    let pngs_of = |names: &[String]| -> Vec<String> { names.iter().filter(|n| n.ends_with(".png") && n.starts_with("assets/")).cloned().collect() };
    for s in &mods {
        let names = s.list();
        let pngs = pngs_of(&names);
        for n in names.iter() {
            let Some(m) = geo_re.captures(n) else { continue };
            if not_mob.is_match(&m[2]) { continue; }
            let ns = m[1].to_string();
            let file = m[2].rsplit('/').next().unwrap_or(&m[2]).to_string();
            let Some(j) = s.get_blocking(n).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
            let geos = geometries(&j);
            for g in &geos {
                let gname = if geos.len() > 1 { let id = g.id.strip_prefix("geometry.").unwrap_or(&g.id); if id.is_empty() { file.clone() } else { id.to_string() } } else { file.clone() };
                let key = format!("{ns}:{gname}");
                if has(&out, &key) { continue; }
                let sub = m[2].rfind('/').map(|i| m[2][..i].to_string()).unwrap_or_default();
                let hint = if sub.is_empty() { "entity".to_string() } else { format!("entity/{}", sub.strip_prefix("entity/").or(sub.strip_prefix("entity")).unwrap_or(&sub)).trim_end_matches('/').to_string() };
                let textures = texture_candidates(&pngs, &ns, &gname, &hint);
                let is_mob = entity_dir.is_match(&sub) || textures.first().map(|t| entity_tex.is_match(&t.0)).unwrap_or(false);
                if !is_mob || textures.is_empty() { continue; }
                let mut l = geo_to_layer(g);
                if l["elements"].as_array().map(|a| a.is_empty()).unwrap_or(true) { continue; }
                l["ns"] = json!(ns); l["name"] = json!(gname); l["from"] = json!(s.label);
                l["textures"] = json!(textures.iter().map(|t| json!({ "path": t.0, "score": t.1 })).collect::<Vec<_>>());
                out.push((key, l));
            }
        }
    }
    let client_names: Vec<String> = client_jar.map(|c| (*c.list()).clone()).unwrap_or_default();
    if client_names.iter().any(|n| n.starts_with("net/minecraft/client/model/")) {
        let maps = Arc::new(crate::mc_mappings::identity(&client_names));
        let model_re = regex::RegexBuilder::new("model").case_insensitive(true).build().unwrap();
        let mixin_re = regex::RegexBuilder::new("mixin").case_insensitive(true).build().unwrap();
        const LAYER_RETURN: &str = ")Lnet/minecraft/client/model/geom/builders/LayerDefinition;";
        for s in &mods {
            let names = s.list();
            let classes: Vec<&String> = names.iter().filter(|n| n.ends_with(".class") && model_re.is_match(n) && !mixin_re.is_match(n)).collect();
            if classes.is_empty() { continue; }
            let Some(ns) = jar_namespace(&names) else { continue };
            let pngs = pngs_of(&names);
            let mut srcs = vec![(*s).clone()];
            if let Some(c) = client_jar { srcs.push(c.clone()); }
            let mut em = EntityModels::new(srcs, maps.clone(), Box::new(|_| {}));
            for c in classes {
                let Some(buf) = s.get_blocking(c) else { continue };
                if !buf.windows(15).any(|w| w == b"LayerDefinition") { continue; }
                let internal = &c[..c.len() - 6];
                let Some(cls) = em.load_class(internal) else { continue };
                let real = internal.replace('/', ".");
                let mut methods: Vec<String> = vec![];
                for m in &cls.methods { if m.is_static && m.code.is_some() && m.descriptor.ends_with(LAYER_RETURN) && !methods.contains(&m.name) { methods.push(m.name.clone()); } }
                for mname in methods {
                    let lname = java_layer_name(internal, &mname);
                    let key = format!("{ns}:{lname}");
                    if has(&out, &key) { continue; }
                    match em.layer(&real, &mname) {
                        Ok(Some(mut l)) => {
                            if l["elements"].as_array().map(|a| a.is_empty()).unwrap_or(true) { continue; }
                            let textures = texture_candidates(&pngs, &ns, &lname, "entity");
                            if textures.is_empty() { continue; }
                            l["ns"] = json!(ns); l["name"] = json!(lname); l["from"] = json!(s.label);
                            l["textures"] = json!(textures.iter().map(|t| json!({ "path": t.0, "score": t.1 })).collect::<Vec<_>>());
                            out.push((key, l));
                        }
                        Ok(None) => {}
                        Err(e) => log(&format!("mod entities: {real}.{mname}: {e}")),
                    }
                }
            }
        }
    }
    out
}

