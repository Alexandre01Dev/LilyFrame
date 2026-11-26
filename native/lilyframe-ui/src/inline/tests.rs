use std::sync::OnceLock;

use super::*;
use crate::flex::VerticalAlign;
use crate::text::{FontMetrics, LineHeight, WhiteSpace};

/// The text tests' font at 16 px: letters 8, digits 7, space 4, a few CJK characters 16; ascent 12, descent -4, line
/// gap 2, so `normal` lines are 18 tall with their baseline 13 below their top.
fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('0'..='9').map(|digit| (digit as u32, 7.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        glyphs.extend("、が字平水漢線".chars().map(|c| (c as u32, 16.0)));
        let metrics = FontMetrics {
            pixel_size: 16.0,
            ascent: 12.0,
            descent: -4.0,
            line_gap: 2.0,
            missing_advance: 0.0,
        };
        Font::new(metrics, &glyphs).unwrap()
    })
}

const STYLE: TextStyle = TextStyle {
    font_size: 16.0,
    line_height: LineHeight::Normal,
    letter_spacing: 0.0,
    word_spacing: 0.0,
    indent: crate::text::TextIndent::NONE,
    kerning: crate::text::FontKerning::Auto,
    wrap: crate::text::TextWrap::NORMAL,
    bidi: crate::text::UnicodeBidi::Normal,
    white_space: WhiteSpace::Normal,
    align: TextAlign::Start,
};

const NOWRAP: TextStyle = TextStyle {
    white_space: WhiteSpace::NoWrap,
    ..STYLE
};

