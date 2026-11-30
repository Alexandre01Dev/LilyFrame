//! A static site's page compiled in the process by the Rust compiler (`lilyframe_compiler`), no .NET and no bundle
//! file: the page, its DOM for its scripts (each node an id, as the C# bundle writer numbers them), and the changes
//! scripts report applied to the compiler's DOM, which is compiled again (the C# host's `LilyFrameScripts` rule).

use std::collections::{HashMap, HashSet};

use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};
use lilyframe_compiler::node::NodeId;
use lilyframe_compiler::record::{node_section, read_nodes, record};
use lilyframe_compiler::site::{decode_text, desktop_options, page_options, platform_faces, site_options, viewport_root_in};

use crate::bundle::Bundle;
use crate::json::{self, Json};

/// A compiled page's states (`:hover`, `:active`, `:focus`, media queries, viewport units): its compilation, which
/// restyles its nodes (the C# `LilyPageStates`), and each node's place in the page. A restyle that gives an element
/// other boxes adds the new ones and takes the old ones out (`CompiledPage::set_restructures`, the C# host's restyle
/// exact): the page in that state or at that width is the one compiled there.
pub struct LiveStates {
    page: CompiledPage,
    /// Each node of the page by its place, and back.
    nodes: Vec<NodeId>,
    index: HashMap<NodeId, i32>,
    scratch_index: HashMap<NodeId, i32>,
    /// The compilation of the site's DOM the page's copy of it (`page.dom`) follows (`Touched::epoch`).
    epoch: u64,
}

/// The elements of a site's DOM its scripts' records changed since the page's states last took them
/// (`LiveSite::take_touched`), and the compilation of that DOM they are of: what the states need to bring their copy of
/// the DOM up to date without copying it whole.
#[derive(Debug, Default)]
pub struct Touched {
    pub epoch: u64,
    pub elements: Vec<ElementId>,
}

impl std::fmt::Debug for LiveStates {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "LiveStates({} nodes)", self.nodes.len())
    }
}

/// What a restyle did to a page compiled in the process: the records of the nodes it patched in place, by their place;
/// or, when it added or took out boxes, the page's new tree (`View::rebase` shows it, as for its scripts' changes).
#[derive(Debug)]
pub enum Restyled {
    Records(Vec<(usize, Vec<u8>)>),
    Tree(TreeChange),
    /// Not shown: it gives an element past the core's depth what flattening would lose (the audit's counter-check of
    /// 2026-11-25, M-1); the page is then shown no more (`Page::refusal`).
    Refused(String),
}

/// What compiling scripts' DOM changes into a live page did: either kept every node in place (returning only the
/// records of the nodes whose content changed), or restructured the tree (`TreeChange`).
#[derive(Debug)]
pub enum DomRestructured {
    InPlace(Vec<(usize, Vec<u8>)>),
    Tree(TreeChange),
}

impl LiveStates {
    /// The states of a page compiled in the process, its nodes by their place (`order`, pre-order from the viewport's
    /// node): restyles restructure its tree.
    pub fn new(mut page: CompiledPage, order: Vec<NodeId>, index: HashMap<NodeId, i32>, epoch: u64) -> LiveStates {
        page.set_restructures(true);
        LiveStates { page, nodes: order, index, scratch_index: HashMap::new(), epoch }
    }

