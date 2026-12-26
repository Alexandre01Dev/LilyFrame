//! What an answer is, and its text in UTF-8: froglight takes a file without a mark for that.

use std::borrow::Cow;
use std::ffi::c_void;

use super::super::net::{Head, Url};

/// What the view does with a document's answer.
#[derive(Debug, PartialEq)]
pub enum Shown<'a> {
    Page(Cow<'a, [u8]>),
    /// In a page written around it, which names it by its own address.
    Picture(String),
    /// Nothing to show: a file, for the application to open elsewhere.
    File,
    /// 204 or 205: the page there stays.
    Nothing,
}

/// Content-Type's kind, in small letters, and its charset.
pub fn kind(head: &Head) -> (String, Option<String>) {
    let said = head.header("content-type").unwrap_or("");
    let mut parts = said.split(';');
    let kind = parts.next().unwrap_or("").trim().to_ascii_lowercase();
    let charset = parts.find_map(|part| {
        let (name, value) = part.split_once('=')?;
        name.trim().eq_ignore_ascii_case("charset").then(|| value.trim().trim_matches(['"', '\'']).to_owned())
    });
    (kind, charset)
}

pub fn shown<'a>(at: &Url, head: &Head, body: &'a [u8]) -> Shown<'a> {
    let (kind, charset) = kind(head);
    if matches!(head.status, 204 | 205) {
        return Shown::Nothing;
    }
    let kept = head.header("content-disposition").unwrap_or("").trim_start();
    if kept.get(..10).is_some_and(|word| word.eq_ignore_ascii_case("attachment")) {
        return Shown::File;
    }
    let first = body.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(body).iter().find(|b| !b.is_ascii_whitespace());
    match kind.as_str() {
        "text/html" | "application/xhtml+xml" => Shown::Page(in_utf8(body, charset.as_deref(), true)),
        "" if first == Some(&b'<') => Shown::Page(in_utf8(body, None, true)),
        _ if kind.starts_with("image/") => Shown::Picture(picture(at)),
        _ if kind.starts_with("text/") || kind.ends_with("json") || kind.ends_with("/xml") || kind.ends_with("+xml") => {
            Shown::Page(written(at, &in_utf8(body, charset.as_deref(), false)).into())
        }
        // (An empty answer without a kind is an empty page: a server's plain 404.)
        "" if body.is_empty() => Shown::Page(Cow::Borrowed(b"")),
        _ => Shown::File,
    }
}

fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn written(at: &Url, text: &[u8]) -> Vec<u8> {
    let style = "pre{margin:8px;white-space:pre-wrap;overflow-wrap:break-word;font:13px monospace}";
    let (name, text) = (escaped(&at.href()), escaped(&String::from_utf8_lossy(text)));
    format!("<!doctype html><meta charset=\"utf-8\"><title>{name}</title><style>{style}</style><pre>{text}</pre>").into_bytes()
}

fn picture(at: &Url) -> String {
    let style = "body{margin:0}img{display:block;margin:auto;max-width:100%}";
    let name = escaped(&at.href());
    format!("<!doctype html><meta charset=\"utf-8\"><title>{name}</title><style>{style}</style><img src=\"{name}\" alt=\"\">")
}

