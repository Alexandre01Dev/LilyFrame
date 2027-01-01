//! What an answer may be taken for by the type it says it is of (Content-Type, `X-Content-Type-Options: nosniff`), as Chromium takes it: a script is none
//! when it says it is a picture, a sound, a film or a table of values, whatever it holds; under `nosniff`, unless it says it is JavaScript. The same rules
//! as unbound-electron's served-as.cjs, whose table of Electron's answers (test/protections.test.cjs) they were written from.

use super::super::net::{Head, Url};
use super::fetch::Destination;

/// What becomes of the file.
#[derive(Debug, PartialEq)]
pub enum Served {
    AsAsked,
    /// A sheet that loads, and styles nothing.
    Empty(String),
    Refused(String),
}

fn javascript(kind: &str) -> bool {
    let Some((first, name)) = kind.split_once('/') else { return false };
    let plain = name.strip_prefix("x-").unwrap_or(name);
    matches!(first, "application" | "text") && matches!(plain, "javascript" | "ecmascript")
        || first == "text" && (matches!(name, "jscript" | "livescript") || name.strip_prefix("javascript1.").is_some_and(|n| matches!(n, "0" | "1" | "2" | "3" | "4" | "5")))
}

/// `imported`: a script that a worker takes in, one by its type alone, as a `module` is.
/// `other`: the sheet is of another origin than its page. (One of its own origin is taken whatever its type without `nosniff`, as in a page in quirks mode:
/// the mode is not known here.)
pub fn served(destination: Destination, imported: bool, module: bool, other: bool, at: &Url, head: &Head) -> Served {
    let (kind, _) = super::text::kind(head);
    let nosniff = head.header("x-content-type-options").is_some_and(|said| said.split(',').next().unwrap_or("").trim().eq_ignore_ascii_case("nosniff"));
    let at = at.href();
    match destination {
        Destination::Style if kind == "text/css" => Served::AsAsked,
        Destination::Style if nosniff => Served::Refused(format!("Refused to apply style from '{at}' because its MIME type ('{kind}') is not a supported stylesheet MIME type, and strict MIME checking is enabled.")),
        Destination::Style if other && kind.split_once('/').is_some_and(|(a, b)| !a.is_empty() && !b.is_empty()) => {
            Served::Empty(format!("Did not parse stylesheet at '{at}' because non CSS MIME types are not allowed in strict mode."))
        }
        Destination::Script | Destination::Worker if !javascript(&kind) => {
            // (Nor JSON's or CSS's, which an import asks for by its attributes: no engine here reads them, and the text of one was run as a script's.)
            if module {
                return Served::Refused(format!(
                    "Failed to load module script: Expected a JavaScript-or-Wasm module script but the server responded with a MIME type of \"{kind}\". Strict MIME type checking is enforced for module scripts per HTML spec."
                ));
            }
            let never = matches!(kind.split('/').next(), Some("image" | "audio" | "video")) || kind == "text/csv";
            if !(never || nosniff || imported) {
                return Served::AsAsked;
            }
            let strictly = if nosniff { ", and strict MIME type checking is enabled" } else { "" };
            Served::Refused(format!("Refused to execute script from '{at}' because its MIME type ('{kind}') is not executable{strictly}."))
        }
        _ => Served::AsAsked,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Electron 44's answers, the same as in unbound-electron's test/fixtures/protections/expected.json.
    #[test]
    fn a_script_is_one_by_what_its_server_says_it_is() {
        let at = Url::parse("https://a.test/f").unwrap();
        let taken = |destination, imported, module, kind: &str, nosniff: bool| {
            let mut headers = Vec::new();
            if !kind.is_empty() {
                headers.push(("content-type".to_owned(), kind.to_owned()));
            }
            if nosniff {
                headers.push(("x-content-type-options".to_owned(), "NoSniff".to_owned()));
            }
            let head = Head { status: 200, status_text: String::new(), headers, remote: None };
            served(destination, imported, module, true, &at, &head) == Served::AsAsked
        };
        use Destination::{Image, Script, Style, Worker};
        for kind in ["text/javascript", "application/javascript; charset=utf-8", "application/x-javascript", "Text/ECMAScript", "text/javascript1.5", "text/livescript"] {
            for nosniff in [false, true] {
                assert!([(Script, false, false), (Script, true, false), (Script, false, true), (Worker, false, false)].into_iter().all(|(d, i, m)| taken(d, i, m, kind, nosniff)), "{kind}");
            }
        }
        for kind in ["", "text/plain", "text/html", "application/octet-stream", "font/woff2", "nonsense", "text/javascript2"] {
            assert!(taken(Script, false, false, kind, false) && taken(Worker, false, false, kind, false), "{kind}: sites rely on it");
            assert!(!taken(Script, false, false, kind, true) && !taken(Worker, false, false, kind, true), "{kind}, nosniff");
            assert!(!taken(Script, true, false, kind, false) && !taken(Script, false, true, kind, false), "{kind}, imported, or a module");
        }
        for kind in ["image/png", "IMAGE/GIF", "image/svg+xml", "audio/mpeg", "video/mp4", "text/csv"] {
            assert!(!taken(Script, false, false, kind, false) && !taken(Worker, false, false, kind, false), "{kind}");
            assert!(taken(Image, false, false, kind, true), "{kind}: a picture's is for its decoder");
        }
        for kind in ["application/json", "application/ld+json", "text/css", "application/wasm"] {
            assert!(!taken(Script, false, true, kind, false) && taken(Script, false, false, kind, false), "{kind}: no module");
        }
        assert!(taken(Style, false, false, "text/css", true) && taken(Style, false, false, "", false) && taken(Style, false, false, "nonsense", false));
        assert!(!taken(Style, false, false, "", true) && !taken(Style, false, false, "text/html", false));
    }
}
