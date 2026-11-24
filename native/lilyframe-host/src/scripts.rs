//! A page's scripts, run by the JS bridge (`native/lilyframe-jsbridge`, ABI `lfjs_*`: QuickJS and an emulated DOM) for
//! any host, as the C# host's LilyFrameScripts runs them: the bundle's DOM given to `__lily_load`, the scripts run
//! (their precompiled bytecode given first), the page's events sent to the DOM, its timers pumped by the host's frames,
//! and what scripts change applied to the page.
//!
//! What can be applied without the HTML/CSS compiler is: a text that an element's box holds alone, changed in place (the
//! C# host's rule: the countup.js case), and attributes that are handlers. Everything else (an attribute that may
//! restyle, an element inserted or removed, a style sheet's text) needs the compiler, which the C# host runs again and
//! FrogLight does not have: those records are counted in `needs_compile` and reported once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use crate::bytecode::Bytecode;
use crate::json::{self, Json};
use crate::view::View;

/// A world of the JS bridge, as a host binds it (FrogLight loads `lilyframe_jsbridge.dll`).
pub trait JsWorld {
    /// `lfjs_call(name, arg)`: the function's text on success, its error otherwise.
    fn call(&mut self, name: &str, arg: &str) -> Result<String, String>;
    /// `lfjs_run_jobs`: promise reactions; the error of an uncaught rejection.
    fn run_jobs(&mut self) -> Result<(), String>;
    /// `lfjs_load_bytecode`: a script's envelope, used when that very source runs. False when refused.
    fn load_bytecode(&mut self, envelope: &[u8]) -> bool;
    /// Whether the bridge maps an envelope from its file and takes a script's marker for its source
    /// (`lfjs_load_bytecode_file`, both came together): a site file with an envelope is then given so, and script.load
    /// answers its marker (`take_bytecode_files`).
    fn loads_bytecode_files(&self) -> bool {
        false
    }
}

/// The page's DOM as the bundle carries it (`DOMS`).
#[derive(Debug, Clone, Default)]
pub struct Dom {
    pub href: String,
    /// The `__lily_load` NODE tree, JSON.
    pub document: String,
    /// (element id, node index): each element's node in the page.
    pub map: Vec<(i32, i32)>,
    /// `<script src>` texts by their `src` as written (the site's own files).
    pub sources: HashMap<String, String>,
}

