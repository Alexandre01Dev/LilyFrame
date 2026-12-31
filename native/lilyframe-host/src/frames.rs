//! Iframes showing a page of the site, their `srcdoc` or the HTML of a `data:` src, natively (the C# host's
//! LilyFrameView.Iframes): each page compiled in the process by the Rust compiler and laid out by the core in a
//! document of its own, drawn by a view of its own (nested) in the iframe's content box, in the page's painting order
//! (it scrolls and clips with the page), with its own scrolling and scrollbar. The pointer over an iframe goes to its
//! page (the wheel too, back to the page around it when the frame cannot scroll that way), and the keys while the
//! iframe has the focus (a press in it gives it the focus). An iframe with `data-lily-webview`, or at a web address
//! without a page of ours, is the host's (`Host::frame_texture`, the web view module).

use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use crate::draw::{DrawList, Rect, snap};
use crate::goes::{Asks, Go, Move, Routed, Whom, may_go};
use crate::input::{Pointer, PointerKind};
use crate::page::Iframe;
use crate::scripts::{JsWorld, Scripts};
use crate::session::Input;
use crate::view::{Host, View};
use lilyframe_compiler::node::Sandbox;

/// What runs the scripts of a page's iframes: a new world of the JS bridge for each (None when the bridge is not there:
/// their scripts do not run), given by the host (FrogLight loads the bridge).
pub type Worlds = Rc<dyn Fn() -> Option<Box<dyn JsWorld>>>;

/// What runs the Froglet logic of an iframe's page (`<script type="application/froglet">`, froglet.rs): its world,
/// from the page's DOM and its site's folder (None: it does not run), given by the host only when the user granted
/// native Froglet logic (FrogLight's `froglet-native`): `froglet::frame_worlds`.
pub type FrogletWorlds = Rc<dyn Fn(&crate::scripts::Dom, &str) -> Option<Box<dyn JsWorld>>>;

/// An iframe's page's scripts, running in their world.
struct FrameScripts {
    world: Box<dyn JsWorld>,
    scripts: Scripts,
    /// The pointer's last move over its page that its scripts have not heard yet (a point of the window, GLFW's modifier
    /// bits): heard at their next turn (`Frame::pump`), or before the press, release or leave after it, as the page
    /// around hears its own moves once a frame (`Session::flush_move`).
    pending_move: Option<((f32, f32), i32)>,
    /// Where they last heard the pointer (a point of the window): where it left from.
    at: (f32, f32),
    /// They took the last key: the character it types is not for their page (`Session::swallow_char`).
    swallow_char: bool,
}

impl Drop for FrameScripts {
    /// (Its world goes first, which may ask something for its page: nothing answers any more.)
    fn drop(&mut self) {
        self.scripts.answers.gone();
    }
}

/// A frame's page compiled and in its view, its scripts not started yet (`View::run_started`): or not to be, of a page
/// without any, until the page around it reaches for its window (`View::open_frame`).
struct Starting {
    dom: crate::scripts::Dom,
    live: crate::live::LiveSite,
    size: (f64, f64),
    /// What its page shares a world by (`family::key_of`).
    key: Option<std::rc::Rc<str>>,
    froglet: bool,
}

impl FrameScripts {
    /// The pointer as its page's scripts hear it: as the page around hears its own (`session::script_input`), at a point
    /// of the window, on the node of its page under it. The DOM makes the events of it (over, out, enter, leave, the
    /// pointer events and their mouse ones, clicks, double clicks, the context menu, the pointer captured), with the
    /// button the DOM numbers and the modifiers held; over an iframe of its own page that shows a page of ours, that
    /// page's, it hears only that the pointer left it. True when the page cancelled it (a press: no focus, no selection).
    fn hear(&mut self, view: &mut View, input: Input) -> bool {
        if let Input::Move(at, _) | Input::Button(_, at, ..) | Input::Leave(at, _) = input {
            self.at = at;
        }
        crate::session::script_input(self.world.as_mut(), &mut self.scripts, view, input)
    }

    /// The pointer's last move heard, if they have not heard it yet.
    fn flush_move(&mut self, view: &mut View) {
        if let Some((at, mods)) = self.pending_move.take() {
            self.hear(view, Input::Move(at, mods));
        }
    }

    /// The pointer left their page (for the page around it, another frame, or out of the window).
    fn left(&mut self, view: &mut View, mods: i32) {
        self.flush_move(view);
        self.hear(view, Input::Leave(self.at, mods));
    }
}

/// A message waiting for an iframe's page: from the page around it, or from another of that page's iframes (`from`, its
/// serial); the origin of the page that sent it, a newline, the bridge's message.
pub(crate) struct Posted {
    pub from: Option<u64>,
    /// The target origin it was posted with, and the origin of the page that posted it: looked at again as it is given,
    /// for a frame's document that ended at another address than the one its iframe names (HTML's postMessage).
    pub target: String,
    pub origin: String,
    pub text: String,
}

/// A message between pages further apart than a page and its iframe, or two iframes of one page: from an iframe's iframe to
/// `top`, and what the top page answers it. The page it is at hands it on to the next one at its frames' turn: `up` pages
/// out yet, then in by the iframes of these serials. `back` is the same way to the page that sent it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Far {
    pub up: usize,
    pub down: Vec<u64>,
    pub back: (usize, Vec<u64>),
    /// As `Posted::target` and `Posted::origin`: looked at by the page it reaches.
    pub target: String,
    pub origin: String,
    pub text: String,
}

/// The messages for further pages that a view has (`Far`): for the page around it, for its iframes, for itself.
#[derive(Default)]
pub(crate) struct FarPosts {
    out: Vec<Far>,
    into: Vec<Far>,
    here: Vec<Far>,
}

/// One of a page's iframes as the others' pages find it (HTML's document-tree child navigables of `parent`): by its
/// place in the document or by its name. Its serial is its own while the page's nodes move.
pub(crate) struct Sibling {
    pub serial: u64,
    pub name: String,
    pub origin: String,
    /// The address its page is at, for a page of the same origin (`location.href`); empty until it runs, or without one.
    pub address: String,
}

/// How near the view a lazy iframe is loaded, on each side: Chromium 152's distance for a fast connection (a local site
/// loads as fast), in CSS pixels, by its own table (`lazyLoadingFrameMarginPx`: 2500 on 4G, 3500 on 3G, 6000 on 2G, 8000
/// slower or offline, 4000 on a link it knows nothing of, which is what its headless shell was seen to use).
pub const LAZY_DISTANCE: f32 = 2500.0;
/// How near a lazy image's picture is asked for, above and below, the same way (`lazyLoadingImageMarginPx`: 1250 on 4G,
/// 2500, 6000, 8000, and 3000 where the link is unknown), and half of it beside: seen at 3000 and 1500, and at 1250 and 625
/// once its setting says so.
pub const LAZY_PICTURE_DISTANCE: f32 = 1250.0;
pub const LAZY_PICTURE_BESIDE: f32 = LAZY_PICTURE_DISTANCE / 2.0;

/// Where a page's iframes find their pages: the site's folder and the page's (a srcdoc's addresses start there).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameSite {
    pub root: String,
    pub directory: String,
}

/// An iframe's page, once it was drawn or loaded.
pub(crate) struct Frame {
    pub iframe: Iframe,
    /// The frame number of the view it was last painted in.
    pub painted_in: u64,
    /// Whether its page was drawn at its last turn: one out of the view, of no size or without a box only runs its
    /// scripts, and nothing its view waits to draw is due (`frames_wake_at`).
    drawn: bool,
    pub started: bool,
    pub view: Option<Box<View>>,
    /// Why it shows nothing (its page could not be compiled or laid out).
    pub error: Option<String>,
    /// Its content box in the window, as last painted or loaded.
    pub content: Rect,
    /// Where it was last placed in the top page (its view's, given to a view made later too).
    pub place: Option<crate::view::FramePlace>,
    /// Whether its page's origin is opaque (its iframe's `Iframe::opaque`, a `sandbox` without `allow-same-origin`),
    /// taken when it is first seen and kept while it shows that page, as a browser keeps a frame's sandbox until it
    /// navigates; None when the record does not say (an older bundle): told nothing of the page around, as an opaque one.
    pub opaque: Option<bool>,
    /// The sandbox its page is in, taken with it.
    sandboxed: Sandboxed,
    scripts: Option<FrameScripts>,
    /// Its page's scripts to start, and a page of this one's origin that has none.
    starting: Option<Starting>,
    quiet: Option<Starting>,
    /// The empty page it shows is one a script wrote in (`family::Written`): its realm, and its mode.
    written: Option<(i32, u8)>,
    /// It may start, as the page's drawing found (a lazy one is near): at its next turn.
    due: bool,
    /// Its page's share of the MathML assembly glyphs of the page around (security audit R1): its key, given back
    /// when the frame goes.
    budget: Option<(std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, u64)>,
    /// Its document as the main process loaded it, an iframe of a page from the web (`electron::ask_frame`): the
    /// frame there, kept while it shows that page (compiled again for a new size, it is the same frame).
    web: Option<crate::electron::LoadedFrame>,
    /// That document asked for and not come yet: the page around is shown and runs without it, and the frame starts at
    /// the turn its answer wakes.
    coming: Option<crate::electron::ComingFrame>,
    /// Whether the main process was told its document is up (`electron::frame_loaded`).
    web_loaded: bool,
    /// Whether the page around it read that document too (`View::frame_document`).
    read: bool,
    /// Whether the page around it had its turn since its page has loaded (`Frame::loaded`).
    told_loaded: bool,
    /// The turn of the page around it loaded in (`View::turns`).
    loaded_at: u64,
    /// Where its page was asked to go since its last turn.
    sent: Option<Go>,
    /// The document it goes to, asked for: its own stays and runs until that one is there.
    next: Option<Next>,
    /// What it shows once it went elsewhere than its iframe's attributes say, as their record would be; and the origin of
    /// who sent it there, which an about:blank has.
    shown: Option<Iframe>,
    about: String,
    /// Its page's `window.name` as it left, its next one's too.
    name: Option<String>,
    /// The step of the history its next document is, until that starts (`goes::Joint::shows`).
    entering: Option<Go>,
    /// When its document sends it elsewhere by itself (`<meta http-equiv=refresh>`), and where.
    refresh: Option<(Instant, Go)>,
    /// The last document it was to have never loads (`never_loads`), or its address is one that none is asked at
    /// (`without_page`): it shows the one before.
    stays: bool,
    /// Whether its page was told that it has the focus (`View::tell_frames_focus`).
    has_focus: bool,
    /// Its place among the window's iframes with a page, from its first start on.
    counted: Option<Counted>,
}

/// What a window's page and all the iframes in it have in common.
#[derive(Clone, Default)]
pub(crate) struct Framed(Rc<InWindow>);

#[derive(Default)]
struct InWindow {
    /// How many iframes of it, those in their pages with them, have a page of their own.
    count: std::cell::Cell<usize>,
    /// Its pages that share a world.
    families: crate::family::Families,
    /// The iframes' scripts have a turn of their own, before the page is drawn (`View::frames_turn`): what they change of
    /// the page around them is not changed as it is drawn. (Not in a page without scripts, whose turn nobody gives.)
    apart: std::cell::Cell<bool>,
}

struct Counted(Framed);

impl Framed {
    /// One more, unless there are as many as Chromium has in a page (`kMaxNumberOfFrames`).
    fn one(&self) -> Option<Counted> {
        const MOST: usize = 1000;
        let now = self.0.count.get();
        (now < MOST).then(|| {
            self.0.count.set(now + 1);
            Counted(self.clone())
        })
    }

    pub(crate) fn families(&self) -> &crate::family::Families {
        &self.0.families
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        self.0.0.count.set(self.0.0.count.get() - 1);
    }
}

/// The document an iframe goes to, not shown yet.
struct Next {
    go: Go,
    record: Iframe,
    coming: Option<crate::electron::ComingFrame>,
    /// Its answer, when the page around it read that document first (`View::frame_document`).
    came: Option<Result<crate::electron::LoadedFrame, String>>,
}

impl Next {
    fn came(&self) -> bool {
        self.came.is_some() || self.coming.as_ref().is_none_or(crate::electron::ComingFrame::came)
    }
}

/// The document of an iframe the page around it read before the iframe's frame started, which takes it: an iframe of the
/// page's own origin, whose document its scripts reach. (Each asked for it, the page as any other file: a server saw two
/// requests of one iframe where Chromium makes one, and a page that counts or signs its visits was run on the second.)
pub(crate) struct Ahead {
    /// Its `src` as written, which both know it by: the page's world and the host each write its address their own way (a
    /// space in its query).
    source: String,
    name: String,
    /// None once taken.
    document: Option<Result<crate::electron::LoadedFrame, String>>,
}

impl Drop for Ahead {
    fn drop(&mut self) {
        // (No iframe came for it: gone before it started, or sent elsewhere.)
        if let Some(Ok(web)) = &self.document {
            crate::electron::frame_gone(web.frame.id);
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(view) = &self.view {
            view.forget_frames();
        }
        if let Some((budget, key)) = &self.budget {
            budget.release(*key);
        }
        // (Its WebFrameMain detached in the main process, as Chromium's when its iframe goes.)
        if let Some(web) = &self.web {
            crate::electron::frame_gone(web.frame.id);
        }
    }
}

impl Frame {
    pub(crate) fn new(iframe: Iframe, around: Sandboxed) -> Frame {
        let sandboxed = around.with(&iframe);
        let opaque = if sandboxed.opaque { Some(true) } else { opaque_of(&iframe) };
        Frame {
            iframe,
            painted_in: u64::MAX,
            drawn: false,
            started: false,
            view: None,
            error: None,
            content: Rect::default(),
            place: None,
            opaque,
            sandboxed,
            scripts: None,
            starting: None,
            quiet: None,
            written: None,
            due: false,
            budget: None,
            web: None,
            coming: None,
            web_loaded: false,
            read: false,
            told_loaded: false,
            loaded_at: 0,
            sent: None,
            next: None,
            shown: None,
            about: String::new(),
            name: None,
            entering: None,
            refresh: None,
            stays: false,
            has_focus: false,
            counted: None,
        }
    }

    /// What its page is, as its iframe's record or as where it went would have it.
    fn record(&self) -> &Iframe {
        self.shown.as_ref().unwrap_or(&self.iframe)
    }

    /// Whether it is on its way to another document.
    fn leaves(&self) -> bool {
        self.sent.is_some() || self.next.is_some()
    }

    /// Whether it is, by its page's own word as it was read: that page never loads. (One that goes back or forward in the
    /// history as it is read does, until the other document is there, as Chromium's.)
    fn leaves_unread(&self) -> bool {
        self.sent.as_ref().is_some_and(|go| !go.step) || self.next.as_ref().is_some_and(|n| !n.go.step)
    }

    /// Whether its page has loaded, its own iframes and pictures with it, or never will (its document refused).
    fn loaded(&self) -> bool {
        self.started
            && self.coming.is_none()
            && !self.leaves_unread()
            && match (&self.scripts, &self.view) {
                (Some(s), _) => !s.scripts.reads_page(),
                (None, Some(v)) => !v.awaits_pictures() && v.frames_loaded(),
                (None, None) => true,
            }
    }

    /// Whether its page is to be started now: never yet, or its document came since it was asked for.
    fn to_start(&self) -> bool {
        !self.started || self.coming.as_ref().is_some_and(crate::electron::ComingFrame::came)
    }

    /// Its scripts' animation frames on the beats of the screen the page around it is on.
    fn beat_as(&mut self, step: Option<std::time::Duration>) {
        if let Some(view) = self.view.as_mut() {
            view.frame_step = step;
        }
    }