/// A test tree: node 0 is the container.
enum Node {
    Container,
    Text(&'static str, TextStyle),
    /// A text run in the kerned font (a space A -0.5, P A -1.5, a space -0.25).
    Kerned(&'static str),
    /// A text run in the kerned font with its own style.
    KernedWith(&'static str, TextStyle),
    Atomic(f64, f64, f64),
    Break,
    Inline,
    /// An inline box with `unicode-bidi: bidi-override` and `direction: rtl`.
    Overridden,
    /// An inline box with start and end edges.
    Boxed(f64, f64),
    Skip,
}

struct Tree {
    nodes: Vec<(Node, Option<u32>)>,
    aligns: Vec<VerticalAlign>,
    /// Inline boxes given the test font as their own.
    fonts: Vec<bool>,
}

impl Tree {
    fn new() -> Tree {
        Tree {
            nodes: vec![(Node::Container, None)],
            aligns: vec![VerticalAlign::Baseline],
            fonts: vec![false],
        }
    }

    fn add(&mut self, parent: u32, node: Node) -> u32 {
        self.nodes.push((node, Some(parent)));
        self.aligns.push(VerticalAlign::Baseline);
        self.fonts.push(false);
        (self.nodes.len() - 1) as u32
    }

    fn aligned(&mut self, parent: u32, node: Node, align: VerticalAlign) -> u32 {
        let node = self.add(parent, node);
        self.aligns[node as usize] = align;
        node
    }

    fn children(&self, node: u32) -> impl Iterator<Item = u32> + '_ {
        (0..self.nodes.len() as u32)
            .filter(move |&child| self.nodes[child as usize].1 == Some(node))
    }
}

impl Source for Tree {
    fn item(&self, node: u32) -> Item<'_> {
        match &self.nodes[node as usize].0 {
            Node::Text(text, style) => Item::Text {
                font: font(),
                text,
                style,
            },
            Node::Kerned(text) => Item::Text {
                font: kerned(),
                text,
                style: &STYLE,
            },
            Node::KernedWith(text, style) => Item::Text {
                font: kerned(),
                text,
                style,
            },
            &Node::Atomic(width, height, baseline) => Item::Atomic {
                width,
                height,
                baseline,
                line_height: 0.0,
            },
            Node::Break => Item::Break { strut: None },
            Node::Inline if self.fonts[node as usize] => Item::Inline {
                start: 0.0,
                end: 0.0,
                strut: Some(text::line_metrics(font(), &STYLE)),
                em: Some(EM),
            },
            Node::Inline | Node::Overridden => Item::Inline {
                start: 0.0,
                end: 0.0,
                strut: None,
                em: None,
            },
            &Node::Boxed(start, end) => Item::Inline {
                start,
                end,
                strut: None,
                em: None,
            },
            Node::Container | Node::Skip => Item::Skip,
        }
    }

    fn first_child(&self, node: u32) -> Option<u32> {
        self.children(node).next()
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        let parent = self.nodes[node as usize].1?;
        self.children(parent).find(|&sibling| sibling > node)
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.nodes[node as usize].1
    }

    fn vertical_align(&self, node: u32) -> VerticalAlign {
        self.aligns[node as usize]
    }

    fn embedding(&self, node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        matches!(self.nodes[node as usize].0, Node::Overridden)
            .then_some((crate::text::UnicodeBidi::BidiOverride, true))
    }
}

/// The test font at 16 px as its children align to it: content area 12 above the baseline and 4 below.
const EM: Em = Em {
    size: 16.0,
    ascent: 12.0,
    descent: 4.0,
};

fn lay_out_in(tree: &Tree, width: f64, em: Em) -> (Lines, Collect) {
    let breaker = Breaker {
        source: tree,
        run: Run {
            container: 0,
            first: tree.first_child(0).unwrap(),
            end: None,
        },
        width,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em,
        indent: 0.0,
        rtl: false,
    };
    let mut collect = Collect::default();
    let lines = breaker.lay_out(&mut collect);
    (lines, collect)
}

/// What a run's layout put where: words as (node, text, x, baseline), atomics as (node, x, top), lines as (top,
/// height, baseline).
#[derive(Default)]
struct Collect {
    words: Vec<(u32, String, f64, f64)>,
    atomics: Vec<(u32, f64, f64)>,
    lines: Vec<(f64, f64, f64)>,
    /// Inline boxes' edges: (node, opens, x, baseline).
    edges: Vec<(u32, bool, f64, f64)>,
}

impl Sink for Collect {
    fn word(&mut self, node: u32, text: &str, x: f64, _width: f64, baseline: f64) {
        self.words.push((node, text.to_owned(), x, baseline));
    }
    fn atomic(&mut self, node: u32, x: f64, top: f64) {
        self.atomics.push((node, x, top));
    }
    fn line(&mut self, top: f64, height: f64, baseline: f64) {
        self.lines.push((top, height, baseline));
    }
    fn open(&mut self, node: u32, x: f64, baseline: f64) {
        self.edges.push((node, true, x, baseline));
    }
    fn close(&mut self, node: u32, x: f64, baseline: f64) {
        self.edges.push((node, false, x, baseline));
    }
}

fn lay_out(
    tree: &Tree,
    width: f64,
    strut: Option<LineMetrics>,
    align: TextAlign,
) -> (Lines, Collect) {
    let breaker = Breaker {
        source: tree,
        run: Run {
            container: 0,
            first: tree.first_child(0).unwrap(),
            end: None,
        },
        width,
        shape: None,
        strut,
        align,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
    };
    let mut collect = Collect::default();
    let lines = breaker.lay_out(&mut collect);
    (lines, collect)
}

fn word(node: u32, text: &str, x: f64, baseline: f64) -> (u32, String, f64, f64) {
    (node, text.to_owned(), x, baseline)
}

#[test]
fn runs_share_lines_and_collapse_spaces_across_them() {
    let mut tree = Tree::new();
    let hello = tree.add(0, Node::Text("hello ", STYLE));
    let world = tree.add(0, Node::Text(" world", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    // "hello" (40), one space (4) however many there are around the boundary, "world" (40).
    assert_eq!(
        collect.words,
        [
            word(hello, "hello", 0.0, 13.0),
            word(world, "world", 44.0, 13.0)
        ]
    );
    assert_eq!(collect.lines, [(0.0, 18.0, 13.0)]);
    assert_eq!(
        lines,
        Lines {
            height: 18.0,
            first_baseline: Some(13.0),
            last_baseline: Some(13.0),
            count: 1,
            widest: 84.0
        }
    );
    // At 60 they take two lines; the space at the break takes no room.
    let (lines, collect) = lay_out(&tree, 60.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(hello, "hello", 0.0, 13.0),
            word(world, "world", 0.0, 31.0)
        ]
    );
    assert_eq!((lines.height, lines.count, lines.widest), (36.0, 2, 40.0));
}

#[test]
fn words_of_runs_that_touch_are_one_word() {
    let mut tree = Tree::new();
    let un = tree.add(0, Node::Text("aa un", STYLE));
    let believable = tree.add(0, Node::Text("believable", STYLE));
    // "un" + "believable" (96) cannot break between the runs: at 50, "aa" then the whole word, overflowing.
    let (lines, collect) = lay_out(&tree, 50.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(un, "aa", 0.0, 13.0),
            word(un, "un", 0.0, 31.0),
            word(believable, "believable", 16.0, 31.0)
        ]
    );
    assert_eq!(lines.widest, 96.0);
    let breaker = Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first: un,
            end: None,
        },
        width: 50.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
    };
    assert_eq!(breaker.widest_segment(), 96.0);
}

/// CJK text breaks between texts that touch as within one text (`text::breaks_ideographic`): Edge 158 breaks
/// `漢字が<a>水平線</a>が漢字` before 水 and after 線, and keeps `字<b>、</b>` together; Latin words stay one word.
#[test]
fn cjk_text_breaks_between_runs_that_touch() {
    let lines_of = |texts: &[&'static str], width: f64| {
        let mut tree = Tree::new();
        for &text in texts {
            tree.add(0, Node::Text(text, STYLE));
        }
        let (_, collect) = lay_out(&tree, width, None, TextAlign::Start);
        let mut lines: Vec<(f64, String)> = Vec::new();
        for (_, text, _, baseline) in collect.words {
            match lines.last_mut() {
                Some((at, line)) if *at == baseline => line.push_str(&text),
                _ => lines.push((baseline, text)),
            }
        }
        lines.into_iter().map(|(_, line)| line).collect::<Vec<_>>()
    };
    assert_eq!(lines_of(&["漢字が", "水平線", "が漢字"], 48.0), ["漢字が", "水平線", "が漢字"]);
    assert_eq!(lines_of(&["漢字", "、漢字"], 48.0), ["漢字、", "漢字"]);
    // Min-content: one ideograph, across the runs too.
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Text("漢字", STYLE));
    tree.add(0, Node::Text("水平", STYLE));
    let breaker = Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first,
            end: None,
        },
        width: 50.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
    };
    assert_eq!(breaker.widest_segment(), 16.0);
}

