//! The top of a long page shown by its host while the whole of it is compiled on another thread, as a browser
//! shows what it has read of a page that is still arriving. One picture of it: nothing of the top is kept, no script
//! hears of it, and what the user does over it waits for the page.

use lilyframe_host::{Opened, TopEnd};
use lilyframe_host::draw::{DrawList, Rect};
use lilyframe_host::images::ImageStore;
use lilyframe_host::view::Host;

use crate::engine::Engine;
use crate::host::EngineHost;
use crate::renderer::Renderer;
use crate::view_out::{ViewOut, premultiplied};

/// How many of the page's nodes its top is made of, its texts among them: a third of its tags within these. (Wikipedia's
/// first thousand are its menus, hidden: a top of a thousand was one screen high, never shown.)
const TOP: std::ops::RangeInclusive<usize> = 2000..=4000;
/// How many of them follow the first text of its paragraphs, the top longer than that until as many do: an article's
/// menus and its contents, hidden, may be its first four thousand nodes, and that top was made for nothing. (Of ten long
/// pages, the one that did not fill its window with four thousand nodes did so 420 after its first paragraph.)
const AFTER: usize = 750;
/// The longest it is made for them, in nodes, and the most text it has, in bytes.
const LONGEST: usize = 6000;
const TEXT: usize = 60_000;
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

/// Where the top of the file's page ends, when the page is long enough for one. (By its tags as they come: no page is read
/// for it.)
pub fn top(file: &std::path::Path) -> Option<TopEnd> {
    first(&lilyframe_host::held_files::read(file.to_str()?).ok()?)
}

fn of(tags: usize) -> Option<usize> {
    (tags >= LONG).then(|| (tags / 3).clamp(*TOP.start(), *TOP.end()))
}

/// Where the first top of a page of `html` ends, when it is long enough for one.
fn first(html: &[u8]) -> Option<TopEnd> {
    of(tags(html)).map(|nodes| end(nodes, has_paragraphs(html)))
}

fn end(nodes: usize, paragraphs: bool) -> TopEnd {
    TopEnd { nodes, after: AFTER, most_nodes: if paragraphs { LONGEST } else { nodes }, most_text: TEXT }
}

/// The `n`th top made, twice as long as the one before it.
fn longer(top: TopEnd, n: u32) -> TopEnd {
    TopEnd { nodes: top.nodes << n, after: top.after << n, most_nodes: top.most_nodes << n, most_text: top.most_text << n }
}

/// As `top`, for a window of FrogLight's own, whose page nobody has seen before (`page`, its file, or a bundle's own page): none
/// for one that a browser would not show yet (`waits_for_a_script`), which would show itself as its script leaves it, not
/// as it is written.
#[cfg(windows)]
pub fn top_in_own_window(site: &std::path::Path, page: &str) -> Option<TopEnd> {
    if let Some(shape) = lilyframe_host::prepared::page_shape(page, LONG) {
        return if shape.script_first { None } else { of(shape.elements).map(|nodes| end(nodes, shape.paragraphs)) };
    }
    let html = lilyframe_host::held_files::read(site.join(page).to_str()?).ok()?;
    first(&html).filter(|_| !waits_for_a_script(&html))
}

/// Whether a script of the page's head runs before anything is shown: one that is neither deferred, asynchronous, a module
/// nor data (a theme put on the root before the first picture, most often).
#[cfg(any(windows, test))]
fn waits_for_a_script(html: &[u8]) -> bool {
    /// As far as a head without a `<body>` after it is looked for.
    const HEAD: usize = 256 << 10;
    let head = String::from_utf8_lossy(&html[..html.len().min(HEAD)]).to_ascii_lowercase();
    let head = &head[..head.find("<body").unwrap_or(head.len())];
    head.match_indices("<script").any(|(at, _)| {
        let tag = &head[at + 7..];
        let tag = &tag[..tag.find('>').unwrap_or(tag.len())];
        let has = |name: &str| tag.split(|c: char| c.is_ascii_whitespace() || c == '/').any(|a| a.split('=').next() == Some(name));
        let kind = tag.split_once("type=").map(|(_, v)| v.trim_start_matches(['"', '\'']).split(['"', '\'', ' ']).next().unwrap_or(""));
        lilyframe_host::script_runs_first(has("src"), has("async"), has("defer"), kind)
    })
}

