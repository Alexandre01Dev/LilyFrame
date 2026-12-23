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

/// How many of the page's elements its top is made of, a third of them within these. (Wikipedia's first thousand are its
/// menus, hidden: a top of a thousand was one screen high, never shown.)
const TOP: std::ops::RangeInclusive<usize> = 2000..=4000;
/// How many tags a page has for its top to be worth compiling apart: reading the sheets, which both do, is most of what a
/// page of two or three times as many takes.
const LONG: usize = 6000;
/// How many tags are counted: more do not change what its top is.
const COUNTED: usize = 3 * *TOP.end();
/// How many screens the top must fill: past them, what follows it does not move what is seen. (A browser shows less: what
/// has come.)
const SCREENS: f32 = 1.25;
/// How many tops are made at most, each of twice as many elements as the one before it.
const DOUBLED: u32 = 4;

/// How many elements the top of the file's page is made of, when the page is long enough for one. (A count of its tags as
/// they come: no page is read for it.)
pub fn top(file: &std::path::Path) -> Option<usize> {
    of(tags(&lilyframe_host::held_files::read(file.to_str()?).ok()?))
}

fn of(tags: usize) -> Option<usize> {
    (tags >= LONG).then(|| (tags / 3).clamp(*TOP.start(), *TOP.end()))
}

fn tags(html: &[u8]) -> usize {
    html.windows(2).filter(|w| w[0] == b'<' && w[1].is_ascii_alphabetic()).take(COUNTED).count()
}

/// Whether what follows a top `height` high, in a window `window` high, is out of sight for good.
fn fills(height: f32, window: f32) -> bool {
    window > 0.0 && height >= SCREENS * window
}

/// What became of a top.
#[derive(Debug, PartialEq)]
enum Top {
    Shown,
    /// It does not fill the window: what follows it would move what is seen.
    Short,
    /// The page is ready, or cannot be shown so.
    Not,
}

/// The page's top (its first `most` elements), `open`ed on this thread, drawn once where the window shows the page; `whole` says the page itself is
/// ready, which ends it. One too short to be shown is made again of twice as many elements, this thread having nothing
/// else to do meanwhile: the first four thousand of a long article may be its menus and its contents, hidden, and its
/// page was shown a second later than its top could be. Whether it was shown.
pub fn show(
    e: &'static Engine,
    window: i32,
    renderer: &mut Renderer,
    out: &mut ViewOut,
    zoom: Option<f32>,
    most: usize,
    open: impl Fn() -> Result<Opened, String>,
    whole: impl Fn() -> bool,
) -> bool {
    out.meet();
    for most in (0..DOUBLED).map(|n| most << n) {
        match one(e, window, renderer, out, zoom, most, &open, &whole) {
            Top::Shown => return true,
            Top::Not => return false,
            Top::Short => crate::trace(&format!("the page's top of {most} elements is too short")),
        }
    }
    false
}

#[allow(clippy::too_many_arguments)]
fn one(
    e: &'static Engine,
    window: i32,
    renderer: &mut Renderer,
    out: &mut ViewOut,
    zoom: Option<f32>,
    most: usize,
    open: &impl Fn() -> Result<Opened, String>,
    whole: &impl Fn() -> bool,
) -> Top {
    let (opened, cut) = lilyframe_host::top_of(most, open);
    let Ok(mut opened) = opened else { return Top::Not };
    if !cut || whole() {
        return Top::Not;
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
    whole: &impl Fn() -> bool,
) -> Top {
    let Some(layout) = out.wait_shown(whole) else { return Top::Not };
    // (As the page's own frames are laid out: `run`.)
    let (w, h) = layout.pixels();
    let scale = w as f32 / (w as f32 / layout.scale).round().max(1.0) * opened.view.zoom();
    lilyframe_host::set_screen_scale(f64::from(layout.scale));
    host.set_scale(scale);
    let bounds = Rect::new(0.0, 0.0, w as f32 / scale, h as f32 / scale);
    let mut list = DrawList::new();
    host.images.begin_frame();
    let ok = opened.view.frame(host, &mut list, bounds, scale).is_ok();
    if !ok || whole() {
        return Top::Not;
    }
    if !fills(opened.view.max_scroll_y() + bounds.h, bounds.h) {
        return Top::Short;
    }
    let Some(fbo) = out.begin_held(w, h) else { return Top::Not };
    let clear = premultiplied(layout.background);
    // SAFETY: the engine's context is this thread's; the surface is `begin_held`'s.
    unsafe { (e.engine_bind_render_target)(fbo, w, h) };
    renderer.draw(e, &list, w, h, scale, clear);
    let sent = out.end(h, scale, &[]);
    // SAFETY: as above.
    unsafe { (e.engine_bind_window_framebuffer)(window) };
    if sent { Top::Shown } else { Top::Not }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_long_by_its_tags() {
        assert_eq!(tags(b"<p>a < b</p><!-- c --><br>"), 2);
        let page = "<li>x</li>".repeat(COUNTED + 1).into_bytes();
        assert_eq!(tags(&page), COUNTED, "counted no further than it matters");
        assert_eq!(of(LONG - 1), None);
        assert_eq!(of(LONG), Some(2000));
        assert_eq!(of(COUNTED), Some(4000));
    }

    #[test]
    fn a_top_is_shown_only_when_what_follows_is_out_of_sight() {
        assert!(fills(1000.0, 800.0));
        assert!(!fills(999.0, 800.0));
        assert!(!fills(1600.0, 0.0));
    }
}
