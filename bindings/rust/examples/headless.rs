//! A plain view, of the page of bindings/page, without a window: an application's loop as short as it can be. The user is
//! played by the program itself; the last picture is written in a file.
//!
//!     cargo run --example headless -- page.bmp

mod picture;

use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use lilyframe_embed::{Button, Event, KeyAction, Mods, Picture, View, ViewOptions, WheelUnit};

const FRAME: Duration = Duration::from_millis(16);
/// After this long without anything new, the user does the next thing.
const QUIET: Duration = Duration::from_millis(100);

/// What a window would tell the application, one thing at a time.
fn user(view: &View, step: usize) -> Result<bool, lilyframe_embed::Error> {
    let click = |x, y| {
        view.pointer_move(x, y, Mods::NONE)?;
        view.pointer_down(x, y, Button::Left, Mods::NONE)?;
        view.pointer_up(x, y, Button::Left, Mods::NONE)
    };
    match step {
        0 => click(100.0, 130.0)?,
        1 => click(200.0, 180.0)?,
        // (A key types its text; what an input method or a dictation gives has no key.)
        2 => view.key(KeyAction::Down, "KeyZ", Mods::SHIFT, Some("Z"))?,
        3 => view.key(KeyAction::Up, "KeyZ", Mods::SHIFT, None)?,
        4 => view.text("oé")?,
        5 => view.wheel(200.0, 300.0, 0.0, 1.0, WheelUnit::Notches, Mods::NONE)?,
        6 => view.resize(500, 420, 2.0)?,
        _ => return Ok(false),
    }
    Ok(true)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    // The wake comes from any thread: it only tells this loop, which sleeps until then.
    let (wake, woken) = mpsc::channel();
    let view = View::new(ViewOptions {
        width: 480,
        height: 400,
        wake: Some(Box::new(move || {
            let _ = wake.send(());
        })),
        ..ViewOptions::default()
    })?;
    view.load_folder(Path::new(env!("CARGO_MANIFEST_DIR")).join("../page"), "index.html")?;
    view.post(r#"{"host": "Rust"}"#)?;

    let mut picture = Picture::new();
    let mut step = 0;
    loop {
        let turn = view.update()?;
        while let Some(event) = view.poll()? {
            match event {
                Event::Message(json) => println!("the page says {json}"),
                Event::LoadFailed { why } | Event::Dead { why } => return Err(why.into()),
                Event::Open(address) => println!("the user wants to open {address}"),
                _ => {}
            }
        }
        if view.refresh(&mut picture)? {
            // Here a window would upload the rectangles of `frame.dirty` from `picture.pixels()`.
            let frame = picture.frame();
            println!("picture {}: {} by {}, {} rectangle(s) changed", frame.number, frame.width, frame.height, frame.dirty.len());
        }
        // Until the page wants its next turn, not oftener than a screen shows pictures, or until something happens.
        let pause = turn.next.unwrap_or(QUIET).clamp(FRAME, QUIET);
        if woken.recv_timeout(pause).is_err() && pause == QUIET {
            if !user(&view, step)? {
                break;
            }
            step += 1;
        }
    }

    if let Some(file) = std::env::args().nth(1) {
        picture::save(&file, &picture, |_, _| [255; 3])?;
        println!("the last picture is in {file}");
    }
    Ok(())
}
