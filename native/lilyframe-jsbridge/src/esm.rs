//! ES modules for an engine whose embedding API has none (JavaScriptCore's C API, Hermes's C ABI): a module's source
//! rewritten into a classic script that hands its body to the module runtime (`esm.js`), which loads, links and runs
//! the graph as V8's and QuickJS's own loaders do, through the same hooks of the DOM (`__lily_resolve`,
//! `__lily_module_source`, `__lily_module_ahead`, `__lily_module_url`).
//!
//! What the rewrite keeps and what it does not:
//! - the module's statements as they are, at the same lines and columns (each `import` and `export` removed is blanked
//!   out, its line breaks kept; the runtime's call opens on the first line);
//! - the module is strict, its `this` undefined, top-level `await` allowed (its body is an async function's: one that
//!   awaits nothing runs to its end at once, as a module does);
//! - its exports are live: each is a getter of the namespace over the module's own binding;
//! - its imports are not: an imported name is a constant read from the namespace when the module starts, after its
//!   dependencies ran (their exports are final then, except in a cycle, where a binding not yet initialised throws as it
//!   would at its first use);
//! - `import(specifier)` and `import.meta` are the runtime's.
//!
//! A module is found by a tokenizer that knows the language's strings, templates, comments and regular expressions,
//! not by a parser: `import` and `export` declarations are only looked for at the top level, where they may be.