    /// Its scripts' turn: the pointer's last move, the timers due by now, what they changed applied (the page compiled
    /// again when it must be).
    fn pump(&mut self) {
        let (width, height) = (self.content.w as f64, self.content.h as f64);
        if let (Some(s), Some(view)) = (self.scripts.as_mut(), self.view.as_mut()) {
            let asker = view.asker.clone();
            crate::electron::asked_by(&asker, || {
                s.flush_move(view);
                // Its element given another size by the page around it: its viewport (innerWidth, its media queries) and its
                // resize event, as the window's (reCAPTCHA's challenge, opened from 0 by 0, laid itself out for the old size).
                if s.scripts.viewport_size() != (width, height) {
                    s.scripts.viewport(s.world.as_mut(), view, width, height);
                }
                s.scripts.frame(s.world.as_mut(), view);
            });
        }
    }
}

/// Whether an iframe shows a page of ours (its srcdoc, a file of the site, the HTML of a `data:` src, or, in a page
/// from the web of an Electron app, a page of the web the main process loads: `web_address`), not the web view's.
pub fn is_native(iframe: &Iframe) -> bool {
    !iframe.webview
        && (iframe.srcdoc.is_some() || iframe.file.is_some() || data_kind(iframe).is_some() || web_address(iframe).is_some())
}

/// Whether an iframe shows the document of a `data:` URL (`src="data:text/html,…"`), when nothing else gives it a page
/// (no srcdoc, no file, no address): Some(true) for XHTML (`application/xhtml+xml`, read as XML), Some(false) for HTML,
/// None for anything else (an image, a text: Chromium shows those, here nothing yet). Only its media type is read.
pub fn data_kind(iframe: &Iframe) -> Option<bool> {
    if iframe.webview || iframe.srcdoc.is_some() || iframe.file.is_some() || iframe.url.is_some() {
        return None;
    }
    let source = data_url(iframe.source.as_deref()?)?;
    let header = &source[5..source.find(',')?];
    let mime = header.split(';').next().unwrap_or("").trim().to_ascii_lowercase();
    match mime.as_str() {
        "text/html" => Some(false),
        "application/xhtml+xml" => Some(true),
        _ => None,
    }
}

/// A `data:` src without its fragment, which the URL parser sets aside before the data is read (a `#` in the page's
/// text is written `%23`, as in Chromium).
fn data_url(source: &str) -> Option<&str> {
    source.get(..5).filter(|s| s.eq_ignore_ascii_case("data:"))?;
    Some(source.split('#').next().unwrap_or(source))
}

/// The text of a `data:` iframe's document (`data_kind`): its data decoded (base64, or percent-encoded), then read as
/// text (a BOM's encoding, else UTF-8).
fn data_document(iframe: &Iframe) -> Option<String> {
    let bytes = lilyframe_compiler::site::read_image(data_url(iframe.source.as_deref()?)?)?;
    Some(lilyframe_compiler::site::decode_text(&bytes))
}

/// Whether an iframe's page has an opaque origin: a `data:` URL's document always (HTML §7.1.1: it is given a new
/// opaque origin, never its embedder's), else as its record says (`Iframe::opaque`).
fn opaque_of(iframe: &Iframe) -> Option<bool> {
    if data_kind(iframe).is_some() { Some(true) } else { iframe.opaque }
}

/// The address of the web an iframe of a page from the web shows (`electron::network_page`), which the main process
/// loads as a frame of its own (`electron::ask_frame`), as Chromium's network service loads a subframe's document:
/// its `src` when that is an address of the web (another origin's page, Turnstile's challenge frame), or the address
/// the site's file it names stands for (a path of the page's origin, kept in the spool that mirrors it). None for a
/// srcdoc, a web view's, and in any other page.
pub fn web_address(iframe: &Iframe) -> Option<String> {
    if iframe.webview || iframe.srcdoc.is_some() || !crate::electron::network_page() {
        return None;
    }
    let web = |a: &str| a.split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    if let Some(url) = iframe.url.as_deref().filter(|u| web(u)) {
        return Some(url.to_owned());
    }
    let file = iframe.file.as_deref()?;
    let address = lilyframe_compiler::site::scheme_site_address(&lilyframe_compiler::site::full_path(file)).filter(|a| web(a))?;
    let rest = iframe.source.as_deref().and_then(|s| s.find(['?', '#']).map(|i| &s[i..])).unwrap_or("");
    Some(format!("{address}{rest}"))
}

/// Two IFRAME records showing the same page (a page compiled again keeps the frame, its scroll and state): what it
/// shows (its src, its srcdoc) and what shows it (the platform's web view or LilyFrame) unchanged. Chromium navigates
/// a frame only for those: a `name`, `scrolling` or `sandbox` set on an iframe in the document changes the frame in
/// place (`give_frames`). (The C# `LilyIframe.SamePage` also compares those three.)
fn same_page(a: &Iframe, b: &Iframe) -> bool {
    a.source == b.source && a.file == b.file && a.url == b.url && a.srcdoc == b.srcdoc && a.webview == b.webview
}

/// Whether an iframe's record is one of this `src`.
fn says(iframe: &Iframe, source: &str) -> bool {
    iframe.source.as_deref().unwrap_or("").trim() == source.trim()
}

/// What made an iframe show another page (`same_page` false), in words, without its addresses: its srcdoc, its web
/// view, or which part of its src (its fragment alone, its query, the address before them).
fn navigation(was: &Iframe, now: &Iframe) -> &'static str {
    if was.srcdoc != now.srcdoc {
        return "its srcdoc changed";
    }
    if was.webview != now.webview {
        return "it is shown by another view";
    }
    if was.source == now.source {
        return "what its src names changed";
    }
    let parts = |s: &Option<String>| {
        let s = s.as_deref().unwrap_or("");
        let (rest, fragment) = s.split_once('#').map_or((s, None), |(r, f)| (r, Some(f.to_string())));
        let (address, query) = rest.split_once('?').map_or((rest, None), |(a, q)| (a, Some(q.to_string())));
        (address.to_string(), query, fragment)
    };
    match (parts(&was.source), parts(&now.source)) {
        ((a, q, _), (b, r, _)) if a == b && q == r => "its src's fragment changed",
        ((a, _, _), (b, _, _)) if a == b => "its src's query changed",
        _ => "its src changed",
    }
}

/// What an iframe shows that was sent to `url`, as the record of one with that address would be. `site`: the folder whose
/// files it may name (`file:`, an app's own scheme), None when its sender may name none.
fn sent_to(iframe: &Iframe, url: &str, site: Option<&FrameSite>) -> Iframe {
    let web = url.split_once(':').is_some_and(|(s, _)| s.eq_ignore_ascii_case("http") || s.eq_ignore_ascii_case("https"));
    let named = !web && !is_blank(url) && data_url(url).is_none();
    let file = site.filter(|_| named).and_then(|s| lilyframe_compiler::site::frame_page(&s.root, &s.directory, url).0);
    Iframe { source: Some(url.to_owned()), url: web.then(|| url.to_owned()), srcdoc: None, file, lazy: false, referrer_policy: 0, ..iframe.clone() }
}

/// Whether a page of `origin` may send an iframe to `url` when it is a file of this disk or an app's own scheme's: never one
/// of the web (Chromium's "Not allowed to load local resource"), and a file only one that is a file itself.
fn may_name(origin: &str, url: &str) -> bool {
    let file = url.get(..5).is_some_and(|s| s.eq_ignore_ascii_case("file:"));
    !crate::electron::network_page() && !crate::electron::web_address(origin) && (!file || origin == "null")
}

/// What the main process answers for a document that leaves its iframe as it is: no content, a file to keep, or a navigation
/// the application kept from starting.
const NOTHING_TO_SHOW: &str = "ERR_ABORTED";
/// How the main process ends the error of a document that began to come and was cut before its end.
const CUT_SHORT: &str = ", cut short";
const ITSELF: &str = "its page is in itself twice already";

/// Whether an iframe's element has no `load` for a document that failed with `error`: there is nothing to show, or it was
/// cut in its middle. (Any other failure's is that of the browser's own page of what went wrong.)
fn never_loads(error: &str) -> bool {
    error.starts_with(NOTHING_TO_SHOW) || error.ends_with(CUT_SHORT)
}

/// What a page at `href` is told from another by, for a page that holds itself: its address without its fragment. None for
/// one that may hold others of the same address (`about:srcdoc`).
pub(crate) fn shown_at(href: &str) -> Option<Rc<str>> {
    let address = href.split('#').next().unwrap_or(href);
    let about = address.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("about:"));
    (!about && !address.is_empty()).then(|| address.into())
}

/// An iframe whose address gives it no page of ours: whether it has a `load` all the same. A scheme that no document is asked
/// by (`mailto:`, an app's own that nothing here serves, `file:` from a page of the web) has none in Chromium, whose iframe
/// stays as it is; the others (`data:` of a picture, `blob:`, `http://` alone) have one. None: its scheme is not said, or it is
/// the platform's web view that shows it.
fn without_page(iframe: &Iframe, web_ours: bool) -> Option<bool> {
    if iframe.webview || iframe.srcdoc.is_some() || is_native(iframe) {
        return None;
    }
    let (scheme, _) = iframe.source.as_deref()?.trim_start().split_once(':')?;
    if !scheme.starts_with(|c: char| c.is_ascii_alphabetic()) || !scheme.chars().all(|c| c.is_ascii_alphanumeric() || "+-.".contains(c)) {
        return None;
    }
    match scheme.to_ascii_lowercase().as_str() {
        "http" | "https" => web_ours.then_some(true),
        "about" | "blob" | "data" | "filesystem" | "javascript" | "ws" | "wss" => Some(true),
        _ => Some(false),
    }
}

/// Whether an address is about:blank's, its query and its fragment left out.
fn is_blank(url: &str) -> bool {
    url.split(['?', '#']).next().is_some_and(|u| u.eq_ignore_ascii_case("about:blank"))
}

fn is_script(url: &str) -> bool {
    url.trim_start().get(..11).is_some_and(|s| s.eq_ignore_ascii_case("javascript:"))
}

/// What came of a page's asking another to go elsewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Asked {
    Goes,
    Nobody,
    Refused,
}

impl View {
    /// This view, on the way to the scripts of one of its iframes' pages, which may ask something of this page (one world for
    /// both): where it is now. Told in the function that calls them, whose borrow of the view is the one in force.
    fn here(&mut self) {
        let view = self as *mut View;
        if let Some(answers) = self.framed.families().answers(self.serial()) {
            answers.seen_at(view);
        }
    }

    /// What this view's page, at `href` in the site's folder `root`, shares a world by (`family::key_of`).
    pub(crate) fn family_key(&self, href: &str, root: Option<&str>) -> Option<Rc<str>> {
        let around = self.outer.first().map_or(0, |o| o.0);
        let around = self.siblings.as_ref().and_then(|_| self.framed.families().answers(around)).and_then(|a| a.place.as_ref().map(|(k, _)| k.clone()));
        // (An `about:` page of its page's origin alone.)
        let around = around.filter(|_| self.parent_origin.as_deref() == Some(self.origin.as_str()));
        crate::family::key_of(&self.origin, href, root, around.as_deref())
    }

    /// The world's key and number of this view's page, once its scripts started.
    fn place(&self) -> Option<(Rc<str>, i32)> {
        self.framed.families().answers(self.serial())?.place.clone()
    }

    /// The number of the page of iframe `serial` in this page's world, when it lives there.
    pub(crate) fn number_of(&self, serial: u64) -> Option<i32> {
        let (key, _) = self.place()?;
        Some(self.framed.families().number(serial, &key)).filter(|&n| n >= 0)
    }

    /// `__lily_load`'s words on the answer an iframe's page came in, and on the pages of this one's origin: whether its iframes' live in its world, which of the pages
    /// around it do (their numbers, the nearest first), its iframe's element there.
    pub(crate) fn family_fields(&self, frame: bool) -> String {
        let families = self.framed.families();
        let status = if frame { families.shown(self.serial()).status } else { 0 };
        let mut out = if status > 0 { format!(",\"status\":{status}") } else { String::new() };
        let Some((key, _)) = self.place() else { return out };
        out.push_str(",\"family\":true");
        if frame {
            let around: Vec<String> = self.outer.iter().map(|o| o.0).chain([0]).map(|serial| families.number(serial, &key).to_string()).collect();
            out.push_str(&format!(",\"pages\":[{}]", around.join(",")));
            let shown = families.shown(self.serial());
            if let Some(element) = shown.element {
                out.push_str(&format!(",\"element\":{element}"));
            }
            if let Some((_, number)) = self.place() {
                out.push_str(&format!(",\"number\":{number}"));
            }
            if shown.scriptless {
                out.push_str(",\"scriptless\":true");
            }
        }
        out
    }

    /// The iframe of this serial's node now: this page may have been compiled again since, by a script of the iframe's.
    fn node_of(&self, serial: u64) -> Option<usize> {
        self.frame_serials.iter().find(|(_, s)| **s == serial).map(|(n, _)| *n)
    }

    /// `node_of`, of an iframe that was at node `n`.
    fn still_at(&self, n: usize, serial: u64) -> Option<usize> {
        if self.frame_serials.get(&n) == Some(&serial) { Some(n) } else { self.node_of(serial) }
    }

    /// Frame `f`, out of this page's iframes while its scripts ran, put back where its iframe is now: gone with it, sent
    /// elsewhere when they changed what it names, as if it had been there all along (`give_frames`).
    fn put_back(&mut self, serial: u64, f: Frame) {
        match self.node_of(serial) {
            Some(n) if self.page.nodes.get(n).is_some_and(|x| x.iframe.is_some()) => self.give_frames(HashMap::from([(n, f)]), &Some),
            _ => self.retired_frames.push(f),
        }
    }

    /// The page's scripts are to start (after its first frame): its iframes' start after them, as a browser reads the page
    /// first, and have their turns with them (`frames_turn`). Told before the page is first drawn.
    pub fn frames_follow_scripts(&self) {
        self.framed.0.apart.set(true);
    }

    /// The turn of the page's iframes, those in them with them: where they are to go, their pages started, their messages,
    /// their scripts. After this page's own turn, before anything is drawn: a script of an iframe's may change this page. What
    /// they ask for, the documents of those started, this page asks for, whoever gives it the turn: asked for as the window's
    /// page, a document was shown in another site's that forbids it, with its cookies that stay on its own site.
    pub(crate) fn frames_turn(&mut self) {
        let asker = self.asker.clone();
        crate::electron::asked_by(&asker, || self.each_frames_turn());
    }

    fn each_frames_turn(&mut self) {
        // (In a window whose page has no scripts, nobody gives it a turn: its iframes have theirs as they are drawn.)
        if self.serial() == 0 {
            self.framed.0.apart.set(true);
        } else if !self.framed.0.apart.get() {
            return;
        }
        self.show_written_frames();
        if self.iframes.is_empty() {
            return;
        }
        self.list_frames();
        let mut nodes: Vec<(usize, u64)> = self.iframes.keys().filter_map(|n| Some((*n, *self.frame_serials.get(n)?))).collect();
        nodes.sort_unstable();
        for (n, serial) in nodes {
            let Some(mut f) = self.still_at(n, serial).and_then(|n| self.iframes.remove(&n)) else { continue };
            self.frame_turn(serial, &mut f);
            self.put_back(serial, f);
        }
    }

    /// The iframes with an empty page that a script put something in (`frame.blank`) show it from now on.
    fn show_written_frames(&mut self) {
        let around = self.serial();
        for w in self.framed.families().take_written(around) {
            let node = self.framed.families().answers(around).and_then(|a| a.data.borrow().node_of(w.element));
            let record = node.and_then(|n| self.page.nodes.get(n)).and_then(|x| x.iframe.as_deref()).cloned();
            let (Some(n), Some(own)) = (node, record) else {
                // (Its iframe is on its way into the view; or it was taken out since.)
                if w.waited < 8 {
                    self.framed.families().write(crate::family::Written { waited: w.waited + 1, ..w });
                    self.wake_now();
                }
                continue;
            };
            let mut f = Frame::new(own.clone(), self.sandboxed);
            f.shown = Some(sent_to(&own, "about:blank", None));
            f.about = self.origin.clone();
            f.written = Some((w.realm, w.mode));
            if let Some(before) = self.iframes.insert(n, f) {
                self.retired_frames.push(before);
            }
            self.iframe_nodes = None;
            self.wake_now();
        }
    }

    /// Iframe `n`, whose empty page a script wrote in, shown at once: within that script's call, which asks where something in
    /// it is.
    pub(crate) fn show_frame_now(&mut self, n: usize) {
        self.show_written_frames();
        self.list_frames();
        let Some(mut f) = self.iframes.remove(&n) else { return };
        if !f.started && f.written.is_some() {
            f.content = self.content_of(n, self.pixel_ratio);
            self.start_or_wait(n, &mut f);
        }
        self.iframes.insert(n, f);
    }

    /// The content box of iframe `n` in the window, as the page is laid out: of no size, at the page's corner, for one
    /// without a box.
    fn content_of(&self, n: usize, scale: f32) -> Rect {
        let Some(b) = self.doc.box_of(n) else { return Rect::new(self.bounds.x, self.bounds.y, 0.0, 0.0) };
        let (w, h) = (b.width.max(0.0) as f32, b.height.max(0.0) as f32);
        let border = Rect::new(self.bounds.x + b.x as f32, self.bounds.y + b.y as f32 + self.shift(Some(n)), w, h);
        let c = snap(self.content_box_in(border, n, (1.0, 1.0)), scale);
        Rect::new(c.x, c.y, c.w.max(0.0), c.h.max(0.0))
    }

    fn frame_turn(&mut self, serial: u64, f: &mut Frame) {
        // (Each step may run its scripts, which may take the iframe out.)
        let Some(n) = self.node_of(serial) else { return };
        self.go_on(n, f);
        let Some(n) = self.still_at(n, serial) else { return };
        if f.due && f.to_start() {
            self.start_or_wait(n, f);
        }
        let Some(n) = self.still_at(n, serial) else { return };
        self.exchange_messages(n, f);
        self.frame_events(f);
        f.beat_as(self.frame_step);
        self.here();
        f.pump();
        if f.scripts.is_none()
            && let Some(view) = f.view.as_mut()
        {
            view.frames_turn();
        }
        let Some(n) = self.still_at(n, serial) else { return };
        self.exchange_messages(n, f);
        self.tell_loaded(f);
    }

    /// Its CSS animations' and transitions' events of the last frame, to its scripts (dropped without any), and this page's
    /// clock.
    fn frame_events(&mut self, f: &mut Frame) {
        self.here();
        if let Some(view) = f.view.as_mut() {
            let events = view.take_css_events();
            if let Some(s) = f.scripts.as_mut() {
                s.scripts.css_events(s.world.as_mut(), view, &events);
            }
        }
        if let Some(view) = f.view.as_mut() {
            (view.motion_clock, view.motion_virtual_clock) = (Some(self.motion_now()), self.motion_virtual_clock);
        }
    }

