//! `froglight <page> --test file.flet`: the page tested in the process, through an API named as Playwright's
//! (page.locator, getByRole, click, fill, expect(...).toHaveText, screenshot), with no browser and no JS engine for the
//! test itself: the test file is read here, its locators resolved on the page's nodes and boxes, its input sent as the
//! user's (main.rs's scripted_click, scripted_key), its assertions retried each frame up to a timeout on the capture's
//! virtual clock, its screenshots the engine's own framebuffer.
//!
//! The file is a subset of Froglet's syntax that is also Playwright's: `test("name") { … }` or
//! `test("name", async ({ page }) => { … });`, chained calls, strings, numbers, `{ name: "…" }`, `const x = …;`;
//! `await` is accepted and ignored (every line waits on its own, as Playwright's locators do).

use lilyframe_host::page::{Control, Node};
use lilyframe_host::view::View;

/// What the driver asks main.rs to do for it, with the page's scripts and the engine it holds.
pub enum Do {
    /// Pointer moved, then pressed and released `count` times there (window coordinates), with this button.
    Click(f32, f32, u32, u32),
    Move(f32, f32),
    /// A key or a chord, named as Playwright names them ("Enter", "Control+A", "ArrowDown").
    Press(String),
    /// Text typed character after character.
    Type(String),
    /// The framebuffer saved there, cropped to a window rectangle (x, y, w, h) when given.
    Screenshot(String, Option<(f32, f32, f32, f32)>),
    Viewport(f32, f32),
    /// The page opened again from its source, a fresh context for the next test (Playwright's new context): a new
    /// view, a new JS world, nothing kept from the test before.
    Reload,
    /// All tests ran: the process ends with this code (a test server waits for the next file instead).
    Exit(i32),
}

// ---------------------------------------------------------------- reading the file

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Id(String),
    Str(String),
    Num(f64),
    P(char),
    Arrow,
}