    /// What a restyle did (`restructured`: the compilation's count of restructurings before it): the records of the
    /// nodes it patched, or the tree it made when it added or took out boxes.
    fn restyled(&mut self, restructured: u32, patched: HashSet<NodeId>) -> Restyled {
        // With what flattening puts beside a patched node past the core's depth (a state hiding it hides them).
        let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, &patched);
        if let Some(why) = refused {
            return Restyled::Refused(why);
        }
        if self.page.restructured() == restructured {
            return Restyled::Records(self.records(patched));
        }
        match self.retree(None, &patched) {
            Ok(change) => Restyled::Tree(change),
            Err(why) => Restyled::Refused(why.to_string()),
        }
    }

    /// The records of the nodes a change patched, by their place.
    fn records(&self, patched: HashSet<NodeId>) -> Vec<(usize, Vec<u8>)> {
        let mut out: Vec<(usize, Vec<u8>)> =
            patched.iter().filter_map(|n| self.index.get(n).map(|&i| (i as usize, record(&self.page.tree, *n, &self.index)))).collect();
        out.sort_unstable_by_key(|e| e.0);
        out
    }

    /// The page restyled for these states (nodes by their place: the one under the pointer, the pressed one, the
    /// focused one and whether the keyboard focused it); the records of the nodes that changed.
    pub fn apply(&mut self, hover: Option<usize>, active: Option<usize>, focus: Option<(usize, bool)>) -> Restyled {
        let node = |i: Option<usize>| i.and_then(|i| self.nodes.get(i).copied());
        let (hovered, pressed, focused) = (node(hover), node(active), node(focus.map(|f| f.0)));
        let before = self.page.restructured();
        let (_, patched) = self.page.apply_states(hovered, pressed, focused, focus.is_some_and(|f| f.1));
        self.restyled(before, patched)
    }

    /// Why the page is refused: a restyle, or a compilation of its scripts' changes, went past the selectors' matching
    /// budget (`CompiledPage::refused`; its window is the site's, `LiveSite`). Nothing of it is drawn after.
    pub fn refused(&self) -> Option<String> {
        self.page.refused()
    }

    /// The boxes states and resizes should have added or removed, which are not (they restyle boxes in place).
    pub fn unapplied(&self) -> u32 {
        self.page.unapplied()
    }

    /// The page for another colour scheme; the records of the nodes that changed.
    pub fn set_dark(&mut self, dark: bool) -> Restyled {
        let before = self.page.restructured();
        let (_, patched) = self.page.set_dark(dark);
        self.restyled(before, patched)
    }

    /// The page for a window of this size; the records of the nodes that changed.
    pub fn resize(&mut self, width: f64, height: f64) -> Restyled {
        let before = self.page.restructured();
        let (_, patched) = self.page.resize(width, height);
        self.restyled(before, patched)
    }

    /// The page after its scripts changed its DOM (`dom`, the site's as it is now; `touched`, the elements the records
    /// changed; `changes`, what changed): its copy of the DOM brought up to date, the changes compiled into its tree in
    /// place (`CompiledPage::restructure`), and what that did in the page's places. Err (why) when it cannot be done in
    /// place: the page must then be compiled again. `LF_TRACE_LIVE` says how long each part took.
    pub fn restructure(&mut self, dom: &Dom, touched: &Touched, changes: &DomChanges) -> Result<TreeChange, &'static str> {
        let t0 = std::time::Instant::now();
        let copied = self.follow(dom, touched);
        let t1 = std::time::Instant::now();
        let r = self.page.restructure(changes)?;
        let t2 = std::time::Instant::now();
        let out = self.retree(r.remap.as_deref(), &r.patched);
        if std::env::var_os("LF_TRACE_LIVE").is_some() {
            let copied = copied.map_or("whole".to_string(), |n| format!("{n} elements"));
            eprintln!(
                "trace: live: DOM ({} elements) brought up to date in {:.2} ms ({copied}), restructured in {:.2} ms, places in {:.2} ms",
                dom.nodes.len(),
                (t1 - t0).as_secs_f64() * 1000.0,
                (t2 - t1).as_secs_f64() * 1000.0,
                t2.elapsed().as_secs_f64() * 1000.0
            );
        }
        out
    }

    /// As `restructure`, returning `DomRestructured::InPlace` when the tree's topology and element places stayed
    /// identical (avoiding a full-page `retree` and `View::rebase`).
    pub fn restructure_dom(&mut self, dom: &Dom, touched: &Touched, changes: &DomChanges) -> Result<DomRestructured, &'static str> {
        let t0 = std::time::Instant::now();
        let copied = self.follow(dom, touched);
        let t1 = std::time::Instant::now();
        let r = self.page.restructure(changes)?;
        let t2 = std::time::Instant::now();
        let can_in_place = !changes.sheets
            && r.in_place
            && !r.patched.iter().any(|&n| {
                let x = &self.page.tree[n];
                x.iframe.is_some() || x.media.is_some() || x.date_input.is_some()
            });
        let out = if can_in_place {
            let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, &r.patched);
            if refused.is_some() {
                Err("the page nests deeper than the core lays out under an element whose effect flattening would lose")
            } else {
                Ok(DomRestructured::InPlace(self.records(patched)))
            }
        } else {
            self.retree(r.remap.as_deref(), &r.patched).map(DomRestructured::Tree)
        };
        if std::env::var_os("LF_TRACE_LIVE").is_some() {
            let copied = copied.map_or("whole".to_string(), |n| format!("{n} elements"));
            eprintln!(
                "trace: live: DOM ({} elements) brought up to date in {:.2} ms ({copied}), restructured in {:.2} ms, places in {:.2} ms",
                dom.nodes.len(),
                (t1 - t0).as_secs_f64() * 1000.0,
                (t2 - t1).as_secs_f64() * 1000.0,
                t2.elapsed().as_secs_f64() * 1000.0
            );
        }
        out
    }

    /// The page's copy of the site's DOM made `dom`: the elements the records touched copied again and the new ones
    /// added (how many were copied); copied whole (None) when the copy is of another compilation's DOM (the page was
    /// compiled again since, and this one kept) or longer than it. `LF_VERIFY_LIVE_DOM` checks the copy against the DOM
    /// (and copies it whole when they differ).
    fn follow(&mut self, dom: &Dom, touched: &Touched) -> Option<usize> {
        let copy = &mut self.page.dom;
        if touched.epoch != self.epoch || copy.nodes.len() > dom.nodes.len() {
            *copy = dom.clone();
            self.epoch = touched.epoch;
            return None;
        }
        let kept = copy.nodes.len();
        let mut copied = 0;
        for &e in &touched.elements {
            if e < kept {
                copy.nodes[e].clone_from(&dom.nodes[e]);
                copied += 1;
            }
        }
        copy.nodes.extend_from_slice(&dom.nodes[kept..]);
        if std::env::var_os("LF_VERIFY_LIVE_DOM").is_some() {
            if let Some(e) = first_difference(copy, dom) {
                eprintln!("verify: the page's copy of the DOM differs from the site's at element {e} ({}): copied whole", dom.nodes.get(e).map_or("", |x| x.tag.as_str()));
                *copy = dom.clone();
                return None;
            }
        }
        Some(copied + dom.nodes.len() - kept)
    }

    /// The page's places after its tree changed (`remap`: the nodes' new ids when the tree was compacted; `patched`:
    /// the kept nodes whose content changed): each place's old one and parent, the records it needs, the elements' places.
    fn retree(&mut self, remap: Option<&[Option<NodeId>]>, patched: &HashSet<NodeId>) -> Result<TreeChange, &'static str> {
        std::mem::swap(&mut self.index, &mut self.scratch_index);
        self.index.clear();
        let top = match remap {
            None => self.nodes[0],
            Some(map) => {
                let mut remapped = HashMap::with_capacity(self.scratch_index.len());
                for (n, p) in self.scratch_index.drain() {
                    if let Some(m) = map.get(n).copied().flatten() {
                        remapped.insert(m, p);
                    }
                }
                self.scratch_index = remapped;
                map.get(self.nodes[0]).copied().flatten().ok_or("the viewport's node taken out")?
            }
        };
        let order = self.page.tree.descendants_and_self(top);
        // With what flattening puts beside a patched node past the core's depth (a script's class hiding it hides them).
        let (patched, refused) = lilyframe_compiler::record::with_flattened(&self.page.tree, patched);
        if refused.is_some() {
            std::mem::swap(&mut self.index, &mut self.scratch_index);
            return Err("the page nests deeper than the core lays out under an element whose effect flattening would lose");
        }
        let patched = &patched;
        self.index.extend(order.iter().enumerate().map(|(i, &n)| (n, i as i32)));
        let was: Vec<Option<usize>> = order.iter().map(|n| self.scratch_index.get(n).map(|&p| p as usize)).collect();
        // No deeper than the core lays out: the places the bundle's NODE section gives (record::core_parents), not the
        // compiled tree's, past the core's depth (audit of 2026-11-25, D2 and N4: a script's subtree 723 deep was refused).
        let (parents, refused) = lilyframe_compiler::record::core_tree(&self.page.tree, &order, &self.index);
        // One it could not (N6): compiled again, which says why.
        if refused.is_some() {
            return Err("the page nests deeper than the core lays out under an element whose effect flattening would lose");
        }
        let parents: Vec<Option<usize>> = parents
            .into_iter()
            .map(|p| usize::try_from(p).ok())
            .collect();
        // The records of the new nodes, of the kept ones whose content changed, and of those naming other nodes by their
        // place (a field's text leaf, a counter's label), which may have moved.
        let mut records = HashMap::new();
        for (i, &n) in order.iter().enumerate() {
            let node = &self.page.tree[n];
            if was[i].is_none() || patched.contains(&n) || node.field.is_some() || node.counter.is_some() {
                records.insert(i, record(&self.page.tree, n, &self.index));
            }
        }
        let element_places = self
            .page
            .element_nodes()
            .map(|m| m.iter().filter_map(|(&e, &n)| self.index.get(&n).map(|&p| (e, p as usize))).collect())
            .unwrap_or_default();
        self.nodes = order;
        Ok(TreeChange { was, parents, records, element_places })
    }
}

/// What compiling scripts' changes into a page's tree, or a restyle that restructured it, did in the page's places
/// (pre-order from the viewport's node).
#[derive(Debug, Default)]
pub struct TreeChange {
    /// Each place now: the place its node had before; None for a new node.
    pub was: Vec<Option<usize>>,
    /// Each place's parent now.
    pub parents: Vec<Option<usize>>,
    /// The records of the new nodes and of the kept ones whose content changed, by their place now.
    pub records: HashMap<usize, Vec<u8>>,
    /// Each element's place now (elements by their ids in the DOM).
    pub element_places: Vec<(ElementId, usize)>,
}

/// The page compiled again for the window as it is now and shown in place of the old one, the element with the focus
/// keeping it (`node_element`: the old page's elements by node); the new page's DOM for its scripts.
pub fn recompile_into(
    live: &mut LiveSite,
    view: &mut crate::view::View,
    node_element: &HashMap<usize, i32>,
) -> Result<Option<crate::scripts::Dom>, String> {
    live.set_viewport(view.bounds.w as f64, view.bounds.h as f64);
    live.set_gutters(&view.options.scrollbar);
    let (focused, visible) = view.doc.focused();
    let focused = focused.and_then(|n| crate::scripts::element_of(&view.page, node_element, n));
    let trace = crate::trace::enabled().then(|| (std::time::Instant::now(), crate::trace::private_mb()));
    let mut bundle = live.compile()?;
    let compiled = trace.map(|_| (std::time::Instant::now(), crate::trace::private_mb()));
    let page = crate::page::Page::from_bundle(&bundle).map_err(|e| format!("the page compiled again is malformed: {e}"))?;
    let page = page.with_live(bundle.live.take());
    // Its iframes still showing the same page (the same element) go on in the new page, with their scroll and state.
    let frames = view.take_frames();
    if let Err(e) = view.replace_page(page, &bundle.faces) {
        // (Freed at the view's next frame, not inside the script's call this may run in: `View::retired_frames`.)
        view.retired_frames.extend(frames.into_values());
        return Err(format!("the page compiled again cannot be shown: {e}"));
    }
    if let (Some((t0, m0)), Some((t1, m1))) = (trace, compiled) {
        eprintln!(
            "trace: compile #{} {} nodes: compile {:.1} ms ({:.1} -> {:.1} MB), page {:.1} ms (-> {:.1} MB)",
            live.compiles,
            view.page.nodes.len(),
            (t1 - t0).as_secs_f64() * 1000.0,
            m0,
            m1,
            t1.elapsed().as_secs_f64() * 1000.0,
            crate::trace::private_mb()
        );
    }
    let dom = bundle.dom.take();
    if let Some(d) = &dom {
        let element_node: HashMap<i32, usize> = d.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        view.refocus = focused.and_then(|e| element_node.get(&e).map(|&n| (n, visible)));
        // What ran on the previous page goes on on its elements' new nodes (its transitions now, its animations with the
        // first frame).
        view.adopt(&|old| node_element.get(&old).and_then(|e| element_node.get(e).copied()));
        if !frames.is_empty() {
            view.give_frames(frames, &|old| node_element.get(&old).and_then(|e| element_node.get(e).copied()));
        }
    } else {
        view.retired_frames.extend(frames.into_values());
    }
    Ok(dom)
}

