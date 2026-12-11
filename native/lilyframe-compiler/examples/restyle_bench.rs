//! What a small change of a big application's DOM costs once compiled in place (`CompiledPage::restructure`): a page
//! shaped as VS Code's workbench (a few hundred elements nested deep, each with several classes, its colours custom
//! properties) under a few thousand style rules, then the changes its scripts make all day: a menu entry's `focused`
//! class moved to the next, a list row selected, a class on the workbench itself, a leaf's inline style, a submenu
//! inserted and removed, and a whole part restyled (the cost of one element, with nothing to narrow it).
//!
//! `cargo run --release --example restyle_bench -- [a style sheet's file] [rounds]`
//! Without a file, the rules are made here (the same every run). Each line: the change, how many drawn elements one
//! change restyled, its median time over the rounds, and that time per element.
use lilyframe_compiler::compiler::{compile_dom, CompileOptions, CompiledPage, DomChanges};
use lilyframe_compiler::html::{self, Dom, Element, ElementId, DOCUMENT};
use std::fmt::Write;
use std::time::Instant;

/// A sequence of numbers, the same every run.
struct Sequence(u64);

impl Sequence {
    fn next(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as usize) % below
    }
}

/// The classes the page's elements carry, and those of states its scripts set.
const PAGE_CLASSES: &[&str] = &[
    "monaco-workbench", "part", "titlebar", "activitybar", "sidebar", "editor", "statusbar", "panel", "content", "title", "title-label", "title-actions",
    "monaco-action-bar", "actions-container", "action-item", "action-label", "action-menu-item", "codicon", "monaco-list", "monaco-list-rows",
    "monaco-list-row", "monaco-tl-row", "monaco-tl-indent", "monaco-tl-twistie", "monaco-tl-contents", "monaco-icon-label", "monaco-icon-label-container",
    "monaco-icon-name-container", "label-name", "monaco-scrollable-element", "split-view-view", "split-view-container", "monaco-split-view2", "monaco-grid-view",
    "monaco-grid-branch-node", "composite", "tabs-container", "tab", "tab-label", "tab-actions", "view-lines", "view-line", "mtk1", "mtk4", "mtk6", "statusbar-item",
    "statusbar-item-label", "menubar", "menubar-menu-button", "menubar-menu-title", "monaco-menu", "monaco-menu-container", "context-view", "keybinding",
    "submenu-indicator", "menu-item-check", "pane", "pane-header", "pane-body", "monaco-pane-view", "badge", "badge-content", "editor-group-container",
    "monaco-editor", "overflow-guard", "margin", "lines-content", "editor-container", "breadcrumbs-control", "monaco-breadcrumb-item",
];
const STATE_CLASSES: &[&str] = &["focused", "selected", "active", "checked", "disabled", "expanded", "collapsed", "visible", "vertical", "horizontal", "nopanel", "nosidebar", "vs-dark", "windows", "left", "right", "dirty", "has-icon"];
const PROPERTIES: &[(&str, &[&str])] = &[
    ("color", &["var(--vscode-foreground)", "var(--vscode-c3)", "#ccc", "inherit", "var(--vscode-c11)"]),
    ("background-color", &["var(--vscode-c1)", "var(--vscode-c7)", "transparent", "#1f1f1f"]),
    ("padding", &["0 4px", "2px 8px", "0", "var(--vscode-s2)"]),
    ("margin", &["0", "0 2px", "auto"]),
    ("display", &["flex", "block", "inline-block", "flex"]),
    ("align-items", &["center", "stretch"]),
    ("height", &["22px", "100%", "35px", "auto"]),
    ("width", &["100%", "16px", "auto"]),
    ("line-height", &["22px", "1.4", "16px"]),
    ("font-size", &["13px", "11px", "12px", "inherit"]),
    ("overflow", &["hidden", "visible"]),
    ("position", &["relative", "absolute", "static"]),
    ("border", &["1px solid var(--vscode-c5)", "none", "1px solid transparent"]),
    ("border-radius", &["3px", "var(--vscode-s1)", "0"]),
    ("outline", &["1px solid var(--vscode-focusBorder)", "none"]),
    ("opacity", &["1", "0.6"]),
    ("cursor", &["pointer", "default"]),
    ("white-space", &["nowrap", "pre"]),
    ("text-overflow", &["ellipsis"]),
    ("box-sizing", &["border-box"]),
    ("flex", &["1 1 auto", "0 0 auto", "1"]),
    ("z-index", &["1", "10", "auto"]),
    ("text-decoration", &["none", "underline"]),
    ("font-weight", &["normal", "600"]),
];

