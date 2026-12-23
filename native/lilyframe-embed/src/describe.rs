//! What a page built by `frog embed` gives the application: its values, its functions, those it takes of the application's,
//! its styles (`.lily/embed/<name>.json`, Froglet's Docs/froglet/embed.md); and whether a JSON value is of a type.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::json;

/// How deep types and values may nest, and the longest description read.
const DEPTH: u32 = 32;
const MOST: u64 = 16 << 20;

#[derive(Debug, Clone, PartialEq)]
pub enum Type {
    Bool,
    Int,
    Float,
    String,
    Optional(Box<Type>),
    List(Box<Type>),
    Map(Box<Type>),
    /// A record or an enum of the page's.
    Named(String),
}

impl Type {
    /// As Froglet writes it: `Int`, `List<Item>`, `Map<String, Int>`, `Item?`.
    fn read(text: &str, depth: u32) -> Option<Type> {
        let text = text.trim();
        if depth == 0 {
            return None;
        }
        let inside = |t: &str| Type::read(t, depth - 1).map(Box::new);
        if let Some(of) = text.strip_suffix('?') {
            return Some(Type::Optional(inside(of)?));
        }
        if let Some(of) = text.strip_prefix("List<").and_then(|t| t.strip_suffix('>')) {
            return Some(Type::List(inside(of)?));
        }
        if let Some(of) = text.strip_prefix("Map<").and_then(|t| t.strip_suffix('>')) {
            let (key, of) = of.split_once(',')?;
            return (key.trim() == "String").then_some(Type::Map(inside(of)?));
        }
        Some(match text {
            "Bool" => Type::Bool,
            "Int" => Type::Int,
            "Float" => Type::Float,
            "String" => Type::String,
            _ if text.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '.') && !text.is_empty() => {
                Type::Named(text.to_owned())
            }
            _ => return None,
        })
    }
}

impl std::fmt::Display for Type {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Type::Bool => f.write_str("Bool"),
            Type::Int => f.write_str("Int"),
            Type::Float => f.write_str("Float"),
            Type::String => f.write_str("String"),
            Type::Optional(t) => write!(f, "{t}?"),
            Type::List(t) => write!(f, "List<{t}>"),
            Type::Map(t) => write!(f, "Map<String, {t}>"),
            Type::Named(n) => f.write_str(n),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
enum Shape {
    Record(Vec<(String, Type)>),
    Enum(Vec<String>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub parameters: Vec<(String, Type)>,
    /// How many of them must be given: the others have a default.
    pub required: usize,
    /// None: nothing is answered.
    pub returns: Option<Type>,
}

/// A file a build was made from, as it was then.
#[derive(Debug, Clone, PartialEq)]
pub struct Stamp {
    pub path: PathBuf,
    size: u64,
    modified: u64,
}

impl Stamp {
    /// Milliseconds since 1970, and the size.
    fn of(path: &Path) -> Option<(u64, u64)> {
        let about = std::fs::metadata(path).ok()?;
        let since = about.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
        Some((since.as_millis() as u64, about.len()))
    }

    pub fn now(path: PathBuf) -> Option<Stamp> {
        let (modified, size) = Stamp::of(&path)?;
        Some(Stamp { path, size, modified })
    }

    /// Whether the file is there and is another than it was. (A file that is gone changed nothing: what was built from it
    /// may be shipped alone.)
    pub fn changed(&self) -> bool {
        Stamp::of(&self.path).is_some_and(|(modified, size)| (modified, size) != (self.modified, self.size))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    /// The text it was read from: what `lfe_view_describe` gives.
    pub text: String,
    /// The folder it is of, absolute.
    pub folder: PathBuf,
    /// The page's file in it; None for a script.
    pub page: Option<String>,
    /// The name its library's functions start with.
    pub prefix: String,
    pub bytecode: Option<PathBuf>,
    /// The library for this system, when it was built.
    pub native: Option<PathBuf>,
    pub sources: Vec<Stamp>,
    pub values: BTreeMap<String, Type>,
    pub functions: BTreeMap<String, Function>,
    /// The CSS custom property of each style that may be set, by its name in MOSS; None: it was compiled away.
    pub styles: BTreeMap<String, Option<String>>,
    types: BTreeMap<String, Shape>,
}

/// This system as a build names it.
const SYSTEM: &str = if cfg!(target_os = "macos") {
    if cfg!(target_arch = "aarch64") { "macos-arm64" } else { "macos-x64" }
} else if cfg!(windows) {
    if cfg!(target_arch = "aarch64") { "windows-arm64" } else { "windows-x64" }
} else if cfg!(target_arch = "aarch64") {
    "linux-arm64"
} else {
    "linux-x64"
};

/// A path of a description's inside its folder: relative, and never above it.
fn inside(folder: &Path, path: &str) -> Option<PathBuf> {
    let p = Path::new(path);
    (!path.is_empty() && p.components().all(|c| matches!(c, Component::Normal(_)))).then(|| folder.join(p))
}

impl Description {
    /// Where the build of `<folder>/<name>.fletx` (or `.flet`) puts it.
    pub fn place(folder: &Path, name: &str) -> PathBuf {
        folder.join(".lily").join("embed").join(format!("{name}.json"))
    }