#[test]
fn atomic_inlines_sit_on_the_baseline_with_breaks_around_them() {
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab", STYLE));
    // A box 20 wide and 30 tall whose baseline is its bottom margin edge.
    let image = tree.add(0, Node::Atomic(20.0, 30.0, 30.0));
    let cd = tree.add(0, Node::Text("cd", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    // The box rises 30 above the baseline, the text 13: the line is 30 + 5 tall, its baseline 30 down.
    assert_eq!(collect.lines, [(0.0, 35.0, 30.0)]);
    assert_eq!(collect.atomics, [(image, 16.0, 0.0)]);
    assert_eq!(
        collect.words,
        [word(ab, "ab", 0.0, 30.0), word(cd, "cd", 36.0, 30.0)]
    );
    assert_eq!(lines.widest, 52.0);
    // Nothing touches across the box: at 40 it breaks before it and after it.
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(lines.count, 3);
    assert_eq!(collect.atomics, [(image, 0.0, 18.0)]);
    assert_eq!(collect.words[1], word(cd, "cd", 0.0, 48.0 + 13.0));
}

#[test]
fn forced_breaks_and_the_strut() {
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab", STYLE));
    tree.add(0, Node::Break);
    tree.add(0, Node::Break);
    let cd = tree.add(0, Node::Text("cd", STYLE));
    // Without a strut, the empty line between the breaks has no height.
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.lines,
        [(0.0, 18.0, 13.0), (18.0, 0.0, 18.0), (18.0, 18.0, 31.0)]
    );
    assert_eq!(lines.count, 3);
    // The container's strut (a line box 30 tall, its baseline 20 down) is on every line.
    let strut = LineMetrics {
        height: 30.0,
        baseline: 20.0,
    };
    let (lines, collect) = lay_out(&tree, 1000.0, Some(strut), TextAlign::Start);
    assert_eq!(
        collect.lines,
        [(0.0, 30.0, 20.0), (30.0, 30.0, 50.0), (60.0, 30.0, 80.0)]
    );
    assert_eq!(
        collect.words,
        [word(ab, "ab", 0.0, 20.0), word(cd, "cd", 0.0, 80.0)]
    );
    assert_eq!(lines.height, 90.0);
}

#[test]
fn lines_align_across_runs_and_the_last_is_not_justified() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Text("ab cd", STYLE));
    let second = tree.add(0, Node::Text(" ef", STYLE));
    // At 40: "ab cd" (36), then "ef" (16).
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::Center);
    assert_eq!(collect.words[0], word(first, "ab", 2.0, 13.0));
    assert_eq!(collect.words[2], word(second, "ef", 12.0, 31.0));
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::End);
    assert_eq!(collect.words[2], word(second, "ef", 24.0, 31.0));
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::Justify);
    assert_eq!(
        collect.words,
        [
            word(first, "ab", 0.0, 13.0),
            word(first, "cd", 24.0, 13.0),
            word(second, "ef", 0.0, 31.0)
        ]
    );
}

#[test]
fn inline_boxes_give_their_content_and_skip_what_is_not_inline() {
    let mut tree = Tree::new();
    let span = tree.add(0, Node::Inline);
    let inside = tree.add(span, Node::Text("ab ", STYLE));
    let nested = tree.add(span, Node::Inline);
    let deep = tree.add(nested, Node::Text("cd", STYLE));
    tree.add(span, Node::Skip);
    let after = tree.add(0, Node::Text("ef", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    // "cd" and "ef" touch: no break, no space.
    assert_eq!(
        collect.words,
        [
            word(inside, "ab", 0.0, 13.0),
            word(deep, "cd", 20.0, 13.0),
            word(after, "ef", 36.0, 13.0)
        ]
    );
}

#[test]
fn a_nowrap_run_keeps_its_words_together_and_blank_runs_make_no_line() {
    let mut tree = Tree::new();
    let nowrap = tree.add(0, Node::Text("ab cd", NOWRAP));
    let next = tree.add(0, Node::Text(" ef", STYLE));
    // At 20, "ab cd" (36) stays on one line; "ef" goes to the next.
    let (lines, collect) = lay_out(&tree, 20.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(nowrap, "ab", 0.0, 13.0),
            word(nowrap, "cd", 20.0, 13.0),
            word(next, "ef", 0.0, 31.0)
        ]
    );
    assert_eq!(lines.count, 2);
    // A run of nothing but collapsible white space makes no line box.
    let mut blank = Tree::new();
    blank.add(0, Node::Text("  \n ", STYLE));
    let (lines, collect) = lay_out(&blank, 100.0, None, TextAlign::Start);
    assert_eq!((lines, collect.lines.len()), (Lines::default(), 0));
}

#[test]
fn line_height_zero_and_a_strut_of_its_own_font() {
    let mut tree = Tree::new();
    let flat = TextStyle {
        line_height: LineHeight::Number(0.0),
        ..STYLE
    };
    tree.add(0, Node::Text("ab", flat));
    // A line height of 0 makes a line of no height (the glyphs overflow it evenly).
    let (lines, collect) = lay_out(&tree, 100.0, None, TextAlign::Start);
    assert_eq!(collect.lines, [(0.0, 0.0, 4.0)]);
    assert_eq!(lines.height, 0.0);
    // With the container's normal strut, the line is the strut's.
    let strut = text::line_metrics(font(), &STYLE);
    let (lines, _) = lay_out(&tree, 100.0, Some(strut), TextAlign::Start);
    assert_eq!(lines.height, 18.0);
}

/// An inline box's start edge (5) and end edge (7) take room, glued to the content after and before them: "ab ",
/// then [5 "cd" 7]"ef" with no space between the box's end and "ef".
#[test]
fn inline_box_edges_take_room_glued_to_their_content() {
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab ", STYLE));
    let boxed = tree.add(0, Node::Boxed(5.0, 7.0));
    let cd = tree.add(boxed, Node::Text("cd", STYLE));
    let ef = tree.add(0, Node::Text("ef", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(ab, "ab", 0.0, 13.0),
            word(cd, "cd", 25.0, 13.0),
            word(ef, "ef", 48.0, 13.0)
        ]
    );
    assert_eq!(
        collect.edges,
        [(boxed, true, 20.0, 13.0), (boxed, false, 41.0, 13.0)]
    );
    assert_eq!(lines.widest, 64.0);
    // The box and "ef" (44) cannot be broken apart: at 40 they overflow a line of their own.
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(ab, "ab", 0.0, 13.0),
            word(cd, "cd", 5.0, 31.0),
            word(ef, "ef", 28.0, 31.0)
        ]
    );
    assert_eq!(
        collect.edges,
        [(boxed, true, 0.0, 31.0), (boxed, false, 21.0, 31.0)]
    );
    let breaker = Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first: ab,
            end: None,
        },
        width: 0.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
    };
    assert_eq!(breaker.widest_segment(), 44.0);
}

