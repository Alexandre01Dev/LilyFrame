//! The binding's pure parts. The engine over the stand-in: tests/engine.rs; the service: tests/service.rs.

use crate::api::{byte_string, latin1, NAMES};
use crate::select::{choose, wanted, Network, Wanted};
use crate::{net_error_name, Error};
use std::ffi::OsStr;
use std::path::PathBuf;

#[test]
fn the_engine_cannot_set_a_user_agent() {
    // The table is what the binding can call: no user agent setter is in it.
    assert!(NAMES.iter().all(|n| !n.to_ascii_lowercase().contains("user_agent")), "{NAMES:?}");
    assert!(NAMES.contains(&"Cronet_EngineParams_enable_check_result_set"));
}

#[test]
fn header_values_are_byte_strings() {
    assert_eq!(byte_string("caf\u{e9}"), b"caf\xe9");
    assert_eq!(latin1(b"caf\xe9"), "caf\u{e9}");
    // Beyond U+00FF, a value is not a byte string: its UTF-8 goes out.
    assert_eq!(byte_string("\u{1f438}"), "\u{1f438}".as_bytes());
    for b in 0u8..=255 {
        assert_eq!(byte_string(&latin1(&[b])), vec![b]);
    }
}

#[test]
fn errors_keep_chromium_numbers() {
    assert_eq!(net_error_name(-105), Some("ERR_NAME_NOT_RESOLVED"));
    assert_eq!(Error::new(-202, "net::ERR_CERT_AUTHORITY_INVALID").name(), "ERR_CERT_AUTHORITY_INVALID");
    assert_eq!(Error::new(-9999, "x").name(), "ERR_-9999");
    assert!(Error::new(-202, "").is_tls());
    assert!(Error::new(-107, "").is_tls());
    assert!(!Error::new(-105, "").is_tls());
    assert!(Error::new(-118, "").is_timeout());
    assert!(Error::aborted().is_aborted());
    let refused = Error::result(-105, "the request");
    assert_eq!(refused.net, -4);
    assert!(refused.message.contains("Cronet_RESULT_ILLEGAL_ARGUMENT_INVALID_HTTP_HEADER"), "{}", refused.message);
}

#[test]
fn the_environment_chooses() {
    let lib = Some(OsStr::new("/x/libcronet.dylib"));
    let at = |required| Ok(Wanted::Cronet { path: PathBuf::from("/x/libcronet.dylib"), required });
    assert_eq!(wanted(None, None), Ok(Wanted::System));
    assert_eq!(wanted(Some(""), Some(OsStr::new(""))), Ok(Wanted::System));
    assert_eq!(wanted(None, lib), at(false));
    assert_eq!(wanted(Some("system"), lib), Ok(Wanted::System));
    assert_eq!(wanted(Some("cronet"), lib), at(true));
    assert!(wanted(Some("cronet"), None).unwrap_err().contains("LILYFRAME_CRONET"));
    assert!(wanted(Some("curl"), lib).unwrap_err().contains("'system' or 'cronet'"));
}

#[test]
fn an_unusable_library_falls_back_only_when_allowed() {
    let broken = |_: &std::path::Path| Err::<crate::Engine, _>("not Cronet's C API".to_string());
    let path = PathBuf::from("/x/libcronet.dylib");
    assert!(matches!(choose(Ok(Wanted::Cronet { path: path.clone(), required: false }), broken).0, Network::System));
    match choose(Ok(Wanted::Cronet { path, required: true }), broken).0 {
        Network::Unavailable(why) => assert!(why.contains("not Cronet")),
        _ => panic!("a required library that fails must not fall back"),
    }
    assert!(matches!(choose(Ok(Wanted::System), |_: &std::path::Path| panic!("nothing to open")).0, Network::System));
    assert!(matches!(choose(Err("bad".to_string()), broken).0, Network::Unavailable(_)));
}

#[test]
fn a_missing_library_is_named() {
    let e = crate::api::load(std::path::Path::new("/nonexistent/libcronet.dylib")).err().expect("no such file");
    assert!(e.contains("/nonexistent/libcronet.dylib") && e.contains("cannot be loaded"), "{e}");
}

#[test]
fn a_library_that_is_not_cronet_is_refused() {
    #[cfg(target_vendor = "apple")]
    let system = "/usr/lib/libSystem.B.dylib";
    #[cfg(all(unix, not(target_vendor = "apple")))]
    let system = "libc.so.6";
    #[cfg(windows)]
    let system = "kernel32.dll";
    let e = crate::api::load(std::path::Path::new(system)).err().expect("the system's library has no Cronet");
    assert!(e.contains("no function Cronet_Buffer_Create"), "{e}");
}

#[test]
fn messages_frame_their_payload() {
    let input = b"{\"id\":7,\"op\":\"send\",\"url\":\"http://a/\",\"n\":3}\nabc{\"id\":7,\"op\":\"cancel\",\"n\":0}\n";
    let mut input = std::io::BufReader::new(&input[..]);
    let (m, body) = crate::service::read_message(&mut input).unwrap().unwrap();
    assert_eq!(m.get("op").and_then(|o| o.str()), Some("send"));
    assert_eq!(body, b"abc");
    let (m, body) = crate::service::read_message(&mut input).unwrap().unwrap();
    assert_eq!(m.get("op").and_then(|o| o.str()), Some("cancel"));
    assert!(body.is_empty());
    assert!(crate::service::read_message(&mut input).unwrap().is_none());
    let mut short = std::io::BufReader::new(&b"{\"n\":5}\nab"[..]);
    assert!(crate::service::read_message(&mut short).is_err());
    let mut negative = std::io::BufReader::new(&b"{\"n\":-1}\n"[..]);
    assert!(crate::service::read_message(&mut negative).is_err());
}

#[test]
fn a_head_message_carries_everything() {
    let head = crate::Head {
        status: 302,
        status_text: "Found".into(),
        headers: vec![("Location".into(), "/b".into()), ("X-\"q\"".into(), "\u{e9}".into())],
        url: "https://a.test/".into(),
        protocol: "h2".into(),
        cached: false,
        location: Some("https://a.test/b".into()),
    };
    let m = crate::service::head_message(3, &head);
    let parsed = crate::json::Json::parse(&m).unwrap();
    assert_eq!(parsed.get("status").and_then(|s| s.num()), Some(302.0));
    assert_eq!(parsed.get("location").and_then(|s| s.str()), Some("https://a.test/b"));
    assert_eq!(parsed.get("headers").map(|h| h.array().len()), Some(2));
    assert_eq!(parsed.get("headers").unwrap().array()[1].array()[1].str(), Some("\u{e9}"));
    assert_eq!(parsed.get("n").and_then(|s| s.num()), Some(0.0));
}
