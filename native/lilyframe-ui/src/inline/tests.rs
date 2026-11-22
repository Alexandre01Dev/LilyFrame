use std::sync::OnceLock;

use super::*;
use crate::text::{FontMetrics, LineHeight};

/// The text tests' font at 16 px: letters 8, digits 7, space 4; ascent 12, descent -4, line gap 2, so `normal` lines
/// are 18 tall with their baseline 13 below their top.
fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('0'..='9').map(|digit| (digit as u32, 7.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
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
    Atomic(f64, f64, f64),
    Break,
    Inline,
    /// An inline box with start and end edges.
    Boxed(f64, f64),
    Skip,
}

struct Tree {
    nodes: Vec<(Node, Option<u32>)>,
}

impl Tree {
    fn new() -> Tree {
        Tree {
            nodes: vec![(Node::Container, None)],
        }
    }

    fn add(&mut self, parent: u32, node: Node) -> u32 {
        self.nodes.push((node, Some(parent)));
        (self.nodes.len() - 1) as u32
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
            &Node::Atomic(width, height, baseline) => Item::Atomic {
                width,
                height,
                baseline,
            },
            Node::Break => Item::Break,
            Node::Inline => Item::Inline {
                start: 0.0,
                end: 0.0,
                strut: None,
            },
            &Node::Boxed(start, end) => Item::Inline {
                start,
                end,
                strut: None,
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
        strut,
        align,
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
        strut: None,
        align: TextAlign::Start,
    };
    assert_eq!(breaker.widest_segment(), 96.0);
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
        strut: None,
        align: TextAlign::Start,
    };
    assert_eq!(breaker.widest_segment(), 44.0);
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