/// The end edges right after the space a line breaks at end that line, past its width if need be, and count with the
/// word before the space in the min-content width (as Edge 158: `<span style="padding-right: 10px">ab cd </span><span
/// style="padding-left: 20px">ef</span>` at 40).
#[test]
fn end_edges_after_the_breaking_space_end_the_line() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Boxed(0.0, 10.0));
    let abcd = tree.add(first, Node::Text("ab cd ", STYLE));
    let second = tree.add(0, Node::Boxed(20.0, 0.0));
    let ef = tree.add(second, Node::Text("ef", STYLE));
    // "ab cd" is 36: its box's end edge (10) overflows the first line; the second box starts the next one.
    let (lines, collect) = lay_out(&tree, 40.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(abcd, "ab", 0.0, 13.0),
            word(abcd, "cd", 20.0, 13.0),
            word(ef, "ef", 20.0, 31.0)
        ]
    );
    assert_eq!(
        collect.edges,
        [
            (first, true, 0.0, 13.0),
            (first, false, 36.0, 13.0),
            (second, true, 0.0, 31.0),
            (second, false, 36.0, 31.0)
        ]
    );
    assert_eq!(lines.count, 2);
    assert_eq!(lines.widest, 46.0);
    let breaker = Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first,
            end: None,
        },
        width: 0.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
    };
    // "cd" and the end edge (26), the start edge and "ef" (36), not the edges and "ef" together (46).
    assert_eq!(breaker.widest_segment(), 36.0);
}

/// A line may break before an inline box that starts with white space: its start edge stays where it opens, on the
/// first line, and the box goes on on the next. Its end edge ends the line it closes on.
#[test]
fn an_inline_box_spans_lines_from_its_start_edge_to_its_end_edge() {
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab", STYLE));
    let boxed = tree.add(0, Node::Boxed(5.0, 3.0));
    let cd = tree.add(boxed, Node::Text(" cd ef", STYLE));
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::Start);
    // "ab" (16) and the start edge (5) fit; " cd" would not (16 + 5 + 4 + 16).
    assert_eq!(
        collect.words,
        [
            word(ab, "ab", 0.0, 13.0),
            word(cd, "cd", 0.0, 31.0),
            word(cd, "ef", 20.0, 31.0)
        ]
    );
    assert_eq!(
        collect.edges,
        [(boxed, true, 16.0, 13.0), (boxed, false, 36.0, 31.0)]
    );
}