    /// The scripts of a page just compiled in frame `f` started, in the world of the pages of its origin when there is one,
    /// else in one of its own. A page of that origin without scripts waits to be reached for (`open_frame`).
    fn run_started(&mut self, n: usize, f: &mut Frame) {
        let Some(starting) = f.starting.take() else { return };
        let families = self.framed.families();
        let shares = starting.key.as_deref().is_some_and(|key| n != usize::MAX && families.has(key));
        if let Some((realm, _)) = f.written {
            if let Some(world) = starting.key.as_deref().and_then(|key| families.page(key, realm)) {
                self.start_scripts(n, f, starting, world, false);
            }
            return;
        }
        let runs = f.iframe.scripts && !f.sandboxed.scriptless;
        let world = if !runs {
            None
        } else if starting.froglet {
            // (None for a page of an opaque origin, a `sandbox`'s or a data: URL's: what a site shows apart from itself does
            // not name the site's libraries, native code, and have them run on a document of its own.)
            let own = f.web.is_none() && !is_opaque(f.opaque) && !f.sandboxed.opaque;
            self.froglet_worlds.as_ref().filter(|_| own).and_then(|make| make(&starting.dom, starting.live.root()))
        } else if starting.dom.has_scripts() {
            let page = starting.key.as_deref().filter(|_| shares).and_then(|key| families.page(key, 0));
            page.or_else(|| self.worlds.as_ref().and_then(|make| make()))
        } else {
            None
        };
        match world {
            Some(world) => self.start_scripts(n, f, starting, world, false),
            // (Only the page around it would reach for it: one of its origin. One with iframes at once: they are to find it
            // around them.)
            None if shares && !starting.froglet && self.place().is_some_and(|(key, _)| starting.key == Some(key)) => {
                let holds = starting.dom.document.contains(r#""t":"iframe""#);
                match starting.key.as_deref().filter(|_| holds).and_then(|key| self.framed.families().page(key, 0)) {
                    Some(world) => self.start_scripts(n, f, starting, world, !runs),
                    None => f.quiet = Some(starting),
                }
            }
            None => {}
        }
        // (Its document up and its scripts run: Electron's did-frame-finish-load, once for the document.)
        if let Some(web) = f.web.as_ref().filter(|_| !f.web_loaded) {
            crate::electron::frame_loaded(web.frame.id);
            f.web_loaded = true;
        }
    }

    fn start_scripts(&mut self, n: usize, f: &mut Frame, starting: Starting, mut world: Box<dyn JsWorld>, scriptless: bool) {
        let Starting { dom, live, size, .. } = starting;
        let serial = self.frame_serials.get(&n).copied();
        let element = self.framed.families().answers(self.serial()).and_then(|a| a.data.borrow().element_of(n));
        if let Some(serial) = serial {
            self.framed.families().show(serial, crate::family::Shown { element, scriptless, written: f.written.take().is_some(), status: f.web.as_ref().map_or(0, |w| w.status) });
        }
        self.here();
        let Some(view) = f.view.as_mut() else { return };
        // (Its size known before it is first drawn: its first script asks where something is.)
        view.prepare_viewport(size.0, size.1);
        (view.bounds.x, view.bounds.y) = (f.content.x, f.content.y);
        let name = f.name.clone().or_else(|| f.iframe.name.clone()).unwrap_or_default();
        let asker = view.asker.clone();
        let scripts = crate::electron::asked_by(&asker, || match &f.web {
            // (Its world asks the main process for its files, fetches and cookies as its frame's.)
            Some(web) => Scripts::start_web_frame(world.as_mut(), view, &dom, size, Some(live), &name, web.frame.clone()),
            None => Scripts::start_named(world.as_mut(), view, &dom, &[], size, Some(live), &name),
        });
        f.scripts = Some(FrameScripts { world, scripts, pending_move: None, at: (0.0, 0.0), swallow_char: false });
    }

    /// The page around reaches for the window or the document of iframe `n`, whose page has no script or may run none: it
    /// gets a window in this page's world, which runs nothing of the page's. (Within a call of this page's script.)
    pub(crate) fn open_frame(&mut self, n: usize) {
        let Some(mut f) = self.iframes.remove(&n) else { return };
        if let Some(quiet) = f.quiet.take()
            && let Some(world) = quiet.key.as_deref().and_then(|key| self.framed.families().page(key, 0))
        {
            // (One that has none may be given some, or hold a `javascript:` link: only what its sandbox says is said of it.)
            let scriptless = !f.iframe.scripts || f.sandboxed.scriptless;
            self.start_scripts(n, &mut f, quiet, world, scriptless);
        }
        self.iframes.insert(n, f);
    }

    /// Whether node `n` is an iframe showing a page of ours: its attributes say so, or it was sent to one.
    pub(crate) fn native_frame(&self, n: usize) -> bool {
        self.page.nodes[n].iframe.as_deref().is_some_and(is_native) || self.iframes.get(&n).is_some_and(|f| f.shown.is_some() || f.leaves())
    }

    /// This page's serial in the history it shares (`goes::Joint`): 0 for the window's.
    pub(crate) fn serial(&self) -> u64 {
        self.siblings.as_ref().map_or(0, |s| s.0)
    }

    /// This page asks another, or itself, to go elsewhere: the one `up` pages out, then in by the iframes `down`. It goes at
    /// its frame's turn, never inside this call. `ever`: the user touched this page once (its sticky activation).
    pub(crate) fn ask_to_go(&mut self, up: usize, down: Vec<u64>, go: Go, ever: bool) -> Asked {
        const MAX_WAITING: usize = 64;
        self.list_frames();
        if up > self.ancestors.len() || down.len() > 64 || self.goes.len() >= MAX_WAITING {
            return Asked::Nobody;
        }
        let around: Vec<&str> = self.ancestors.iter().skip(up.saturating_sub(1)).map(String::as_str).collect();
        let list = match up {
            0 => None,
            1 => self.siblings.as_ref(),
            _ => self.outer.get(up - 2),
        };
        let (whom, mut origins) = match (up, down.first()) {
            (0, None) => (Whom::Within, vec![]),
            (0, Some(first)) if self.frame_serials.values().any(|s| s == first) => (Whom::Within, vec![]),
            (0, Some(_)) => return Asked::Nobody,
            (_, None) => (if up == self.ancestors.len() { Whom::Top } else { Whom::Other }, vec![]),
            (_, Some(first)) => match list.and_then(|(_, l)| l.borrow().iter().find(|s| s.serial == *first).map(|s| serialized(&s.origin).to_owned())) {
                Some(origin) => (Whom::Other, if down.len() == 1 { vec![origin] } else { vec![] }),
                None => return Asked::Nobody,
            },
        };
        origins.extend(around.iter().map(|o| (*o).to_owned()));
        let origins: Vec<&str> = origins.iter().map(String::as_str).collect();
        let by = Asks { origin: &self.origin, sandboxed: self.sandboxed, gesture: go.user, ever };
        // (A script runs in the page it is for: one of this page's origin alone.)
        if is_script(&go.url) && !matches!(whom, Whom::Within) && !origins.first().is_some_and(|o| crate::goes::same(o, by.origin)) {
            return Asked::Refused;
        }
        if !may_go(&by, whom, &origins, &origin_of(&go.url)) {
            return Asked::Refused;
        }
        // (Asked twice in a turn, a page goes where it was asked last.)
        self.goes.retain(|r| r.up != up || r.down != down);
        self.goes.push(Routed { up, down, go });
        self.wake_now();
        Asked::Goes
    }

    /// Iframe `n`, of no page of ours yet (it has no address): one that can be sent somewhere, its serial with it.
    pub(crate) fn seat_blank_frame(&mut self, n: usize) -> Option<u64> {
        self.list_frames();
        let serial = self.frame_serials.get(&n).copied()?;
        if self.native_frame(n) {
            return Some(serial);
        }
        let iframe = self.page.nodes.get(n)?.iframe.as_deref().filter(|i| i.url.is_none())?;
        let mut f = Frame::new(iframe.clone(), self.sandboxed);
        (f.started, f.shown) = (true, Some(iframe.clone()));
        self.iframes.insert(n, f);
        self.iframe_nodes = None;
        Some(serial)
    }

    /// The address of iframe `n`'s page when it is of this page's origin.
    pub(crate) fn frame_address(&self, n: usize) -> Option<String> {
        let f = self.iframes.get(&n)?;
        // (Or of the world its pages share: the files of one site.)
        let shares = || f.quiet.is_some() || self.frame_serials.get(&n).is_some_and(|&s| self.number_of(s).is_some());
        f.view.as_ref().filter(|v| !v.origin.is_empty() && v.origin == self.origin && (v.origin != "null" || shares()))?;
        Some(match (&f.web, &f.shown) {
            (Some(web), _) => web.frame.url.clone(),
            (None, Some(shown)) if shown.srcdoc.is_none() => shown.source.clone().unwrap_or_else(|| "about:blank".into()),
            _ => "about:srcdoc".into(),
        })
    }

    /// The pages asked to go elsewhere (`Routed`) by iframe `n`'s page or one within it, and by this one or those around it
    /// for them: handed on, and frame `n`'s own kept for its turn. The last one asked is where it goes.
    fn exchange_goes(&mut self, n: usize, f: &mut Frame) {
        let asked = f.view.as_mut().map(|v| std::mem::take(&mut v.goes)).unwrap_or_default();
        if asked.is_empty() && self.goes.is_empty() && self.joint.borrow().moves.is_empty() {
            return;
        }
        self.list_frames();
        let Some(&serial) = self.frame_serials.get(&n) else { return };
        // (A page that has loaded since the last turn, and is to go: the page around hears of it first, `go_on`.)
        for mut r in asked {
            if r.up > 0 {
                r.up -= 1;
                self.hand_on(r);
            } else if r.down.is_empty() {
                if !r.go.unread {
                    self.tell_loaded(f);
                }
                f.sent = Some(r.go);
            } else if let Some(view) = f.view.as_mut() {
                view.goes.push(r);
            }
        }
        let (into, others) = std::mem::take(&mut self.goes).into_iter().partition(|r| r.up == 0 && r.down.first() == Some(&serial));
        self.goes = others;
        let into: Vec<Routed> = into;
        for mut r in into {
            r.down.remove(0);
            if r.down.is_empty() {
                self.tell_loaded(f);
                f.sent = Some(r.go);
            } else if let Some(view) = f.view.as_mut() {
                view.goes.push(r);
                self.wake_now();
            }
        }
        let steps = self.joint.borrow_mut().take(serial, false);
        for step in steps {
            if let Move::To(go) = step {
                self.tell_loaded(f);
                f.sent = Some(go);
            }
        }
    }

    fn hand_on(&mut self, r: Routed) {
        if !self.nested && r.up == 0 && r.down.is_empty() {
            if is_script(&r.go.url) {
                eprintln!("a javascript: address for the window's page is not run from an iframe");
                return;
            }
            // (The window's page: the main process loads its next one, as when it asks itself.)
            if !crate::electron::navigate_top(&r.go) {
                eprintln!("an iframe asked its window to go elsewhere: no main process to do it");
            }
            return;
        }
        // (For an iframe of this page that shows none yet: it has a turn of its own from now on.)
        let empty = r.down.first().filter(|_| r.up == 0).and_then(|to| self.frame_serials.iter().find(|(_, s)| *s == to)).map(|(n, _)| *n);
        self.goes.push(r);
        if let Some(n) = empty {
            self.seat_blank_frame(n);
        }
        self.wake_now();
    }

    /// Frame `n`'s turn to go where it was asked to: its next document asked for, its own shown and running until that one
    /// is there; then shown in its place.
    fn go_on(&mut self, n: usize, f: &mut Frame) {
        // (Not before the page around it has heard that it loaded: each of its documents has its `load`. On a busy machine the
        // next one was there first, and a `load` was lost, two of 84 cases of test/fixtures/frame-goes.)
        if self.scripted && f.told_loaded && self.turns <= f.loaded_at {
            if f.leaves() {
                self.wake_now();
            }
            return;
        }
        if f.refresh.as_ref().is_some_and(|(at, _)| *at <= Instant::now())
            && let Some((_, go)) = f.refresh.take()
            && !f.leaves()
        {
            f.sent = Some(go);
        }
        if let Some(go) = f.sent.take() {
            self.send_frame(n, f, go);
        }
        if f.next.as_ref().is_some_and(Next::came)
            && let Some(Next { go, record, coming, came }) = f.next.take()
        {
            let answer = came.or_else(|| coming.and_then(|mut c| c.take()));
            self.show_next(n, f, go, record, answer);
        }
    }

    fn send_frame(&mut self, n: usize, f: &mut Frame, go: Go) {
        self.here();
        // A javascript: address runs in the page it has, of the same origin alone: it goes nowhere.
        if is_script(&go.url) {
            if let (Some(s), Some(view)) = (f.scripts.as_mut(), f.view.as_mut())
                && !view.origin.is_empty()
                && view.origin != "null"
                && view.origin == go.origin
            {
                let asker = view.asker.clone();
                crate::electron::asked_by(&asker, || s.scripts.run_script_address(s.world.as_mut(), view, &go.url));
            }
            return;
        }
        if go.reload && self.frame_serials.get(&n).is_some_and(|&s| self.joint.borrow().posted(s)) {
            eprintln!("an iframe's page that came by a form is not loaded again: its form would be sent once more");
            return;
        }
        // (Chromium shows none of an address over 2 MB, a `data:` one's text too: an empty page, whose steps would each hold it.)
        let go = if go.url.len() > crate::goes::MOST_ADDRESS {
            Go { url: "about:blank#blocked".into(), reload: false, post: None, ..go }
        } else {
            go
        };
        // (Where it was going before this, if it was: not any more.)
        (f.next, f.coming, f.stays) = (None, None, false);
        let Some(own) = self.page.nodes.get(n).and_then(|x| x.iframe.as_deref()).cloned() else { return };
        let web = go.url.get(..4).is_some_and(|s| s.eq_ignore_ascii_case("http"));
        // (Loaded again, its page is who asks, whoever said so.)
        let mut go = go;
        if let Some(view) = f.view.as_ref().filter(|_| go.reload) {
            (go.asker, go.origin) = (view.asker.clone(), view.origin.clone());
            go.policy = crate::electron::asked_by(&go.asker, || crate::electron::page_word(None)).to_owned();
        }
        let record = match (go.record, go.reload && !web) {
            (_, true) => f.record().clone(),
            (true, _) => own.clone(),
            _ => sent_to(&own, &go.url, self.frame_site.as_ref().filter(|_| may_name(&go.origin, &go.url))),
        };
        if !is_native(&record) && !is_blank(&go.url) {
            let scheme = go.url.split(':').next().unwrap_or("").get(..20).unwrap_or("");
            eprintln!("an iframe is not sent to an address of this kind: {scheme}:");
            return;
        }
        if !go.own
            && let (Some(s), Some(view)) = (f.scripts.as_mut(), f.view.as_mut())
        {
            let asker = view.asker.clone();
            crate::electron::asked_by(&asker, || s.scripts.asked_to_go(s.world.as_mut(), view, true));
        }
        let Some(address) = web_address(&record) else { return self.show_next(n, f, go, record, None) };
        // (Back to what a form brought: not sent again, a browser's page of what went wrong in its place.)
        if go.step && go.posted {
            return self.show_next(n, f, go, record, Some(Err("ERR_CACHE_MISS (-400)".into())));
        }
        if self.holds_itself(&address) {
            f.stays = true;
            self.wake_now();
            return;
        }
        let opaque = self.sandboxed.with(&own).opaque;
        let ahead = if go.record && !opaque { self.take_ahead(&record) } else { None };
        let into = f.web.as_ref().map_or(0, |w| w.frame.id);
        let (coming, came) = match ahead {
            Some(answer) => (None, Some(answer)),
            None => match crate::electron::send_frame(&address, own.name.as_deref().unwrap_or(""), opaque, record.referrer_policy, into, &go) {
                Ok(coming) => (Some(coming), None),
                Err(e) => (None, Some(Err(e))),
            },
        };
        f.read = came.is_some();
        f.next = Some(Next { go, record, coming, came });
    }

    /// Frame `n`'s next document is there (`answer`; None for one that is asked of nobody): its page has its last events and
    /// is gone with its world, that document starts in its place, and the page around is told. An answer with nothing to
    /// show (no content, a file to keep) leaves its page where it is.
    fn show_next(&mut self, n: usize, f: &mut Frame, go: Go, record: Iframe, answer: Option<Result<crate::electron::LoadedFrame, String>>) {
        if let Some(Err(e)) = &answer
            && e.starts_with(NOTHING_TO_SHOW)
        {
            f.stays = true;
            self.wake_now();
            return;
        }
        self.here();
        if let (Some(s), Some(view)) = (f.scripts.as_mut(), f.view.as_mut()) {
            let asker = view.asker.clone();
            f.name = crate::electron::asked_by(&asker, || {
                let name = s.scripts.window_name(s.world.as_mut(), view);
                s.scripts.page_left(s.world.as_mut(), view, Instant::now() + crate::electron::LAST_EVENTS);
                Some(name)
            });
        }
        if let Some(view) = &f.view {
            view.forget_frames();
        }
        (f.scripts, f.starting, f.quiet) = (None, None, None);
        (f.view, f.refresh) = (None, None);
        if let Some(web) = f.web.take() {
            crate::electron::frame_gone(web.frame.id);
        }
        // (Its sandbox is the one its iframe has now: HTML takes the flags when it navigates.)
        if let Some(own) = self.page.nodes.get(n).and_then(|x| x.iframe.as_deref()) {
            f.iframe = own.clone();
        }
        f.sandboxed = self.sandboxed.with(&f.iframe);
        f.opaque = if f.sandboxed.opaque { Some(true) } else { opaque_of(&record) };
        f.about = go.origin.clone();
        f.shown = (!go.record).then_some(record);
        (f.web_loaded, f.told_loaded, f.error) = (false, false, None);
        f.read &= matches!(answer, Some(Ok(_)));
        let written = go.record && !go.step;
        f.entering = Some(go);
        match answer {
            Some(Err(e)) => {
                // (The browser's own page of what went wrong: of no origin, reached by nobody.)
                f.stays = never_loads(&e);
                (f.started, f.opaque, f.error) = (true, Some(true), Some(e));
                self.enter_history(n, f);
            }
            answer => {
                f.web = answer.and_then(Result::ok);
                self.start_or_wait(n, f);
            }
        }
        // (What its page's own scripts wrote on its iframe, they know.)
        if !written {
            self.frames_went.push(n);
        }
        self.frames_listed = false;
        self.wake_now();
    }

    /// Frame `n`'s document is in the history from now on (before its first script, which may read it).
    fn enter_history(&self, n: usize, f: &mut Frame) {
        let Some(&serial) = self.frame_serials.get(&n) else { return };
        let address = f.web.as_ref().map(|w| w.frame.url.clone());
        let mut joint = self.joint.borrow_mut();
        match f.entering.take() {
            Some(mut go) => {
                // (Come by a redirect, it is where that led. What its form sent is not kept, but that it did.)
                if let Some(address) = address.filter(|a| a.split('#').next() != go.url.split('#').next()) {
                    (go.url, go.record) = (address, false);
                }
                let sent = go.post.take().is_some();
                go.posted = f.web.as_ref().map_or(go.posted || sent, |w| w.posted);
                joint.shows(serial, go);
            }
            None if joint.knows(serial) => {}
            None => {
                let record = address.is_none();
                let go = Go { url: address.unwrap_or_default(), record, asker: self.asker.clone(), origin: self.origin.clone(), ..Default::default() };
                joint.shows(serial, go);
            }
        }
    }

    /// A message for the page of iframe `n` (its scripts' `message` event, at the frame's next turn): false when it is
    /// dropped (too many wait: a frame that never starts keeps no unbounded queue).
    pub(crate) fn post_to_frame(&mut self, n: usize, target: &str, message: String) -> bool {
        self.queue_for_frame(n, Posted { from: None, target: target.to_owned(), origin: self.origin.clone(), text: message })
    }

    fn queue_for_frame(&mut self, n: usize, message: Posted) -> bool {
        const MAX_WAITING: usize = 1024;
        let waiting = self.frame_posts.entry(n).or_default();
        if waiting.len() >= MAX_WAITING {
            return false;
        }
        waiting.push(message);
        true
    }

    /// The origin of iframe `n`'s page (`View::origin`): its page's once it started; else what it will be, an opaque
    /// one for a sandbox without allow-same-origin (or a record that does not say), its address's for one of the web
    /// (its document may still end at another: a message is looked at again as it is given, `Posted::target`), this
    /// page's for the others (a srcdoc's, a file of this page's site).
    pub(crate) fn frame_origin(&self, n: usize) -> String {
        if let Some(v) = self.iframes.get(&n).and_then(|f| f.view.as_ref()) {
            return v.origin.clone();
        }
        let opaque = match self.iframes.get(&n) {
            Some(f) => f.opaque,
            None => self.page.nodes.get(n).and_then(|x| x.iframe.as_deref()).and_then(opaque_of),
        };
        if opaque != Some(false) || self.sandboxed.opaque {
            return String::new();
        }
        let address = self.page.nodes.get(n).and_then(|x| x.iframe.as_deref()).and_then(web_address);
        address.map_or_else(|| self.origin.clone(), |a| origin_of(&a))
    }

    /// The page's iframes listed for their pages, in document order, when they are not since the page last changed: each
    /// is there from the first script of any of them, started or not, as an iframe in the document is a browser's.
    fn list_frames(&mut self) {
        static SERIALS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        if std::mem::replace(&mut self.frames_listed, true) {
            return;
        }
        // (Those with no page yet among them: `parent.length` counts them, and a link may name one.)
        let nodes: Vec<usize> = (0..self.page.nodes.len()).filter(|&n| self.page.nodes[n].iframe.as_deref().is_some_and(|i| !i.webview)).collect();
        let list = nodes
            .into_iter()
            .map(|n| {
                let serial = *self.frame_serials.entry(n).or_insert_with(|| SERIALS.fetch_add(1, std::sync::atomic::Ordering::Relaxed));
                let name = self.page.nodes[n].iframe.as_deref().and_then(|i| i.name.clone()).unwrap_or_default();
                Sibling { serial, name, origin: self.frame_origin(n), address: String::new() }
            })
            .collect();
        *self.frame_list.borrow_mut() = list;
        // (Those for an iframe that went go with it.)
        let serials = &self.frame_serials;
        self.far.into.retain(|m| serials.values().any(|s| m.down.first() == Some(s)));
    }

    /// A message for a page further than the one around or an iframe's own (`Far`), come to this page or posted by it: kept
    /// for the next one on its way, or for this page's scripts. False when it is dropped: no such iframe, too many waiting.
    pub(crate) fn far_post(&mut self, message: Far) -> bool {
        const MAX_WAITING: usize = 1024;
        let waiting = if message.up > 0 {
            if message.up > self.ancestors.len() {
                return false;
            }
            &mut self.far.out
        } else if let Some(serial) = message.down.first() {
            self.list_frames();
            if !self.frame_serials.values().any(|s| s == serial) {
                return false;
            }
            &mut self.far.into
        } else {
            &mut self.far.here
        };
        if waiting.len() >= MAX_WAITING {
            return false;
        }
        waiting.push(message);
        self.wake_now();
        true
    }

    /// Those for this page's scripts, of the target origin each, with the iframe's node the way back begins in.
    pub(crate) fn take_far_messages(&mut self) -> Vec<(Option<usize>, Far)> {
        let mut here = std::mem::take(&mut self.far.here);
        here.retain(|m| target_matches(&m.target, &m.origin, &self.origin));
        let node = |m: &Far| m.back.1.first().filter(|_| m.back.0 == 0).and_then(|serial| self.frame_serials.iter().find(|(_, s)| *s == serial)).map(|(n, _)| *n);
        here.into_iter().map(|m| (node(&m), m)).collect()
    }

    /// The messages for further pages (`Far`) that iframe `n`'s page has for this one or those around it, and those this
    /// page has for it or the iframes within it, handed on. Its page may have no script: they pass through it.
    fn exchange_far(&mut self, n: usize, view: &mut View) {
        if view.far.out.is_empty() && self.far.into.is_empty() {
            return;
        }
        self.list_frames();
        let Some(&serial) = self.frame_serials.get(&n) else { return };
        for mut m in std::mem::take(&mut view.far.out) {
            m.up -= 1;
            m.back.1.insert(0, serial);
            self.far_post(m);
        }
        let (into, others) = std::mem::take(&mut self.far.into).into_iter().partition(|m| m.down.first() == Some(&serial));
        self.far.into = others;
        let into: Vec<Far> = into;
        for mut m in into {
            m.down.remove(0);
            m.back.0 += 1;
            view.far_post(m);
            self.wake_now();
        }
    }

    /// Frame `n`'s page about to run: the others as they are listed, its own origin among them.
    fn seat_frame(&mut self, n: usize, f: &mut Frame) {
        self.list_frames();
        let (Some(&serial), Some(view)) = (self.frame_serials.get(&n), f.view.as_mut()) else { return };
        if view.siblings.is_none() {
            view.siblings = Some((serial, self.frame_list.clone()));
        }
        if let Some(own) = self.frame_list.borrow_mut().iter_mut().find(|s| s.serial == serial)
        {
            if own.origin != view.origin {
                own.origin = view.origin.clone();
            }
            if let Some(web) = &f.web
                && own.address != web.frame.url
            {
                own.address = web.frame.url.clone();
            }
        }
    }

    /// What this page's iframes posted to it since the last time, each with its iframe's node.
    pub(crate) fn take_frame_messages(&mut self) -> Vec<(usize, String)> {
        std::mem::take(&mut self.frame_messages)
    }

    /// The messages waiting by iframe node, for a frame's world (`frame_posts`) and from it for this page's scripts
    /// (`frame_messages`), moved with their iframes when the page's nodes move (`View::rebase`, a page compiled again:
    /// `node_of` maps an old node to its new one); those of an iframe that went go with it. (Left at their old nodes, a
    /// message posted while the page changed was lost, or given as another iframe's: a page that adds a script as its
    /// iframe says hello, as Turnstile's api.js is added.)
    pub(crate) fn renumber_frame_messages(&mut self, node_of: &dyn Fn(usize) -> Option<usize>) {
        if !self.frame_posts.is_empty() {
            let posts: Vec<(usize, Vec<Posted>)> = self.frame_posts.drain().filter_map(|(n, m)| node_of(n).map(|p| (p, m))).collect();
            self.frame_posts.extend(posts);
        }
        self.frame_messages.retain_mut(|(n, _)| node_of(*n).map(|p| *n = p).is_some());
        self.frames_went.retain_mut(|n| node_of(*n).map(|p| *n = p).is_some());
        let joint = self.joint.clone();
        let framed = self.framed.clone();
        self.frame_serials.retain(|&n, s| node_of(n).is_some() || { joint.borrow_mut().forget(*s); framed.families().forget(*s); false });
        self.frame_serials = self.frame_serials.drain().filter_map(|(n, s)| node_of(n).map(|p| (p, s))).collect();
        self.frames_listed = false;
    }

    /// This page goes, its iframes with it: what the window's history kept of them does too.
    pub(crate) fn forget_frames(&self) {
        for serial in self.frame_serials.values() {
            self.joint.borrow_mut().forget(*serial);
            self.framed.families().forget(*serial);
        }
    }

    /// The messages waiting for frame `n`'s world given to it, and what its page posted out taken (before and after its
    /// turn).
    fn exchange_messages(&mut self, n: usize, f: &mut Frame) {
        self.here();
        if f.scripts.is_some() {
            self.seat_frame(n, f);
        }
        self.exchange_goes(n, f);
        if let Some(view) = f.view.as_mut() {
            self.exchange_far(n, view);
        }
        let Some(s) = f.scripts.as_mut() else { return };
        let Some(view) = f.view.as_mut() else { return };
        if let Some(posts) = self.frame_posts.remove(&n) {
            for Posted { from, target, origin, text } in posts {
                if !target_matches(&target, &origin, &view.origin) {
                    continue;
                }
                match from {
                    None => s.scripts.post_message(s.world.as_mut(), view, &text),
                    Some(serial) => s.scripts.post_side_message(s.world.as_mut(), view, serial, &text),
                }
            }
        }
        // (For another of this page's iframes: given when that one's page is, now, of the target origin.)
        for (to, target, text) in s.scripts.take_side_outbox() {
            let Some(node) = self.frame_serials.iter().find(|(_, serial)| **serial == to).map(|(node, _)| *node) else { continue };
            if target_matches(&target, &view.origin, &self.frame_origin(node)) {
                let text = format!("{}\n{text}", serialized(&view.origin));
                self.queue_for_frame(node, Posted { from: self.frame_serials.get(&n).copied(), target, origin: view.origin.clone(), text });
                self.wake_now();
            }
        }
        let outbox = s.scripts.take_frame_outbox();
        if !outbox.is_empty() {
            // (This page's scripts take them at their next turn: due now.)
            self.wake_now();
        }
        for message in outbox {
            self.frame_messages.push((n, message));
        }
    }

    /// The view showing an iframe's page, once it is up (for tools and tests).
    pub fn iframe_view(&self, n: usize) -> Option<&View> {
        self.iframes.get(&n).and_then(|f| f.view.as_deref())
    }

    /// The view of an iframe's page, to change (its scripts started on it by a host or a test).
    pub fn iframe_view_mut(&mut self, n: usize) -> Option<&mut View> {
        self.iframes.get_mut(&n).and_then(|f| f.view.as_deref_mut())
    }

    /// Why an iframe shows nothing, None when it shows its page (or was not loaded yet).
    pub fn iframe_error(&self, n: usize) -> Option<&str> {
        self.iframes.get(&n).and_then(|f| f.error.as_deref())
    }

    /// An iframe's page in its content box (its border box `border`, as the core's fill of it is drawn: where it is in
    /// the painting order), started the first time it is seen.
    pub(crate) fn paint_iframe(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, border: Rect, scale: f32) {
        let content = snap(self.content_box(border, n), scale);
        let visible = self.page.nodes[n].visibility[0] == lilyframe_compiler::node::VISIBLE;
        // (A page drawn to be held, its scripts running: its iframes as they were last drawn, nothing of them run.)
        if self.hold.is_some() {
            if let Some(view) = self.iframes.get_mut(&n).and_then(|f| f.view.as_mut())
                && view.frames > 0
                && visible
                && content.w > 0.0
                && content.h > 0.0
            {
                list.push_clip(content);
                view.paint_page(host, list, content, scale);
                list.pop_clip();
            }
            return;
        }
        let painted_in = self.frames;
        let mut f = match self.iframes.remove(&n) {
            Some(f) => f,
            None => match self.page.nodes[n].iframe.as_deref() {
                Some(iframe) => Frame::new(iframe.clone(), self.sandboxed),
                None => return,
            },
        };
        f.content = content;
        f.painted_in = painted_in;
        // Where its scripts' observers see it in the top page (Edge 158: their implicit root is the top viewport): its
        // content box, what the clips around it here leave of it, the top viewport (its own when this page is the top).
        // Set before its scripts run (`draw_frame`, its pump). In the draw list's space, as its clips are: where the box
        // lands through the transformations around it (a translation keeps its page's coordinates; a scale or a turn is
        // taken as the bounds of where it lands).
        // (What this window and those around it are scrolled sideways moves it once it is drawn.)
        let left = self.across(n);
        let moved = |r: Rect| Rect::new(r.x - left - self.drawn_left, r.y, r.w, r.h);
        let (shown, bounds) = (moved(list.on_screen(content)), self.screen_bounds);
        let top = self.frame_place.map_or(bounds, |p| p.top);
        // (Edges that touch meet, as the observers' intersection has it; None when they do not.)
        let meet = |a: Rect, b: Rect| {
            let (x0, y0, x1, y1) = (a.x.max(b.x), a.y.max(b.y), a.right().min(b.right()), a.bottom().min(b.bottom()));
            (x1 >= x0 && y1 >= y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
        };
        // (A clip of no area hides it: nested clips that miss each other leave one, clamped where they would meet.)
        let clip = Some(list.current_clip().map_or(bounds, moved)).filter(|c| c.w > 0.0 && c.h > 0.0).and_then(|c| meet(c, bounds));
        let place = crate::view::FramePlace {
            origin: (shown.x, shown.y),
            visible: clip.and_then(|clip| meet(shown, clip)).filter(|_| content.w > 0.0 && content.h > 0.0),
            top,
        };
        // (None for one told nothing of the page around it: `withholds`.)
        let place = (!self.withholds(&f)).then_some(place);
        self.place_frame(n, &mut f, place);
        // Out of the view (scrolled away), empty or hidden: not drawn.
        let here = Rect::new(content.x - left, content.y, content.w, content.h);
        let seen = here.intersect(&self.bounds);
        f.drawn = visible && content.w > 0.0 && content.h > 0.0 && seen.w > 0.0 && seen.h > 0.0;
        let apart = self.framed.0.apart.get();
        if f.drawn && apart {
            // (Its turn is before the page's next frame: started then, if it is to be.)
            self.draw_frame(host, list, n, &mut f, scale);
            self.ask_a_turn(&mut f);
        } else if f.drawn {
            self.go_on(n, &mut f);
            if f.to_start() {
                self.start_or_wait(n, &mut f);
            }
            self.exchange_messages(n, &mut f);
            self.draw_frame(host, list, n, &mut f, scale);
            self.exchange_messages(n, &mut f);
        } else if f.started || content.w <= 0.0 || content.h <= 0.0 || !self.waits_to_be_near(&f.iframe, true, here) {
            // Just out of the view (within the paint's margin, so not undrawn either): it loads, and its scripts go on, as
            // an undrawn frame does (`load_undrawn_frames`), its observers seeing it out of sight (Edge 158 tells them). Of
            // no size (0 by 0: a frame that only does work) too, nothing of it shown.
            self.run_undrawn(n, &mut f, scale);
        }
        if !apart {
            self.tell_loaded(&mut f);
        }
        self.iframes.insert(n, f);
    }

    /// A turn asked for frame `f`, which has its own apart from the drawing: its page is to start, or to go elsewhere.
    fn ask_a_turn(&mut self, f: &mut Frame) {
        f.due = true;
        if f.to_start() || f.sent.is_some() || f.next.as_ref().is_some_and(Next::came) {
            self.wake_now();
        }
    }

    pub(crate) fn draw_frame(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, f: &mut Frame, scale: f32) {
        // Its events, then its timers due, and what its scripts changed compiled (its scroll kept), before it is drawn (unless
        // it had its turn: `frames_turn`).
        if !self.framed.0.apart.get() {
            self.frame_events(f);
            f.beat_as(self.frame_step);
            self.here();
            f.pump();
        }
        let scripted = f.scripts.is_some();
        // Its animations, transitions and scripts follow this page's clock (a capture's virtual one).
        let (clock, virtual_clock) = (self.motion_now(), self.motion_virtual_clock);
        let Some(view) = f.view.as_mut() else { return };
        (view.motion_clock, view.motion_virtual_clock) = (Some(clock), virtual_clock);
        let content = f.content;
        list.push_clip(content);
        // Its dashes come out of this page's frame budget, half of what is left at most: a frame cannot make all of its
        // page's dashed and dotted sides solid (the short check of N2), and its own frames have half of its half.
        // Its masks (rounded clips, a translucent box's shadow's corners) likewise: a frame of a thousand rounded cards
        // leaves its page's own rounded boxes masks of their own.
        let left = list.dash_budget;
        let lent = left / 2;
        list.dash_budget = lent;
        // And its items, so that a frame of too many leaves its page drawn.
        let items_left = list.item_budget;
        list.item_budget = items_left / 2;
        let seen = list.seen.take();
        let masks_left = list.mask_budget;
        let masks_lent = masks_left / 2;
        list.mask_budget = masks_lent;
        let small_left = list.small_mask_budget;
        list.small_mask_budget = small_left / 2;
        // And what it may measure of dashed corners.
        let corners_left = list.corner_budget;
        list.corner_budget = corners_left / 2;
        // (The iframes inside it are its own: loaded as its subframes, `Asker`.)
        let asker = view.asker.clone();
        // (Zoomed as the page it is in.)
        view.doc.set_zoom(self.doc.zoom());
        let drawn = crate::electron::asked_by(&asker, || view.frame(host, list, content, scale));
        list.dash_budget = left - (lent - list.dash_budget.min(lent));
        list.item_budget = items_left - (items_left / 2 - list.item_budget.min(items_left / 2));
        list.seen = seen;
        list.mask_budget = masks_left - (masks_lent - list.mask_budget.min(masks_lent));
        list.small_mask_budget = small_left - (small_left / 2 - list.small_mask_budget.min(small_left / 2));
        list.corner_budget = corners_left - (corners_left / 2 - list.corner_budget.min(corners_left / 2));
        list.pop_clip();
        match drawn {
            // Its page shown no more (until it navigates): said, or a frame that goes blank says nothing of why.
            Err(e) => {
                let source = f.iframe.source.as_deref().unwrap_or("(its srcdoc)");
                eprintln!("an iframe's page is shown no more ({}): {}", source.split(['?', '#']).next().unwrap_or(source), e.0);
                f.error = Some(e.0);
                f.view = None;
            }
            // A resize that adds or removes boxes in its page (what a restyle in place cannot do): compiled again for
            // the frame's size, its scroll kept (by its scripts' turn when it runs scripts: its DOM is theirs).
            Ok(()) if view.recompile_wanted && !scripted => {
                let scroll = (view.scroll_x, view.scroll_y());
                self.start_frame(n, f);
                self.run_started(n, f);
                if let Some(v) = f.view.as_mut() {
                    // (Within what it scrolls at its first frame.)
                    v.scroll_x = scroll.0;
                    v.set_scroll_y(scroll.1);
                }
            }
            Ok(()) => {}
        }
    }

    /// Whether frame `f` of this page is told nothing of the page around it (no place; its scripts' `frame` is `[]`):
    /// [`withholds`].
    pub(crate) fn withholds(&self, f: &Frame) -> bool {
        withholds(self.frame_withheld, f.opaque)
    }

    /// `start_frame`, the page's other iframes listed first. One whose document came (or never will) gives this page
    /// another turn: it may be loaded now (`frames_coming`).
    fn start_or_wait(&mut self, n: usize, f: &mut Frame) {
        self.list_frames();
        let waited = f.coming.is_some();
        self.start_frame(n, f);
        self.run_started(n, f);
        if waited && f.coming.is_none() {
            self.wake_now();
        }
    }

    /// Whether this page or those around it show `address` twice already: an iframe has no document there. A page that holds
    /// itself is shown once in itself, as Blink has it (`IsURLAllowed`); without this, one in an iframe of its own was asked
    /// for 403 times in 12 s, each in the last, and the window's `load` never came.
    fn holds_itself(&self, address: &str) -> bool {
        shown_at(address).is_some_and(|a| self.within.iter().filter(|w| **w == a).count() >= 2)
    }

    /// The frame's page compiled for its content box and a view made for it (laid out when it is drawn), its scripts
    /// run when it has any and may run them.
    pub(crate) fn start_frame(&self, n: usize, f: &mut Frame) {
        f.started = true;
        (f.scripts, f.starting, f.quiet) = (None, None, None);
        f.view = None;
        let Some(site) = &self.frame_site else {
            f.error = Some("the page's site is not known: its iframes' pages cannot be found".into());
            return;
        };
        if f.counted.is_none() {
            f.counted = self.framed.one();
        }
        if f.counted.is_none() {
            (f.stays, f.error) = (true, Some("the window's page has as many iframes as it may".into()));
            return;
        }
        let (w, h) = (f.content.w as f64, f.content.h as f64);
        // Its share of the page's MathML assembly glyphs, under the key it keeps.
        let budget = f.budget.get_or_insert_with(|| (self.math_budget.clone(), self.math_budget.key())).clone();
        let record = f.record().clone();
        let iframe = &record;
        // The query and fragment its src gives its file, kept in its address: VS Code's extension host iframe reads its
        // id and its parent's origin from its query (`location.search` was '').
        let rest = iframe.source.as_deref().and_then(|s| s.find(['?', '#']).map(|i| &s[i..])).unwrap_or("");
        // An iframe of a page from the web: its document the main process's to load, as a frame of its own (once: a
        // frame compiled again for a new size keeps the document it loaded). Its sandbox goes with it: a frame of an
        // opaque origin is one for the main process too (no cookie of its address for its script, its requests from the
        // origin `null`), as Chromium's network service makes a sandboxed frame's requests.
        if f.web.is_none()
            && let Some(address) = web_address(iframe)
        {
            if self.holds_itself(&address) {
                (f.stays, f.error) = (true, Some(ITSELF.into()));
                return;
            }
            // (Read by this page already: that one.)
            let ahead = if f.coming.is_none() && !is_opaque(f.opaque) { self.take_ahead(iframe) } else { None };
            f.read |= ahead.is_some();
            if f.coming.is_none() && ahead.is_none() {
                match crate::electron::ask_frame(&address, iframe.name.as_deref().unwrap_or(""), is_opaque(f.opaque), iframe.referrer_policy) {
                    Ok(coming) => f.coming = Some(coming),
                    Err(e) => f.error = Some(format!("{address}: {e}")),
                }
            }
            // (Not there yet: its answer wakes this page, which starts it then, `to_start`.)
            let Some(loaded) = ahead.or_else(|| f.coming.as_mut().and_then(crate::electron::ComingFrame::take)) else { return };
            f.coming = None;
            match loaded {
                Ok(loaded) => f.web = Some(loaded),
                Err(e) => {
                    f.stays = never_loads(&e);
                    f.error = Some(format!("{address}: {e}"));
                    return;
                }
            }
        }
        self.enter_history(n, f);
        // Who its page asks as: the frame made for its document; without one (a srcdoc's, a data: URL's), as the page
        // around it does, but from no origin when its own is opaque.
        // (What it says of itself, its own `<meta name=referrer>`'s to say: without an answer, what the page around it does.)
        let asker = match &f.web {
            Some(web) => crate::electron::Asker { frame: Some(web.frame.clone()), apart: false, says: Some(Default::default()) },
            None => crate::electron::Asker {
                frame: self.asker.frame.clone(),
                apart: is_opaque(f.opaque) || self.asker.apart,
                says: Some(crate::electron::asked_by(&self.asker, crate::electron::Says::within)),
            },
        };
        let live = crate::electron::asked_by(&asker, || match &f.web {
            Some(web) => {
                // (Its folder stands for its origin: its relative addresses are its origin's, asked of the main process.)
                lilyframe_compiler::site::set_scheme_site(&web.root, &web.base);
                crate::electron::in_frame(Some(&web.frame), || {
                    crate::live::LiveSite::open_web_frame(&web.root, &web.file, &web.frame.url, iframe.no_scrolling, w, h, Some(budget.clone())).map(Some)
                })
            }
            // An about:blank it was sent to: an empty page of its sender's origin.
            None if f.shown.is_some() && iframe.source.as_deref().is_some_and(is_blank) => {
                let href = iframe.source.as_deref().unwrap_or_default();
                // (One written by a script has its document's mode.)
                let text = match f.written {
                    Some((_, 0)) => "<!doctype html>",
                    Some((_, 2)) => "<!doctype html public \"-//W3C//DTD XHTML 1.0 Transitional//EN\">",
                    _ => "",
                };
                Ok(Some(crate::live::LiveSite::open_data_frame(&site.root, &site.directory, text, false, href, iframe.no_scrolling, w, h, Some(budget.clone()))))
            }
            // A data: URL's document: its text, at its own address (Chromium's opaque origin, `opaque_of`).
            None if data_kind(iframe).is_some() => match data_document(iframe) {
                Some(text) => Ok(Some(crate::live::LiveSite::open_data_frame(
                    &site.root,
                    &site.directory,
                    &text,
                    data_kind(iframe) == Some(true),
                    iframe.source.as_deref().unwrap_or_default(),
                    iframe.no_scrolling,
                    w,
                    h,
                    Some(budget.clone()),
                ))),
                None => Err("its data: URL could not be decoded".to_string()),
            },
            None => crate::live::LiveSite::open_frame(
                &site.root,
                &site.directory,
                iframe.srcdoc.as_deref(),
                iframe.file.as_deref(),
                rest,
                iframe.no_scrolling,
                w,
                h,
                Some(budget.clone()),
            ),
        });
        let mut live = match live {
            Ok(Some(live)) => live,
            Ok(None) => return,
            Err(e) => {
                f.error = Some(e);
                return;
            }
        };
        // (A file's, and one that a redirect led to: known once it is read.)
        if self.holds_itself(live.href()) {
            (f.stays, f.error) = (true, Some(ITSELF.into()));
            return;
        }
        let options = crate::view::ViewOptions { scrollbar: crate::scrollbar::ScrollbarStyle::platform(), ..self.options.clone() };
        // (An iframe from the web's files, the pictures its HTML and style sheets name, asked as its frame's: its address
        // their initiator, as Chromium's subframe asks them. Before, they went as its page's: a server checking the
        // Referer refused the backgrounds the frame's own script had fetched.)
        let opened = crate::electron::asked_by(&asker, || live.compile().and_then(|bundle| crate::open_bundle(bundle, Some(options))));
        match opened {
            Ok(opened) => {
                let mut view = opened.view;
                view.nested = true;
                view.doc.set_zoom(self.doc.zoom());
                // Its origin: an opaque one in a sandbox without allow-same-origin (or when its record does not say) and
                // for a data: URL's document; this page's for a srcdoc (about:), as a browser's; else its own address's
                // (a file's: "null").
                let about = opened.dom.as_ref().is_none_or(|d| d.href.starts_with("about:"));
                if is_opaque(f.opaque) {
                    view.origin = String::new();
                } else if about {
                    view.origin = if f.shown.is_some() { f.about.clone() } else { self.origin.clone() };
                }
                view.parent_origin = Some(self.origin.clone());
                // (What it is told of the pages around it: `document.referrer`, `location.ancestorOrigins`. Told nothing, a
                // game asked for by its own site's page took itself for stolen and did not start.)
                view.ancestors = std::iter::once(serialized(&self.origin).to_owned()).chain(self.ancestors.iter().cloned()).collect();
                view.within = shown_at(live.href()).into_iter().chain(self.within.iter().cloned()).collect();
                view.framed = self.framed.clone();
                view.referrer = match &f.web {
                    Some(web) => web.referrer.clone(),
                    // (A srcdoc's, a data: URL's: the page around it, as another origin's page is told of it.)
                    None if crate::electron::network_page() && self.origin.contains("://") => format!("{}/", self.origin),
                    None => String::new(),
                };
                (view.asker, view.sandboxed) = (asker, f.sandboxed);
                // (Its scripts, started below, find the page's other iframes from their first line.)
                view.siblings = self.frame_serials.get(&n).map(|&serial| (serial, self.frame_list.clone()));
                view.outer = self.siblings.iter().chain(&self.outer).cloned().collect();
                view.frame_place = f.place;
                view.pixel_ratio = self.pixel_ratio;
                view.frame_withheld = self.withholds(f);
                view.top_view = Some(self.top_view_for(n, !view.frame_withheld, &view.origin));
                view.drawn_left = self.drawn_left + self.across(n);
                // Its shadows' textures are given back by this page's frame, never in the middle of one.
                view.shadow_textures.share_returns(&self.shadow_textures);
                view.doc.fonts.share_loaded(&self.doc.fonts);
                view.frame_site = Some(FrameSite { root: live.root().to_string(), directory: live.directory().to_string() });
                view.joint = self.joint.clone();
                (view.focus_here, f.has_focus) = (Some(false), false);
                f.refresh = self.refresh_in(f, live.dom(), view.origin.clone(), &view.asker);
                view.worlds = self.worlds.clone();
                view.froglet_worlds = self.froglet_worlds.clone();
                (view.math_budget, view.math_budget_key) = budget;
                f.error = None;
                // (A page whose logic is Froglet runs it, natively, in a world of its own when the host gives one, and
                // never in a JS world: as the window's page.)
                let froglet = opened.dom.as_ref().is_some_and(|d| d.document.contains(crate::froglet::SCRIPT_TYPE));
                let key = view.family_key(live.href(), Some(live.root()));
                f.view = Some(Box::new(view));
                f.starting = opened.dom.map(|dom| Starting { dom, live, size: (w, h), key, froglet });
            }
            Err(e) => f.error = Some(e),
        }
    }

    /// When and where frame `f`'s document sends it by itself: its first `<meta http-equiv=refresh>` that says (not in a
    /// sandbox without allow-scripts, as in Chromium). One of a second or less makes no step of the history.
    fn refresh_in(&self, f: &Frame, dom: &lilyframe_compiler::html::Dom, origin: String, asker: &crate::electron::Asker) -> Option<(Instant, Go)> {
        if f.sandboxed.scriptless {
            return None;
        }
        let own = &f.web.as_ref()?.frame.url;
        let (seconds, url) = crate::live::refresh_asked(dom, own)?;
        if !crate::electron::web_address(&url) {
            return None;
        }
        let go = Go { replace: seconds <= 1.0, reload: url == *own, url, asker: asker.clone(), origin, ..Default::default() };
        Some((Instant::now() + std::time::Duration::from_secs_f64(seconds.min(86400.0)), go))
    }

    fn take_ahead(&self, iframe: &Iframe) -> Option<Result<crate::electron::LoadedFrame, String>> {
        let mut all = self.frames_ahead.borrow_mut();
        let i = all.iter().position(|a| Some(a.source.as_str()) == iframe.source.as_deref() && a.name == iframe.name.as_deref().unwrap_or(""))?;
        all.remove(i).document.take()
    }

    /// The document of an iframe of this page at `address`, its `src` written `source`, for the page itself (its scripts
    /// reach an iframe's document of their origin): the one its frame shows, asked for once for both. `node`: its iframe's,
    /// when the page has it already; `policy`: as `ask_frame`'s. It is waited for, as a script the page loads. None when the
    /// page read that frame's already (its iframe loaded again): it is to ask anew. Err for one refused, or of an opaque
    /// origin.
    pub(crate) fn frame_document(&mut self, node: Option<usize>, address: &str, source: &str, name: &str, policy: u8) -> Option<Result<crate::electron::LoadedFrame, String>> {
        /// The most kept for iframes to come (a page's scripts may put in and take out as many as they like).
        const MOST_AHEAD: usize = 32;
        let ask = || crate::electron::ask_frame(address, name, false, policy).and_then(crate::electron::ComingFrame::wait);
        let shown = |f: &&mut Frame| f.web.is_some() || f.coming.is_some() || f.started;
        // (One on its way shows that document still, unless a new `src` sends it: a page that left in the turn of its `load`
        // was asked for a second time here, for nobody, 4 times of 8.)
        let new_source = |f: &Frame| f.sent.as_ref().is_some_and(|go| go.record);
        let same = |f: &&mut Frame| f.iframe.source.as_deref().unwrap_or("").trim() == source && !new_source(f);
        if let Some(f) = node.and_then(|n| self.iframes.get_mut(&n)).filter(same).filter(shown) {
            // (It is on its way to another: that one, shown at its next turn.)
            if let Some(next) = f.next.as_mut() {
                if next.came.is_none() {
                    next.came = Some(next.coming.take().map_or_else(|| Err("its answer was taken".into()), crate::electron::ComingFrame::wait));
                }
                f.read = true;
                let answer = next.came.clone();
                self.wake_now();
                return answer;
            }
            if is_opaque(f.opaque) {
                return Some(Err("its origin is opaque".into()));
            }
            if std::mem::replace(&mut f.read, true) {
                return None;
            }
            if let Some(coming) = f.coming.take() {
                match coming.wait() {
                    // (Its page starts at its next turn.)
                    Ok(web) => (f.web, f.started) = (Some(web), false),
                    Err(e) => (f.stays, f.error) = (never_loads(&e), Some(format!("{address}: {e}"))),
                }
                self.wake_now();
            }
            let f = self.iframes.get(&node?)?;
            return Some(f.web.clone().ok_or_else(|| f.error.clone().unwrap_or_default()));
        }
        let document = ask();
        let all = self.frames_ahead.get_mut();
        if all.len() >= MOST_AHEAD {
            all.remove(0);
        }
        all.push(Ahead { source: source.to_owned(), name: name.to_owned(), document: Some(document.clone()) });
        Some(document)
    }

    /// After a frame is painted: the iframes not drawn in it loaded as Edge loads them (at once, a lazy one once near the
    /// view), the C# host's `IframeLoading.Browser`.
    pub(crate) fn load_undrawn_frames(&mut self, scale: f32) {
        for n in self.frame_nodes().to_vec() {
            if self.iframes.get(&n).is_some_and(|f| f.painted_in == self.frames) {
                continue;
            }
            // One with no box (display: none, or under one) or of no size loads and runs all the same, undrawn, as a
            // browser runs it: a frame that only does work (VS Code's extension host's, an OAuth silent refresh). Of no
            // size, where its box is (at the page's corner without one).
            let content = self.content_of(n, scale);
            let left = self.across(n);
            let mut f = match self.iframes.remove(&n) {
                Some(f) => f,
                None => {
                    let Some(iframe) = self.page.nodes[n].iframe.as_deref() else { continue };
                    // (The scene has an item for one of `display: none`, at the page's corner: its boxes tell.)
                    // (One sent somewhere goes there at once.)
                    let sent = |v: &View| v.frame_serials.get(&n).is_some_and(|s| v.goes.iter().any(|r| r.up == 0 && r.down.first() == Some(s)));
                    if iframe.lazy && !sent(self) && self.waits_to_be_near(iframe, self.doc.read_box(n).is_some(), Rect::new(content.x - left, content.y, content.w, content.h)) {
                        continue;
                    }
                    Frame::new(iframe.clone(), self.sandboxed)
                }
            };
            f.content = content;
            f.drawn = false;
            // Not drawn: nothing of it shows in the top page (its observers with the implicit root see nothing), its own
            // viewport not taken for the top one's; none for one told nothing (`withholds`).
            let place = crate::view::FramePlace { origin: (content.x - left - self.drawn_left, content.y), visible: None, top: self.frame_place.map_or(self.screen_bounds, |p| p.top) };
            let place = (!self.withholds(&f)).then_some(place);
            self.place_frame(n, &mut f, place);
            self.run_undrawn(n, &mut f, scale);
            if !self.framed.0.apart.get() {
                self.tell_loaded(&mut f);
            }
            self.iframes.insert(n, f);
        }
        // (Every iframe the page has took its own: what is left is for none, or for a lazy one still far.)
        self.frames_ahead.get_mut().clear();
    }

    /// Whether a lazy iframe waits still: until its box (`content`) is near the window's view, above, below or beside it;
    /// always without one (`boxed`).
    fn waits_to_be_near(&self, iframe: &Iframe, boxed: bool, content: Rect) -> bool {
        if !iframe.lazy {
            return false;
        }
        let v = self.reach(LAZY_DISTANCE, LAZY_DISTANCE);
        !boxed || v.y > content.bottom() || content.y > v.bottom() || v.x > content.right() || content.x > v.right()
    }

    /// What counts as near to the window for this page, in the coordinates of `bounds`: what the window shows, grown by a
    /// distance beside it and one above and below. By none in a page of another origin than the window's (`top_view`): it
    /// would learn how far it is from what its reader sees.
    pub(crate) fn reach(&self, beside: f32, above: f32) -> Rect {
        let v = self.top_view.map_or(self.bounds, |(v, _)| v);
        let (x, y) = if self.told_of_the_distance() { (beside, above) } else { (0.0, 0.0) };
        Rect::new(v.x - x, v.y - y, v.w + 2.0 * x, v.h + 2.0 * y)
    }

    /// Whether this page's lazy images and iframes load at a distance from the window (`reach`).
    pub(crate) fn told_of_the_distance(&self) -> bool {
        self.top_view.is_none_or(|(_, told)| told)
    }

    /// Where frame `f` is now, for its page's scripts (`place`) and for the lazy iframes in it (`View::top_view`).
    fn place_frame(&self, n: usize, f: &mut Frame, place: Option<crate::view::FramePlace>) {
        f.place = place;
        let told = !self.withholds(f);
        if let Some(v) = f.view.as_mut() {
            v.frame_place = place;
            v.top_view = Some(self.top_view_for(n, told, &v.origin));
            v.drawn_left = self.drawn_left + self.across(n);
        }
    }

    /// `View::top_view` of the page of iframe `n`, of this origin, `told` where it is or not (`withholds`).
    fn top_view_for(&self, n: usize, told: bool, origin: &str) -> (Rect, bool) {
        let (view, margin) = self.top_view.unwrap_or((self.bounds, true));
        (Rect::new(view.x + self.across(n), view.y, view.w, view.h), margin && told && origin == self.origin)
    }

    /// The turn of a frame that is not drawn: it loads, its scripts go on (their timers, what they change compiled), its
    /// messages with them, and so do the iframes of its page.
    fn run_undrawn(&mut self, n: usize, f: &mut Frame, scale: f32) {
        if self.framed.0.apart.get() {
            self.ask_a_turn(f);
        } else {
            self.go_on(n, f);
            if f.to_start() {
                self.start_or_wait(n, f);
            }
            self.exchange_messages(n, f);
            f.beat_as(self.frame_step);
            self.here();
            f.pump();
            self.exchange_messages(n, f);
        }
        let (content, scripted) = (f.content, f.scripts.is_some());
        if let Some(v) = f.view.as_mut() {
            let asker = v.asker.clone();
            // (Its `load` waits for its pictures, which no frame of its own brings in: `Scripts::frame` does for its scripts'.)
            if !scripted && v.awaits_pictures() {
                crate::electron::asked_by(&asker, || v.bring_in_pictures());
            }
            if crate::electron::asked_by(&asker, || v.run_frames_undrawn(content, scale)) {
                self.wake_now();
            }
        }
    }

    /// The turn of the iframes of a page drawn in no frame, an iframe's own out of the window or not shown, `content` its
    /// box: a browser loads and runs them all the same (its picture's and theirs were asked for once it was scrolled to,
    /// or never). The page's lazy images near the window are asked for too. The page is laid out for its box first, which
    /// they have theirs from; one that has none of either is not. Whether one asks for another turn (`wake_now`): what a
    /// view waits for is not read while it is not drawn.
    fn run_frames_undrawn(&mut self, content: Rect, scale: f32) -> bool {
        if self.frame_nodes().is_empty() && self.page.live().is_none_or(|l| l.waiting_images_revision().is_none()) {
            return false;
        }
        self.prepare_viewport(content.w as f64, content.h as f64);
        (self.bounds.x, self.bounds.y) = (content.x, content.y);
        self.ensure_viewport_layout();
        if self.doc.owes_layout() {
            self.reflow();
        }
        let waited = self.wake.take();
        self.load_undrawn_frames(scale);
        self.find_near_pictures();
        self.ask_near_pictures();
        let again = self.wake.is_some();
        self.wake = waited;
        again
    }

    /// The page's iframes that show pages of ours.
    fn frame_nodes(&mut self) -> &[usize] {
        if self.iframe_nodes.is_none() {
            self.iframe_nodes = Some((0..self.page.nodes.len()).filter(|&n| self.native_frame(n)).collect());
        }
        self.iframe_nodes.as_deref().unwrap_or_default()
    }

    /// The pointer over an iframe, or pressed in one until it is released: its page's; true when an iframe took it.
    pub(crate) fn iframe_pointer(&mut self, host: &mut dyn Host, e: &Pointer, local: (f32, f32)) -> bool {
        self.here();
        // (Locked by this page's script: no iframe under it has it.)
        if self.iframes.is_empty() || self.pointer_lock {
            return false;
        }
        let mut target = self.pointer_frame;
        if target.is_none()
            && let Some(over) = self.deepest_at(local.0, local.1)
            && let Some(f) = self.iframes.get(&over)
            && inside(f.content, e.x + self.across(over), e.y)
        {
            target = Some(over);
        }
        if let Some(left) = self.hover_frame
            && Some(left) != target
        {
            self.frame_left(left);
        }
        let Some(n) = target else { return false };
        // (Where its page was drawn, before this window's sideways scroll moved it.)
        let e = &Pointer { x: e.x + self.across(n), ..*e };
        let Some(f) = self.iframes.get_mut(&n) else { return false };
        let Some(mut view) = f.view.take() else { return false };
        let mut scripts = f.scripts.take();
        let content = f.content;
        // The wheel goes to the page around a frame that cannot scroll that way (Chromium's scroll chaining).
        if e.kind == PointerKind::Scroll && self.pointer_frame.is_none() && !view.can_scroll(e.notches) {
            self.put_frame(n, view, scripts);
            return false;
        }
        self.hover_frame = Some(n);
        if e.kind == PointerKind::Down {
            self.pointer_frame = Some(n);
            // The iframe has the focus in the page around it (keys go to its page), not visibly.
            self.doc.focus(&self.page, Some(n), false);
            self.hover(None);
        }
        // Its page's scripts hear the pointer before its view acts on it: its moves at their next turn, a press or a
        // release now (one they cancel gives the view no focus, no selection, as the page around's: `Session::pointer`).
        if matches!(e.kind, PointerKind::Down | PointerKind::Up) && std::env::var_os("FROG_TRACE_POINTER").is_some() {
            let c = content;
            eprintln!(
                "pointer {} at ({:.0}, {:.0}): the page of iframe node {n} (at {:.0},{:.0} {:.0}x{:.0}){}",
                if e.kind == PointerKind::Down { "down" } else { "up" },
                e.x,
                e.y,
                c.x,
                c.y,
                c.w,
                c.h,
                if scripts.is_some() { "" } else { ", no scripts to hear it" }
            );
        }
        let mods = self.pointer_mods;
        let mut cancelled = false;
        if let Some(s) = scripts.as_mut() {
            match e.kind {
                PointerKind::Move => s.pending_move = Some(((e.x, e.y), mods)),
                PointerKind::Down | PointerKind::Up => {
                    s.flush_move(&mut view);
                    cancelled = s.hear(&mut view, Input::Button(e.kind, (e.x, e.y), e.button, mods)) && e.kind == PointerKind::Down;
                }
                _ => {}
            }
        }
        view.pointer_mods = mods;
        if cancelled {
            view.cancel_selection_drag();
        } else {
            view.pointer(host, *e);
        }
        // (A menu its page lets open is this view's, where the pointer is in it.)
        if matches!(e.kind, PointerKind::Down | PointerKind::Up) {
            let at = self.window_pointer;
            self.menu_asked = view.menu_asked.take().map(|m| crate::text_at::MenuAsked { at, ..m });
        }
        self.cursor = view.cursor;
        // (Its page's cursor followed at each frame while the pointer stays over it: `update_cursor`.)
        self.put_frame(n, view, scripts);
        if e.kind == PointerKind::Up {
            self.pointer_frame = None;
        }
        true
    }

    /// The iframe showing a page of ours whose page has the pointer at `p` (`local` in this view): the one pressed in until
    /// the release, else the one under it, as `iframe_pointer` finds it.
    pub(crate) fn frame_under(&self, p: (f32, f32), local: (f32, f32)) -> Option<usize> {
        if self.iframes.is_empty() {
            return None;
        }
        self.pointer_frame.or_else(|| {
            self.deepest_at(local.0, local.1).filter(|&over| self.iframes.get(&over).is_some_and(|f| inside(f.content, p.0 + self.across(over), p.1)))
        })
    }

    /// FROG_TRACE_POINTER: where this page's iframes of ours were when the page heard a press at `p` (a point of the
    /// window), as `pointer_in_frame` looked for one there: each one's node, its content box in the window as last
    /// painted, whether it was painted in the last frame and shows a page, and the iframe the page's tree has at the
    /// point. Host-side geometry only, nothing of the pages.
    pub(crate) fn frames_traced(&self, p: (f32, f32)) -> String {
        let (x, y) = self.page_point(p.0, p.1);
        let mut out: Vec<String> = self
            .iframes
            .iter()
            .map(|(n, f)| {
                let c = Rect { x: f.content.x - self.across(*n), ..f.content };
                format!(
                    "iframe node {n} at {:.0},{:.0} {:.0}x{:.0}{}{}{}",
                    c.x,
                    c.y,
                    c.w,
                    c.h,
                    if inside(c, x, y) { " (the point inside)" } else { "" },
                    // (The view counts a frame once it is drawn: the last one drawn is `frames - 1`.)
                    if f.painted_in.wrapping_add(1) == self.frames { "" } else { " (not painted in the last frame)" },
                    if f.view.is_some() { "" } else { " (no page)" }
                )
            })
            .collect();
        out.sort();
        let deepest = self.deepest_at(x - self.bounds.x, y - self.bounds.y);
        let under = match deepest {
            Some(n) if self.iframes.contains_key(&n) => format!("the iframe node {n}"),
            Some(n) => format!("node {n}, no iframe of ours"),
            None => "nothing".into(),
        };
        let pressed = self.pointer_frame.map(|n| format!(", iframe node {n} pressed in")).unwrap_or_default();
        if out.is_empty() {
            format!("no iframe of ours; under it {under}{pressed}")
        } else {
            format!("{}; under it {under}{pressed}", out.join("; "))
        }
    }

    /// Whether a pointer event at a point of the window (as `pointer` is given it) goes to the page of an iframe of ours
    /// that shows one: the one pressed in until the release, else the one under it (`iframe_pointer`'s).
    pub(crate) fn pointer_in_frame(&self, x: f32, y: f32) -> bool {
        !self.pointer_lock && self.frame_at(x, y).is_some()
    }

    /// The pointer that the page of an iframe locked went that far (`pointer_lock::moved`, this page's units).
    pub(crate) fn frame_pointer_moved(&mut self, at: (f32, f32), by: (f64, f64), mods: i32) {
        let (at, by) = (self.page_point(at.0, at.1), self.page_movement(by));
        self.with_pointer_frame(|scripts, view| match scripts {
            Some(s) => {
                s.flush_move(view);
                crate::pointer_lock::moved(s.world.as_mut(), &mut s.scripts, view, at, by, mods);
            }
            None => view.frame_pointer_moved(at, by, mods),
        });
    }

    /// The host takes back the pointer that the page of an iframe locked (`pointer_lock::ended`).
    pub(crate) fn end_frame_pointer_lock(&mut self) {
        self.with_pointer_frame(|scripts, view| match scripts {
            Some(s) => crate::pointer_lock::ended(s.world.as_mut(), &mut s.scripts, view),
            None => view.end_frame_pointer_lock(),
        });
        // (Its `pointerlockchange` is a task of its next turn.)
        self.wake_now();
    }

    /// The iframe whose page, or one within it, has the pointer locked.
    fn with_pointer_frame(&mut self, turn: impl FnOnce(Option<&mut FrameScripts>, &mut View)) {
        let Some(n) = self.iframes.iter().find(|(_, f)| f.view.as_ref().is_some_and(|v| v.holds_pointer())).map(|(n, _)| *n) else { return };
        self.here();
        let Some(f) = self.iframes.get_mut(&n) else { return };
        let Some(mut view) = f.view.take() else { return };
        let mut scripts = f.scripts.take();
        turn(scripts.as_mut(), &mut view);
        self.put_frame(n, view, scripts);
    }

    /// That iframe's node.
    pub(crate) fn frame_at(&self, x: f32, y: f32) -> Option<usize> {
        if self.iframes.is_empty() {
            return None;
        }
        let (x, y) = self.page_point(x, y);
        self.frame_under((x, y), (x - self.bounds.x, y - self.bounds.y)).filter(|n| self.iframes.get(n).is_some_and(|f| f.view.is_some()))
    }

    /// Whether an iframe showing a page of ours has the focus: the keys are its page's.
    pub(crate) fn frame_focused(&self) -> bool {
        !self.iframes.is_empty() && self.doc.focused().0.and_then(|n| self.iframes.get(&n)).is_some_and(|f| f.view.is_some())
    }

    /// The view and the scripts of iframe `n` put back, taken out for an input: where the iframe is now, its page's scripts
    /// having had their say (they may have changed this page: its iframe went, or shows another).
    fn put_frame(&mut self, n: usize, view: Box<View>, scripts: Option<FrameScripts>) {
        let serial = view.serial();
        let now = if serial == 0 { Some(n) } else { self.still_at(n, serial) };
        if let Some(f) = now.and_then(|n| self.iframes.get_mut(&n)).filter(|f| f.view.is_none()) {
            f.scripts = scripts;
            f.view = Some(view);
        }
    }

    /// Whether a wheel turn of `notches` (positive: down) scrolls this page.
    pub(crate) fn can_scroll(&self, notches: f32) -> bool {
        self.scrolls() && if notches > 0.0 { self.scroll_y < self.max_scroll_y() - 0.5 } else { notches < 0.0 && self.scroll_y > self.min_scroll_y() + 0.5 }
    }

    /// The pointer left the view (it left the window, or the view showed an iframe's page): nothing in it is hovered
    /// any more and the cursor is the arrow again.
    pub fn pointer_left(&mut self) {
        self.bar.pointer_left();
        self.hbar.pointer_left();
        self.states_at = None;
        self.hover(None);
        self.cursor = crate::view::CursorShape::Default;
        (self.cursor_point, self.cursor_key) = (None, None);
        if let Some(n) = self.hover_frame {
            self.frame_left(n);
        }
        for f in self.iframes.values_mut() {
            if let Some(v) = f.view.as_mut() {
                v.pointer_left();
            }
        }
    }

    /// The pointer left the page of iframe `n`, which had it: nothing in it is hovered any more, and its scripts are
    /// told (what the pointer was over is left: `pointerout`, `mouseleave`...).
    fn frame_left(&mut self, n: usize) {
        self.here();
        let mods = self.pointer_mods;
        if let Some(f) = self.iframes.get_mut(&n)
            && let Some(v) = f.view.as_mut()
        {
            v.pointer_left();
            if let Some(s) = f.scripts.as_mut() {
                s.left(v, mods);
            }
        }
        self.hover_frame = None;
    }

    /// The view an iframe of the page with the focus shows and its scripts, taken out to be given the keys (put back
    /// with `put_frame`); None when no iframe has the focus.
    fn focused_frame(&mut self) -> Option<(usize, Box<View>, Option<FrameScripts>)> {
        self.here();
        if self.iframes.is_empty() {
            return None;
        }
        let (focused, _) = self.doc.focused();
        let f = self.iframes.get_mut(&focused?)?;
        let view = f.view.take()?;
        Some((focused?, view, f.scripts.take()))
    }

    /// A key while an iframe of the page has the focus: its page's scripts', then its view's when they left it, as the
    /// page around's own (`Session::key`); true when an iframe has the focus.
    pub(crate) fn iframe_key(&mut self, host: &mut dyn Host, key: i32, action: i32, mods: i32) -> bool {
        self.follow_frames_focus();
        let Some((n, mut view, mut scripts)) = self.focused_frame() else { return false };
        let taken = scripts.as_mut().is_some_and(|s| {
            let taken = s.hear(&mut view, Input::Key(key, action, mods, None, true));
            s.swallow_char = taken && action != crate::input::keys::RELEASE;
            taken
        });
        if !taken {
            view.key(host, key, action, mods);
        }
        if let Some(back) = view.tab_left.take() {
            self.tab_out = Some(back);
        }
        self.put_frame(n, view, scripts);
        // (A page with scripts goes on itself, at its next turn or its next key: `Scripts::pass_focus`.)
        if !self.scripted
            && let Some(back) = self.tab_out.take()
        {
            self.tab_step(back);
        }
        true
    }

    /// Tab in a page without scripts, on from what has the focus: into the page of an iframe it comes to, and out of this
    /// one, an iframe's, past its last thing to stop at. (The core goes round, as a window's own page does here.)
    pub(crate) fn tab_step(&mut self, back: bool) {
        let from = self.doc.focused().0;
        let to = self.next_stop(back);
        if self.focus_here.is_some() && from.is_some() {
            self.doc.focus(&self.page, None, false);
            if self.next_stop(back) == to {
                self.doc.focus(&self.page, None, false);
                self.tab_left = Some(back);
                return;
            }
            self.doc.focus(&self.page, to, true);
        }
        if to.is_some() {
            self.seen = Some(crate::in_view::Seen::Focused);
        }
        if let Some(n) = to.filter(|n| self.iframes.contains_key(n)) {
            self.tab_into(n, back);
        }
    }

    /// The next thing Tab stops at, given the focus: past what does not show (`visibility: hidden`, which the core knows
    /// nothing of) and past a disabled control, as a browser. None when there is none: the focus stays where it was.
    fn next_stop(&mut self, back: bool) -> Option<usize> {
        let (from, visible) = self.doc.focused();
        let mut first = None;
        while let Some(to) = self.doc.move_focus(back) {
            if self.shows(to) && !self.page.nodes[to].disabled {
                return Some(to);
            }
            // (All the way round.)
            if first == Some(to) {
                break;
            }
            first.get_or_insert(to);
        }
        self.doc.focus(&self.page, from, visible);
        None
    }

    /// Tab came to the iframe of node `n`: on in its page, from its first thing to stop at (backwards: its last). One that
    /// has none keeps the focus itself, once.
    pub(crate) fn tab_into(&mut self, n: usize, back: bool) {
        self.tell_frames_focus();
        self.here();
        let Some(f) = self.iframes.get_mut(&n) else { return };
        let Some(mut view) = f.view.take() else { return };
        let mut scripts = f.scripts.take();
        match scripts.as_mut() {
            Some(s) => s.scripts.tab(s.world.as_mut(), &mut view, back),
            None => {
                view.doc.focus(&view.page, None, false);
                view.tab_step(back);
            }
        }
        self.put_frame(n, view, scripts);
    }

    /// The pages of its iframes told which of them has the focus, as it changes: the one that loses it first.
    pub(crate) fn tell_frames_focus(&mut self) {
        // (What is focused once the page is laid out is told then.)
        if self.iframes.is_empty() || self.refocus.is_some() {
            return;
        }
        self.here();
        let now = self.doc.focused().0.filter(|_| self.focus_here != Some(false));
        for on in [false, true] {
            let to_tell: Vec<usize> = self.iframes.iter().filter(|(n, f)| f.has_focus != on && (Some(**n) == now) == on && f.view.is_some()).map(|(n, _)| *n).collect();
            for n in to_tell {
                let Some(f) = self.iframes.get_mut(&n) else { continue };
                f.has_focus = on;
                let Some(mut view) = f.view.take() else { continue };
                let mut scripts = f.scripts.take();
                view.focus_here = Some(on);
                match scripts.as_mut() {
                    Some(s) => s.scripts.page_focus(s.world.as_mut(), &mut view, on),
                    None if !on => view.doc.focus(&view.page, None, false),
                    None => {}
                }
                view.tell_frames_focus();
                self.put_frame(n, view, scripts);
            }
        }
    }

    /// A page without scripts: the focus goes to the iframe whose page took it, and each is told.
    fn follow_frames_focus(&mut self) {
        if self.scripted || self.iframes.is_empty() {
            return;
        }
        while let Some(n) = self.frame_taking_focus() {
            self.doc.focus(&self.page, Some(n), false);
        }
        self.tell_frames_focus();
    }

    /// An iframe whose page gave itself the focus since the last call.
    pub(crate) fn frame_taking_focus(&mut self) -> Option<usize> {
        self.iframes.iter_mut().find_map(|(&n, f)| f.view.as_mut().is_some_and(|v| std::mem::take(&mut v.takes_focus)).then_some(n))
    }

    /// A typed character while an iframe of the page has the focus: its page's.
    pub(crate) fn iframe_text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
        self.follow_frames_focus();
        let Some((n, mut view, mut scripts)) = self.focused_frame() else { return false };
        let taken = scripts.as_mut().is_some_and(|s| std::mem::take(&mut s.swallow_char) || s.hear(&mut view, Input::Text(codepoint)));
        if !taken {
            view.text(host, codepoint);
        }
        self.put_frame(n, view, scripts);
        true
    }

    /// What an input method did while an iframe of the page has the focus: its page's.
    pub(crate) fn iframe_compose(&mut self, host: &mut dyn Host, c: &crate::composing::Composing) -> bool {
        let Some((n, mut view, mut scripts)) = self.focused_frame() else { return false };
        if !scripts.as_mut().is_some_and(|s| crate::session::script_compose(s.world.as_mut(), &mut s.scripts, &mut view, c)) {
            view.compose(host, c);
        }
        self.put_frame(n, view, scripts);
        true
    }

    /// What `ask` says of the page of the iframe that has the focus; None when none has it.
    pub(crate) fn in_focused_frame<T>(&mut self, ask: impl FnOnce(&mut View) -> T) -> Option<T> {
        let (n, mut view, scripts) = self.focused_frame()?;
        let said = ask(&mut view);
        self.put_frame(n, view, scripts);
        Some(said)
    }

    /// What `ask` says of the page of the iframe under a point of the window, given that point in its view, with the place
    /// of the iframe's own scroll to take from what it answers; None when none is there.
    pub(crate) fn in_frame_at<T>(&mut self, at: (f32, f32), ask: impl FnOnce(&mut View, (f32, f32)) -> T) -> Option<(T, f32)> {
        let n = self.frame_at(at.0, at.1)?;
        let (p, across) = (self.page_point(at.0, at.1), self.across(n));
        let mut view = self.iframes.get_mut(&n)?.view.take()?;
        let said = ask(&mut view, (p.0 + across, p.1));
        self.iframes.get_mut(&n)?.view = Some(view);
        Some((said, across))
    }

    /// The iframe with the focus and the caret in its page (a point of the window, as its view is laid out there).
    pub(crate) fn frame_text_caret(&mut self) -> Option<(usize, Option<crate::composing::TextCaret>)> {
        let (n, mut view, scripts) = self.focused_frame()?;
        let caret = view.text_caret();
        self.put_frame(n, view, scripts);
        Some((n, caret.map(|c| c.moved(-self.across(n), 0.0))))
    }

    /// Whether the page of an iframe on screen moves on its own (its scrolling, a drag in it).
    pub(crate) fn frames_animating(&self) -> bool {
        self.iframes.values().any(|f| f.drawn && f.view.as_ref().is_some_and(|v| v.animating()))
    }

    /// The soonest an iframe's page wants a frame (a caret's blink), or a turn for its scripts: a timer due, news of
    /// its workers or of its page's world through a port they share (`JsWorld::pending`: now). One that is not drawn wants
    /// no frame: only its own frame clears what its view waits for, so a canvas drawn in a hidden iframe (YouTube has one)
    /// stayed due for good, and its page went round some four thousand times a second, a core of the machine busy.
    /// (The iframes of its page have their turns with it, drawn or not: theirs count.)
    pub(crate) fn frames_wake_at(&self) -> Option<Instant> {
        let views = self.iframes.values().filter_map(|f| f.view.as_ref().and_then(|v| if f.drawn { v.wake_at() } else { v.frames_wake_at() }));
        let timers = self.iframes.values().filter_map(|f| f.scripts.as_ref().and_then(|s| s.scripts.next_wake()));
        let news = self
            .iframes
            .values()
            .any(|f| f.scripts.as_ref().is_some_and(|s| s.world.pending()) || f.started && f.coming.is_some() && f.to_start() || f.sent.is_some() || f.next.as_ref().is_some_and(Next::came))
            .then(Instant::now);
        let refreshes = self.iframes.values().filter_map(|f| f.refresh.as_ref().map(|(at, _)| *at));
        views.chain(timers).chain(news).chain(refreshes).min()
    }

    /// The iframes that run scripts of their own, in the order of the document: their pages' scripts and view given to
    /// `each`, asking the main process as theirs.
    fn each_scripted_frame(&mut self, mut each: impl FnMut(&mut FrameScripts, &mut View)) {
        self.here();
        let mut order: Vec<usize> = self.iframes.keys().copied().collect();
        order.sort_unstable();
        for n in order {
            let Some(f) = self.iframes.get_mut(&n) else { continue };
            if let (Some(s), Some(view)) = (f.scripts.as_mut(), f.view.as_mut()) {
                let asker = view.asker.clone();
                crate::electron::asked_by(&asker, || each(s, view));
            }
        }
    }

    /// `Scripts::hears_leaving`, of its iframes' pages and of those inside them.
    pub(crate) fn iframes_hear_leaving(&self) -> bool {
        self.iframes.values().any(|f| f.scripts.as_ref().zip(f.view.as_ref()).is_some_and(|(s, v)| s.scripts.hears_leaving(v)))
    }

    /// `Scripts::asked_to_go`, of its iframes' pages, then of those inside them.
    pub(crate) fn iframes_asked_to_go(&mut self) {
        self.each_scripted_frame(|s, view| s.scripts.asked_to_go(s.world.as_mut(), view, true));
    }

    /// `Scripts::page_left`, of its iframes' pages, then of those inside them.
    pub(crate) fn iframes_left(&mut self, until: Instant) {
        self.each_scripted_frame(|s, view| s.scripts.page_left(s.world.as_mut(), view, until));
    }

    /// Whether an iframe of this page (or of one inside it) still waits for its document: a page is loaded once its
    /// frames are, as Chromium's `did-finish-load` has it.
    pub fn frames_coming(&self) -> bool {
        self.iframes.values().any(|f| f.coming.is_some() || f.leaves() || f.view.as_ref().is_some_and(|v| v.frames_coming()))
    }

    /// Whether a picture of the page's elements or of their styles is still to come.
    pub(crate) fn awaits_pictures(&self) -> bool {
        self.page.live().is_some_and(crate::live::LiveStates::awaits_pictures)
    }

    /// Whether the pages of the page's iframes have loaded, but for the lazy ones not started yet.
    fn frames_loaded(&self) -> bool {
        let all = |n: usize| self.iframes.get(&n).map_or_else(|| self.page.nodes[n].iframe.as_deref().is_some_and(|i| i.lazy), Frame::loaded);
        (0..self.page.nodes.len()).filter(|&n| self.native_frame(n)).all(all)
    }

    /// Whether the page of iframe `n`, whose `src` is `source` (`srcdoc`: it has one) for its page's scripts, has loaded or
    /// never will. None for one this view does not have yet, or not as they do: what they changed is not in it yet.
    /// (`"0"`: not yet, `"1"`: it has, `"2"`: not known, `"3"`: it was answered nothing to show and has no `load`, `"4"`: not
    /// yet, but its document has come.)
    pub(crate) fn frame_loads(&self, n: usize, source: &str, srcdoc: bool) -> &'static str {
        if self.iframes.get(&n).is_some_and(|f| f.stays && f.coming.is_none() && !f.leaves()) {
            return "3";
        }
        // (Its record the page's still: one whose `src` changed since has the last one's document.)
        let record = self.page.nodes.get(n).and_then(|node| node.iframe.as_deref());
        let come = |f: &Frame| f.web.is_some() && f.coming.is_none() && !f.leaves() && record.is_some_and(|r| same_page(&f.iframe, r));
        match self.frame_loaded(n, source, srcdoc) {
            None => match record.filter(|r| !srcdoc && !self.native_frame(n) && says(r, source)).and_then(|r| without_page(r, crate::electron::network_page())) {
                None => "2",
                Some(true) => "1",
                Some(false) => "3",
            },
            Some(true) => "1",
            Some(false) if self.iframes.get(&n).is_some_and(come) => "4",
            Some(false) => "0",
        }
    }

