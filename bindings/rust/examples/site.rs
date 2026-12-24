//! A page of the web, without a window: whose it is, its title, and its picture in a file.
//!
//!     cargo run --example site -- site.bmp https://example.com

mod picture;

use std::time::Duration;

use lilyframe_embed::{Event, Page, Picture, Status, ViewOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let given: Vec<String> = std::env::args().skip(1).collect();
    let address = given.get(1).map_or("https://example.com", String::as_str);
    let site = Page::open(address, ViewOptions { width: 900, height: 600, scale: 2.0, ..ViewOptions::default() })?;
    // Its pictures and its fonts come after it. (A page may never rest.)
    site.wait_idle(Duration::from_secs(10)).or_else(|e| if e.status() == Status::Timeout { Ok(()) } else { Err(e) })?;

    while let Some(event) = site.poll()? {
        match event {
            Event::Address { address, .. } => println!("the page of {address}"), // A window shows it to its user.
            Event::Loaded { title, .. } => println!("its title is {title}"),
            _ => {}
        }
    }
    let mut picture = Picture::new();
    site.refresh(&mut picture)?;
    if let Some(file) = given.first() {
        picture::save(file, &picture, |_, _| [255; 3])?;
    }
    Ok(())
}
