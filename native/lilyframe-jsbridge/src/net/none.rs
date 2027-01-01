//! Platforms without a transport (Linux, others; macOS until NSURLSession's has run and been audited there, the
//! `net-apple` feature): the network is refused with a clear message.

use std::net::IpAddr;
use std::sync::Arc;

use super::{BodyReader, Cancel, Head, Kind, NetError, Policy, Request, Socket, Url};

fn refused(url: &Url) -> NetError {
    let why = if cfg!(target_os = "macos") {
        "the bridge's macOS transport (NSURLSession) is not turned on yet: it has not run nor been audited (feature net-apple)"
    } else {
        "the bridge has no network transport on this platform"
    };
    NetError::new(Kind::Network, format!("NotSupportedError: {}: {why}", url.origin()))
}

pub fn send(req: &Request, _: &Arc<Cancel>, _: &mut dyn FnMut(u64, u64), _: &dyn Fn(Option<IpAddr>) -> Result<(), NetError>) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    Err(refused(&req.url))
}

pub fn connect_socket(url: &Url, _: &[String], _: Option<&str>, _: &[(String, String)], _: &Policy, _: &Arc<Cancel>, _: &dyn Fn(Option<IpAddr>) -> Result<(), NetError>) -> Result<(Arc<dyn Socket>, String, Option<IpAddr>), NetError> {
    Err(refused(url))
}
