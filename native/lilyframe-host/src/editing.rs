//! What the editing of a page's text (`contenteditable`: the bridge's 0897-editing.js) asks of the page as it is laid
//! out: the caret's rectangle at a place of the DOM, the place nearest a point or on the line above or below, a text
//! range's boxes; and the selection a script or an edit made, drawn with the caret.
//!
//! The bridge names places by the DOM (a text and an offset in it, before or after a node); the page has text leaves,
//! their white space collapsed, their letters transformed, cut in runs: each element's own texts are laid against the
//! leaves its node has (`OwnText`).

use std::collections::HashMap;
use std::ops::Range;

use lilyframe_compiler::html::{Dom, ElementId};

use crate::draw::{DrawList, Rect};
use crate::json::{self, Json};
use crate::live::LiveSite;
use crate::page::{Page, SharedText};
use crate::selection::{Line, Place, TextSelection};
use crate::view::View;

/// A boundary point as the bridge names it (hostPlace): in a text (its offset in UTF-16 units), before or after a node,
/// in an element that holds nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DomPlace {
    Text(i32, usize),
    Before(i32),
    After(i32),
    Inside(i32),
}

impl DomPlace {
    fn of(m: &Json) -> Option<DomPlace> {
        let v = m.array();
        let id = i32::try_from(v.get(1)?.int()?).ok()?;
        Some(match v.first()?.str()? {
            "t" => DomPlace::Text(id, v.get(2)?.num()?.max(0.0) as usize),
            "b" => DomPlace::Before(id),
            "a" => DomPlace::After(id),
            "e" => DomPlace::Inside(id),
            _ => return None,
        })
    }

    fn json(self, up: bool) -> String {
        let (kind, id, at) = match self {
            DomPlace::Text(id, at) => ("t", id, at),
            DomPlace::Before(id) => ("b", id, 0),
            DomPlace::After(id) => ("a", id, 0),
            DomPlace::Inside(id) => ("e", id, 0),
        };
        format!("[\"{kind}\",{id},{at},{up}]")
    }
}

/// The page's selection as the bridge last gave it (the record `dsel`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct DomSelection {
    anchor: DomPlace,
    focus: DomPlace,
    /// The editing host with the focus: it has the caret.
    host: Option<i32>,
    /// The caret at the end of its line, where the next one starts at the same offset.
    up: bool,
}

impl DomSelection {
    /// None for an empty one.
    pub(crate) fn of(m: &Json) -> Option<DomSelection> {
        Some(DomSelection {
            anchor: DomPlace::of(m.get("a")?)?,
            focus: DomPlace::of(m.get("f")?)?,
            host: m.get("e").and_then(Json::int).and_then(|v| i32::try_from(v).ok()),
            up: m.get("u").and_then(Json::boolean).unwrap_or(false),
        })
    }

    /// Between two places (`View::told_places`): the user's, in the page's own text.
    pub(crate) fn between(m: &Json) -> Option<DomSelection> {
        let ends = m.array();
        Some(DomSelection { anchor: DomPlace::of(ends.first()?)?, focus: DomPlace::of(ends.get(1)?)?, host: None, up: false })
    }
}

/// Where a caret stands in the page's nodes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Spot {
    Text(Place),
    /// Before a node (a `<br>`, a picture), or after it.
    Edge(usize, bool),
    Inside(usize),
}

impl Spot {
    pub(crate) fn node(self) -> usize {
        match self {
            Spot::Text(p) => p.leaf,
            Spot::Edge(n, _) | Spot::Inside(n) => n,
        }
    }

    pub(crate) fn moved(self, place: &dyn Fn(usize) -> Option<usize>) -> Option<Spot> {
        let node = place(self.node())?;
        Some(match self {
            Spot::Text(p) => Spot::Text(Place { leaf: node, ..p }),
            Spot::Edge(_, after) => Spot::Edge(node, after),
            Spot::Inside(_) => Spot::Inside(node),
        })
    }
}