/// A module's source rewritten: the script to evaluate, and the specifiers it imports, in order, each once.
pub struct Rewritten {
    pub script: String,
    pub specifiers: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind {
    Name,
    Punct,
    Str,
    Template,
    Regex,
    Number,
    PrivateName,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Token {
    pub(crate) kind: Kind,
    pub(crate) start: usize,
    pub(crate) end: usize,
    /// Brackets, braces and parentheses open around it (a template's substitution counts as one).
    pub(crate) depth: u32,
}

/// The keywords after which a `/` starts a regular expression.
const BEFORE_REGEX: &[&str] = &[
    "return", "typeof", "instanceof", "in", "of", "new", "delete", "void", "throw", "case", "do", "else", "yield", "await", "extends",
];

fn is_id_start(c: char) -> bool {
    c == '$' || c == '_' || c == '\\' || c.is_alphabetic()
}

fn is_id_part(c: char) -> bool {
    is_id_start(c) || c.is_alphanumeric() || c == '\u{200c}' || c == '\u{200d}'
}

/// The source's tokens, comments and white space left out. Never fails: what it cannot read ends the list.
pub(crate) fn tokenize(src: &str) -> Vec<Token> {
    let b = src.as_bytes();
    let mut out: Vec<Token> = Vec::new();
    // Open brackets: '(' '[' '{' and 't' for a template's `${`.
    let mut stack: Vec<u8> = Vec::new();
    let mut i = 0usize;
    let n = b.len();
    let regex_allowed = |out: &Vec<Token>| -> bool {
        let Some(last) = out.last() else { return true };
        let text = &src[last.start..last.end];
        match last.kind {
            Kind::Name => BEFORE_REGEX.contains(&text),
            Kind::Punct => !matches!(text, ")" | "]" | "++" | "--"),
            // A template's part that opens a substitution: an expression starts.
            Kind::Template => text.ends_with("${"),
            _ => false,
        }
    };
    // Scans a template from just after its backquote (or after the `}` ending a substitution): its end, and whether it
    // stopped at a `${`.
    let template = |mut i: usize| -> (usize, bool) {
        while i < n {
            match b[i] {
                b'\\' => i += 2,
                b'`' => return (i + 1, false),
                b'$' if i + 1 < n && b[i + 1] == b'{' => return (i + 2, true),
                _ => i += 1,
            }
        }
        (n, false)
    };
    while i < n {
        let c = b[i];
        // White space and line breaks (ASCII, and the rest of Unicode's, as characters).
        if c == b' ' || c == b'\t' || c == b'\n' || c == b'\r' || c == 0x0b || c == 0x0c {
            i += 1;
            continue;
        }
        if c >= 0x80 {
            let ch = src[i..].chars().next().unwrap();
            if ch.is_whitespace() || ch == '\u{feff}' {
                i += ch.len_utf8();
                continue;
            }
        }
        let depth = stack.len() as u32;
        // Comments.
        if c == b'/' && i + 1 < n && b[i + 1] == b'/' {
            while i < n && b[i] != b'\n' && b[i] != b'\r' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && i + 1 < n && b[i + 1] == b'*' {
            i = src[i + 2..].find("*/").map_or(n, |p| i + 2 + p + 2);
            continue;
        }
        // A hashbang, on the first line only.
        if c == b'#' && i == 0 && n > 1 && b[1] == b'!' {
            while i < n && b[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        let start = i;
        if c == b'"' || c == b'\'' {
            i += 1;
            while i < n && b[i] != c && b[i] != b'\n' {
                i += if b[i] == b'\\' { 2 } else { 1 };
            }
            i = (i + 1).min(n);
            out.push(Token { kind: Kind::Str, start, end: i, depth });
            continue;
        }
        if c == b'`' {
            let (end, open) = template(i + 1);
            i = end;
            if open {
                stack.push(b't');
            }
            out.push(Token { kind: Kind::Template, start, end: i, depth });
            continue;
        }
        if c == b'/' && regex_allowed(&out) {
            i += 1;
            let mut class = false;
            while i < n {
                match b[i] {
                    b'\\' => i += 2,
                    b'[' => {
                        class = true;
                        i += 1
                    }
                    b']' => {
                        class = false;
                        i += 1
                    }
                    b'/' if !class => {
                        i += 1;
                        break;
                    }
                    b'\n' | b'\r' => break,
                    _ => i += 1,
                }
            }
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'_' || b[i] == b'$') {
                i += 1;
            }
            out.push(Token { kind: Kind::Regex, start, end: i.min(n), depth });
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && i + 1 < n && b[i + 1].is_ascii_digit()) {
            i += 1;
            while i < n && (b[i].is_ascii_alphanumeric() || b[i] == b'.' || b[i] == b'_' || ((b[i] == b'+' || b[i] == b'-') && matches!(b[i - 1], b'e' | b'E') && !src[start..i].starts_with("0x"))) {
                i += 1;
            }
            out.push(Token { kind: Kind::Number, start, end: i, depth });
            continue;
        }
        let ch = src[i..].chars().next().unwrap();
        if is_id_start(ch) || c == b'#' {
            let private = c == b'#';
            i += ch.len_utf8();
            while i < n {
                let ch = src[i..].chars().next().unwrap();
                if ch == '\\' {
                    // (The character after it, of any length: `a\é` is not JavaScript, and must not end the program.)
                    i += 1 + src[i + 1..].chars().next().map_or(0, char::len_utf8);
                    continue;
                }
                if !is_id_part(ch) {
                    break;
                }
                i += ch.len_utf8();
            }
            out.push(Token { kind: if private { Kind::PrivateName } else { Kind::Name }, start, end: i.min(n), depth });
            continue;
        }
        // Punctuators: brackets tracked, the rest by their longest form.
        match c {
            b'(' | b'[' | b'{' => {
                stack.push(c);
                i += 1;
                out.push(Token { kind: Kind::Punct, start, end: i, depth });
            }
            b')' | b']' => {
                stack.pop();
                i += 1;
                out.push(Token { kind: Kind::Punct, start, end: i, depth: stack.len() as u32 });
            }
            b'}' => {
                if stack.last() == Some(&b't') {
                    stack.pop();
                    // The template goes on after its substitution.
                    let (end, open) = template(i + 1);
                    i = end;
                    if open {
                        stack.push(b't');
                    }
                    out.push(Token { kind: Kind::Template, start, end: i, depth: stack.len() as u32 });
                } else {
                    stack.pop();
                    i += 1;
                    out.push(Token { kind: Kind::Punct, start, end: i, depth: stack.len() as u32 });
                }
            }
            _ => {
                const LONG: &[&str] = &[
                    ">>>=", "...", "===", "!==", "**=", "<<=", ">>=", ">>>", "&&=", "||=", "??=", "=>", "==", "!=", "<=", ">=", "&&", "||", "??", "?.",
                    "++", "--", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "<<", ">>", "**",
                ];
                let rest = &src[i..];
                let len = LONG.iter().find(|p| rest.starts_with(**p)).map_or(ch.len_utf8(), |p| p.len());
                i += len;
                out.push(Token { kind: Kind::Punct, start, end: i, depth });
            }
        }
    }
    out
}

/// A string literal's value (the module specifiers and export names it may hold: escapes of the common kinds). One not
/// closed ends with its line or the source; a token that is no string is itself.
fn string_value(lit: &str) -> String {
    let inner = match lit.strip_prefix(['"', '\'', '`']) {
        Some(inner) => inner.strip_suffix(['"', '\'', '`', '\n']).unwrap_or(inner),
        None => lit,
    };
    let mut out = String::new();
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('u') => {
                let rest: String = chars.clone().collect();
                let (code, used) = if let Some(r) = rest.strip_prefix('{') {
                    let end = r.find('}').unwrap_or(0);
                    (u32::from_str_radix(&r[..end], 16).ok(), end + 2)
                } else {
                    (u32::from_str_radix(rest.get(..4).unwrap_or(""), 16).ok(), 4)
                };
                if let Some(ch) = code.and_then(char::from_u32) {
                    out.push(ch);
                }
                for _ in 0..used {
                    chars.next();
                }
            }
            Some('\n') => {}
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

fn quote(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\u{2028}' => out.push_str("\\u2028"),
            '\u{2029}' => out.push_str("\\u2029"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// What the rewrite gathers while it reads the module's declarations.
#[derive(Default)]
struct Module {
    specifiers: Vec<String>,
    /// `const <local> = <namespace>[.<name>]`: what each import binds.
    bindings: Vec<(String, usize, Option<String>)>,
    /// Exported name -> the expression its getter returns.
    exports: Vec<(String, String)>,
    /// `export * from`: the dependencies whose names are exported too.
    stars: Vec<usize>,
    /// Spans of the source blanked out, and spans replaced by a text of the same line count.
    cuts: Vec<(usize, usize, String)>,
}

impl Module {
    fn dependency(&mut self, specifier: String) -> usize {
        match self.specifiers.iter().position(|s| *s == specifier) {
            Some(i) => i,
            None => {
                self.specifiers.push(specifier);
                self.specifiers.len() - 1
            }
        }
    }
}

/// An export's or an import's name as written: an identifier, or a string (`export { x as "a-b" }`).
fn name_of(src: &str, t: &Token) -> String {
    let text = &src[t.start..t.end];
    if t.kind == Kind::Str { string_value(text) } else { text.to_string() }
}

/// Rewrites a module's source into the script that defines it (`name`: its name in the graph).
pub fn rewrite(src: &str, name: &str) -> Rewritten {
    let tokens = tokenize(src);
    let text = |t: &Token| &src[t.start..t.end];
    let mut m = Module::default();
    let mut i = 0usize;
    while i < tokens.len() {
        let t = tokens[i];
        let prev_dot = i > 0 && matches!(text(&tokens[i - 1]), "." | "?.");
        if t.kind != Kind::Name || prev_dot {
            i += 1;
            continue;
        }
        let word = text(&t);
        let next = tokens.get(i + 1).map(|n| text(n)).unwrap_or("");
        // import(...) and import.meta, at any depth.
        if word == "import" && next == "(" {
            m.cuts.push((t.start, t.end, "__lily_import".into()));
            i += 1;
            continue;
        }
        if word == "import" && next == "." {
            if let Some(meta) = tokens.get(i + 2)
                && text(meta) == "meta"
            {
                m.cuts.push((t.start, meta.end, "__lily_meta".into()));
                i += 3;
                continue;
            }
        }
        if t.depth != 0 {
            i += 1;
            continue;
        }
        if word == "import" {
            i = import_declaration(src, &tokens, i, &mut m);
            continue;
        }
        if word == "export" {
            i = export_declaration(src, &tokens, i, &mut m);
            continue;
        }
        i += 1;
    }
    // The body, with its cuts applied (each cut keeps the line breaks it removes).
    m.cuts.sort_by_key(|c| c.0);
    let mut body = String::with_capacity(src.len() + 256);
    let mut at = 0usize;
    for (start, end, with) in &m.cuts {
        if *start < at {
            continue;
        }
        body.push_str(&src[at..*start]);
        body.push_str(with);
        for ch in src[*start..*end].chars() {
            if ch == '\n' {
                body.push('\n');
            }
        }
        at = *end;
    }
    body.push_str(&src[at..]);
    // The head, on the first line.
    let deps: Vec<String> = m.specifiers.iter().map(|s| quote(s)).collect();
    let getters: Vec<String> = m.exports.iter().map(|(k, v)| format!("{}: function () {{ return {v}; }}", quote(k))).collect();
    let stars: Vec<String> = m.stars.iter().map(|s| s.to_string()).collect();
    let imports: Vec<String> = m
        .bindings
        .iter()
        .map(|(local, dep, imported)| match imported {
            Some(n) => format!("const {local} = __lily_ns[{dep}][{}];", quote(n)),
            None => format!("const {local} = __lily_ns[{dep}];"),
        })
        .collect();
    let mut script = String::with_capacity(body.len() + 512);
    script.push_str(&format!(
        "__lily_esm.define({}, [{}], async function (__lily_x, __lily_ns, __lily_import, __lily_meta) {{ \"use strict\"; try {{ __lily_x({{{}}}, [{}]); {} ",
        quote(name),
        deps.join(", "),
        getters.join(", "),
        stars.join(", "),
        imports.join(" ")
    ));
    script.push_str(&body);
    script.push_str("\n;__lily_x(null); } catch (__lily_e) { __lily_x(__lily_e, true); throw __lily_e; } });");
    Rewritten { script, specifiers: m.specifiers }
}

/// The token after a statement's end at the top level: past a `;` there, or at the next token on another line that is
/// not the module specifier's attributes (`with {...}`).
fn statement_end(src: &str, tokens: &[Token], mut i: usize) -> (usize, usize) {
    // `with { type: 'json' }` / `assert { ... }`
    if let Some(t) = tokens.get(i)
        && matches!(&src[t.start..t.end], "with" | "assert")
        && tokens.get(i + 1).is_some_and(|n| &src[n.start..n.end] == "{")
    {
        i += 2;
        while i < tokens.len() && !(tokens[i].depth == 0 && &src[tokens[i].start..tokens[i].end] == "}") {
            i += 1;
        }
        i += 1;
    }
    if let Some(t) = tokens.get(i)
        && &src[t.start..t.end] == ";"
    {
        return (t.end, i + 1);
    }
    let end = tokens.get(i.saturating_sub(1)).map_or(src.len(), |t| t.end);
    (end, i)
}

/// `import ...;` at token `i`: its bindings and dependency gathered, its text cut. The index after it.
fn import_declaration(src: &str, tokens: &[Token], i: usize, m: &mut Module) -> usize {
    let text = |k: usize| tokens.get(k).map_or("", |t| &src[t.start..t.end]);
    let start = tokens[i].start;
    let mut k = i + 1;
    // import "x";
    if tokens.get(k).is_some_and(|t| t.kind == Kind::Str) {
        let dep = m.dependency(string_value(text(k)));
        let _ = dep;
        let (end, next) = statement_end(src, tokens, k + 1);
        m.cuts.push((start, end, String::new()));
        return next;
    }
    let mut pending: Vec<(String, Option<String>)> = Vec::new();
    // A default binding.
    if tokens.get(k).is_some_and(|t| t.kind == Kind::Name) {
        pending.push((text(k).to_string(), Some("default".into())));
        k += 1;
        if text(k) == "," {
            k += 1;
        }
    }
    if text(k) == "*" {
        // * as ns
        pending.push((text(k + 2).to_string(), None));
        k += 3;
    } else if text(k) == "{" {
        k += 1;
        while k < tokens.len() && text(k) != "}" {
            let imported = name_of(src, &tokens[k]);
            let local = if text(k + 1) == "as" {
                k += 2;
                text(k).to_string()
            } else {
                imported.clone()
            };
            pending.push((local, Some(imported)));
            k += 1;
            if text(k) == "," {
                k += 1;
            }
        }
        k += 1;
    }
    // from "x"
    if text(k) == "from" {
        k += 1;
    }
    let dep = m.dependency(tokens.get(k).map(|t| string_value(&src[t.start..t.end])).unwrap_or_default());
    for (local, imported) in pending {
        m.bindings.push((local, dep, imported));
    }
    let (end, next) = statement_end(src, tokens, k + 1);
    m.cuts.push((start, end, String::new()));
    next
}

/// `export ...` at token `i`. The index after what it cut.
fn export_declaration(src: &str, tokens: &[Token], i: usize, m: &mut Module) -> usize {
    let text = |k: usize| tokens.get(k).map_or("", |t| &src[t.start..t.end]);
    let t = tokens[i];
    let k = i + 1;
    match text(k) {
        // export * from "x"; export * as ns from "x";
        "*" => {
            let start = t.start;
            let (as_name, mut j) = if text(k + 1) == "as" { (Some(name_of(src, &tokens[k + 2])), k + 3) } else { (None, k + 1) };
            if text(j) == "from" {
                j += 1;
            }
            let dep = m.dependency(tokens.get(j).map(|t| string_value(&src[t.start..t.end])).unwrap_or_default());
            match as_name {
                Some(n) => m.exports.push((n, format!("__lily_ns[{dep}]"))),
                None => m.stars.push(dep),
            }
            let (end, next) = statement_end(src, tokens, j + 1);
            m.cuts.push((start, end, String::new()));
            next
        }
        // export { a, b as c } [from "x"];
        "{" => {
            let start = t.start;
            let mut j = k + 1;
            let mut pairs: Vec<(String, String)> = Vec::new();
            while j < tokens.len() && text(j) != "}" {
                let local = name_of(src, &tokens[j]);
                let exported = if text(j + 1) == "as" {
                    j += 2;
                    name_of(src, &tokens[j])
                } else {
                    local.clone()
                };
                pairs.push((local, exported));
                j += 1;
                if text(j) == "," {
                    j += 1;
                }
            }
            j += 1;
            if text(j) == "from" {
                let dep = m.dependency(tokens.get(j + 1).map(|t| string_value(&src[t.start..t.end])).unwrap_or_default());
                for (local, exported) in pairs {
                    m.exports.push((exported, format!("__lily_ns[{dep}][{}]", quote(&local))));
                }
                let (end, next) = statement_end(src, tokens, j + 2);
                m.cuts.push((start, end, String::new()));
                return next;
            }
            for (local, exported) in pairs {
                m.exports.push((exported, local));
            }
            let (end, next) = statement_end(src, tokens, j);
            m.cuts.push((start, end, String::new()));
            next
        }
        "default" => {
            let after = k + 1;
            let word = text(after);
            let (named, at) = match word {
                "function" | "class" => (after, after),
                "async" if text(after + 1) == "function" => (after + 1, after),
                _ => (usize::MAX, after),
            };
            if named != usize::MAX {
                // function [*] name / class name: a declaration when named.
                let mut n = named + 1;
                if text(n) == "*" {
                    n += 1;
                }
                if tokens.get(n).is_some_and(|t| t.kind == Kind::Name) && !matches!(text(n), "extends") {
                    m.exports.push(("default".into(), text(n).to_string()));
                    m.cuts.push((t.start, tokens[at].start, String::new()));
                    return at;
                }
            }
            m.exports.push(("default".into(), "__lily_default".into()));
            m.cuts.push((t.start, tokens[at].start, "var __lily_default = ".into()));
            at
        }
        // export var|let|const ..., export [async] function [*] f, export class C
        word => {
            let after = k;
            let mut n = k;
            if word == "async" {
                n += 1;
            }
            match text(n) {
                "function" | "class" => {
                    n += 1;
                    if text(n) == "*" {
                        n += 1;
                    }
                    m.exports.push((text(n).to_string(), text(n).to_string()));
                }
                "var" | "let" | "const" => {
                    declared_names(src, tokens, n + 1, m);
                }
                _ => {}
            }
            m.cuts.push((t.start, tokens.get(after).map_or(t.end, |a| a.start), String::new()));
            after
        }
    }
}

/// The names a `var`/`let`/`const` declaration exports, its declarators from token `k`: identifiers, and the names in
/// a destructuring pattern; it ends at a `;` at its own level, or where no declarator follows a comma.
fn declared_names(src: &str, tokens: &[Token], mut k: usize, m: &mut Module) {
    let text = |k: usize| tokens.get(k).map_or("", |t| &src[t.start..t.end]);
    let base = tokens.get(k).map_or(0, |t| t.depth);
    loop {
        // One declarator: a name or a pattern.
        match text(k) {
            "{" | "[" => {
                let mut j = k + 1;
                while j < tokens.len() && tokens[j].depth > base {
                    // In a pattern, a name followed by ',' '}' ']' or '=' (a default) is bound; `a: b` binds b.
                    let t = tokens[j];
                    let follow = text(j + 1);
                    if t.kind == Kind::Name && matches!(follow, "," | "}" | "]" | "=") && text(j.saturating_sub(1)) != "." {
                        let prev = text(j.saturating_sub(1));
                        if prev != "=" || tokens[j - 1].depth > base + 1 {
                            m.exports.push((src[t.start..t.end].to_string(), src[t.start..t.end].to_string()));
                        }
                    }
                    j += 1;
                }
                k = j + 1;
            }
            _ => {
                if tokens.get(k).is_some_and(|t| t.kind == Kind::Name) {
                    m.exports.push((text(k).to_string(), text(k).to_string()));
                }
                k += 1;
            }
        }
        // Its initializer, to the next ',' or ';' at the declaration's level.
        while k < tokens.len() && !(tokens[k].depth == base && matches!(text(k), "," | ";")) {
            // A statement on the next line ends a declaration without a ';' only where a new one starts.
            if tokens[k].depth == base && k > 0 && src[tokens[k - 1].end..tokens[k].start].contains('\n') && matches!(text(k), "export" | "import" | "function" | "class" | "const" | "let" | "var" | "if" | "for" | "while" | "return")
            {
                return;
            }
            k += 1;
        }
        if text(k) != "," {
            return;
        }
        k += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(r: &Rewritten) -> &str {
        &r.script
    }

    #[test]
    fn imports_and_exports_of_a_bundle() {
        let r = rewrite("import a, { b as c, d } from './x.js';\nimport * as n from \"y\";\nvar z = a + c + d + n.q;\nexport { z as default, z };\n", "m.js");
        assert_eq!(r.specifiers, vec!["./x.js", "y"]);
        let s = body(&r);
        assert!(s.contains("const a = __lily_ns[0][\"default\"];"), "{s}");
        assert!(s.contains("const c = __lily_ns[0][\"b\"];"), "{s}");
        assert!(s.contains("const n = __lily_ns[1];"), "{s}");
        assert!(s.contains("\"default\": function () { return z; }"), "{s}");
        assert_eq!(s.lines().count(), 6, "{s}");
    }

    #[test]
    fn declarations_dynamic_import_and_meta() {
        let r = rewrite("export const a = 1, b = [2, 3];\nexport async function f() { return import('./y.js'); }\nexport default class K {}\nlet u = import.meta.url;\nexport let { p, q: r } = o;", "m");
        let s = body(&r);
        for name in ["\"a\"", "\"b\"", "\"f\"", "\"default\": function () { return K; }", "\"p\"", "\"r\""] {
            assert!(s.contains(name), "{name} in {s}");
        }
        assert!(s.contains("__lily_import('./y.js')"), "{s}");
        assert!(s.contains("__lily_meta.url"), "{s}");
        assert!(r.specifiers.is_empty());
    }

    #[test]
    fn strings_regexes_and_templates_are_not_read_as_code() {
        let r = rewrite("var s = 'import x from \"no\"'; var re = /export {a}/g; var t = `${ {import: 1}.import } export`;\nexport default 3 / 2;", "m");
        assert!(r.specifiers.is_empty());
        assert!(body(&r).contains("var __lily_default = 3 / 2;"), "{}", body(&r));
    }

    #[test]
    fn reexports() {
        let r = rewrite("export * from './a.js'; export * as b from './b.js'; export { c as d } from './a.js';", "m");
        assert_eq!(r.specifiers, vec!["./a.js", "./b.js"]);
        let s = body(&r);
        assert!(s.contains("[0])"), "{s}");
        assert!(s.contains("\"b\": function () { return __lily_ns[1]; }"), "{s}");
        assert!(s.contains("\"d\": function () { return __lily_ns[0][\"c\"]; }"), "{s}");
    }

    /// What is not JavaScript is read to its end all the same, whatever its characters: the script then says its error.
    #[test]
    fn no_character_is_cut() {
        assert_eq!(rewrite("import 'é", "m").specifiers, vec!["é"]);
        assert_eq!(rewrite("import '画\nvar a;", "m").specifiers, vec!["画"]);
        assert_eq!(rewrite("import '", "m").specifiers, vec![""]);
        assert_eq!(rewrite("import '\\é.js';", "m").specifiers, vec!["é.js"]);
        for source in ["var a\\é = 1; export { a };", "a\\画", "a\\", "#\\é", "import a from é;", "export * from 画", "export { a } from é", "'\\é", "`\\é", "/\\é", "/[é", "1é", "é\\"] {
            for end in source.char_indices().map(|(i, _)| i).chain([source.len()]) {
                rewrite(&source[..end], "é");
            }
        }
    }
}