/// An atomic inline inside an inline box breaks from the text before the box (the start edge goes with it); an empty
/// inline box with edges takes their room, glued to what is around it.
#[test]
fn atomic_inlines_and_empty_boxes_keep_their_edges() {
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab", STYLE));
    let boxed = tree.add(0, Node::Boxed(3.0, 3.0));
    let image = tree.add(boxed, Node::Atomic(20.0, 10.0, 10.0));
    let (_, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(ab, "ab", 0.0, 13.0)]);
    // Line 2 holds only the image: its baseline is the image's, 10 below the line's top.
    assert_eq!(collect.atomics, [(image, 3.0, 18.0)]);
    assert_eq!(
        collect.edges,
        [(boxed, true, 0.0, 28.0), (boxed, false, 23.0, 28.0)]
    );

    let mut tree = Tree::new();
    let a = tree.add(0, Node::Text("a", STYLE));
    let empty = tree.add(0, Node::Boxed(4.0, 4.0));
    let b = tree.add(0, Node::Text("b", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(a, "a", 0.0, 13.0), word(b, "b", 16.0, 13.0)]
    );
    assert_eq!(
        collect.edges,
        [(empty, true, 8.0, 13.0), (empty, false, 12.0, 13.0)]
    );
    assert_eq!(lines.widest, 24.0);
    // Edges of no width take no room, and alone make no line.
    let mut tree = Tree::new();
    let blank = tree.add(0, Node::Inline);
    tree.add(blank, Node::Text(" ", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!((lines.count, collect.edges.len()), (0, 0));
}

/// A 20 x 10 atomic inline (its baseline its bottom) after "ab" (13 above the baseline, 5 below, its content area 12
/// and 4) in a container whose font is the text's: where each `vertical-align` puts it, and the line's height and
/// baseline.
#[test]
fn vertical_align_places_an_atomic_inline_in_its_line() {
    let cases = [
        (VerticalAlign::Baseline, 3.0, 18.0, 13.0),
        // Its middle (5 above its baseline) at the baseline plus half the x-height (4): its baseline 1 lower.
        (VerticalAlign::Middle, 4.0, 18.0, 13.0),
        // Raised by 16 / 3 in 64ths, truncated, and 1 (405 64ths, Edge 158): it reaches above the text, the line grows.
        (
            VerticalAlign::Super,
            0.0,
            18.0 + 405.0 / 64.0 - 3.0,
            13.0 + 405.0 / 64.0 - 3.0,
        ),
        // Lowered by 16 / 5 in 64ths, truncated, and 1 (4.1875, Edge 158): within the text's 5 below the baseline.
        (VerticalAlign::Sub, 7.1875, 18.0, 13.0),
        // Its top at the content area's top (1), its bottom at its bottom (17).
        (VerticalAlign::TextTop, 1.0, 18.0, 13.0),
        (VerticalAlign::TextBottom, 7.0, 18.0, 13.0),
        (VerticalAlign::Top, 0.0, 18.0, 13.0),
        (VerticalAlign::Bottom, 8.0, 18.0, 13.0),
        // Raised by 5: 15 above the baseline.
        (VerticalAlign::Length(5.0), 0.0, 20.0, 15.0),
        // A percentage of its own line height, which it does not have here.
        (VerticalAlign::Percent(50.0), 3.0, 18.0, 13.0),
    ];
    for (align, top, height, baseline) in cases {
        let mut tree = Tree::new();
        let ab = tree.add(0, Node::Text("ab", STYLE));
        let image = tree.aligned(0, Node::Atomic(20.0, 10.0, 10.0), align);
        let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
        let at = |value: f64| (value * 1e9).round() / 1e9;
        assert_eq!(
            (collect.atomics[0].0, at(collect.atomics[0].2)),
            (image, at(top)),
            "{align:?}"
        );
        assert_eq!(
            (at(lines.height), at(lines.first_baseline.unwrap())),
            (at(height), at(baseline)),
            "{align:?}"
        );
        assert_eq!(at(collect.words[0].3), at(baseline), "{align:?}");
        assert_eq!(collect.words[0].0, ab);
    }
}

/// A box taller than the line aligned to its top grows the line down; one aligned to its bottom grows it up, the
/// baseline with it.
#[test]
fn top_and_bottom_aligned_boxes_grow_the_line() {
    let mut tree = Tree::new();
    tree.add(0, Node::Text("ab", STYLE));
    let tall = tree.aligned(0, Node::Atomic(20.0, 40.0, 40.0), VerticalAlign::Top);
    let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
    assert_eq!((lines.height, lines.first_baseline), (40.0, Some(13.0)));
    assert_eq!(collect.atomics, [(tall, 16.0, 0.0)]);

    let mut tree = Tree::new();
    tree.add(0, Node::Text("ab", STYLE));
    let tall = tree.aligned(0, Node::Atomic(20.0, 40.0, 40.0), VerticalAlign::Bottom);
    let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
    assert_eq!((lines.height, lines.first_baseline), (40.0, Some(35.0)));
    assert_eq!(collect.atomics, [(tall, 16.0, 0.0)]);
    assert_eq!(collect.words[0].3, 35.0);
}

/// The whole subtree of a box aligned to the line's top or bottom is aligned, not the box alone (CSS 2.1 §10.8.1;
/// Chromium's `ApplyBaselineShift` aligns the box's metrics united with its descendants'; Edge 158, WPT CSS2
/// `anonymous-inline-inherit-001`). A box aligned to the top that holds a 40 high atomic inline on its baseline and
/// "ab": the atomic inline's top is the line's, the box's baseline 40 down, the line 45 high. A box aligned to the
/// bottom that holds an atomic inline hanging 40 below its baseline: that one's bottom is the line's, 53 high.
#[test]
fn a_top_or_bottom_aligned_box_s_subtree_is_aligned() {
    let mut tree = Tree::new();
    let boxed = tree.aligned(0, Node::Inline, VerticalAlign::Top);
    tree.fonts[boxed as usize] = true;
    let tall = tree.add(boxed, Node::Atomic(20.0, 40.0, 40.0));
    let ab = tree.add(boxed, Node::Text("ab", STYLE));
    let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
    assert_eq!(lines.height, 45.0);
    assert_eq!(collect.atomics, [(tall, 0.0, 0.0)]);
    assert_eq!(collect.words, [word(ab, "ab", 20.0, 40.0)]);
    assert_eq!(collect.edges, [(boxed, true, 0.0, 40.0), (boxed, false, 36.0, 40.0)]);

    let mut tree = Tree::new();
    let boxed = tree.aligned(0, Node::Inline, VerticalAlign::Bottom);
    tree.fonts[boxed as usize] = true;
    let low = tree.add(boxed, Node::Atomic(20.0, 40.0, 0.0));
    let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
    assert_eq!(lines.height, 53.0);
    assert_eq!(collect.atomics, [(low, 0.0, 13.0)]);
}

/// An inline box's `vertical-align` moves what it holds: a superscript box's text sits 16 / 3 in 64ths, truncated, and
/// 1 above the line's baseline, its edges with it; text after the box is back on the baseline.
#[test]
fn an_inline_box_raises_its_content() {
    let mut tree = Tree::new();
    let boxed = tree.aligned(0, Node::Inline, VerticalAlign::Super);
    tree.fonts[boxed as usize] = true;
    let ab = tree.add(boxed, Node::Text("ab", STYLE));
    let cd = tree.add(0, Node::Text("cd", STYLE));
    let (lines, collect) = lay_out_in(&tree, 1000.0, EM);
    let raise = 405.0 / 64.0;
    assert_eq!(lines.first_baseline, Some(13.0 + raise));
    assert_eq!(lines.height, 18.0 + raise);
    assert_eq!(
        collect.words,
        [
            word(ab, "ab", 0.0, 13.0),
            word(cd, "cd", 16.0, 13.0 + raise)
        ]
    );
    assert_eq!(
        collect.edges,
        [(boxed, true, 0.0, 13.0), (boxed, false, 16.0, 13.0)]
    );
}

fn kept(white_space: WhiteSpace) -> TextStyle {
    TextStyle {
        white_space,
        ..STYLE
    }
}

/// A `pre-wrap` run keeps its spaces (two before "cd") and breaks at its newline; the next line starts with its kept
/// spaces (its indentation); a soft wrap starts at the next word, the spaces before it hanging.
#[test]
fn kept_spaces_and_newlines_in_a_run() {
    let mut tree = Tree::new();
    let run = tree.add(0, Node::Text("ab  cd\n  ef", kept(WhiteSpace::PreWrap)));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(run, "ab", 0.0, 13.0),
            word(run, "cd", 24.0, 13.0),
            word(run, "ef", 8.0, 31.0)
        ]
    );
    assert_eq!(lines.count, 2);
    // At 30, "cd" wraps without its spaces.
    let (_, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(run, "ab", 0.0, 13.0),
            word(run, "cd", 0.0, 31.0),
            word(run, "ef", 8.0, 49.0)
        ]
    );
    // `pre` does not wrap.
    let mut tree = Tree::new();
    let run = tree.add(0, Node::Text("ab cd", kept(WhiteSpace::Pre)));
    let (lines, collect) = lay_out(&tree, 20.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(run, "ab", 0.0, 13.0), word(run, "cd", 20.0, 13.0)]
    );
    assert_eq!(lines.count, 1);
}