/// The caret of the editing host with the focus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EditCaret {
    pub spot: Spot,
    pub up: bool,
    pub rgba: u32,
}

/// An element's own texts (its text children, in order) against the text leaves its node has for them.
struct OwnText {
    /// Each leaf, and its characters in the row of them all.
    leaves: Vec<(usize, Range<usize>)>,
    /// Each text's id, its characters in the row of them all, and where each is in it (UTF-16 units; its end too).
    texts: Vec<(i32, usize, Vec<usize>)>,
    /// For each of the texts' characters, the leaves' character it is at (their end too).
    shown: Vec<usize>,
    /// For each of the leaves' characters, the texts' character it shows.
    from: Vec<Option<usize>>,
}

/// White space the page's text may show as one space, or not at all.
fn collapses(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{0C}')
}

fn alike(a: char, b: char) -> bool {
    a == b || collapses(a) && collapses(b) || a.to_lowercase().eq(b.to_lowercase()) || a.to_uppercase().next() == b.to_uppercase().next()
}

impl OwnText {
    fn of(page: &Page, live: &LiveSite, nodes: &Places, element: ElementId) -> Option<OwnText> {
        let node = *nodes.element_node.get(&live.js_id(element)?)?;
        let mut leaves = Vec::new();
        let mut characters: Vec<char> = Vec::new();
        for leaf in own_leaves(page, nodes, node) {
            let start = characters.len();
            characters.extend(page.nodes[leaf].text.as_deref().unwrap_or("").chars());
            leaves.push((leaf, start..characters.len()));
        }
        let dom = live.dom();
        let mut texts = Vec::new();
        let mut shown = Vec::new();
        let mut from = vec![None; characters.len()];
        let mut j = 0;
        for &child in &dom[element].children {
            let (true, Some(text), Some(id)) = (dom[child].is_text(), dom[child].text.as_deref(), live.js_id(child)) else { continue };
            let start = shown.len();
            let mut units = Vec::with_capacity(text.len() + 1);
            let mut unit = 0;
            for c in text.chars() {
                units.push(unit);
                unit += c.len_utf16();
                shown.push(j);
                let Some(&s) = characters.get(j) else { continue };
                if alike(c, s) {
                    from[j] = Some(shown.len() - 1);
                    j += 1;
                } else if !collapses(c) && !matches!(c, '\u{AD}' | '\u{200B}' | '\u{FEFF}') {
                    // A letter shown as others (`text-transform`, a shaped one): the next that is the same, near.
                    let next = characters[j..].iter().take(4).position(|&s| alike(c, s)).unwrap_or(0);
                    from[j + next] = Some(shown.len() - 1);
                    j += next + 1;
                }
            }
            units.push(unit);
            texts.push((id, start, units));
        }
        shown.push(j);
        Some(OwnText { leaves, texts, shown, from })
    }

    /// The leaf and the character a text's offset is at.
    fn place(&self, text: i32, offset: usize) -> Option<Place> {
        let (_, start, units) = self.texts.iter().find(|t| t.0 == text)?;
        let at = units.partition_point(|&u| u < offset).min(units.len() - 1);
        // After the character before it (a line's end), or before its first.
        let shown = if at > 0 { self.after(start + at - 1) } else { self.shown[*start] };
        let has = |l: &&(usize, Range<usize>)| if at > 0 { l.1.start < shown && shown <= l.1.end } else { l.1.start <= shown && shown < l.1.end };
        let (leaf, range) = self.leaves.iter().find(has).or_else(|| self.leaves.iter().rev().find(|l| l.1.start <= shown))?;
        Some(Place { leaf: *leaf, offset: (shown - range.start).min(range.len()) })
    }

    /// The leaves' character after one of the texts' (where it is itself when it is not shown).
    fn after(&self, at: usize) -> usize {
        let shown = self.shown[at];
        shown + usize::from(self.from.get(shown).copied().flatten() == Some(at))
    }

