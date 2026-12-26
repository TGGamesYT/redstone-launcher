//! Just enough of the Java class file format to read a method's bytecode:
//! the constant pool, the field and method tables, each method's `Code`
//! decoded into instructions, and the bootstrap methods a lambda points
//! through. A reader, not a VM; what to do with the instructions is
//! entity_models.rs's business. backend/classfile.js, in Rust.

use anyhow::{anyhow, bail, Result};

#[derive(Clone, Debug)]
pub enum Cp {
    Utf8(String), Integer(i32), Float(f32), Long(i64), Double(f64),
    Class(u16), Str(u16), Ref(&'static str, u16, u16), NameAndType(u16, u16),
    MethodHandle(u8, u16), MethodType(u16), Dyn(&'static str, u16, u16), Other(&'static str),
}

/// A constant pool entry, resolved into something readable.
#[derive(Clone, Debug, Default)]
pub struct Const {
    pub kind: &'static str,
    pub name: Option<String>,
    pub owner: Option<String>,
    pub descriptor: Option<String>,
    pub str_value: Option<String>,
    pub num: Option<f64>,
    pub wide: bool,
    pub bootstrap: u16,
    pub ref_kind: u8,
    pub r#ref: Option<Box<Const>>,
}

#[derive(Clone, Debug)]
pub struct Ins {
    pub pc: u32,
    pub op: &'static str,
    pub cst: Option<Const>,
    pub value: Option<i32>,
    pub index: Option<u16>,
    pub inc: Option<i32>,
    pub branch: Option<i64>,
    pub default: Option<i64>,
    pub targets: Vec<(i32, i64)>,
}

pub struct Code { pub max_stack: u16, pub max_locals: u16, pub instructions: Vec<Ins> }
pub struct Member { pub flags: u16, pub name: String, pub descriptor: String, pub is_static: bool, pub code: Option<Code>, pub constant: Option<Const> }
pub struct Bootstrap { pub r#ref: Option<Const>, pub args: Vec<Option<Const>> }
pub struct Class { pub access: u16, pub name: String, pub super_class: Option<String>, pub interfaces: Vec<String>, pub fields: Vec<Member>, pub methods: Vec<Member>, pub bootstrap: Vec<Bootstrap> }

struct R<'a> { b: &'a [u8], p: usize }
impl<'a> R<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        let s = self.b.get(self.p..self.p + n).ok_or_else(|| anyhow!("the class file ends early"))?;
        self.p += n;
        Ok(s)
    }
    fn u1(&mut self) -> Result<u8> { Ok(self.take(1)?[0]) }
    fn u2(&mut self) -> Result<u16> { Ok(u16::from_be_bytes(self.take(2)?.try_into()?)) }
    fn u4(&mut self) -> Result<u32> { Ok(u32::from_be_bytes(self.take(4)?.try_into()?)) }
}

fn read_pool(r: &mut R) -> Result<Vec<Option<Cp>>> {
    let count = r.u2()? as usize;
    let mut pool = vec![None; count.max(1)];
    let mut i = 1;
    while i < count {
        let tag = r.u1()?;
        pool[i] = Some(match tag {
            1 => { let n = r.u2()? as usize; Cp::Utf8(cesu8_lossy(r.take(n)?)) }
            3 => Cp::Integer(r.u4()? as i32),
            4 => Cp::Float(f32::from_bits(r.u4()?)),
            5 => Cp::Long(((r.u4()? as u64) << 32 | r.u4()? as u64) as i64),
            6 => Cp::Double(f64::from_bits((r.u4()? as u64) << 32 | r.u4()? as u64)),
            7 => Cp::Class(r.u2()?),
            8 => Cp::Str(r.u2()?),
            16 => Cp::MethodType(r.u2()?),
            19 => { r.u2()?; Cp::Other("Module") }
            20 => { r.u2()?; Cp::Other("Package") }
            9 => Cp::Ref("Fieldref", r.u2()?, r.u2()?),
            10 => Cp::Ref("Methodref", r.u2()?, r.u2()?),
            11 => Cp::Ref("InterfaceMethodref", r.u2()?, r.u2()?),
            12 => Cp::NameAndType(r.u2()?, r.u2()?),
            17 => Cp::Dyn("Dynamic", r.u2()?, r.u2()?),
            18 => Cp::Dyn("InvokeDynamic", r.u2()?, r.u2()?),
            15 => Cp::MethodHandle(r.u1()?, r.u2()?),
            t => bail!("unknown constant pool tag {t} at #{i}"),
        });
        // Longs and doubles take two slots.
        if tag == 5 || tag == 6 { i += 1; }
        i += 1;
    }
    Ok(pool)
}

