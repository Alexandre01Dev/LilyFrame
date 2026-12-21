//! GLSL ES, as WebGL takes it: the source checked (characters, length, reserved names, the preprocessor), then
//! preprocessed and its interface read: version, extensions, attributes and inputs, uniforms and uniform blocks,
//! varyings and outputs, with their types and array sizes. That parsed form is the backend-independent part of a
//! shader: an executor without a GLSL ES compiler of its own (Metal, Direct3D, Vulkan through SPIR-V) starts from it.
//! Function bodies are not parsed here: the executor's compiler checks them (ANGLE's translator for angle.rs).

use std::collections::HashMap;

pub const MAX_SOURCE: usize = 4 << 20;

#[derive(Clone, Debug, PartialEq)]
pub struct Var {
    pub name: String,
    /// The type's WebGL enum (FLOAT_VEC3, SAMPLER_2D...), 0 for a struct.
    pub ty: u32,
    pub type_name: String,
    /// The array's size (None: not an array; Some(0): sized by its initializer or unsized).
    pub array: Option<u32>,
    pub location: Option<i32>,
    pub precision: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct BlockDecl {
    pub name: String,
    pub instance: Option<String>,
    pub members: Vec<Var>,
    pub layout: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Parsed {
    pub version: u32,
    pub extensions: Vec<(String, String)>,
    /// attribute (ES 1.00) / in (ES 3.00 vertex shaders).
    pub inputs: Vec<Var>,
    pub uniforms: Vec<Var>,
    /// varying, or in/out between the stages.
    pub varyings: Vec<Var>,
    /// A fragment shader's outputs (ES 3.00).
    pub outputs: Vec<Var>,
    pub blocks: Vec<BlockDecl>,
    pub structs: HashMap<String, Vec<Var>>,
}

/// A type name's WebGL enum.
pub fn type_enum(name: &str) -> Option<u32> {
    Some(match name {
        "float" => 0x1406,
        "vec2" => 0x8B50,
        "vec3" => 0x8B51,
        "vec4" => 0x8B52,
        "int" => 0x1404,
        "ivec2" => 0x8B53,
        "ivec3" => 0x8B54,
        "ivec4" => 0x8B55,
        "uint" => 0x1405,
        "uvec2" => 0x8DC6,
        "uvec3" => 0x8DC7,
        "uvec4" => 0x8DC8,
        "bool" => 0x8B56,
        "bvec2" => 0x8B57,
        "bvec3" => 0x8B58,
        "bvec4" => 0x8B59,
        "mat2" | "mat2x2" => 0x8B5A,
        "mat3" | "mat3x3" => 0x8B5B,
        "mat4" | "mat4x4" => 0x8B5C,
        "mat2x3" => 0x8B65,
        "mat2x4" => 0x8B66,
        "mat3x2" => 0x8B67,
        "mat3x4" => 0x8B68,
        "mat4x2" => 0x8B69,
        "mat4x3" => 0x8B6A,
        "sampler2D" => 0x8B5E,
        "samplerCube" => 0x8B60,
        "sampler3D" => 0x8B5F,
        "sampler2DShadow" => 0x8B62,
        "sampler2DArray" => 0x8DC1,
        "sampler2DArrayShadow" => 0x8DC4,
        "samplerCubeShadow" => 0x8DC5,
        "isampler2D" => 0x8DCA,
        "isampler3D" => 0x8DCB,
        "isamplerCube" => 0x8DCC,
        "isampler2DArray" => 0x8DCF,
        "usampler2D" => 0x8DD2,
        "usampler3D" => 0x8DD3,
        "usamplerCube" => 0x8DD4,
        "usampler2DArray" => 0x8DD7,
        "samplerExternalOES" => 0x8D66,
        _ => return None,
    })
}

/// Checks WebGL makes on a source before compiling it: its characters (GLSL ES's set outside comments), its length.
fn strip_comments(src: &str) -> Result<String, String> {
    if src.len() > MAX_SOURCE {
        return Err(format!("ERROR: 0:0: the source is longer than {} bytes", MAX_SOURCE));
    }
    let b = src.as_bytes();
    let mut out = String::with_capacity(src.len());
    let (mut i, mut line) = (0, 1);
    while i < b.len() {
        let c = b[i];
        if c == b'/' && b.get(i + 1) == Some(&b'/') {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
            out.push(' ');
            continue;
        }
        if c == b'/' && b.get(i + 1) == Some(&b'*') {
            i += 2;
            out.push(' ');
            loop {
                if i >= b.len() {
                    return Err(format!("ERROR: 0:{line}: unterminated comment"));
                }
                if b[i] == b'*' && b.get(i + 1) == Some(&b'/') {
                    i += 2;
                    break;
                }
                if b[i] == b'\n' {
                    line += 1;
                    out.push('\n');
                }
                i += 1;
            }
            continue;
        }
        // A backslash at a line's end continues it (ES 3.00); elsewhere GLSL ES has no use for it.
        if c == b'\\' && (b.get(i + 1) == Some(&b'\n') || (b.get(i + 1) == Some(&b'\r') && b.get(i + 2) == Some(&b'\n'))) {
            i += if b[i + 1] == b'\r' { 3 } else { 2 };
            line += 1;
            continue;
        }
        let ok = matches!(c, b'\t' | b'\n' | b'\x0B' | b'\x0C' | b'\r' | b' '..=b'~') && c != b'"' && c != b'\'' && c != b'`' && c != b'@' && c != b'$';
        if !ok {
            return Err(format!("ERROR: 0:{line}: invalid character 0x{c:02x} in the source"));
        }
        if c == b'\n' {
            line += 1;
        }
        out.push(c as char);
        i += 1;
    }
    Ok(out)
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Num(i64),
    Float,
    P(&'static str),
}

const PUNCT: &[&str] = &[
    "<<=", ">>=", "++", "--", "<<", ">>", "<=", ">=", "==", "!=", "&&", "||", "^^", "+=", "-=", "*=", "/=", "%=", "&=", "^=", "|=", "(",
    ")", "[", "]", "{", "}", ".", ",", ";", ":", "?", "=", "+", "-", "*", "/", "%", "<", ">", "!", "~", "&", "|", "^", "#",
];

fn tokens(line: &str) -> Vec<Tok> {
    let b = line.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_whitespace() {
            i += 1;
        } else if c.is_ascii_alphabetic() || c == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            out.push(Tok::Id(line[s..i].to_string()));
        } else if c.is_ascii_digit() || (c == b'.' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let s = i;
            let mut float = false;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || ((b[i] == b'+' || b[i] == b'-') && matches!(b[i - 1], b'e' | b'E') && !line[s..i].starts_with("0x"))) {
                if b[i] == b'.' || ((b[i] == b'e' || b[i] == b'E') && !line[s..i].starts_with("0x") && !line[s..i].starts_with("0X")) {
                    float = true;
                }
                i += 1;
            }
            let t = line[s..i].trim_end_matches(['u', 'U']);
            if float || t.ends_with('f') && !t.starts_with("0x") {
                out.push(Tok::Float);
            } else {
                let v = if let Some(h) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                    i64::from_str_radix(h, 16).unwrap_or(0)
                } else if t.len() > 1 && t.starts_with('0') {
                    i64::from_str_radix(&t[1..], 8).unwrap_or(0)
                } else {
                    t.parse().unwrap_or(0)
                };
                out.push(Tok::Num(v));
            }
        } else if let Some(p) = PUNCT.iter().find(|p| line[i..].starts_with(**p)) {
            out.push(Tok::P(p));
            i += p.len();
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Clone)]
struct Macro {
    params: Option<Vec<String>>,
    body: Vec<Tok>,
}

