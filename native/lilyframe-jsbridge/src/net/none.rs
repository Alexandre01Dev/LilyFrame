//! Platforms without a transport yet (Linux, others): the network is refused with a clear message.

use std::sync::Arc;

use super::{BodyReader, Cancel, Head, Kind, NetError, Policy, Request, Socket, Url};

pub fn send(req: &Request, _: &Arc<Cancel>, _: &mut dyn FnMut(u64, u64)) -> Result<(Head, Box<dyn BodyReader>), NetError> {
    Err(NetError::new(Kind::Network, format!("NotSupportedError: {}: the bridge has no network transport on this platform", req.url.origin())))
}

pub fn connect_socket(url: &Url, _: &[String], _: &Policy, _: &Arc<Cancel>) -> Result<(Arc<dyn Socket>, String), NetError> {
    Err(NetError::new(Kind::Network, format!("NotSupportedError: {}: the bridge has no network transport on this platform", url.origin())))
}