    fn frame_loaded(&self, n: usize, source: &str, srcdoc: bool) -> Option<bool> {
        let iframe = self.page.nodes.get(n)?.iframe.as_deref().filter(|_| self.native_frame(n))?;
        if iframe.srcdoc.is_some() != srcdoc || !srcdoc && !says(iframe, source) {
            return None;
        }
        match self.iframes.get(&n) {
            // (On its way again since it loaded: still so for the turn that hears of it.)
            Some(f) => Some(same_page(&f.iframe, iframe) && (f.loaded() || f.told_loaded && self.turns <= f.loaded_at + 1)),
            None => iframe.lazy.then_some(false),
        }
    }

    /// Frame `f` had its turn: once its page has loaded, this one has another, whose `load` may wait for it.
    fn tell_loaded(&mut self, f: &mut Frame) {
        if !f.told_loaded && f.loaded() {
            (f.told_loaded, f.loaded_at) = (true, self.turns);
            self.wake_now();
        }
    }

    /// Whether the scripts of an iframe's page (or of one inside it) have a timer due within `within` (a capture waits
    /// for those, `Scripts::wakes_within`).
    pub fn frame_timers_due_within(&self, within: std::time::Duration) -> bool {
        self.iframes.values().any(|f| {
            f.coming.is_some()
                || f.leaves()
                || f.scripts.as_ref().is_some_and(|s| s.scripts.wakes_within(within))
                || f.view.as_ref().is_some_and(|v| v.frame_timers_due_within(within))
        })
    }