/// The rules made here: the workbench's custom properties, its icon font's glyphs (one rule a glyph), then rules of
/// one to four compounds over the page's classes and others the page does not have, some with a state class or a
/// pseudo-class, a few with no class in their subject (tried against every element).
fn rules(count: usize) -> String {
    let mut seq = Sequence(7);
    let mut css = String::new();
    css.push_str(".monaco-workbench { --vscode-foreground: #cccccc; --vscode-focusBorder: #0078d4;");
    for i in 0..600 {
        let _ = write!(css, " --vscode-c{i}: #{:06x};", seq.next(0xFFFFFF));
    }
    for i in 0..40 {
        let _ = write!(css, " --vscode-s{i}: {}px;", seq.next(12));
    }
    css.push_str(" }\n.monaco-workbench { font-family: 'Segoe UI', sans-serif; font-size: 13px; line-height: 1.4; color: var(--vscode-foreground) }\n");
    css.push_str(".codicon[class*='codicon-'] { font: normal normal normal 16px/1 codicon; display: inline-block; text-align: center }\n");
    for i in 0..500 {
        let _ = writeln!(css, ".codicon-g{i}:before {{ content: '\\ea{:02x}' }}", i % 256);
    }
    let other: Vec<String> = (0..1200).map(|i| format!("x-part-{i}")).collect();
    let class = |seq: &mut Sequence, page: bool| -> String {
        if page { PAGE_CLASSES[seq.next(PAGE_CLASSES.len())].to_string() } else { other[seq.next(other.len())].clone() }
    };
    for i in 0..count {
        let compounds = 1 + seq.next(4);
        // One rule in ten is over the page's classes alone: it can match. The others name the page's classes in
        // their subjects (an element is tried against some 200 of them) and others before, which its ancestors lack.
        let page = seq.next(10) == 0;
        let mut selector = String::from(".monaco-workbench");
        for k in 0..compounds {
            selector.push_str(if seq.next(5) == 0 { ">" } else { " " });
            let last = k + 1 == compounds;
            if last && seq.next(60) == 0 {
                selector.push_str(["[role='button']", ":focus", "*", "[tabindex='0']"][seq.next(4)]);
                continue;
            }
            let of_page = page || (last && compounds > 1);
            let _ = write!(selector, ".{}", class(&mut seq, of_page));
            if seq.next(4) == 0 {
                let _ = write!(selector, ".{}", if seq.next(2) == 0 { STATE_CLASSES[seq.next(STATE_CLASSES.len())].to_string() } else { class(&mut seq, page) });
            }
            match seq.next(14) {
                0 => selector.push_str(":hover"),
                1 => selector.push_str(":not(.disabled)"),
                2 if last => selector.push_str(":focus"),
                3 if last => selector.push_str(":before"),
                _ => {}
            }
        }
        let _ = write!(css, "{selector} {{");
        for _ in 0..1 + seq.next(3) {
            let (property, values) = PROPERTIES[seq.next(PROPERTIES.len())];
            let _ = write!(css, " {property}: {};", values[seq.next(values.len())]);
        }
        css.push_str(" }\n");
        if i % 97 == 0 {
            let _ = writeln!(css, "@media (max-width: 500px) {{ .monaco-workbench .{} {{ display: none }} }}", class(&mut seq, true));
        }
    }
    css
}

