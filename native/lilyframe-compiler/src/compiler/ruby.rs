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
        let half = (ascent + descent) / 2.0;
        FontBox { content: [half; 2], em: [(size / 2.0).ceil().min(half); 2] }
    }
}

/// An annotation's box once built, until its column takes it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Annotation {
    font: FontBox,
    font_size: f64,
    under: bool,
}

/// A column until the block whose lines it is on is closed (`Compilation::ruby_lines`): its white space and its reach over
/// the text beside it depend on what is around the ruby.
#[derive(Clone, Debug)]
pub(crate) struct Column {
    base: Vec<NodeId>,
    text: NodeId,
    align: String,
    /// How far it may reach over the text beside it at most; none, `ruby-overhang: none`.
    most: Option<f64>,
    /// Only the text's blank gives room (`ruby-overhang: spaces`).
    spaces: bool,
    /// Its ruby's: text of a larger font gives no room.
    font_size: f64,
}

/// What a block's lines hold one after the other, inline boxes opened.
enum Piece {
    /// A text, in the leaves of its runs, and what each shows.
    Text(Vec<(NodeId, String)>),
    Column(NodeId, Column),
    /// Another box on the line.
    Other,
    /// One out of the flow: white space goes past it, no annotation does.
    Out,
    /// A line break, or a box that is on no line.
    End,
}

/// The state of white space that collapses along a line.
struct Spacing {
    /// A space that collapses comes before (or nothing on the line): the next one goes.
    spaced: bool,
    /// A column came after the last thing kept: its box hides that space from the core.
    column: bool,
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
        Some('）' | '」' | '』' | '】' | '〗' | '〕' | '〉' | '》' | '〙' | '〛' | '］' | '｝' | '｠' | '〞' | '〟') if from_end => 0.5,
        Some('（' | '「' | '『' | '【' | '〖' | '〔' | '〈' | '《' | '〘' | '〚' | '［' | '｛' | '｟' | '〝') if !from_end => 0.5,
        _ => 0.0,
    };
    (spaces, part)
}

/// How many places between the characters of a text room may go in: beside a CJK character, and after a space.
fn parted(text: &str) -> usize {
    let wide = |c: char| matches!(c as u32, 0x2E80..=0x303E | 0x3041..=0xA4CF | 0xAC00..=0xD7A3 | 0xF900..=0xFAFF | 0xFF01..=0xFF60 | 0x20000..=0x3FFFD);
    let text: Vec<char> = text.chars().collect();
    text.windows(2).filter(|pair| wide(pair[0]) || wide(pair[1]) || matches!(pair[0], ' ' | '\u{A0}')).count()
}

/// White space that `white-space: normal` collapses.
fn is_blank(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r' | '\u{c}')
}

/// Whether the leaf's white space collapses, and may be written as spaces kept.
fn collapses(leaf: &Node) -> bool {
    match leaf.style.white_space {
        UiWhiteSpace::Normal | UiWhiteSpace::NoWrap => true,
        UiWhiteSpace::PreLine => !leaf.text.as_deref().unwrap_or_default().contains('\n'),
        _ => false,
    }
}

const KEPT: &str = "\u{A0}";
/// Takes no room and draws nothing: what a column of no base has for the line of one.
const JOINER: &str = "\u{2060}";

impl Compilation {
    fn font_box(&self, c: &Computed) -> FontBox {
        let size = c.font_size;
        let (ascent, descent, em) = crate::site::em_box(&self.face_of(c), size).unwrap_or((size * 0.8, size * 0.2, size * 0.8));
        FontBox::of((ascent, descent), em, size, super::apply::vertical_text(c))
    }