struct Pre {
    macros: HashMap<String, Macro>,
    version: u32,
    extensions: Vec<(String, String)>,
}

impl Pre {
    fn expand(&self, toks: &[Tok], depth: usize) -> Result<Vec<Tok>, String> {
        if depth > 64 {
            return Err("macro expansion too deep".into());
        }
        let mut out = Vec::with_capacity(toks.len());
        let mut i = 0;
        while i < toks.len() {
            if let Tok::Id(name) = &toks[i] {
                if let Some(m) = self.macros.get(name) {
                    match &m.params {
                        None => {
                            out.extend(self.expand_without(&m.body, name, depth)?);
                            i += 1;
                            continue;
                        }
                        Some(params) if toks.get(i + 1) == Some(&Tok::P("(")) => {
                            let mut args: Vec<Vec<Tok>> = vec![Vec::new()];
                            let (mut j, mut nest) = (i + 2, 0);
                            while j < toks.len() {
                                match &toks[j] {
                                    Tok::P("(") => nest += 1,
                                    Tok::P(")") if nest == 0 => break,
                                    Tok::P(")") => nest -= 1,
                                    Tok::P(",") if nest == 0 => {
                                        args.push(Vec::new());
                                        j += 1;
                                        continue;
                                    }
                                    _ => {}
                                }
                                args.last_mut().unwrap().push(toks[j].clone());
                                j += 1;
                            }
                            if j >= toks.len() {
                                return Err(format!("unterminated call of macro {name}"));
                            }
                            if params.is_empty() && args.len() == 1 && args[0].is_empty() {
                                args.clear();
                            }
                            if args.len() != params.len() {
                                return Err(format!("macro {name} takes {} arguments", params.len()));
                            }
                            let mut body = Vec::new();
                            for t in &m.body {
                                match t {
                                    Tok::Id(p) if params.contains(p) => {
                                        let k = params.iter().position(|q| q == p).unwrap();
                                        body.extend(self.expand(&args[k], depth + 1)?);
                                    }
                                    _ => body.push(t.clone()),
                                }
                            }
                            out.extend(self.expand_without(&body, name, depth)?);
                            i = j + 1;
                            continue;
                        }
                        _ => {}
                    }
                }
            }
            out.push(toks[i].clone());
            i += 1;
        }
        if out.len() > 1 << 22 {
            return Err("macro expansion too long".into());
        }
        Ok(out)
    }

