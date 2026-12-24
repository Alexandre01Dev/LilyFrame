//! The page ../examples/hud.fletx by the names it has. Its values, functions and styles are in ../../typed/hud.rs, which `frog
//! embed` wrote: a wrong name or a wrong type is an error of rustc's.
//!
//!     cargo run --example typed

#[path = "../../typed/hud.rs"]
mod hud;

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use hud::{Hud, Item, Rank};
use lilyframe_embed::{Button, Mods, ViewOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../examples/hud.fletx");
    let page = Rc::new(Hud::open(file, ViewOptions { width: 292, height: 170, ..ViewOptions::default() })?);
    let sword = Item { name: "Sword".into(), count: 1, rank: Rank::Epic };
    let potion = Item { name: "Potion".into(), count: 5, rank: Rank::Common };
    let bag = Rc::new(RefCell::new(vec![sword, potion]));

    page.define_price(|name| if name == "Sword" { 250 } else { 12 })?;
    let (own, shown) = (bag.clone(), Rc::downgrade(&page));
    page.define_use(move |name| {
        println!("the player uses {name}");
        let mut bag = own.borrow_mut();
        bag.iter_mut().filter(|item| item.name == name).for_each(|item| item.count -= 1);
        if let Some(page) = shown.upgrade() {
            page.set_items(&bag).expect("a bag is a list of items");
        }
    })?;
    page.on_health(|now| println!("the page says health is {now}"));
    page.set_health(25)?;
    page.set_items(&bag.borrow())?;
    page.page().wait_idle(Duration::from_secs(10))?;

    println!("heal answers {}", page.heal(50)?);
    page.page().pointer_down(40.0, 118.0, Button::Left, Mods::NONE)?; // The second slot of the bag.
    page.page().pointer_up(40.0, 118.0, Button::Left, Mods::NONE)?;
    page.page().wait_idle(Duration::from_secs(10))?;
    let shown: Vec<String> =
        page.items()?.iter().map(|item| format!("{} {} {}", item.name, item.count, format!("{:?}", item.rank).to_lowercase())).collect();
    println!("{}", shown.join(", "));
    page.style().color_accent("#2f9e44")?;
    Ok(())
}
