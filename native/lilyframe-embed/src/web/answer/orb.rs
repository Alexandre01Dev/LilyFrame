//! Opaque Response Blocking (Chromium's services/network/orb), as unbound-electron's orb.cjs: what another origin answers to a request
//! made without CORS reaches the page's process only when it may be the script, the sheet, the picture or the film it was asked as.
//! HTML, JSON and XML are none, nor is what no reader of a page's takes. A page reads nothing of them either way: this is for the
//! day its process is somebody else's, who asks with the visitor's cookies.
//!
//! Tried on Chromium 152's answers (unbound-electron/test/fixtures/orb-cases.json).

/// The most bytes of an answer looked at (net::kMaxBytesToSniff).
const MOST: usize = 1024;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    /// A sheet, an SVG, a playlist, a film or a sound, which only their readers read; and no type at all, as Chromium has it.
    Safe,
    /// No reader of a page's takes it.
    Never,
    /// HTML, JSON, XML.
    Data,
    Plain,
    /// Its first bytes tell, a script's too: a server may say so of anything.
    Unsure,
}

/// `kind`: Content-Type's, in small letters, without what follows it.
fn kind_of(kind: &str) -> Kind {
    const SAFE: [&str; 8] = [
        "application/ogg",
        "text/css",
        "image/svg+xml",
        "application/dash+xml",
        "application/vnd.apple.mpegurl",
        "application/x-mpegurl",
        "audio/mpegurl",
        "audio/x-mpegurl",
    ];
    const NEVER: [&str; 17] = [
        "application/gzip",
        "application/x-gzip",
        "application/x-protobuf",
        "application/zip",
        "application/pdf",
        "application/x-pdf",
        "text/csv",
        "text/event-stream",
        "multipart/byteranges",
        "multipart/signed",
        "application/msexcel",
        "application/mspowerpoint",
        "application/msword",
        "application/msword-template",
        "application/vnd.ms-excel",
        "application/vnd.ms-powerpoint",
        "application/vnd.ms-word",
    ];
    const NEVER_BEGINS: [&str; 4] = [
        "application/vnd.openxmlformats-officedocument.",
        "application/vnd.ms-excel.",
        "application/vnd.ms-powerpoint.",
        "application/vnd.ms-word.",
    ];
    const DATA: [&str; 6] = ["text/html", "application/json", "text/json", "text/x-json", "application/xml", "text/xml"];
    let two = kind.split_once('/').filter(|(a, b)| {
        ![*a, *b].iter().any(|part| part.is_empty() || part.contains('/') || part.contains(char::is_whitespace))
    });
    match two {
        None => Kind::Safe,
        Some(_) if SAFE.contains(&kind) => Kind::Safe,
        Some(("audio" | "video", _)) => Kind::Safe,
        Some(_) if NEVER.contains(&kind) || NEVER_BEGINS.iter().any(|begins| kind.starts_with(begins)) => Kind::Never,
        Some(_) if DATA.contains(&kind) || kind.ends_with("+json") || kind.ends_with("+xml") => Kind::Data,
        Some(_) if kind == "text/plain" => Kind::Plain,
        Some(_) => Kind::Unsure,
    }
}

fn is_space(b: &u8) -> bool {
    matches!(b, b'\t'..=b'\r' | b' ' | 0xA0)
}

fn skip(text: &[u8]) -> &[u8] {
    &text[text.iter().take_while(|b| is_space(b)).count()..]
}

fn begins<'a>(text: &'a [u8], with: &[u8]) -> Option<&'a [u8]> {
    text.get(..with.len()).filter(|start| start.eq_ignore_ascii_case(with)).map(|_| &text[with.len()..])
}