    fn expand_without(&self, body: &[Tok], name: &str, depth: usize) -> Result<Vec<Tok>, String> {
        let mut inner = Pre { macros: self.macros.clone(), version: self.version, extensions: Vec::new() };
        inner.macros.remove(name);
        inner.expand(body, depth + 1)
    }

    fn eval(&self, toks: &[Tok]) -> Result<i64, String> {
        // defined X / defined(X) first, then macros, then the expression.
        let mut d = Vec::new();
        let mut i = 0;
        while i < toks.len() {
            if toks[i] == Tok::Id("defined".into()) {
                let (name, skip) = match (toks.get(i + 1), toks.get(i + 2), toks.get(i + 3)) {
                    (Some(Tok::P("(")), Some(Tok::Id(n)), Some(Tok::P(")"))) => (n.clone(), 4),
                    (Some(Tok::Id(n)), _, _) => (n.clone(), 2),
                    _ => return Err("invalid defined()".into()),
                };
                d.push(Tok::Num(self.macros.contains_key(&name) as i64));
                i += skip;
            } else {
                d.push(toks[i].clone());
                i += 1;
            }
        }
        let e = self.expand(&d, 0)?;
        let mut p = 0;
        let v = expr(&e, &mut p, 0)?;
        if p != e.len() {
            return Err("invalid expression in #if".into());
        }
        Ok(v)
    }
}

fn prec(op: &str) -> Option<u8> {
    Some(match op {
        "||" => 1,
        "&&" => 2,
        "|" => 3,
        "^" => 4,
        "&" => 5,
        "==" | "!=" => 6,
        "<" | ">" | "<=" | ">=" => 7,
        "<<" | ">>" => 8,
        "+" | "-" => 9,
        "*" | "/" | "%" => 10,
        _ => return None,
    })
}

