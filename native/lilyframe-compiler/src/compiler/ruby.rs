//! Ruby (CSS Ruby 1) as Chromium lays it out: a ruby stays an inline box (or a block), and what comes since the last
//! annotation in it is the base of the next one (Blink's `RubyColumn`). Each column is one box of the line: its annotation,
//! a line as wide as the column, over the base's line (`ruby-position: under`: below it). The annotation is no part of the
//! line's height: the column's block margin on that side takes it out again. Its line puts it where it goes, clear of the em
//! boxes of all the line's bases (`UiContain::RubyColumn`, whose `inset` says what the core has to know of the two texts).
//!
//! Left out: a break inside a base (Chromium breaks a long one).
use super::Compilation;
use super::build::{anonymous_style, points, text_align_of};
use crate::computed::{Computed, LineHeightKind};
use crate::html::ElementId;
use crate::node::{Node, NodeId, TextStyle, shared_name};
use crate::ui::{lot48::TEXT_JUSTIFY_SHIFT, *};
use crate::values::is_collapsible;
use std::rc::Rc;

/// What a box is of ruby (`RareComputed::ruby`); its `display` is that of the same box without ruby.
pub const CONTAINER: u8 = 1;
pub const TEXT: u8 = 2;

/// A line of text over and under its baseline: its content area, and its em box in it, by which annotations and bases stack.
#[derive(Clone, Copy, Debug)]
struct FontBox {
    content: [f64; 2],
    em: [f64; 2],
}

impl FontBox {
    /// Of a font `size` big, `em` of it over the baseline (whole pixels, no more than the content area); lines with a
    /// `central` baseline have half of each on each side (the core's `em_edges`).
    fn of((ascent, descent): (f64, f64), em: f64, size: f64, central: bool) -> FontBox {
        if !central {
            return FontBox { content: [ascent, descent], em: [em.ceil().min(ascent), (size - em).ceil().min(descent)] };
        }
        let area = ascent + descent;
        let under = (area / 2.0).floor();
        let spare = ((area - size) / 2.0).floor().max(0.0);
        FontBox { content: [area - under, under], em: [area - under - spare, under - spare] }
    }
}

/// An annotation's box once built, until its column takes it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Annotation {
    font: FontBox,
    font_size: f64,
    under: bool,
}

/// How far the annotations at a ruby's two ends may reach over the text beside it: its first and last columns, each with
/// its reach, and which text gives them room.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Overhang {
    columns: [Option<(NodeId, f64)>; 2],
    font_size: f64,
    spaces: bool,
}

/// A physical side of a box.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Side {
    Top,
    Right,
    Bottom,
    Left,
}

impl Side {
    fn of(self, edges: &mut UiEdgeLengths) -> &mut UiLength {
        match self {
            Side::Top => &mut edges.top,
            Side::Right => &mut edges.right,
            Side::Bottom => &mut edges.bottom,
            Side::Left => &mut edges.left,
        }
    }
}

/// The sides of a box where its lines start and end, and where its blocks start and end, in a writing mode.
fn sides(style: &UiStyle) -> [Side; 4] {
    let (inline, block) = match style.writing_mode {
        UiWritingMode::HorizontalTb => ([Side::Left, Side::Right], [Side::Top, Side::Bottom]),
        UiWritingMode::VerticalLr => ([Side::Top, Side::Bottom], [Side::Left, Side::Right]),
        UiWritingMode::SidewaysLr => ([Side::Bottom, Side::Top], [Side::Left, Side::Right]),
        _ => ([Side::Top, Side::Bottom], [Side::Right, Side::Left]),
    };
    let [start, end] = if style.text_direction == UiTextDirection::Rtl { [inline[1], inline[0]] } else { inline };
    [start, end, block[0], block[1]]
}

/// Whether a line's over side is where the blocks end: `vertical-lr`, whose lines go to the right with their tops there.
fn over_is_after(style: &UiStyle) -> bool {
    style.writing_mode == UiWritingMode::VerticalLr
}

/// The room at each side of a text `count` characters may be parted in, `space` narrower than its column (`ruby-align`).
fn insets(align: &str, space: f64, parted: usize) -> [f64; 2] {
    match align {
        "start" => [0.0, space],
        "space-between" if parted > 0 => [0.0, 0.0],
        "center" | "space-between" => [space / 2.0; 2],
        _ => [space / (parted + 1) as f64 / 2.0; 2],
    }
}