impl Dom {
    /// Whether anything in the page can run a script: a `script` element or an `on…` handler attribute (a page
    /// without either needs no JS world: its DOM is never read).
    pub fn has_scripts(&self) -> bool {
        // In the JSON a string's quotes are escaped: an unescaped `"t":"script"` is a tag, `{"on…":` or `,"on…":` an
        // attribute's name (the DOM's names are in lower case).
        let bytes = self.document.as_bytes();
        self.document.contains(r#""t":"script""#)
            || self.document.match_indices("\"on").any(|(at, _)| {
                let rest = &bytes[at + 3..];
                let name = rest.iter().take_while(|c| c.is_ascii_alphabetic()).count();
                at > 0 && matches!(bytes[at - 1], b'{' | b',') && name > 0 && rest[name..].starts_with(b"\":")
            })
    }
}

struct HostData {
    sources: HashMap<String, String>,
    /// The site's folder (a page compiled in the process): a module the scripts import is read from it.
    site_root: Option<String>,
    element_node: HashMap<i32, usize>,
    node_element: HashMap<usize, i32>,
    messages: Vec<(String, String)>,
    /// The bridge takes envelopes by file and markers (`JsWorld::loads_bytecode_files`).
    markers: bool,
    /// Envelopes for the host to give by file before it answers (`take_bytecode_files`).
    bytecode_files: Vec<String>,
}

thread_local! {
    // While a world is called: what its host operations answer from (the page's view and the scripts' data).
    static HOST: RefCell<Option<(Rc<RefCell<HostData>>, *mut View)>> = const { RefCell::new(None) };
}

/// A host operation the DOM asked for (`__lily_host(op, arg)`), answered from the view being run; `None`: no answer.
/// A host's `lfjs_host` callback calls this.
pub fn host_op(op: &str, arg: &str) -> Option<String> {
    let (data, view) = HOST.with(|h| h.borrow().clone())?;
    // SAFETY: the pointer is set only for the duration of a call made by `Scripts` with an exclusive borrow of the
    // view, which uses the view for nothing else meanwhile.
    let view = unsafe { &mut *view };
    let mut data = data.borrow_mut();
    match op {
        "console" => {
            let a = json::parse(arg)?;
            let (level, text) = (a.array().first()?.str().unwrap_or("log"), a.array().get(1)?.str().unwrap_or(""));
            eprintln!("console.{level}: {text}");
            data.messages.push((level.to_owned(), text.to_owned()));
            None
        }
        "box" => {
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            let b = view.doc.box_of(node)?;
            let dy = view.shift(Some(node)) as f64;
            Some(format!("[{},{},{},{}]", b.x, b.y + dy, b.width, b.height))
        }
        "layout" => {
            // The CSSOM View's boxes (ABI 26): [x, y, width, height, flags (1 scrolls, 2 fixed, 4 inline), margin, border,
            // padding (left, top, right, bottom each), client width and height, scroll width and height, scroll x and y,
            // the offset parent's id (-1 for none), offset x and y]; [] for an element without a box.
            let Some(&node) = arg.trim().parse::<i32>().ok().and_then(|id| data.element_node.get(&id)) else { return Some("[]".into()) };
            let Some((b, parent)) = view.doc.read_box(node) else { return Some("[]".into()) };
            let dy = view.shift(Some(node)) as f64;
            // The root as an offset parent: the window's box around the page has no element; its html element (which the DOM
            // reads as body) stands for it.
            let parent = parent
                .and_then(|p| {
                    element_of(&view.page, &data.node_element, p).or_else(|| {
                        let html = view.page.nodes[p].children.first().copied().filter(|_| p == view.page.root())?;
                        data.node_element.get(&html).copied()
                    })
                })
                .unwrap_or(-1);
            let flags = (b.flags & crate::core::BOX_SCROLLS != 0) as u32 | ((b.flags & crate::core::BOX_FIXED != 0) as u32) << 1 | ((b.flags & crate::core::BOX_INLINE != 0) as u32) << 2;
            let mut values: Vec<f64> = vec![b.x, b.y + dy, b.width, b.height, flags as f64];
            values.extend(b.margin);
            values.extend(b.border);
            values.extend(b.padding);
            values.extend([b.client_width, b.client_height, b.scroll_width, b.scroll_height, b.scroll_x, b.scroll_y, parent as f64, b.offset_x, b.offset_y]);
            Some(format!("[{}]", values.iter().map(|v| v.to_string()).collect::<Vec<_>>().join(",")))
        }
        "script.load" => {
            let src = arg.trim_matches('"');
            let known = data
                .sources
                .get(src)
                .or_else(|| data.sources.iter().find(|(k, _)| src.ends_with(k.as_str())).map(|(_, v)| v))
                .cloned();
            if known.is_some() {
                return known;
            }
            let root = data.site_root.clone()?;
            let file = site_path(&root, src)?;
            // With an envelope from the site's build: its marker, the envelope given by file, the text never read.
            if data.markers
                && let Some((marker, envelope)) = bytecode_of_file(&root, &file)
            {
                data.bytecode_files.push(envelope);
                return Some(marker);
            }
            std::fs::read(&file).ok().map(|b| lilyframe_compiler::site::decode_text(&b))
        }
        "focus" => {
            let node = *data.element_node.get(&arg.trim().parse::<i32>().ok()?)?;
            view.doc.focus(&view.page, Some(node), false);
            None
        }
        "active" => {
            let (focused, _) = view.doc.focused();
            element_of(&view.page, &data.node_element, focused?).map(|e| e.to_string())
        }
        _ => None,
    }
}

pub(crate) fn element_of(page: &crate::page::Page, node_element: &HashMap<usize, i32>, node: usize) -> Option<i32> {
    let mut at = Some(node);
    while let Some(n) = at {
        if let Some(&e) = node_element.get(&n) {
            return Some(e);
        }
        at = page.nodes[n].parent;
    }
    None
}

/// The scripts of a page, running.
pub struct Scripts {
    data: Rc<RefCell<HostData>>,
    /// A text node's element (from the DOM tree, and the text nodes scripts give).
    text_parent: HashMap<i32, i32>,
    /// The page's style elements (a script changing one restyles the page).
    styles: std::collections::HashSet<i32>,
    started: Instant,
    next_due: Option<f64>,
    /// Records the page could not take without the compiler (structure, restyling attributes, style sheets).
    pub needs_compile: u32,
    pub texts_in_place: u32,
    /// Batches of changes compiled into the page's tree in place, and those that had to compile the whole page again.
    pub structures_in_place: u32,
    pub structures_compiled: u32,
    pub bytecode_given: u32,
    reported: bool,
    /// The page compiled in the process: the records are applied to its DOM, which is compiled again when they may
    /// change what is drawn (FrogLight's `--site`). None for a bundle's page.
    pub live: Option<crate::live::LiveSite>,
    /// How many times scripts' changes compiled the page again.
    pub compiles: u32,
}

/// A text nothing collapses or trims: no white space but single spaces between words.
fn simple(text: &str) -> bool {
    !text.is_empty()
        && !text.starts_with(' ')
        && !text.ends_with(' ')
        && !text.contains("  ")
        && text.chars().all(|c| c == ' ' || !c.is_whitespace())
}

impl Scripts {
    /// Loads the page's DOM into the world and runs its scripts (the bundle's bytecode given first).
    pub fn start(world: &mut dyn JsWorld, view: &mut View, dom: &Dom, bytecode: &[Bytecode], viewport: (f64, f64)) -> Scripts {
        Self::start_with(world, view, dom, bytecode, viewport, None)
    }