/// A text in UTF-8: by its mark, else as its header says, else (a page) as its head does. One that says nothing is UTF-8 when
/// it reads as that, and Western Europe's of old when not.
pub fn in_utf8<'a>(bytes: &'a [u8], charset: Option<&str>, page: bool) -> Cow<'a, [u8]> {
    if let Some(rest) = bytes.strip_prefix(b"\xEF\xBB\xBF") {
        return lossy(rest);
    }
    match bytes {
        [0xFE, 0xFF, rest @ ..] => return utf16(rest, u16::from_be_bytes),
        [0xFF, 0xFE, rest @ ..] => return utf16(rest, u16::from_le_bytes),
        _ => {}
    }
    let said = charset.map(str::to_ascii_lowercase).filter(|name| is_charset(name));
    let own = || {
        said_in_page(&bytes[..bytes.len().min(1024)]).filter(|name| is_charset(name)).map(|name| {
            // (Its head was read as ASCII: it is not in UTF-16, whatever it says.)
            if name.starts_with("utf-16") { "utf-8".to_owned() } else { name }
        })
    };
    match said.or_else(|| page.then(own).flatten()).as_deref() {
        Some("utf-8" | "utf8") => lossy(bytes),
        Some("utf-16be") => utf16(bytes, u16::from_be_bytes),
        Some("utf-16" | "utf-16le") => utf16(bytes, u16::from_le_bytes),
        Some("iso-8859-1" | "latin1" | "l1" | "ascii" | "us-ascii" | "windows-1252" | "cp1252") => western(bytes),
        Some(name) => by_the_system(bytes, name),
        None if std::str::from_utf8(bytes).is_ok() => bytes.into(),
        None => western(bytes),
    }
}

/// The ones browsers know. (Not every one the system does: a page in UTF-7 hides its marks from who checks it.)
fn is_charset(name: &str) -> bool {
    const KNOWN: [&str; 19] = [
        "utf-8",
        "utf8",
        "utf-16",
        "iso-8859-",
        "latin1",
        "l1",
        "ascii",
        "us-ascii",
        "windows-",
        "cp125",
        "koi8-",
        "gb",
        "big5",
        "euc-",
        "shift",
        "sjis",
        "iso-2022-jp",
        "macintosh",
        "ks_c_5601",
    ];
    name.len() < 40 && KNOWN.iter().any(|known| name.starts_with(known))
}

/// `<meta charset="...">`, or the `charset=` of a `<meta http-equiv>`.
fn said_in_page(start: &[u8]) -> Option<String> {
    let start = String::from_utf8_lossy(start).to_ascii_lowercase();
    let mut rest = start.as_str();
    while let Some(at) = rest.find("<meta") {
        rest = &rest[at + 5..];
        let tag = &rest[..rest.find('>').unwrap_or(rest.len())];
        if let Some(value) = tag.find("charset").and_then(|at| tag[at + 7..].trim_start().strip_prefix('=')) {
            let value = value.trim_start().trim_start_matches(['"', '\'']);
            let end = value.find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | ';' | '/')).unwrap_or(value.len());
            return Some(value[..end].to_owned()).filter(|name| !name.is_empty());
        }
    }
    None
}

fn lossy(bytes: &[u8]) -> Cow<'_, [u8]> {
    match String::from_utf8_lossy(bytes) {
        Cow::Borrowed(text) => text.as_bytes().into(),
        Cow::Owned(text) => text.into_bytes().into(),
    }
}

fn utf16(bytes: &[u8], read: fn([u8; 2]) -> u16) -> Cow<'static, [u8]> {
    let units = bytes.chunks_exact(2).map(|two| read([two[0], two[1]]));
    char::decode_utf16(units).map(|c| c.unwrap_or('\u{FFFD}')).collect::<String>().into_bytes().into()
}

/// windows-1252, which is what a page means by ISO-8859-1.
fn western(bytes: &[u8]) -> Cow<'static, [u8]> {
    const HIGH: [char; 32] = [
        '\u{20AC}', '\u{81}', '\u{201A}', '\u{192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{2C6}', '\u{2030}',
        '\u{160}', '\u{2039}', '\u{152}', '\u{8D}', '\u{17D}', '\u{8F}', '\u{90}', '\u{2018}', '\u{2019}', '\u{201C}',
        '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{2DC}', '\u{2122}', '\u{161}', '\u{203A}', '\u{153}', '\u{9D}',
        '\u{17E}', '\u{178}',
    ];
    let read = |&b: &u8| if (0x80..0xA0).contains(&b) { HIGH[usize::from(b) - 0x80] } else { char::from(b) };
    bytes.iter().map(read).collect::<String>().into_bytes().into()
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithBytes(alloc: *const c_void, bytes: *const u8, count: isize, encoding: u32, marked: u8) -> *const c_void;
    fn CFStringConvertIANACharSetNameToEncoding(name: *const c_void) -> u32;
    fn CFStringCreateExternalRepresentation(alloc: *const c_void, text: *const c_void, encoding: u32, lost: u8) -> *const c_void;
    fn CFDataGetBytePtr(data: *const c_void) -> *const u8;
    fn CFDataGetLength(data: *const c_void) -> isize;
    fn CFRelease(object: *const c_void);
}

