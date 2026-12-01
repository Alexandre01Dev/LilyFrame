//! `lilyframe-cronet-service <Chromium's library>`: Chromium's network as a process, over standard input and output
//! (src/service.rs has the protocol). Without an argument, the library is `LILYFRAME_CRONET`'s.
//!
//! A library that cannot be used is a `fatal` message and exit status 1: the host decides what follows, the service
//! never falls back to another network.

use std::io::Write;
use std::path::PathBuf;

fn fatal(message: &str) -> ! {
    let line = format!("{{\"op\":\"fatal\",\"message\":{},\"n\":0}}\n", lilyframe_cronet::service::quote(message));
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(line.as_bytes());
    let _ = out.flush();
    std::process::exit(1);
}

fn main() {
    let Some(path) = std::env::args_os().nth(1).or_else(|| std::env::var_os("LILYFRAME_CRONET")).filter(|p| !p.is_empty()) else {
        fatal("no Chromium library: give its path as the argument, or in LILYFRAME_CRONET");
    };
    let engine = match lilyframe_cronet::Engine::open(&PathBuf::from(path)) {
        Ok(e) => Box::leak(Box::new(e)),
        Err(e) => fatal(&e),
    };
    lilyframe_cronet::service::serve(engine, std::io::stdin().lock(), Box::new(std::io::stdout()));
}