    /// How far the em boxes of the texts of `nodes` reach over their baseline and under it, each text in the face that draws
    /// it but within the content area of its element's own (Blink's `AdjustTextOverUnderOffsetsForEmHeight`), `area` for
    /// those right in `nodes`; a ruby among them with its annotation. `None` without text.
    fn em_reach(&self, nodes: &[NodeId], area: [f64; 2], central: bool) -> Option<[f64; 2]> {
        let mut reach: Option<[f64; 2]> = None;
        let mut left: Vec<(NodeId, [f64; 2])> = nodes.iter().map(|&node| (node, area)).collect();
        while let Some((id, area)) = left.pop() {
            let n = &self.tree[id];
            let own = if n.text.as_deref().is_some_and(|text| !is_collapsible(text) && text != JOINER) {
                let style = &n.text_style;
                let Some((_, _, em)) = style.face.as_deref().and_then(|face| crate::site::em_box(face, style.font_size)) else { continue };
                FontBox::of((area[0], area[1]), em, style.font_size, central).em
            } else if n.style.contain.has(UiContain::RubyColumn) {
                let Some((mut own, side, past)) = self.column_reach(id, central) else { continue };
                own[side] += past;
                own
            } else {
                if n.style.display == UiDisplay::Inline {
                    let own = n.strut.as_ref().and_then(|strut| crate::site::em_box(strut.face.as_deref()?, strut.font_size));
                    let area = own.map_or(area, |(ascent, descent, _)| [ascent, descent]);
                    left.extend(n.children.iter().map(|&child| (child, area)));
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
        let own = self.tree[n.children[line]].strut.as_ref().and_then(|strut| crate::site::em_box(strut.face.as_deref()?, strut.font_size));
        let (ascent, descent, _) = own?;
        let base = self.em_reach(&self.tree[n.children[line]].children, [ascent, descent], central)?;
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

    /// An element of ruby is closed: an annotation is kept for its ruby, a ruby puts its annotations over their bases, a
    /// block has their white space and their places.
    pub(super) fn close_ruby(&mut self, element: ElementId, node: NodeId, c: &Computed, children: &mut Vec<NodeId>) {
        if c.ruby == CONTAINER && children.iter().any(|child| self.annotations.contains_key(child)) {
            self.ruby_columns(node, c, children);
        }
        // (An annotation in anything else is an inline box.)
        if !self.annotations.is_empty() {
            for child in children.iter() {
                self.annotations.remove(child);
            }
        }
        if self.tree[node].style.display != UiDisplay::Inline {
            if !self.columns.is_empty() && self.ruby_lines(children) {
                self.rubies.insert(element);
            } else if !self.rubies.is_empty() {
                self.rubies.remove(&element);
            }
        } else if c.ruby == TEXT {
            let under = c.text_other.get("ruby-position").is_some_and(|p| p == "under");
            self.annotations.insert(node, Annotation { font: self.font_box(c), font_size: c.font_size, under });
        }
    }

    fn ruby_columns(&mut self, ruby: NodeId, c: &Computed, children: &mut Vec<NodeId>) {
        let word = |name: &str, or: &str| c.text_other.get(name).cloned().unwrap_or_else(|| or.to_string());
        let (align, over) = (word("ruby-align", "space-around"), word("ruby-overhang", "auto"));
        let base = self.font_box(c);
        let leading = self.leading(c, base);
        let mut content = Vec::new();
        for child in std::mem::take(children) {
            let Some(annotation) = self.annotations.remove(&child) else {
                content.push(child);
                continue;
            };
            let mut held = std::mem::take(&mut content);
            if held.is_empty() {
                held.push(self.text_leaf(JOINER, c));
            }
            let column = self.ruby_column(ruby, c, (base, leading), held.clone(), child, annotation);
            // Wider than its base, it may reach over the text beside: half its font size at most, or as far as the
            // spaces there go (`ruby-overhang: spaces`).
            let spaces = over == "spaces";
            let most = (over != "none").then_some(if spaces { f64::INFINITY } else { annotation.font_size / 2.0 });
            self.columns.insert(column, Column { base: held, text: child, align: align.clone(), most, spaces, font_size: c.font_size });
            children.push(column);
        }
        children.append(&mut content);
    }

    /// The rubies on the lines of a block whose children are `children`: their white space, which collapses along the line
    /// with what is around them, a base first, then its annotation, and the reach of their annotations. Whether there are.
    fn ruby_lines(&mut self, children: &[NodeId]) -> bool {
        let mut pieces = Vec::new();
        self.pieces(children, &mut pieces);
        if !pieces.iter().any(|piece| matches!(piece, Piece::Column(..))) {
            return false;
        }
        pieces.push(Piece::End);
        let mut spacing = Spacing { spaced: true, column: false };
        for at in 0..pieces.len() {
            match &mut pieces[at] {
                Piece::Text(runs) => {
                    for (leaf, shown) in runs {
                        self.space_text(*leaf, shown, &mut spacing);
                    }
                }
                Piece::Column(_, column) => {
                    self.space_base(&column.base, &mut spacing);
                    self.space_annotation(column.text, &mut spacing);
                    spacing.column = true;
                }
                Piece::Other => spacing = Spacing { spaced: false, column: false },
                Piece::Out => {}
                Piece::End => {
                    self.end_line(&mut pieces[..at]);
                    spacing = Spacing { spaced: true, column: false };
                }
            }
        }
        for at in 0..pieces.len() {
            let Piece::Column(node, column) = &pieces[at] else { continue };
            for (end, reach) in self.reaches(column).into_iter().enumerate() {
                let beside = if end == 0 { at.checked_sub(1) } else { Some(at + 1) }.and_then(|at| pieces.get(at));
                let Some(Piece::Text(runs)) = beside else { continue };
                let room = reach.min(self.room_beside(runs, end == 0, column));
                if room > 0.0 {
                    let style = &mut self.tree[*node].style;
                    *sides(style)[end].of(&mut style.margin) = UiLength::Points(-room);
                }
            }
        }
        true
    }

    /// What the lines hold of `nodes`.
    fn pieces(&mut self, nodes: &[NodeId], pieces: &mut Vec<Piece>) {
        for &id in nodes {
            let n = &self.tree[id];
            let shown = |leaf: NodeId| Some((leaf, self.tree[leaf].text.clone().filter(|text| !text.is_empty())?));
            if n.style.display == UiDisplay::None {
                continue;
            }
            if matches!(n.style.position, UiPosition::Absolute | UiPosition::Fixed) || n.style.float != UiFloat::None {
                pieces.push(Piece::Out);
            } else if n.line_break {
                pieces.push(Piece::End);
            } else if n.text.is_some() {
                pieces.extend(shown(id).map(|run| Piece::Text(vec![run])));
            } else if n.name.as_deref() == Some("#text-runs") {
                let runs: Vec<_> = n.children.iter().copied().filter_map(shown).collect();
                if !runs.is_empty() {
                    pieces.push(Piece::Text(runs));
                }
            } else if let Some(column) = self.columns.remove(&id) {
                pieces.push(Piece::Column(id, column));
            } else if n.style.display == UiDisplay::Inline && n.image.is_none() {
                let children = n.children.clone();
                self.pieces(&children, pieces);
            } else if matches!(n.style.display, UiDisplay::Inline | UiDisplay::InlineBlock | UiDisplay::InlineFlex | UiDisplay::InlineGrid | UiDisplay::InlineTable | UiDisplay::InlineMath) {
                pieces.push(Piece::Other);
            } else {
                pieces.push(Piece::End);
            }
        }
    }

    /// A text on the line, `shown` becoming what it shows. (The core collapses it with the texts before it, but where a
    /// column is between them.)
    fn space_text(&mut self, leaf: NodeId, shown: &mut String, spacing: &mut Spacing) {
        let n = &mut self.tree[leaf];
        if !collapses(n) {
            *spacing = Spacing { spaced: false, column: false };
            return;
        }
        *shown = crate::values::collapse_in_line(shown);
        if spacing.spaced && shown.starts_with(' ') {
            shown.remove(0);
            if spacing.column {
                n.text = n.text.as_deref().map(|text| text.trim_start_matches(is_blank).to_string());
            }
        }
        if !shown.is_empty() {
            *spacing = Spacing { spaced: shown.ends_with(' '), column: false };
        }
    }

    /// The spaces at the ends of a base, which has a line of its own here: kept, but after another.
    fn space_base(&mut self, base: &[NodeId], spacing: &mut Spacing) {
        let mut found = Vec::new();
        self.line_texts(base, &mut found);
        for (at, leaf) in found.iter().enumerate() {
            let last = at + 1 == found.len();
            let Some(n) = leaf.map(|leaf| &mut self.tree[leaf]).filter(|n| collapses(n)) else {
                spacing.spaced = false;
                continue;
            };
            let text = n.text.as_deref().unwrap_or_default();
            if text == JOINER {
                continue;
            }
            let inside = text.trim_matches(is_blank);
            let kept = |space: bool| if space { KEPT } else { "" };
            // (Between two of its texts the core has them.)
            let (new, spaced) = if inside.is_empty() {
                let new = if at == 0 || last { kept(!spacing.spaced) } else { text };
                (new.to_string(), true)
            } else {
                let body = text.trim_start_matches(is_blank);
                let (start, body) = (if at == 0 { kept(!spacing.spaced && body.len() < text.len()) } else { &text[..text.len() - body.len()] }, body.trim_end_matches(is_blank));
                let after = text.ends_with(is_blank);
                let end = if last { kept(after) } else { &text[text.trim_end_matches(is_blank).len()..] };
                (format!("{start}{body}{end}"), after)
            };
            if new != text {
                n.text = Some(new);
            }
            spacing.spaced = spaced;
        }
        self.join_empty(base);
    }

    /// A base whose texts show nothing has the line of one all the same.
    fn join_empty(&mut self, base: &[NodeId]) {
        if self.has_no_text(base)
            && let Some(leaf) = self.first_leaf(base)
        {
            self.tree[leaf].text = Some(JOINER.to_string());
        }
    }

    /// Whether nothing of `nodes` is on a line of their own but white space that goes.
    fn has_no_text(&self, nodes: &[NodeId]) -> bool {
        let mut found = Vec::new();
        self.line_texts(nodes, &mut found);
        found.iter().all(|leaf| leaf.is_some_and(|leaf| collapses(&self.tree[leaf]) && self.tree[leaf].text.as_deref().is_none_or(is_collapsible)))
    }

    /// The first leaf of `nodes`, whatever it holds.
    fn first_leaf(&self, nodes: &[NodeId]) -> Option<NodeId> {
        nodes.iter().find_map(|&id| if self.tree[id].text.is_some() { Some(id) } else { self.first_leaf(&self.tree[id].children) })
    }

    /// An annotation has a line of its own, without spaces at its ends: only what comes after it sees the last.
    fn space_annotation(&mut self, text: NodeId, spacing: &mut Spacing) {
        let mut found = Vec::new();
        self.line_texts(&self.tree[text].children, &mut found);
        for leaf in found {
            spacing.spaced = leaf.is_some_and(|leaf| collapses(&self.tree[leaf]) && self.tree[leaf].text.as_deref().is_some_and(|text| text.ends_with(is_blank)));
        }
    }

    /// The line `pieces` ends with is ended: the spaces at its end go, those of a base too when nothing comes after it but
    /// annotations.
    fn end_line(&mut self, pieces: &mut [Piece]) {
        let mut column = false;
        for piece in pieces.iter_mut().rev() {
            match piece {
                Piece::Text(runs) => {
                    for (leaf, shown) in runs.iter_mut().rev() {
                        let n = &mut self.tree[*leaf];
                        if !collapses(n) {
                            return;
                        }
                        if shown.ends_with(' ') {
                            shown.pop();
                            if column {
                                n.text = n.text.as_deref().map(|text| text.trim_end_matches(is_blank).to_string());
                            }
                        }
                        if !shown.is_empty() {
                            return;
                        }
                    }
                }
                Piece::Column(_, Column { base, .. }) => {
                    column = true;
                    let mut found = Vec::new();
                    self.line_texts(base, &mut found);
                    let Some(last) = found.pop() else { continue };
                    let Some(n) = last.map(|leaf| &mut self.tree[leaf]).filter(|n| collapses(n)) else { return };
                    match n.text.as_deref() {
                        Some(JOINER) => continue,
                        Some(text) => n.text = Some(text.strip_suffix(KEPT).unwrap_or(text).to_string()),
                        None => {}
                    }
                    self.join_empty(base);
                    return;
                }
                Piece::Out => {}
                Piece::Other | Piece::End => return,
            }
        }
    }

    /// One column: `content`, its base, and the annotation `text`.
    fn ruby_column(&mut self, ruby: NodeId, c: &Computed, (base, leading): (FontBox, [f64; 2]), content: Vec<NodeId>, text: NodeId, annotation: Annotation) -> NodeId {
        let central = super::apply::vertical_text(c);
        let reach = self.em_reach(&content, base.content, central);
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
        line.style.line_height_unit = super::build::line_height_unit(c.line_height_kind);
        line.strut = Some(TextStyle { emphasis: None, ..self.strut_of(c) }.into());
        let line = self.tree.add_node(line);
        self.tree.add(line, &content);

        // (Without text it has no line.)
        let font = if self.has_no_text(&self.tree[text].children) { FontBox { content: [0.0; 2], em: [0.0; 2] } } else { annotation.font };
        let em = self.em_reach(&self.tree[text].children, font.content, central).unwrap_or(font.em);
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
        column.style.basis = reach.map_or(UiLength::Auto, |reach| UiLength::Points(reach[near_side]));
        // (What its line leaves of the marks on the base's other side.)
        let rest = marks[near_side] - (base.content[near_side] - base.em[near_side] + leading[near_side]);
        if marks[near_side] > 0.0 && rest > 0.0 {
            *near.of(&mut column.style.padding) = UiLength::Points(rest);
            *near.of(&mut column.style.margin) = UiLength::Points(-rest);
        }
        column.name = Some(shared_name("#ruby-column"));
        column.style.line_height_unit = super::build::line_height_unit(c.line_height_kind);
        column.strut = Some(TextStyle { emphasis: None, ..self.strut_of(c) }.into());
        let column = self.tree.add_node(column);
        self.tree.add(column, &if after { [line, text] } else { [text, line] });
        column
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
        let mut runs: Vec<(NodeId, String)> = Vec::new();
        let mut left: Vec<NodeId> = nodes.iter().rev().copied().collect();
        while let Some(id) = left.pop() {
            let n = &self.tree[id];
            if let Some(text) = n.text.as_deref() {
                // (The word joiner of an empty base is none of its text.)
                let mut shown = crate::values::collapse_in_line(text).replace(JOINER, "");
                if shown.starts_with(' ') && runs.last().is_none_or(|(_, before)| before.ends_with(' ')) {
                    shown.remove(0);
                }
                if !shown.is_empty() {
                    runs.push((id, shown));
                }
                continue;
            }
            let s = &n.style;
            let edge = |l: UiLength| l == UiLength::Zero || l == UiLength::Points(0.0) || l == UiLength::Auto;
            if s.display != UiDisplay::Inline || ![s.margin.left, s.margin.right, s.padding.left, s.padding.right].into_iter().all(edge) || s.border.left + s.border.right > 0.0 {
                return None;
            }
            left.extend(n.children.iter().rev());
        }
        if let Some((_, last)) = runs.last_mut()
            && last.ends_with(' ')
        {
            last.pop();
        }
        let (mut width, mut whole) = (0.0, String::new());
        for (leaf, shown) in runs {
            let style = &self.tree[leaf].text_style;
            width += self.options.text_width.as_ref()?(style.face.as_deref()?, style.font_size, &shown)? + style.letter_spacing * shown.chars().count() as f64;
            whole.push_str(&shown);
        }
        Some((width, whole))
    }

    /// How far an annotation may reach over the text before its base and after it: none over a base that has no text of its
    /// own (Blink's `GetOverhang`), nor under `ruby-align: space-between`, a base of one character included.
    fn reaches(&self, column: &Column) -> [f64; 2] {
        let (Some(most), Some((base, text)), Some((width, _))) = (column.most, self.text_run(&column.base), self.text_run(&self.tree[column.text].children)) else { return [0.0; 2] };
        if width <= base || text.is_empty() || column.align == "space-between" {
            return [0.0; 2];
        }
        insets(&column.align, width - base, parted(&text)).map(|inset| inset.min(most))
    }

    /// How far an annotation of `column` may reach over the text that ends (or starts) beside it: half of it, or its blank
    /// there (`ruby-overhang: spaces`); nothing over text of a larger font than the ruby's (Blink's
    /// `CanApplyStartOverhang` and `CommitPendingEndOverhang`).
    fn room_beside(&self, runs: &[(NodeId, String)], ends: bool, column: &Column) -> f64 {
        if runs.iter().any(|&(leaf, _)| self.tree[leaf].text_style.font_size > column.font_size) {
            return 0.0;
        }
        let width = |leaf: NodeId, given: &str| {
            let style = &self.tree[leaf].text_style;
            style.face.as_deref().and_then(|face| self.options.text_width.as_ref()?(face, style.font_size, given)).unwrap_or(0.0)
        };
        if !column.spaces {
            return runs.iter().map(|(leaf, shown)| width(*leaf, shown)).sum::<f64>() / 2.0;
        }
        let mut room = 0.0;
        let mut inward: Vec<&(NodeId, String)> = runs.iter().collect();
        if ends {
            inward.reverse();
        }
        for (leaf, shown) in inward {
            let (given, part) = blank(shown, ends);
            room += width(*leaf, &given) + part * self.tree[*leaf].text_style.font_size;
            if given.len() < shown.len() {
                break;
            }
        }
        room
    }

    /// The outermost element whose lines hold rubies that a box is on, itself in a ruby or beside one: a change in one
    /// builds it again whole.
    pub(super) fn ruby_block(&self, node: NodeId) -> Option<ElementId> {
        if self.rubies.is_empty() {
            return None;
        }
        let (mut found, mut at, mut inside) = (None, node, true);
        while let Some(parent) = self.tree[at].parent {
            let n = &self.tree[at];
            inside = n.style.contain.has(UiContain::RubyColumn) || inside && (n.text.is_some() || n.style.display == UiDisplay::Inline);
            if inside && let Some(e) = self.element_of.get(&parent).filter(|e| self.rubies.contains(e)) {
                found = Some(e);
            }
            at = parent;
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