    /// The text and offset of a leaf's character.
    fn text(&self, place: Place) -> Option<DomPlace> {
        let (_, range) = self.leaves.iter().find(|l| l.0 == place.leaf)?;
        let shown = range.start + place.offset.min(range.len());
        let before = |i: usize| self.from.get(i).copied().flatten();
        // After the character before it, in its text; else before the one that follows.
        let at = if place.offset > 0 { (range.start..shown).rev().find_map(before).map(|i| i + 1) } else { None };
        let (at, after) = match at {
            Some(at) => (at, true),
            None => ((shown..self.from.len()).find_map(before)?, false),
        };
        let (id, start, units) = self.texts.iter().rev().find(|t| if after { t.1 < at } else { t.1 <= at })?;
        Some(DomPlace::Text(*id, *units.get(at - start)?))
    }
}

/// The nodes of the scripts' elements, both ways (`Scripts`' own maps).
pub(crate) struct Places<'a> {
    pub element_node: &'a HashMap<i32, usize>,
    pub node_element: &'a HashMap<usize, i32>,
}

fn generated(page: &Page, n: usize) -> bool {
    page.nodes[n].name.as_deref().is_some_and(|name| name.starts_with("::"))
}

/// The text leaves an element's node has for its own texts: not its child elements', not what its style generates.
fn own_leaves(page: &Page, nodes: &Places, node: usize) -> Vec<usize> {
    let mut out = Vec::new();
    let mut stack = vec![node];
    while let Some(n) = stack.pop() {
        let Some(it) = page.nodes.get(n) else { continue };
        if n != node && (nodes.node_element.contains_key(&n) || generated(page, n) || it.style.first_line()) {
            continue;
        }
        if it.text.is_some() {
            out.push(n);
        }
        stack.extend(it.children.iter().rev().copied());
    }
    out
}

/// The element whose own text a leaf shows; None for generated text.
fn owner_of(page: &Page, live: &LiveSite, nodes: &Places, leaf: usize) -> Option<ElementId> {
    let mut at = Some(leaf);
    while let Some(n) = at {
        if generated(page, n) {
            return None;
        }
        if let Some(&id) = nodes.node_element.get(&n) {
            return live.element(id);
        }
        at = page.nodes.get(n)?.parent;
    }
    None
}

fn next_in(dom: &Dom, mut n: ElementId, back: bool) -> Option<ElementId> {
    let step = |p: ElementId, n: ElementId| {
        let c = &dom[p].children;
        let i = c.iter().position(|&x| x == n)?;
        if back { i.checked_sub(1).map(|i| c[i]) } else { c.get(i + 1).copied() }
    };
    loop {
        let p = dom[n].parent?;
        if let Some(s) = step(p, n) {
            let mut s = s;
            while let Some(&c) = if back { dom[s].children.last() } else { dom[s].children.first() } {
                s = c;
            }
            return Some(s);
        }
        n = p;
    }
}

/// The page's place of a text's offset.
fn text_place(page: &Page, live: &LiveSite, nodes: &Places, id: i32, offset: usize) -> Option<Place> {
    let text = live.element(id)?;
    OwnText::of(page, live, nodes, live.dom()[text].parent?)?.place(id, offset)
}

fn spot_of(page: &Page, live: &LiveSite, nodes: &Places, place: DomPlace) -> Option<Spot> {
    let node = |id: i32| nodes.element_node.get(&id).copied().filter(|&n| n < page.nodes.len());
    match place {
        DomPlace::Text(id, offset) => match text_place(page, live, nodes, id, offset) {
            Some(p) => Some(Spot::Text(p)),
            // (A text that shows nothing: its element.)
            None => live.dom()[live.element(id)?].parent.and_then(|p| live.js_id(p)).and_then(node).map(Spot::Inside),
        },
        DomPlace::Before(id) => node(id).map(|n| Spot::Edge(n, false)),
        DomPlace::After(id) => node(id).map(|n| Spot::Edge(n, true)),
        DomPlace::Inside(id) => node(id).map(Spot::Inside),
    }
}