    /// As `start`, with the page compiled in the process (its DOM given the records from the first script on).
    pub fn start_with(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
    ) -> Scripts {
        Self::start_named(world, view, dom, bytecode, viewport, live, "")
    }

    /// As `start_with`, in a window of that name (`window.name`: an iframe's `name`).
    pub fn start_named(
        world: &mut dyn JsWorld,
        view: &mut View,
        dom: &Dom,
        bytecode: &[Bytecode],
        viewport: (f64, f64),
        live: Option<crate::live::LiveSite>,
        name: &str,
    ) -> Scripts {
        let mut text_parent = HashMap::new();
        let mut styles = std::collections::HashSet::new();
        if let Some(tree) = json::parse(&dom.document) {
            fn walk(n: &Json, parent: Option<i32>, out: &mut HashMap<i32, i32>, styles: &mut std::collections::HashSet<i32>) {
                let Some(id) = n.get("i").and_then(Json::int) else { return };
                if n.get("x").is_some() {
                    if let Some(p) = parent {
                        out.insert(id as i32, p);
                    }
                    return;
                }
                if n.get("t").and_then(Json::str) == Some("style") {
                    styles.insert(id as i32);
                }
                for c in n.get("c").map(Json::array).unwrap_or(&[]) {
                    walk(c, Some(id as i32), out, styles);
                }
            }
            walk(&tree, None, &mut text_parent, &mut styles);
        }
        let element_node: HashMap<i32, usize> = dom.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        let node_element = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        let mut scripts = Scripts {
            data: Rc::new(RefCell::new(HostData {
                sources: dom.sources.clone(),
                site_root: live.as_ref().map(|l| l.root().to_owned()),
                element_node,
                node_element,
                messages: Vec::new(),
                markers: world.loads_bytecode_files(),
                bytecode_files: Vec::new(),
            })),
            text_parent,
            styles,
            started: Instant::now(),
            next_due: None,
            needs_compile: 0,
            texts_in_place: 0,
            structures_in_place: 0,
            structures_compiled: 0,
            bytecode_given: 0,
            reported: false,
            live,
            compiles: 0,
        };
        for code in bytecode {
            if world.load_bytecode(&code.envelope) {
                scripts.bytecode_given += 1;
            }
        }
        // The colour scheme the page is compiled for (a bundle's: the platform's), for matchMedia to answer as its style
        // sheets do: a page that picks its theme in script (Bootstrap's color-modes.js) follows the system's dark theme
        // as Edge does (the C# host's LilyFrameScripts sends it the same way).
        let dark = scripts.live.as_ref().map_or_else(lilyframe_compiler::site::platform_dark, |l| l.color_scheme_dark());
        let load = format!(
            "{{\"href\":{},\"name\":{},\"viewport\":[{},{},1],\"colorScheme\":\"{}\",\"document\":{}}}",
            json::quote(&dom.href),
            json::quote(name),
            viewport.0,
            viewport.1,
            if dark { "dark" } else { "light" },
            dom.document
        );
        scripts.call(world, view, "__lily_load", &load);
        scripts.call(world, view, "__lily_run", "");
        scripts
    }

