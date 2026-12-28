//! Une barre de santé et un sac sur la scène d'un jeu, en Froglet et MOSS (../examples/hud.fletx). Le jeu n'a pas de fenêtre
//! ici : l'image que verrait un joueur va dans un fichier.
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

/// Les données du jeu. La page les montre et n'en garde rien.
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
        // Ce que le jeu a maintenant. Une valeur déjà connue ne coûte rien.
        hud.set("health", player.borrow().health)?;
        hud.set("items", &player.borrow().bag)?;
        if frame == 30 {
            // Le joueur boit une potion : un clic sur la deuxième case, comme le dirait une fenêtre.
            hud.pointer_down(40.0, 118.0, Button::Left, Mods::NONE)?;
            hud.pointer_up(40.0, 118.0, Button::Left, Mods::NONE)?;
        }
        hud.update()?;
        if hud.refresh(&mut picture)? {
            // Un moteur envoie ici les rectangles de `picture.frame().dirty` à sa texture.
            let player = player.borrow();
            println!("image {frame} : santé {}, {} sortes d’objets dans le sac", player.health, player.bag.len());
        }
    }
    if let Some(file) = std::env::args().nth(1) {
        picture::save(file, &picture, evening)?;
    }
    Ok(())
}

/// La scène du jeu : des collines sous un ciel du soir.
fn evening(x: u32, y: u32) -> [u8; 3] {
    let hills = 380.0 + 36.0 * (x as f32 / 110.0).sin() + 14.0 * (x as f32 / 37.0).sin();
    if y as f32 > hills { [30, 52, 58] } else { [70 + (y / 3) as u8, 62 + (y / 5) as u8, 112 + (y / 12) as u8] }
}