fn unary(t: &[Tok], p: &mut usize) -> Result<i64, String> {
    match t.get(*p) {
        Some(Tok::Num(v)) => {
            *p += 1;
            Ok(*v)
        }
        Some(Tok::Id(_)) => {
            // An identifier left after expansion is 0 (C); GLSL ES makes it an error, ANGLE too: be as strict.
            Err("undefined identifier in #if".into())
        }
        Some(Tok::P("(")) => {
            *p += 1;
            let v = expr(t, p, 0)?;
            if t.get(*p) != Some(&Tok::P(")")) {
                return Err("missing ) in #if".into());
            }
            *p += 1;
            Ok(v)
        }
        Some(Tok::P(op @ ("-" | "+" | "!" | "~"))) => {
            *p += 1;
            let v = unary(t, p)?;
            Ok(match *op {
                "-" => v.wrapping_neg(),
                "+" => v,
                "!" => (v == 0) as i64,
                _ => !v,
            })
        }
        _ => Err("invalid expression in #if".into()),
    }
}

fn expr(t: &[Tok], p: &mut usize, min: u8) -> Result<i64, String> {
    let mut lhs = unary(t, p)?;
    loop {
        let Some(Tok::P(op)) = t.get(*p) else { break };
        let Some(pr) = prec(op) else { break };
        if pr <= min {
            break;
        }
        *p += 1;
        let rhs = expr(t, p, pr)?;
        lhs = match *op {
            "||" => (lhs != 0 || rhs != 0) as i64,
            "&&" => (lhs != 0 && rhs != 0) as i64,
            "|" => lhs | rhs,
            "^" => lhs ^ rhs,
            "&" => lhs & rhs,
            "==" => (lhs == rhs) as i64,
            "!=" => (lhs != rhs) as i64,
            "<" => (lhs < rhs) as i64,
            ">" => (lhs > rhs) as i64,
            "<=" => (lhs <= rhs) as i64,
            ">=" => (lhs >= rhs) as i64,
            "<<" => lhs.wrapping_shl(rhs as u32 & 63),
            ">>" => lhs.wrapping_shr(rhs as u32 & 63),
            "+" => lhs.wrapping_add(rhs),
            "-" => lhs.wrapping_sub(rhs),
            "*" => lhs.wrapping_mul(rhs),
            "/" | "%" if rhs == 0 => return Err("division by zero in #if".into()),
            "/" => lhs.wrapping_div(rhs),
            _ => lhs.wrapping_rem(rhs),
        };
    }
    Ok(lhs)
}