    fn call(&mut self, world: &mut dyn JsWorld, view: &mut View, name: &str, arg: &str) -> String {
        let started = std::time::Instant::now();
        HOST.with(|h| *h.borrow_mut() = Some((self.data.clone(), view as *mut View)));
        let result = world.call(name, arg);
        let jobs = world.run_jobs();
        let changes = world.call("__lily_mutations", "");
        HOST.with(|h| *h.borrow_mut() = None);
        let js = started.elapsed();
        let records = changes.as_ref().map(|r| r.len()).unwrap_or(0);
        if let Err(e) = &result {
            eprintln!("script: Uncaught {e}");
        }
        if let Err(e) = jobs {
            eprintln!("script: Uncaught (in promise) {e}");
        }
        if let Ok(records) = changes
            && records.len() > 2
        {
            self.apply(view, &records);
        }
        // FROG_TRACE_SCRIPTS=1: each call to the JS world over 8 ms, its script's time and its changes' (compiled into
        // the page) apart.
        let total = started.elapsed();
        if total.as_secs_f64() > 0.008 && std::env::var_os("FROG_TRACE_SCRIPTS").is_some() {
            let what = if name == "__lily_event" { arg.split(',').find(|p| p.contains("\"type\"")).unwrap_or(arg) } else { name };
            eprintln!(
                "trace: {} {:.0} ms: script {:.0} ms, changes {:.0} ms ({} bytes of records)",
                what.chars().take(60).collect::<String>(),
                total.as_secs_f64() * 1000.0,
                js.as_secs_f64() * 1000.0,
                (total - js).as_secs_f64() * 1000.0,
                records
            );
        }
        result.unwrap_or_default()
    }

    /// The frame's turn: the timers due by now (requestAnimationFrame among them), what they changed applied.
    pub fn frame(&mut self, world: &mut dyn JsWorld, view: &mut View) {
        // A window resized across a breakpoint that adds or removes boxes: the page compiled again for its size.
        if view.recompile_wanted && self.live.is_some() {
            view.recompile_wanted = false;
            self.recompile(view);
        }
        let now = view.script_clock().unwrap_or_else(|| self.started.elapsed().as_secs_f64() * 1000.0);
        if self.next_due.is_some_and(|due| due > now) {
            return;
        }
        let next = self.call(world, view, "__lily_pump", &format!("{now:.3}"));
        self.next_due = next.trim().parse().ok();
    }