/// A newline at the end of a run ends its line: what follows starts the next one. Kept spaces after a collapsible one
/// take their room after it.
#[test]
fn a_newline_ends_the_line_for_what_follows() {
    let mut tree = Tree::new();
    let a = tree.add(0, Node::Text("a\n", kept(WhiteSpace::PreLine)));
    let b = tree.add(0, Node::Text("b", STYLE));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(a, "a", 0.0, 13.0), word(b, "b", 0.0, 31.0)]
    );
    assert_eq!(lines.count, 2);

    let mut tree = Tree::new();
    let x = tree.add(0, Node::Text("x ", STYLE));
    let y = tree.add(0, Node::Text("  y", kept(WhiteSpace::Pre)));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(x, "x", 0.0, 13.0), word(y, "y", 20.0, 13.0)]
    );
}

/// A `nowrap` run never breaks inside its words either (after a hyphen).
#[test]
fn a_nowrap_run_does_not_break_after_a_hyphen() {
    let mut tree = Tree::new();
    let run = tree.add(0, Node::Text("well-known", NOWRAP));
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(lines.count, 1);
    assert_eq!(
        collect.words,
        [
            word(run, "well-", 0.0, 13.0),
            word(run, "known", 32.0, 13.0)
        ]
    );
}

/// An empty line between two newlines holds the run (an empty word: its height, a place for a caret); so does an empty
/// text that keeps newlines (an empty field); after a final newline, nothing starts.
#[test]
fn empty_lines_of_a_run_keep_their_height() {
    let mut tree = Tree::new();
    let run = tree.add(0, Node::Text("a\n\nb", kept(WhiteSpace::PreWrap)));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(run, "a", 0.0, 13.0),
            word(run, "", 0.0, 31.0),
            word(run, "b", 0.0, 49.0)
        ]
    );
    assert_eq!((lines.count, lines.height), (3, 54.0));

    let mut tree = Tree::new();
    let run = tree.add(0, Node::Text("", kept(WhiteSpace::PreWrap)));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(run, "", 0.0, 13.0)]);
    assert_eq!((lines.count, lines.height), (1, 18.0));

    let mut tree = Tree::new();
    tree.add(0, Node::Text("a\n", kept(WhiteSpace::PreWrap)));
    let (lines, _) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(lines.count, 1);
    // Collapsing white space: an empty text makes no line.
    let mut tree = Tree::new();
    tree.add(0, Node::Text("", STYLE));
    let (lines, _) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(lines.count, 0);
}

fn kerned() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('A'..='Z').map(|letter| (letter as u32, 8.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        let metrics = font().metrics();
        let pairs = [
            (' ' as u32, 'A' as u32, -0.5),
            ('P' as u32, 'A' as u32, -1.5),
            ('a' as u32, ' ' as u32, -0.25),
        ];
        Font::kerned(metrics, &glyphs, &pairs).unwrap()
    })
}

