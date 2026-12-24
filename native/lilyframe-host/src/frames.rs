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
use crate::input::{Pointer, PointerKind};
use crate::page::Iframe;
use crate::scripts::{JsWorld, Scripts};
use crate::session::Input;
use crate::view::{Host, View};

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
            budget: None,
            web: None,
            coming: None,
            web_loaded: false,
            read: false,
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

impl View {
    /// Whether node `n` is an iframe showing a page of ours.
    pub(crate) fn native_frame(&self, n: usize) -> bool {
        self.page.nodes[n].iframe.as_deref().is_some_and(is_native)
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
        if self.iframe_nodes.is_none() {
            self.iframe_nodes = Some((0..self.page.nodes.len()).filter(|&n| self.native_frame(n)).collect());
        }
        let nodes = self.iframe_nodes.clone().unwrap_or_default();
        let list = nodes
            .iter()
            .map(|&n| {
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
        self.frame_serials = self.frame_serials.drain().filter_map(|(n, s)| node_of(n).map(|p| (p, s))).collect();
        self.frames_listed = false;
    }

    /// The messages waiting for frame `n`'s world given to it, and what its page posted out taken (before and after its
    /// turn).
    fn exchange_messages(&mut self, n: usize, f: &mut Frame) {
        if f.scripts.is_some() {
            self.seat_frame(n, f);
        }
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
        // (A page drawn to be held, its scripts running: its iframes as they were last drawn, nothing of them run.)
        if self.hold.is_some() {
            if let Some(view) = self.iframes.get_mut(&n).and_then(|f| f.view.as_mut())
                && view.frames > 0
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
        let (shown, bounds) = (list.on_screen(content), self.screen_bounds);
        let top = self.frame_place.map_or(bounds, |p| p.top);
        // (Edges that touch meet, as the observers' intersection has it; None when they do not.)
        let meet = |a: Rect, b: Rect| {
            let (x0, y0, x1, y1) = (a.x.max(b.x), a.y.max(b.y), a.right().min(b.right()), a.bottom().min(b.bottom()));
            (x1 >= x0 && y1 >= y0).then(|| Rect::new(x0, y0, x1 - x0, y1 - y0))
        };
        // (A clip of no area hides it: nested clips that miss each other leave one, clamped where they would meet.)
        let clip = Some(list.current_clip().unwrap_or(bounds)).filter(|c| c.w > 0.0 && c.h > 0.0).and_then(|c| meet(c, bounds));
        let place = crate::view::FramePlace {
            origin: (shown.x, shown.y),
            visible: clip.and_then(|clip| meet(shown, clip)).filter(|_| content.w > 0.0 && content.h > 0.0),
            top,
        };
        // (None for one told nothing of the page around it: `withholds`.)
        let place = (!self.withholds(&f)).then_some(place);
        self.place_frame(&mut f, place);
        // Out of the view (scrolled away), or empty: not drawn.
        let seen = content.intersect(&self.bounds);
        f.drawn = content.w > 0.0 && content.h > 0.0 && seen.w > 0.0 && seen.h > 0.0;
        if f.drawn {
            if f.to_start() {
                self.start_or_wait(n, &mut f);
            }
            self.exchange_messages(n, &mut f);
            self.draw_frame(host, list, n, &mut f, scale);
            self.exchange_messages(n, &mut f);
        } else if f.started || content.w <= 0.0 || content.h <= 0.0 || !self.waits_to_be_near(&f.iframe, true, content) {
            // Just out of the view (within the paint's margin, so not undrawn either): it loads, and its scripts go on, as
            // an undrawn frame does (`load_undrawn_frames`), its observers seeing it out of sight (Edge 158 tells them). Of
            // no size (0 by 0: a frame that only does work) too, nothing of it shown.
            self.run_undrawn(n, &mut f, scale);
        }
        self.iframes.insert(n, f);
    }

    pub(crate) fn draw_frame(&mut self, host: &mut dyn Host, list: &mut DrawList, n: usize, f: &mut Frame, scale: f32) {
        // Its CSS animations' and transitions' events of the last frame, to its scripts (dropped without any); then its
        // timers due, and what its scripts changed compiled (its scroll kept), before it is drawn.
        if let Some(view) = f.view.as_mut() {
            let events = view.take_css_events();
            if let Some(s) = f.scripts.as_mut() {
                s.scripts.css_events(s.world.as_mut(), view, &events);
            }
        }
        if let Some(view) = f.view.as_mut() {
            (view.motion_clock, view.motion_virtual_clock) = (Some(self.motion_now()), self.motion_virtual_clock);
        }
        f.beat_as(self.frame_step);
        f.pump();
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
        if waited && f.coming.is_none() {
            self.wake_now();
        }
    }

    /// The frame's page compiled for its content box and a view made for it (laid out when it is drawn), its scripts
    /// run when it has any and may run them.
    pub(crate) fn start_frame(&self, n: usize, f: &mut Frame) {
        f.started = true;
        f.view = None;
        f.scripts = None;
        let Some(site) = &self.frame_site else {
            f.error = Some("the page's site is not known: its iframes' pages cannot be found".into());
            return;
        };
        let (w, h) = (f.content.w as f64, f.content.h as f64);
        // Its share of the page's MathML assembly glyphs, under the key it keeps.
        let budget = f.budget.get_or_insert_with(|| (self.math_budget.clone(), self.math_budget.key())).clone();
        let iframe = &f.iframe;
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
                    f.error = Some(format!("{address}: {e}"));
                    return;
                }
            }
        }
        let iframe = &f.iframe;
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
                    view.origin = self.origin.clone();
                }
                view.parent_origin = Some(self.origin.clone());
                // (What it is told of the pages around it: `document.referrer`, `location.ancestorOrigins`. Told nothing, a
                // game asked for by its own site's page took itself for stolen and did not start.)
                view.ancestors = std::iter::once(serialized(&self.origin).to_owned()).chain(self.ancestors.iter().cloned()).collect();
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
                view.top_view = Some(self.top_view_for(!view.frame_withheld, &view.origin));
                // Its shadows' textures are given back by this page's frame, never in the middle of one.
                view.shadow_textures.share_returns(&self.shadow_textures);
                view.doc.fonts.share_loaded(&self.doc.fonts);
                view.frame_site = Some(FrameSite { root: live.root().to_string(), directory: live.directory().to_string() });
                view.worlds = self.worlds.clone();
                view.froglet_worlds = self.froglet_worlds.clone();
                (view.math_budget, view.math_budget_key) = budget;
                f.error = None;
                // (A page whose logic is Froglet runs it, natively, in a world of its own when the host gives one, and
                // never in a JS world: as the window's page.)
                let froglet = opened.dom.as_ref().is_some_and(|d| d.document.contains(crate::froglet::SCRIPT_TYPE));
                let runs = f.iframe.scripts && !f.sandboxed.scriptless;
                let world = match (&opened.dom, &self.worlds, &self.froglet_worlds) {
                    (Some(dom), _, Some(make)) if runs && froglet && f.web.is_none() => make(dom, live.root()),
                    (Some(dom), Some(worlds), _) if runs && !froglet && dom.has_scripts() => worlds(),
                    _ => None,
                };
                if let (Some(mut world), Some(dom)) = (world, opened.dom.as_ref()) {
                    let name = f.iframe.name.clone().unwrap_or_default();
                    let asker = view.asker.clone();
                    let scripts = crate::electron::asked_by(&asker, || match &f.web {
                        // (Its world asks the main process for its files, fetches and cookies as its frame's.)
                        Some(web) => Scripts::start_web_frame(world.as_mut(), &mut view, dom, (w, h), Some(live), &name, web.frame.clone()),
                        None => Scripts::start_named(world.as_mut(), &mut view, dom, &[], (w, h), Some(live), &name),
                    });
                    f.scripts = Some(FrameScripts { world, scripts, pending_move: None, at: (0.0, 0.0), swallow_char: false });
                }
                f.view = Some(Box::new(view));
                // (Its document up and its scripts run: Electron's did-frame-finish-load, once for the document.)
                if let Some(web) = f.web.as_ref().filter(|_| !f.web_loaded) {
                    crate::electron::frame_loaded(web.frame.id);
                    f.web_loaded = true;
                }
            }
            Err(e) => f.error = Some(e),
        }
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
        if let Some(f) = node.and_then(|n| self.iframes.get_mut(&n)).filter(|f| f.iframe.source.as_deref() == Some(source)).filter(shown) {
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
                    Err(e) => f.error = Some(format!("{address}: {e}")),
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
            let boxed = self.doc.box_of(n);
            let content = match &boxed {
                Some(b) => {
                    let (w, h) = (b.width.max(0.0) as f32, b.height.max(0.0) as f32);
                    let border = Rect::new(self.bounds.x + b.x as f32, self.bounds.y + b.y as f32 + self.shift(Some(n)), w, h);
                    let c = snap(self.content_box(border, n), scale);
                    Rect::new(c.x, c.y, c.w.max(0.0), c.h.max(0.0))
                }
                None => Rect::new(self.bounds.x, self.bounds.y, 0.0, 0.0),
            };
            let mut f = match self.iframes.remove(&n) {
                Some(f) => f,
                None => {
                    let Some(iframe) = self.page.nodes[n].iframe.as_deref() else { continue };
                    // (The scene has an item for one of `display: none`, at the page's corner: its boxes tell.)
                    if iframe.lazy && self.waits_to_be_near(iframe, self.doc.read_box(n).is_some(), content) {
                        continue;
                    }
                    Frame::new(iframe.clone(), self.sandboxed)
                }
            };
            f.content = content;
            f.drawn = false;
            // Not drawn: nothing of it shows in the top page (its observers with the implicit root see nothing), its own
            // viewport not taken for the top one's; none for one told nothing (`withholds`).
            let place = crate::view::FramePlace { origin: (content.x, content.y), visible: None, top: self.frame_place.map_or(self.screen_bounds, |p| p.top) };
            let place = (!self.withholds(&f)).then_some(place);
            self.place_frame(&mut f, place);
            self.run_undrawn(n, &mut f, scale);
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
    fn place_frame(&self, f: &mut Frame, place: Option<crate::view::FramePlace>) {
        f.place = place;
        let told = !self.withholds(f);
        if let Some(v) = f.view.as_mut() {
            v.frame_place = place;
            v.top_view = Some(self.top_view_for(told, &v.origin));
        }
    }

    /// `View::top_view` of an iframe's page of this origin, `told` where it is or not (`withholds`).
    fn top_view_for(&self, told: bool, origin: &str) -> (Rect, bool) {
        let (view, margin) = self.top_view.unwrap_or((self.bounds, true));
        (view, margin && told && origin == self.origin)
    }

    /// The turn of a frame that is not drawn: it loads, its scripts go on (their timers, what they change compiled), its
    /// messages with them, and so do the iframes of its page.
    fn run_undrawn(&mut self, n: usize, f: &mut Frame, scale: f32) {
        if f.to_start() {
            self.start_or_wait(n, f);
        }
        self.exchange_messages(n, f);
        f.beat_as(self.frame_step);
        f.pump();
        self.exchange_messages(n, f);
        let content = f.content;
        if let Some(v) = f.view.as_mut() {
            let asker = v.asker.clone();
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
        if self.iframes.is_empty() {
            return false;
        }
        let mut target = self.pointer_frame;
        if target.is_none()
            && let Some(over) = self.deepest_at(local.0, local.1)
            && let Some(f) = self.iframes.get(&over)
            && inside(f.content, e.x, e.y)
        {
            target = Some(over);
        }
        if let Some(left) = self.hover_frame
            && Some(left) != target
        {
            self.frame_left(left);
        }
        let Some(n) = target else { return false };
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
        self.cursor = view.cursor;
        // (Its page's cursor followed at each frame while the pointer stays over it: `update_cursor`.)
        self.put_frame(n, view, scripts);
        if e.kind == PointerKind::Up && e.button == 0 {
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
            self.deepest_at(local.0, local.1).filter(|over| self.iframes.get(over).is_some_and(|f| inside(f.content, p.0, p.1)))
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
                let c = f.content;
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
        self.frame_at(x, y).is_some()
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

    fn put_frame(&mut self, n: usize, view: Box<View>, scripts: Option<FrameScripts>) {
        if let Some(f) = self.iframes.get_mut(&n) {
            f.view = Some(view);
            f.scripts = scripts;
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
        let Some((n, mut view, mut scripts)) = self.focused_frame() else { return false };
        let taken = scripts.as_mut().is_some_and(|s| {
            let taken = s.hear(&mut view, Input::Key(key, action, mods, None, true));
            s.swallow_char = taken && action != crate::input::keys::RELEASE;
            taken
        });
        if !taken {
            view.key(host, key, action, mods);
        }
        self.put_frame(n, view, scripts);
        true
    }

    /// A typed character while an iframe of the page has the focus: its page's.
    pub(crate) fn iframe_text(&mut self, host: &mut dyn Host, codepoint: u32) -> bool {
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

    /// The iframe with the focus and the caret in its page (a point of the window, as its view is laid out there).
    pub(crate) fn frame_text_caret(&mut self) -> Option<(usize, Option<crate::composing::TextCaret>)> {
        let (n, mut view, scripts) = self.focused_frame()?;
        let caret = view.text_caret();
        self.put_frame(n, view, scripts);
        Some((n, caret))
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
            .any(|f| f.scripts.as_ref().is_some_and(|s| s.world.pending()) || f.started && f.coming.is_some() && f.to_start())
            .then(Instant::now);
        views.chain(timers).chain(news).min()
    }

    /// The iframes that run scripts of their own, in the order of the document: their pages' scripts and view given to
    /// `each`, asking the main process as theirs.
    fn each_scripted_frame(&mut self, mut each: impl FnMut(&mut FrameScripts, &mut View)) {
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
        self.iframes.values().any(|f| f.coming.is_some() || f.view.as_ref().is_some_and(|v| v.frames_coming()))
    }

    /// Whether the scripts of an iframe's page (or of one inside it) have a timer due within `within` (a capture waits
    /// for those, `Scripts::wakes_within`).
    pub fn frame_timers_due_within(&self, within: std::time::Duration) -> bool {
        self.iframes.values().any(|f| {
            f.coming.is_some()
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
/// site had kept apart was the site's again, and read it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Sandboxed {
    pub opaque: bool,
    pub scriptless: bool,
}

impl Sandboxed {
    /// Those of `iframe`'s page, in a page they hold for already.
    fn with(self, iframe: &Iframe) -> Sandboxed {
        Sandboxed { opaque: self.opaque || iframe.opaque == Some(true), scriptless: self.scriptless || !iframe.scripts }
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
    use super::{Frame, Sandboxed, data_document, data_kind, is_native, opaque_of};
    use crate::page::Iframe;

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
        assert_eq!((opaque, scripts_only), (Some(true), Sandboxed { opaque: true, scriptless: false }));
        assert_eq!(within(scripts_only, sandboxed(false, true)), (Some(true), scripts_only), "a page of a site in a sandboxed one");
        let (opaque, origin_only) = within(none, sandboxed(false, false));
        assert_eq!((opaque, origin_only), (Some(false), Sandboxed { opaque: false, scriptless: true }));
        assert!(within(origin_only, sandboxed(false, true)).1.scriptless);
        assert_eq!(within(origin_only, sandboxed(true, true)).1, Sandboxed { opaque: true, scriptless: true });
        let data = Iframe { scripts: true, ..of("data:text/html,x") };
        assert_eq!(within(none, data), (Some(true), none));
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