/// The blank a text gives an annotation beside it to reach over (`ruby-overhang: spaces`), from its end or from its
/// start: its spaces there, then the empty part of the character after them, in ems: half of a full-width bracket that
/// has its ink on the other side, a quarter of a middle dot. (A tab's width depends on where it is: it ends the blank.)
fn blank(text: &str, from_end: bool) -> (String, f64) {
    let space = |c: &char| matches!(c, ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}');
    let mut characters: Box<dyn Iterator<Item = char>> = if from_end { Box::new(text.chars().rev()) } else { Box::new(text.chars()) };
    let mut spaces = String::new();
    let mut next = characters.next();
    while let Some(c) = next.filter(space) {
        spaces.push(c);
        next = characters.next();
    }
    let part = match next {
        Some('\u{B7}' | '\u{2027}' | '\u{30FB}') => 0.25,
        Some('）' | '」' | '』' | '】' | '〗' | '〕' | '〉' | '》' | '〙' | '〛' | '］' | '｝' | '｠') if from_end => 0.5,
        Some('（' | '「' | '『' | '【' | '〖' | '〔' | '〈' | '《' | '〘' | '〚' | '［' | '｛' | '｟') if !from_end => 0.5,
        _ => 0.0,
    };
    (spaces, part)
}

/// How many places between the characters of a text room may go in: beside a CJK character.
fn parted(text: &str) -> usize {
    let wide = |c: char| matches!(c as u32, 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFF01..=0xFF60 | 0x20000..=0x3FFFD);
    let text: Vec<char> = text.trim().chars().collect();
    text.windows(2).filter(|pair| wide(pair[0]) || wide(pair[1])).count()
}

impl Compilation {
    fn font_box(&self, c: &Computed) -> FontBox {
        let size = c.font_size;
        let (ascent, descent, em) = crate::site::em_box(&self.face_of(c), size).unwrap_or((size * 0.8, size * 0.2, size * 0.8));
        FontBox::of((ascent, descent), em, size, super::apply::vertical_text(c))
    }

    /// How far the em boxes of the texts of `nodes` reach over their baseline and under it, each text in the face that draws
    /// it (Blink's `ComputeEmHeight`); a ruby among them with its annotation. `None` without text.
    fn em_reach(&self, nodes: &[NodeId], central: bool) -> Option<[f64; 2]> {
        let mut reach: Option<[f64; 2]> = None;
        let mut left: Vec<NodeId> = nodes.to_vec();
        while let Some(id) = left.pop() {
            let n = &self.tree[id];
            let own = if n.text.as_deref().is_some_and(|text| !is_collapsible(text)) {
                let style = &n.text_style;
                let face = style.face.as_deref().map(|face| face.split_once('\u{1}').map_or(face, |(glyphs, _)| glyphs));
                let Some((ascent, descent, em)) = face.and_then(|face| crate::site::em_box(face, style.font_size)) else { continue };
                FontBox::of((ascent, descent), em, style.font_size, central).em
            } else if n.style.contain.has(UiContain::RubyColumn) {
                let Some((mut own, side, past)) = self.column_reach(id, central) else { continue };
                own[side] += past;
                own
            } else {
                if n.style.display == UiDisplay::Inline {
                    left.extend(&n.children);
                }
                continue;
            };
            reach = Some(reach.map_or(own, |reach| [reach[0].max(own[0]), reach[1].max(own[1])]));
        }
        reach
    }

    /// How far the base of a ruby column in another's base reaches, and its annotation past it: on which side, by how much.
    fn column_reach(&self, column: NodeId, central: bool) -> Option<([f64; 2], usize, f64)> {
        let n = &self.tree[column];
        let line = n.children.iter().position(|&child| self.tree[child].name.as_deref() == Some("#ruby-base"))?;
        let base = self.em_reach(&self.tree[n.children[line]].children, central)?;
        let under = (line == 0) != over_is_after(&n.style);
        Some((base, usize::from(under), points(n.style.inset.right) + points(n.style.inset.top)))
    }