/// The class file's "modified UTF-8", read as ordinary UTF-8 where it can be.
fn cesu8_lossy(b: &[u8]) -> String { String::from_utf8_lossy(b).into_owned() }

fn utf(pool: &[Option<Cp>], n: u16) -> Option<String> {
    match pool.get(n as usize) { Some(Some(Cp::Utf8(s))) => Some(s.clone()), _ => None }
}

pub fn resolve(pool: &[Option<Cp>], i: u16) -> Option<Const> {
    let e = pool.get(i as usize)?.as_ref()?;
    let mut c = Const::default();
    match e {
        Cp::Utf8(s) => { c.kind = "Utf8"; c.str_value = Some(s.clone()); }
        Cp::Integer(v) => { c.kind = "Integer"; c.num = Some(*v as f64); }
        Cp::Float(v) => { c.kind = "Float"; c.num = Some(*v as f64); }
        Cp::Long(v) => { c.kind = "Long"; c.num = Some(*v as f64); c.wide = true; }
        Cp::Double(v) => { c.kind = "Double"; c.num = Some(*v); c.wide = true; }
        Cp::Class(n) => { c.kind = "Class"; c.name = utf(pool, *n); }
        Cp::Str(n) => { c.kind = "String"; c.str_value = utf(pool, *n); }
        Cp::NameAndType(a, b) => { c.kind = "NameAndType"; c.name = utf(pool, *a); c.descriptor = utf(pool, *b); }
        Cp::Ref(k, a, b) => {
            c.kind = k;
            c.owner = resolve(pool, *a).and_then(|x| x.name);
            if let Some(nt) = resolve(pool, *b) { c.name = nt.name; c.descriptor = nt.descriptor; }
        }
        Cp::Dyn(k, a, b) => {
            c.kind = k;
            c.bootstrap = *a;
            if let Some(nt) = resolve(pool, *b) { c.name = nt.name; c.descriptor = nt.descriptor; }
        }
        Cp::MethodHandle(rk, idx) => { c.kind = "MethodHandle"; c.ref_kind = *rk; c.r#ref = resolve(pool, *idx).map(Box::new); }
        Cp::MethodType(n) => { c.kind = "MethodType"; c.descriptor = utf(pool, *n); }
        Cp::Other(k) => { c.kind = k; }
    }
    Some(c)
}

/// Opcode -> (mnemonic, operand bytes); -1 is "variable, handled by hand".
pub fn opcode(b: u8) -> Option<(&'static str, i32)> {
    const T: [(&str, i32); 202] = [
        ("nop", 0), ("aconst_null", 0), ("iconst_m1", 0), ("iconst_0", 0), ("iconst_1", 0), ("iconst_2", 0), ("iconst_3", 0), ("iconst_4", 0), ("iconst_5", 0),
        ("lconst_0", 0), ("lconst_1", 0), ("fconst_0", 0), ("fconst_1", 0), ("fconst_2", 0), ("dconst_0", 0), ("dconst_1", 0),
        ("bipush", 1), ("sipush", 2), ("ldc", 1), ("ldc_w", 2), ("ldc2_w", 2),
        ("iload", 1), ("lload", 1), ("fload", 1), ("dload", 1), ("aload", 1),
        ("iload_0", 0), ("iload_1", 0), ("iload_2", 0), ("iload_3", 0), ("lload_0", 0), ("lload_1", 0), ("lload_2", 0), ("lload_3", 0),
        ("fload_0", 0), ("fload_1", 0), ("fload_2", 0), ("fload_3", 0), ("dload_0", 0), ("dload_1", 0), ("dload_2", 0), ("dload_3", 0),
        ("aload_0", 0), ("aload_1", 0), ("aload_2", 0), ("aload_3", 0),
        ("iaload", 0), ("laload", 0), ("faload", 0), ("daload", 0), ("aaload", 0), ("baload", 0), ("caload", 0), ("saload", 0),
        ("istore", 1), ("lstore", 1), ("fstore", 1), ("dstore", 1), ("astore", 1),
        ("istore_0", 0), ("istore_1", 0), ("istore_2", 0), ("istore_3", 0), ("lstore_0", 0), ("lstore_1", 0), ("lstore_2", 0), ("lstore_3", 0),
        ("fstore_0", 0), ("fstore_1", 0), ("fstore_2", 0), ("fstore_3", 0), ("dstore_0", 0), ("dstore_1", 0), ("dstore_2", 0), ("dstore_3", 0),
        ("astore_0", 0), ("astore_1", 0), ("astore_2", 0), ("astore_3", 0),
        ("iastore", 0), ("lastore", 0), ("fastore", 0), ("dastore", 0), ("aastore", 0), ("bastore", 0), ("castore", 0), ("sastore", 0),
        ("pop", 0), ("pop2", 0), ("dup", 0), ("dup_x1", 0), ("dup_x2", 0), ("dup2", 0), ("dup2_x1", 0), ("dup2_x2", 0), ("swap", 0),
        ("iadd", 0), ("ladd", 0), ("fadd", 0), ("dadd", 0), ("isub", 0), ("lsub", 0), ("fsub", 0), ("dsub", 0),
        ("imul", 0), ("lmul", 0), ("fmul", 0), ("dmul", 0), ("idiv", 0), ("ldiv", 0), ("fdiv", 0), ("ddiv", 0),
        ("irem", 0), ("lrem", 0), ("frem", 0), ("drem", 0), ("ineg", 0), ("lneg", 0), ("fneg", 0), ("dneg", 0),
        ("ishl", 0), ("lshl", 0), ("ishr", 0), ("lshr", 0), ("iushr", 0), ("lushr", 0), ("iand", 0), ("land", 0),
        ("ior", 0), ("lor", 0), ("ixor", 0), ("lxor", 0), ("iinc", 2),
        ("i2l", 0), ("i2f", 0), ("i2d", 0), ("l2i", 0), ("l2f", 0), ("l2d", 0), ("f2i", 0), ("f2l", 0), ("f2d", 0), ("d2i", 0), ("d2l", 0), ("d2f", 0),
        ("i2b", 0), ("i2c", 0), ("i2s", 0), ("lcmp", 0), ("fcmpl", 0), ("fcmpg", 0), ("dcmpl", 0), ("dcmpg", 0),
        ("ifeq", 2), ("ifne", 2), ("iflt", 2), ("ifge", 2), ("ifgt", 2), ("ifle", 2),
        ("if_icmpeq", 2), ("if_icmpne", 2), ("if_icmplt", 2), ("if_icmpge", 2), ("if_icmpgt", 2), ("if_icmple", 2), ("if_acmpeq", 2), ("if_acmpne", 2),
        ("goto", 2), ("jsr", 2), ("ret", 1), ("tableswitch", -1), ("lookupswitch", -1),
        ("ireturn", 0), ("lreturn", 0), ("freturn", 0), ("dreturn", 0), ("areturn", 0), ("return", 0),
        ("getstatic", 2), ("putstatic", 2), ("getfield", 2), ("putfield", 2),
        ("invokevirtual", 2), ("invokespecial", 2), ("invokestatic", 2), ("invokeinterface", 4), ("invokedynamic", 4),
        ("new", 2), ("newarray", 1), ("anewarray", 2), ("arraylength", 0), ("athrow", 0), ("checkcast", 2), ("instanceof", 2),
        ("monitorenter", 0), ("monitorexit", 0), ("wide", -1), ("multianewarray", 3), ("ifnull", 2), ("ifnonnull", 2), ("goto_w", 4), ("jsr_w", 4),
    ];
    T.get(b as usize).copied()
}

const CP_OPERAND: [&str; 17] = ["ldc", "ldc_w", "ldc2_w", "getstatic", "putstatic", "getfield", "putfield", "invokevirtual", "invokespecial", "invokestatic",
    "invokeinterface", "invokedynamic", "new", "anewarray", "checkcast", "instanceof", "multianewarray"];

fn i16at(c: &[u8], p: usize) -> Result<i16> { Ok(i16::from_be_bytes(c.get(p..p + 2).ok_or_else(|| anyhow!("code ends early"))?.try_into()?)) }
fn u16at(c: &[u8], p: usize) -> Result<u16> { Ok(u16::from_be_bytes(c.get(p..p + 2).ok_or_else(|| anyhow!("code ends early"))?.try_into()?)) }
fn i32at(c: &[u8], p: usize) -> Result<i32> { Ok(i32::from_be_bytes(c.get(p..p + 4).ok_or_else(|| anyhow!("code ends early"))?.try_into()?)) }
fn u8at(c: &[u8], p: usize) -> Result<u8> { c.get(p).copied().ok_or_else(|| anyhow!("code ends early")) }

fn decode(code: &[u8], pool: &[Option<Cp>]) -> Result<Vec<Ins>> {
    let mut out = vec![];
    let mut p = 0usize;
    while p < code.len() {
        let pc = p;
        let b = code[p];
        p += 1;
        let (op, n) = opcode(b).ok_or_else(|| anyhow!("unknown opcode 0x{b:x} at {pc}"))?;
        let mut ins = Ins { pc: pc as u32, op, cst: None, value: None, index: None, inc: None, branch: None, default: None, targets: vec![] };
        if op == "tableswitch" || op == "lookupswitch" {
            while p % 4 != 0 { p += 1; }
            ins.default = Some(pc as i64 + i32at(code, p)? as i64); p += 4;
            if op == "tableswitch" {
                let lo = i32at(code, p)?; p += 4;
                let hi = i32at(code, p)?; p += 4;
                let mut k = lo as i64;
                while k <= hi as i64 { ins.targets.push((k as i32, pc as i64 + i32at(code, p)? as i64)); p += 4; k += 1; }
            } else {
                let n = i32at(code, p)?; p += 4;
                for _ in 0..n.max(0) { let key = i32at(code, p)?; p += 4; ins.targets.push((key, pc as i64 + i32at(code, p)? as i64)); p += 4; }
            }
            out.push(ins);
            continue;
        }
        if op == "wide" {
            let inner = opcode(u8at(code, p)?).ok_or_else(|| anyhow!("bad wide"))?.0;
            p += 1;
            ins.op = match inner { "iinc" => "wide iinc", "iload" => "iload", "lload" => "lload", "fload" => "fload", "dload" => "dload", "aload" => "aload",
                "istore" => "istore", "lstore" => "lstore", "fstore" => "fstore", "dstore" => "dstore", "astore" => "astore", _ => "wide" };
            ins.index = Some(u16at(code, p)?); p += 2;
            if inner == "iinc" { ins.inc = Some(i16at(code, p)? as i32); p += 2; }
            out.push(ins);
            continue;
        }
        if n > 0 {
            if op == "ldc" { ins.cst = resolve(pool, u8at(code, p)? as u16); p += 1; }
            else if CP_OPERAND.contains(&op) { ins.cst = resolve(pool, u16at(code, p)?); p += 2; }
            else if op == "bipush" { ins.value = Some(u8at(code, p)? as i8 as i32); p += 1; }
            else if op == "sipush" { ins.value = Some(i16at(code, p)? as i32); p += 2; }
            else if op == "iinc" { ins.index = Some(u8at(code, p)? as u16); ins.inc = Some(u8at(code, p + 1)? as i8 as i32); p += 2; }
            else if op.ends_with("load") || op.ends_with("store") || op == "ret" { ins.index = Some(u8at(code, p)? as u16); p += 1; }
            else if n == 2 { ins.branch = Some(pc as i64 + i16at(code, p)? as i64); p += 2; }
            else if n == 4 { ins.branch = Some(pc as i64 + i32at(code, p)? as i64); p += 4; }
            else { p += n as usize; }
            if op == "invokeinterface" || op == "invokedynamic" { p += 2; }
            if op == "multianewarray" { p += 1; }
        }
        out.push(ins);
    }
    Ok(out)
}

fn read_attrs<'a>(r: &mut R<'a>, pool: &[Option<Cp>]) -> Result<Vec<(Option<String>, &'a [u8])>> {
    let n = r.u2()?;
    let mut out = vec![];
    for _ in 0..n {
        let name = utf(pool, r.u2()?);
        let len = r.u4()? as usize;
        out.push((name, r.take(len)?));
    }
    Ok(out)
}