/// A page compiled in the process that runs no scripts: nothing of its site is kept (its DOM is its file's), it is read
/// again from its file when a resize adds or removes boxes (what a restyle in place cannot do) and compiled for the
/// window's size.
pub struct Reopen {
    folder: String,
    page: String,
    /// The page's elements by node (their ids as the DOM numbers them, the same at each reading).
    node_element: HashMap<usize, i32>,
    /// How many times the page was compiled again.
    pub compiles: u32,
}

impl Reopen {
    pub fn new(folder: &str, page: &str, map: &[(i32, i32)]) -> Reopen {
        let node_element = map.iter().map(|&(e, n)| (n as usize, e)).collect();
        Reopen { folder: folder.to_owned(), page: page.to_owned(), node_element, compiles: 0 }
    }

    /// The frame's turn: the page compiled again when a resize asked for it.
    pub fn frame(&mut self, view: &mut crate::view::View) {
        if !view.recompile_wanted {
            return;
        }
        view.recompile_wanted = false;
        let area = view.app_window.as_ref().and_then(|a| a.titlebar_area());
        let compiled = LiveSite::open(&self.folder, &self.page, view.bounds.w as f64, view.bounds.h as f64).and_then(|mut site| {
            site.set_titlebar_area(area);
            site.share_math_budget(view.math_budget.clone(), view.math_budget_key);
            recompile_into(&mut site, view, &self.node_element)
        });
        match compiled {
            Ok(dom) => {
                self.compiles += 1;
                if let Some(d) = dom {
                    self.node_element = d.map.iter().map(|&(e, n)| (n as usize, e)).collect();
                }
            }
            Err(e) => eprintln!("froglight: {e}"),
        }
    }
}

/// A page of a site, kept to be compiled again.
pub struct LiveSite {
    options: CompileOptions,
    root: String,
    /// The page's folder (its scripts' files are found from there), its address (`location.href`).
    directory: String,
    href: String,
    /// An iframe's page: the box it fills is the frame's (a transparent canvas; no scrolling with `scrolling="no"`).
    frame: Option<bool>,
    /// The compiler's DOM (scripts change it), each element they change noted.
    dom: TrackedDom,
    /// How many times its DOM was handed to a compilation (the states made from it follow it from there).
    epoch: u64,
    /// Each DOM node's id, as the JS bridge knows it, and back.
    ids: HashMap<ElementId, i32>,
    by_id: HashMap<i32, ElementId>,
    width: f64,
    height: f64,
    /// How many times the page was compiled.
    pub compiles: u32,
    /// What the records applied since the page was last compiled or its changes compiled into it changed.
    changes: DomChanges,
    /// The nodes the records took out of the tree since the last `reclaim` (some put back since).
    detached: Vec<ElementId>,
}


/// A file's address: `file:///` and its path in forward slashes, `file:///C:/site/page.html` on Windows and
/// `file:///Users/me/site/page.html` on macOS and Linux (a path there starts with its slash: `file:///` and it made
/// `file:////Users/...`, whose addresses the host's site files did not match, so a site's bytecode was never used).
pub fn file_href(file: &str) -> String {
    let path = file.replace('\\', "/");
    format!("file://{}{path}", if path.starts_with('/') { "" } else { "/" })
}

/// A file the content names (a page, an iframe's page, a `<script src>`) read from the site in `root`: only when it is
/// inside it by `site::within_root`, the one rule of confinement (by component, links and junctions resolved, no
/// alternate stream nor trimmed name). Any failure, outside the site or missing or unreadable, is the same error: what
/// is outside is never touched, and a page cannot tell it from what is not there. The security audit of 2026-11-25:
/// H2, `<script src="../outside/secret.js">` (and a junction of the site's) ran a file of anywhere; V1, a bundle's
/// iframe read any file its record named.
pub fn read_site_file(root: &str, file: &str) -> std::io::Result<Vec<u8>> {
    let missing = || std::io::Error::new(std::io::ErrorKind::NotFound, "not a file of the site");
    // (A root that is no site's folder, `.` above all, confines nothing: nothing is read. The host-live audit's R1.)
    let Some(root) = crate::files::site_root(root) else { return Err(missing()) };
    if !lilyframe_compiler::site::within_root(&root, file) {
        return Err(missing());
    }
    std::fs::read(&*lilyframe_compiler::site::os_path(file)).map_err(|_| missing())
}

impl LiveSite {
    /// Reads the page `page` of the site in `folder` for a window of `width` by `height`.
    pub fn open(folder: &str, page: &str, width: f64, height: f64) -> Result<LiveSite, String> {
        // A page with a query or a fragment (`workbench.html?folder=...`): its file, and its address with them.
        let (page, rest) = page.find(['?', '#']).map_or((page, ""), |i| page.split_at(i));
        let (options, file) = site_options(folder, page, desktop_options(width, height));
        let root = lilyframe_compiler::site::full_path(folder);
        // (The page a page navigated to among them: of the site only.)
        let bytes = read_site_file(&root, &file).map_err(|e| format!("{file}: {e}"))?;
        let directory = file.rsplit_once('\\').map_or("", |d| d.0).to_string();
        let href = format!("{}{rest}", file_href(&file));
        Ok(LiveSite::from_html(options, root, directory, href, &decode_text(&bytes), None, width, height))
    }

    /// The page an iframe shows, for a frame of `width` by `height` (`LilyIframePages.Compile`): its `srcdoc`, in
    /// standards mode, its addresses starting in its parent page's folder `directory`; else the site's file `file`
    /// names (absolute); None for neither (an empty frame, as `about:blank`). `root` is the site's folder.
    pub fn open_frame(
        root: &str,
        directory: &str,
        srcdoc: Option<&str>,
        file: Option<&str>,
        no_scrolling: bool,
        width: f64,
        height: f64,
        math_budget: Option<(std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, u64)>,
    ) -> Result<Option<LiveSite>, String> {
        let (width, height) = (width.max(1.0), height.max(1.0));
        let root = lilyframe_compiler::site::full_path(root);
        let base = desktop_options(width, height);
        if let Some(html) = srcdoc {
            let directory = lilyframe_compiler::site::full_path(directory);
            let options = CompileOptions { standards_mode: Some(true), math_budget, ..page_options(&root, &directory, base) };
            return Ok(Some(LiveSite::from_html(options, root, directory, "about:srcdoc".into(), html, Some(no_scrolling), width, height)));
        }
        let Some(file) = file else { return Ok(None) };
        let file = lilyframe_compiler::site::full_path(file);
        // A file of the site only: the one a bundle's record names is the bundle's word (V1 of the audit of 2026-11-25).
        let bytes = read_site_file(&root, &file).map_err(|e| format!("{file}: {e}"))?;
        let directory = file.rsplit_once('\\').map_or("", |d| d.0).to_string();
        // An XHTML file is read as XML; a srcdoc is HTML, whatever the page around it (the C# LilyIframePages, a7577b4c).
        let xhtml = lilyframe_compiler::site::is_xhtml(&file);
        let options = CompileOptions { xhtml, math_budget, ..page_options(&root, &directory, base) };
        let href = file_href(&file);
        Ok(Some(LiveSite::from_html(options, root, directory, href, &decode_text(&bytes), Some(no_scrolling), width, height)))
    }