    /// The window resized while the user drags its border (the system's resize loop, where the host's own loop does not
    /// run): the scripts given the new viewport and run at once, its resize event and then the animation frame it asks
    /// for (where VS Code lays its parts out), as a browser lays a page out while its window is resized.
    pub fn resize_now(&mut self, world: &mut dyn JsWorld, view: &mut View, width: f64, height: f64) {
        self.viewport(world, view, width, height);
        let now = self.started.elapsed().as_secs_f64() * 1000.0;
        self.call(world, view, "__lily_pump", &format!("{now:.3}"));
        let next = self.call(world, view, "__lily_pump", &format!("{:.3}", now + 17.0));
        self.next_due = next.trim().parse().ok();
    }

    /// When the next timer is due, for the host to wake then.
    pub fn next_wake(&self) -> Option<Instant> {
        self.next_due.map(|ms| self.started + std::time::Duration::from_secs_f64(ms.max(0.0) / 1000.0))
    }

    /// Whether a timer is due within `within` from now. A capture waits for those only, as the C# host's
    /// `LilyTopFrame.Idle`: a timer further away (a carousel's 5 s interval, a clock's minute) is not waited for, as
    /// Edge's screenshot after the page loads does not wait for it, and an interval never ends.
    pub fn wakes_within(&self, within: std::time::Duration) -> bool {
        self.next_wake().is_some_and(|due| due.saturating_duration_since(Instant::now()) <= within)
    }

    /// A mouse event on the node under the pointer (mousedown, mouseup, click…); true when a handler cancelled it.
    pub fn pointer(
        &mut self,
        world: &mut dyn JsWorld,
        view: &mut View,
        kind: &str,
        node: Option<usize>,
        x: f32,
        y: f32,
        button: u32,
    ) -> bool {
        let target = {
            let data = self.data.borrow();
            node.and_then(|n| element_of(&view.page, &data.node_element, n))
        };
        let Some(target) = target else { return false };
        let buttons = if kind == "mousedown" { 1 << button } else { 0 };
        let event = format!(
            "{{\"target\":{target},\"type\":{},\"class\":\"mouse\",\"bubbles\":true,\"cancelable\":true,\"init\":{{\"clientX\":{x},\"clientY\":{y},\"pageX\":{x},\"pageY\":{y},\"button\":{button},\"buttons\":{buttons},\"detail\":1}}}}",
            json::quote(kind)
        );
        self.call(world, view, "__lily_event", &event) == "prevented"
    }

    /// An event of the page's CSS animations or transitions on its element (CSS Animations 1 §4.2, CSS Transitions 1
    /// §6): an `AnimationEvent` or a `TransitionEvent`, which bubbles and cannot be cancelled (the C# host's
    /// `LilyFrameScripts.Css`); dropped when its element is not the DOM's.
    pub fn css(&mut self, world: &mut dyn JsWorld, view: &mut View, e: &crate::motion::CssEvent) {
        let target = {
            let data = self.data.borrow();
            element_of(&view.page, &data.node_element, e.target)
        };
        let Some(target) = target else { return };
        let (class, name) = if e.is_animation() { ("animation", "animationName") } else { ("transition", "propertyName") };
        let elapsed = if e.elapsed == 0.0 { 0.0 } else { e.elapsed };
        let event = format!(
            "{{\"target\":{target},\"type\":{},\"class\":\"{class}\",\"cancelable\":false,\"init\":{{\"{name}\":{},\"elapsedTime\":{elapsed},\"pseudoElement\":\"\"}}}}",
            json::quote(e.kind),
            json::quote(&e.name)
        );
        self.call(world, view, "__lily_event", &event);
    }