    /// The room above and below the content area in a line of the text of `c`.
    fn leading(&self, c: &Computed, font: FontBox) -> [f64; 2] {
        let content = font.content[0] + font.content[1];
        let line = match c.line_height_kind {
            LineHeightKind::Normal => self.options.font_metrics.as_ref().and_then(|m| m(&self.face_of(c), c.font_size)).map_or(content, |m| m.1),
            LineHeightKind::Number => c.line_height * c.font_size,
            LineHeightKind::Length => c.line_height,
        };
        let scale = lilyframe_truetype::screen_scale();
        let over = ((line - content) / 2.0 * scale).floor() / scale;
        [over, line - content - over]
    }

    /// An annotation's own computed values: one line of its content area, whatever its `line-height`.
    pub(super) fn annotation_line(&self, c: &mut Computed) {
        if c.ruby == TEXT {
            let font = self.font_box(c);
            (c.line_height_kind, c.line_height) = (LineHeightKind::Length, font.content[0] + font.content[1]);
        }
    }

    /// An element of ruby is closed: an annotation is kept for its ruby, a ruby puts its annotations over their bases.
    pub(super) fn close_ruby(&mut self, element: ElementId, node: NodeId, c: &Computed, children: &mut Vec<NodeId>) {
        let contains = c.ruby == CONTAINER;
        if contains {
            self.rubies.insert(element);
            if children.iter().any(|child| self.annotations.contains_key(child)) {
                self.ruby_columns(node, c, children);
            }
        } else if !self.rubies.is_empty() {
            self.rubies.remove(&element);
        }
        // (An annotation in anything else is an inline box.)
        if !self.annotations.is_empty() {
            for child in children.iter() {
                self.annotations.remove(child);
            }
        }
        if !self.overhangs.is_empty() {
            self.overhang(children);
        }
        if c.ruby == TEXT && self.tree[node].style.display == UiDisplay::Inline {
            let under = c.text_other.get("ruby-position").is_some_and(|p| p == "under");
            self.annotations.insert(node, Annotation { font: self.font_box(c), font_size: c.font_size, under });
        }
    }

    fn ruby_columns(&mut self, ruby: NodeId, c: &Computed, children: &mut Vec<NodeId>) {
        let word = |name: &str, or: &str| c.text_other.get(name).cloned().unwrap_or_else(|| or.to_string());
        let (align, over) = (word("ruby-align", "space-around"), word("ruby-overhang", "auto"));
        let (base, count) = (self.font_box(c), children.len());
        let leading = self.leading(c, base);
        let (mut content, mut font_size, mut ends) = (Vec::new(), 0.0, [None; 2]);
        // (As if the ruby came after a space, or started its line.)
        let mut spaced = true;
        for (at, child) in std::mem::take(children).into_iter().enumerate() {
            let Some(annotation) = self.annotations.remove(&child) else {
                content.push(child);
                continue;
            };
            let held = std::mem::take(&mut content);
            self.keep_spaces(&held, &mut spaced);
            self.keep_spaces(&[child], &mut spaced);
            let widths = (over != "none").then(|| (self.text_run(&held), self.text_run(&[child])));
            let column = self.ruby_column(ruby, c, (base, leading), held, child, annotation);
            // Wider than its base, it may reach over the text beside: half its font size at most, or as far as the
            // spaces there go (`ruby-overhang: spaces`).
            if let Some((Some((base_width, text)), Some((width, _)))) = widths
                && width > base_width
            {
                let most = if over == "spaces" { f64::INFINITY } else { annotation.font_size / 2.0 };
                let [start, end] = insets(&align, width - base_width, parted(&text)).map(|inset| inset.min(most));
                if children.is_empty() {
                    ends[0] = Some((column, start));
                }
                if at + 1 == count {
                    ends[1] = Some((column, end));
                }
                font_size = c.font_size;
            }
            children.push(column);
        }
        children.append(&mut content);
        if ends.iter().any(Option::is_some) {
            self.overhangs.insert(ruby, Overhang { columns: ends, font_size, spaces: over == "spaces" });
        }
    }