    #[allow(clippy::too_many_arguments)]
    fn from_html(
        options: CompileOptions,
        root: String,
        directory: String,
        href: String,
        text: &str,
        frame: Option<bool>,
        width: f64,
        height: f64,
    ) -> LiveSite {
        // As a browser running scripts reads it (a noscript's content raw text), as the C# compiler does.
        let dom = html::parse_with(text, options.xhtml, options.scripting);
        let base_resolve = options.resolve_image.clone();
        let base_size = options.image_size.clone();
        let resolve_image: lilyframe_compiler::compiler::ResolveFn = std::rc::Rc::new(move |src: &str| {
            base_resolve.as_ref().and_then(|r| r(src)).or_else(|| crate::images::resolve_live_image(src))
        });
        let image_size: lilyframe_compiler::compiler::ImageSizeFn = std::rc::Rc::new(move |src: &str| {
            base_size.as_ref().and_then(|s| s(src)).or_else(|| crate::images::live_image_size(src))
        });
        // Its stylesheets parsed once: each compilation after the scripts' changes starts from the last one's; its
        // compilation kept, for the scripts' changes to be compiled into its tree (`LiveStates::restructure`).
        // Its selectors' matching counted over its compilations and restyles together, in one window (the audit of
        // 2026-11-25, N-1: each compilation began a second of its own); refused once one goes past its budget.
        let options = CompileOptions {
            cascade_seed: Some(std::rc::Rc::new(std::cell::RefCell::new(Default::default()))),
            keep_compilation: true,
            match_window: Some(Default::default()),
            resolve_image: Some(resolve_image),
            image_size: Some(image_size),
            ..options
        };
        let mut live = LiveSite {
            options,
            root,
            directory,
            href,
            frame,
            dom: TrackedDom { dom, touched: Vec::new(), free: Vec::new() },
            epoch: 0,
            ids: HashMap::new(),
            by_id: HashMap::new(),
            width,
            height,
            compiles: 0,
            changes: DomChanges::default(),
            detached: Vec::new(),
        };
        // Ids in document order, the document 0 (the C# bundle writer's numbering).
        let mut next = 1;
        for n in nodes_and_self(&live.dom, DOCUMENT) {
            let id = if n == DOCUMENT { 0 } else { next };
            if n != DOCUMENT {
                next += 1;
            }
            live.ids.insert(n, id);
            live.by_id.insert(id, n);
        }
        live
    }

    /// The site's folder.
    pub fn root(&self) -> &str {
        &self.root
    }

    /// Whether the page is compiled for a dark colour scheme (`prefers-color-scheme`): its options' choice, else the
    /// system's, as the compiler answers its media queries.
    pub fn color_scheme_dark(&self) -> bool {
        self.options.color_scheme_dark.unwrap_or_else(lilyframe_compiler::site::platform_dark)
    }

    /// The colour scheme the page is compiled for from now on (the system's theme changed).
    pub fn set_color_scheme(&mut self, dark: bool) {
        self.options.color_scheme_dark = Some(dark);
    }

    /// The web app manifest the page links (`<link rel="manifest">`), if any.
    pub fn app_manifest(&self) -> Option<crate::app_window::AppManifest> {
        crate::app_window::manifest_of(&self.dom, &self.directory, &self.root)
    }

    /// The title bar area of the window's Window Controls Overlay the page is compiled for from now on
    /// (`env(titlebar-area-*)`); None without one.
    pub fn set_titlebar_area(&mut self, area: Option<lilyframe_compiler::compiler::TitlebarArea>) {
        self.options.titlebar_area = area;
    }

    /// The page's folder (an iframe's srcdoc page: its parent page's).
    pub fn directory(&self) -> &str {
        &self.directory
    }

    /// The window the page is compiled for from now on (it was resized).
    pub fn set_viewport(&mut self, width: f64, height: f64) {
        if width > 0.0 && height > 0.0 {
            (self.width, self.height) = (width, height);
        }
    }

    /// The page's share of MathML assembly glyphs: the budget it shares with its frames, and its key in it.
    pub fn share_math_budget(&mut self, budget: std::rc::Rc<lilyframe_compiler::compiler::MathBudget>, key: u64) {
        self.options.math_budget = Some((budget, key));
    }

    /// The room the window's scrollbar takes beside the page, and a thin bar's (`scrollbar-width: thin`), as the
    /// scrollbar style the page is shown with leaves it: none for an overlay bar (macOS). The C# host compiles with its
    /// style's `Gutter` and `Thin().Gutter` alike (LilyFrameDesktop); without this the page kept the default 15 px and
    /// a centred page sat 7 px left of Edge's with `--scrollbar macos`.
    pub fn set_gutters(&mut self, style: &crate::scrollbar::ScrollbarStyle) {
        self.options.scrollbar_width = style.gutter as f64;
        self.options.thin_scrollbar_width = style.thin_gutter() as f64;
    }

    /// The page compiled from its DOM as it is now, as a bundle (in memory): its nodes in their window, the fonts they
    /// use, and its DOM for its scripts.
    pub fn compile(&mut self) -> Result<Bundle, String> {
        let dom = std::mem::take(&mut self.dom.dom);
        let mut page = compile_dom(dom, CompileOptions { viewport_width: self.width, viewport_height: self.height, ..self.options.clone() });
        self.compiles += 1;
        // (The states this compilation makes copy its DOM: what was touched before is in it.)
        self.epoch += 1;
        let dom = std::mem::take(&mut page.dom);
        let bundle = self.bundle(page, &dom);
        // (The places freed stay free: the compilation reads the tree from the document, where none is.)
        self.dom = TrackedDom { dom, touched: Vec::new(), free: std::mem::take(&mut self.dom.free) };
        bundle
    }

    /// Frees the elements the records took out of the document and left out, with all under them, once the page's
    /// compilation took them out of its tree (`restructure`, or compiled again): their places go to the elements made
    /// next, their ids are forgotten, and `states` (the page's, if it has some) forget them. Returns the bridge's ids of
    /// the nodes freed (the host's maps keyed by them let them go).
    ///
    /// A browser keeps a node taken out as long as its script holds it, and lays out again one put back; the bridge
    /// sends a node put back whole (`materialize`), so the host needs nothing of it meanwhile. Without this, every node a
    /// script took out stayed in the host's DOM, in the states' copy of it, and in the compilation's maps, as long as
    /// the page: Scalpel's tables, written again each second, grew FrogLight by some 100 MB an hour.
    pub fn reclaim(&mut self, states: Option<&mut LiveStates>) -> Vec<i32> {
        let mut page = states.map(|s| &mut s.page);
        let mut roots = std::mem::take(&mut self.detached);
        // (One taken out twice is freed once.)
        roots.sort_unstable();
        roots.dedup();
        let mut freed_ids = Vec::new();
        let mut freed = Vec::new();
        for root in roots {
            // Put back since, or freed already, or the document.
            if root == DOCUMENT || root >= self.dom.nodes.len() || self.dom.is_free(root) || self.dom[root].parent.is_some() {
                continue;
            }
            let start = freed.len();
            let mut stack = vec![root];
            while let Some(e) = stack.pop() {
                freed.push(e);
                stack.extend(self.dom[e].children.iter().copied());
            }
            // Still drawn, by the compilation's map (a compilation that kept its old tree): tried again next time.
            if page.as_ref().is_some_and(|p| p.draws_any(&freed[start..])) {
                freed.truncate(start);
                self.detached.push(root);
            }
        }
        for &e in &freed {
            if let Some(id) = self.ids.remove(&e) {
                self.by_id.remove(&id);
                freed_ids.push(id);
            }
            self.dom.free(e);
        }
        if let Some(page) = page.as_mut() {
            page.forget_elements(&freed);
        }
        freed_ids
    }

    /// How many elements the site's DOM holds in all, freed places included, and how many of them are free.
    pub fn dom_slots(&self) -> (usize, usize) {
        (self.dom.nodes.len(), self.dom.free.len())
    }