    /// A key event on the focused element (or the document's body).
    pub fn key(&mut self, world: &mut dyn JsWorld, view: &mut View, kind: &str, key: &str, mods: i32) -> bool {
        let target = {
            let data = self.data.borrow();
            view.doc.focused().0.and_then(|n| element_of(&view.page, &data.node_element, n))
        };
        let target = target.map(|t| t.to_string()).unwrap_or_else(|| "\"document\"".into());
        let event = format!(
            "{{\"target\":{target},\"type\":{},\"class\":\"keyboard\",\"bubbles\":true,\"cancelable\":true,\"init\":{{\"key\":{},\"shiftKey\":{},\"ctrlKey\":{},\"altKey\":{},\"metaKey\":{}}}}}",
            json::quote(kind),
            json::quote(key),
            mods & 1 != 0,
            mods & 2 != 0,
            mods & 4 != 0,
            mods & 8 != 0
        );
        self.call(world, view, "__lily_event", &event) == "prevented"
    }

    /// The window resized: the DOM's viewport (media queries and innerWidth in scripts).
    pub fn viewport(&mut self, world: &mut dyn JsWorld, view: &mut View, width: f64, height: f64) {
        self.call(world, view, "__lily_viewport", &format!("[{width},{height},1]"));
        // its resize event is a task: the next frame runs it, whatever timer was due later
        self.next_due = None;
    }

    /// Calls one of the page's functions by name (`--eval runScenario`), what it changes applied.
    pub fn call_function(&mut self, world: &mut dyn JsWorld, view: &mut View, name: &str, arg: &str) -> String {
        self.call(world, view, name, arg)
    }

    /// How many console messages there are so far (to read the new ones).
    pub fn message_count(&self) -> usize {
        self.data.borrow().messages.len()
    }

    pub fn messages(&self) -> Vec<(String, String)> {
        self.data.borrow().messages.clone()
    }

    /// The text of an element's box changed in place, when its box holds that text alone (the C# host's InPlace).
    fn in_place(&mut self, view: &mut View, element: i32, after: &str) -> bool {
        let Some(&node) = self.data.borrow().element_node.get(&element) else { return false };
        // Its box holds one text leaf, directly or through boxes of one child each (a button's centred block): the
        // C# host compiles the page again there; the result is that text changed.
        let mut leaf = node;
        loop {
            let children = &view.page.nodes[leaf].children;
            if children.len() != 1 {
                return false;
            }
            leaf = children[0];
            if view.page.nodes[leaf].text.is_some() {
                break;
            }
        }
        let Some(before) = view.page.nodes[leaf].text.clone() else { return false };
        if !simple(&before) || !simple(after) || !before.chars().any(|c| c.to_uppercase().ne(c.to_lowercase())) {
            return false;
        }
        if before != after {
            view.page.nodes[leaf].text = Some(after.to_owned());
            view.doc.text_changed(&view.page, leaf);
            self.texts_in_place += 1;
        }
        true
    }

    /// A page compiled in the process compiled again, for the window as it is now, and shown in place of the old.
    fn recompile(&mut self, view: &mut View) {
        let Some(live) = self.live.as_mut() else { return };
        let compiled = crate::live::recompile_into(live, view, &self.data.borrow().node_element);
        match compiled {
            Ok(dom) => {
                self.compiles += 1;
                if let Some(dom) = dom {
                    self.bind(&dom);
                }
            }
            Err(e) => eprintln!("scripts: {e}"),
        }
    }