/// The menu shown over the workbench: its entries (a check, a label, a keybinding, a submenu's arrow).
fn menu(name: &str, entries: usize) -> String {
    let mut h = format!("<div class='context-view monaco-component' id={name}><div class='monaco-menu-container'><div class='monaco-scrollable-element'><div class='monaco-menu'><div class='monaco-action-bar vertical'><ul class='actions-container' role='menu'>");
    for i in 0..entries {
        let _ = write!(h, "<li class='action-item' role='presentation' id={name}-{i}><a class='action-menu-item' role='menuitem' tabindex='0'><span class='menu-item-check codicon codicon-g1'></span><span class='action-label'>Entry {i}</span><span class='keybinding'>Ctrl+{i}</span><span class='submenu-indicator codicon codicon-g2'></span></a></li>");
    }
    h.push_str("</ul></div></div></div></div></div>");
    h
}

fn page(css: &str) -> String {
    let mut h = String::from("<!doctype html><html><head><style>html, body { margin: 0; height: 100%; overflow: hidden } a:hover { color: red }\n");
    h.push_str(css);
    h.push_str("</style></head><body><div class='monaco-workbench windows vs-dark' id=workbench><div class='monaco-grid-view'><div class='monaco-grid-branch-node'><div class='monaco-split-view2 vertical'><div class='monaco-scrollable-element'><div class='split-view-container'>");
    // The title bar and its menus' buttons.
    h.push_str("<div class='split-view-view visible'><div class='part titlebar'><div class='menubar' role='menubar'>");
    for i in 0..8 {
        let _ = write!(h, "<div class='menubar-menu-button' role='menuitem' id=button-{i}><div class='menubar-menu-title'>Menu {i}</div></div>");
    }
    h.push_str("</div></div></div>");
    // The activity bar.
    h.push_str("<div class='split-view-view visible'><div class='part activitybar left'><div class='content'><div class='composite-bar'><div class='monaco-action-bar vertical'><ul class='actions-container'>");
    for i in 0..8 {
        let _ = write!(h, "<li class='action-item icon{}' id=activity-{i}><a class='action-label codicon codicon-g{i}'></a><div class='badge'><div class='badge-content'>{i}</div></div><div class='active-item-indicator'></div></li>", if i == 0 { " checked" } else { "" });
    }
    h.push_str("</ul></div></div></div></div></div>");
    // The side bar: a tree of rows.
    h.push_str("<div class='split-view-view visible'><div class='part sidebar left' id=sidebar><div class='composite title'><div class='title-label'><h2>Explorer</h2></div></div><div class='content'><div class='monaco-pane-view'><div class='pane vertical expanded'><div class='pane-header expanded'><h3 class='title'>Files</h3></div><div class='pane-body'><div class='monaco-list' role='tree'><div class='monaco-scrollable-element'><div class='monaco-list-rows'>");
    for i in 0..40 {
        let _ = write!(h, "<div class='monaco-list-row' role='treeitem' id=row-{i} style='top: {}px; height: 22px'><div class='monaco-tl-row'><div class='monaco-tl-indent' style='width: 8px'></div><div class='monaco-tl-twistie codicon codicon-g3 collapsed'></div><div class='monaco-tl-contents'><div class='monaco-icon-label'><div class='monaco-icon-label-container'><span class='monaco-icon-name-container'><a class='label-name' id=name-{i}>file-{i}.rs</a></span></div></div></div></div></div>", i * 22);
    }
    h.push_str("</div></div></div></div></div></div></div></div></div>");
    // The editor: its tabs and its lines.
    h.push_str("<div class='split-view-view visible'><div class='part editor'><div class='content'><div class='editor-group-container active'><div class='title tabs'><div class='tabs-container' role='tablist'>");
    for i in 0..6 {
        let _ = write!(h, "<div class='tab{}' role='tab' id=tab-{i}><div class='monaco-icon-label tab-label'><div class='monaco-icon-label-container'><span class='monaco-icon-name-container'><a class='label-name'>file-{i}.rs</a></span></div></div><div class='tab-actions'><div class='monaco-action-bar'><ul class='actions-container'><li class='action-item'><a class='action-label codicon codicon-g9'></a></li></ul></div></div></div>", if i == 0 { " active selected" } else { "" });
    }
    h.push_str("</div></div><div class='editor-container'><div class='monaco-editor vs-dark'><div class='overflow-guard'><div class='margin'></div><div class='monaco-scrollable-element'><div class='lines-content'><div class='view-lines'>");
    for i in 0..40 {
        let _ = write!(h, "<div class='view-line' style='top: {}px; height: 19px'><span><span class='mtk1'>let </span><span class='mtk4'>value_{i}</span><span class='mtk1'> = </span><span class='mtk6'>{i}</span><span class='mtk1'>;</span></span></div>", i * 19);
    }
    h.push_str("</div></div></div></div></div></div></div></div></div></div>");
    // The status bar.
    h.push_str("<div class='split-view-view visible'><div class='part statusbar'><div class='left-items items-container'>");
    for i in 0..12 {
        let _ = write!(h, "<div class='statusbar-item left' id=status-{i}><a class='statusbar-item-label' role='button' tabindex='-1'><span class='codicon codicon-g{i}'></span>Item {i}</a></div>");
    }
    h.push_str("</div></div></div></div></div></div></div></div>");
    h.push_str(&menu("menu", 20));
    h.push_str("</div></body></html>");
    h
}