fn lex(src: &str) -> Result<Vec<(Tok, usize)>, String> {
    let b: Vec<char> = src.chars().collect();
    let (mut i, mut line, mut out) = (0, 1, Vec::new());
    while i < b.len() {
        let c = b[i];
        if c == '\n' {
            line += 1;
            i += 1;
        } else if c.is_whitespace() {
            i += 1;
        } else if c == '/' && b.get(i + 1) == Some(&'/') {
            while i < b.len() && b[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && b.get(i + 1) == Some(&'*') {
            i += 2;
            while i + 1 < b.len() && !(b[i] == '*' && b[i + 1] == '/') {
                line += (b[i] == '\n') as usize;
                i += 1;
            }
            i += 2;
        } else if c == '"' || c == '\'' || c == '`' {
            let mut s = String::new();
            i += 1;
            while i < b.len() && b[i] != c {
                if b[i] == '\\' && i + 1 < b.len() {
                    i += 1;
                    s.push(match b[i] {
                        'n' => '\n',
                        't' => '\t',
                        o => o,
                    });
                } else {
                    s.push(b[i]);
                }
                i += 1;
            }
            if i >= b.len() {
                return Err(format!("line {line}: a string is not closed"));
            }
            i += 1;
            out.push((Tok::Str(s), line));
        } else if c.is_ascii_digit() || (c == '-' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let start = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.' || b[i] == '_') {
                i += 1;
            }
            let text: String = b[start..i].iter().filter(|&&c| c != '_').collect();
            out.push((Tok::Num(text.parse().map_err(|_| format!("line {line}: bad number {text}"))?), line));
        } else if c.is_alphabetic() || c == '_' || c == '$' {
            let start = i;
            while i < b.len() && (b[i].is_alphanumeric() || b[i] == '_' || b[i] == '$') {
                i += 1;
            }
            out.push((Tok::Id(b[start..i].iter().collect()), line));
        } else if c == '=' && b.get(i + 1) == Some(&'>') {
            out.push((Tok::Arrow, line));
            i += 2;
        } else if "(){}[].,;:=".contains(c) {
            out.push((Tok::P(c), line));
            i += 1;
        } else {
            return Err(format!("line {line}: unexpected '{c}'"));
        }
    }
    Ok(out)
}

#[derive(Clone, Debug)]
enum Value {
    Str(String),
    Num(f64),
    Bool(bool),
    Obj(Vec<(String, Value)>),
    /// `a.b(x).c`: each segment's name and its arguments when called.
    Chain(Vec<(String, Option<Vec<Value>>)>),
}

impl Value {
    fn str(&self) -> Option<&str> {
        if let Value::Str(s) = self { Some(s) } else { None }
    }
    fn num(&self) -> Option<f64> {
        if let Value::Num(n) = self { Some(*n) } else { None }
    }
    fn field(&self, name: &str) -> Option<&Value> {
        if let Value::Obj(f) = self { f.iter().find(|(k, _)| k == name).map(|(_, v)| v) } else { None }
    }
}

struct Parser {
    t: Vec<(Tok, usize)>,
    i: usize,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.t.get(self.i).map(|(t, _)| t)
    }
    fn line(&self) -> usize {
        self.t.get(self.i).or(self.t.last()).map(|(_, l)| *l).unwrap_or(0)
    }
    fn eat(&mut self, p: char) -> bool {
        if self.peek() == Some(&Tok::P(p)) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn want(&mut self, p: char) -> Result<(), String> {
        if self.eat(p) { Ok(()) } else { Err(format!("line {}: '{p}' expected, found {:?}", self.line(), self.peek())) }
    }
    fn id(&mut self) -> Option<String> {
        if let Some(Tok::Id(s)) = self.peek() {
            let s = s.clone();
            self.i += 1;
            Some(s)
        } else {
            None
        }
    }

    fn args(&mut self) -> Result<Vec<Value>, String> {
        let mut v = Vec::new();
        while !self.eat(')') {
            v.push(self.value()?);
            if !self.eat(',') {
                self.want(')')?;
                break;
            }
        }
        Ok(v)
    }

    fn value(&mut self) -> Result<Value, String> {
        if let Some(Tok::Id(w)) = self.peek()
            && w == "await"
        {
            self.i += 1;
        }
        match self.peek().cloned() {
            Some(Tok::Str(s)) => {
                self.i += 1;
                Ok(Value::Str(s))
            }
            Some(Tok::Num(n)) => {
                self.i += 1;
                Ok(Value::Num(n))
            }
            Some(Tok::P('{')) => {
                self.i += 1;
                let mut f = Vec::new();
                while !self.eat('}') {
                    let k = match self.peek().cloned() {
                        Some(Tok::Id(k)) | Some(Tok::Str(k)) => k,
                        t => return Err(format!("line {}: a field name expected, found {t:?}", self.line())),
                    };
                    self.i += 1;
                    self.want(':')?;
                    f.push((k, self.value()?));
                    if !self.eat(',') {
                        self.want('}')?;
                        break;
                    }
                }
                Ok(Value::Obj(f))
            }
            Some(Tok::Id(first)) => {
                self.i += 1;
                if first == "true" || first == "false" {
                    return Ok(Value::Bool(first == "true"));
                }
                let mut chain = vec![(first, None)];
                loop {
                    if self.eat('(') {
                        let a = self.args()?;
                        chain.last_mut().unwrap().1 = Some(a);
                    } else if self.eat('.') {
                        let name = self.id().ok_or_else(|| format!("line {}: a name expected after '.'", self.line()))?;
                        chain.push((name, None));
                    } else {
                        break;
                    }
                }
                Ok(Value::Chain(chain))
            }
            t => Err(format!("line {}: a value expected, found {t:?}", self.line())),
        }
    }

    /// Skips `, async ({ page }) =>` up to the body's `{`.
    fn skip_to_body(&mut self) -> Result<(), String> {
        // Froglet's form: `test("name") {`.
        if self.eat(')') {
            return if self.peek() == Some(&Tok::P('{')) { Ok(()) } else { Err(format!("line {}: '{{' expected", self.line())) };
        }
        while let Some(t) = self.peek() {
            if *t == Tok::Arrow {
                self.i += 1;
                return if self.peek() == Some(&Tok::P('{')) { Ok(()) } else { Err(format!("line {}: '{{' expected", self.line())) };
            }
            self.i += 1;
        }
        Err("a test without a body".into())
    }

    fn block(&mut self, vars: &mut Vec<(String, Value)>) -> Result<Vec<(Value, usize)>, String> {
        self.want('{')?;
        let mut out = Vec::new();
        while !self.eat('}') {
            if self.peek().is_none() {
                return Err("a block is not closed".into());
            }
            if self.eat(';') {
                continue;
            }
            let line = self.line();
            if let Some(Tok::Id(k)) = self.peek()
                && (k == "const" || k == "let" || k == "var" || k == "val")
            {
                self.i += 1;
                let name = self.id().ok_or_else(|| format!("line {line}: a name expected"))?;
                if self.eat(':') {
                    self.id();
                }
                self.want('=')?;
                let v = substitute(self.value()?, vars);
                vars.push((name, v));
                continue;
            }
            out.push((substitute(self.value()?, vars), line));
        }
        Ok(out)
    }
}

/// A chain whose root is a variable gets the variable's chain in front of it.
fn substitute(v: Value, vars: &[(String, Value)]) -> Value {
    match v {
        Value::Chain(mut c) => {
            if c[0].1.is_none()
                && let Some((_, Value::Chain(base))) = vars.iter().rev().find(|(n, _)| *n == c[0].0)
            {
                let mut whole = base.clone();
                whole.extend(c.drain(1..));
                return Value::Chain(whole);
            }
            Value::Chain(
                c.into_iter().map(|(n, a)| (n, a.map(|a| a.into_iter().map(|x| substitute(x, vars)).collect()))).collect(),
            )
        }
        Value::Obj(f) => Value::Obj(f.into_iter().map(|(k, x)| (k, substitute(x, vars))).collect()),
        o => o,
    }
}

struct Test {
    name: String,
    body: Vec<(Value, usize)>,
}

fn parse(src: &str) -> Result<Vec<Test>, String> {
    let mut p = Parser { t: lex(src)?, i: 0 };
    let mut tests = Vec::new();
    let mut vars = Vec::new();
    while p.peek().is_some() {
        if p.eat(';') {
            continue;
        }
        match p.id().as_deref() {
            Some("import") => {
                while p.peek().is_some() && !p.eat(';') {
                    p.i += 1;
                }
            }
            Some("test") => {
                // test.describe("group", () => { … }) is read as its tests.
                if p.eat('.') {
                    let what = p.id().unwrap_or_default();
                    if what != "describe" {
                        return Err(format!("line {}: test.{what} is not supported", p.line()));
                    }
                    p.want('(')?;
                    if let Some(Tok::Str(_)) = p.peek() {
                        p.i += 1;
                    }
                    p.skip_to_body()?;
                    p.want('{')?;
                    continue;
                }
                p.want('(')?;
                let name = match p.peek().cloned() {
                    Some(Tok::Str(s)) => s,
                    t => return Err(format!("line {}: a test name expected, found {t:?}", p.line())),
                };
                p.i += 1;
                p.skip_to_body()?;
                let body = p.block(&mut vars)?;
                p.eat(')');
                tests.push(Test { name, body });
            }
            // The end of a test.describe's body.
            None if p.eat('}') => {
                p.eat(')');
            }
            Some(other) => return Err(format!("line {}: `test(\"…\") {{ … }}` expected, found {other}", p.line())),
            None => return Err(format!("line {}: unexpected {:?}", p.line(), p.peek())),
        }
    }
    if tests.is_empty() {
        return Err("no test in the file".into());
    }
    Ok(tests)
}

// ---------------------------------------------------------------- locators

#[derive(Clone, Debug)]
enum Sel {
    Css(String),
    Text(String, bool),
    Role(String, Option<String>, bool),
    Label(String, bool),
    Placeholder(String, bool),
    TestId(String),
    HasText(String),
}

#[derive(Clone, Debug)]
enum Pick {
    All,
    Nth(i64),
}

#[derive(Clone, Debug)]
struct Locator {
    sels: Vec<Sel>,
    pick: Pick,
}

impl std::fmt::Display for Locator {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        for s in &self.sels {
            match s {
                Sel::Css(c) => write!(f, "locator({c:?})")?,
                Sel::Text(t, _) => write!(f, "getByText({t:?})")?,
                Sel::Role(r, n, _) => write!(f, "getByRole({r:?}{})", n.as_ref().map(|n| format!(", {{ name: {n:?} }}")).unwrap_or_default())?,
                Sel::Label(t, _) => write!(f, "getByLabel({t:?})")?,
                Sel::Placeholder(t, _) => write!(f, "getByPlaceholder({t:?})")?,
                Sel::TestId(t) => write!(f, "getByTestId({t:?})")?,
                Sel::HasText(t) => write!(f, "filter({{ hasText: {t:?} }})")?,
            }
        }
        if let Pick::Nth(n) = self.pick {
            write!(f, ".nth({n})")?;
        }
        Ok(())
    }
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn text_matches(have: &str, want: &str, exact: bool) -> bool {
    let (h, w) = (norm(have), norm(want));
    if exact { h == w } else { h.to_lowercase().contains(&w.to_lowercase()) }
}

/// The text a node holds, its descendants' in order (textContent), whitespace as written.
fn text_of(view: &View, n: usize) -> String {
    let mut s = String::new();
    let mut stack = vec![n];
    while let Some(m) = stack.pop() {
        let node = &view.page.nodes[m];
        if let Some(t) = &node.text {
            s.push_str(t);
        }
        if node.line_break {
            s.push('\n');
        }
        stack.extend(node.children.iter().rev());
    }
    s
}

fn is_element(view: &View, n: usize) -> bool {
    view.page.nodes[n].text.is_none()
}

fn tag(view: &View, n: usize) -> String {
    view.page.nodes[n].tag.as_deref().unwrap_or("").to_ascii_lowercase()
}

/// The ARIA role a node has, from its explicit `role` (kept in the label's place by no one yet: none) or its tag.
fn role_of(view: &View, n: usize) -> &'static str {
    let node = &view.page.nodes[n];
    match node.control {
        Control::Button => return "button",
        Control::TextField | Control::TextArea => return "textbox",
        Control::Checkbox => return "checkbox",
        Control::Radio => return "radio",
        Control::Select | Control::ListBox => return "combobox",
        Control::ListOption => return "option",
        Control::Range => return "slider",
        Control::Progress => return "progressbar",
        Control::Meter => return "meter",
        _ => {}
    }
    match tag(view, n).as_str() {
        "button" => "button",
        "a" if node.href.is_some() => "link",
        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => "heading",
        "img" => "img",
        "ul" | "ol" => "list",
        "li" => "listitem",
        "nav" => "navigation",
        "main" => "main",
        "header" => "banner",
        "footer" => "contentinfo",
        "table" => "table",
        "tr" => "row",
        "td" => "cell",
        "th" => "columnheader",
        "dialog" => "dialog",
        "textarea" => "textbox",
        "input" => "textbox",
        "select" => "combobox",
        _ => "",
    }
}