/// An end of a selection in the page's text: the text shown nearest it, looking `back` or on from it.
fn text_end(page: &Page, live: &LiveSite, nodes: &Places, place: DomPlace, back: bool) -> Option<Place> {
    if let DomPlace::Text(id, offset) = place
        && let Some(p) = text_place(page, live, nodes, id, offset)
    {
        return Some(p);
    }
    let dom = live.dom();
    let (DomPlace::Text(id, _) | DomPlace::Before(id) | DomPlace::After(id) | DomPlace::Inside(id)) = place;
    let mut at = Some(live.element(id)?);
    // (So far and no further: a selection left between two texts far apart.)
    for _ in 0..4096 {
        let n = at?;
        if dom[n].is_text()
            && let Some(id) = live.js_id(n)
            && let Some(p) = text_place(page, live, nodes, id, if back { usize::MAX } else { 0 })
        {
            return Some(p);
        }
        at = next_in(dom, n, back);
    }
    None
}

/// The look of the text a node's line would have: its own, the text's in it, or the nearest around it.
fn line_look(page: &Page, node: usize) -> Option<SharedText> {
    let sized = |t: &SharedText| (t.font_size > 0.0).then(|| t.clone());
    let own = |n: usize| {
        let it = page.nodes.get(n)?;
        sized(&it.text_style).or_else(|| it.strut.as_ref().and_then(sized))
    };
    if let Some(look) = own(node) {
        return Some(look);
    }
    if let Some(look) = (node + 1..=page.subtree_end(node)).take(64).find_map(own) {
        return Some(look);
    }
    let mut at = page.nodes.get(node)?.parent;
    while let Some(n) = at {
        if let Some(look) = own(n) {
            return Some(look);
        }
        at = page.nodes[n].parent;
    }
    None
}

/// A place a caret can go, where it shows.
struct Stop {
    spot: Option<Spot>,
    line: Option<usize>,
    left: f32,
    right: f32,
    top: f32,
    bottom: f32,
}

impl Stop {
    fn across(&self, x: f32) -> f32 {
        (self.left - x).max(x - self.right).max(0.0)
    }
    fn middle(&self) -> f32 {
        (self.top + self.bottom) / 2.0
    }
}

impl View {
    /// The display list as the page is now, `whole` or the band the window is in (`follow_paint_window`): what a question
    /// about its text reads.
    fn read_text(&mut self, whole: bool) -> bool {
        if whole {
            self.doc.set_paint_window(None);
        }
        self.doc.refresh_paint().is_ok()
    }

    /// The lines of the leaves `first` to `last` as the page is now, wherever they are in it.
    fn read_lines(&mut self, first: usize, last: usize) -> Vec<Line> {
        if last >= self.page.nodes.len() || !self.read_text(false) {
            return Vec::new();
        }
        let lines = self.edit_lines(first..last + 1);
        let Some((top, bottom)) = self.doc.paint_window() else { return lines };
        // (One in the band without a line has none anywhere: a character of no width alone.)
        let mut read = |n: usize| {
            lines.iter().any(|l| l.leaf == n) || self.doc.read_box(n).is_some_and(|(b, _)| b.y >= top && b.y + b.height <= bottom)
        };
        if read(first) && read(last) || !self.read_text(true) {
            return lines;
        }
        self.edit_lines(first..last + 1)
    }

    /// The lines of the text of `nodes`, in window coordinates.
    fn edit_lines(&mut self, nodes: Range<usize>) -> Vec<Line> {
        let shifts: Vec<f32> = nodes.clone().map(|n| self.shift(Some(n))).collect();
        let mut lines = TextSelection::default();
        let first = nodes.start;
        lines.measure_nodes(&self.page, &mut self.doc, (self.bounds.x, self.bounds.y), &|n| shifts.get(n - first).copied().unwrap_or(0.0), nodes);
        lines.lines
    }