    /// The DOM's changes compiled into the page's tree and shown (`LiveStates::restructure`, `View::rebase`); false when
    /// that cannot be done (the page is then compiled again: the view may be half changed).
    fn restructure(&mut self, view: &mut View, changes: &lilyframe_compiler::compiler::DomChanges, list: &Json) -> bool {
        let Some(live) = self.live.as_ref() else { return false };
        let started = Instant::now();
        let Some(states) = view.page.live_mut() else { return false };
        let change = match states.restructure(live.dom(), changes) {
            Ok(c) => c,
            Err(why) => {
                self.structures_compiled += 1;
                if crate::trace::enabled() {
                    eprintln!("trace: {} compiled again: {why}", batch_kinds(list));
                }
                return false;
            }
        };
        let compiled = started.elapsed().as_secs_f64() * 1000.0;
        if let Err(e) = view.rebase(&change) {
            self.structures_compiled += 1;
            eprintln!("scripts: the page's changes could not be shown in place ({e}): compiled again");
            return false;
        }
        // The elements' nodes now, for the scripts' questions (a box, the focus).
        let mut data = self.data.borrow_mut();
        data.element_node = change.element_places.iter().filter_map(|&(e, n)| live.js_id(e).map(|id| (id, n))).collect();
        data.node_element = data.element_node.iter().map(|(&e, &n)| (n, e)).collect();
        drop(data);
        self.structures_in_place += 1;
        if crate::trace::enabled() {
            let added = change.was.iter().filter(|w| w.is_none()).count();
            eprintln!(
                "trace: {} in place in {:.1} ms (compiled {:.1}): {} nodes, {} new, {} sent again ({:.1} MB)",
                batch_kinds(list),
                started.elapsed().as_secs_f64() * 1000.0,
                compiled,
                change.was.len(),
                added,
                change.records.len() - added,
                crate::trace::private_mb()
            );
        }
        true
    }

    /// The element and text maps of a DOM (after the page is compiled again).
    fn bind(&mut self, dom: &Dom) {
        let mut data = self.data.borrow_mut();
        data.element_node = dom.map.iter().map(|&(e, n)| (e, n as usize)).collect();
        data.node_element = dom.map.iter().map(|&(e, n)| (n as usize, e)).collect();
        for (src, text) in &dom.sources {
            data.sources.entry(src.clone()).or_insert_with(|| text.clone());
        }
    }

