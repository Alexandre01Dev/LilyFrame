pub use ::std::process::*;

/// (std's stops the program: there is no process.)
pub fn id() -> u32 {
    1
}