/// The source preprocessed into tokens: its directives run, its macros expanded.
fn preprocess(src: &str, enabled_macros: &[&str]) -> Result<(Vec<Tok>, Pre), String> {
    let text = strip_comments(src)?;
    let mut pre = Pre { macros: HashMap::new(), version: 100, extensions: Vec::new() };
    let num = |v: i64| Macro { params: None, body: vec![Tok::Num(v)] };
    pre.macros.insert("GL_ES".into(), num(1));
    pre.macros.insert("GL_FRAGMENT_PRECISION_HIGH".into(), num(1));
    for m in enabled_macros {
        pre.macros.insert((*m).into(), num(1));
    }
    // Each conditional: (this branch taken, a branch of it taken already, the enclosing taken).
    let mut conds: Vec<(bool, bool, bool)> = Vec::new();
    let mut out = Vec::new();
    let mut first = true;
    for (n, line) in text.lines().enumerate() {
        let lineno = n + 1;
        let live = conds.last().is_none_or(|c| c.0 && c.2);
        let trimmed = line.trim_start();
        if let Some(rest) = trimmed.strip_prefix('#') {
            let t = tokens(rest);
            let dir = match t.first() {
                Some(Tok::Id(d)) => d.as_str(),
                None => continue,
                _ => return Err(format!("ERROR: 0:{lineno}: invalid directive")),
            };
            let args = &t[1..];
            let fail = |m: &str| format!("ERROR: 0:{lineno}: {m}");
            match dir {
                "if" | "ifdef" | "ifndef" => {
                    let v = if !live {
                        false
                    } else if dir == "if" {
                        pre.eval(args).map_err(|e| fail(&e))? != 0
                    } else {
                        let Some(Tok::Id(name)) = args.first() else { return Err(fail("missing macro name")) };
                        pre.macros.contains_key(name) == (dir == "ifdef")
                    };
                    conds.push((v, v, live));
                }
                "elif" => {
                    let Some(c) = conds.last().copied() else { return Err(fail("#elif without #if")) };
                    let v = c.2 && !c.1 && pre.eval(args).map_err(|e| fail(&e))? != 0;
                    *conds.last_mut().unwrap() = (v, c.1 || v, c.2);
                }
                "else" => {
                    let Some(c) = conds.last().copied() else { return Err(fail("#else without #if")) };
                    *conds.last_mut().unwrap() = (!c.1, true, c.2);
                }
                "endif" => {
                    if conds.pop().is_none() {
                        return Err(fail("#endif without #if"));
                    }
                }
                _ if !live => {}
                "version" => {
                    if !first {
                        return Err(fail("#version must come first"));
                    }
                    match (args.first(), args.get(1)) {
                        (Some(Tok::Num(100)), None) => pre.version = 100,
                        (Some(Tok::Num(300)), Some(Tok::Id(es))) if es == "es" => pre.version = 300,
                        _ => return Err(fail("unsupported #version (100, or 300 es)")),
                    }
                    pre.macros.insert("__VERSION__".into(), num(pre.version as i64));
                }
                "define" => {
                    let Some(Tok::Id(name)) = args.first() else { return Err(fail("missing macro name")) };
                    if name.starts_with("GL_") || name.contains("__") && pre.version == 100 && name.starts_with("__") {
                        return Err(fail("reserved macro name"));
                    }
                    // A function-like macro: its ( touching the name.
                    let after = rest.trim_start()["define".len()..].trim_start();
                    let function = after[name.len()..].starts_with('(');
                    let m = if function {
                        let close = args.iter().position(|t| *t == Tok::P(")")).ok_or_else(|| fail("invalid macro"))?;
                        let params = args[2..close].iter().filter_map(|t| if let Tok::Id(p) = t { Some(p.clone()) } else { None }).collect();
                        Macro { params: Some(params), body: args[close + 1..].to_vec() }
                    } else {
                        Macro { params: None, body: args[1..].to_vec() }
                    };
                    pre.macros.insert(name.clone(), m);
                }
                "undef" => {
                    if let Some(Tok::Id(name)) = args.first() {
                        pre.macros.remove(name);
                    }
                }
                "extension" => {
                    if let (Some(Tok::Id(name)), Some(Tok::P(":")), Some(Tok::Id(b))) = (args.first(), args.get(1), args.get(2)) {
                        pre.extensions.push((name.clone(), b.clone()));
                    }
                }
                "error" => return Err(fail("#error")),
                "pragma" | "line" => {}
                _ => return Err(fail(&format!("invalid directive #{dir}"))),
            }
            first = false;
            continue;
        }
        if !trimmed.is_empty() {
            first = false;
        }
        if live {
            let t = tokens(line);
            out.extend(pre.expand(&t, 0).map_err(|e| format!("ERROR: 0:{lineno}: {e}"))?);
        }
    }
    if !conds.is_empty() {
        return Err("ERROR: 0:0: unterminated #if".into());
    }
    Ok((out, pre))
}

/// WebGL's own rules on a source, which hold whatever compiles it: its characters outside comments, its length,
/// no identifier past the limit or reserved (webgl_, _webgl_). Err is the info log.
pub fn check(src: &str, webgl2: bool) -> Result<(), String> {
    let text = strip_comments(src)?;
    if !webgl2 {
        // GLSL ES 3.00 only in WebGL 2, whatever the compiler behind would take.
        let mut words = text.trim_start().strip_prefix('#').map(|r| r.split_ascii_whitespace());
        if let Some(w) = words.as_mut() {
            if w.next() == Some("version") && w.next() == Some("300") {
                return Err("ERROR: 0:1: '300' : client/version number not supported".into());
            }
        }
    }
    let max_id = if webgl2 { 1024 } else { 256 };
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i].is_ascii_alphabetic() || b[i] == b'_' {
            let s = i;
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_') {
                i += 1;
            }
            let id = &text[s..i];
            if id.len() > max_id {
                return Err(format!("ERROR: 0:0: identifier longer than {max_id} characters"));
            }
            if id.starts_with("webgl_") || id.starts_with("_webgl_") {
                return Err(format!("ERROR: 0:0: '{id}' : reserved identifier"));
            }
        } else if b[i].is_ascii_digit() {
            while i < b.len() && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'.') {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    Ok(())
}