    fn apply(&mut self, view: &mut View, records: &str) {
        let Some(list) = json::parse(records) else { return };
        let before = self.needs_compile;
        let mut compile = false;
        let mut props = false;
        for m in list.array() {
            if let Some(live) = self.live.as_mut() {
                compile |= live.apply(m);
                // A field's value, a checkbox's checkedness: what the page shows of them changes.
                props |= m.get("o").and_then(Json::str) == Some("prop");
            }
            let id = |k: &str| m.get(k).and_then(Json::int).map(|v| v as i32);
            match m.get("o").and_then(Json::str).unwrap_or("") {
                "attr" => {
                    if !m.get("n").and_then(Json::str).is_some_and(|n| n.starts_with("on")) {
                        self.needs_compile += 1;
                    }
                }
                "text" => {
                    let (Some(e), Some(x)) = (id("i"), m.get("x").and_then(Json::str)) else { continue };
                    if let Some(t) = id("t") {
                        self.text_parent.insert(t, e);
                    }
                    if !self.in_place(view, e, x) {
                        self.needs_compile += 1;
                    }
                }
                "data" => {
                    let (Some(t), Some(x)) = (id("i"), m.get("x").and_then(Json::str)) else { continue };
                    match self.text_parent.get(&t).copied() {
                        Some(e) if self.in_place(view, e, x) => {}
                        _ => self.needs_compile += 1,
                    }
                }
                "raw" => {
                    // A script's text is the script's business; a style sheet's restyles the page.
                    if id("i").is_some_and(|e| self.styles.contains(&e)) {
                        self.needs_compile += 1;
                    }
                }
                "insert" | "remove" => self.needs_compile += 1,
                _ => {}
            }
        }
        // What the records changed, compiled into the page's tree in place (as a browser restyles and lays out only what
        // changed); the whole page compiled again only when that cannot be done.
        let changes = self.live.as_mut().map(|l| l.take_changes()).unwrap_or_default();
        if (self.needs_compile > before || props) && compile && !changes.is_empty() && self.restructure(view, &changes, &list) {
            return;
        }
        // A page compiled in the process is compiled again, with what changed (a text changed in place needs nothing).
        if (self.needs_compile > before || props) && compile {
            if crate::trace::enabled() {
                eprintln!("trace: batch {}", batch_kinds(&list));
            }
            self.recompile(view);
            return;
        }
        if self.needs_compile > before && !self.reported && self.live.is_none() {
            self.reported = true;
            eprintln!(
                "scripts: the page changed its structure or its style ({} records): FrogLight shows only texts changed in place \
                 until the compiler runs without .NET",
                self.needs_compile
            );
        }
    }
}

/// A batch's kinds of change and how many of each (a class and an inline style apart from other attributes).
fn batch_kinds(list: &Json) -> String {
    let mut kinds: HashMap<&str, u32> = HashMap::new();
    for m in list.array() {
        let o = m.get("o").and_then(Json::str).unwrap_or("?");
        let key = if o == "attr" { m.get("n").and_then(Json::str).map(|n| if n == "class" || n == "style" { n } else { "attr" }).unwrap_or("attr") } else { o };
        *kinds.entry(key).or_default() += 1;
    }
    let mut kinds: Vec<_> = kinds.into_iter().collect();
    kinds.sort();
    format!("{kinds:?}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn simple_texts() {
        assert!(super::simple("12,345 visitors"));
        assert!(!super::simple(" padded"));
        assert!(!super::simple("two  spaces"));
        assert!(!super::simple("line\nbreak"));
    }
}

/// A file of the site a module address names (`/C:/site/lib/x.js`, `file:///C:/site/lib/x.js`, percent-escaped),
/// read only when it is inside the site's folder.
/// A site file's full path from a script's address, when it is under the site's folder.
fn site_path(root: &str, src: &str) -> Option<String> {
    let path = src.strip_prefix("file://").unwrap_or(src);
    let path = path.split(['?', '#']).next().unwrap_or("");
    let path = lilyframe_compiler::site::unescape(path);
    let path = path.strip_prefix('/').filter(|p| p.as_bytes().get(1) == Some(&b':')).unwrap_or(&path);
    let full = lilyframe_compiler::site::full_path(path);
    let root = lilyframe_compiler::site::full_path(root);
    full.to_lowercase().starts_with(&root.to_lowercase()).then_some(full)
}

/// The marker a script file's script.load answers ("\0lfjsbc:" and its source's hash, lilyframe_jsbridge.h) and its
/// envelope's path, when the site's build made one: the hash is the file's UTF-8 bytes', read in blocks, its BOM aside
/// (as the C# host's File.ReadAllText reads it). None without an envelope or for a UTF-16 file (its text is hashed).
fn bytecode_of_file(root: &str, file: &str) -> Option<(String, String)> {
    use std::io::Read;
    let folder = std::path::Path::new(root).join(".lily").join("bytecode");
    if !folder.is_dir() {
        return None;
    }
    let mut f = std::fs::File::open(file).ok()?;
    let mut buffer = vec![0u8; 64 * 1024];
    let mut hash: u64 = 0xcbf29ce484222325;
    let mut first = true;
    loop {
        let n = f.read(&mut buffer).ok()?;
        if n == 0 {
            break;
        }
        let mut bytes = &buffer[..n];
        if first {
            first = false;
            if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
                return None;
            }
            if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
                bytes = &bytes[3..];
            }
        }
        for &b in bytes {
            hash = (hash ^ b as u64).wrapping_mul(0x100000001b3);
        }
    }
    let envelope = folder.join(format!("{hash:016x}.lfjsbc"));
    envelope.is_file().then(|| (format!("\0lfjsbc:{hash:016x}"), envelope.to_string_lossy().into_owned()))
}

/// The envelopes script.load named in its answer, for the host to give the world by file (`lfjs_load_bytecode_file`)
/// before it hands the answer over.
pub fn take_bytecode_files() -> Vec<String> {
    HOST.with(|h| h.borrow().as_ref().map(|(data, _)| std::mem::take(&mut data.borrow_mut().bytecode_files))).unwrap_or_default()
}