/// The accessible name: aria-label (the node's label), else for a field its label element, else its text.
fn name_of(view: &View, n: usize) -> String {
    let node = &view.page.nodes[n];
    if let Some(l) = node.label.as_deref().filter(|l| !l.is_empty()) {
        return l.to_owned();
    }
    if node.field.is_some()
        && let Some(id) = node.name.as_deref()
        && let Some(l) = (0..view.page.nodes.len()).find(|&m| {
            view.page.nodes[m].form.as_ref().is_some_and(|f| f.label_for.as_deref() == Some(id))
        })
    {
        return norm(&text_of(view, l));
    }
    norm(&text_of(view, n))
}

fn descendants(view: &View, of: usize, out: &mut Vec<usize>) {
    for &c in &view.page.nodes[of].children {
        out.push(c);
        descendants(view, c, out);
    }
}

/// One CSS-like part: `#id`, `tag`, `[name=value]`, `text=…`, `tag#id`; a space between parts goes down the tree.
fn css_matches(view: &View, n: usize, part: &str) -> bool {
    if !is_element(view, n) {
        return false;
    }
    let node = &view.page.nodes[n];
    if let Some(t) = part.strip_prefix("text=") {
        let t = t.trim_matches('"');
        return text_matches(&text_of(view, n), t, false)
            && !node.children.iter().any(|&c| is_element(view, c) && text_matches(&text_of(view, c), t, false));
    }
    let (head, attr) = match part.find('[') {
        Some(i) => (&part[..i], Some(part[i + 1..].trim_end_matches(']'))),
        None => (part, None),
    };
    let (tag_part, id_part) = match head.find('#') {
        Some(i) => (&head[..i], Some(&head[i + 1..])),
        None => (head, None),
    };
    if !tag_part.is_empty() && tag_part != "*" && tag(view, n) != tag_part.to_ascii_lowercase() {
        return false;
    }
    if let Some(id) = id_part
        && node.name.as_deref() != Some(id)
    {
        return false;
    }
    if let Some(a) = attr {
        let (k, v) = a.split_once('=').map(|(k, v)| (k.trim(), Some(v.trim().trim_matches(['"', '\''])))).unwrap_or((a.trim(), None));
        let have: Option<String> = match k {
            "id" | "data-testid" | "data-test-id" => node.name.as_deref().map(str::to_string),
            "name" => node.field.as_ref().map(|f| f.name.clone()).or_else(|| node.name.as_deref().map(str::to_string)),
            "href" => node.href.clone(),
            "aria-label" => node.label.clone(),
            "placeholder" => node.field.as_ref().map(|f| f.placeholder.clone()),
            "role" => Some(role_of(view, n).to_owned()),
            _ => None,
        };
        match (have, v) {
            (None, _) => return false,
            (Some(h), Some(v)) if h != v => return false,
            _ => {}
        }
    }
    true
}

/// A node whose name is its own tag. A compiled page names an element after its id, else after its tag
/// (lilyframe-compiler's build.rs): `<title>` is named "title", as `<h1 id="title">` is.
fn named_after_tag(node: &Node) -> bool {
    node.tag.as_deref().is_some_and(|t| node.name.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(t)))
}

/// Among nodes found by an id (`#title`, `[id=title]`, getByTestId), a real id wins over a tag that only stands for
/// one: `#title` is the `<h1 id="title">`, not the head's `<title>`. An element whose id is its own tag
/// (`<nav id="nav">`) is still found when no other element holds that id.
fn prefer_real_ids(nodes: &[Node], found: &mut Vec<usize>) {
    if found.iter().any(|&n| !named_after_tag(&nodes[n])) {
        found.retain(|&n| !named_after_tag(&nodes[n]));
    }
}