    /// One column: `content`, its base, and the annotation `text`.
    fn ruby_column(&mut self, ruby: NodeId, c: &Computed, (base, leading): (FontBox, [f64; 2]), mut content: Vec<NodeId>, text: NodeId, annotation: Annotation) -> NodeId {
        let central = super::apply::vertical_text(c);
        let reach = self.em_reach(&content, central);
        // A column of no base has the line of one all the same (a word joiner takes no room and draws nothing).
        if content.iter().all(|&n| self.tree[n].text.as_deref().is_some_and(is_collapsible)) {
            content = vec![self.text_leaf("\u{2060}", c)];
        }
        let centered = {
            let mut c = c.clone();
            let align = c.text_other.get("ruby-align").cloned();
            c.text_align = if align.as_deref() == Some("start") { "start" } else { "center" }.into();
            Rc::make_mut(&mut c.text_other).retain(|property, _| property != "text-align-last" && property != "text-justify");
            let shares = match align.as_deref() {
                Some("start" | "center") => 0,
                Some("space-between") => 4,
                _ => 5,
            };
            UiTextAlign(text_align_of(&c).0 | shares << TEXT_JUSTIFY_SHIFT)
        };
        let outer = *self.tree[ruby].style;
        let boxed = |display, text_align| UiStyle { display, text_align, writing_mode: outer.writing_mode, text_direction: outer.text_direction, ..anonymous_style() };
        // Emphasis marks: the base's go past the annotation of their side, all of them in the column's own room.
        let marks = self.take_marks(&content);
        let own = self.take_marks(&self.tree[text].children.clone());
        let (far_side, near_side) = (usize::from(annotation.under), usize::from(!annotation.under));
        let mut line = Node::new(boxed(UiDisplay::Block, centered));
        line.style.contain |= UiContain::Anonymous;
        line.name = Some(shared_name("#ruby-base"));
        line.strut = Some(TextStyle { emphasis: None, ..self.strut_of(c) }.into());
        let line = self.tree.add_node(line);
        self.tree.add(line, &content);

        let font = annotation.font;
        let em = self.em_reach(&self.tree[text].children, central).unwrap_or(font.em);
        if marks[far_side] > 0.0 {
            self.clear_marks(&content, annotation.under, em[0] + em[1] + own[0] + own[1]);
        }
        // Before the base or after it, in the order of the blocks.
        let after = annotation.under != over_is_after(&outer);
        let [_, _, block_start, block_end] = sides(&outer);
        let (near, far) = if after { (block_start, block_end) } else { (block_end, block_start) };
        let style = &mut self.tree[text].style;
        style.display = UiDisplay::Block;
        style.text_align = centered;
        (style.width, style.height) = (UiLength::Auto, UiLength::Auto);
        // What is on each side of its lines, its margin apart.
        let mut edge = |side: Side| {
            let border = match side {
                Side::Top => style.border.top,
                Side::Right => style.border.right,
                Side::Bottom => style.border.bottom,
                Side::Left => style.border.left,
            };
            (points(*side.of(&mut style.padding)) + border, points(*side.of(&mut style.margin)))
        };
        let ((near_edge, near_margin), (far_edge, far_margin)) = (edge(near), edge(far));
        if after {
            // The column's baseline is its base's.
            style.contain |= UiContain::NoBaseline;
        }

        let mut column = Node::new(boxed(UiDisplay::InlineBlock, text_align_of(c)));
        column.style.contain |= UiContain::RubyColumn;
        let taken = font.content[0] + font.content[1] + near_edge + near_margin + far_edge + far_margin;
        *far.of(&mut column.style.margin) = UiLength::Points(-taken);
        column.style.inset = UiEdgeLengths {
            left: reach.map_or(UiLength::Auto, |reach| UiLength::Points(reach[far_side])),
            right: UiLength::Points(em[near_side] + own[near_side] + near_edge + near_margin),
            top: UiLength::Points(em[far_side] + own[far_side] + marks[far_side] + far_edge + far_margin),
            bottom: UiLength::Points(font.content[near_side] + near_edge),
        };
        // (What its line leaves of the marks on the base's other side.)
        let rest = marks[near_side] - (base.content[near_side] - base.em[near_side] + leading[near_side]);
        if marks[near_side] > 0.0 && rest > 0.0 {
            *near.of(&mut column.style.padding) = UiLength::Points(rest);
            *near.of(&mut column.style.margin) = UiLength::Points(-rest);
        }
        column.name = Some(shared_name("#ruby-column"));
        column.strut = Some(TextStyle { emphasis: None, ..self.strut_of(c) }.into());
        let column = self.tree.add_node(column);
        self.tree.add(column, &if after { [line, text] } else { [text, line] });
        column
    }