fn id(dom: &Dom, name: &str) -> ElementId {
    dom.find_by_id(DOCUMENT, name).unwrap_or_else(|| panic!("#{name}"))
}

/// An attribute set (None: removed), its value before noted, as FrogLight's live DOM notes it.
fn set(page: &mut CompiledPage, changes: &mut DomChanges, name: &str, attr: &str, value: Option<&str>) {
    let e = id(&page.dom, name);
    changes.note_previous(e, attr, page.dom[e].attr(attr));
    match value {
        Some(v) => page.dom[e].set_attr(attr, v.to_string()),
        None => {
            page.dom[e].remove_attr(attr);
        }
    }
    changes.attributes.insert(e);
}

/// A subtree read from HTML, made in the page's DOM (not yet under an element).
fn subtree(dom: &mut Dom, markup: &str) -> ElementId {
    let parsed = html::parse_with(&format!("<!doctype html><html><body>{markup}</body></html>"), false, true);
    let body = parsed.find(DOCUMENT, "body").expect("a body");
    fn copy(from: &Dom, e: ElementId, to: &mut Dom) -> ElementId {
        let mut made = Element::new(&from[e].tag);
        made.text = from[e].text.clone();
        for (k, v) in &from[e].attributes {
            made.set_attr(k, v.to_string());
        }
        let made = to.create(made);
        for &c in &from[e].children {
            let child = copy(from, c, to);
            to.add(made, child);
        }
        made
    }
    let first = parsed[body].children[0];
    copy(&parsed, first, dom)
}

