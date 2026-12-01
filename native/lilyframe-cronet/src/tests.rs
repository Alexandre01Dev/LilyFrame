//! The binding's pure parts. The engine over the stand-in: tests/engine.rs; the service: tests/service.rs; the ABI
//! from C and through a shared library: tests/abi.rs.

use crate::api::{byte_string, latin1, NAMES};
use crate::select::{choose, wanted, Network, Wanted};
use crate::{net_error_name, Error};
use std::ffi::OsStr;
use std::path::PathBuf;

#[test]
fn the_abi_has_no_user_agent() {
    // The table is what the binding can call, the header what any consumer can: neither has a user agent.
    assert!(NAMES.iter().all(|n| !n.to_ascii_lowercase().contains("agent")), "{NAMES:?}");
    let header = include_str!("../lfnet/lfnet.h");
    let code: String = header.split("/*").map(|part| part.split_once("*/").map_or(part, |(_, after)| after)).collect();
    assert!(!code.to_ascii_lowercase().contains("agent"), "a user agent in lfnet.h's declarations");
    assert!(header.contains("no option to set one"), "the header says so in words");
}

#[test]
fn the_table_is_the_headers() {
    // Every function the binding resolves is declared in lfnet.h, and every one lfnet.h declares is resolved.
    let header = include_str!("../lfnet/lfnet.h");
    let declared: Vec<&str> = header
        .lines()
        .filter_map(|l| l.strip_prefix("LFNET_EXPORT "))
        .filter_map(|d| d.split('(').next()?.split_whitespace().last().map(|n| n.trim_start_matches('*')))
        .collect();
    let mut a = declared.clone();
    let mut b = NAMES.to_vec();
    a.sort();
    b.sort();
    assert_eq!(a, b);
    assert!(header.contains("#define LFNET_ABI_VERSION 1u"));
    assert_eq!(crate::api::LFNET_ABI_VERSION, 1);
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
    // ERR_NAME_RESOLUTION_FAILED is not TLS; ERR_SSL_UNRECOGNIZED_NAME_ALERT is, and is -159, not -148.
    assert!(!Error::new(-137, "").is_tls());
    assert!(Error::new(-159, "").is_tls());
    assert_eq!(net_error_name(-159), Some("ERR_SSL_UNRECOGNIZED_NAME_ALERT"));
    assert_eq!(net_error_name(-148), None, "removed from Chromium before 159");
    assert_eq!(net_error_name(-906), Some("ERR_BLOB_REFERENCED_FILE_UNAVAILABLE"));
    assert!(Error::new(-118, "").is_timeout());
    assert!(Error::aborted().is_aborted());
    assert_eq!(Error::invalid("x").net, -4);
}

#[test]
fn the_environment_chooses() {
    let lib = Some(OsStr::new("/x/libcronet.dylib"));
    let at = Ok(Wanted::Cronet { path: PathBuf::from("/x/libcronet.dylib") });
    assert_eq!(wanted(None, None), Ok(Wanted::System));
    assert_eq!(wanted(Some(""), Some(OsStr::new(""))), Ok(Wanted::System));
    assert_eq!(wanted(None, lib), at, "a library named is the network asked for");
    assert_eq!(wanted(Some("system"), lib), Ok(Wanted::System));
    assert_eq!(wanted(Some(" cronet "), lib), at);
    assert!(wanted(Some("cronet"), None).unwrap_err().contains("LILYFRAME_CRONET"));
    assert!(wanted(Some("curl"), lib).unwrap_err().contains("'system' or 'cronet'"));
}

#[test]
fn an_unusable_library_is_an_error_never_a_fallback() {
    let broken = |_: &std::path::Path| Err::<crate::Engine, _>("not LilyFrame's network library".to_string());
    let path = PathBuf::from("/x/libcronet.dylib");
    // Named by LILYFRAME_CRONET alone or under LILYFRAME_NETWORK=cronet: the same Wanted, so the same refusal.
    for network in [None, Some("cronet")] {
        match choose(wanted(network, Some(path.as_os_str())), broken) {
            (Network::Unavailable(why), Some(named)) => assert!(why.contains("not LilyFrame's") && named == path, "{why}"),
            _ => panic!("{network:?}: a library named that fails must not fall back to the built-in network"),
        }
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
fn a_library_that_is_not_lfnet_is_refused() {
    #[cfg(target_vendor = "apple")]
    let system = "/usr/lib/libSystem.B.dylib";
    #[cfg(all(unix, not(target_vendor = "apple")))]
    let system = "libc.so.6";
    #[cfg(windows)]
    let system = "kernel32.dll";
    let e = crate::api::load(std::path::Path::new(system)).err().expect("the system's library has no lfnet");
    assert!(e.contains("not LilyFrame's network library (lfnet.h): it has no function lfnet_abi_version"), "{e}");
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
        remote: Some(crate::Connected { address: "[2001:db8::1]:443".parse().unwrap(), via: crate::Via::Proxy }),
    };
    let m = crate::service::head_message(3, &head);
    let parsed = crate::json::Json::parse(&m).unwrap();
    assert_eq!(parsed.get("status").and_then(|s| s.num()), Some(302.0));
    assert_eq!(parsed.get("location").and_then(|s| s.str()), Some("https://a.test/b"));
    assert_eq!(parsed.get("remote").and_then(|s| s.str()), Some("[2001:db8::1]:443"));
    assert_eq!(parsed.get("via").and_then(|s| s.str()), Some("proxy"));
    assert_eq!(parsed.get("headers").map(|h| h.array().len()), Some(2));
    assert_eq!(parsed.get("headers").unwrap().array()[1].array()[1].str(), Some("\u{e9}"));
    assert_eq!(parsed.get("n").and_then(|s| s.num()), Some(0.0));
}

#[test]
fn an_endpoint_says_whose_address_it_is() {
    use crate::api::{lfnet_endpoint, LFNET_VIA_CACHE, LFNET_VIA_CACHE_FROM_PROXY, LFNET_VIA_DIRECT, LFNET_VIA_PROXY};
    use crate::{Connected, Via};
    let at: std::net::SocketAddr = "10.0.0.7:8080".parse().unwrap();
    let with = |via: u8| Connected::of(&lfnet_endpoint { via, ..lfnet_endpoint::of(at) });
    assert_eq!(lfnet_endpoint::of(at).via, LFNET_VIA_DIRECT, "of() is a direct connection");
    for (raw, via, server) in [
        (LFNET_VIA_DIRECT, Via::Direct, Some(at)),
        (LFNET_VIA_PROXY, Via::Proxy, None),
        (LFNET_VIA_CACHE, Via::Cache, Some(at)),
        (LFNET_VIA_CACHE_FROM_PROXY, Via::CacheFromProxy, None),
    ] {
        let c = with(raw).unwrap();
        assert_eq!((c.address, c.via, c.server()), (at, via, server), "via {raw}");
    }
    // What the check cannot read, it cannot pass: an unknown `via`, an address of no family.
    assert_eq!(with(4), None);
    assert_eq!(Connected::of(&lfnet_endpoint { family: 0, ..lfnet_endpoint::of(at) }), None);
    let v6: std::net::SocketAddr = "[::1]:443".parse().unwrap();
    assert_eq!(Connected::of(&lfnet_endpoint::of(v6)).map(|c| c.address), Some(v6));
}