    fn bundle(&self, mut page: CompiledPage, dom: &Dom) -> Result<Bundle, String> {
        let (canvas, no_scrolling) = match self.frame {
            Some(no_scrolling) => (0, no_scrolling),
            None => (0xFFFFFFFF, false),
        };
        let Some(root) = viewport_root_in(&mut page, canvas, no_scrolling) else {
            return Err(format!("the page is not compiled: {}", page.unsupported.join("; ")));
        };
        // A tree the core could not be handed flattened (audit of 2026-11-25, N6): the page is not shown, and why.
        if let Some(why) = lilyframe_compiler::record::core_refusal(&page.tree, root) {
            return Err(why);
        }
        let section = node_section(&page.tree, root);
        let nodes = read_nodes(&section);
        let order = page.tree.descendants_and_self(root);
        let index: HashMap<usize, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
        let mut bundle = Bundle::default();
        for (parent, props) in nodes {
            let mut record = (props.len() as u16).to_le_bytes().to_vec();
            for (tag, bytes) in props {
                record.extend_from_slice(&tag.to_le_bytes());
                record.extend_from_slice(&(bytes.len() as i32).to_le_bytes());
                record.extend_from_slice(&bytes);
            }
            bundle.nodes.push((parent, record));
        }
        // The fonts: the page's own (Times New Roman), then each face its texts and struts name.
        let faces = platform_faces();
        bundle.faces.push((String::new(), faces.get("times new roman").cloned().unwrap_or_default()));
        let mut used: Vec<String> = Vec::new();
        for &n in &order {
            let node = &page.tree[n];
            for face in [node.text.as_ref().and(node.text_style.face.as_ref()), node.strut.as_ref().and_then(|s| s.face.as_ref())].into_iter().flatten() {
                if !used.contains(face) {
                    used.push(face.clone());
                }
            }
        }
        for face in used {
            // a site's own face (@font-face) before the platform's
            if let Some(file) = lilyframe_compiler::site::face_file(&face) {
                bundle.faces.push((face, file));
            }
        }
        bundle.meta.insert("viewport.width".into(), lilyframe_compiler::number::format_double(self.width));
        bundle.meta.insert("viewport.height".into(), lilyframe_compiler::number::format_double(self.height));
        bundle.meta.insert("states".into(), if page.has_states() { "1" } else { "0" }.into());
        // The DOM for the scripts: the tree, each element's node, the scripts' files.
        let mut map = Vec::new();
        for (&element, &node) in &page.built {
            if let (Some(&id), Some(&at)) = (self.ids.get(&element), index.get(&node)) {
                map.push((id, at));
            }
        }
        map.sort_unstable();
        let mut sources = HashMap::new();
        let directory = &self.directory;
        for n in nodes_and_self(dom, DOCUMENT) {
            let e = &dom[n];
            if e.tag == "script" {
                // The site's own files only, found as its style sheets and images are (`site::resolve`: from its root or
                // the page's folder, inside it by `within_root`); one outside it is not read, as one missing is not.
                if let Some(src) = e.attr("src")
                    && let Some(text) = lilyframe_compiler::site::resolve(&self.root, directory, src).and_then(|path| read_site_file(&self.root, &path).ok())
                {
                    sources.insert(src.to_string(), decode_text(&text));
                }
            }
        }
        bundle.dom = Some(crate::scripts::Dom {
            href: self.href.clone(),
            document: self.tree_json(dom, DOCUMENT),
            map,
            sources,
        });
        // A page with states keeps a copy of its DOM for them (the scripts change the site's).
        if page.has_states() {
            // What states do not read: the elements' list and the reports.
            (page.elements, page.unsupported, page.warnings, page.not_drawn) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
            page.built = HashMap::new();
            page.dom = dom.clone();
            bundle.live = Some(LiveStates::new(page, order, index, self.epoch));
        }
        Ok(bundle)
    }

    /// The `__lily_load` NODE tree of the DOM from `n` (ids, tags, attributes, raw texts, children).
    fn tree_json(&self, dom: &Dom, n: ElementId) -> String {
        let mut out = String::new();
        self.write_json(dom, n, &mut out);
        out
    }

    fn write_json(&self, dom: &Dom, n: ElementId, out: &mut String) {
        let e = &dom[n];
        let id = self.ids.get(&n).copied().unwrap_or(-1);
        if e.is_text() {
            out.push_str(&format!("{{\"i\":{id},\"x\":{}}}", json::quote(e.text.as_deref().unwrap_or(""))));
            return;
        }
        out.push_str(&format!("{{\"i\":{id},\"t\":{},\"a\":{{", json::quote(&e.tag)));
        let mut first = true;
        for (k, v) in e.attributes.iter().filter(|(k, _)| !k.starts_with('#')) {
            if !first {
                out.push(',');
            }
            first = false;
            out.push_str(&format!("{}:{}", json::quote(k), json::quote(v)));
        }
        out.push('}');
        if e.tag == "script" || e.tag == "style" {
            out.push_str(&format!(",\"r\":{}}}", json::quote(e.text.as_deref().unwrap_or(""))));
            return;
        }
        out.push_str(",\"c\":[");
        for (i, &c) in e.children.iter().enumerate() {
            if i > 0 {
                out.push(',');
            }
            self.write_json(dom, c, out);
        }
        out.push_str("]}");
    }

    /// Applies one of the DOM's change records (`__lily_mutations`) to the compiler's DOM; whether it may change what
    /// is drawn (and so needs the page compiled again).
    pub fn apply(&mut self, m: &Json) -> bool {
        let id = |k: &str| m.get(k).and_then(Json::int).map(|v| v as i32);
        let get = |live: &LiveSite, k: &str| id(k).and_then(|i| live.by_id.get(&i).copied());
        match m.get("o").and_then(Json::str).unwrap_or("") {
            "img" => {
                let Some(e) = get(self, "i") else { return false };
                self.changes.attributes.insert(e);
                let before = self.dom[e].attr("src").map(str::to_string);
                self.changes.note_previous(e, "src", before.as_deref());
                true
            }
            "attr" => {
                let (Some(e), Some(name)) = (get(self, "i"), m.get("n").and_then(Json::str)) else { return false };
                if !name.starts_with("on") {
                    self.changes.attributes.insert(e);
                    self.changes.sheets |= self.is_sheet(e);
                    // Its value before: what a rule can reach from the change (a class, an id…) is restyled, no more.
                    let before = self.dom[e].attr(name).map(str::to_string);
                    self.changes.note_previous(e, name, before.as_deref());
                }
                match m.get("v").and_then(Json::str) {
                    Some(v) => self.dom.el(e).set_attr(name, v.to_string()),
                    None => {
                        self.dom.el(e).remove_attr(name);
                    }
                }
                !name.starts_with("on")
            }
            // A field's value, a checkbox's checkedness, an option's selectedness: what the page shows of them is what the
            // compiler reads from their attributes.
            "prop" => {
                let (Some(e), Some(name)) = (get(self, "i"), m.get("n").and_then(Json::str)) else { return false };
                self.changes.attributes.insert(e);
                // (A property the invalidation does not know: its subtree and next siblings are restyled.)
                self.changes.note_previous(e, "\0prop", None);
                let value = m.get("v");
                match name {
                    "value" => {
                        let v = value.and_then(Json::str).unwrap_or("").to_string();
                        if self.dom[e].tag == "textarea" {
                            let children = std::mem::take(&mut self.dom.el(e).children);
                            for c in children {
                                self.dom.el(c).parent = None;
                                self.detached.push(c);
                            }
                            let t = self.dom.create(Element { tag: "#text".into(), text: Some(v), ..Default::default() });
                            self.dom.add(e, t);
                        } else {
                            self.dom.el(e).set_attr("value", v);
                        }
                    }
                    "checked" | "selected" => {
                        let on = value.and_then(Json::boolean).unwrap_or(false);
                        if on {
                            self.dom.el(e).set_attr(name, String::new());
                        } else {
                            self.dom.el(e).remove_attr(name);
                        }
                    }
                    _ => return false,
                }
                true
            }
            "text" => {
                let (Some(e), Some(x)) = (get(self, "i"), m.get("x").and_then(Json::str)) else { return false };
                self.changes.parents.insert(e);
                self.changes.sheets |= self.is_sheet(e);
                let children = std::mem::take(&mut self.dom.el(e).children);
                for c in children {
                    self.dom.el(c).parent = None;
                    self.detached.push(c);
                }
                if let Some(t) = id("t") {
                    let node = self.dom.create(Element { tag: "#text".into(), text: Some(x.to_string()), ..Default::default() });
                    self.register(node, t);
                    self.dom.add(e, node);
                }
                true
            }
            "data" | "raw" => {
                let (Some(e), Some(x)) = (get(self, "i"), m.get("x").and_then(Json::str)) else { return false };
                // A text node's data: its element's children changed; a style element's or a script's own text.
                match self.dom[e].parent {
                    Some(p) if self.dom[e].is_text() => {
                        self.changes.parents.insert(p);
                        self.changes.sheets |= self.is_sheet(p);
                    }
                    _ => self.changes.sheets |= self.is_sheet(e),
                }
                self.dom.el(e).text = Some(x.to_string());
                m.get("o").and_then(Json::str) == Some("data") || self.dom[e].tag == "style"
            }
            "insert" => {
                let Some(parent) = get(self, "p") else { return false };
                let before = id("b").and_then(|b| self.by_id.get(&b).copied());
                let Some(n) = m.get("n") else { return false };
                let node = self.materialize(n);
                // A node moved here leaves its parent.
                if let Some(from) = self.dom[node].parent {
                    self.changes.parents.insert(from);
                }
                // No deeper than the parser nests: past it, beside the deepest (audit of 2026-11-25, N4).
                self.dom.insert_capped(parent, node, before);
                self.changes.parents.insert(parent);
                if let Some(placed) = self.dom[node].parent {
                    self.changes.parents.insert(placed);
                }
                self.changes.sheets |= self.holds_sheet(node);
                true
            }
            "remove" => {
                let (Some(p), Some(e)) = (get(self, "p"), get(self, "i")) else { return false };
                self.changes.parents.insert(p);
                self.changes.sheets |= self.holds_sheet(e);
                self.dom.detach(e);
                self.detached.push(e);
                true
            }
            _ => false,
        }
    }

