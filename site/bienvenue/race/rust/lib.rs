// The six works in Rust, for the harness (race.c). A panic stops here: the race then shows no figure.
mod bodies;
mod numbers;
mod shape;
mod sort;
mod trees;
mod words;

mod harness { unsafe extern "C" { pub fn race_at(done: i64); } }
pub(crate) fn race_at(done: i64) { unsafe { harness::race_at(done) } }

#[unsafe(no_mangle)]
pub extern "C" fn rust_run(work: i32, size: i64, sum: &mut i64) -> i32 {
    let done = std::panic::catch_unwind(|| match work {
        0 => sort::work(size),
        1 => bodies::work(size).to_bits() as i64,
        2 => trees::work(size),
        3 => words::work(size),
        4 => shape::work(size),
        _ => numbers::work(size),
    });
    match done {
        Ok(value) => { *sum = value; 0 }
        Err(_) => 1,
    }
}