fn read_code(data: &[u8], pool: &[Option<Cp>]) -> Result<Code> {
    let mut r = R { b: data, p: 0 };
    let (max_stack, max_locals) = (r.u2()?, r.u2()?);
    let len = r.u4()? as usize;
    let code = r.take(len)?;
    Ok(Code { max_stack, max_locals, instructions: decode(code, pool)? })
}

/// Parse a .class file.
pub fn read_class(buf: &[u8]) -> Result<Class> {
    let mut r = R { b: buf, p: 0 };
    if r.u4()? != 0xCAFEBABE { bail!("not a class file"); }
    r.u2()?; r.u2()?;
    let pool = read_pool(&mut r)?;
    let class_name = |i: u16| resolve(&pool, i).and_then(|c| c.name);
    let access = r.u2()?;
    let name = class_name(r.u2()?).unwrap_or_default();
    let sup = r.u2()?;
    let super_class = if sup != 0 { class_name(sup) } else { None };
    let n = r.u2()?;
    let mut interfaces = vec![];
    for _ in 0..n { if let Some(i) = class_name(r.u2()?) { interfaces.push(i); } }
    let members = |r: &mut R, is_method: bool| -> Result<Vec<Member>> {
        let n = r.u2()?;
        let mut out = vec![];
        for _ in 0..n {
            let flags = r.u2()?;
            let name = utf(&pool, r.u2()?).unwrap_or_default();
            let descriptor = utf(&pool, r.u2()?).unwrap_or_default();
            let attrs = read_attrs(r, &pool)?;
            let mut m = Member { flags, name, descriptor, is_static: flags & 0x0008 != 0, code: None, constant: None };
            if is_method {
                if let Some((_, d)) = attrs.iter().find(|a| a.0.as_deref() == Some("Code")) { m.code = read_code(d, &pool).ok(); }
            } else if let Some((_, d)) = attrs.iter().find(|a| a.0.as_deref() == Some("ConstantValue")) {
                if d.len() >= 2 { m.constant = resolve(&pool, u16::from_be_bytes([d[0], d[1]])); }
            }
            out.push(m);
        }
        Ok(out)
    };
    let fields = members(&mut r, false)?;
    let methods = members(&mut r, true)?;
    let attrs = read_attrs(&mut r, &pool)?;
    let mut bootstrap = vec![];
    if let Some((_, d)) = attrs.iter().find(|a| a.0.as_deref() == Some("BootstrapMethods")) {
        let mut br = R { b: d, p: 0 };
        let n = br.u2()?;
        for _ in 0..n {
            let rf = resolve(&pool, br.u2()?);
            let argc = br.u2()?;
            let mut args = vec![];
            for _ in 0..argc { args.push(resolve(&pool, br.u2()?)); }
            bootstrap.push(Bootstrap { r#ref: rf, args });
        }
    }
    Ok(Class { access, name, super_class, interfaces, fields, methods, bootstrap })
}
