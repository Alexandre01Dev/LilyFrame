//! Which network a process uses, chosen once at start-up (docs/cronet.md, "Choosing the network at start-up").
//!
//! 1. `LILYFRAME_NETWORK=system` keeps the built-in network; `LILYFRAME_NETWORK=cronet` requires Chromium's, and
//!    its absence is an error, never a silent fallback.
//! 2. `LILYFRAME_CRONET=<library>` names Chromium's library: FrogLight sets it from the project's `lilyframe_cronet`
//!    package, a host without a project sets it by hand.
//! 3. Otherwise the built-in network.
//!
//! A library that cannot be used gives one warning naming it and why, and the built-in network (except under
//! `LILYFRAME_NETWORK=cronet`). `LILYFRAME_TRACE_NET=1` prints the choice.

use std::path::PathBuf;
use std::sync::OnceLock;

use crate::Engine;

/// What the environment asks for.
#[derive(Debug, PartialEq)]
pub enum Wanted {
    System,
    /// Chromium's library at this path; `required`: no fallback.
    Cronet { path: PathBuf, required: bool },
}

/// The rule, apart from the environment: `network` is `LILYFRAME_NETWORK`, `library` is `LILYFRAME_CRONET`.
pub fn wanted(network: Option<&str>, library: Option<&std::ffi::OsStr>) -> Result<Wanted, String> {
    let library = library.filter(|l| !l.is_empty()).map(PathBuf::from);
    match network.map(str::trim).unwrap_or("") {
        "" => Ok(library.map_or(Wanted::System, |path| Wanted::Cronet { path, required: false })),
        "system" => Ok(Wanted::System),
        "cronet" => match library {
            Some(path) => Ok(Wanted::Cronet { path, required: true }),
            None => Err("LILYFRAME_NETWORK=cronet, but no Chromium library: install the lilyframe_cronet package or set LILYFRAME_CRONET".to_string()),
        },
        other => Err(format!("LILYFRAME_NETWORK must be 'system' or 'cronet', not '{other}'")),
    }
}

/// The network chosen.
pub enum Network {
    System,
    Cronet(&'static Engine),
    /// Chromium's network was required and cannot be used: every request fails with this, rather than going out
    /// through another stack.
    Unavailable(String),
}

/// The process's choice, made on first call from the environment, then kept.
pub fn network() -> &'static Network {
    static CHOSEN: OnceLock<Network> = OnceLock::new();
    CHOSEN.get_or_init(|| {
        let network = std::env::var("LILYFRAME_NETWORK").ok();
        let library = std::env::var_os("LILYFRAME_CRONET");
        let chosen = choose(wanted(network.as_deref(), library.as_deref()), |path| Engine::open(path));
        if std::env::var_os("LILYFRAME_TRACE_NET").is_some_and(|v| v == "1") {
            match &chosen {
                (Network::System, _) => eprintln!("net: system"),
                (Network::Cronet(e), path) => eprintln!("net: cronet {} ({})", e.version(), path.as_deref().map(|p| p.display().to_string()).unwrap_or_default()),
                (Network::Unavailable(why), _) => eprintln!("net: unavailable: {why}"),
            }
        }
        chosen.0
    })
}

/// The choice, given how to open a library (tests open none).
pub fn choose(wanted: Result<Wanted, String>, open: impl FnOnce(&std::path::Path) -> Result<Engine, String>) -> (Network, Option<PathBuf>) {
    match wanted {
        Err(e) => {
            eprintln!("lilyframe: {e}");
            (Network::Unavailable(e), None)
        }
        Ok(Wanted::System) => (Network::System, None),
        Ok(Wanted::Cronet { path, required }) => match open(&path) {
            Ok(engine) => (Network::Cronet(Box::leak(Box::new(engine))), Some(path)),
            Err(e) if required => {
                eprintln!("lilyframe: Chromium's network is required and cannot be used: {e}");
                (Network::Unavailable(e), Some(path))
            }
            Err(e) => {
                eprintln!("lilyframe: Chromium's network cannot be used, the built-in network serves instead: {e}");
                (Network::System, Some(path))
            }
        },
    }
}