    /// Where the caret is drawn at a spot: x, top and bottom in the window; the lines of its leaf already read.
    fn caret_box(&mut self, spot: Spot, up: bool, lines: &[Line]) -> Option<(f32, f32, f32)> {
        let node = spot.node();
        self.page.nodes.get(node)?;
        let look = line_look(&self.page, node)?;
        let (ascent, descent) = self.doc.line_metrics(&look);
        let (ascent, descent) = (ascent.abs() as f32, descent.abs() as f32);
        if let Spot::Text(Place { leaf, offset }) = spot {
            let mut own: Vec<&Line> = lines.iter().filter(|l| l.leaf == leaf).collect();
            own.sort_by_key(|l| l.start);
            let end = |l: &Line| l.start + l.characters.len();
            let line = own
                .iter()
                .find(|l| if up { offset > l.start && offset <= end(l) } else { offset >= l.start && offset < end(l) })
                .or_else(|| own.iter().rev().find(|l| offset >= l.start))
                .or(own.first())
                .copied();
            if let Some(line) = line {
                let i = offset.saturating_sub(line.start).min(line.starts.len());
                // After a line feed that ends the text's last line: the line under it.
                let under = i == line.characters.len() && line.characters.last() == Some(&'\n');
                let dy = if under { line.bottom - line.top } else { 0.0 };
                let x = if under { own[0].left().min(line.left()) } else if i < line.starts.len() { line.starts[i] } else { line.end };
                return Some((x, line.baseline + dy - ascent, line.baseline + dy + descent));
            }
        }
        // No line of text: in its box, on its first line (a picture's caret is as high as it).
        let (b, _) = self.doc.read_box(node)?;
        let (dx, dy) = (self.bounds.x, self.bounds.y + self.shift(Some(node)));
        let (x, y, w, h) = (b.x as f32 + dx, b.y as f32 + dy, b.width as f32, b.height as f32);
        let line = ((look.line_height * look.font_size) as f32).max(ascent + descent);
        // (The room above it a whole pixel of the screen, as above a text: half of what is left was half a pixel lower.)
        let screen = lilyframe_ui::text::screen() as f32;
        let above = |height: f32| ((height - ascent - descent) / 2.0 * screen).floor() / screen;
        Some(match spot {
            Spot::Inside(_) => {
                let (left, top) = (x + (b.border[0] + b.padding[0]) as f32, y + (b.border[1] + b.padding[1]) as f32);
                let top = top + above(line);
                (left, top, top + ascent + descent)
            }
            Spot::Edge(n, after) => {
                let x = if after { x + w } else { x };
                if self.page.nodes[n].line_break || h <= line {
                    let top = y + above(h);
                    (x, top, top + ascent + descent)
                } else {
                    (x, y, y + h)
                }
            }
            Spot::Text(_) => {
                let top = y + above(h);
                (x, top, top + ascent + descent)
            }
        })
    }

    /// The places a caret can go in `nodes` (an editing host's, or the page's), as laid out, where they show in the window.
    fn stops(&mut self, nodes: Range<usize>, lines: &[Line]) -> Vec<Stop> {
        let mut stops = Vec::new();
        let mut has_line = vec![false; nodes.len()];
        for (i, l) in lines.iter().enumerate() {
            has_line[l.leaf - nodes.start] = true;
            let node = &self.page.nodes[l.leaf];
            if node.selectable && !node.no_pointer {
                let across = self.across(l.leaf);
                stops.push(Stop { spot: None, line: Some(i), left: l.left() - across, right: l.end.max(l.left()) - across, top: l.top, bottom: l.bottom });
            }
        }
        let texts = stops.len();
        for n in nodes.clone() {
            let node = &self.page.nodes[n];
            if node.no_pointer || !node.selectable {
                continue;
            }
            let spot = if node.line_break {
                Spot::Edge(n, false)
            } else if node.text.as_deref().is_some_and(|t| !t.is_empty()) && !has_line[n - nodes.start] {
                Spot::Text(Place { leaf: n, offset: 0 })
            } else {
                continue;
            };
            let Some((x, top, bottom)) = self.caret_box(spot, false, &[]) else { continue };
            let x = x - self.across(n);
            // (A `<br>` that ends a line of text is that line's end.)
            let middle = (top + bottom) / 2.0;
            if matches!(spot, Spot::Edge(..)) && stops[..texts].iter().any(|s| s.top <= middle && middle < s.bottom && (s.right - x).abs() < 1.0) {
                continue;
            }
            stops.push(Stop { spot: Some(spot), line: None, left: x, right: x, top, bottom });
        }
        stops
    }