    pub fn load(folder: &Path, name: &str) -> Result<Description, String> {
        let place = Description::place(folder, name);
        let long = std::fs::metadata(&place).map_err(|e| format!("{}: {e}", place.display()))?.len() > MOST;
        if long {
            return Err(format!("{} is not a description: it is too long", place.display()));
        }
        let text = std::fs::read_to_string(&place).map_err(|e| format!("{}: {e}", place.display()))?;
        Description::read(folder, text)
            .ok_or_else(|| format!("{} is not a description this library reads (made by another frog?)", place.display()))
    }

    fn read(folder: &Path, text: String) -> Option<Description> {
        use lilyframe_host::json::{Json, parse_limited};
        let all = parse_limited(&text, 32)?;
        let word = |of: &Json, name: &str| of.get(name).and_then(Json::str).map(str::to_owned);
        let list = |name: &str| all.get(name).map(Json::array).unwrap_or_default();
        let typed = |of: &Json| Some((word(of, "name")?, Type::read(&word(of, "type")?, DEPTH)?));
        if all.get("format").and_then(Json::num) != Some(1.0) {
            return None;
        }
        let script = word(&all, "kind")? == "script";
        let mut types = BTreeMap::new();
        for t in list("types") {
            let shape = match (t.get("record"), t.get("enum")) {
                (Some(fields), None) => Shape::Record(fields.array().iter().map(typed).collect::<Option<_>>()?),
                (None, Some(names)) => {
                    Shape::Enum(names.array().iter().map(|n| n.str().map(str::to_owned)).collect::<Option<_>>()?)
                }
                _ => return None,
            };
            types.insert(word(t, "name")?, shape);
        }
        let mut functions = BTreeMap::new();
        for f in list("functions") {
            let returns = word(f, "returns").unwrap_or_default();
            let returns = if returns.is_empty() || returns == "Void" { None } else { Some(Type::read(&returns, DEPTH)?) };
            let parameters = f.get("parameters").map(Json::array).unwrap_or_default().iter().map(typed).collect::<Option<_>>()?;
            let required = f
                .get("parameters")
                .map(Json::array)
                .unwrap_or_default()
                .iter()
                .filter(|p| p.get("optional").and_then(Json::boolean) != Some(true))
                .count();
            functions.insert(word(f, "name")?, Function { parameters, required, returns });
        }
        let stamp = |s: &Json| {
            let number = |name: &str| s.get(name).and_then(Json::num).map(|n| n as u64);
            Some(Stamp { path: folder.join(word(s, "path")?), size: number("size")?, modified: number("modified")? })
        };
        let style = |s: &Json| {
            let live = s.get("live").and_then(Json::boolean).unwrap_or(true);
            Some((word(s, "name")?, word(s, "property").filter(|_| live)))
        };
        Some(Description {
            folder: folder.to_owned(),
            page: if script { None } else { Some(inside(folder, &word(&all, "page")?).and_then(|_| word(&all, "page"))?) },
            prefix: word(&all, "prefix")?,
            bytecode: word(&all, "bytecode").and_then(|p| inside(folder, &p)),
            native: all.get("native").and_then(|n| word(n, SYSTEM)).and_then(|p| inside(folder, &p)),
            // (What frog itself keeps there is no source.)
            sources: list("sources")
                .iter()
                .map(stamp)
                .filter(|s| s.as_ref().is_none_or(|s| !s.path.starts_with(folder.join(".lily"))))
                .collect::<Option<_>>()?,
            values: list("values").iter().map(typed).collect::<Option<_>>()?,
            functions,
            styles: list("styles").iter().map(style).collect::<Option<_>>()?,
            types,
            text,
        })
    }

    /// Whether a file it was built from is there and has changed since.
    pub fn stale(&self) -> bool {
        self.sources.iter().any(Stamp::changed)
    }

    /// Whether one is surely another: a copy of the same files has other times.
    pub fn resized(&self) -> bool {
        self.sources.iter().any(|s| Stamp::of(&s.path).is_some_and(|(_, size)| size != s.size))
    }