struct Line {
    name: &'static str,
    elements: usize,
    changed: usize,
    times: Vec<f64>,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let file = args.first().filter(|a| a.parse::<usize>().is_err());
    let rounds: usize = args.iter().find_map(|a| a.parse().ok()).unwrap_or(200);
    let css = match file {
        Some(path) => std::fs::read_to_string(path).expect("the style sheet"),
        None => rules(6000),
    };
    let options = || CompileOptions { color_scheme_dark: Some(true), ..lilyframe_compiler::site::desktop_options(1300.0, 820.0) };
    let started = Instant::now();
    let mut page = compile_dom(html::parse_with(&page(&css), false, true), options());
    assert!(page.has_states(), "the page keeps its compilation");
    let drawn = page.element_nodes().map_or(0, |m| m.len());
    println!("compiled in {:.0} ms: {} drawn elements, {} nodes, {} KB of style sheets", started.elapsed().as_secs_f64() * 1000.0, drawn, page.tree.nodes.len(), css.len() / 1024);
    let mut lines: Vec<Line> = Vec::new();
    let timed = |lines: &mut Vec<Line>, name: &'static str, page: &mut CompiledPage, changes: DomChanges| {
        let t = Instant::now();
        let r = page.restructure(&changes).unwrap_or_else(|why| panic!("{name}: not compiled in place ({why})"));
        let ms = t.elapsed().as_secs_f64() * 1000.0;
        match lines.iter_mut().find(|l| l.name == name) {
            Some(line) => line.times.push(ms),
            None => lines.push(Line { name, elements: r.restyled, changed: r.count, times: vec![ms] }),
        }
    };
    let body = page.dom.find(DOCUMENT, "body").unwrap();
    for round in 0..rounds {
        // A menu's hover: the entry under the pointer takes `focused`, the one before loses it.
        let (from, to) = (round % 20, (round + 1) % 20);
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, &format!("menu-{from}"), "class", Some("action-item"));
        set(&mut page, &mut changes, &format!("menu-{to}"), "class", Some("action-item focused"));
        timed(&mut lines, "menu entry focused", &mut page, changes);
        // A row of the tree selected, the one before no longer.
        let (from, to) = (round % 40, (round + 1) % 40);
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, &format!("row-{from}"), "class", Some("monaco-list-row"));
        set(&mut page, &mut changes, &format!("row-{to}"), "class", Some("monaco-list-row focused selected"));
        timed(&mut lines, "list row selected", &mut page, changes);
        // A leaf's class.
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, &format!("name-{to}"), "class", Some(if round % 2 == 0 { "label-name dirty" } else { "label-name" }));
        timed(&mut lines, "leaf class", &mut page, changes);
        // A row's place (its inline style), as a list scrolled.
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, &format!("row-{to}"), "style", Some(&format!("top: {}px; height: 22px", to * 22 + round % 7)));
        timed(&mut lines, "row inline style", &mut page, changes);
        // A menu button of the title bar opened.
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, &format!("button-{}", round % 8), "class", Some(if round % 2 == 0 { "menubar-menu-button open" } else { "menubar-menu-button" }));
        timed(&mut lines, "menu button open", &mut page, changes);
        // A class on the workbench: what its rules reach under it.
        let mut changes = DomChanges::default();
        set(&mut page, &mut changes, "workbench", "class", Some(if round % 2 == 0 { "monaco-workbench windows vs-dark nopanel" } else { "monaco-workbench windows vs-dark" }));
        timed(&mut lines, "workbench class", &mut page, changes);
        if round % 4 == 0 {
            // A submenu shown, then taken out.
            let sub = subtree(&mut page.dom, &menu("submenu", 12));
            page.dom.add(body, sub);
            timed(&mut lines, "submenu inserted", &mut page, DomChanges { parents: [body].into(), ..Default::default() });
            let mut changes = DomChanges::default();
            set(&mut page, &mut changes, "submenu-3", "class", Some("action-item focused"));
            timed(&mut lines, "submenu entry focused", &mut page, changes);
            page.dom.detach(sub);
            timed(&mut lines, "submenu removed", &mut page, DomChanges { parents: [body].into(), ..Default::default() });
            // The side bar restyled whole (an attribute the invalidation does not know): every element's own cost.
            let side = id(&page.dom, "sidebar");
            page.dom[side].set_attr("lang", if round % 8 == 0 { "fr" } else { "en" }.to_string());
            timed(&mut lines, "side bar restyled whole", &mut page, DomChanges { attributes: [side].into(), ..Default::default() });
        }
    }
    // The page as compiled from scratch (the contract): a cheap check that the bench measures right work.
    let fresh = compile_dom(page.dom.clone(), options());
    let live = page.tree.descendants_and_self(page.root.unwrap()).len();
    assert_eq!(live, fresh.tree.descendants_and_self(fresh.root.unwrap()).len(), "as many nodes as the page compiled again");
    println!("{:<26} {:>8} {:>8} {:>10} {:>10} {:>12}", "change", "elements", "changed", "median ms", "best ms", "us/element");
    for line in &mut lines {
        line.times.sort_by(|a, b| a.partial_cmp(b).unwrap());
        let median = line.times[line.times.len() / 2];
        println!("{:<26} {:>8} {:>8} {:>10.3} {:>10.3} {:>12.1}", line.name, line.elements, line.changed, median, line.times[0], median * 1000.0 / line.elements.max(1) as f64);
    }
}