    /// The place of `nodes` nearest a point of the window (`step` 0), or on the line under (1) or above (-1) a height.
    fn spot_near(&mut self, (x, y): (f32, f32), step: i32, nodes: Range<usize>) -> Option<(Spot, bool)> {
        // (That band has two windows more above and below.)
        let (top, h) = (self.bounds.y, self.bounds.h);
        if !self.read_text(y < top - h || y > top + 2.0 * h) {
            return None;
        }
        let nodes = nodes.start..nodes.end.min(self.page.nodes.len());
        let lines = self.edit_lines(nodes.clone());
        let stops = self.stops(nodes, &lines);
        let lead = match step {
            0 => {
                let away = |s: &Stop| (s.top - y).max(y - s.bottom).max(0.0);
                stops.iter().min_by(|a, b| away(a).total_cmp(&away(b)).then(a.across(x).total_cmp(&b.across(x))))?
            }
            1 => stops.iter().filter(|s| s.middle() > y).min_by(|a, b| a.middle().total_cmp(&b.middle()))?,
            _ => stops.iter().filter(|s| s.middle() < y).max_by(|a, b| a.middle().total_cmp(&b.middle()))?,
        };
        let (top, bottom) = (lead.top, lead.bottom);
        // Everything on that line, the nearest across.
        let row = stops.iter().filter(|s| s.middle() >= top && s.middle() <= bottom);
        let stop = row.min_by(|a, b| a.across(x).total_cmp(&b.across(x)).then((a.line.is_none()).cmp(&b.line.is_none())))?;
        let Some(line) = stop.line.map(|i| &lines[i]) else { return stop.spot.map(|s| (s, false)) };
        let mut at = TextSelection::index_at(line, x + self.across(line.leaf));
        let count = line.characters.len();
        let goes_on = lines.iter().any(|l| l.leaf == line.leaf && l.start == line.start + count);
        let mut up = false;
        if at == count && count > 0 {
            let last = line.characters[count - 1];
            if last == '\n' || goes_on && last.is_whitespace() {
                at -= 1;
            } else {
                up = goes_on;
            }
        }
        Some((Spot::Text(Place { leaf: line.leaf, offset: line.start + at }), up))
    }

    /// The boxes of a leaf's characters `a` to `b`, one on each line.
    fn text_boxes(&mut self, from: Place, to: Place, out: &mut Vec<String>) {
        let (first, last) = (from.leaf.min(to.leaf), from.leaf.max(to.leaf));
        let lines = self.read_lines(first, last);
        let (ox, oy) = (self.bounds.x, self.bounds.y);
        if from == to {
            let Some((x, top, bottom)) = self.caret_box(Spot::Text(from), false, &lines) else { return };
            out.push(format!("[{},{},0,{}]", x - ox - self.across(from.leaf), top - oy, bottom - top));
            return;
        }
        for l in &lines {
            let count = l.characters.len();
            let a = if l.leaf == from.leaf { from.offset.saturating_sub(l.start) } else { 0 };
            let b = if l.leaf == to.leaf { to.offset.saturating_sub(l.start).min(count) } else { count };
            if a >= b {
                continue;
            }
            let x = |i: usize| if i < l.starts.len() { l.starts[i] } else { l.end };
            out.push(format!("[{},{},{},{}]", x(a) - ox - self.across(l.leaf), l.top - oy, (x(b) - x(a)).max(0.0), l.bottom - l.top));
        }
    }

