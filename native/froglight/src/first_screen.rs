//! macOS: the top of a long page shown by its host while the whole of it is compiled on another thread, as a browser
//! shows what it has read of a page that is still arriving. One picture of it: nothing of the top is kept, no script
//! hears of it, and what the user does over it waits for the page.

use lilyframe_host::Opened;
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::view::Host;

use crate::engine::Engine;
use crate::host::EngineHost;
use crate::renderer::Renderer;
use crate::view_out::{ViewOut, premultiplied};

/// How many of the page's elements its top is made of: several screens of the pages it is for.
pub const TOP: usize = 1000;
/// How many tags a page has for its top to be worth compiling apart: reading the sheets, which both do, is most of what a
/// page of two or three times as many takes.
const LONG: usize = 6 * TOP;
/// How many screens the top must fill: past them, what follows it does not move what is seen.
const SCREENS: f32 = 2.0;

/// Whether the file's page is long enough. (A count of its tags as they come: no page is read for it.)
pub fn long(file: &std::path::Path) -> bool {
    std::fs::read(file).is_ok_and(|html| tags(&html) >= LONG)
}

fn tags(html: &[u8]) -> usize {
    html.windows(2).filter(|w| w[0] == b'<' && w[1].is_ascii_alphabetic()).take(LONG).count()
}

/// Whether what follows a top `height` high, in a window `window` high, is out of sight for good.
fn fills(height: f32, window: f32) -> bool {
    window > 0.0 && height >= SCREENS * window
}

/// The page's top, `open`ed on this thread, drawn once where the window shows the page; `whole` says the page itself is
/// ready, which ends it. Whether it was shown.
pub fn show(
    e: &'static Engine,
    window: i32,
    renderer: &mut Renderer,
    out: &mut ViewOut,
    zoom: Option<f32>,
    open: impl FnOnce() -> Result<Opened, String>,
    whole: impl Fn() -> bool,
) -> bool {
    out.meet();
    let (opened, cut) = lilyframe_host::top_of(TOP, open);
    let Ok(mut opened) = opened else { return false };
    if !cut || whole() {
        return false;
    }
    if let Some(zoom) = zoom {
        opened.view.set_zoom(zoom);
    }
    let mut host = EngineHost::new(e, window, 1.0, ImageStore::new(std::mem::take(&mut opened.images)));
    host.images.set_site(opened.site.take());
    let shown = draw(e, window, renderer, out, &mut opened, &mut host, whole);
    let images = std::mem::replace(&mut host.images, ImageStore::new(Default::default()));
    host.drop_images(images);
    shown
}

fn draw(
    e: &'static Engine,
    window: i32,
    renderer: &mut Renderer,
    out: &mut ViewOut,
    opened: &mut Opened,
    host: &mut EngineHost<'static>,
    whole: impl Fn() -> bool,
) -> bool {
    let Some(layout) = out.wait_shown(&whole) else { return false };
    // (As the page's own frames are laid out: `run`.)
    let (w, h) = layout.pixels();
    let scale = w as f32 / (w as f32 / layout.scale).round().max(1.0) * opened.view.zoom();
    lilyframe_host::set_screen_scale(f64::from(layout.scale));
    host.set_scale(scale);
    let bounds = Rect::new(0.0, 0.0, w as f32 / scale, h as f32 / scale);
    let mut list = DrawList::new();
    host.images.begin_frame();
    if opened.view.frame(host, &mut list, bounds, scale).is_err() || !fills(opened.view.max_scroll_y() + bounds.h, bounds.h) || whole() {
        return false;
    }
    let Some(fbo) = out.begin_held(w, h) else { return false };
    let clear = premultiplied(layout.background);
    // SAFETY: the engine's context is this thread's; the surface is `begin_held`'s.
    unsafe { (e.engine_bind_render_target)(fbo, w, h) };
    renderer.draw(e, &list, w, h, scale, clear);
    let sent = out.end();
    // SAFETY: as above.
    unsafe { (e.engine_bind_window_framebuffer)(window) };
    sent
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_long_by_its_tags() {
        assert_eq!(tags(b"<p>a < b</p><!-- c --><br>"), 2);
        let mut page = "<li>x</li>".repeat(LONG - 1).into_bytes();
        assert_eq!(tags(&page), LONG - 1);
        page.extend(b"<b>");
        assert_eq!(tags(&page), LONG);
        page.extend(b"<b>");
        assert_eq!(tags(&page), LONG, "counted no further than it matters");
    }

    #[test]
    fn a_top_is_shown_only_when_what_follows_is_out_of_sight() {
        assert!(fills(1600.0, 800.0));
        assert!(!fills(1599.0, 800.0));
        assert!(!fills(1600.0, 0.0));
    }
}