fn by_the_system(bytes: &[u8], name: &str) -> Cow<'static, [u8]> {
    const UTF8: u32 = 0x0800_0100;
    const UNKNOWN: u32 = 0xFFFF_FFFF;
    // (As browsers: the wider table that holds the one named.)
    let name = match name {
        "gb2312" | "gbk" | "gb_2312-80" => "gb18030",
        "shift_jis" | "shift-jis" | "sjis" => "cp932",
        "ks_c_5601-1987" | "euc-kr" => "windows-949",
        "iso-8859-9" => "windows-1254",
        "iso-8859-11" => "windows-874",
        name => name,
    };
    let null = std::ptr::null();
    let string = |bytes: &[u8], encoding| {
        // SAFETY: the bytes are read during the call; the string is released by `read` or below.
        unsafe { CFStringCreateWithBytes(null, bytes.as_ptr(), bytes.len() as isize, encoding, 0) }
    };
    let said = string(name.as_bytes(), UTF8);
    if said.is_null() {
        return western(bytes);
    }
    // SAFETY: a live string, released once.
    let encoding = unsafe {
        let encoding = CFStringConvertIANACharSetNameToEncoding(said);
        CFRelease(said);
        encoding
    };
    if encoding == UNKNOWN {
        return western(bytes);
    }
    let read = |bytes: &[u8]| -> Option<Vec<u8>> {
        let text = string(bytes, encoding);
        if text.is_null() {
            return None;
        }
        // SAFETY: live objects, each released once; the data's bytes are copied before.
        unsafe {
            let data = CFStringCreateExternalRepresentation(null, text, UTF8, b'?');
            CFRelease(text);
            if data.is_null() {
                return None;
            }
            let out = std::slice::from_raw_parts(CFDataGetBytePtr(data), CFDataGetLength(data).max(0) as usize).to_vec();
            CFRelease(data);
            Some(out)
        }
    };
    if bytes.is_empty() {
        return Cow::Borrowed(b"");
    }
    // (The system reads all or nothing: a text with one wrong byte is read line by line, and only that line is lost.)
    read(bytes)
        .unwrap_or_else(|| {
            let lines = bytes.split_inclusive(|b| *b == b'\n');
            lines.flat_map(|line| read(line).unwrap_or_else(|| lossy(line).into_owned())).collect()
        })
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(bytes: &[u8], charset: Option<&str>, page: bool) -> String {
        String::from_utf8(in_utf8(bytes, charset, page).into_owned()).unwrap()
    }

    #[test]
    fn a_text_by_its_mark_its_header_and_its_head() {
        assert_eq!(text("é".as_bytes(), None, false), "é");
        assert_eq!(text(b"caf\xE9 \x80\x93", None, false), "café €“");
        assert_eq!(text(b"caf\xE9", Some("ISO-8859-1"), false), "café");
        assert_eq!(text(b"\xEF\xBB\xBFcaf\xC3\xA9", Some("iso-8859-1"), false), "café");
        assert_eq!(text(b"\xFF\xFEc\0\xE9\0", None, false), "cé");
        assert_eq!(text(b"\xFE\xFF\0c\0\xE9", Some("utf-8"), false), "cé");
        assert_eq!(text(b"\0c\0\xE9", Some("UTF-16BE"), false), "cé");
        assert_eq!(text(b"\xCF\xF0\xE8\xE2\xE5\xF2", Some("windows-1251"), false), "Привет");
        assert_eq!(text(b"\xF0\xD2\xC9\xD7\xC5\xD4", Some("koi8-r"), false), "Привет");
        assert_eq!(text(b"\x93\xFA\x96\x7B\x8C\xEA", Some("Shift_JIS"), false), "日本語");
        assert_eq!(text(b"\xC6\xFC\xCB\xDC\xB8\xEC", Some("euc-jp"), false), "日本語");
        assert_eq!(text(b"\xD6\xD0\xCE\xC4", Some("gb2312"), false), "中文");
        assert_eq!(text(b"\xA4\xA4\xA4\xE5", Some("big5"), false), "中文");
        assert_eq!(text(b"\xC7\xD1\xB1\xDB", Some("euc-kr"), false), "한글");
        let page = b"<html><head><META http-equiv=x content='text/html; charset=windows-1251'><p>\xCF\xF0";
        assert!(text(page, None, true).ends_with("<p>Пр"));
        assert!(!text(page, None, false).ends_with("<p>Пр"));
        assert!(text(page, Some("koi8-r"), true).ends_with("<p>о№") || !text(page, Some("koi8-r"), true).ends_with("<p>Пр"));
        assert_eq!(text(b"<meta charset = \"utf-16\">\xC3\xA9", None, true), "<meta charset = \"utf-16\">é");
        assert_eq!(text(b"+ADw-script+AD4-", Some("utf-7"), false), "+ADw-script+AD4-");
        assert_eq!(text(b"a\xFFb", Some("utf-8"), false), "a\u{FFFD}b");
        assert_eq!(text(b"\x93\xFA\n\x93\n", Some("shift_jis"), false), "日\n\u{FFFD}\n");
        assert_eq!(text(b"", Some("shift_jis"), true), "");
    }

    #[test]
    fn what_is_shown_and_what_is_a_file() {
        let at = Url::parse("https://a.test/x?a=1&b=<\"").unwrap();
        let head = |status, headers: &[(&str, &str)]| Head {
            status,
            status_text: String::new(),
            headers: headers.iter().map(|(k, v)| (k.to_string(), v.to_string())).collect(),
            remote: None,
        };
        let kind = |kind: &str, body: &[u8]| match shown(&at, &head(200, &[("content-type", kind)]), body) {
            Shown::Page(page) => String::from_utf8(page.into_owned()).unwrap(),
            Shown::Picture(page) => format!("picture {page}"),
            Shown::File => "file".into(),
            Shown::Nothing => "nothing".into(),
        };
        assert_eq!(kind("Text/HTML; Charset=\"iso-8859-1\"", b"<p>\xE9"), "<p>é");
        assert!(kind("text/plain", b"<script>1</script>").contains("<pre>&lt;script&gt;1&lt;/script&gt;</pre>"));
        assert!(kind("application/problem+json", b"{}").contains("<pre>{}</pre>"));
        assert!(
            kind("image/png", b"x").starts_with("picture")
                && kind("image/png", b"x").contains("src=\"https://a.test/x?a=1&amp;b=&lt;&quot;\"")
        );
        assert_eq!((kind("application/pdf", b"%PDF"), kind("application/octet-stream", b"<p>")), ("file".into(), "file".into()));
        assert_eq!((kind("", b" <p>"), kind("", b"PK"), kind("", b"")), (" <p>".into(), "file".into(), String::new()));
        assert_eq!(shown(&at, &head(204, &[("content-type", "text/html")]), b""), Shown::Nothing);
        let attached = [("content-type", "text/html"), ("content-disposition", "Attachment; filename=a.html")];
        assert_eq!(shown(&at, &head(200, &attached), b"<p>"), Shown::File);
        assert_eq!(shown(&at, &head(404, &[("content-type", "text/html")]), b"no"), Shown::Page(Cow::Borrowed(b"no")));
    }
}
