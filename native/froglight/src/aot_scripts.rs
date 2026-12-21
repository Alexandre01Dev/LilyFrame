//! Precompile local external scripts from the same sources the page will evaluate.
//! The bridge owns and authenticates its cache. A bundle carries no executable bytes here.

use lilyframe_host::files;
use lilyframe_host::jsbridge::ScriptKind;
use lilyframe_host::json::{self, Json};
use lilyframe_host::scripts::Dom;
use std::collections::HashSet;

// Keep in step with lilyframe-jsbridge/src/code_cache.rs. Its automatic reader
// skips smaller scripts, inline text and synthetic URLs.
const MIN_SOURCE: usize = 16 * 1024;

pub fn prepare(dom: &Dom, site: &str, page: &str) -> Result<usize, String> {
    let Sources { mut scripts, froglet } = external_scripts(dom)?;
    let imported = froglet.as_deref().and_then(|path| froglet_import(site, page, path));
    if let Some((name, text)) = &imported {
        scripts.push((name, text, ScriptKind::Import));
    }
    if scripts.is_empty() {
        return Ok(0);
    }
    crate::js::api().ok_or("JS bridge unavailable")?.cache_scripts(&scripts)
}

/// froglet-page.js imports its UTF-8 module relative to the document, not the loader.
/// Only accept a local JS path. Validate links and the site boundary again when reading.
fn froglet_import(site: &str, page: &str, href: &str) -> Option<(String, String)> {
    let href = href.split(['?', '#']).next()?;
    if href.starts_with('/') || href.contains([':', '%', '\\', '\0']) || !href.ends_with(".js") && !href.ends_with(".mjs") {
        return None;
    }
    if !files::page_of_site(site, page) {
        return None;
    }
    let page = page.split(['?', '#']).next()?.replace('\\', "/");
    let folder = page.rsplit_once('/').map_or("", |(dir, _)| dir);
    let path = files::inside_site(site, &format!("{site}/{folder}/{href}"))?;
    let name = path.replace('\\', "/");
    let metadata = std::fs::metadata(&name).ok()?;
    if !metadata.is_file() || !(MIN_SOURCE as u64..=64 << 20).contains(&metadata.len()) {
        return None;
    }
    let bytes = lilyframe_host::live::read_site_file(site, &path).ok()?;
    let mut text = String::from_utf8(bytes).ok()?;
    if text.starts_with('\u{feff}') {
        text.remove(0);
    }
    (text.len() >= MIN_SOURCE).then_some((name, text))
}

#[derive(Default)]
struct Sources<'a> {
    scripts: Vec<(&'a str, &'a str, ScriptKind)>,
    froglet: Option<String>,
}

fn external_scripts(dom: &Dom) -> Result<Sources<'_>, String> {
    if dom.sources.is_empty() {
        return Ok(Sources::default());
    }
    let document = json::parse(&dom.document).ok_or("invalid script DOM")?;
    let mut stack = vec![&document];
    let mut seen = HashSet::new();
    let mut result = Sources::default();
    let mut has_base = false;
    while let Some(node) = stack.pop() {
        match node.get("t").and_then(Json::str) {
            Some("template") => continue,
            Some("base") if node.get("a").and_then(|a| a.get("href")).is_some() => has_base = true,
            Some("script") => {
                let Some(attrs) = node.get("a") else { continue };
                let Some(src) = attrs.get("src").and_then(Json::str) else { continue };
                let Some((name, text)) = dom.sources.get_key_value(src) else { continue };
                if src.is_empty() || matches!(src, "<script>" | "timer")
                    || src.ends_with("(inline script)") || src.contains("#inline-module-")
                    || src.trim_start().split_once(':').is_some_and(|(scheme, _)| {
                        ["data", "blob", "javascript"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
                    })
                {
                    continue;
                }
                let Some(kind) = script_kind(attrs) else { continue };
                if kind == ScriptKind::Module && result.froglet.is_none()
                    && src.split(['?', '#']).next().and_then(|p| p.rsplit('/').next()) == Some("froglet-page.js")
                    && let Some(href) = attrs.get("data-froglet").and_then(Json::str)
                {
                    result.froglet = Some(if href.is_empty() { "logic.js" } else { href }.into());
                }
                if text.len() >= MIN_SOURCE && seen.insert((src, kind)) {
                    result.scripts.push((name.as_str(), text.as_str(), kind));
                }
            }
            _ => {
                if let Some(children) = node.get("c") {
                    stack.extend(children.array().iter().rev());
                }
            }
        }
    }
    if has_base {
        result.froglet = None;
    }
    Ok(result)
}