    /// The caret's rectangle this frame, in the window: x, top, bottom.
    pub(crate) fn edit_caret_place(&mut self) -> Option<(f32, f32, f32)> {
        let caret = self.edit_caret?;
        let lines = match caret.spot {
            Spot::Text(p) if p.leaf < self.page.nodes.len() => self.edit_lines(p.leaf..p.leaf + 1),
            _ => Vec::new(),
        };
        self.caret_box(caret.spot, caret.up, &lines)
    }

    /// The caret drawn over the page, in the boxes that scroll around it.
    pub(crate) fn paint_edit_caret(&mut self, list: &mut DrawList, scale: f32) {
        let Some(caret) = self.edit_caret else { return };
        if !self.caret_shows() {
            return;
        }
        let Some((x, top, bottom)) = self.edit_caret_place() else { return };
        let mut clip: Option<Rect> = None;
        let mut at = Some(caret.spot.node());
        while let Some(n) = at {
            if let Some(&(_, seen)) = self.scrollports.get(&n) {
                clip = Some(clip.map_or(seen, |c| c.intersect(&seen)));
            }
            at = self.page.nodes[n].parent;
        }
        let s = scale.max(1.0);
        let x = (x * s).floor() / s;
        if let Some(clip) = clip {
            list.push_clip(clip);
        }
        list.rect(Rect::new(x, top, s.round().max(1.0) / s, bottom - top), caret.rgba, 0.0, None);
        if clip.is_some() {
            list.pop_clip();
        }
    }

    /// What a page's scripts selected, or its editing (None: nothing), at its nodes as they are now. The caret of the
    /// editing host with the focus too.
    pub(crate) fn place_dom_selection(&mut self, live: &LiveSite, nodes: &Places, selection: Option<&DomSelection>) {
        let caret = self.edit_caret.take();
        self.edit_host = selection.and_then(|s| s.host).and_then(|id| nodes.element_node.get(&id).copied());
        let Some(s) = selection else {
            self.selection.clear();
            self.selection_told = (None, None);
            return;
        };
        let ends = if s.anchor == s.focus {
            let at = text_end(&self.page, live, nodes, s.anchor, false);
            (at, at)
        } else {
            // (Its order in the tree, by the nodes the two ends are at.)
            let start = |p: DomPlace, back: bool| text_end(&self.page, live, nodes, p, back);
            let (a, f) = (start(s.anchor, false), start(s.focus, true));
            match (a, f) {
                (Some(a), Some(f)) if (a.leaf, a.offset) > (f.leaf, f.offset) => (start(s.anchor, true), start(s.focus, false)),
                ends => ends,
            }
        };
        (self.selection.anchor, self.selection.focus) = ends;
        self.selection_told = ends;
        if s.anchor != s.focus || self.edit_host.is_none() {
            return;
        }
        let Some(spot) = spot_of(&self.page, live, nodes, s.focus) else { return };
        let rgba = s.host.and_then(|id| live.element(id)).and_then(|e| self.caret_rgba(e)).unwrap_or(0x000000FF);
        let placed = EditCaret { spot, up: s.up, rgba };
        if caret != Some(placed) {
            self.caret_shown = std::time::Instant::now();
        }
        self.edit_caret = Some(placed);
    }

    /// An element's `caret-color` as it computes, straight 0xRRGGBBAA.
    fn caret_rgba(&mut self, element: ElementId) -> Option<u32> {
        let values = self.page.live_mut()?.resolved_style(element, None, None, Some("caret-color"))?;
        lilyframe_compiler::css_color::color(&values.first()?.1)
    }