    /// Whether the fonts an iframe's page draws with changed since this was last asked (they are reported with the
    /// page's own, `Host::fonts_in_use`).
    pub(crate) fn take_frame_fonts_changed(&mut self) -> bool {
        let mut changed = false;
        for f in self.iframes.values_mut() {
            if let Some(v) = f.view.as_mut() {
                changed |= std::mem::take(&mut v.fonts_changed);
                changed |= v.take_frame_fonts_changed();
            }
        }
        changed
    }

    /// The fonts this page and its iframes' pages draw with.
    pub(crate) fn all_fonts(&self) -> Vec<(String, f32)> {
        let mut fonts = self.own_fonts.clone();
        for f in self.iframes.values() {
            if let Some(v) = &f.view {
                for font in v.all_fonts() {
                    if !fonts.contains(&font) {
                        fonts.push(font);
                    }
                }
            }
        }
        fonts
    }

    /// The page's iframes, taken before the page is compiled again (`give_frames` gives the new page those it still
    /// shows), by node.
    pub(crate) fn take_frames(&mut self) -> HashMap<usize, Frame> {
        std::mem::take(&mut self.iframes)
    }

    /// The iframes of the page before it was compiled again that this page still has showing the same page (the same
    /// element: `node_of` maps an old node to its new one), with their page, view and scroll; the others go.
    pub(crate) fn give_frames(&mut self, frames: HashMap<usize, Frame>, node_of: &dyn Fn(usize) -> Option<usize>) {
        for (old, mut f) in frames {
            // A frame whose iframe went, or shows another page now: kept until the next frame (`retired_frames`), as this
            // runs inside a script's call (a forced reflow), when its world cannot be freed.
            let Some(now) = node_of(old) else {
                self.retired_frames.push(f);
                continue;
            };
            let Some(iframe) = self.page.nodes.get(now).and_then(|n| n.iframe.as_deref()) else {
                self.retired_frames.push(f);
                continue;
            };
            if !same_page(iframe, &f.iframe) {
                // (Said, what changed only, never the address: an app's frame that goes blank tells why in its log.)
                if f.started {
                    eprintln!("an iframe's page is loaded again: {}", navigation(&f.iframe, iframe));
                }
                // (A javascript: address runs in the page it has, `send_frame`; one that no document is asked at leaves it.)
                let stays = without_page(iframe, crate::electron::network_page()) == Some(false);
                if (stays || iframe.source.as_deref().is_some_and(is_script) && iframe.srcdoc.is_none()) && f.view.is_some() {
                    f.shown = Some(f.record().clone());
                    f.iframe = iframe.clone();
                    f.stays |= stays;
                    self.iframes.insert(now, f);
                    continue;
                }
                // (Its page stays until the next one is there, and hears that it goes.)
                if is_native(iframe) && f.started && !iframe.webview {
                    f.iframe = iframe.clone();
                    let url = web_address(iframe).unwrap_or_default();
                    let go = Go { url, record: true, replace: !f.told_loaded, asker: self.asker.clone(), origin: self.origin.clone(), ..Default::default() };
                    f.sent = Some(go);
                    self.iframes.insert(now, f);
                    self.wake_now();
                    continue;
                }
                self.retired_frames.push(f);
                continue;
            }
            // The same page, changed in place as Chromium changes it. `scrolling` at once: its page compiled again for
            // it (its DOM, scripts and scroll kept; a page without scripts read again, as for a new size). Its
            // `sandbox` with its next navigation (HTML §4.8.5: the flags are taken when it navigates), so what it runs
            // now stays as it started. Its new `name` is its record's (its scripts' `window.name` stays the one it
            // started with).
            if iframe.no_scrolling != f.iframe.no_scrolling {
                if let Some(live) = f.scripts.as_mut().and_then(|s| s.scripts.live.as_mut()) {
                    live.set_frame_scrolling(iframe.no_scrolling);
                }
                if let Some(v) = f.view.as_mut() {
                    v.recompile_wanted = true;
                }
            }
            let scripts = f.iframe.scripts;
            f.iframe = iframe.clone();
            f.iframe.scripts = scripts;
            if let Some(v) = f.view.as_mut() {
                v.shadow_textures.share_returns(&self.shadow_textures);
            }
            self.iframes.insert(now, f);
        }
    }
}