const QUALIFIERS: &[&str] = &["invariant", "flat", "smooth", "centroid", "highp", "mediump", "lowp", "const", "precise"];

/// A shader checked and its interface read. `webgl2` the context's version; `macros` the enabled extensions' own
/// (GL_OES_standard_derivatives...).
pub fn parse(src: &str, vertex: bool, webgl2: bool, macros: &[&str]) -> Result<Parsed, String> {
    let (t, pre) = preprocess(src, macros)?;
    if pre.version == 300 && !webgl2 {
        return Err("ERROR: 0:1: '300' : client/version number not supported".into());
    }
    let mut p = Parsed { version: pre.version, extensions: pre.extensions, ..Default::default() };
    let max_id = if webgl2 { 1024 } else { 256 };
    for tok in &t {
        if let Tok::Id(id) = tok {
            if id.len() > max_id {
                return Err(format!("ERROR: 0:0: identifier longer than {max_id} characters"));
            }
            if id.starts_with("webgl_") || id.starts_with("_webgl_") {
                return Err(format!("ERROR: 0:0: '{id}' : reserved identifier"));
            }
        }
    }
    let mut i = 0;
    let id = |i: usize| match t.get(i) {
        Some(Tok::Id(s)) => Some(s.as_str()),
        _ => None,
    };
    let skip_balanced = |mut i: usize, open: &str, close: &str| -> usize {
        let mut n = 0;
        while i < t.len() {
            if t[i] == Tok::P(open_static(open)) {
                n += 1;
            } else if t[i] == Tok::P(open_static(close)) {
                n -= 1;
                if n == 0 {
                    return i + 1;
                }
            }
            i += 1;
        }
        i
    };
    while i < t.len() {
        // One global declaration or function, up to its ; or its body.
        let start = i;
        let mut layout = Vec::new();
        let mut storage = None;
        let mut precision = None;
        loop {
            match id(i) {
                Some("layout") => {
                    let end = skip_balanced(i + 1, "(", ")");
                    for k in i + 2..end.saturating_sub(1) {
                        match (&t[k], t.get(k + 1), t.get(k + 2)) {
                            (Tok::Id(a), Some(Tok::P("=")), Some(Tok::Num(v))) => layout.push(format!("{a}={v}")),
                            (Tok::Id(a), _, _) => {
                                if !matches!(t.get(k.wrapping_sub(1)), Some(Tok::P("="))) {
                                    layout.push(a.clone())
                                }
                            }
                            _ => {}
                        }
                    }
                    i = end;
                }
                Some(q @ ("attribute" | "uniform" | "varying" | "in" | "out" | "buffer")) => {
                    storage = Some(q.to_string());
                    i += 1;
                }
                Some(q) if QUALIFIERS.contains(&q) => {
                    if matches!(q, "highp" | "mediump" | "lowp") {
                        precision = Some(q.to_string());
                    }
                    i += 1;
                }
                _ => break,
            }
        }
        match id(i) {
            Some("precision") => {
                while i < t.len() && t[i] != Tok::P(";") {
                    i += 1;
                }
                i += 1;
                continue;
            }
            Some("struct") => {
                let name = id(i + 1).unwrap_or("").to_string();
                let body_start = if t.get(i + 1) == Some(&Tok::P("{")) { i + 1 } else { i + 2 };
                let end = skip_balanced(body_start, "{", "}");
                let members = members(&t[body_start + 1..end.saturating_sub(1)]);
                p.structs.insert(name.clone(), members);
                i = end;
                if t.get(i) == Some(&Tok::P(";")) {
                    i += 1;
                    continue;
                }
                // Declarators of the struct type follow.
                let (vars, next) = declarators(&t, i, &name);
                i = next;
                place(&mut p, storage.as_deref(), vertex, vars, &layout, precision);
                continue;
            }
            _ => {}
        }
        // A uniform block: uniform Name { ... } [instance];
        if storage.as_deref() == Some("uniform") && id(i).is_some() && t.get(i + 1) == Some(&Tok::P("{")) {
            let name = id(i).unwrap().to_string();
            let end = skip_balanced(i + 1, "{", "}");
            let m = members(&t[i + 2..end.saturating_sub(1)]);
            let mut j = end;
            let instance = id(j).map(|s| s.to_string());
            while j < t.len() && t[j] != Tok::P(";") {
                j += 1;
            }
            p.blocks.push(BlockDecl { name, instance, members: m, layout: layout.clone() });
            i = j + 1;
            continue;
        }
        let Some(ty) = id(i) else {
            // Stray tokens (a lone ;): skipped.
            i = if i == start { i + 1 } else { i };
            continue;
        };
        let ty = ty.to_string();
        // A function: type name ( ... ) { ... } or ;
        if id(i + 1).is_some() && t.get(i + 2) == Some(&Tok::P("(")) {
            let close = skip_balanced(i + 2, "(", ")");
            i = if t.get(close) == Some(&Tok::P("{")) { skip_balanced(close, "{", "}") } else { close + 1 };
            continue;
        }
        let (vars, next) = declarators(&t, i + 1, &ty);
        i = next.max(i + 1);
        if storage.is_some() {
            place(&mut p, storage.as_deref(), vertex, vars, &layout, precision);
        }
    }
    Ok(p)
}