    /// The bridge's questions (`edit.at`, `edit.field`, `edit.rect`, `edit.rects`), answered in the viewport's coordinates.
    pub(crate) fn edit_question(&mut self, live: &LiveSite, nodes: &Places, op: &str, arg: &str) -> Option<String> {
        let asked = json::parse(arg)?;
        let v = asked.array();
        let (ox, oy) = (self.bounds.x, self.bounds.y);
        match op {
            // [x, y, step, the editing host (0: the page)]: a place of the DOM, and whether it is at its line's end.
            "edit.at" => {
                let point = (v.first()?.num()? as f32 + ox, v.get(1)?.num()? as f32 + oy);
                let step = v.get(2)?.num()?.clamp(-1.0, 1.0) as i32;
                let host = i32::try_from(v.get(3)?.int()?).ok()?;
                let within = if host == 0 { 0..self.page.nodes.len() } else { nodes.element_node.get(&host).copied().filter(|&n| n < self.page.nodes.len()).map(|n| n..self.page.subtree_end(n) + 1)? };
                let (spot, up) = self.spot_near(point, step, within)?;
                let element = |n: usize| nodes.node_element.get(&n).copied();
                let place = match spot {
                    Spot::Text(p) => OwnText::of(&self.page, live, nodes, owner_of(&self.page, live, nodes, p.leaf)?)?.text(p)?,
                    Spot::Edge(n, after) => if after { DomPlace::After(element(n)?) } else { DomPlace::Before(element(n)?) },
                    Spot::Inside(n) => DomPlace::Inside(element(n)?),
                };
                Some(place.json(up))
            }
            // [x, y, a text control]: the character of its text nearest the point, by its rank in its value; none for what
            // is not drawn as a field. (Its text is never given: a password's stays the page's own.)
            "edit.field" => {
                let point = (v.first()?.num()? as f32 + ox, v.get(1)?.num()? as f32 + oy);
                let n = *nodes.element_node.get(&i32::try_from(v.get(2)?.int()?).ok()?)?;
                let leaf = self.fields.get(&n)?.spec.leaf;
                let lines = leaf.map(|leaf| self.read_lines(leaf, leaf)).unwrap_or_default();
                Some(self.field_index_in(n, point, &lines.iter().collect::<Vec<_>>()).to_string())
            }
            // A place, and whether at its line's end: the caret there, [x, top, height].
            "edit.rect" => {
                let up = v.get(3).and_then(Json::boolean).unwrap_or(false);
                let spot = spot_of(&self.page, live, nodes, DomPlace::of(&asked)?)?;
                let lines = if let Spot::Text(p) = spot { self.read_lines(p.leaf, p.leaf) } else { Vec::new() };
                let (x, top, bottom) = self.caret_box(spot, up, &lines)?;
                Some(format!("[{},{},{}]", x - ox - self.across(spot.node()), top - oy, bottom - top))
            }
            // [a text, two offsets]: the boxes of what is between, one on each line (a caret's when they are the same).
            _ => {
                let id = i32::try_from(v.first()?.int()?).ok()?;
                let (a, b) = (v.get(1)?.num()?.max(0.0) as usize, v.get(2)?.num()?.max(0.0) as usize);
                let own = OwnText::of(&self.page, live, nodes, live.dom()[live.element(id)?].parent?)?;
                let (from, to) = (own.place(id, a), own.place(id, b));
                let mut out = Vec::new();
                if let (Some(from), Some(to)) = (from, to) {
                    self.text_boxes(from, to, &mut out);
                }
                Some(format!("[{}]", out.join(",")))
            }
        }
    }

    /// The two ends of what the user selected in the page's text, as the bridge takes them (`__lily_selection`).
    pub(crate) fn told_places(&self, live: &LiveSite, nodes: &Places) -> String {
        let place = |p: Option<Place>| {
            let p = p.filter(|p| p.leaf < self.page.nodes.len())?;
            Some(OwnText::of(&self.page, live, nodes, owner_of(&self.page, live, nodes, p.leaf)?)?.text(p)?.json(false))
        };
        match (place(self.selection.anchor), place(self.selection.focus)) {
            (Some(a), Some(f)) => format!("[{a},{f}]"),
            _ => "null".into(),
        }
    }
}
