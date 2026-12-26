//! A site bound to the application, without a window: the purse and the prices are the application's.
//!
//!     cargo run --example bound -- [address [picture.bmp]]        the shop of ../site, after: python3 ../site/serve.py

mod picture;

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use lilyframe_embed::{Button, Mods, Page, Picture, ViewOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut given = std::env::args().skip(1);
    let address = given.next().unwrap_or_else(|| "http://127.0.0.1:8123/shop.html".to_owned());
    let shop = address.split('/').take(3).collect::<Vec<_>>().join("/"); // "http://127.0.0.1:8123"

    let (gold, off) = (Rc::new(Cell::new(100)), Rc::new(Cell::new(0)));
    let page = Page::new(ViewOptions { width: 360, height: 260, scale: 2.0, ..ViewOptions::default() })?;
    let (purse, less) = (gold.clone(), off.clone());
    page.define("buy", move |item: String| {
        // The site names an item. What it costs is looked up here.
        let price = match item.as_str() {
            "Potion" => 12,
            "Sword" => 90,
            _ => return Err(format!("no {item} is sold here")),
        };
        let price = (price * (100 - less.get()) + 50) / 100;
        if price > purse.get() {
            return Ok("Not enough gold".to_owned());
        }
        purse.set(purse.get() - price);
        println!("bought: {item} for {price}, {} gold left", purse.get());
        Ok(format!("Sold: {item}"))
    })?;
    page.allow(&shop, &["buy"], &["gold"])?;
    page.show(&address)?;
    page.set("gold", gold.get())?;
    page.wait_idle(Duration::from_secs(30))?;

    // Clicks on its buttons, as a window would pass them on, and what the site says then.
    let click = |y: f32| -> Result<(), lilyframe_embed::Error> {
        page.pointer_down(180.0, y, Button::Left, Mods::NONE)?;
        page.pointer_up(180.0, y, Button::Left, Mods::NONE)?;
        page.wait_idle(Duration::from_secs(30))?;
        page.set("gold", gold.get())?; // the site shows it: lilyframe.values.gold
        println!("the site: {}", page.run::<String>("document.getElementById('said').textContent", Some(&shop))?);
        Ok(())
    };
    click(106.0)?; // Potion
    click(158.0)?; // Sword

    off.set(25);
    println!("{} prices of the site's are lower", page.call::<i64>("discount", off.get())?);
    click(158.0)?;

    let mut picture = Picture::new();
    page.wait_idle(Duration::from_secs(30))?;
    page.refresh(&mut picture)?;
    if let Some(file) = given.next() {
        picture::save(file, &picture, |_, _| [255; 3])?;
    }
    Ok(())
}