// The DOM bridge's scriptKind in 09-host.js. Data blocks and import maps are inert.
fn script_kind(attrs: &Json) -> Option<ScriptKind> {
    let ty = match attrs.get("type").and_then(Json::str) {
        Some(ty) => ty.to_owned(),
        None => attrs.get("language").and_then(Json::str).filter(|s| !s.is_empty()).map(|s| format!("text/{s}")).unwrap_or_default(),
    };
    let ty = ty.trim().to_ascii_lowercase();
    if ty == "module" {
        return Some(ScriptKind::Module);
    }
    if attrs.get("nomodule").is_some() {
        return None;
    }
    if ty.is_empty() {
        return Some(ScriptKind::Classic);
    }
    let kind = ty.strip_prefix("text/").or_else(|| ty.strip_prefix("application/"))?;
    let kind = kind.strip_prefix("x-").unwrap_or(kind);
    let kind = match kind.as_bytes() {
        [.., b'1', b'.', b'0'..=b'5'] => &kind[..kind.len() - 3],
        _ => kind,
    };
    matches!(kind, "javascript" | "ecmascript" | "jscript" | "livescript").then_some(ScriptKind::Classic)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aot_only_compiles_local_executable_scripts_once_per_kind() {
        let mut dom = Dom {
            document: r##"{"t":"#document","c":[
                {"t":"script","a":{"src":"app.js","type":" Module "}},
                {"t":"script","a":{"src":"app.js","language":"JavaScript1.5"}},
                {"t":"script","a":{"src":"app.js"}},
                {"t":"script","a":{"src":"data.js","type":"application/json"}},
                {"t":"script","a":{"src":"data.js","nomodule":""}},
                {"t":"script","a":{"src":"missing.js"}},
                {"t":"script","a":{"src":"small.js"}},
                {"t":"template","c":[{"t":"script","a":{"src":"data.js"}}]}
            ]}"##.into(),
            ..Dom::default()
        };
        let code = " ".repeat(MIN_SOURCE);
        dom.sources.insert("app.js".into(), code.clone());
        dom.sources.insert("data.js".into(), code.clone());
        dom.sources.insert("small.js".into(), "throw 1".into());
        assert_eq!(external_scripts(&dom).unwrap().scripts, [("app.js", code.as_str(), ScriptKind::Module), ("app.js", code.as_str(), ScriptKind::Classic)]);
        dom.sources.remove("app.js");
        assert_eq!(prepare(&dom, "", ""), Ok(0));
    }

    #[test]
    fn aot_froglet_entry_uses_the_page_directory_and_stays_inside_the_site() {
        use std::fs;
        let mut dom = Dom {
            document: r#"{"t":"script","a":{"src":"../froglet-page.js","type":"module","data-froglet":"index.js"}}"#.into(),
            ..Dom::default()
        };
        dom.sources.insert("../froglet-page.js".into(), "/* small loader */".into());
        let sources = external_scripts(&dom).unwrap();
        assert!(sources.scripts.is_empty());
        assert_eq!(sources.froglet.as_deref(), Some("index.js"));

        let base = std::env::temp_dir().join(format!("froglet-aot-{}", std::process::id()));
        fs::create_dir(&base).unwrap();
        let site = base.join("site");
        fs::create_dir_all(site.join("src")).unwrap();
        fs::write(site.join("src/index.html"), "").unwrap();
        let source = " ".repeat(MIN_SOURCE);
        fs::write(site.join("src/index.js"), &source).unwrap();
        fs::write(base.join("outside.js"), &source).unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink(base.join("outside.js"), site.join("src/link.js")).unwrap();
        let load = |name| froglet_import(site.to_str().unwrap(), "src/index.html?theme=dark", name);
        assert_eq!(load("index.js").unwrap().1, source);
        for path in ["../../outside.js", "link.js", "file:///site/index.js", "https://example.org/a.js", "//other/a.js"] {
            assert!(load(path).is_none(), "{path}");
        }
        fs::remove_dir_all(base).unwrap();
    }
}