fn inside(r: Rect, x: f32, y: f32) -> bool {
    x >= r.x && y >= r.y && x < r.x + r.w && y < r.y + r.h
}

/// Whether a frame is told nothing of the page around it: its origin is opaque (`opaque`, a `sandbox` without
/// `allow-same-origin`, the iframe record's flags 32 and 64), or its record does not say (None: an older bundle), or the
/// page around it is itself told nothing (`around_withheld`). An opaque origin learns nothing of the page that embeds it.
/// The C# host's `LilyFrameView.Withholds`.
/// The origin of a page at `href`, serialized as the HTML standard does (`scheme://host[:port]`, the scheme's default
/// port left out, a blob: address's its inner one's); "null" for an address of no origin of its own (a file's, about:,
/// data:), as a browser serializes those.
pub fn origin_of(href: &str) -> String {
    const NONE: &str = "null";
    let Some((scheme, rest)) = href.split_once(':') else { return NONE.into() };
    let scheme = scheme.to_ascii_lowercase();
    if scheme == "blob" {
        return origin_of(rest);
    }
    let default = match scheme.as_str() {
        "http" | "ws" => 80,
        "https" | "wss" => 443,
        "ftp" => 21,
        _ => return NONE.into(),
    };
    let Some(rest) = rest.strip_prefix("//") else { return NONE.into() };
    let authority = rest.split(['/', '?', '#', '\\']).next().unwrap_or("");
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = match host_port.strip_prefix('[') {
        Some(v6) => match v6.split_once(']') {
            Some((h, p)) => (format!("[{h}]"), p.strip_prefix(':')),
            None => return NONE.into(),
        },
        None => match host_port.rsplit_once(':') {
            Some((h, p)) => (h.to_owned(), Some(p)),
            None => (host_port.to_owned(), None),
        },
    };
    if host.is_empty() || host == "[]" {
        return NONE.into();
    }
    let host = host.to_ascii_lowercase();
    match port.filter(|p| !p.is_empty()).map(str::parse::<u16>) {
        None => format!("{scheme}://{host}"),
        Some(Ok(p)) if p == default => format!("{scheme}://{host}"),
        Some(Ok(p)) => format!("{scheme}://{host}:{p}"),
        Some(Err(_)) => NONE.into(),
    }
}

