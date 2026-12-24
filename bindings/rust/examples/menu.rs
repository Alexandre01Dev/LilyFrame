//! A settings menu in HTML, CSS and JavaScript (../examples/menu.html), bound to a program as a page in Froglet is:
//!
//!     cargo run --example menu -- menu.bmp

mod picture;

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use lilyframe_embed::{Button, Mods, Page, Picture, ViewOptions};

const LONG: Duration = Duration::from_secs(10);

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/menu.html");
    let menu =
        Page::open(page, ViewOptions { width: 294, height: 230, scale: 2.0, transparent: true, ..ViewOptions::default() })?;
    menu.set("name", "Zoé")?;
    menu.set("volume", 40)?;
    menu.on_change("volume", |volume: i64| println!("the volume is {volume}"));
    let open = Rc::new(Cell::new(true));
    let own = open.clone();
    menu.define("save", move || own.set(false))?;
    menu.define("quit", || println!("the player leaves"))?;

    // The player, played by this program: "+", then "Save".
    for (x, y) in [(260.0, 118.0), (249.0, 162.0)] {
        menu.wait_idle(LONG)?;
        menu.pointer_down(x, y, Button::Left, Mods::NONE)?;
        menu.pointer_up(x, y, Button::Left, Mods::NONE)?;
    }
    while open.get() {
        menu.update()?;
    }
    println!("saved: {}, volume {}", menu.get::<String>("name")?, menu.get::<i64>("volume")?);

    // The program calls the page too.
    println!("much lower: {}", menu.call::<i64>("change", -50)?);
    menu.set_style("--accent", "#2f9e44")?;
    menu.wait_idle(LONG)?;
    let mut picture = Picture::new();
    menu.refresh(&mut picture)?;
    if let Some(file) = std::env::args().nth(1) {
        picture::save(file, &picture, |_, _| [228, 228, 231])?;
    }
    Ok(())
}