    /// Whether the JSON `value` is a `wanted`: Err says where it is not. `what`: how the value is called in that sentence.
    pub fn check(&self, value: &str, wanted: &Type, what: &str) -> Result<(), String> {
        let value = value.trim();
        let wrong = || {
            let shown: String = value.chars().take(60).collect();
            let article =
                if matches!(wanted, Type::Int) || matches!(wanted, Type::Named(n) if n.starts_with(['A', 'E', 'I', 'O', 'U'])) {
                    "an"
                } else {
                    "a"
                };
            Err(format!("{what} is {article} {wanted}, not {shown}{}", if shown.len() < value.len() { "…" } else { "" }))
        };
        let first = value.bytes().next().unwrap_or(0);
        match wanted {
            Type::Optional(_) if value == "null" => Ok(()),
            Type::Optional(of) => self.check(value, of, what),
            Type::Bool if value == "true" || value == "false" => Ok(()),
            Type::Int if value.parse::<i64>().is_ok() => Ok(()),
            Type::Float if first == b'-' || first.is_ascii_digit() => Ok(()),
            Type::String if first == b'"' => Ok(()),
            Type::List(of) => match json::items(value) {
                Some(items) => items.iter().enumerate().try_for_each(|(i, v)| self.check(v, of, &format!("{what}[{i}]"))),
                None => wrong(),
            },
            Type::Map(of) => match json::members(value) {
                Some(members) => {
                    members.iter().try_for_each(|(name, v)| self.check(v, of, &format!("{what}[{}]", json::quote(name))))
                }
                None => wrong(),
            },
            Type::Named(name) => match (self.types.get(name), json::members(value), json::string(value)) {
                (Some(Shape::Record(fields)), Some(given), _) => {
                    for (field, of) in fields {
                        match given.iter().find(|(n, _)| n == field) {
                            Some((_, v)) => self.check(v, of, &format!("{what}.{field}"))?,
                            None if matches!(of, Type::Optional(_)) => {}
                            None => return Err(format!("{what} has no {field}: {name} is {}", record(fields))),
                        }
                    }
                    match given.iter().find(|(n, _)| !fields.iter().any(|(f, _)| f == n)) {
                        Some((other, _)) => Err(format!("{what} has a {other}, which {name} has not: it is {}", record(fields))),
                        None => Ok(()),
                    }
                }
                (Some(Shape::Enum(names)), _, Some(given)) if names.contains(&given) => Ok(()),
                (Some(Shape::Enum(names)), ..) => Err(format!("{what} is one of {}, not {value}", names.join(", "))),
                _ => wrong(),
            },
            _ => wrong(),
        }
    }

    /// Whether the JSON array `arguments` fits the function `name`.
    pub fn check_call(&self, name: &str, arguments: &str) -> Result<(), String> {
        let Some(function) = self.functions.get(name) else {
            return Err(unknown("function", name, self.functions.keys()));
        };
        let given = json::items(arguments).ok_or("the arguments are not a JSON array")?;
        let wanted = &function.parameters;
        if !(function.required..=wanted.len()).contains(&given.len()) {
            let list: Vec<String> = wanted.iter().map(|(n, t)| format!("{n}: {t}")).collect();
            let least = if function.required < wanted.len() { format!("{} to ", function.required) } else { String::new() };
            return Err(format!("{name}({}) takes {least}{}, not {}", list.join(", "), wanted.len(), given.len()));
        }
        wanted.iter().zip(given).try_for_each(|((n, t), v)| self.check(v, t, &format!("{name}: {n}")))
    }
}

fn record(fields: &[(String, Type)]) -> String {
    format!("{{ {} }}", fields.iter().map(|(n, t)| format!("{n}: {t}")).collect::<Vec<_>>().join(", "))
}

/// The sentence for a name the page does not have, with those that look like it, else all of them.
pub fn unknown<'a>(what: &str, name: &str, there: impl Iterator<Item = &'a String> + Clone) -> String {
    let near: Vec<&str> = there.clone().filter(|n| distance(n, name) <= 2).map(String::as_str).take(3).collect();
    let all: Vec<&str> = there.map(String::as_str).take(12).collect();
    match (near.is_empty(), all.is_empty()) {
        (_, true) => format!("the page has no {what} {name}: it has none"),
        (false, _) => format!("the page has no {what} {name}: {}?", near.join(", ")),
        (true, _) => format!("the page has no {what} {name}; it has {}", all.join(", ")),
    }
}

/// How many letters apart two names are (upper and lower case the same), as far as 64 letters.
fn distance(a: &str, b: &str) -> usize {
    let letters = |t: &str| t.chars().flat_map(char::to_lowercase).take(64).collect::<Vec<char>>();
    let (a, b) = (letters(a), letters(b));
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = std::mem::replace(&mut row[0], i + 1);
        for (j, y) in b.iter().enumerate() {
            let next = (corner + usize::from(x != y)).min(row[j] + 1).min(row[j + 1] + 1);
            corner = std::mem::replace(&mut row[j + 1], next);
        }
    }
    row[b.len()]
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub const HUD: &str = r##"{"format":1,"kind":"page","name":"hud","prefix":"hud_embed","page":"hud.html",
        "bytecode":".lily/froglet/hud_embed.fletbc","native":{"nowhere":"x"},"sources":[{"path":"hud.fletx","size":1,"modified":2}],
        "values":[{"name":"health","type":"Int"},{"name":"items","type":"List<Item>"},{"name":"notes","type":"Map<String, List<Float?>>"}],
        "functions":[{"name":"heal","parameters":[{"name":"amount","type":"Int"}],"returns":"Int"},{"name":"clear","parameters":[],"returns":"Void"}],
        "types":[{"name":"Item","record":[{"name":"name","type":"String"},{"name":"count","type":"Int"},{"name":"rank","type":"Rank?"}]},{"name":"Rank","enum":["low","high"]}],
        "styles":[{"name":"color.accent","property":"--lf-color-accent","value":"#fff"},{"name":"space.md","property":"--lf-space-md","value":"1px","live":false}]}"##;