/// Whether postMessage's target origin (as the bridge gives it: '*', '/' for the sender's own, an origin serialized)
/// lets a message from a page of origin `from` reach one of origin `to` ("" for an opaque one, which only '*' reaches).
pub fn target_matches(target: &str, from: &str, to: &str) -> bool {
    match target {
        "*" => true,
        "/" => !from.is_empty() && from == to,
        _ => !to.is_empty() && target == to,
    }
}

/// An origin as a message event says it (`event.origin`): an opaque one's "null".
pub fn serialized(origin: &str) -> &str {
    if origin.is_empty() { "null" } else { origin }
}

/// What the sandboxes a page is in take from it: its origin (none without allow-same-origin) and its scripts (none without
/// allow-scripts). A sandbox holds for all that is within its page (HTML §7.1.5): a page of the site put there by what the
/// site had kept apart was the site's again, and read it. `kept`: what else (`Sandbox::kept`), 0 in no sandbox.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sandboxed {
    pub opaque: bool,
    pub scriptless: bool,
    pub kept: u8,
}

impl Sandboxed {
    /// Those of `iframe`'s page, in a page they hold for already.
    fn with(self, iframe: &Iframe) -> Sandboxed {
        // (A record that has a sandbox and not what it keeps, or none that says, is an older bundle's: all of it.)
        let own = if iframe.kept == 0 && (iframe.opaque != Some(false) || !iframe.scripts) { u8::MAX } else { iframe.kept };
        // (The window's page: what the stricter of the two says. The rest: what either does.)
        let top = (self.kept & Sandbox::TOP).max(own & Sandbox::TOP);
        Sandboxed {
            opaque: self.opaque || iframe.opaque == Some(true),
            scriptless: self.scriptless || !iframe.scripts,
            kept: (self.kept | own) & (Sandbox::NO_FORMS | Sandbox::NO_POPUPS) | top,
        }
    }
}