fn has_paragraphs(html: &[u8]) -> bool {
    html.windows(3).any(|w| w[0] == b'<' && w[1] | 0x20 == b'p' && (w[2] == b'>' || w[2].is_ascii_whitespace()))
}

fn tags(html: &[u8]) -> usize {
    html.windows(2).filter(|w| w[0] == b'<' && w[1].is_ascii_alphabetic()).take(COUNTED).count()
}

/// How high a top must be in a window `window` high for what follows it to be out of sight for good.
fn filling(window: f32) -> f32 {
    SCREENS * window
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

/// The page's top (what is before `end`), `open`ed on this thread, drawn once where the window shows
/// the page; `whole` says the page itself is ready, which ends it. One too short to be shown is made again twice as
/// long, this thread having nothing else to do meanwhile. Whether it was shown.
pub fn show(
    e: &'static Engine,
    window: i32,
    renderer: &mut Renderer,
    out: &mut ViewOut,
    zoom: Option<f32>,
    end: TopEnd,
    open: impl Fn() -> Result<Opened, String>,
    whole: impl Fn() -> bool,
) -> bool {
    out.meet();
    for top in (0..DOUBLED).map(|n| longer(end, n)) {
        match one(e, window, renderer, out, zoom, top, &open, &whole) {
            Top::Shown => return true,
            Top::Not => return false,
            Top::Short => crate::trace(&format!("the page's top of {} nodes or more is too short", top.nodes)),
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
    top: TopEnd,
    open: &impl Fn() -> Result<Opened, String>,
    whole: &impl Fn() -> bool,
) -> Top {
    let (opened, cut) = lilyframe_host::top_of(top, open);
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
    if bounds.h <= 0.0 {
        return Top::Not;
    }
    let filled = opened.view.frame_filling(host, &mut list, bounds, scale, filling(bounds.h));
    if whole() {
        return Top::Not;
    }
    match filled {
        Ok(true) => {}
        Ok(false) => return Top::Short,
        Err(_) => return Top::Not,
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

/// A window of FrogLight's own made before its page is ready, the page's top in it when `shown`: the page goes on in it.
#[cfg(windows)]
pub struct Made {
    pub window: i32,
    pub hwnd: usize,
    pub renderer: Renderer,
    pub shown: bool,
}

/// `show`, in a window of FrogLight's own, made here for it at `size` (its title is the page's: `title`). A page of 600 KB
/// takes half a second to compile and to lay out whole, its window empty meanwhile; its top is there as soon as a short page.
/// None when no window was made: the page's opening makes it.
#[cfg(windows)]
pub fn in_own_window(
    e: &'static Engine,
    size: (i32, i32),
    end: TopEnd,
    open: impl Fn() -> Result<Opened, String>,
    title: impl Fn(&Opened) -> String,
    whole: impl Fn() -> bool,
) -> Option<Made> {
    let mut made: Option<Made> = None;
    for top in (0..DOUBLED).map(|n| longer(end, n)) {
        let (opened, cut) = lilyframe_host::top_of(top, &open);
        let Ok(mut opened) = opened else { break };
        if !cut || whole() || opened.view.has_failed() {
            break;
        }
        crate::trace("the page's top opened");
        if made.is_none() {
            made = Some(Made::new(e, size, &title(&opened))?);
        }
        let window = made.as_mut()?;
        match window.draw(e, &mut opened) {
            Top::Short => crate::trace(&format!("the page's top of {} nodes or more is too short", top.nodes)),
            Top::Shown => {
                window.shown = true;
                crate::trace("the page's top shown in its window");
                break;
            }
            Top::Not => break,
        }
    }
    made
}

#[cfg(windows)]
impl Made {
    fn new(e: &'static Engine, (w, h): (i32, i32), title: &str) -> Option<Made> {
        let title = std::ffi::CString::new(title.replace('\0', " ")).ok()?;
        let before = crate::win_polish::thread_windows();
        crate::sys::keep_window_while_busy();
        // SAFETY: the engine is started, on this thread, which is the loop's; it copies the title. (Made hidden: the hint was
        // set as the engine started.)
        let window = unsafe {
            let window = (e.window_create)(w, h, title.as_ptr(), 0);
            if window <= 0 {
                return None;
            }
            (e.window_set_hidden_hint)(0);
            (e.window_make_context_current)(window);
            (e.window_set_vsync)(window, 1);
            window
        };
        let hwnd = crate::win_polish::find_new_thread_window(&before);
        // (Shown to the system alone until its first picture is in it, as `run` does.)
        if std::env::var_os("FROGLIGHT_NOT_CLOAKED").is_none() && crate::win_polish::cloak(hwnd, true) {
            // (The engine shows it at the next poll, which would be after the page's opening: the window came then, faded in.
            // Nothing of the page's hears these events.)
            unsafe {
                (e.window_show)(window);
                (e.window_poll_events)();
            }
            crate::trace("window shown for the page's top, cloaked");
        }
        match Renderer::new(e, window) {
            Ok(renderer) => Some(Made { window, hwnd: hwnd as usize, renderer, shown: false }),
            Err(why) => {
                eprintln!("froglight: no window for the page's top: {why}");
                unsafe { (e.window_destroy)(window) };
                None
            }
        }
    }

    fn draw(&mut self, e: &'static Engine, opened: &mut Opened) -> Top {
        let (w, h, points, _) = crate::window_sizes(e, self.window);
        if w <= 0 || h <= 0 || points <= 0 {
            return Top::Not;
        }
        let scale = w as f32 / points as f32;
        lilyframe_host::set_screen_scale(f64::from(scale));
        let mut host = EngineHost::new(e, self.window, scale, ImageStore::new(std::mem::take(&mut opened.images)));
        host.images.set_site(opened.site.take());
        host.set_scale(scale);
        host.images.begin_frame();
        let bounds = Rect::new(0.0, 0.0, w as f32 / scale, h as f32 / scale);
        let mut list = DrawList::new();
        let filled = opened.view.frame_filling(&mut host, &mut list, bounds, scale, filling(bounds.h));
        let top = match filled {
            Ok(true) => {
                // SAFETY: the engine's context is this thread's, and the window its.
                unsafe {
                    (e.window_clear)(self.window);
                    (e.render_set_viewport)(self.window);
                }
                self.renderer.draw(e, &list, w, h, scale, 0xFFFF_FFFF);
                crate::screen_room::takes();
                unsafe { (e.render_swap_buffers)(self.window) };
                // (Un-cloaked at once, the window was white for a beat, one time in six.)
                crate::win_polish::until_composed();
                if !crate::win_polish::cloak(self.hwnd as _, false) {
                    unsafe { (e.window_show)(self.window) };
                }
                Top::Shown
            }
            Ok(false) => Top::Short,
            Err(_) => Top::Not,
        };
        let images = std::mem::replace(&mut host.images, ImageStore::new(Default::default()));
        host.drop_images(images);
        top
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_whose_head_runs_a_script_first_is_not_shown_by_its_top() {
        let waits = |head: &str| waits_for_a_script(format!("<!DOCTYPE html><html><head>{head}</head><body><script>late()</script>").as_bytes());
        for head in ["<script>document.documentElement.className = 'dark'</script>", "<SCRIPT src=a.js></SCRIPT>", "<script defer>x()</script>", "<script type=\"text/javascript\">x()</script>", "<script type=application/froglet src=a></script>"] {
            assert!(waits(head), "{head}");
        }
        for head in ["", "<script src=a.js defer></script>", "<script async src='a.js'></script>", "<script type=module>x()</script>", "<script type='application/ld+json'>{}</script>", "<script type=\"importmap\">{}</script>"] {
            assert!(!waits(head), "{head}");
        }
    }

    #[test]
    fn a_page_is_long_by_its_tags() {
        assert_eq!(tags(b"<p>a < b</p><!-- c --><br>"), 2);
        let page = "<li>x</li>".repeat(COUNTED + 1).into_bytes();
        assert_eq!(tags(&page), COUNTED, "counted no further than it matters");
        assert_eq!(of(LONG - 1), None);
        assert_eq!(of(LONG), Some(2000));
        assert_eq!(of(COUNTED), Some(4000));
    }

    /// A page's first top, opened as `one` does: whether it fills a window, its nodes, and its text in bytes.
    fn first_top(name: &str, page: &str) -> (bool, usize, usize) {
        let folder = std::env::temp_dir().join(format!("froglight-top-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("index.html");
        std::fs::write(&file, page).unwrap();
        let (w, h) = (1280.0, 776.0);
        let open = || lilyframe_host::open_site(folder.to_str().unwrap(), "index.html", w, h, None);
        let (opened, cut) = lilyframe_host::top_of(first(page.as_bytes()).unwrap(), open);
        assert!(cut, "{name} is longer than its top");
        let mut opened = opened.unwrap();
        let mut list = DrawList::new();
        let bounds = Rect::new(0.0, 0.0, w as f32, h as f32);
        let filled = opened.view.frame_filling(&mut crate::test_host::FakeHost, &mut list, bounds, 1.0, filling(bounds.h)).unwrap();
        assert_eq!(list.items.is_empty(), !filled, "{name}: drawn only when it is shown");
        let dom = opened.live.as_ref().unwrap().dom();
        let text = dom.nodes.iter().filter(|e| e.tag == "#text").map(|e| e.text.as_deref().unwrap_or_default().len()).sum();
        std::fs::remove_dir_all(&folder).unwrap();
        (filled, dom.nodes.len(), text)
    }

    /// A paragraph of 400 letters, a link in it.
    fn paragraph() -> String {
        format!("<p>{}<a href=x>a link</a>{}</p>", "some words ".repeat(18), " more words".repeat(17))
    }

    #[test]
    fn a_long_page_shows_its_first_top() {
        let article = paragraph().repeat(4000);
        assert!(first_top("article", &format!("<!DOCTYPE html><body>{article}")).0);
        // Its menus and its contents first, most of its first four thousand nodes, hidden.
        let menus = "<li><a href=x>an entry</a></li>".repeat(1400);
        let page = format!("<!DOCTYPE html><style>nav {{ display: none }}</style><body><nav><ul>{menus}</ul></nav>{article}");
        let (filled, nodes, _) = first_top("menus", &page);
        assert!(filled && nodes < LONGEST, "{nodes} nodes");
    }

    #[test]
    fn a_top_is_bounded_whatever_its_page() {
        // Nothing to see for longer than it can be, whether its paragraphs come after that or nowhere.
        for (last, most) in [("<p>x</p>", LONGEST), ("", *TOP.end())] {
            let (filled, nodes, _) = first_top("hidden", &format!("<!DOCTYPE html><body><div hidden>{}</div>{last}", "<i>x</i>".repeat(20_000)));
            assert!(!filled && nodes <= most + 10, "{nodes} nodes");
        }
        // One box of text.
        let (filled, _, text) = first_top("box", &format!("<!DOCTYPE html><body><div>{}</div>{}", "word ".repeat(20_000), "<i>x</i>".repeat(7000)));
        assert!(filled && text <= TEXT, "{text} bytes");
    }
}