/// Text kerns across inline boxes that take no room, as Edge 158 shapes it in one run: in `P<span>A</span>` P and A
/// kern, the kerning in P's advance (the span starts 1.5 sooner, at 6.5). An edge with a width, another font, a
/// `vertical-align` or `font-kerning: none` on either keeps them apart.
#[test]
fn text_kerns_across_inline_boxes_that_take_no_room() {
    let mut tree = Tree::new();
    let p = tree.add(0, Node::Kerned("P"));
    let span = tree.add(0, Node::Inline);
    let a = tree.add(span, Node::Kerned("A"));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(p, "P", 0.0, 13.0), word(a, "A", 6.5, 13.0)]
    );
    assert_eq!(collect.edges[0], (span, true, 6.5, 13.0));
    assert_eq!(lines.widest, 14.5);
    // Within one text, the same.
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("PA"));
    let (lines, _) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(lines.widest, 14.5);
    // A start edge 1 wide.
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("P"));
    let span = tree.add(0, Node::Boxed(1.0, 0.0));
    let a = tree.add(span, Node::Kerned("A"));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.words[1], word(a, "A", 9.0, 13.0));
    // Another font.
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("P"));
    let span = tree.add(0, Node::Inline);
    let a = tree.add(span, Node::Text("A", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!((collect.words[1].0, collect.words[1].2), (a, 8.0));
    // A raised box.
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("P"));
    let span = tree.aligned(0, Node::Inline, VerticalAlign::Super);
    let a = tree.add(span, Node::Kerned("A"));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!((collect.words[1].0, collect.words[1].2), (a, 8.0));
    // `font-kerning: none` on the first, the second or both.
    const UNKERNED: TextStyle = TextStyle {
        kerning: crate::text::FontKerning::None,
        wrap: crate::text::TextWrap::NORMAL,
        bidi: crate::text::UnicodeBidi::Normal,
        ..STYLE
    };
    for (first, second) in [(UNKERNED, STYLE), (STYLE, UNKERNED), (UNKERNED, UNKERNED)] {
        let mut tree = Tree::new();
        tree.add(0, Node::KernedWith("P", first));
        let span = tree.add(0, Node::Inline);
        let a = tree.add(span, Node::KernedWith("A", second));
        let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!((collect.words[1].0, collect.words[1].2), (a, 8.0));
    }
}

/// Text under a right-to-left override kerns in the order it is drawn (Edge 158, WPT CSS2
/// `inline-formatting-context-023`: "txeT relliF" is narrower by Times New Roman's "T, e" pair): "AP" is drawn "PA" and
/// kerns as it, 14.5 wide; "PA" is drawn "AP", which no pair kerns, 16 wide.
#[test]
fn text_under_a_right_to_left_override_kerns_as_it_is_drawn() {
    for (text, width) in [("AP", 14.5), ("PA", 16.0)] {
        let mut tree = Tree::new();
        let span = tree.add(0, Node::Overridden);
        tree.add(span, Node::Kerned(text));
        let (lines, _) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!(lines.widest, width, "{text}");
    }
}

/// A run's collapsed space carries the font's kerning with the characters around it.
#[test]
fn a_run_kerns_across_its_spaces() {
    let mut tree = Tree::new();
    let run = tree.add(0, Node::Kerned("a A"));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(run, "a", 0.0, 13.0),
            word(run, "A", 8.0 - 0.25 + 4.0 - 0.5, 13.0)
        ]
    );
    assert_eq!(lines.widest, 8.0 - 0.25 + 4.0 - 0.5 + 8.0);
}

/// `text-indent` moves the first line's start in, its room with it, the others at the start (CSS Text 3 §8.1, as Edge
/// 158): "ab cd ef gh" at 40 indented 10 is "ab" from 10, then "cd ef" and "gh" from 0; its max-content width is the
/// line and the indent (86), its min-content width the first word and the indent (26). `word-spacing` widens every
/// space: "ab cd" with 6 puts "cd" at 26.
#[test]
fn text_indent_moves_the_first_line_in_and_word_spacing_widens_spaces() {
    let mut tree = Tree::new();
    let text = tree.add(0, Node::Text("ab cd ef gh", STYLE));
    let breaker = |width: f64| Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first: text,
            end: None,
        },
        width,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        em: Em::default(),
        indent: 10.0,
        rtl: false,
    };
    let mut collect = Collect::default();
    let lines = breaker(40.0).lay_out(&mut collect);
    assert_eq!(lines.count, 3);
    assert_eq!(
        collect.words,
        [
            word(text, "ab", 10.0, 13.0),
            word(text, "cd", 0.0, 31.0),
            word(text, "ef", 20.0, 31.0),
            word(text, "gh", 0.0, 49.0)
        ]
    );
    let mut collect = Collect::default();
    assert_eq!(breaker(f64::INFINITY).lay_out(&mut collect).widest, 86.0);
    assert_eq!(breaker(0.0).widest_segment(), 26.0);
    const SPACED: TextStyle = TextStyle {
        word_spacing: 6.0,
        ..STYLE
    };
    let mut tree = Tree::new();
    let spaced = tree.add(0, Node::Text("ab cd", SPACED));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [
            word(spaced, "ab", 0.0, 13.0),
            word(spaced, "cd", 26.0, 13.0)
        ]
    );
    assert_eq!(lines.widest, 42.0);
}

