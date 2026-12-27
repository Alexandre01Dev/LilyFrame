//! `std` inside a web page. wasm32-unknown-unknown has a std whose files, clocks, threads and process number do not work:
//! some answer an error, others stop the program. A crate of the engine takes this one under std's name
//! (`extern crate lilyframe_web_std as std;`, build.sh) and is compiled as it is.
//!
//! - `fs`: files in memory, put there by the page (`fs::put`) before the engine asks for them.
//! - `time`: the page's clock, `env.now` (performance.now) and `env.today` (Date.now).
//! - `thread`: a thread's work is done at once, on the only thread there is.

pub use ::std::*;

pub mod fs;
pub mod process;
pub mod thread;
pub mod time;
pub mod env;