fn open_static(s: &str) -> &'static str {
    match s {
        "(" => "(",
        ")" => ")",
        "{" => "{",
        _ => "}",
    }
}

/// Declarators after a type: names, their array sizes, initializers skipped; the index after the ;.
fn declarators(t: &[Tok], mut i: usize, ty: &str) -> (Vec<Var>, usize) {
    let mut out = Vec::new();
    // An array type (float[3] x).
    let mut type_array = None;
    if t.get(i) == Some(&Tok::P("[")) {
        type_array = Some(if let Some(Tok::Num(n)) = t.get(i + 1) { *n as u32 } else { 0 });
        while i < t.len() && t[i] != Tok::P("]") {
            i += 1;
        }
        i += 1;
    }
    while i < t.len() {
        let Some(Tok::Id(name)) = t.get(i) else {
            while i < t.len() && t[i] != Tok::P(";") {
                i += 1;
            }
            return (out, i + 1);
        };
        let mut v = Var { name: name.clone(), ty: type_enum(ty).unwrap_or(0), type_name: ty.to_string(), array: type_array, location: None, precision: None };
        i += 1;
        if t.get(i) == Some(&Tok::P("[")) {
            v.array = Some(if let Some(Tok::Num(n)) = t.get(i + 1) { (*n).clamp(0, u32::MAX as i64) as u32 } else { 0 });
            while i < t.len() && t[i] != Tok::P("]") {
                i += 1;
            }
            i += 1;
        }
        if t.get(i) == Some(&Tok::P("=")) {
            let mut nest = 0;
            while i < t.len() {
                match &t[i] {
                    Tok::P("(") | Tok::P("[") | Tok::P("{") => nest += 1,
                    Tok::P(")") | Tok::P("]") | Tok::P("}") => nest -= 1,
                    Tok::P(",") | Tok::P(";") if nest == 0 => break,
                    _ => {}
                }
                i += 1;
            }
        }
        out.push(v);
        match t.get(i) {
            Some(Tok::P(",")) => i += 1,
            Some(Tok::P(";")) => return (out, i + 1),
            _ => {
                while i < t.len() && t[i] != Tok::P(";") {
                    i += 1;
                }
                return (out, i + 1);
            }
        }
    }
    (out, i)
}

