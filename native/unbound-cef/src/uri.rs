//! URI escaping (include/capi/cef_parser_capi.h): `cef_uriencode`, `cef_uridecode`. OBS escapes a browser source's
//! local file with it before it makes its `http://absolute/<path>` address.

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
    fn a_path_is_escaped_as_obs_reads_it() {
        assert_eq!(encode("H:/lf build/é.html", false), "H%3A%2Flf%20build%2F%C3%A9.html");
        assert_eq!(encode("a b", true), "a+b");
        assert_eq!(decode("H%3A%2Flf%20build%2F%C3%A9.html", 1), "H:/lf build/é.html");
        assert_eq!(decode("a+b%2", 1 | 16), "a b%2");
        assert_eq!(decode("a%20b", 0), "a%20b");
    }
}