/// Whether the first bytes are HTML's, XML's or JSON's, or those a server puts before its JSON to keep a script from running it
/// (cross_origin_read_blocking.cc's sniffers).
fn is_data(first: &[u8]) -> bool {
    let mut text = skip(first.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(first));
    let guards = text.starts_with(b")]}'")
        || text.strip_prefix(b"{}").is_some_and(|rest| skip(rest).starts_with(b"&&"))
        || text.strip_prefix(b"for").is_some_and(|rest| skip(rest).starts_with(b"(;;);"))
        || text.strip_prefix(b"while").is_some_and(|rest| skip(rest).starts_with(b"(1);"));
    if guards || text.starts_with(b"<?xml") || is_object(text) {
        return true;
    }
    while let Some(end) = text.strip_prefix(b"<!--").and_then(|rest| rest.windows(3).position(|three| three == b"-->")) {
        text = skip(&text[4 + end + 3..]);
    }
    const TAGS: [&[u8]; 16] = [
        b"!doctype html",
        b"script",
        b"html",
        b"head",
        b"iframe",
        b"h1",
        b"div",
        b"font",
        b"table",
        b"a",
        b"style",
        b"title",
        b"b",
        b"body",
        b"br",
        b"p",
    ];
    text.strip_prefix(b"<").is_some_and(|tag| {
        TAGS.iter().any(|name| begins(tag, name).and_then(<[u8]>::first).is_some_and(|b| is_space(b) || *b == b'>'))
    })
}

/// `{"a name":`
fn is_object(text: &[u8]) -> bool {
    let Some(mut rest) = text.strip_prefix(b"{").and_then(|rest| skip(rest).strip_prefix(b"\"")) else { return false };
    loop {
        match rest {
            [b'"', after @ ..] => return skip(after).starts_with(b":"),
            [b'\\', _, after @ ..] | [_, after @ ..] => rest = after,
            [] => return false,
        }
    }
}

/// Whether another origin's answer to a request without CORS is kept from the page's process. `header`: one of its headers, by its
/// name in small letters. `film`: asked by a film's or a sound's player, which alone may be given a file's middle.
pub fn refused<'a>(status: u16, kind: &str, header: impl Fn(&str) -> Option<&'a str>, body: &[u8], film: bool) -> bool {
    let kind = kind_of(kind);
    if matches!(kind, Kind::Safe | Kind::Never) {
        return kind == Kind::Never;
    }
    let first = |name: &str| header(name).and_then(|said| said.split(',').next()).unwrap_or("").trim().to_ascii_lowercase();
    if first("x-content-type-options") == "nosniff" && matches!(kind, Kind::Data | Kind::Plain) {
        return true;
    }
    let from = first("content-range").strip_prefix("bytes").and_then(|rest| rest.split_once('-')?.0.trim().parse::<u64>().ok());
    if status == 206 && from.is_some_and(|from| from > 0) {
        return !film;
    }
    is_data(&body[..body.len().min(MOST)])
}

#[cfg(test)]
mod tests {
    use lilyframe_host::files::base64_decode;
    use lilyframe_host::json::{self, Json};

    use super::*;

    #[test]
    fn what_chromium_keeps_from_a_page_is_kept() {
        let cases = json::parse(include_str!("../../../../unbound-electron/test/fixtures/orb-cases.json")).unwrap();
        let Json::Array(cases) = &cases else { panic!("no cases") };
        assert!(cases.len() > 60);
        for case in cases {
            let at = |i: usize| &case.array()[i];
            let body = match at(4) {
                Json::String(text) => text.clone().into_bytes(),
                coded => base64_decode(coded.get("base64").and_then(Json::str).unwrap()).unwrap(),
            };
            let kind = at(2).str().unwrap_or("").split(';').next().unwrap().trim().to_ascii_lowercase();
            let header = |name: &str| at(3).get(name).and_then(Json::str);
            let status = at(1).int().unwrap() as u16;
            assert_eq!(refused(status, &kind, header, &body, false), *at(5) == Json::Bool(true), "{:?}", at(0));
        }
        // (A film's player is given a file's middle, which has no beginning to look at.)
        let middle = |name: &str| (name == "content-range").then_some("bytes 5-20/900");
        assert!(!refused(206, "application/octet-stream", middle, b"{\"a\":1}", true));
    }
}
