//! The rules of a fight, written in Froglet (../examples/rules.flet) and called by a program:
//!
//!     cargo run --example rules

use std::path::Path;

use lilyframe_embed::{Script, record};

record! {
    struct Hit { damage: i64, critical: bool }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let rules = Script::open(Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/rules.flet"))?;

    // The program's own dice: the same seed gives the same fight.
    let mut seed = 5u64;
    rules.define("random", move |most: u64| {
        seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (seed >> 33) % most
    })?;

    for _ in 0..3 {
        print!("level {}:", rules.get::<i64>("level")?);
        for _ in 0..10 {
            let hit: Hit = rules.call("strike", (10, 3))?;
            print!(" {}{}", hit.damage, if hit.critical { "!" } else { "" });
        }
        println!();
        rules.call::<i64>("levelUp", ())?;
    }
    Ok(())
}