    /// The DOM element the JS bridge knows by `id`.
    pub fn element(&self, id: i32) -> Option<ElementId> {
        self.by_id.get(&id).copied()
    }

    /// The id the JS bridge knows a DOM element by.
    pub fn js_id(&self, e: ElementId) -> Option<i32> {
        self.ids.get(&e).copied()
    }

    /// The page's selectors' matching in its current second, over its compilations and its restyles together (the steps
    /// taken, and why it is refused once a pass went past its budget): `selector::MatchWindow`.
    pub fn matching(&self) -> (u64, Option<String>) {
        self.options.match_window.as_ref().map_or((0, None), |w| (w.borrow().used, w.borrow().refused.clone()))
    }

    /// The page's DOM as its scripts left it.
    pub fn dom(&self) -> &Dom {
        &self.dom.dom
    }

    /// The elements the records changed since the last call (and forgets them), for the page's states
    /// (`LiveStates::restructure`).
    pub fn take_touched(&mut self) -> Touched {
        Touched { epoch: self.epoch, elements: self.dom.take_touched() }
    }

    /// What the records applied since the last call changed (and forgets it).
    pub fn take_changes(&mut self) -> DomChanges {
        std::mem::take(&mut self.changes)
    }

    /// Whether an element is a style sheet's (a `<style>`, a `<link>`).
    fn is_sheet(&self, e: ElementId) -> bool {
        matches!(self.dom[e].tag.as_str(), "style" | "link")
    }

    /// Whether a style sheet's element is at or under `e`.
    fn holds_sheet(&self, e: ElementId) -> bool {
        nodes_and_self(&self.dom, e).into_iter().any(|n| self.is_sheet(n))
    }

    fn register(&mut self, node: ElementId, id: i32) {
        self.ids.insert(node, id);
        self.by_id.insert(id, node);
    }

    /// A node the DOM sent: one the page already has (it moved), or a new one built from it.
    fn materialize(&mut self, n: &Json) -> ElementId {
        let id = n.get("i").and_then(Json::int).unwrap_or(-1) as i32;
        if let Some(&existing) = self.by_id.get(&id) {
            self.sync(existing, n);
            return existing;
        }
        let Some(tag) = n.get("t").and_then(Json::str) else {
            let text = n.get("x").and_then(Json::str).unwrap_or("").to_string();
            let node = self.dom.create(Element { tag: "#text".into(), text: Some(text), ..Default::default() });
            self.register(node, id);
            return node;
        };
        let mut element = Element::new(tag);
        element.text = n.get("r").and_then(Json::str).map(str::to_string);
        if let Some(Json::Object(attributes)) = n.get("a") {
            for (k, v) in attributes {
                element.set_attr(k, v.str().unwrap_or("").to_string());
            }
        }
        let node = self.dom.create(element);
        self.register(node, id);
        for c in n.get("c").map(Json::array).unwrap_or(&[]) {
            let child = self.materialize(c);
            // A node the page had, moved into the new one: it leaves its parent.
            if let Some(from) = self.dom[child].parent {
                self.changes.parents.insert(from);
            }
            self.dom.insert_before(node, child, None);
        }
        node
    }

    /// A node the page had, sent again as the DOM has it now (moved, or put back after it was out of the document, where
    /// the DOM records nothing: VS Code's terminal group emptied while its panel was detached came back with its old
    /// child, a ghost that pushed the new terminal out of sight): its text, attributes and children made what is sent,
    /// what differs noted as changed.
    fn sync(&mut self, node: ElementId, n: &Json) {
        if n.get("t").and_then(Json::str).is_none() {
            let text = n.get("x").and_then(Json::str).unwrap_or("");
            if self.dom[node].text.as_deref() != Some(text) {
                self.dom.el(node).text = Some(text.to_string());
                if let Some(p) = self.dom[node].parent {
                    self.changes.parents.insert(p);
                    self.changes.sheets |= self.is_sheet(p);
                }
            }
            return;
        }
        let sent: Vec<(&String, &str)> = match n.get("a") {
            Some(Json::Object(a)) => a.iter().map(|(k, v)| (k, v.str().unwrap_or(""))).collect(),
            _ => Vec::new(),
        };
        let same = self.dom[node].attributes.len() == sent.len() && sent.iter().all(|(k, v)| self.dom[node].attr(k) == Some(*v));
        if !same {
            self.changes.attributes.insert(node);
            // (Any attribute may have changed: its subtree restyled.)
            self.changes.note_previous(node, "\0prop", None);
            self.changes.sheets |= self.is_sheet(node);
            let element = self.dom.el(node);
            element.attributes.clear();
            for (k, v) in sent {
                element.set_attr(k, v.to_string());
            }
        }
        if let Some(raw) = n.get("r").and_then(Json::str) {
            if self.dom[node].text.as_deref() != Some(raw) {
                self.dom.el(node).text = Some(raw.to_string());
                self.changes.sheets |= self.is_sheet(node);
            }
            return;
        }
        let kids: Vec<ElementId> = n.get("c").map(Json::array).unwrap_or(&[]).iter().map(|c| self.materialize(c)).collect();
        if self.dom[node].children != kids {
            self.changes.parents.insert(node);
            for old in std::mem::take(&mut self.dom.el(node).children) {
                if self.dom[old].parent == Some(node) {
                    self.dom.el(old).parent = None;
                    // (One sent again among `kids` is put back below.)
                    self.detached.push(old);
                }
            }
            for k in kids {
                // A node moved in from elsewhere leaves its parent.
                if let Some(from) = self.dom[k].parent {
                    self.changes.parents.insert(from);
                }
                self.dom.insert_before(node, k, None);
            }
        }
    }
}

/// The site's DOM as its scripts change it, each element they change noted (`LiveSite::take_touched`): what the page's
/// states need to bring their copy of it up to date without copying it whole (`LiveStates::restructure`). It changes
/// only through it (it has no `IndexMut`): no change goes unnoted. A new element is past the end of the copy, or in the
/// place of one freed (`LiveSite::reclaim`), noted.
#[derive(Default)]
struct TrackedDom {
    dom: Dom,
    touched: Vec<ElementId>,
    /// The elements freed, whose places the next elements made take (a freed element is an empty one: no tag).
    free: Vec<ElementId>,
}

impl std::ops::Deref for TrackedDom {
    type Target = Dom;
    fn deref(&self) -> &Dom {
        &self.dom
    }
}

impl TrackedDom {
    /// Notes an element as changed. The list holds each element a few times at most: an element changed again and
    /// again (a parent given its children one by one: noted once for each, its children copied as many times, 977 ms
    /// for 40 000 insertions) is in it once when it is taken, and while nothing takes it (a page without states) it
    /// stays within a few times the DOM's size (the audit of 2026-11-25, L1 and L2).
    fn note(&mut self, e: ElementId) {
        if self.touched.last() != Some(&e) {
            self.touched.push(e);
        }
        if self.touched.len() > 2 * self.dom.nodes.len() + 64 {
            self.touched.sort_unstable();
            self.touched.dedup();
        }
    }