/// A space at the end of an inline box is the box's: its end edge comes after the space and the next box's start edge
/// after it too, or the box's end edge ends the line when the line breaks at that space (as Edge 158 lays out
/// `<span>ab </span><span>cd</span>`: the first span 20 wide on one line, 16 wide at the end of the first of two).
#[test]
fn a_space_at_an_inline_box_end_is_the_box_s() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Inline);
    tree.add(first, Node::Text("ab ", STYLE));
    let second = tree.add(0, Node::Inline);
    tree.add(second, Node::Text("cd", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(
        collect.edges,
        [
            (first, true, 0.0, 13.0),
            (first, false, 20.0, 13.0),
            (second, true, 20.0, 13.0),
            (second, false, 36.0, 13.0)
        ]
    );
    let (_, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(
        collect.edges,
        [
            (first, true, 0.0, 13.0),
            (first, false, 16.0, 13.0),
            (second, true, 0.0, 31.0),
            (second, false, 16.0, 31.0)
        ]
    );
}

/// A nowrap run's space joins the words around it, but one at the run's end is white space at the line's end, which
/// collapses (as Edge 158 sizes the nowrap span of WPT CSS2 `float-nowrap-3`): "ab " in a span ends at 16, "ab cd " at
/// 36 with its inner space kept.
#[test]
fn a_nowrap_space_at_the_end_of_a_line_collapses() {
    for (text, end) in [("ab ", 16.0), ("ab cd ", 36.0), ("ab cd", 36.0)] {
        let mut tree = Tree::new();
        let span = tree.add(0, Node::Inline);
        tree.add(span, Node::Text(text, NOWRAP));
        let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!((lines.widest, collect.edges[1].2), (end, end), "{text:?}");
    }
}

/// A kept space (white-space: pre) at the run's end does not collapse, nowrap as pre is: "ab " ends at 20, "ab cd " at 40
/// (xterm.js's rows, each cell run in its own span, lost the space after their prompt).
#[test]
fn a_kept_space_at_the_end_of_a_pre_run_stays() {
    let pre = TextStyle { white_space: WhiteSpace::Pre, ..STYLE };
    for (text, end) in [("ab ", 20.0), ("ab cd ", 40.0), ("ab cd", 36.0)] {
        let mut tree = Tree::new();
        let span = tree.add(0, Node::Inline);
        tree.add(span, Node::Text(text, pre));
        let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!((lines.widest, collect.edges[1].2), (end, end), "{text:?}");
    }
}

/// The collapsible space after a text's last word kerns with that word's last character, whatever follows it (as Edge
/// 158 sets "A " before an inline-flex): "a " then an atomic inline puts it at 8 - 0.25 + 4.
#[test]
fn a_trailing_space_kerns_with_the_last_character() {
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("a "));
    let atomic = tree.add(0, Node::Atomic(10.0, 10.0, 10.0));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.atomics[0].0, atomic);
    assert_eq!(collect.atomics[0].1, 8.0 - 0.25 + 4.0);
}

/// A text's last word kerns with the collapsible space the next text starts with, when that text goes on right after
/// it in the same font, the kerning in the word's advance (Edge 158, WPT CSS2 `line-height-125`: the L of
/// `<span>FAIL</span> <span>` is narrower by Times New Roman's "L, space" pair): a span with "a" ends at 8 - 0.25
/// before " A" or before a text of one space; another font keeps them apart.
#[test]
fn a_last_word_kerns_with_the_next_text_s_leading_space() {
    let mut tree = Tree::new();
    let span = tree.add(0, Node::Inline);
    tree.add(span, Node::Kerned("a"));
    let a = tree.add(0, Node::Kerned(" A"));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.edges[1], (span, false, 7.75, 13.0));
    // The space a text starts with carries no kerning with its first word.
    assert_eq!(collect.words[1], word(a, "A", 7.75 + 4.0, 13.0));
    // A text of one space, then a span.
    let mut tree = Tree::new();
    let span = tree.add(0, Node::Inline);
    tree.add(span, Node::Kerned("a"));
    tree.add(0, Node::Kerned(" "));
    let next = tree.add(0, Node::Inline);
    let a = tree.add(next, Node::Kerned("A"));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.edges[1], (span, false, 7.75, 13.0));
    assert_eq!(collect.words[1], word(a, "A", 7.75 + 4.0 - 0.5, 13.0));
    // The space in another font.
    let mut tree = Tree::new();
    let span = tree.add(0, Node::Inline);
    tree.add(span, Node::Kerned("a"));
    tree.add(0, Node::Text(" b", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.edges[1], (span, false, 8.0, 13.0));
}

/// The collapsible space at a text's end kerns with the next text's first character too, when that text goes on right
/// after it in the same font (as one text's space between words does): "a " then a span with "A" puts the span's word
/// at 8 - 0.25 + 4 - 0.5.
#[test]
fn a_trailing_space_kerns_with_the_next_text_s_first_character() {
    let mut tree = Tree::new();
    tree.add(0, Node::Kerned("a "));
    let span = tree.add(0, Node::Inline);
    let a = tree.add(span, Node::Kerned("A"));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.words[1], word(a, "A", 8.0 - 0.25 + 4.0 - 0.5, 13.0));
}
