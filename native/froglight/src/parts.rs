//! What a modular application carries beside its page: each part of the SDK kept or left out, said on a line with its
//! reason and its size. A part is left out only when nothing of the application can ask for it; its author's switch
//! (`--js`, `--with-inspector`, `--with-angle`) decides over what is found here.
use lilyframe_host::json::{self, Json};
use std::path::{Path, PathBuf};

/// The script engine a bridge is built on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Engine {
    QuickJs,
    V8,
}

/// `--js`: none (None), or that engine.
pub fn asked(value: &str) -> Result<Option<Engine>, String> {
    match value {
        "none" => Ok(None),
        "quickjs" => Ok(Some(Engine::QuickJs)),
        "v8" => Ok(Some(Engine::V8)),
        _ => Err("--js none|quickjs|v8".into()),
    }
}

/// What a script says that QuickJS's bridge does not do as V8's does.
const V8_ALONE: &[(&str, &str)] = &[
    ("WebAssembly", "WebAssembly"),
    (".wasm", "WebAssembly"),
    ("Intl", "Intl, which QuickJS's bridge has in English only"),
    ("toLocale", "a language's formats, which QuickJS's bridge has in English only"),
    ("localeCompare", "a language's order, which QuickJS's bridge has in English only"),
];

/// Which engine the application's scripts need, of those the SDK has, and why. `scripts`: whether the page has any, or a
/// frame that may. `code`: its files that hold scripts, by name. `far`: a script or a frame the page takes from the
/// network, whose text is not known here.
pub fn engine<'a>(scripts: bool, code: impl IntoIterator<Item = (&'a str, &'a str)>, far: Option<&str>) -> (Option<Engine>, String) {
    if !scripts {
        return (None, "the page has no script for it".into());
    }
    if let Some(address) = far {
        return (Some(Engine::V8), format!("the page takes a script or a frame from the network ({address})"));
    }
    for (name, text) in code {
        if let Some((_, what)) = V8_ALONE.iter().find(|(sign, _)| text.contains(sign)) {
            return (Some(Engine::V8), format!("{name} may use {what}"));
        }
    }
    (Some(Engine::QuickJs), "nothing in the scripts asks for V8; QuickJS does not compile them, heavy ones are slower (--js v8)".into())
}

/// The first script or frame of the page's that comes from the network.
pub fn far(document: &str) -> Option<String> {
    let document = json::parse(document)?;
    let mut nodes = vec![&document];
    while let Some(node) = nodes.pop() {
        if matches!(node.get("t").and_then(Json::str), Some("script" | "iframe" | "frame" | "embed" | "object"))
            && let Some(src) = node.get("a").and_then(|a| a.get("src").or_else(|| a.get("data"))).and_then(Json::str)
            && (src.starts_with("//") || src.contains("://"))
        {
            return Some(src.to_owned());
        }
        nodes.extend(node.get("c").map_or(&[][..], Json::array));
    }
    None
}

/// What this FrogLight was compiled with (`froglight --parts`), as an exporter asks a runtime of its SDK.
pub const COMPILED: &[(&str, bool)] =
    &[("inspector", cfg!(feature = "inspector")), ("webgl", cfg!(feature = "webgl")), ("engine", cfg!(feature = "static-engine")), ("web-views", cfg!(feature = "web-views"))];

/// What the runtime at `path` says of itself; nothing for one too old to answer.
pub fn compiled(path: &Path) -> Vec<String> {
    let answer = std::process::Command::new(path).arg("--parts").stdin(std::process::Stdio::null()).output();
    let Ok(answer) = answer.map(|o| if o.status.success() { o.stdout } else { Vec::new() }) else { return Vec::new() };
    String::from_utf8_lossy(&answer).split_whitespace().map(str::to_owned).collect()
}

/// A part of the SDK: its files (where each is, the name it has in the application), none when the SDK lacks it.
pub struct Part {
    pub name: &'static str,
    pub kept: bool,
    pub why: String,
    pub files: Vec<(PathBuf, String)>,
}

/// One line for each part.
pub fn say(parts: &[Part]) {
    let size = |part: &Part| part.files.iter().filter_map(|(file, _)| file.metadata().ok()).map(|m| m.len()).sum::<u64>();
    let mb = |bytes: u64| format!("{}.{} MB", bytes / 1_000_000, bytes / 100_000 % 10);
    for part in parts {
        let weight = match size(part) {
            0 => String::new(),
            bytes => format!(", {}", mb(bytes)),
        };
        eprintln!("froglight: {} {}{weight}: {}", if part.kept { "kept    " } else { "left out" }, part.name, part.why);
    }
    eprintln!("froglight: {} of parts in all, the page apart", mb(parts.iter().filter(|p| p.kept).map(size).sum()));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_without_scripts_takes_no_engine() {
        assert_eq!(engine(false, [("app.js", "WebAssembly")], None).0, None);
    }

    #[test]
    fn quickjs_is_taken_only_when_nothing_says_v8() {
        assert_eq!(engine(true, [("app.js", "document.title = 'a'")], None).0, Some(Engine::QuickJs));
        for text in ["new Intl.NumberFormat('fr')", "fetch('a.wasm')", "n.toLocaleString()", "a.localeCompare(b)", "WebAssembly.compile(b)"] {
            let (chosen, why) = engine(true, [("a.js", ""), ("b.js", text)], None);
            assert_eq!(chosen, Some(Engine::V8), "{text}");
            assert!(why.starts_with("b.js may use "), "{why}");
        }
        assert_eq!(engine(true, [], Some("https://cdn.example/a.js")).0, Some(Engine::V8));
    }

    #[test]
    fn what_comes_from_the_network_is_seen_wherever_it_is() {
        let page = |tag: &str, src: &str| format!(r#"{{"t":"html","c":[{{"t":"body","c":[{{"t":"{tag}","a":{{"src":"{src}"}}}}]}}]}}"#);
        for tag in ["script", "iframe"] {
            assert_eq!(far(&page(tag, "https://cdn.example/a")).as_deref(), Some("https://cdn.example/a"));
            assert_eq!(far(&page(tag, "//cdn.example/a")).as_deref(), Some("//cdn.example/a"));
            assert_eq!(far(&page(tag, "a")), None);
        }
        assert_eq!(far(&page("img", "https://cdn.example/a")), None);
    }
}
