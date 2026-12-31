//! A page with a button that calls this program. No window here: the program presses the button itself, then keeps the picture.
mod picture;

use std::{cell::Cell, error::Error, rc::Rc, time::Duration};

use lilyframe_embed::{Button, Mods, Page, Picture, ViewOptions};

fn main() -> Result<(), Box<dyn Error>> {
    let options = ViewOptions { width: 320, height: 220, scale: 2.0, ..ViewOptions::default() };
    let page = Rc::new(Page::open(std::path::absolute("counter.html")?, options)?);
    let (count, own) = (Cell::new(0), Rc::downgrade(&page));
    page.define("add", move || {
        // What <button data-call="add"> calls.
        count.set(count.get() + 1);
        println!("the page called add: {}", count.get());
        if let Some(page) = own.upgrade() {
            let _ = page.set("count", count.get());
        }
    })?;
    page.wait_idle(Duration::from_secs(10))?;
    for _ in 0..3 {
        page.pointer_down(160.0, 150.0, Button::Left, Mods::NONE)?;
        page.pointer_up(160.0, 150.0, Button::Left, Mods::NONE)?;
        page.wait_idle(Duration::from_secs(10))?;
    }
    let mut shown = Picture::new();
    page.refresh(&mut shown)?;
    picture::save("counter.bmp", &shown, |_, _| [255, 255, 255])?;
    println!("counter.bmp");
    Ok(())
}