fn members(t: &[Tok]) -> Vec<Var> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < t.len() {
        while let Some(Tok::Id(q)) = t.get(i) {
            if QUALIFIERS.contains(&q.as_str()) || q == "layout" {
                if q == "layout" {
                    while i < t.len() && t[i] != Tok::P(")") {
                        i += 1;
                    }
                }
                i += 1;
            } else {
                break;
            }
        }
        let Some(Tok::Id(ty)) = t.get(i) else {
            i += 1;
            continue;
        };
        let ty = ty.clone();
        let (vars, next) = declarators(t, i + 1, &ty);
        out.extend(vars);
        i = next.max(i + 1);
    }
    out
}

fn place(p: &mut Parsed, storage: Option<&str>, vertex: bool, vars: Vec<Var>, layout: &[String], precision: Option<String>) {
    let location = layout.iter().find_map(|l| l.strip_prefix("location=").and_then(|v| v.parse().ok()));
    for mut v in vars {
        v.location = location;
        v.precision = precision.clone();
        match (storage, vertex) {
            (Some("attribute"), _) | (Some("in"), true) => p.inputs.push(v),
            (Some("uniform"), _) => p.uniforms.push(v),
            (Some("varying"), _) | (Some("out"), true) | (Some("in"), false) => p.varyings.push(v),
            (Some("out"), false) => p.outputs.push(v),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shader_s_interface_is_read_through_its_preprocessor() {
        let src = "#version 300 es\n#define N 4\n#define USE_MAP\nprecision highp float;\n// a comment: é\nstruct L { vec3 c; float i; };\n\
                   layout(location = 1) in vec3 position;\nin vec2 uv;\nuniform mat4 mvp;\nuniform L lights[N];\n#ifdef USE_MAP\nuniform sampler2D map;\n#else\nuniform sampler2D other;\n#endif\n\
                   layout(std140) uniform Block { mat4 view; vec4 tint; } blk;\nout vec2 vUv;\nvoid main() { vUv = uv; gl_Position = mvp * vec4(position, 1.0); }\n";
        let p = parse(src, true, true, &[]).unwrap();
        assert_eq!(p.version, 300);
        assert_eq!(p.inputs.iter().map(|v| (v.name.as_str(), v.ty, v.location)).collect::<Vec<_>>(), vec![("position", 0x8B51, Some(1)), ("uv", 0x8B50, None)]);
        assert_eq!(p.uniforms.iter().map(|v| (v.name.as_str(), v.array)).collect::<Vec<_>>(), vec![("mvp", None), ("lights", Some(4)), ("map", None)]);
        assert_eq!(p.blocks[0].name, "Block");
        assert_eq!(p.blocks[0].members.len(), 2);
        assert_eq!(p.varyings[0].name, "vUv");
        assert!(p.structs.contains_key("L"));
    }

    #[test]
    fn webgl_s_rules_on_sources_are_kept() {
        assert!(parse("void main() { float webgl_x = 1.0; }", true, false, &[]).is_err());
        assert!(parse("void main() { gl_FragColor = vec4(\"\"); }", false, false, &[]).is_err());
        assert!(parse("#version 300 es\nvoid main() {}", true, false, &[]).is_err());
        assert!(parse("#if 1\nvoid main() {}", true, false, &[]).is_err());
        assert!(parse("#if defined(GL_ES) && (2 + 3 * 4 == 14) && !defined(X)\nvoid main() {}\n#else\n#error no\n#endif", true, false, &[]).is_ok());
        assert!(parse(&format!("void main() {{ float {}; }}", "a".repeat(257)), true, false, &[]).is_err());
        assert!(check("void main() { float webgl_x = 1.0; }", false).is_err());
        assert!(check("// é in a comment\nvoid main() { float x = 1.0e5; }", false).is_ok());
        assert!(check("void main() { float x = 1.0; } // \u{0}", false).is_ok());
    }
}
