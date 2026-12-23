//! A health bar and a bag over a game's scene, written in Froglet and MOSS (../examples/hud.fletx). The game has no window
//! here: the picture a player would see goes in a file.
//!
//!     cargo run --example hud -- hud.bmp

mod picture;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;

use lilyframe_embed::{Button, Mods, Page, Picture, ViewOptions, record};

record! {
    struct Item { name: String, count: i64, rank: Rank }
}

record! {
    enum Rank { Common = "common", Epic = "epic" }
}

/// The game's own data. The page shows it and keeps none of it.
struct Player {
    health: i64,
    bag: Vec<Item>,
}

impl Player {
    fn use_one(&mut self, name: &str) {
        let Some(item) = self.bag.iter_mut().find(|item| item.name == name) else { return };
        item.count -= 1;
        if name == "Potion" {
            self.health = (self.health + 50).min(100);
        }
        self.bag.retain(|item| item.count > 0);
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let sword = Item { name: "Sword".into(), count: 1, rank: Rank::Epic };
    let potion = Item { name: "Potion".into(), count: 5, rank: Rank::Common };
    let player = Rc::new(RefCell::new(Player { health: 25, bag: vec![sword, potion] }));

    let page = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/hud.fletx");
    let hud = Page::open(page, ViewOptions { width: 420, height: 240, scale: 2.0, transparent: true, ..ViewOptions::default() })?;
    hud.define("price", |item: String| if item == "Sword" { 250 } else { 12 })?;
    let own = player.clone();
    hud.define("use", move |item: String| own.borrow_mut().use_one(&item))?;

    let mut picture = Picture::new();
    for frame in 0..60 {
        // What the game has now. A value the page has already costs nothing.
        hud.set("health", player.borrow().health)?;
        hud.set("items", &player.borrow().bag)?;
        if frame == 30 {
            // The player drinks a potion: a click on the second slot, as a window would tell it.
            hud.pointer_down(40.0, 118.0, Button::Left, Mods::NONE)?;
            hud.pointer_up(40.0, 118.0, Button::Left, Mods::NONE)?;
        }
        hud.update()?;
        if hud.refresh(&mut picture)? {
            // An engine uploads the rectangles of `picture.frame().dirty` to its texture here.
            let player = player.borrow();
            println!("frame {frame}: health {}, {} kinds of things in the bag", player.health, player.bag.len());
        }
    }
    if let Some(file) = std::env::args().nth(1) {
        picture::save(file, &picture, evening)?;
    }
    Ok(())
}

/// The game's scene: hills under an evening sky.
fn evening(x: u32, y: u32) -> [u8; 3] {
    let hills = 380.0 + 36.0 * (x as f32 / 110.0).sin() + 14.0 * (x as f32 / 37.0).sin();
    if y as f32 > hills { [30, 52, 58] } else { [70 + (y / 3) as u8, 62 + (y / 5) as u8, 112 + (y / 12) as u8] }
}
