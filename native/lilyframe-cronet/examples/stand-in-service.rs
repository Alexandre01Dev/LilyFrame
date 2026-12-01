//! `lilyframe-cronet-service`'s protocol (src/service.rs) over the crate's stand-in of Chromium's library
//! (src/testing.rs: plain HTTP/1.1, no Chromium), for the tests of the service's clients: unbound-electron's
//! test/cronet.test.cjs runs it when it was built (`cargo build --example stand-in-service`).
//!
//! An example, never shipped: it reports the stand-in's own version (`0.0.0.0-lilyframe-testing`), and nothing chooses
//! it at run time but a test naming its path.

fn main() {
    let stdin = std::io::stdin();
    lilyframe_cronet::service::serve(lilyframe_cronet::testing::engine(), stdin.lock(), Box::new(std::io::stdout()));
}