/// Whether a frame's origin is opaque: its record says so (a `sandbox` without `allow-same-origin`, a data: URL's
/// document), or does not say (an older bundle), as `Frame::opaque`.
pub(crate) fn is_opaque(opaque: Option<bool>) -> bool {
    opaque != Some(false)
}

pub(crate) fn withholds(around_withheld: bool, opaque: Option<bool>) -> bool {
    around_withheld || is_opaque(opaque)
}

#[cfg(test)]
mod withholds_tests {
    #[test]
    fn a_frame_is_told_nothing_unless_its_origin_is_known_not_opaque_and_the_page_around_it_is_told() {
        assert!(!super::withholds(false, Some(false)));
        assert!(super::withholds(false, Some(true)));
        assert!(super::withholds(false, None), "an older record, which does not say: closed");
        assert!(super::withholds(true, Some(false)), "within a frame told nothing");
    }

    #[test]
    fn a_frame_navigates_for_what_it_shows_only_and_its_log_says_which_part_changed_without_the_address() {
        use crate::page::Iframe;
        let of = |src: &str| Iframe { source: Some(src.into()), url: Some(src.into()), scripts: true, ..Default::default() };
        let a = of("https://x.example/f?k=1#a");
        let changed = |b: &Iframe| (!super::same_page(&a, b)).then(|| super::navigation(&a, b));
        assert_eq!(changed(&Iframe { name: Some("n".into()), no_scrolling: true, scripts: false, ..a.clone() }), None);
        assert_eq!(changed(&of("https://x.example/f?k=1#b")), Some("its src's fragment changed"));
        assert_eq!(changed(&of("https://x.example/f?k=2#a")), Some("its src's query changed"));
        assert_eq!(changed(&of("https://y.example/f?k=1#a")), Some("its src changed"));
        assert_eq!(changed(&Iframe { srcdoc: Some("<p>".into()), ..a.clone() }), Some("its srcdoc changed"));
        assert_eq!(changed(&Iframe { webview: true, ..a.clone() }), Some("it is shown by another view"));
        assert_eq!(changed(&Iframe { url: None, ..a.clone() }), Some("what its src names changed"));
    }
}

#[cfg(test)]
mod data_tests {
    use super::{Frame, FrameSite, Sandboxed, data_document, data_kind, is_native, may_name, opaque_of, sent_to, without_page};
    use crate::page::Iframe;

    #[test]
    fn a_window_has_so_many_iframes() {
        let framed = super::Framed::default();
        let mut held: Vec<_> = (0..1000).map(|_| framed.one().expect("one more")).collect();
        assert!(framed.one().is_none());
        // (One gone gives its place back.)
        held.pop();
        assert!(framed.one().is_some());
    }

    #[test]
    fn a_page_is_told_from_another_by_its_address_but_its_fragment() {
        let at = |href: &str| super::shown_at(href).map(|a| a.to_string());
        assert_eq!(at("http://a.test/x?q#one").as_deref(), Some("http://a.test/x?q"));
        assert_eq!((at("about:srcdoc"), at("About:blank#x"), at("")), (None, None, None));
    }

    /// Chromium 152's answers, asked of it for an iframe written in a page of the web, put in by a script, and sent on.
    #[test]
    fn an_address_that_gives_no_page_has_a_load_or_none() {
        let of = |source: &str| without_page(&Iframe { source: Some(source.into()), ..Default::default() }, true);
        for none in ["nowhere://at/all", "nowhere:", "mailto:a@b.test", "tel:12", "file:///etc/hosts", "ftp://127.0.0.1/a", "chrome://version", "view-source:http://a.test/", " Tel:12"] {
            assert_eq!(of(none), Some(false), "{none}");
        }
        for loads in ["data:image/gif;base64,R0lG", "data:text/plain,a", "about:foo", "javascript:void 0", "ws://a.test/", "http://"] {
            assert_eq!(of(loads), Some(true), "{loads}");
        }
        for unsaid in ["", "/a:b", "a b:c", "1a:b", "page.html"] {
            assert_eq!(of(unsaid), None, "{unsaid}");
        }
        // (The platform's web view shows those in a page that is not from the web; and a page of ours is no such address.)
        let web = Iframe { source: Some("https://a.test/".into()), url: Some("https://a.test/".into()), ..Default::default() };
        assert_eq!(without_page(&web, false), None);
        assert_eq!(of("data:text/html,a"), None);
    }

    /// A page of this disk may send its iframe to another of its folder's files, and to none beside it; one of the web to none.
    #[test]
    fn an_iframe_is_sent_to_its_sites_files_alone() {
        let folder = std::env::temp_dir().join(format!("lfh-sent-{}", std::process::id()));
        std::fs::create_dir_all(folder.join("site")).unwrap();
        std::fs::write(folder.join("site/next.html"), "<p>next").unwrap();
        std::fs::write(folder.join("beside.html"), "<p>beside").unwrap();
        let root = std::fs::canonicalize(folder.join("site")).unwrap().to_string_lossy().into_owned();
        // (Windows says it `\\?\C:\…`, which no address is written as.)
        let root = root.trim_start_matches(r"\\?\").to_owned();
        let address = format!("file:///{}", root.replace('\\', "/").trim_start_matches('/'));
        let site = FrameSite { root: root.clone(), directory: root };
        let sent = |url: &str, site: Option<&FrameSite>| sent_to(&Iframe { source: Some("first.html".into()), ..Default::default() }, url, site);
        let next = format!("{address}/next.html?a#b");
        let there = sent(&next, Some(&site));
        assert!(there.file.as_deref().is_some_and(|f| f.ends_with("next.html")) && is_native(&there), "{there:?}");
        assert_eq!(there.source.as_deref(), Some(&*next));
        assert_eq!(sent(&next, None).file, None);
        for other in [format!("{address}/../beside.html"), format!("{address}/none.html"), "file:///etc/hosts".into(), "about:blank".into(), "data:text/html,x".into()] {
            assert_eq!(sent(&other, Some(&site)).file, None, "{other}");
        }
        assert!(may_name("null", &next) && may_name("null", "app://host/x.html") && may_name("app://host", "app://host/x.html"));
        for (origin, url) in [("https://page.test", &*next), ("https://page.test", "app://host/x.html"), ("", &*next), ("app://host", "FILE:///x")] {
            assert!(!may_name(origin, url), "{origin:?} to {url}");
        }
        std::fs::remove_dir_all(&folder).unwrap();
    }

    fn of(src: &str) -> Iframe {
        Iframe { source: Some(src.into()), opaque: Some(false), ..Default::default() }
    }

    #[test]
    fn a_data_src_of_html_is_a_page_of_ours_of_an_opaque_origin() {
        for (src, kind) in [
            ("data:text/html,<p>hi", Some(false)),
            ("DATA:Text/HTML;charset=utf-8,<p>hi", Some(false)),
            ("data:text/html;base64,PHA+aGk=", Some(false)),
            ("data:application/xhtml+xml,<p xmlns='http://www.w3.org/1999/xhtml'>hi</p>", Some(true)),
            ("data:,hi", None),
            ("data:text/plain,hi", None),
            ("data:image/png;base64,AA", None),
            ("data:text/html", None),
            ("about:blank", None),
        ] {
            assert_eq!(data_kind(&of(src)), kind, "{src}");
            assert_eq!(is_native(&of(src)), kind.is_some(), "{src}");
        }
        assert_eq!(opaque_of(&of("data:text/html,x")), Some(true), "whatever its sandbox says");
        assert_eq!(opaque_of(&of("frame.html")), Some(false));
        // A srcdoc, a file or an address wins over the data: src; a web view's is the host's.
        assert_eq!(data_kind(&Iframe { srcdoc: Some("x".into()), ..of("data:text/html,y") }), None);
        assert_eq!(data_kind(&Iframe { webview: true, ..of("data:text/html,y") }), None);
    }

    /// An iframe that loaded and goes elsewhere shows its next document once the scripts of the page around it had their turn
    /// since: they hear of a `load` for each of its documents. At once around it when it runs none.
    #[test]
    fn an_iframe_goes_on_once_its_load_was_heard() {
        let dir = std::env::temp_dir().join(format!("lf-goes-on-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body><iframe src='child.html' width=200 height=100></iframe>").unwrap();
        std::fs::write(dir.join("child.html"), "<!doctype html><body>child").unwrap();
        let folder = dir.to_string_lossy().into_owned();
        for scripted in [false, true] {
            let mut opened = crate::open_site(&folder, "index.html", 400.0, 300.0, None).unwrap();
            let view = &mut opened.view;
            view.frame_site = Some(super::FrameSite { root: folder.clone(), directory: folder.clone() });
            view.scripted = scripted;
            let draw = |view: &mut crate::view::View| {
                view.frame(&mut crate::test_host::FakeHost, &mut crate::draw::DrawList::new(), crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
                let f = view.iframes.values().next().unwrap();
                (f.told_loaded, f.leaves())
            };
            assert_eq!(draw(view), (true, false));
            view.iframes.values_mut().next().unwrap().sent = Some(super::Go { url: "about:blank".into(), ..Default::default() });
            assert_eq!(draw(view).1, scripted);
            assert_eq!(draw(view).1, scripted, "a frame is no turn of its scripts");
            view.turns += 1;
            assert!(!draw(view).1);
            // Loaded and gone in one turn of its own: that `load` is heard as well.
            let n = *view.iframes.keys().next().unwrap();
            let f = view.iframes.get_mut(&n).unwrap();
            f.told_loaded = false;
            f.view.as_mut().unwrap().goes.push(super::Routed { up: 0, down: Vec::new(), go: super::Go { url: "data:text/html,<p>there".into(), ..Default::default() } });
            draw(view);
            assert_eq!(draw(view), (true, scripted));
            if scripted {
                view.turns += 1;
                assert_eq!(view.frame_loads(n, "child.html", false), "1");
                assert!(!draw(view).1);
            }
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// The page around an iframe reads the document that iframe shows, asked for once for both, also when its own page has
    /// sent it elsewhere since (in the turn of its `load`); a new `src` alone makes it another.
    #[test]
    fn a_document_on_its_way_out_is_not_asked_for_again() {
        let dir = std::env::temp_dir().join(format!("lf-asked-once-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), "<!doctype html><body><iframe src='child.html' width=200 height=100></iframe>").unwrap();
        std::fs::write(dir.join("child.html"), "<!doctype html><body>child").unwrap();
        let folder = dir.to_string_lossy().into_owned();
        let mut opened = crate::open_site(&folder, "index.html", 400.0, 300.0, None).unwrap();
        let view = &mut opened.view;
        view.frame_site = Some(super::FrameSite { root: folder.clone(), directory: folder.clone() });
        view.frame(&mut crate::test_host::FakeHost, &mut crate::draw::DrawList::new(), crate::draw::Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
        let n = *view.iframes.keys().next().unwrap();
        let address = "https://page.test/child.html";
        let frame = crate::electron::WebFrame { id: 7, url: address.into(), root: folder.clone(), policy: 0, policies: String::new() };
        let shown = crate::electron::LoadedFrame { frame, file: "child.html".into(), root: folder.clone(), base: folder.clone(), status: 200, referrer: String::new(), posted: false };
        for (record, once) in [(None, true), (Some(false), true), (Some(true), false)] {
            let f = view.iframes.get_mut(&n).unwrap();
            (f.web, f.opaque, f.read) = (Some(shown.clone()), Some(false), false);
            f.sent = record.map(|record| super::Go { url: "https://page.test/next".into(), record, ..Default::default() });
            // (Asked for, it is refused here: no main process answers.)
            let read = view.frame_document(Some(n), address, "child.html", "", 0).expect("an answer");
            assert_eq!(read.map(|w| w.frame.id).ok(), once.then_some(7), "{record:?}");
            assert_eq!(view.iframes[&n].read, once, "{record:?}");
        }
        std::fs::remove_dir_all(&dir).ok();
    }

    /// A sandbox holds for the pages within its page, however deep: their origin is opaque and they run nothing where it
    /// says so, whatever their own iframe allows. A data: URL's page is of an opaque origin by itself: one within it with
    /// an address has that address's.
    #[test]
    fn a_sandbox_holds_for_the_pages_within_its_page() {
        let sandboxed = |opaque, scripts| Iframe { opaque: Some(opaque), scripts, ..of("https://a.example/") };
        let within = |around: Sandboxed, iframe: Iframe| {
            let f = Frame::new(iframe, around);
            (f.opaque, f.sandboxed)
        };
        let none = Sandboxed::default();
        assert_eq!(within(none, sandboxed(false, true)), (Some(false), none));
        let (opaque, scripts_only) = within(none, sandboxed(true, true));
        assert_eq!((opaque, scripts_only), (Some(true), Sandboxed { opaque: true, scriptless: false, kept: 15 }));
        assert_eq!(within(scripts_only, sandboxed(false, true)), (Some(true), scripts_only), "a page of a site in a sandboxed one");
        let (opaque, origin_only) = within(none, sandboxed(false, false));
        assert_eq!((opaque, origin_only), (Some(false), Sandboxed { opaque: false, scriptless: true, kept: 15 }));
        assert!(within(origin_only, sandboxed(false, true)).1.scriptless);
        assert_eq!(within(origin_only, sandboxed(true, true)).1, Sandboxed { opaque: true, scriptless: true, kept: 15 });
        let data = Iframe { scripts: true, ..of("data:text/html,x") };
        assert_eq!(within(none, data), (Some(true), none));
        // Whether it may send the window elsewhere: the stricter of the two; its forms and other windows: kept by either.
        let kept = |around: u8, own: u8| {
            let iframe = Iframe { kept: own, ..sandboxed(false, true) };
            within(Sandboxed { kept: around, ..none }, iframe).1.kept
        };
        assert_eq!([kept(0, 0), kept(1, 2), kept(2, 1), kept(1, 0), kept(1, 3), kept(0, 1)], [0, 2, 2, 1, 3, 1]);
        assert_eq!(kept(1 | super::Sandbox::NO_FORMS, 1 | super::Sandbox::NO_POPUPS), 1 | super::Sandbox::NO_FORMS | super::Sandbox::NO_POPUPS);
    }

    #[test]
    fn a_data_documents_text_is_decoded_without_its_fragment() {
        assert_eq!(data_document(&of("data:text/html,<p>a%20b%23c</p>#frag")).as_deref(), Some("<p>a b#c</p>"));
        assert_eq!(data_document(&of("data:text/html;base64,PHA+aGk8L3A+")).as_deref(), Some("<p>hi</p>"));
    }
}

#[cfg(test)]
mod origin_tests {
    use super::{origin_of, serialized, target_matches};

    #[test]
    fn an_address_has_the_origin_a_browser_serializes() {
        for (href, origin) in [
            ("https://Example.COM/a/b?c#d", "https://example.com"),
            ("https://example.com:443/", "https://example.com"),
            ("http://example.com:80", "http://example.com"),
            ("http://example.com:8080/x", "http://example.com:8080"),
            ("https://user:pw@example.com:8443/", "https://example.com:8443"),
            ("http://[::1]:3000/", "http://[::1]:3000"),
            ("blob:https://example.com/uuid", "https://example.com"),
            ("file:///C:/site/index.html", "null"),
            ("about:srcdoc", "null"),
            ("data:text/html,hi", "null"),
            ("https://example.com:notaport/", "null"),
            ("https:///nohost", "null"),
            ("not an address", "null"),
        ] {
            assert_eq!(origin_of(href), origin, "{href}");
        }
    }

    #[test]
    fn a_target_origin_lets_a_message_through_to_its_origin_only() {
        assert!(target_matches("*", "", ""), "'*' reaches even an opaque page");
        assert!(target_matches("/", "https://a.example", "https://a.example"));
        assert!(!target_matches("/", "https://a.example", "https://b.example"));
        assert!(!target_matches("/", "", ""), "an opaque origin is no page's but its own");
        assert!(target_matches("https://a.example", "null", "https://a.example"));
        assert!(!target_matches("https://a.example", "null", "https://a.example:8443"));
        assert!(target_matches("null", "null", "null"), "file: pages, as LilyFrame's origins have them");
        assert!(!target_matches("null", "null", ""), "an opaque page is not reached by name");
        assert_eq!((serialized(""), serialized("https://a.example")), ("null", "https://a.example"));
    }
}
