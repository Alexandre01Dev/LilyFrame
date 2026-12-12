//! URI escaping and parsing (include/capi/cef_parser_capi.h): `cef_uriencode`, `cef_uridecode`, `cef_parse_url`,
//! `cef_get_mime_type`. OBS escapes a browser source's local file with them before it makes its
//! `http://absolute/<path>` address, and its scheme handler (schemes.rs) parses that address back to the file.

use crate::strings::{self, CefStringUtf16};

/// Chromium's EscapeUrlEncodedData: every byte of the UTF-8 text but letters, digits and `!'()*-._~` as %XX; a space
/// as `+` when `use_plus`.
pub fn encode(text: &str, use_plus: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for &b in text.as_bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'!' | b'\'' | b'(' | b')' | b'*' | b'-' | b'.' | b'_' | b'~' => out.push(b as char),
            b' ' if use_plus => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// cef_uri_unescape_rule_t's UU_REPLACE_PLUS_WITH_SPACE.
const REPLACE_PLUS_WITH_SPACE: i32 = 16;

/// %XX sequences back to their bytes (read as UTF-8), unless `rule` is UU_NONE; `+` as a space when the rule says.
pub fn decode(text: &str, rule: i32) -> String {
    if rule == 0 {
        return text.to_owned();
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'%' if i + 3 <= bytes.len() => match std::str::from_utf8(&bytes[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok()) {
                Some(v) => {
                    out.push(v);
                    i += 3;
                    continue;
                }
                None => out.push(b'%'),
            },
            b'+' if rule & REPLACE_PLUS_WITH_SPACE != 0 => out.push(b' '),
            b => out.push(b),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// A URL's parts as `cef_urlparts_t` has them, as Chromium's GURL gives them: the whole address, its scheme, user
/// name, password, host, port (when the address names one), origin (`scheme://host[:port]/`), path, query and
/// fragment (without their `?` and `#`). None for an address that does not parse.
pub fn parts(text: &str) -> Option<[String; 10]> {
    let u = url::Url::parse(text.trim()).ok()?;
    let origin = match u.origin() {
        o @ url::Origin::Tuple(..) => format!("{}/", o.ascii_serialization()),
        url::Origin::Opaque(_) => String::new(),
    };
    Some([
        u.as_str().to_owned(),
        u.scheme().to_owned(),
        u.username().to_owned(),
        u.password().unwrap_or("").to_owned(),
        u.host_str().unwrap_or("").to_owned(),
        u.port().map(|p| p.to_string()).unwrap_or_default(),
        origin,
        u.path().to_owned(),
        u.query().unwrap_or("").to_owned(),
        u.fragment().unwrap_or("").to_owned(),
    ])
}

/// `parts` filled (`cef_urlparts_t`: ten strings in a row) with `url`'s; 0 for an address that does not parse.
#[no_mangle]
pub unsafe extern "C" fn cef_parse_url(url: *const CefStringUtf16, parts: *mut CefStringUtf16) -> i32 {
    let Some(all) = self::parts(&unsafe { strings::to_string(url) }) else { return 0 };
    if parts.is_null() {
        return 0;
    }
    for (i, part) in all.iter().enumerate() {
        let units: Vec<u16> = part.encode_utf16().collect();
        unsafe { strings::put16(parts.add(i), &units) };
    }
    1
}

/// The MIME type of a file extension (`html`, `.png`), as Chromium's net::GetMimeTypeFromExtension; empty for one it
/// does not know.
pub fn mime_type(extension: &str) -> String {
    let ext = extension.trim().trim_start_matches('.').to_ascii_lowercase();
    let mime = match ext.as_str() {
        "html" | "htm" | "shtml" | "shtm" => "text/html",
        "css" => "text/css",
        "js" | "mjs" => "text/javascript",
        "json" => "application/json",
        "xml" => "text/xml",
        "xhtml" | "xht" | "xhtm" => "application/xhtml+xml",
        "txt" | "text" => "text/plain",
        "png" => "image/png",
        "jpg" | "jpeg" | "jfif" | "pjpeg" | "pjp" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" | "svgz" => "image/svg+xml",
        "ico" => "image/x-icon",
        "bmp" => "image/bmp",
        "avif" => "image/avif",
        "woff" => "font/woff",
        "woff2" => "font/woff2",
        "ttf" => "font/ttf",
        "otf" => "font/otf",
        "wasm" => "application/wasm",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "ogg" | "oga" | "opus" => "audio/ogg",
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "pdf" => "application/pdf",
        _ => "",
    };
    mime.to_owned()
}

#[no_mangle]
pub unsafe extern "C" fn cef_get_mime_type(extension: *const CefStringUtf16) -> *mut CefStringUtf16 {
    strings::userfree(&mime_type(&unsafe { strings::to_string(extension) }))
}

#[no_mangle]
pub unsafe extern "C" fn cef_uriencode(text: *const CefStringUtf16, use_plus: i32) -> *mut CefStringUtf16 {
    strings::userfree(&encode(&unsafe { strings::to_string(text) }, use_plus != 0))
}

#[no_mangle]
pub unsafe extern "C" fn cef_uridecode(text: *const CefStringUtf16, _convert_to_utf8: i32, rule: i32) -> *mut CefStringUtf16 {
    strings::userfree(&decode(&unsafe { strings::to_string(text) }, rule))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_is_parsed_into_gurl_s_parts() {
        let p = parts("http://absolute/H:/obs/my%20overlay/index.html?scene=1#top").unwrap();
        assert_eq!(p[1..].to_vec(), ["http", "", "", "absolute", "", "http://absolute/", "/H:/obs/my%20overlay/index.html", "scene=1", "top"]);
        let p = parts("https://user:pw@Example.com:8443/a").unwrap();
        assert_eq!((p[2].as_str(), p[3].as_str(), p[4].as_str(), p[5].as_str(), p[6].as_str()), ("user", "pw", "example.com", "8443", "https://example.com:8443/"));
        assert!(parts("not an address").is_none());
        let units: Vec<u16> = "http://absolute/H:/a.png".encode_utf16().collect();
        let url = CefStringUtf16 { str: units.as_ptr() as *mut u16, length: units.len(), dtor: None };
        let mut out: Vec<CefStringUtf16> = (0..10).map(|_| CefStringUtf16 { str: std::ptr::null_mut(), length: 0, dtor: None }).collect();
        assert_eq!(unsafe { cef_parse_url(&url, out.as_mut_ptr()) }, 1);
        assert_eq!(unsafe { strings::to_string(&out[7]) }, "/H:/a.png");
        for s in &mut out {
            unsafe { strings::cef_string_utf16_clear(s) };
        }
        assert_eq!((mime_type("HTML"), mime_type(".png"), mime_type("unknown")), ("text/html".into(), "image/png".into(), String::new()));
    }

    #[test]
    fn a_path_is_escaped_as_obs_reads_it() {
        assert_eq!(encode("H:/lf build/é.html", false), "H%3A%2Flf%20build%2F%C3%A9.html");
        assert_eq!(encode("a b", true), "a+b");
        assert_eq!(decode("H%3A%2Flf%20build%2F%C3%A9.html", 1), "H:/lf build/é.html");
        assert_eq!(decode("a+b%2", 1 | 16), "a b%2");
        assert_eq!(decode("a%20b", 0), "a%20b");
    }
}