/// Whether a CSS part reads an id: `#x`, `tag#x`, `[id=x]`, `[data-testid=x]` (not `text=…`, whatever its text).
fn reads_id(part: &str) -> bool {
    if part.starts_with("text=") {
        return false;
    }
    let head = part.split('[').next().unwrap_or("");
    head.contains('#') || ["[id", "[data-testid", "[data-test-id"].iter().any(|a| part.contains(a))
}

fn resolve_one(view: &View, scope: &[usize], sel: &Sel) -> Vec<usize> {
    let mut pool = Vec::new();
    for &s in scope {
        descendants(view, s, &mut pool);
    }
    pool.sort_unstable();
    pool.dedup();
    let keep = |n: usize| -> bool {
        let node = &view.page.nodes[n];
        match sel {
            Sel::Css(_) => unreachable!(),
            Sel::TestId(id) => is_element(view, n) && node.name.as_deref() == Some(id),
            Sel::Role(role, name, exact) => {
                is_element(view, n) && role_of(view, n) == role && name.as_ref().is_none_or(|w| text_matches(&name_of(view, n), w, *exact))
            }
            Sel::Label(t, exact) => {
                is_element(view, n)
                    && (node.field.is_some() || node.control != Control::None)
                    && text_matches(&name_of(view, n), t, *exact)
                    && !name_of(view, n).is_empty()
            }
            Sel::Placeholder(t, exact) => node.field.as_ref().is_some_and(|f| text_matches(&f.placeholder, t, *exact)),
            // The innermost element whose text matches (Playwright's getByText).
            Sel::Text(t, exact) => {
                is_element(view, n)
                    && text_matches(&text_of(view, n), t, *exact)
                    && !node.children.iter().any(|&c| is_element(view, c) && text_matches(&text_of(view, c), t, *exact))
            }
            Sel::HasText(_) => unreachable!(),
        }
    };
    let mut found: Vec<usize> = pool.into_iter().filter(|&n| keep(n)).collect();
    if matches!(sel, Sel::TestId(_)) {
        prefer_real_ids(&view.page.nodes, &mut found);
    }
    found
}

fn resolve(view: &View, loc: &Locator) -> Vec<usize> {
    let mut found = vec![view.page.root()];
    let mut first = true;
    for sel in &loc.sels {
        found = match sel {
            Sel::HasText(t) => found.into_iter().filter(|&n| text_matches(&text_of(view, n), t, false)).collect(),
            Sel::Css(css) => {
                let mut scope = found.clone();
                if first {
                    // The root itself can match (`html`, `body`).
                    scope = vec![view.page.root()];
                }
                let mut cur = scope;
                let mut whole = Vec::new();
                for (k, part) in css.split_whitespace().enumerate() {
                    let mut pool = Vec::new();
                    for &s in &cur {
                        if k == 0 && first && css_matches(view, s, part) {
                            pool.push(s);
                        }
                        let mut d = Vec::new();
                        descendants(view, s, &mut d);
                        pool.extend(d.into_iter().filter(|&n| css_matches(view, n, part)));
                    }
                    pool.sort_unstable();
                    pool.dedup();
                    if reads_id(part) {
                        prefer_real_ids(&view.page.nodes, &mut pool);
                    }
                    cur = pool;
                    whole = cur.clone();
                }
                whole
            }
            _ => resolve_one(view, &found, sel),
        };
        first = false;
    }
    match loc.pick {
        Pick::All => found,
        Pick::Nth(i) => {
            let at = if i < 0 { found.len() as i64 + i } else { i };
            found.get(at.max(0) as usize).filter(|_| at >= 0).map(|&n| vec![n]).unwrap_or_default()
        }
    }
}

/// The node's box in window coordinates, None when it has no box or an empty one (not visible).
fn window_box(view: &View, n: usize) -> Option<(f32, f32, f32, f32)> {
    let b = view.doc.box_of(n)?;
    if b.width <= 0.0 || b.height <= 0.0 {
        return None;
    }
    let mut fixed = false;
    let mut m = Some(n);
    while let Some(k) = m {
        fixed |= view.page.nodes[k].fixed;
        m = view.page.nodes[k].parent;
    }
    let (sx, sy) = if fixed { (0.0, 0.0) } else { (view.scroll_x(), view.scroll_y()) };
    Some((view.bounds.x + b.x as f32 - sx, view.bounds.y + b.y as f32 - sy, b.width as f32, b.height as f32))
}

// ---------------------------------------------------------------- the driver

/// Frames an assertion or an action waits for its element (5 s at the capture's 60 frames a second).
const TIMEOUT_FRAMES: u64 = 300;

pub struct Driver {
    file: String,
    tests: Vec<Test>,
    test: usize,
    step: usize,
    /// The frame the current step started trying at.
    since: Option<u64>,
    /// No step before this frame (what an action needs to be laid out and drawn).
    resume_at: u64,
    /// A fill's later parts, sent one per frame.
    queue: Vec<Do>,
    failed: Vec<(String, String)>,
    passed: usize,
    test_started: std::time::Instant,
    started: std::time::Instant,
    timeout: u64,
    /// `--test-reporter jsonl`: one `PWTEST {json}` line per event, for the Studio (begin, pass, fail, attachment, end).
    json: bool,
    /// A fresh page for each test (`--test-isolation test`, the default) rather than one for the whole file.
    isolate: bool,
    /// The test whose fresh page was asked for (the first test has the page FrogLight opened).
    reloaded_for: Option<usize>,
    /// The client of a test server: every line goes to it too.
    sink: Option<std::net::TcpStream>,
}