    /// The elements noted since the last call, each once.
    fn take_touched(&mut self) -> Vec<ElementId> {
        let mut touched = std::mem::take(&mut self.touched);
        touched.sort_unstable();
        touched.dedup();
        touched
    }

    /// The element, to change it.
    fn el(&mut self, e: ElementId) -> &mut Element {
        self.note(e);
        &mut self.dom[e]
    }

    /// A new element, not yet in the tree: in the place of one freed (noted: the states' copy has the old one there),
    /// else past the end.
    fn create(&mut self, element: Element) -> ElementId {
        match self.free.pop() {
            Some(e) => {
                self.dom.nodes[e] = element;
                self.note(e);
                e
            }
            None => self.dom.create(element),
        }
    }

    /// Frees an element out of the tree whose children are freed too: what it holds let go, its place given to the next
    /// element made. Noted, for the states' copy to let go of it as well.
    fn free(&mut self, e: ElementId) {
        self.dom.nodes[e] = Element::default();
        self.note(e);
        self.free.push(e);
    }

    /// Whether the element was freed (and not made again since).
    fn is_free(&self, e: ElementId) -> bool {
        self.dom.nodes[e].tag.is_empty()
    }

    /// Whether `child` put under `parent` would be under itself (the parent is the child, or under it). No DOM
    /// records that (it throws), but a record is what a page's script says: the tree walked after such a one never
    /// ended (the same audit, L3). Such a record is not applied.
    fn would_loop(&self, parent: ElementId, child: ElementId) -> bool {
        let mut at = Some(parent);
        let mut steps = 0;
        while let Some(a) = at {
            if a == child || steps > self.dom.nodes.len() {
                return true;
            }
            at = self.dom[a].parent;
            steps += 1;
        }
        false
    }

    fn add(&mut self, parent: ElementId, child: ElementId) {
        if self.would_loop(parent, child) {
            return;
        }
        self.note(parent);
        self.note(child);
        self.dom.add(parent, child);
    }

    fn insert_before(&mut self, parent: ElementId, child: ElementId, before: Option<ElementId>) {
        if self.would_loop(parent, child) {
            return;
        }
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(parent);
        self.note(child);
        self.dom.insert_before(parent, child, before);
    }

    /// `insert_before` no deeper than the parser nests (`html::insert_capped`): past it, beside the deepest. Every
    /// element it may have moved is noted: the parents, the child, and what the child holds (the capping moves
    /// descendants under the deepest's parent).
    fn insert_capped(&mut self, parent: ElementId, child: ElementId, before: Option<ElementId>) {
        if self.would_loop(parent, child) {
            return;
        }
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(parent);
        if let Some(grand) = self.dom[parent].parent {
            self.note(grand);
        }
        lilyframe_compiler::html::insert_capped(&mut self.dom, parent, child, before);
        let mut stack = vec![child];
        while let Some(e) = stack.pop() {
            self.note(e);
            if let Some(p) = self.dom[e].parent {
                self.note(p);
            }
            stack.extend(self.dom[e].children.iter().copied());
        }
    }

    fn detach(&mut self, child: ElementId) {
        if let Some(from) = self.dom[child].parent {
            self.note(from);
        }
        self.note(child);
        self.dom.detach(child);
    }
}

/// The first element where two DOMs differ (their lengths aside: past the shorter one's end), None when they are the same.
fn first_difference(a: &Dom, b: &Dom) -> Option<ElementId> {
    let same = |x: &Element, y: &Element| {
        x.tag == y.tag
            && x.local == y.local
            && x.namespace == y.namespace
            && x.attributes == y.attributes
            && x.children == y.children
            && x.parent == y.parent
            && x.text == y.text
    };
    (0..a.nodes.len().max(b.nodes.len())).find(|&i| match (a.nodes.get(i), b.nodes.get(i)) {
        (Some(x), Some(y)) => !same(x, y),
        _ => true,
    })
}