    /// The spaces at the ends of `nodes`, a base or an annotation, which has lines of its own here: a ruby's white space
    /// collapses as if it were on one line, its bases and annotations one after the other, so that all of them are kept but
    /// after another (`spaced`).
    fn keep_spaces(&mut self, nodes: &[NodeId], spaced: &mut bool) {
        let mut found = Vec::new();
        self.line_texts(nodes, &mut found);
        let blank = |c: char| matches!(c, ' ' | '\t' | '\n' | '\r');
        let kept = "\u{A0}";
        for (at, leaf) in found.iter().enumerate() {
            let Some(leaf) = *leaf else {
                *spaced = false;
                continue;
            };
            if !matches!(self.tree[leaf].style.white_space, UiWhiteSpace::Normal | UiWhiteSpace::NoWrap) {
                *spaced = false;
                continue;
            }
            let text = self.tree[leaf].text.clone().unwrap_or_default();
            let mut new = text.clone();
            let whole = text.chars().all(blank);
            if at == 0 && !*spaced && text.starts_with(blank) {
                new = format!("{kept}{}", new.trim_start_matches(blank));
            }
            if at + 1 == found.len() && !whole && text.ends_with(blank) {
                new.truncate(new.trim_end_matches(blank).len());
                new.push_str(kept);
            } else if at + 1 == found.len() && at > 0 && whole && !*spaced {
                new = kept.to_string();
            }
            if new != text {
                self.tree[leaf].text = Some(new);
            }
            *spaced = text.ends_with(blank);
        }
    }

    /// The texts of `nodes` in the order of their line, `None` for each other box on it.
    fn line_texts(&self, nodes: &[NodeId], found: &mut Vec<Option<NodeId>>) {
        for &id in nodes {
            let n = &self.tree[id];
            match n.text.as_deref() {
                Some("") => {}
                Some(_) => found.push(Some(id)),
                None if n.style.display == UiDisplay::None || matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.float != UiFloat::None => {}
                None if n.style.display == UiDisplay::Inline && !n.children.is_empty() => self.line_texts(&n.children, found),
                None if n.style.display == UiDisplay::Inline && n.image.is_none() => {}
                None => found.push(None),
            }
        }
    }

    /// The width of a run of plain text, and the text: None where it holds anything else than text and inline boxes
    /// without edges.
    fn text_run(&self, nodes: &[NodeId]) -> Option<(f64, String)> {
        let (mut width, mut whole) = (0.0, String::new());
        let mut left: Vec<NodeId> = nodes.iter().rev().copied().collect();
        while let Some(id) = left.pop() {
            let n = &self.tree[id];
            if let Some(text) = n.text.as_deref() {
                let shown = crate::values::collapse(text);
                let style = &n.text_style;
                width += self.options.text_width.as_ref()?(style.face.as_deref()?, style.font_size, &shown)?
                    + style.letter_spacing * shown.chars().count() as f64;
                whole.push_str(&shown);
                continue;
            }
            let s = &n.style;
            let edge = |l: UiLength| l == UiLength::Zero || l == UiLength::Points(0.0) || l == UiLength::Auto;
            if s.display != UiDisplay::Inline || ![s.margin.left, s.margin.right, s.padding.left, s.padding.right].into_iter().all(edge) || s.border.left + s.border.right > 0.0 {
                return None;
            }
            left.extend(n.children.iter().rev());
        }
        Some((width, whole))
    }

    /// The rubies among `children` drawn over the text beside them, as far as it goes: text of a font no larger than the
    /// ruby's (Blink's `CanApplyStartOverhang` and `CommitPendingEndOverhang`). The column's margin gives its room back.
    fn overhang(&mut self, children: &[NodeId]) {
        for (at, ruby) in children.iter().enumerate() {
            let Some(Overhang { columns, font_size, spaces }) = self.overhangs.remove(ruby) else { continue };
            for (end, column) in columns.into_iter().enumerate() {
                let beside = if end == 0 { at.checked_sub(1) } else { Some(at + 1) }.and_then(|at| children.get(at).copied());
                let (Some((column, reach)), Some(beside)) = (column, beside) else { continue };
                let room = reach.min(self.room_beside(beside, end == 0, font_size, spaces));
                if room > 0.0 {
                    let style = &mut self.tree[column].style;
                    *sides(style)[end].of(&mut style.margin) = UiLength::Points(-room);
                }
            }
        }
    }