/// A string as JSON writes it.
fn js(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

enum Outcome {
    /// Done: these to send, then wait this many frames.
    Done(Vec<Do>, u64),
    /// Not yet (the element missing, the assertion false): why, for the report at the timeout.
    Retry(String),
    Fail(String),
}

impl Driver {
    /// The tests of a file; `grep`: only those whose name holds it; `json`: events as JSON lines.
    pub fn load(path: &str, grep: Option<&str>, json: bool) -> Result<Driver, String> {
        let src = std::fs::read_to_string(path).map_err(|e| format!("{path}: {e}"))?;
        let mut tests = parse(&src).map_err(|e| format!("{path}: {e}"))?;
        if let Some(g) = grep {
            tests.retain(|t| t.name.contains(g));
        }
        let timeout = std::env::var("FROGLIGHT_TEST_TIMEOUT_FRAMES").ok().and_then(|v| v.parse().ok()).unwrap_or(TIMEOUT_FRAMES);
        Ok(Driver {
            file: path.to_owned(),
            tests,
            test: 0,
            step: 0,
            since: None,
            resume_at: 3,
            queue: Vec::new(),
            failed: Vec::new(),
            passed: 0,
            test_started: std::time::Instant::now(),
            started: std::time::Instant::now(),
            timeout,
            json,
            isolate: true,
            reloaded_for: Some(0),
            sink: None,
        })
    }

    /// A test server's driver: its lines go to the client, its first test on a fresh page too.
    pub fn serve_to(&mut self, sink: std::net::TcpStream) {
        self.sink = Some(sink);
        self.json = true;
        self.reloaded_for = None;
    }

    pub fn set_isolation(&mut self, isolate: bool) {
        self.isolate = isolate;
    }

    /// The page was opened again: its frames count from 0.
    pub fn reloaded(&mut self) {
        self.resume_at = 3;
        self.since = None;
    }

    /// A line for the person (and the test server's client).
    fn say(&mut self, line: &str) {
        println!("{line}");
        if let Some(s) = self.sink.as_mut() {
            use std::io::Write;
            if s.write_all(line.as_bytes()).and_then(|_| s.write_all(b"\n")).is_err() {
                self.sink = None;
            }
        }
    }

    /// A path of the test file relative to the test file's folder (as Playwright's are to its config's).
    fn beside(&self, path: &str) -> String {
        let p = std::path::Path::new(path);
        if p.is_absolute() {
            return path.to_owned();
        }
        match std::path::Path::new(&self.file).parent().filter(|d| !d.as_os_str().is_empty()) {
            Some(dir) => dir.join(p).to_string_lossy().into_owned(),
            None => path.to_owned(),
        }
    }

    /// `--test-list`: the tests, one line each (a JSON line with --test-reporter jsonl), the file not run.
    pub fn list(&self) {
        for (i, t) in self.tests.iter().enumerate() {
            let line = t.body.first().map(|b| b.1).unwrap_or(0);
            if self.json {
                println!("PWTEST {{\"event\":\"test\",\"index\":{i},\"name\":{},\"file\":{},\"line\":{line},\"steps\":{}}}", js(&t.name), js(&self.file), t.body.len());
            } else {
                println!("{i}\t{}\t{}:{line}", t.name, self.file);
            }
        }
    }

    fn event(&mut self, body: String) {
        if self.json {
            self.say(&format!("PWTEST {{{body}}}"));
        }
    }

    pub fn count(&self) -> usize {
        self.tests.len()
    }

    /// Called once a frame, after it is drawn: what to do now.
    pub fn tick(&mut self, view: &mut View, frame: u64) -> Vec<Do> {
        if !self.queue.is_empty() {
            self.resume_at = frame + 2;
            return vec![self.queue.remove(0)];
        }
        if frame < self.resume_at {
            return Vec::new();
        }
        if self.test == 0 && self.step == 0 && self.since.is_none() {
            self.started = std::time::Instant::now();
            self.test_started = self.started;
        }
        let Some(t) = self.tests.get(self.test) else { return vec![self.finish()] };
        let t_name = t.name.clone();
        if self.isolate && self.step == 0 && self.reloaded_for != Some(self.test) {
            self.reloaded_for = Some(self.test);
            return vec![Do::Reload];
        }
        if self.step == 0 && self.since.is_none() {
            self.event(format!("\"event\":\"begin\",\"index\":{},\"name\":{},\"file\":{}", self.test, js(&t_name), js(&self.file)));
        }
        let Some((stmt, line)) = self.tests[self.test].body.get(self.step).cloned() else {
            let ms = self.test_started.elapsed().as_secs_f64() * 1000.0;
            self.say(&format!("  ok  {t_name} ({ms:.0} ms)"));
            self.event(format!("\"event\":\"pass\",\"index\":{},\"name\":{},\"ms\":{ms:.1},\"file\":{}", self.test, js(&t_name), js(&self.file)));
            self.passed += 1;
            self.next_test();
            return Vec::new();
        };
        let since = *self.since.get_or_insert(frame);
        match self.run(view, &stmt) {
            Ok(Outcome::Done(mut out, wait)) => {
                self.step += 1;
                self.since = None;
                self.resume_at = frame + wait;
                if out.len() > 1 {
                    self.queue = out.split_off(1);
                }
                out
            }
            Ok(Outcome::Retry(why)) if frame - since < self.timeout => {
                let _ = why;
                Vec::new()
            }
            Ok(Outcome::Retry(why)) | Ok(Outcome::Fail(why)) | Err(why) => {
                let name = t_name;
                let msg = format!("{}:{line}: {why}", self.file);
                self.say(&format!("  ÉCHEC  {name}\n        {msg}"));
                // What the page looked like when it failed, beside the test file.
                let shot = format!("{}.{}.failure.bmp", self.file, self.test);
                let ms = self.test_started.elapsed().as_secs_f64() * 1000.0;
                self.event(format!(
                    "\"event\":\"fail\",\"index\":{},\"name\":{},\"ms\":{ms:.1},\"file\":{},\"line\":{line},\"message\":{},\"screenshot\":{}",
                    self.test,
                    js(&name),
                    js(&self.file),
                    js(&why),
                    js(&shot)
                ));
                self.failed.push((name, msg));
                self.next_test();
                vec![Do::Screenshot(shot, None)]
            }
        }
    }

    fn next_test(&mut self) {
        self.test += 1;
        self.step = 0;
        self.since = None;
        self.test_started = std::time::Instant::now();
    }

    fn finish(&mut self) -> Do {
        let ms = self.started.elapsed().as_secs_f64() * 1000.0;
        self.say(&format!(
            "froglight test: {} passed, {} failed, {} in all, {ms:.0} ms",
            self.passed,
            self.failed.len(),
            self.tests.len()
        ));
        self.event(format!(
            "\"event\":\"end\",\"passed\":{},\"failed\":{},\"total\":{},\"ms\":{ms:.1},\"file\":{}",
            self.passed,
            self.failed.len(),
            self.tests.len(),
            js(&self.file)
        ));
        Do::Exit(if self.failed.is_empty() { 0 } else { 1 })
    }

    fn locator(&self, chain: &[(String, Option<Vec<Value>>)]) -> Result<(Locator, usize), String> {
        let mut loc = Locator { sels: Vec::new(), pick: Pick::All };
        let mut k = 1;
        while let Some((name, args)) = chain.get(k) {
            let a = args.as_deref().unwrap_or(&[]);
            let s0 = || a.first().and_then(Value::str).map(str::to_owned).ok_or_else(|| format!("{name}: a string expected"));
            let exact = a.get(1).and_then(|o| o.field("exact")).is_some_and(|v| matches!(v, Value::Bool(true)));
            let sel = match name.as_str() {
                "locator" => {
                    let css = s0()?;
                    let mut sels = vec![Sel::Css(css)];
                    if let Some(t) = a.get(1).and_then(|o| o.field("hasText")).and_then(Value::str) {
                        sels.push(Sel::HasText(t.to_owned()));
                    }
                    loc.sels.extend(sels);
                    k += 1;
                    continue;
                }
                "getByText" => Sel::Text(s0()?, exact),
                "getByRole" => Sel::Role(
                    s0()?,
                    a.get(1).and_then(|o| o.field("name")).and_then(Value::str).map(str::to_owned),
                    exact,
                ),
                "getByLabel" => Sel::Label(s0()?, exact),
                "getByPlaceholder" => Sel::Placeholder(s0()?, exact),
                "getByTestId" => Sel::TestId(s0()?),
                "filter" => Sel::HasText(
                    a.first().and_then(|o| o.field("hasText")).and_then(Value::str).ok_or("filter: { hasText } expected")?.to_owned(),
                ),
                "first" => {
                    loc.pick = Pick::Nth(0);
                    k += 1;
                    continue;
                }
                "last" => {
                    loc.pick = Pick::Nth(-1);
                    k += 1;
                    continue;
                }
                "nth" => {
                    loc.pick = Pick::Nth(a.first().and_then(Value::num).ok_or("nth: a number expected")? as i64);
                    k += 1;
                    continue;
                }
                _ => break,
            };
            if !matches!(loc.pick, Pick::All) {
                // A locator after a pick narrows inside the picked element: kept simple, the pick applies at the end.
            }
            loc.sels.push(sel);
            k += 1;
        }
        if loc.sels.is_empty() {
            return Err(format!("a locator expected after page, found .{}", chain.get(1).map(|c| c.0.as_str()).unwrap_or("")));
        }
        Ok((loc, k))
    }

    /// The one element a locator names, actionable (Playwright's strictness: more than one is an error).
    fn target(&self, view: &mut View, loc: &Locator) -> Result<(usize, (f32, f32, f32, f32)), Outcome> {
        let found = resolve(view, loc);
        match found.len() {
            0 => return Err(Outcome::Retry(format!("{loc}: no element"))),
            1 => {}
            n => return Err(Outcome::Fail(format!("{loc}: {n} elements (strict mode: add .first() or narrow it)"))),
        }
        let n = found[0];
        let Some(mut b) = window_box(view, n) else { return Err(Outcome::Retry(format!("{loc}: not visible"))) };
        if view.page.nodes[n].disabled || view.page.nodes[n].field.as_ref().is_some_and(|f| f.disabled) {
            return Err(Outcome::Retry(format!("{loc}: disabled")));
        }
        // Scrolled into view, as Playwright does before acting.
        let h = view.bounds.h;
        let cy = b.1 + b.3 / 2.0;
        if cy < view.bounds.y || cy > view.bounds.y + h {
            let want = (view.scroll_y() + cy - view.bounds.y - h / 2.0).clamp(0.0, view.max_scroll_y());
            view.set_scroll_y(want);
            return Err(Outcome::Retry(format!("{loc}: scrolled into view")));
        }
        b = window_box(view, n).unwrap_or(b);
        Ok((n, b))
    }

    fn run(&mut self, view: &mut View, stmt: &Value) -> Result<Outcome, String> {
        let Value::Chain(chain) = stmt else { return Err("a statement expected".into()) };
        let root = chain[0].0.as_str();
        match root {
            "page" => self.page_call(view, chain),
            "expect" => self.expect(view, chain),
            _ => Err(format!("`{root}` is not known here (page, expect)")),
        }
    }

    fn page_call(&mut self, view: &mut View, chain: &[(String, Option<Vec<Value>>)]) -> Result<Outcome, String> {
        let name = chain.get(1).map(|c| c.0.as_str()).unwrap_or("");
        let a = chain.get(1).and_then(|c| c.1.clone()).unwrap_or_default();
        let s = |i: usize| a.get(i).and_then(Value::str).map(str::to_owned);
        let n = |i: usize| a.get(i).and_then(Value::num);
        match name {
            "goto" => {
                // The page FrogLight opened; another page would start FrogLight again (main.rs navigate).
                Ok(Outcome::Done(Vec::new(), 1))
            }
            "waitForTimeout" => Ok(Outcome::Done(Vec::new(), (n(0).unwrap_or(0.0) / 1000.0 * 60.0).ceil() as u64 + 1)),
            "waitForLoadState" | "bringToFront" => Ok(Outcome::Done(Vec::new(), 1)),
            "setViewportSize" => {
                let o = a.first().ok_or("setViewportSize({ width, height })")?;
                let w = o.field("width").and_then(Value::num).ok_or("width expected")? as f32;
                let h = o.field("height").and_then(Value::num).ok_or("height expected")? as f32;
                Ok(Outcome::Done(vec![Do::Viewport(w, h)], 3))
            }
            "screenshot" => {
                let path = s(0).or_else(|| a.first().and_then(|o| o.field("path")).and_then(Value::str).map(str::to_owned)).ok_or("screenshot: a path")?;
                Ok(Outcome::Done(vec![Do::Screenshot(self.beside(&path), None)], 1))
            }
            "mouse" | "keyboard" => {
                let (verb, args) = chain.get(2).cloned().ok_or("page.mouse / page.keyboard: a method expected")?;
                let args = args.unwrap_or_default();
                let f = |i: usize| args.get(i).and_then(Value::num).map(|v| v as f32);
                let t = |i: usize| args.get(i).and_then(Value::str).map(str::to_owned);
                Ok(match (name, verb.as_str()) {
                    ("mouse", "click") => Outcome::Done(vec![Do::Click(f(0).ok_or("x")?, f(1).ok_or("y")?, 0, 1)], 2),
                    ("mouse", "dblclick") => Outcome::Done(vec![Do::Click(f(0).ok_or("x")?, f(1).ok_or("y")?, 0, 2)], 2),
                    ("mouse", "move") => Outcome::Done(vec![Do::Move(f(0).ok_or("x")?, f(1).ok_or("y")?)], 2),
                    ("keyboard", "press") => Outcome::Done(vec![Do::Press(t(0).ok_or("a key")?)], 2),
                    ("keyboard", "type") | ("keyboard", "insertText") => Outcome::Done(vec![Do::Type(t(0).ok_or("a text")?)], 2),
                    _ => return Err(format!("page.{name}.{verb} is not supported")),
                })
            }
            _ => {
                let (loc, k) = self.locator(chain)?;
                let (verb, args) = chain.get(k).cloned().ok_or_else(|| format!("{loc}: an action expected"))?;
                let args = args.unwrap_or_default();
                let t = |i: usize| args.get(i).and_then(Value::str).map(str::to_owned);
                if verb == "screenshot" {
                    let path = t(0).or_else(|| args.first().and_then(|o| o.field("path")).and_then(Value::str).map(str::to_owned)).ok_or("screenshot: a path")?;
                    return Ok(match self.target(view, &loc) {
                        Ok((_, b)) => Outcome::Done(vec![Do::Screenshot(self.beside(&path), Some(b))], 1),
                        Err(o) => o,
                    });
                }
                if verb == "waitFor" {
                    return Ok(match resolve(view, &loc).iter().any(|&n| window_box(view, n).is_some()) {
                        true => Outcome::Done(Vec::new(), 1),
                        false => Outcome::Retry(format!("{loc}: not visible")),
                    });
                }
                let (node, (x, y, w, h)) = match self.target(view, &loc) {
                    Ok(v) => v,
                    Err(o) => return Ok(o),
                };
                let (cx, cy) = (x + w / 2.0, y + h / 2.0);
                Ok(match verb.as_str() {
                    "click" => Outcome::Done(vec![Do::Click(cx, cy, 0, 1)], 2),
                    "dblclick" => Outcome::Done(vec![Do::Click(cx, cy, 0, 2)], 2),
                    "hover" => Outcome::Done(vec![Do::Move(cx, cy)], 2),
                    "focus" => Outcome::Done(vec![Do::Click(cx, cy, 0, 1)], 2),
                    "check" | "uncheck" => {
                        if view.page.nodes[node].checked == (verb == "check") {
                            Outcome::Done(Vec::new(), 1)
                        } else {
                            Outcome::Done(vec![Do::Click(cx, cy, 0, 1)], 2)
                        }
                    }
                    "fill" => {
                        let text = t(0).ok_or("fill: a text")?;
                        let mut v = vec![Do::Click(cx, cy, 0, 1), Do::Press("ControlOrMeta+A".into()), Do::Press("Backspace".into())];
                        if !text.is_empty() {
                            v.push(Do::Type(text));
                        }
                        Outcome::Done(v, 2)
                    }
                    "clear" => Outcome::Done(vec![Do::Click(cx, cy, 0, 1), Do::Press("ControlOrMeta+A".into()), Do::Press("Backspace".into())], 2),
                    "type" | "pressSequentially" => Outcome::Done(vec![Do::Click(cx, cy, 0, 1), Do::Type(t(0).ok_or("a text")?)], 2),
                    "press" => Outcome::Done(vec![Do::Click(cx, cy, 0, 1), Do::Press(t(0).ok_or("a key")?)], 2),
                    other => return Err(format!("{loc}.{other}() is not supported")),
                })
            }
        }
    }

    fn expect(&mut self, view: &mut View, chain: &[(String, Option<Vec<Value>>)]) -> Result<Outcome, String> {
        let subject = chain[0].1.as_ref().and_then(|a| a.first()).ok_or("expect(…) needs a subject")?;
        let mut k = 1;
        let mut not = false;
        if chain.get(k).is_some_and(|c| c.0 == "not" && c.1.is_none()) {
            not = true;
            k += 1;
        }
        let (matcher, args) = chain.get(k).cloned().ok_or("expect(…): a matcher expected")?;
        let args = args.unwrap_or_default();
        let Value::Chain(sub) = subject else { return Err("expect: a page or a locator".into()) };
        if sub.len() == 1 && sub[0].0 == "page" {
            return match matcher.as_str() {
                "toHaveScreenshot" => {
                    let file = args.first().and_then(Value::str).ok_or("toHaveScreenshot: a file")?.to_owned();
                    Ok(Outcome::Done(vec![Do::Screenshot(format!("?compare:{}", self.beside(&file)), None)], 1))
                }
                other => Err(format!("expect(page).{other} is not supported")),
            };
        }
        if sub.first().map(|c| c.0.as_str()) != Some("page") {
            return Err("expect: a locator of page expected".into());
        }
        let (loc, _) = self.locator(sub)?;
        let found = resolve(view, &loc);
        let want_s = args.first().and_then(Value::str).map(str::to_owned);
        let one = || -> Result<usize, String> {
            match found.len() {
                1 => Ok(found[0]),
                0 => Err(format!("{loc}: no element")),
                n => Err(format!("{loc}: {n} elements (strict mode)")),
            }
        };
        let (ok, got): (bool, String) = match matcher.as_str() {
            "toBeVisible" => {
                let v = found.iter().any(|&n| window_box(view, n).is_some());
                (v, if v { "visible".into() } else if found.is_empty() { "no element".into() } else { "hidden".into() })
            }
            "toBeHidden" => {
                let v = !found.iter().any(|&n| window_box(view, n).is_some());
                (v, if v { "hidden".into() } else { "visible".into() })
            }
            "toBeAttached" => (!found.is_empty(), format!("{} elements", found.len())),
            "toHaveCount" => {
                let want = args.first().and_then(Value::num).ok_or("toHaveCount: a number")? as usize;
                (found.len() == want, format!("{} elements", found.len()))
            }
            "toHaveText" | "toContainText" => {
                let want = want_s.clone().ok_or("a text expected")?;
                match one() {
                    Ok(n) => {
                        let have = norm(&text_of(view, n));
                        let ok = if matcher == "toHaveText" { have == norm(&want) } else { have.contains(&norm(&want)) };
                        (ok, format!("{have:?}"))
                    }
                    Err(e) => (false, e),
                }
            }
            "toHaveValue" => {
                let want = want_s.clone().ok_or("a value expected")?;
                match one() {
                    Ok(n) => {
                        let have = view
                            .fields
                            .get(&n)
                            .map(|f| f.value_string())
                            .or_else(|| view.page.nodes[n].field.as_ref().map(|f| f.value.clone()))
                            .unwrap_or_default();
                        (have == want, format!("{have:?}"))
                    }
                    Err(e) => (false, e),
                }
            }
            "toBeChecked" => match one() {
                Ok(n) => (view.page.nodes[n].checked, format!("checked: {}", view.page.nodes[n].checked)),
                Err(e) => (false, e),
            },
            "toBeDisabled" | "toBeEnabled" => match one() {
                Ok(n) => {
                    let d = view.page.nodes[n].disabled || view.page.nodes[n].field.as_ref().is_some_and(|f| f.disabled);
                    (d == (matcher == "toBeDisabled"), format!("disabled: {d}"))
                }
                Err(e) => (false, e),
            },
            "toBeFocused" => match one() {
                Ok(n) => {
                    let f = view.doc.focused().0 == Some(n) || view.editing_field() == Some(n);
                    (f, format!("focused: {f}"))
                }
                Err(e) => (false, e),
            },
            other => return Err(format!("expect(locator).{other} is not supported")),
        };
        if ok != not {
            Ok(Outcome::Done(Vec::new(), 1))
        } else {
            Ok(Outcome::Retry(format!(
                "expect({loc}){}.{matcher}({}) : obtenu {got}",
                if not { ".not" } else { "" },
                want_s.map(|s| format!("{s:?}")).unwrap_or_default()
            )))
        }
    }

    /// A screenshot's later part, once main.rs saved the whole framebuffer at `full`: cropped, or compared.
    pub fn after_capture(&mut self, full: &str, wanted: &str, clip: Option<(f32, f32, f32, f32)>, scale: f32) {
        if !wanted.starts_with('?') && !wanted.ends_with(".failure.bmp") {
            self.event(format!("\"event\":\"attachment\",\"index\":{},\"path\":{}", self.test, js(wanted)));
        }
        if let Some(reference) = wanted.strip_prefix("?compare:") {
            if !std::path::Path::new(reference).exists() {
                let _ = std::fs::copy(full, reference);
                self.say(&format!("        toHaveScreenshot: {reference} written (first run)"));
            } else {
                match crate::diff::compare(reference, full, None, None) {
                    Ok(share) if share >= 0.999 => {}
                    Ok(share) => self.fail_now(format!("toHaveScreenshot({reference}): {:.2} % identical", share * 100.0)),
                    Err(e) => self.fail_now(format!("toHaveScreenshot({reference}): {e}")),
                }
            }
            let _ = std::fs::remove_file(full);
            return;
        }
        let Some((x, y, w, h)) = clip else { return };
        let Ok(p) = crate::diff::read(full) else { return };
        let (x0, y0) = (((x * scale).max(0.0)) as usize, ((y * scale).max(0.0)) as usize);
        let (x1, y1) = ((((x + w) * scale) as usize).min(p.width), (((y + h) * scale) as usize).min(p.height));
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        let mut rgb = Vec::with_capacity((x1 - x0) * (y1 - y0) * 3);
        for row in y0..y1 {
            rgb.extend_from_slice(&p.rgb[(row * p.width + x0) * 3..(row * p.width + x1) * 3]);
        }
        let _ = crate::diff::write_bmp(wanted, &crate::diff::Picture { width: x1 - x0, height: y1 - y0, rgb });
    }

    /// The current test failed outside a step (a screenshot compared after the step).
    fn fail_now(&mut self, why: String) {
        if let Some(t) = self.tests.get(self.test) {
            let name = t.name.clone();
            let line = format!("  ÉCHEC  {name}\n        {}: {why}", self.file);
            self.say(&line);
            self.failed.push((name, why));
            self.next_test();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_both_forms() {
        let froglet = r##"test("a") { page.locator("#x").click(); expect(page.getByRole("button", { name: "Go" })).not.toBeVisible(); }"##;
        let ts = r#"import { test, expect } from '@playwright/test';
            test('b', async ({ page }) => {
              const box = page.getByLabel('Nom');
              await box.fill('Alex');
              await expect(box).toHaveValue('Alex');
            });"#;
        let a = parse(froglet).unwrap();
        assert_eq!(a.len(), 1);
        assert_eq!(a[0].body.len(), 2);
        let b = parse(ts).unwrap();
        assert_eq!(b[0].name, "b");
        assert_eq!(b[0].body.len(), 2);
        let Value::Chain(c) = &b[0].body[0].0 else { panic!() };
        assert_eq!(c[1].0, "getByLabel");
        assert_eq!(c[2].0, "fill");
    }

    #[test]
    fn a_real_id_wins_over_a_tag() {
        let el = |tag: &str, name: &str| Node { tag: Some(tag.into()), name: Some(name.into()), ..Node::default() };
        // <title> (no id), <h1 id="title">, <nav id="nav">.
        let nodes = vec![el("title", "title"), el("h1", "title"), el("nav", "nav")];
        let mut found = vec![0, 1];
        prefer_real_ids(&nodes, &mut found);
        assert_eq!(found, [1], "#title is the heading, not the head's <title>");
        let mut alone = vec![2];
        prefer_real_ids(&nodes, &mut alone);
        assert_eq!(alone, [2], "<nav id=\"nav\"> is still found by #nav");
        assert!(reads_id("#title") && reads_id("h1#title") && reads_id("[id=title]") && reads_id("[data-testid=x]"));
        assert!(!reads_id("main") && !reads_id("text=#1") && !reads_id("text=\"a [id\""));
    }

    #[test]
    fn describe_blocks() {
        let src = r#"test.describe("g", () => { test("x", async ({ page }) => { await page.waitForTimeout(10); }); test("y") { page.goto("i"); } });"#;
        let t = parse(src).unwrap();
        assert_eq!(t.iter().map(|t| t.name.as_str()).collect::<Vec<_>>(), ["x", "y"]);
    }
}