/// This node and every node under it, text included, in document order.
fn nodes_and_self(dom: &Dom, n: ElementId) -> Vec<ElementId> {
    let mut out = Vec::new();
    let mut stack = vec![n];
    while let Some(x) = stack.pop() {
        out.push(x);
        for &c in dom[x].children.iter().rev() {
            stack.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record (`__lily_mutations`) from its JSON.
    fn record_of(text: &str) -> Json {
        crate::json::parse(text).unwrap_or_else(|| panic!("not JSON: {text}"))
    }

    #[test]
    fn the_states_copy_of_the_dom_follows_the_elements_the_records_touched_and_is_the_scripts_dom() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><div id=a class=x><p id=p1>one</p><p id=p2>two</p></div>\
                    <textarea id=t>old</textarea><ul id=u><li id=l1>1</li><li id=l2>2</li></ul></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (a, p1, p2, t, u, l1, l2) =
            (id(&live, "a"), id(&live, "p1"), id(&live, "p2"), id(&live, "t"), id(&live, "u"), id(&live, "l1"), id(&live, "l2"));
        let p2_text = live.js_id(live.dom()[live.element(p2).unwrap()].children[0]).unwrap();
        // Each record on its own (none marks for another what it changed).
        let records = [
            format!(r#"{{"o":"attr","i":{a},"n":"class","v":"y"}}"#),
            format!(r#"{{"o":"attr","i":{a},"n":"title","v":null}}"#),
            format!(r#"{{"o":"prop","i":{t},"n":"value","v":"new"}}"#),
            format!(r#"{{"o":"text","i":{p1},"x":"uno","t":9001}}"#),
            format!(r#"{{"o":"data","i":{p2_text},"x":"dos"}}"#),
            // A node taken out; a node of the page moved; new nodes, one of the page's (a list item) moved into them.
            format!(r#"{{"o":"remove","p":{u},"i":{l2}}}"#),
            format!(r#"{{"o":"insert","p":{u},"b":{l1},"n":{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[{{"i":9001,"x":"uno"}}]}}}}"#),
            format!(r#"{{"o":"insert","p":{a},"b":{p2},"n":{{"i":9002,"t":"span","a":{{"class":"n"}},"c":[{{"i":9003,"x":"new"}},{{"i":{l1},"t":"li","a":{{"id":"l1"}},"c":[]}}]}}}}"#),
            // A node of the page sent again elsewhere with other attributes and children (`sync`).
            format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{p2},"t":"p","a":{{"title":"moved"}},"c":[{{"i":9004,"x":"synced"}}]}}}}"#),
        ];
        for r in &records {
            live.apply(&record_of(r));
            let touched = live.take_touched();
            assert!(!touched.elements.is_empty());
            assert!(states.follow(live.dom(), &touched).is_some(), "copied whole within one compilation");
            assert_eq!(first_difference(&states.page.dom, live.dom()), None, "after {r}");
        }
        // The changes compiled in place from the copy.
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"z"}}"#)));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        assert!(states.restructure(live.dom(), &touched, &changes).is_ok());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);

        // States kept from an older compilation (the page compiled again, the new one not shown): their copy is taken
        // whole, what the records touched before the compilation being forgotten with it.
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"before"}}"#)));
        let _newer = live.compile().unwrap();
        live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"class","v":"after"}}"#)));
        let touched = live.take_touched();
        assert_eq!(states.follow(live.dom(), &touched), None);
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        assert_eq!(live.dom()[live.element(a).unwrap()].attr("class"), Some("after"));
    }

    /// A batch that changes one element again and again (a parent given thousands of children) notes it once: the
    /// states' copy takes each element once; with nothing taking them, the notes stay within a few times the DOM; a
    /// record putting a node under itself is not applied (the audit of 2026-11-25, L1, L2, L3).
    #[test]
    fn the_elements_touched_are_each_noted_once_and_a_node_is_never_put_under_itself() {
        let html = "<!doctype html><style>p:hover{color:red}</style><body><div id=a class=x><p id=p1>one</p><p id=p2>two</p></div><ul id=u></ul></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (a, p1, u) = (id(&live, "a"), id(&live, "p1"), id(&live, "u"));
        // Nothing takes the notes: one element changed 100 000 times.
        for n in 0..100_000 {
            live.apply(&record_of(&format!(r#"{{"o":"attr","i":{a},"n":"title","v":"{n}"}}"#)));
            live.apply(&record_of(&format!(r#"{{"o":"attr","i":{p1},"n":"title","v":"{n}"}}"#)));
        }
        assert!(live.dom.touched.len() <= 2 * live.dom().nodes.len() + 65, "{} notes for {} nodes", live.dom.touched.len(), live.dom().nodes.len());
        // One parent given 3000 children in a batch: each element once, the parent among them.
        for n in 0..3000 {
            live.apply(&record_of(&format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{},"t":"li","a":{{}},"c":[{{"i":{},"x":"item"}}]}}}}"#, 20_000 + 2 * n, 20_001 + 2 * n)));
        }
        let touched = live.take_touched();
        let mut once = touched.elements.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), touched.elements.len(), "an element noted twice");
        assert!(touched.elements.contains(&live.element(u).unwrap()));
        assert!(touched.elements.len() <= live.dom().nodes.len());
        assert!(states.follow(live.dom(), &touched).is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        // A node put under itself, and under a node that is under it: not applied; the DOM is still a tree.
        let before = nodes_and_self(live.dom(), DOCUMENT).len();
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{a},"b":null,"n":{{"i":{a},"t":"div","a":{{"id":"a","class":"x"}},"c":[{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[]}}]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{p1},"b":null,"n":{{"i":{a},"t":"div","a":{{"id":"a","class":"x"}},"c":[{{"i":{p1},"t":"p","a":{{"id":"p1"}},"c":[]}}]}}}}"#)));
        let after = nodes_and_self(live.dom(), DOCUMENT);
        assert!(after.len() <= before, "{} nodes after, {before} before", after.len());
        let mut once = after.clone();
        once.sort_unstable();
        once.dedup();
        assert_eq!(once.len(), after.len(), "a node reached twice: the DOM is no tree");
        let a_now = live.element(a).unwrap();
        assert_ne!(live.dom()[a_now].parent, Some(a_now));
        assert!(live.compile().is_ok());
    }

    /// Every node's record, in the order the page draws them.
    fn records_of(page: &CompiledPage) -> Vec<Vec<u8>> {
        let order = page.tree.descendants_and_self(page.root.expect("compiled"));
        let index: HashMap<NodeId, i32> = order.iter().enumerate().map(|(i, &n)| (n, i as i32)).collect();
        order.iter().map(|&n| record(&page.tree, n, &index)).collect()
    }

    /// A table a script writes again and again (`innerHTML`, as Scalpel's each second): the rows taken out are freed
    /// once the page no longer draws them, their places given to the next rows and their ids forgotten. The DOM stays
    /// the size of what is drawn, the states' copy stays the scripts' DOM, and the page compiled in place is the page
    /// compiled again. Before, every row ever written stayed (some 100 MB an hour in FrogLight).
    #[test]
    fn the_nodes_taken_out_are_freed_once_no_longer_drawn_and_their_places_given_to_new_ones() {
        let html = "<!doctype html><style>li:hover{color:red} .r2{font-weight:bold}</style><body><ul id=u><li>0</li></ul><p id=p>p</p></body>";
        let options = desktop_options(800.0, 600.0);
        let mut live = LiveSite::from_html(options, String::new(), String::new(), "about:blank".into(), html, None, 800.0, 600.0);
        let mut states = live.compile().unwrap().live.expect("a page with :hover has states");
        let id = |live: &LiveSite, name: &str| live.js_id(live.dom().find_by_id(DOCUMENT, name).unwrap()).unwrap();
        let (u, p) = (id(&live, "u"), id(&live, "p"));
        let mut rows: Vec<i32> = live.dom()[live.element(u).unwrap()].children.iter().map(|&c| live.js_id(c).unwrap()).collect();
        let mut next = 50_000;
        let mut sizes = Vec::new();
        for step in 0..60 {
            let old = std::mem::take(&mut rows);
            for r in &old {
                live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{r}}}"#)));
            }
            for k in 0..5 {
                let (li, text) = (next, next + 1);
                next += 2;
                live.apply(&record_of(&format!(
                    r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{li},"t":"li","a":{{"class":"r{k}"}},"c":[{{"i":{text},"x":"row {step}.{k}"}}]}}}}"#
                )));
                rows.push(li);
            }
            // Taken out, but the page shown still draws them (not compiled since): kept, and tried again.
            if step == 0 {
                assert!(live.reclaim(Some(&mut states)).is_empty(), "freed while still drawn");
            }
            let (touched, changes) = (live.take_touched(), live.take_changes());
            states.restructure(live.dom(), &touched, &changes).unwrap_or_else(|why| panic!("step {step}: {why}"));
            let freed = live.reclaim(Some(&mut states));
            assert_eq!(freed.len(), 2 * old.len(), "step {step}: each row and its text freed");
            for r in &old {
                assert_eq!(live.element(*r), None, "step {step}: row {r} still known");
            }
            sizes.push(live.dom_slots().0);
        }
        assert_eq!(sizes[2], sizes[59], "the DOM grew: {sizes:?}");
        // No place freed twice (two new nodes would share it).
        let mut free = live.dom.free.clone();
        free.sort_unstable();
        free.dedup();
        assert_eq!(free.len(), live.dom.free.len());

        // A row taken out and put back in the same batch, and one taken out twice (moved, then out): the first kept as
        // it is, the other freed once.
        let (kept, twice) = (rows[0], rows[1]);
        let kept_element = live.element(kept).unwrap();
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{kept}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{kept},"t":"li","a":{{"class":"r0"}},"c":[]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{u},"i":{twice}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"insert","p":{p},"b":null,"n":{{"i":{twice},"t":"li","a":{{"class":"r1"}},"c":[]}}}}"#)));
        live.apply(&record_of(&format!(r#"{{"o":"remove","p":{p},"i":{twice}}}"#)));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        states.restructure(live.dom(), &touched, &changes).unwrap();
        let freed = live.reclaim(Some(&mut states));
        assert!(!freed.contains(&kept) && freed.contains(&twice), "{freed:?}");
        assert_eq!(live.element(kept), Some(kept_element));
        let mut free = live.dom.free.clone();
        free.sort_unstable();
        free.dedup();
        assert_eq!(free.len(), live.dom.free.len(), "a place freed twice");

        // A row freed, put back by its script (the bridge sends it whole): made again.
        live.apply(&record_of(&format!(
            r#"{{"o":"insert","p":{u},"b":null,"n":{{"i":{twice},"t":"li","a":{{"class":"r2"}},"c":[{{"i":{next},"x":"back"}}]}}}}"#
        )));
        let back = live.element(twice).expect("made again");
        assert_eq!(live.dom()[back].attr("class"), Some("r2"));
        assert_eq!(live.dom()[live.dom()[back].children[0]].text.as_deref(), Some("back"));
        let (touched, changes) = (live.take_touched(), live.take_changes());
        states.restructure(live.dom(), &touched, &changes).unwrap();
        assert!(live.reclaim(Some(&mut states)).is_empty());

        // The states' copy is the scripts' DOM, and the page compiled in place is the page compiled again.
        let touched = live.take_touched();
        assert!(states.follow(live.dom(), &touched).is_some());
        assert_eq!(first_difference(&states.page.dom, live.dom()), None);
        let fresh = live.compile().unwrap().live.expect("states");
        assert_eq!(records_of(&states.page), records_of(&fresh.page));
    }

    #[test]
    fn a_files_address_has_three_slashes_on_every_system() {
        assert_eq!(file_href(r"C:\site\workbench.html"), "file:///C:/site/workbench.html");
        assert_eq!(file_href("C:/site/workbench.html"), "file:///C:/site/workbench.html");
        // macOS and Linux: the path's own slash is the third.
        assert_eq!(file_href("/Users/me/site/workbench.html"), "file:///Users/me/site/workbench.html");
        assert_eq!(file_href(r"\Users\me\site\workbench.html"), "file:///Users/me/site/workbench.html");
    }
}