    /// How far an annotation of a ruby whose font is `font_size` may reach over the text that ends (or starts) the box
    /// `beside` it, all of it or its blank there (`spaces`).
    fn room_beside(&self, beside: NodeId, ends: bool, font_size: f64, spaces: bool) -> f64 {
        // The text, in inline boxes maybe: a leaf, or its runs, each in the face that draws it.
        let mut at = beside;
        let leaves = loop {
            let n = &self.tree[at];
            if n.text.is_some() {
                break vec![at];
            }
            if n.style.display != UiDisplay::Inline {
                return 0.0;
            }
            if n.name.as_deref() == Some("#text-runs") {
                break n.children.clone();
            }
            let Some(&child) = (if ends { n.children.last() } else { n.children.first() }) else { return 0.0 };
            at = child;
        };
        let text = |leaf: NodeId| self.tree[leaf].text.as_deref().unwrap_or_default();
        if leaves.iter().all(|&leaf| is_collapsible(text(leaf))) || leaves.iter().any(|&leaf| self.tree[leaf].text_style.font_size > font_size) {
            return 0.0;
        }
        let width = |leaf: NodeId, given: &str| {
            let style = &self.tree[leaf].text_style;
            style.face.as_deref().and_then(|face| self.options.text_width.as_ref()?(face, style.font_size, given)).unwrap_or(0.0)
        };
        if !spaces {
            return leaves.iter().map(|&leaf| width(leaf, text(leaf))).sum();
        }
        let mut room = 0.0;
        let mut inward: Vec<NodeId> = leaves;
        if ends {
            inward.reverse();
        }
        for leaf in inward {
            let (given, part) = blank(text(leaf), ends);
            room += width(leaf, &given) + part * self.tree[leaf].text_style.font_size;
            if given.len() < text(leaf).len() {
                break;
            }
        }
        room
    }

    /// The outermost ruby an element's box is in, itself or above it: a change in one builds it again whole.
    pub(super) fn ruby_around(&self, node: NodeId) -> Option<(ElementId, NodeId)> {
        if self.rubies.is_empty() {
            return None;
        }
        let (mut found, mut at) = (None, Some(node));
        while let Some(n) = at {
            if let Some(e) = self.element_of.get(&n).filter(|e| self.rubies.contains(e)) {
                found = Some((e, n));
            }
            at = self.tree[n].parent;
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::{blank, insets, parted};

    #[test]
    fn a_text_narrower_than_its_column_leaves_room_at_its_sides() {
        assert_eq!(insets("start", 12.0, 2), [0.0, 12.0]);
        assert_eq!(insets("center", 12.0, 2), [6.0, 6.0]);
        assert_eq!(insets("space-between", 12.0, 2), [0.0, 0.0]);
        assert_eq!(insets("space-between", 12.0, 0), [6.0, 6.0]);
        assert_eq!(insets("space-around", 12.0, 2), [2.0, 2.0]);
        assert_eq!(insets("space-around", 12.0, 0), [6.0, 6.0]);
        assert_eq!([parted("base"), parted("\u{632F}\u{4EEE}\u{540D}"), parted("a\u{632F}"), parted("")], [0, 2, 1, 0]);
    }

    #[test]
    fn a_text_gives_its_spaces_and_the_empty_part_of_a_bracket_or_a_dot() {
        assert_eq!(blank("a \u{3000}", true), ("\u{3000} ".into(), 0.0));
        assert_eq!(blank("\u{3042}\u{300D}\u{3000}", true), ("\u{3000}".into(), 0.5));
        assert_eq!(blank("\u{FF09}\u{FF09}", true), (String::new(), 0.5));
        assert_eq!(blank("\u{FF09}\u{3042}", false), (String::new(), 0.0));
        assert_eq!(blank("\u{FF08}\u{3042}", false), (String::new(), 0.5));
        assert_eq!(blank("\u{30FB}a", false), (String::new(), 0.25));
        assert_eq!(blank("\ta", false), (String::new(), 0.0));
    }
}