    fn hud() -> Description {
        Description::read(Path::new("/ui"), HUD.to_owned()).expect("a description")
    }

    #[test]
    fn a_description_is_read() {
        let d = hud();
        assert_eq!((d.page.as_deref(), d.native.as_ref()), (Some("hud.html"), None));
        assert_eq!(d.bytecode.as_deref(), Some(Path::new("/ui/.lily/froglet/hud_embed.fletbc")));
        assert_eq!(d.styles["color.accent"].as_deref(), Some("--lf-color-accent"));
        assert_eq!(d.styles["space.md"], None);
        assert_eq!(d.values["notes"].to_string(), "Map<String, List<Float?>>");
        // (Its source is not there: it changed nothing.)
        assert!(!d.stale());
        let bad =
            |from: &str, to: &str| assert!(Description::read(Path::new("/ui"), HUD.replacen(from, to, 1)).is_none(), "{to}");
        bad("\"format\":1", "\"format\":2");
        bad("hud.html", "../hud.html");
        bad("hud.html", "/etc/passwd");
        bad("List<Item>", "List<");
        assert!(Description::read(Path::new("/ui"), HUD[..300].to_owned()).is_none());
    }

    #[test]
    fn values_are_checked_against_their_types() {
        let d = hud();
        let check = |name: &str, v: &str| d.check(v, &d.values[name], name);
        assert_eq!(check("health", "-3"), Ok(()));
        assert_eq!(check("health", "9223372036854775807"), Ok(()));
        assert_eq!(check("health", "\"x\"").unwrap_err(), "health is an Int, not \"x\"");
        assert_eq!(check("health", "9223372036854775808").unwrap_err(), "health is an Int, not 9223372036854775808");
        assert_eq!(check("health", "1.0").unwrap_err(), "health is an Int, not 1.0");
        assert_eq!(check("items", "[]"), Ok(()));
        assert_eq!(check("items", r#"[{"name":"a","count":1},{"count":2,"name":"b","rank":"low"}]"#), Ok(()));
        assert_eq!(
            check("items", r#"[{"name":"a","count":1},{"name":"b","count":null}]"#).unwrap_err(),
            "items[1].count is an Int, not null"
        );
        assert_eq!(
            check("items", r#"[{"name":"a"}]"#).unwrap_err(),
            "items[0] has no count: Item is { name: String, count: Int, rank: Rank? }"
        );
        assert!(
            check("items", r#"[{"name":"a","count":1,"colour":2}]"#)
                .unwrap_err()
                .starts_with("items[0] has a colour, which Item has not")
        );
        assert_eq!(
            check("items", r#"[{"name":"a","count":1,"rank":"mid"}]"#).unwrap_err(),
            "items[0].rank is one of low, high, not \"mid\""
        );
        assert_eq!(check("notes", r#"{"a":[1,null,2.5]}"#), Ok(()));
        assert_eq!(check("notes", r#"{"a":[true]}"#).unwrap_err(), "notes[\"a\"][0] is a Float, not true");
        assert_eq!(d.check_call("heal", "[1]"), Ok(()));
        assert_eq!(d.check_call("heal", "[]").unwrap_err(), "heal(amount: Int) takes 1, not 0");
        assert_eq!(d.check_call("heal", "[\"1\"]").unwrap_err(), "heal: amount is an Int, not \"1\"");
        assert_eq!(d.check_call("Hael", "[1]").unwrap_err(), "the page has no function Hael: heal?");
        assert_eq!(d.check_call("explode", "[1]").unwrap_err(), "the page has no function explode; it has clear, heal");
    }
}
