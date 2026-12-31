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
            x_height: 0.0, cap_height: 0.0,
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
    orientation: crate::text::TextOrientation::Mixed,
    combine_upright: false,
    autospace: false,
    hollow: false,
    font_size: 16.0,
    line_height: LineHeight::Normal,
    letter_spacing: 0.0,
    word_spacing: 0.0,
    indent: crate::text::TextIndent::NONE,
    kerning: crate::text::FontKerning::Auto,
    wrap: crate::text::TextWrap::NORMAL,
    bidi: crate::text::UnicodeBidi::Normal,
    fit: crate::text::TextFit::NONE,
    hyphen: crate::text::Hyphen::DASH,
    white_space: WhiteSpace::Normal,
    align: TextAlign::Start,
    align_last: crate::text::TextAlignLast::Auto,
    justify: crate::text::TextJustify::Auto,
};

const NOWRAP: TextStyle = TextStyle {
    white_space: WhiteSpace::NoWrap,
    ..STYLE
};

/// A test tree: node 0 is the container.
enum Node {
    Container,
    Text(&'static str, TextStyle),
    /// A text run with emphasis marks: in the test font with these traits at 16 px (over, under, the em over the baseline).
    Marked(&'static str, TextStyle, Font),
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
    /// Each node's first and last child and its next sibling, found without a walk: a test counts reads over a long run.
    links: Vec<[Option<u32>; 3]>,
    aligns: Vec<VerticalAlign>,
    /// Inline boxes given the test font as their own.
    fonts: Vec<bool>,
    /// Every box takes nothing of its font on a line without a text of its own (`TextStyle::hollow`).
    hollow: bool,
    /// Boxes may have their edges on each line (none does): a word is not counted the short way then.
    clones: bool,
    /// How far its lines after the first start in (`Source::later_indents`).
    later: [f64; 2],
    /// How many times a node of it was looked at: its item, or the way to another.
    read: std::cell::Cell<usize>,
}

impl Tree {
    fn new() -> Tree {
        Tree {
            nodes: vec![(Node::Container, None)],
            links: vec![[None; 3]],
            aligns: vec![VerticalAlign::Baseline],
            fonts: vec![false],
            hollow: false,
            clones: false,
            later: [0.0; 2],
            read: std::cell::Cell::new(0),
        }
    }

    fn add(&mut self, parent: u32, node: Node) -> u32 {
        self.nodes.push((node, Some(parent)));
        self.links.push([None; 3]);
        self.aligns.push(VerticalAlign::Baseline);
        self.fonts.push(false);
        let node = (self.nodes.len() - 1) as u32;
        match self.links[parent as usize][1].replace(node) {
            Some(before) => self.links[before as usize][2] = Some(node),
            None => self.links[parent as usize][0] = Some(node),
        }
        node
    }

    fn aligned(&mut self, parent: u32, node: Node, align: VerticalAlign) -> u32 {
        let node = self.add(parent, node);
        self.aligns[node as usize] = align;
        node
    }

    fn children(&self, node: u32) -> impl Iterator<Item = u32> + '_ {
        std::iter::successors(self.links[node as usize][0], move |&child| self.links[child as usize][2])
    }
}

impl Source for Tree {
    fn later_indents(&self) -> [f64; 2] {
        self.later
    }

    fn item(&self, node: u32) -> Item<'_> {
        self.read.set(self.read.get() + 1);
        match &self.nodes[node as usize].0 {
            Node::Text(text, style) => Item::Text {
                font: font(),
                text,
                style,
            },
            Node::Marked(text, style, font) => Item::Text { font, text, style },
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
            Node::Break => Item::Break { strut: self.hollow.then(|| text::line_metrics(font(), &STYLE)) },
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

    fn hollow(&self, _node: u32) -> bool {
        self.hollow
    }

    fn edged(&self, _node: u32, _end: bool) -> bool {
        false
    }

    fn clones(&self) -> bool {
        self.clones
    }

    fn first_child(&self, node: u32) -> Option<u32> {
        self.read.set(self.read.get() + 1);
        self.children(node).next()
    }

    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.read.set(self.read.get() + 1);
        self.links[node as usize][2]
    }

    fn parent(&self, node: u32) -> Option<u32> {
        self.read.set(self.read.get() + 1);
        self.nodes[node as usize].1
    }

    fn vertical_align(&self, node: u32) -> VerticalAlign {
        self.aligns[node as usize]
    }

    fn annotated(&self) -> bool {
        self.nodes.iter().any(|node| matches!(node.0, Node::Marked(..)))
    }

    fn embedding(&self, node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        matches!(self.nodes[node as usize].0, Node::Overridden)
            .then_some((crate::text::UnicodeBidi::BidiOverride, true))
    }
}

/// The test font at 16 px as its children align to it: content area 12 above the baseline and 4 below.
const EM: Em = Em {
    size: 16.0,
    x_height: 8.0,
    ascent: 12.0,
    descent: 4.0,
    em_ascent: 0.0,
};

fn lay_out_in(tree: &Tree, width: f64, em: Em) -> (Lines, Collect) {
    let breaker = Breaker {
        source: tree,
        run: Run {
            container: 0,
            first: tree.first_child(0).unwrap(),
            end: None,
            fit: 1.0,
        },
        width,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em,
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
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
            fit: 1.0,
        },
        width,
        shape: None,
        strut,
        align,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    let mut collect = Collect::default();
    let lines = breaker.lay_out(&mut collect);
    (lines, collect)
}

fn word(node: u32, text: &str, x: f64, baseline: f64) -> (u32, String, f64, f64) {
    (node, text.to_owned(), x, baseline)
}

/// The marker follows the last inline box's outer edge. The bidi pass must
/// still see its open and close events, and the full width of its icon.
#[test]
fn line_clamp_preserves_inline_boxes_and_icons() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Text("ab", STYLE));
    let link = tree.add(0, Node::Boxed(3.0, 5.0));
    tree.add(link, Node::Text("cd", STYLE));
    tree.add(link, Node::Atomic(10.0, 12.0, 10.0));
    tree.add(0, Node::Break);
    tree.add(0, Node::Text("ef", STYLE));
    let breaker = Breaker {
        source: &tree,
        run: Run { container: 0, first, end: None, fit: 1.0 },
        width: 120.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: EM,
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    for rtl in [false, true] {
        let breaker = Breaker { rtl, ..breaker };
        let mut all = Collect::default();
        let mut visible = Collect::default();
        let lines = breaker.lay_out(&mut all);
        assert_eq!(breaker.lay_out_with_clamp(&mut visible, 1), lines);
        assert_eq!(visible.edges, all.edges);
        assert_eq!(visible.atomics, all.atomics);
        if !rtl {
            assert_eq!(visible.words[2], word(first, "...", 50.0, 13.0));
        }
    }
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
            last_bottom: 18.0,
            count: 1,
            widest: 84.0,
            ..Lines::default()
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
            fit: 1.0,
        },
        width: 50.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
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
            fit: 1.0,
        },
        width: 50.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    assert_eq!(breaker.widest_segment(), 16.0);
}

/// A line's words are resolved character by character up to `CHARACTER_UNITS` characters, word by word past it (a
/// unit a character of a word of ten million took gigabytes): a word that starts with a Hebrew letter is cut in two
/// runs at the limit, and is one right-to-left word one character past it.
#[test]
fn a_line_past_the_character_limit_is_resolved_word_by_word() {
    for (letters, pieces) in [(CHARACTER_UNITS - 1, 2), (CHARACTER_UNITS, 1)] {
        let word: &'static str = Box::leak(format!("\u{5D0}{}", "a".repeat(letters)).into_boxed_str());
        let mut tree = Tree::new();
        let text = tree.add(0, Node::Text(word, STYLE));
        let (_, collect) = lay_out(&tree, 1.0e7, None, TextAlign::Start);
        let of_text: Vec<&(u32, String, f64, f64)> = collect.words.iter().filter(|word| word.0 == text).collect();
        assert_eq!(of_text.len(), pieces, "{letters} letters");
        let drawn: usize = of_text.iter().map(|word| word.1.chars().count()).sum();
        assert_eq!(drawn, letters + 1, "{letters} letters");
    }
}

/// The end edges of the boxes closed right after a `<br>` are on the `<br>`'s line, after what it holds, and the next
/// line starts with its text (Edge 158, probed: in `<span>א<br></span>א`, with Latin text, in a right-to-left block and
/// with a box around the span, the span has one rectangle, on the first line, its end border in it; the box around
/// it ends on that line too, after the span's edge). Empty boxes one in the other are given outer first, then closed
/// inner first.
#[test]
fn boxes_closed_after_a_forced_break_end_on_its_line() {
    assert_eq!(CHARACTER_UNITS, 16_384);
    for text in ["אb", "ab"] {
        // <outer><span>אb<br></span></outer>cאd
        let mut tree = Tree::new();
        let outer = tree.add(0, Node::Boxed(0.0, 3.0));
        let span = tree.add(outer, Node::Boxed(0.0, 2.0));
        tree.add(span, Node::Text(text, STYLE));
        tree.add(span, Node::Break);
        tree.add(0, Node::Text("cאd", STYLE));
        let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!(collect.lines.len(), 2);
        let (first, second) = (collect.lines[0].2, collect.lines[1].2);
        let closes: Vec<(u32, f64, bool)> =
            collect.edges.iter().filter(|edge| !edge.1).map(|edge| (edge.0, edge.2, edge.3 == first)).collect();
        // The span's end edge (2 wide) after the text, then the outer box's (3 wide), both on the first line.
        let end = if text == "ab" { 16.0 } else { 8.0 };
        assert_eq!(closes, [(span, end, true), (outer, end + 2.0, true)], "{text}");
        // The first line holds both edges; the second, `cאd`, is 16 wide (the test font gives Hebrew no advance).
        assert_eq!(lines.widest, (end + 5.0).max(16.0), "{text}");
        let after: Vec<f64> = collect.words.iter().filter(|word| word.3 == second).map(|word| word.2).collect();
        assert_eq!(after.iter().copied().fold(f64::INFINITY, f64::min), 0.0, "{text}");
    }
    // <a><b></b></a> then a Hebrew word: one opening and one closing edge each, a outside b.
    let mut tree = Tree::new();
    let a = tree.add(0, Node::Boxed(1.0, 1.0));
    let b = tree.add(a, Node::Boxed(1.0, 1.0));
    tree.add(0, Node::Text("אb c", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    let edges: Vec<(u32, bool)> = collect.edges.iter().map(|edge| (edge.0, edge.1)).collect();
    assert_eq!(edges, [(a, true), (b, true), (b, false), (a, false)]);
}

/// Without the memory to hold a piece of a line, the line is given as it was laid out, whole and once, whichever piece
/// the memory fails at (what was held, then the rest as it comes), and the next line is reordered again. The refusal
/// is a test's (`REFUSE_AT`): the piece of that rank is refused.
#[test]
fn a_line_whose_pieces_cannot_be_held_is_given_as_laid_out() {
    let mut tree = Tree::new();
    tree.add(0, Node::Text("אב cd גד", STYLE));
    tree.add(0, Node::Break);
    tree.add(0, Node::Text("הו ef זח", STYLE));
    let lines_of = |refuse: usize| {
        REFUSE_AT.with(|at| at.set(refuse));
        let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        let refused = refuse > 0 && REFUSE_AT.with(|at| at.replace(0)) == 0;
        let mut lines: Vec<Vec<(String, f64)>> = Vec::new();
        let mut baseline = f64::NAN;
        for (_, text, x, at) in collect.words {
            if at != baseline {
                (baseline, _) = (at, lines.push(Vec::new()));
            }
            lines.last_mut().unwrap().push((text, x));
        }
        (lines, refused)
    };
    let texts = |line: &[(String, f64)]| line.iter().map(|word| word.0.clone()).collect::<Vec<_>>();
    let (reordered, _) = lines_of(0);
    assert_eq!(reordered.len(), 2);
    // Reordered, a Hebrew word's letters are given in visual order.
    assert_eq!(texts(&reordered[0]), ["בא", "cd", "דג"]);
    assert_eq!(texts(&reordered[1]), ["וה", "ef", "חז"]);
    let (mut first, mut second) = (0, 0);
    for rank in 1.. {
        let (lines, refused) = lines_of(rank);
        if !refused {
            break;
        }
        assert_eq!(lines.len(), 2, "rank {rank}");
        if lines[0] != reordered[0] {
            // The first line as laid out, each word once and as it is written; the second reordered again.
            assert_eq!(texts(&lines[0]), ["אב", "cd", "גד"], "rank {rank}");
            assert_eq!(lines[1], reordered[1], "rank {rank}");
            first += 1;
        } else {
            assert_eq!(texts(&lines[1]), ["הו", "ef", "זח"], "rank {rank}");
            second += 1;
        }
    }
    // Every piece of both lines was refused in turn: three words and their breaks at least on each.
    assert!(first >= 3 && second >= 3, "{first} {second}");
}

/// The least and greatest of a range of values, as the walk of the range gives them.
#[test]
fn extremes_over_ranges_are_the_ranges_least_and_greatest() {
    let values: Vec<usize> = (0..37).map(|i| (i * 7919 + 13) % 101).collect();
    let extremes = Extremes::of(&values).unwrap();
    for from in 0..values.len() {
        for to in from..=values.len() {
            let expected = values[from..to].iter().fold((usize::MAX, 0), |(low, high), &v| (low.min(v), high.max(v)));
            assert_eq!(extremes.over(from, to), expected, "{from}..{to}");
        }
    }
    assert_eq!(Extremes::of(&[]).unwrap().over(0, 0), (usize::MAX, 0));
}

/// A word's last run is never less than nothing wide.
#[test]
fn a_words_last_run_is_never_narrower_than_nothing() {
    assert_eq!(rest_width(40.0, 24.0), 16.0);
    assert_eq!(rest_width(40.0, 41.5), 0.0);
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
            fit: 1.0,
        },
        width: 0.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    assert_eq!(breaker.widest_segment(), 44.0);
}

/// A text fits on its line by itself: a negative margin after it does not bring it back, nor what follows when it is
/// alone past the line (Chromium 152, WPT CSS2 `negative-margin-inline-002`).
#[test]
fn a_text_past_its_line_is_not_brought_back_by_a_negative_margin() {
    let mut tree = Tree::new();
    let boxed = tree.add(0, Node::Boxed(0.0, -16.0));
    let words = tree.add(boxed, Node::Text("ab cd", STYLE));
    let ef = tree.add(0, Node::Text(" ef", STYLE));
    // "ab cd" is 36 wide, 20 with the margin: at 30 "cd" goes to the next line, where "ef" has room beside it.
    let (_, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(words, "ab", 0.0, 13.0), word(words, "cd", 0.0, 31.0), word(ef, "ef", 4.0, 31.0)]);
    // At 40 both fit, and "ef" after the margin.
    let (_, collect) = lay_out(&tree, 40.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(words, "ab", 0.0, 13.0), word(words, "cd", 20.0, 13.0), word(ef, "ef", 24.0, 13.0)]);
    // A first word past its line stays there and ends it.
    let (_, collect) = lay_out(&tree, 12.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(words, "ab", 0.0, 13.0), word(words, "cd", 0.0, 31.0), word(ef, "ef", 0.0, 49.0)]);
}

/// The lines of a page in quirks mode are as high as what they hold: a text, a space between two pieces and a line break
/// alone bring their box's font, an image, the spaces at a line's ends and a break after an image do not (Quirks Mode
/// §3.1; Chromium 152).
#[test]
fn lines_of_an_old_page_are_as_high_as_what_they_hold() {
    let image = || Node::Atomic(10.0, 6.0, 6.0);
    let height = |nodes: Vec<Node>, hollow: bool| {
        let mut tree = Tree::new();
        tree.hollow = hollow;
        for node in nodes {
            tree.add(0, node);
        }
        let mut collect = Collect::default();
        let breaker = Breaker {
            source: &tree,
            run: Run { container: 0, first: tree.first_child(0).unwrap(), end: None, fit: 1.0 },
            width: 100.0,
            shape: None,
            strut: Some(text::line_metrics(font(), &STYLE)),
            align: TextAlign::Start,
            align_last: Default::default(),
            justify: Default::default(),
            wrap_style: Default::default(),
            em: EM,
            indent: 0.0,
            rtl: false,
            bidi: Default::default(),
            fit: crate::text::TextFit::NONE,
        };
        breaker.lay_out(&mut collect).height
    };
    let line = height(vec![Node::Text("x", STYLE)], false);
    assert!(line > 6.0);
    for (nodes, wanted) in [
        (vec![image()], 6.0),
        (vec![Node::Text("  ", STYLE), image(), Node::Text(" ", STYLE)], 6.0),
        (vec![image(), Node::Text(" ", STYLE), image()], line),
        (vec![image(), Node::Text("x", STYLE)], line),
        (vec![Node::Break], line),
        (vec![image(), Node::Break], 6.0),
        (vec![image(), Node::Break, Node::Break, image()], 6.0 + line + 6.0),
    ] {
        assert_eq!(height(nodes, true), wanted);
    }
    assert_eq!(height(vec![image()], false), line);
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
            fit: 1.0,
        },
        width: 0.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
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
    assert_eq!(collect.words, [word(run, "well-known", 0.0, 13.0)]);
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
        glyphs.extend([('т' as u32, 8.0), ('字' as u32, 16.0)]);
        let metrics = font().metrics();
        let pairs = [
            (' ' as u32, 'A' as u32, -0.5),
            ('P' as u32, 'A' as u32, -1.5),
            ('a' as u32, ' ' as u32, -0.25),
            ('т' as u32, 'A' as u32, -1.0),
            ('字' as u32, 'A' as u32, -1.0),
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
        fit: crate::text::TextFit::NONE,
        hyphen: crate::text::Hyphen::DASH,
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
/// kerns as it, 14.5 wide; "PA" is drawn "AP", which no pair kerns, 16 wide. So does a space between two words; what
/// follows the overriding box kerns with nothing in it: it is another run (Chromium 152).
#[test]
fn text_under_a_right_to_left_override_kerns_as_it_is_drawn() {
    for (text, after, width) in [("AP", "", 14.5), ("PA", "", 16.0), ("A P", "", 19.5), ("P A", "", 20.0), ("a", " b", 20.0), ("P", "A", 16.0)] {
        let mut tree = Tree::new();
        let span = tree.add(0, Node::Overridden);
        tree.add(span, Node::Kerned(text));
        if !after.is_empty() {
            tree.add(0, Node::Kerned(after));
        }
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

/// Nothing kerns from a letter of one script to one of another, and white space is of the script of the letter before it,
/// in its own text or an earlier one (Chromium 152: `Привет W` has none of the pair of a space and a `W` in Times).
#[test]
fn nothing_kerns_from_one_script_to_another() {
    let space = -0.25 - 0.5;
    for (texts, width) in [
        (&["a A"][..], 20.0 + space),
        (&["т A"], 20.0),
        (&["т", " A"], 20.0),
        (&["т ", "A"], 20.0),
        (&["a т A"], 32.0 - 0.25),
        (&["т a A"], 32.0 + space),
        (&["тA"], 16.0),
        (&["т", "A"], 16.0),
        (&["т", "PA"], 24.0 - 1.5),
    ] {
        let mut tree = Tree::new();
        for text in texts {
            let span = tree.add(0, Node::Inline);
            tree.add(span, Node::Kerned(text));
        }
        let (lines, _) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!(lines.widest, width, "{texts:?}");
    }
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
            fit: 1.0,
        },
        width,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 10.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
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
    // The space a text starts with kerns with its first word (Chromium 152: `<span>x</span> A` in Times).
    assert_eq!(collect.words[1], word(a, "A", 7.75 + 4.0 - 0.5, 13.0));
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
    // A space that ends the run, or comes before a forced break: it is not in the text that is shaped (Chromium's
    // `RemoveTrailingCollapsibleSpaceIfExists`; Edge 158, WPT css-contain `contain-layout-018`), and the word keeps
    // its whole advance.
    for broken in [false, true] {
        let mut tree = Tree::new();
        let span = tree.add(0, Node::Inline);
        tree.add(span, Node::Kerned("a"));
        tree.add(0, Node::Kerned(" "));
        if broken {
            tree.add(0, Node::Break);
            tree.add(0, Node::Kerned("A"));
        }
        let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!(collect.edges[1], (span, false, 8.0, 13.0), "before a break: {broken}");
    }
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

/// The white space after a space collapses, and what it would kern with is not looked for: each of the spaces between empty
/// boxes read on past all the boxes after it. The space that stays kerns with the text after them all.
#[test]
fn spaces_between_empty_boxes_do_not_read_on() {
    let laid = |count: usize| {
        let mut tree = Tree::new();
        tree.add(0, Node::Kerned("a "));
        for _ in 0..count {
            tree.add(0, Node::Inline);
            tree.add(0, Node::Kerned(" "));
        }
        let last = tree.add(0, Node::Kerned("A"));
        let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
        assert_eq!(collect.words[1], word(last, "A", 8.0 - 0.25 + 4.0 - 0.5, 13.0), "{count}");
        tree.read.get()
    };
    let (few, many) = (laid(1_000), laid(4_000));
    assert!(many < 5 * few && many < 60 * 4_000, "{few} looks, then {many}");
}

/// `text-align-last` (CSS Text 3 §6.3) places a run's last line: where `text-align` says, but a justified one at the
/// start, unless it says otherwise; with `justify` the last line fills the width as the others.
#[test]
fn the_last_line_goes_where_text_align_last_says() {
    use crate::text::TextAlignLast;
    let lay_out = |tree: &Tree, align: TextAlign, align_last: TextAlignLast| {
        let breaker = Breaker {
            source: tree,
            run: Run {
                container: 0,
                first: tree.first_child(0).unwrap(),
                end: None,
                fit: 1.0,
            },
            width: 40.0,
            shape: None,
            strut: None,
            align,
            align_last,
            justify: Default::default(),
            wrap_style: Default::default(),
            em: Em::default(),
            indent: 0.0,
            rtl: false,
            bidi: Default::default(),
            fit: crate::text::TextFit::NONE,
        };
        let mut collect = Collect::default();
        breaker.lay_out(&mut collect);
        collect.words.iter().map(|word| word.2).collect::<Vec<_>>()
    };
    let mut tree = Tree::new();
    tree.add(0, Node::Text("ab cd", STYLE));
    tree.add(0, Node::Text(" ef", STYLE));
    // At 40: "ab cd" (36), then "ef" (16), the last line.
    assert_eq!(lay_out(&tree, TextAlign::Justify, TextAlignLast::Auto), [0.0, 24.0, 0.0]);
    assert_eq!(lay_out(&tree, TextAlign::Justify, TextAlignLast::Center), [0.0, 24.0, 12.0]);
    assert_eq!(lay_out(&tree, TextAlign::Justify, TextAlignLast::End), [0.0, 24.0, 24.0]);
    assert_eq!(lay_out(&tree, TextAlign::Start, TextAlignLast::End), [0.0, 20.0, 24.0]);
    assert_eq!(lay_out(&tree, TextAlign::End, TextAlignLast::Start), [4.0, 24.0, 0.0]);
    assert_eq!(lay_out(&tree, TextAlign::Center, TextAlignLast::Auto), [2.0, 22.0, 12.0]);
    // A last line without a space has nothing to stretch: at the start.
    assert_eq!(lay_out(&tree, TextAlign::Center, TextAlignLast::Justify), [2.0, 22.0, 0.0]);
    // A block's only line is its last one.
    let mut one = Tree::new();
    one.add(0, Node::Text("ab cd", STYLE));
    assert_eq!(lay_out(&one, TextAlign::Start, TextAlignLast::Justify), [0.0, 24.0]);
    assert_eq!(lay_out(&one, TextAlign::Justify, TextAlignLast::Auto), [0.0, 20.0]);
    assert_eq!(lay_out(&one, TextAlign::Start, TextAlignLast::End), [4.0, 24.0]);
}

/// No line breaks before or after an atomic inline whose parent does not wrap (Chromium 158 `line_breaker.cc`,
/// `HandleAtomicInline`; Edge 158, WPT css-overflow `text-overflow-009`, `text-overflow-026`,
/// `text-overflow-ellipsis-003`): the parent's texts hold its `white-space`. In a nowrap block 30 wide, a box, "ab"
/// and two boxes stay on one line; an inline box that wraps, inside it, breaks around its own boxes.
#[test]
fn a_line_does_not_break_around_an_atomic_inline_in_a_parent_that_does_not_wrap() {
    let mut tree = Tree::new();
    tree.add(0, Node::Text(" ", NOWRAP));
    let first = tree.add(0, Node::Atomic(20.0, 10.0, 10.0));
    let ab = tree.add(0, Node::Text("ab", NOWRAP));
    let second = tree.add(0, Node::Atomic(20.0, 10.0, 10.0));
    let third = tree.add(0, Node::Atomic(20.0, 10.0, 10.0));
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(lines.count, 1);
    assert_eq!(
        collect.atomics.iter().map(|&(node, x, _)| (node, x)).collect::<Vec<_>>(),
        [(first, 0.0), (second, 36.0), (third, 56.0)]
    );
    assert_eq!(collect.words[0].2, 20.0);
    assert_eq!(collect.words[0].0, ab);
    assert_eq!(lines.widest, 76.0);
    // Its min-content width is the whole line's.
    let breaker = Breaker {
        source: &tree,
        run: Run {
            container: 0,
            first: tree.first_child(0).unwrap(),
            end: None,
            fit: 1.0,
        },
        width: 30.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    assert_eq!(breaker.widest_segment(), 76.0);
    // A span whose text wraps, in the nowrap block: the line breaks between the span's two boxes, not between the
    // block's own.
    let mut tree = Tree::new();
    tree.add(0, Node::Text(" ", NOWRAP));
    let outer = tree.add(0, Node::Atomic(20.0, 10.0, 10.0));
    let other = tree.add(0, Node::Atomic(20.0, 10.0, 10.0));
    let span = tree.add(0, Node::Inline);
    tree.add(span, Node::Text(" ", STYLE));
    let inner = tree.add(span, Node::Atomic(20.0, 10.0, 10.0));
    let last = tree.add(span, Node::Atomic(20.0, 10.0, 10.0));
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(lines.count, 3);
    assert_eq!(
        collect.atomics.iter().map(|&(node, x, _)| (node, x)).collect::<Vec<_>>(),
        [(outer, 0.0), (other, 20.0), (inner, 0.0), (last, 0.0)]
    );
}

/// `pre-wrap` spaces that hang at the end of a line they break are still in their inline box: its end edge comes
/// after them, past the line's width if need be, though they take no room in the line (CSS Text 3 §4.1.3; Chromium
/// 158 `inline/line_breaker.cc`, `LineBreaker::HandleTrailingSpaces`: the spaces stay in their item, which hangs;
/// Edge 158, WPT css-overflow `line-clamp/block-ellipsis-032`: a span of eight `pre-wrap` spaces before the word that
/// wraps is eight spaces wide). Collapsible spaces there are gone, and the edge is right after the word.
#[test]
fn hanging_kept_spaces_are_inside_their_inline_box() {
    for (style, close) in [(kept(WhiteSpace::PreWrap), 28.0), (STYLE, 16.0)] {
        let mut tree = Tree::new();
        let ab = tree.add(0, Node::Text("ab", STYLE));
        let spaces = tree.add(0, Node::Boxed(0.0, 0.0));
        tree.add(spaces, Node::Text("   ", style));
        let rest = tree.add(0, Node::Text("cdefgh", STYLE));
        let (lines, collect) = lay_out(&tree, 40.0, None, TextAlign::Start);
        assert_eq!(collect.words, [word(ab, "ab", 0.0, 13.0), word(rest, "cdefgh", 0.0, 31.0)]);
        assert_eq!(collect.edges, [(spaces, true, 16.0, 13.0), (spaces, false, close, 13.0)]);
        assert_eq!((lines.count, lines.widest), (2, 48.0));
    }
}

/// `text-wrap-style` (CSS Text 4 §6.2.1): "ab ab ab ab ab" in 80 fills greedily as four words and one; balanced, the
/// two lines are three words and two, aligned in the whole width (centered: the first from 12); pretty takes a word
/// down to the lone last one, as balance here.
#[test]
fn balanced_and_pretty_lines_break_in_a_narrower_width() {
    let mut tree = Tree::new();
    let text = tree.add(0, Node::Text("ab ab ab ab ab", STYLE));
    let starts = |wrap_style: crate::text::WrapStyle, align: TextAlign| {
        let breaker = Breaker {
            source: &tree,
            run: Run {
                container: 0,
                first: text,
                end: None,
                fit: 1.0,
            },
            width: 80.0,
            shape: None,
            strut: None,
            align,
            align_last: Default::default(),
            justify: Default::default(),
            wrap_style,
            em: Em::default(),
            indent: 0.0,
            rtl: false,
            bidi: Default::default(),
            fit: crate::text::TextFit::NONE,
        };
        let mut collect = Collect::default();
        let lines = breaker.lay_out(&mut collect);
        (lines.count, collect.words.iter().map(|w| w.2).collect::<Vec<_>>())
    };
    use crate::text::WrapStyle;
    assert_eq!(starts(WrapStyle::Auto, TextAlign::Start), (2, vec![0.0, 20.0, 40.0, 60.0, 0.0]));
    assert_eq!(starts(WrapStyle::Balance, TextAlign::Start), (2, vec![0.0, 20.0, 40.0, 0.0, 20.0]));
    assert_eq!(starts(WrapStyle::Balance, TextAlign::Center).1[0], 12.0);
    assert_eq!(starts(WrapStyle::Pretty, TextAlign::Start), (2, vec![0.0, 20.0, 40.0, 0.0, 20.0]));
    // Balance stops at the first forced break; pretty goes on after it. (Three words and two, or four and one.)
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Text("ab ab ab ab ab", STYLE));
    tree.add(0, Node::Break);
    tree.add(0, Node::Text("ab ab ab ab ab", STYLE));
    let broken = |wrap_style: WrapStyle, width: f64| {
        let breaker = Breaker {
            source: &tree,
            run: Run { container: 0, first, end: None, fit: 1.0 },
            width,
            shape: None,
            strut: None,
            align: TextAlign::Start,
            align_last: Default::default(),
            justify: Default::default(),
            wrap_style,
            em: Em::default(),
            indent: 0.0,
            rtl: false,
            bidi: Default::default(),
            fit: crate::text::TextFit::NONE,
        };
        let mut collect = Collect::default();
        breaker.lay_out(&mut collect);
        let mut lines: Vec<usize> = Vec::new();
        for word in &collect.words {
            if word.2 == 0.0 {
                lines.push(0);
            }
            *lines.last_mut().unwrap() += 1;
        }
        lines
    };
    assert_eq!(broken(WrapStyle::Auto, 80.0), [4, 1, 4, 1]);
    assert_eq!(broken(WrapStyle::Balance, 80.0), [3, 2, 4, 1]);
    assert_eq!(broken(WrapStyle::Pretty, 80.0), [3, 2, 3, 2]);
    // A lone last word a third of the width long has company enough (16 of 40).
    assert_eq!(broken(WrapStyle::Pretty, 40.0), [2, 2, 1, 2, 2, 1]);
    // One line: nothing to balance.
    let mut tree = Tree::new();
    let short = tree.add(0, Node::Text("ab ab", STYLE));
    let breaker = Breaker {
        source: &tree,
        run: Run { container: 0, first: short, end: None, fit: 1.0 },
        width: 80.0,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: WrapStyle::Balance,
        em: Em::default(),
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    };
    assert_eq!(breaker.lay_out(&mut Collect::default()).widest, 36.0);
}

/// A nowrap text's space offers no break, but the collapsed space of a wrapping text after it does (Edge 158, WPT
/// CSS2 `white-space-007`: `<span style="white-space: nowrap">X </span> <span …>X </span>` breaks between the spans,
/// and the first span ends at its word).
#[test]
fn a_collapsed_wrapping_space_after_a_nowrap_space_is_an_opportunity() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Inline);
    let ab = tree.add(first, Node::Text("ab ", NOWRAP));
    tree.add(0, Node::Text(" ", STYLE));
    let second = tree.add(0, Node::Inline);
    let cd = tree.add(second, Node::Text("cd ", NOWRAP));
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(ab, "ab", 0.0, 13.0), word(cd, "cd", 0.0, 31.0)]);
    assert_eq!(collect.edges[1], (first, false, 16.0, 13.0));
    assert_eq!(lines.count, 2);
    // With room they share the line, one space between them.
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(ab, "ab", 0.0, 13.0), word(cd, "cd", 20.0, 13.0)]);
    assert_eq!(lines.count, 1);
    // Without the wrapping space, no break.
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Inline);
    tree.add(first, Node::Text("ab ", NOWRAP));
    let second = tree.add(0, Node::Inline);
    tree.add(second, Node::Text("cd ", NOWRAP));
    let (lines, _) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(lines.count, 1);
}

/// Collapsible spaces a zero-width space parts do not collapse with each other (CSS Text 3 §4.1.1; Edge 158, WPT CSS2
/// `white-space-normal-005`, `-006`): within a text, at its end, and in a text of nothing else.
#[test]
fn spaces_parted_by_zero_width_spaces_each_take_room() {
    let mut tree = Tree::new();
    let text = tree.add(0, Node::Text("a\u{200B} \u{200B} \u{200B} \u{200B}b", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(text, "a", 0.0, 13.0), word(text, "b", 20.0, 13.0)]);

    let mut tree = Tree::new();
    let a = tree.add(0, Node::Text("a", STYLE));
    let span = tree.add(0, Node::Inline);
    tree.add(span, Node::Text(" \u{200B} \u{200B} ", STYLE));
    let b = tree.add(0, Node::Text("b", STYLE));
    let (_, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    let shown: Vec<_> = collect.words.iter().filter(|word| word.1 != "\u{200B}").cloned().collect();
    assert_eq!(shown, [word(a, "a", 0.0, 13.0), word(b, "b", 20.0, 13.0)]);
    assert_eq!(collect.edges, [(span, true, 8.0, 13.0), (span, false, 20.0, 13.0)]);
}

/// A text of zero-width spaces only takes no room (it is no collapsible space) and is a break opportunity (Edge 158,
/// WPT CSS2 `text-indent-intrinsic-002`: two inline-blocks with `&#x200B;` between them touch, and may part).
#[test]
fn a_text_of_a_zero_width_space_is_an_opportunity_of_no_width() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Atomic(12.0, 12.0, 12.0));
    tree.add(0, Node::Text("\u{200B}", STYLE));
    let second = tree.add(0, Node::Atomic(24.0, 12.0, 12.0));
    let (lines, collect) = lay_out(&tree, 1000.0, None, TextAlign::Start);
    // (The text is on the line with its font: 13 above the baseline, the boxes 12.)
    assert_eq!(collect.atomics, [(first, 0.0, 1.0), (second, 12.0, 1.0)]);
    assert_eq!(lines.widest, 36.0);
    let (lines, collect) = lay_out(&tree, 30.0, None, TextAlign::Start);
    assert_eq!(collect.atomics, [(first, 0.0, 1.0), (second, 0.0, 18.0)]);
    assert_eq!(lines.count, 2);
    // Before a text's first word and after its last one too.
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab\u{200B}", STYLE));
    let cd = tree.add(0, Node::Text("cd", STYLE));
    let ef = tree.add(0, Node::Text("\u{200B}ef", STYLE));
    let (_, collect) = lay_out(&tree, 20.0, None, TextAlign::Start);
    assert_eq!(
        collect.words,
        [word(ab, "ab", 0.0, 13.0), word(cd, "cd", 0.0, 31.0), word(ef, "ef", 0.0, 49.0)]
    );
    // The end edge of the box it ends comes before the break (Edge 158, WPT css-text `line-breaking-006`:
    // `X<span>&#x200B;</span>X`, the span whole on the first line).
    let mut tree = Tree::new();
    let ab = tree.add(0, Node::Text("ab", STYLE));
    let span = tree.add(0, Node::Inline);
    let space = tree.add(span, Node::Text("\u{200B}", STYLE));
    let cd = tree.add(0, Node::Text("cd", STYLE));
    let (_, collect) = lay_out(&tree, 20.0, None, TextAlign::Start);
    assert_eq!(collect.words, [word(ab, "ab", 0.0, 13.0), word(space, "\u{200B}", 16.0, 13.0), word(cd, "cd", 0.0, 31.0)]);
    assert_eq!(collect.edges, [(span, true, 16.0, 13.0), (span, false, 16.0, 13.0)]);
}

/// The words on each line of runs that touch, with where the hyphens are drawn.
fn lines_of(texts: &[(&'static str, TextStyle)], width: f64) -> Vec<String> {
    let mut tree = Tree::new();
    for &(text, style) in texts {
        tree.add(0, Node::Text(text, style));
    }
    let (_, collect) = lay_out(&tree, width, None, TextAlign::Start);
    let mut lines: Vec<(f64, String)> = Vec::new();
    for (_, text, _, baseline) in collect.words {
        match lines.last_mut() {
            Some((at, line)) if *at == baseline => line.push_str(&text),
            _ => lines.push((baseline, text)),
        }
    }
    lines.into_iter().map(|(_, line)| line).collect()
}

/// `overflow-wrap` breaks a word where its line overflows, not at its first text's end: the texts of one word are read
/// together (`<b>aaaa</b>aaaa` in Chromium 152, WPT css-text `overflow-wrap-anywhere-span-001`).
#[test]
fn an_overflowing_word_of_several_texts_breaks_where_the_line_ends() {
    let breaks = TextStyle { wrap: crate::text::TextWrap { overflow: crate::text::OverflowWrap::BreakWord, ..crate::text::TextWrap::NORMAL }, ..STYLE };
    assert_eq!(lines_of(&[("aaaa", breaks), ("bbbb", breaks)], 48.0), ["aaaabb", "bb"]);
    assert_eq!(lines_of(&[("aaaa", breaks), ("bbbb", breaks)], 32.0), ["aaaa", "bbbb"]);
    assert_eq!(lines_of(&[("aaaa", STYLE), ("bbbb", STYLE)], 32.0), ["aaaabbbb"]);
}

/// A word is measured once, not to its end at each line it is cut at: 50,000 letters of base64 in a column took 6.8 s. Held to
/// what is measured, not to a clock.
#[test]
fn a_word_of_many_lines_is_not_measured_again_at_each() {
    let breaks = TextStyle { wrap: crate::text::TextWrap { overflow: crate::text::OverflowWrap::BreakWord, ..crate::text::TextWrap::NORMAL }, ..STYLE };
    let measured = |letters: usize| {
        let word: &'static str = "abcdefgh".repeat(letters / 8).leak();
        crate::text::MEASURED.set(0);
        let lines = lines_of(&[(word, breaks)], 80.0);
        assert_eq!((lines.concat() == word, lines.len()), (true, letters.div_ceil(10)));
        let [width, height] = [(crate::flex::MeasureMode::AtMost, 80.0), (crate::flex::MeasureMode::Undefined, 0.0)].map(|(mode, size)| crate::flex::MeasureAxis::new(mode, size));
        let request = crate::flex::MeasureRequest { width, height };
        assert!(crate::text::measure(font(), word, &breaks, request).unwrap().height > 0.0);
        crate::text::MEASURED.get()
    };
    let (few, many) = (measured(800), measured(8000));
    assert!(many <= few * 11, "{few} letters measured for a word of 800, {many} for one of 8,000");
}

/// A line that breaks at a soft hyphen has room for the hyphen (WPT css-text `hyphens-manual-*`): the font below has a
/// hyphen of 8, and a syllable goes to the next line when its hyphen does not fit.
#[test]
fn a_soft_hyphen_leaves_room_for_its_hyphen() {
    static FONT: OnceLock<Font> = OnceLock::new();
    let font = FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0), ('-' as u32, 8.0)];
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        let metrics = FontMetrics { x_height: 0.0, cap_height: 0.0, pixel_size: 16.0, ascent: 12.0, descent: -4.0, line_gap: 2.0, missing_advance: 0.0 };
        Font::new(metrics, &glyphs).unwrap()
    });
    let width = |text: &str, width: f64| {
        let axis = |mode, size| crate::flex::MeasureAxis::new(mode, size);
        let request = crate::flex::MeasureRequest { width: axis(crate::flex::MeasureMode::AtMost, width), height: axis(crate::flex::MeasureMode::Undefined, 0.0) };
        let size = crate::text::measure(font, text, &STYLE, request).unwrap();
        (size.width, size.height / 18.0)
    };
    // Whole when it fits; else "ab-" and "cd".
    assert_eq!(width("ab\u{AD}cd", 32.0), (32.0, 1.0));
    assert_eq!(width("ab\u{AD}cd", 31.0).1, 2.0);
}

/// A word wider than the line, which no narrower width shortens, ends the search for narrower lines: balanced and
/// pretty lines around it are laid out (WPT css-text `white-space/text-wrap-balance-line-clamp-003`, "unbreakable"
/// in 9 characters, looped for ever).
#[test]
fn balanced_lines_around_a_word_wider_than_the_line_are_laid_out() {
    use crate::text::WrapStyle;
    for wrap_style in [WrapStyle::Balance, WrapStyle::Pretty] {
        let mut tree = Tree::new();
        let text = tree.add(0, Node::Text("ab ab ab abcdefghijkl ab", STYLE));
        let breaker = Breaker {
            source: &tree,
            run: Run { container: 0, first: text, end: None, fit: 1.0 },
            width: 60.0,
            shape: None,
            strut: None,
            align: TextAlign::Start,
            align_last: Default::default(),
            justify: Default::default(),
            wrap_style,
            em: Em::default(),
            indent: 0.0,
            rtl: false,
            bidi: Default::default(),
            fit: crate::text::TextFit::NONE,
        };
        let mut collect = Collect::default();
        let lines = breaker.lay_out(&mut collect);
        let long = collect.words.iter().find(|w| w.1 == "abcdefghijkl").unwrap();
        assert_eq!((lines.count, long.2), (3, 0.0));
    }
}

/// What annotations keep clear of: the em box, parted by the font's own em when it is known and as its content area when it
/// is not (a host that says 0), whole pixels of the area off each side.
#[test]
fn annotations_sit_on_the_em_box_of_the_text() {
    // Times New Roman at 40 px, 30.505 of whose em is over the baseline.
    assert_eq!(em_edges(40.0, 30.505, (36.0, 9.0), false), (31.0, 9.0));
    assert_eq!(em_edges(40.0, 0.0, (36.0, 9.0), false), (32.0, 8.0));
    // About a central baseline, half an em on each side.
    assert_eq!(em_edges(40.0, 30.505, (23.0, 22.0), true), (21.0, 20.0));
    // An em larger than the area takes nothing off; an area of nothing, or none at all, is what it is.
    assert_eq!(em_edges(40.0, 30.0, (20.0, 5.0), false), (20.0, 5.0));
    assert_eq!(em_edges(40.0, 30.0, (0.0, 0.0), false), (0.0, 0.0));
    assert_eq!(em_edges(0.0, 0.0, (12.0, 4.0), false), (12.0, 4.0));
}

/// Emphasis marks reach out of their line, which stays as it is: over the first line for its container to find room, over
/// and under the others by what the room beside them lacks (18 px lines, one over the text of 16 px and one under it).
#[test]
fn emphasis_marks_push_the_lines_after_them() {
    let lines = |over: f64, under: f64, em_ascent: f64, line_height: LineHeight| {
        let style = TextStyle { line_height, ..STYLE };
        let marked = || font().clone().with(crate::text::FontTraits { over, under, em_ascent, split_kerning: false, upright: 0.0 }).unwrap();
        let mut tree = Tree::new();
        tree.add(0, Node::Marked("ab", style, marked()));
        tree.add(0, Node::Break);
        tree.add(0, Node::Marked("cd", style, marked()));
        let (lines, collect) = lay_out(&tree, 100.0, None, TextAlign::Start);
        assert_eq!(collect.lines.len(), 2);
        let [(first, height, _), (second, ..)] = collect.lines[..] else { unreachable!() };
        assert_eq!(first, 0.0);
        (height, second, lines.over, lines.under)
    };
    // Without marks (a pixel is left on each side), and with 8 of them over: 7 out of the line, 6 of them past the pixel
    // under the line before.
    assert_eq!(lines(0.0, 0.0, 0.0, LineHeight::Normal), (18.0, 18.0, -1.0, -1.0));
    assert_eq!(lines(8.0, 0.0, 0.0, LineHeight::Normal), (18.0, 24.0, 7.0, -1.0));
    // Under: the line after takes back its own pixel.
    assert_eq!(lines(0.0, 8.0, 0.0, LineHeight::Normal), (18.0, 24.0, -1.0, 7.0));
    // Under one line and over the next: both.
    assert_eq!(lines(8.0, 8.0, 0.0, LineHeight::Normal), (18.0, 32.0, 7.0, 7.0));
    // An em of which 10 are over the baseline, not the ascent's 12.
    assert_eq!(lines(8.0, 0.0, 10.0, LineHeight::Normal), (18.0, 22.0, 5.0, -1.0));
    // A line lower than its text, whose marks are all out of it; one tall enough for both.
    assert_eq!(lines(8.0, 0.0, 0.0, LineHeight::Length(8.0)), (8.0, 20.0, 12.0, 0.0));
    assert_eq!(lines(8.0, 0.0, 0.0, LineHeight::Length(40.0)), (40.0, 40.0, -4.0, -12.0));
}

/// A test tree whose nodes `stands` pairs with others are those on the first line, where the container has the font
/// `TALL`.
struct FirstLine<'a> {
    tree: &'a Tree,
    stands: &'a [(u32, u32)],
}

/// The test font at 32 px: letters 16, space 8, lines of 36 with their baseline 26 below their top.
const TALL: TextStyle = TextStyle { font_size: 32.0, ..STYLE };
const TALL_EM: Em = Em { size: 32.0, x_height: 16.0, ascent: 24.0, descent: 8.0, em_ascent: 0.0 };

impl Source for FirstLine<'_> {
    fn item(&self, node: u32) -> Item<'_> {
        if self.stands.iter().any(|&(_, there)| there == node) { Item::Skip } else { self.tree.item(node) }
    }
    fn first_line(&self) -> Option<(Option<LineMetrics>, Em)> {
        Some((Some(text::line_metrics(font(), &TALL)), TALL_EM))
    }
    fn first_item(&self, node: u32) -> Item<'_> {
        if self.stands.iter().any(|&(own, _)| own == node) { Item::Skip } else { self.tree.item(node) }
    }
    fn first_child(&self, node: u32) -> Option<u32> {
        self.tree.first_child(node)
    }
    fn next_sibling(&self, node: u32) -> Option<u32> {
        self.tree.next_sibling(node)
    }
    fn parent(&self, node: u32) -> Option<u32> {
        self.tree.parent(node)
    }
    fn vertical_align(&self, node: u32) -> VerticalAlign {
        self.tree.vertical_align(node)
    }
    fn embedding(&self, node: u32) -> Option<(crate::text::UnicodeBidi, bool)> {
        self.tree.embedding(node)
    }
}

fn first_line_breaker<'a>(source: &'a FirstLine<'a>, width: f64) -> Breaker<'a, FirstLine<'a>> {
    Breaker {
        source,
        run: Run { container: 0, first: source.tree.first_child(0).unwrap(), end: None, fit: 1.0 },
        width,
        shape: None,
        strut: Some(text::line_metrics(font(), &STYLE)),
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: EM,
        indent: 0.0,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    }
}

/// The first line is made of what stands for its texts (CSS Pseudo-Elements 4 §2.1), the next ones go on from the word it
/// ends before, in the texts themselves; a line as wide as it can be depends on both.
#[test]
fn a_first_line_of_its_own_style_ends_where_its_own_words_do() {
    let mut tree = Tree::new();
    let first = tree.add(0, Node::Text("aa bb cc", STYLE));
    let first_there = tree.add(0, Node::Text("aa bb cc", TALL));
    let boxed = tree.add(0, Node::Boxed(2.0, 3.0));
    let second = tree.add(boxed, Node::Text(" dd", STYLE));
    let second_there = tree.add(boxed, Node::Text(" dd", TALL));
    let stands = [(first, first_there), (second, second_there)];
    let source = FirstLine { tree: &tree, stands: &stands };
    // "aa bb" is 72 wide there, "cc dd" 41 with the box's edges.
    let set = |width: f64| {
        let mut collect = Collect::default();
        let lines = first_line_breaker(&source, width).lay_out(&mut collect);
        (lines, collect)
    };
    let (lines, collect) = set(75.0);
    assert_eq!(
        collect.words,
        [word(first_there, "aa", 0.0, 26.0), word(first_there, "bb", 40.0, 26.0), word(first, "cc", 0.0, 49.0), word(second, "dd", 22.0, 49.0)]
    );
    assert_eq!(collect.lines, [(0.0, 36.0, 26.0), (36.0, 18.0, 49.0)]);
    assert_eq!((lines.count, lines.height), (2, 54.0));
    // The whole of it on one line.
    let (lines, collect) = set(400.0);
    assert_eq!(lines.count, 1);
    assert_eq!(collect.words.iter().map(|w| w.0).collect::<Vec<_>>(), [first_there, first_there, first_there, second_there]);
    // Its widest piece that does not break: a word of the first line ("aa", 32), wider than those of the next.
    assert_eq!(first_line_breaker(&source, 0.0).widest_segment(), 32.0);
    // The container's own line box is the first line's too when it is higher than that line's own, 36 high with its baseline
    // at 26 (Chromium 152); the text in it counts as ever.
    let lines_in = |own: LineMetrics| {
        let mut collect = Collect::default();
        Breaker { strut: Some(own), ..first_line_breaker(&source, 75.0) }.lay_out(&mut collect);
        collect.lines
    };
    assert_eq!(lines_in(LineMetrics { height: 30.0, baseline: 28.0 }), [(0.0, 36.0, 26.0), (36.0, 33.0, 64.0)]);
    assert_eq!(lines_in(LineMetrics { height: 40.0, baseline: 28.0 }), [(0.0, 40.0, 28.0), (40.0, 40.0, 68.0)]);
}

/// A word the first line cuts goes on in the text itself at the letter it was cut at; a break ends the first line, what is
/// after it is of the next.
#[test]
fn what_follows_a_first_line_goes_on_from_inside_a_word_and_after_a_break() {
    let anywhere = |style: TextStyle| TextStyle { wrap: crate::text::TextWrap { overflow: crate::text::OverflowWrap::Anywhere, ..crate::text::TextWrap::NORMAL }, ..style };
    let mut tree = Tree::new();
    let text = tree.add(0, Node::Text("abcdefgh", anywhere(STYLE)));
    let there = tree.add(0, Node::Text("abcdefgh", anywhere(TALL)));
    let stands = [(text, there)];
    let source = FirstLine { tree: &tree, stands: &stands };
    let mut collect = Collect::default();
    first_line_breaker(&source, 40.0).lay_out(&mut collect);
    let words: Vec<(u32, &str)> = collect.words.iter().map(|w| (w.0, w.1.as_str())).collect();
    assert_eq!(words, [(there, "ab"), (text, "cdefg"), (text, "h")]);

    let mut tree = Tree::new();
    let text = tree.add(0, Node::Text("a", STYLE));
    let there = tree.add(0, Node::Text("a", TALL));
    tree.add(0, Node::Break);
    let after = tree.add(0, Node::Text("b c", STYLE));
    let stands = [(text, there)];
    let source = FirstLine { tree: &tree, stands: &stands };
    let mut collect = Collect::default();
    first_line_breaker(&source, 400.0).lay_out(&mut collect);
    assert_eq!(collect.words, [word(there, "a", 0.0, 26.0), word(after, "b", 0.0, 49.0), word(after, "c", 12.0, 49.0)]);
}

/// A box aligned to the top or the bottom inside another one so aligned goes to that one's, which grows for it (Chromium
/// 152, WPT CSS2 `first-line-pseudo-013` and `-016`): the outer one alone is put at the line's top or bottom.
#[test]
fn a_box_aligned_in_an_aligned_box_goes_to_its_top_or_bottom() {
    let set = |outer: VerticalAlign, inner: VerticalAlign| {
        let mut tree = Tree::new();
        let own = tree.add(0, Node::Text("a", STYLE));
        let boxed = tree.aligned(0, Node::Inline, outer);
        tree.fonts[boxed as usize] = true;
        let word = tree.add(boxed, Node::Text("b", STYLE));
        let tall = tree.aligned(boxed, Node::Atomic(20.0, 40.0, 40.0), inner);
        let (lines, collect) = lay_out_in(&tree, 400.0, EM);
        let baseline = |node| collect.words.iter().find(|word| word.0 == node).unwrap().3;
        let top = collect.atomics.iter().find(|atomic| atomic.0 == tall).unwrap().2;
        (lines.height, baseline(own), baseline(word), top)
    };
    // The texts are 13 above their baseline and 5 below. In a box at the line's top: the line grows down to 40.
    assert_eq!(set(VerticalAlign::Top, VerticalAlign::Bottom), (40.0, 13.0, 35.0, 0.0));
    assert_eq!(set(VerticalAlign::Top, VerticalAlign::Top), (40.0, 13.0, 13.0, 0.0));
    // At its bottom: it grows up.
    assert_eq!(set(VerticalAlign::Bottom, VerticalAlign::Top), (40.0, 35.0, 13.0, 0.0));
    assert_eq!(set(VerticalAlign::Bottom, VerticalAlign::Bottom), (40.0, 35.0, 35.0, 0.0));

    // Three deep, and an outer box with nothing of its own on the second line.
    let mut tree = Tree::new();
    let mut boxed = 0;
    let mut words = Vec::new();
    for align in [VerticalAlign::Top, VerticalAlign::Bottom] {
        boxed = tree.aligned(boxed, Node::Inline, align);
        tree.fonts[boxed as usize] = true;
        words.push(tree.add(boxed, Node::Text("a", STYLE)));
    }
    let tall = tree.aligned(boxed, Node::Atomic(20.0, 60.0, 60.0), VerticalAlign::Top);
    tree.add(boxed, Node::Break);
    let after = tree.add(boxed, Node::Text("b", STYLE));
    let (lines, collect) = lay_out_in(&tree, 400.0, EM);
    let baselines: Vec<(u32, f64)> = collect.words.iter().map(|word| (word.0, word.3)).collect();
    assert_eq!(baselines, [(words[0], 55.0), (words[1], 13.0), (after, 73.0)]);
    assert_eq!(collect.atomics, [(tall, 16.0, 0.0)]);
    assert_eq!((lines.count, lines.height), (2, 78.0));
}

/// `text-autospace` between texts (Chromium 152, probed on 60 lines in Arial): an eighth of an em between an ideograph and
/// a letter, at the end of the first one, in its size; at the start of the second one, in its own, when the paragraph's
/// last such room is before the first one. There it stays where the line breaks; within one text it goes.
#[test]
fn the_room_between_an_ideograph_and_a_letter_is_in_one_of_their_boxes() {
    const SPACED: TextStyle = TextStyle { autospace: true, ..STYLE };
    // Each text's box: where it starts and ends, a line after the other; ` ` is no text's.
    let boxes = |texts: &[&'static str], width: f64| {
        let mut tree = Tree::new();
        let mut inlines = Vec::new();
        for &text in texts {
            if text == " " {
                tree.add(0, Node::Text(text, SPACED));
                continue;
            }
            let inline = tree.add(0, Node::Inline);
            inlines.push((inline, tree.add(inline, Node::Text(text, SPACED))));
        }
        let (lines, collect) = lay_out(&tree, width, None, TextAlign::Start);
        let at = inlines.into_iter().map(|(inline, text)| {
            let start = collect.words.iter().find(|word| word.0 == text).unwrap().2;
            (start, collect.edges.iter().find(|edge| edge.0 == inline && !edge.1).unwrap().2)
        });
        (at.collect::<Vec<_>>(), lines.widest, lines.count)
    };
    // The first room is at the end of what is before it, and so are those of a text the last one was at or in.
    assert_eq!(boxes(&["ab", "字", "c"], 500.0), (vec![(0.0, 18.0), (18.0, 36.0), (36.0, 44.0)], 44.0, 1));
    assert_eq!(boxes(&["字a", "字"], 500.0), (vec![(0.0, 28.0), (28.0, 44.0)], 44.0, 1));
    // The last one was before "b": the ideograph has it before it, and the next one after it.
    assert_eq!(boxes(&["字a", "b", "字", "c"], 500.0), (vec![(0.0, 26.0), (26.0, 34.0), (34.0, 54.0), (54.0, 62.0)], 62.0, 1));
    // None past a space, nor between two of a kind.
    assert_eq!(boxes(&["ab", " ", "字", "水"], 500.0).0, [(0.0, 16.0), (20.0, 36.0), (36.0, 52.0)]);
    // Where the line breaks between them it stays: past 17, and at the next line's start.
    assert_eq!(boxes(&["ab", "字"], 17.0), (vec![(0.0, 18.0), (0.0, 16.0)], 18.0, 2));
    assert_eq!(boxes(&["字a", "b", "字"], 34.0), (vec![(0.0, 26.0), (26.0, 34.0), (0.0, 18.0)], 34.0, 2));
    // Within a text it goes, but is counted while the letters are on one line.
    assert_eq!((boxes(&["ab字"], 34.0).2, boxes(&["ab字"], 33.0).2), (1, 2));
    // Two parts of it, as a fallback font cuts it, are one text.
    let parts = |width: f64| {
        let mut tree = Tree::new();
        let inline = tree.add(0, Node::Inline);
        let (first, second) = (tree.add(inline, Node::Text("ab", SPACED)), tree.add(inline, Node::Text("字", SPACED)));
        let (lines, collect) = lay_out(&tree, width, None, TextAlign::Start);
        assert_eq!((collect.words[0].0, collect.words[1].0), (first, second));
        (collect.words[1].2, lines.widest, lines.count)
    };
    assert_eq!((parts(34.0), parts(33.0)), ((18.0, 34.0, 1), (0.0, 16.0, 2)));
    // Counted once between texts of one font as well (letters of two scripts do not kern).
    let mut tree = Tree::new();
    let (first, second) = (tree.add(0, Node::Inline), tree.add(0, Node::Inline));
    tree.add(first, Node::KernedWith("字", SPACED));
    tree.add(second, Node::KernedWith("A", SPACED));
    let (lines, collect) = lay_out(&tree, 500.0, None, TextAlign::Start);
    assert_eq!((collect.words[1].2, lines.widest), (18.0, 26.0));
}

/// A breaker of all the tree's nodes in lines `width` wide, the first one `indent` in.
fn breaker_of(tree: &Tree, width: f64, indent: f64) -> Breaker<'_, Tree> {
    Breaker {
        source: tree,
        run: Run { container: 0, first: tree.first_child(0).unwrap(), end: None, fit: 1.0 },
        width,
        shape: None,
        strut: None,
        align: TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
        wrap_style: Default::default(),
        em: EM,
        indent,
        rtl: false,
        bidi: Default::default(),
        fit: crate::text::TextFit::NONE,
    }
}

/// The min-content width of a text is counted without a copy of the cursor for each of its words, and its max-content
/// width reads it once.
#[test]
fn the_widths_of_a_long_text_are_counted_without_copies() {
    let copies = |words: usize, width: &dyn Fn(&Breaker<'_, Tree>) -> f64| {
        let mut tree = Tree::new();
        tree.add(0, Node::Text(Box::leak("some words of it ".repeat(words / 4).into_boxed_str()), STYLE));
        let breaker = breaker_of(&tree, f64::INFINITY, 0.0);
        let before = COPIES.get();
        let width = width(&breaker);
        (width, COPIES.get() - before)
    };
    let least = |breaker: &Breaker<'_, Tree>| breaker.widest_segment();
    let ((few, some), (many, more)) = (copies(40, &least), copies(4_000, &least));
    assert_eq!((few, many), (40.0, 40.0));
    assert!(more <= some && more < 20, "{some} copies, then {more}");
    let most = |breaker: &Breaker<'_, Tree>| breaker.measure().widest;
    let (measured, put) = (copies(4_000, &most), copies(4_000, &|breaker| breaker.lay_out(&mut Collect::default()).widest));
    assert_eq!(measured.0, put.0);
    assert!(measured.1 < put.1, "{} copies measuring, {} putting", measured.1, put.1);
}

/// Whatever a run holds, its widths are the ones counted piece after piece, and those of its lines put somewhere.
#[test]
fn the_short_ways_to_a_run_s_widths_change_nothing() {
    use crate::text::{OverflowWrap, TextWrap, WordBreak};
    const TEXTS: [&str; 20] = [
        "ab ", "ab", " ", "wide words in it", " and more-of it ", "a\u{ad}b c", "ab\u{ad} cd", "\u{200b}", "a\u{200b}b ", "\u{200b} a",
        "\n", "a\nb c", "\ta  b", "字平水 a", "a字 b、", "x\u{3000}y z", "\u{3000}", "", "P A a ", "one two three four five",
    ];
    let mut seed = 0x9e37_79b9_u32;
    let mut pick = |count: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as usize % count
    };
    for round in 0..20_000 {
        let mut trees = [Tree::new(), Tree::new()];
        let mut open = vec![0u32];
        for _ in 0..1 + pick(9) {
            let parent = open[open.len() - 1];
            let kind = pick(12);
            let style = TextStyle {
                white_space: [WhiteSpace::Normal, WhiteSpace::Normal, WhiteSpace::Normal, WhiteSpace::NoWrap, WhiteSpace::Pre, WhiteSpace::PreWrap, WhiteSpace::PreLine, WhiteSpace::BreakSpaces][pick(8)],
                letter_spacing: [0.0, 0.0, 0.3, -1.0][pick(4)],
                wrap: TextWrap {
                    overflow: [OverflowWrap::Normal, OverflowWrap::Normal, OverflowWrap::BreakWord, OverflowWrap::Anywhere][pick(4)],
                    word_break: [WordBreak::Normal, WordBreak::Normal, WordBreak::BreakAll, WordBreak::KeepAll, WordBreak::BreakWord][pick(5)],
                    ..TextWrap::NORMAL
                },
                ..STYLE
            };
            let (text, sides) = (TEXTS[pick(TEXTS.len())], [(0.0, 0.0), (3.0, 5.25), (-2.0, -4.0), (0.0, 7.0)][pick(4)]);
            for tree in &mut trees {
                match kind {
                    0..=5 => tree.add(parent, Node::Text(text, style)),
                    6 => tree.add(parent, Node::KernedWith(text, style)),
                    7 => tree.add(parent, Node::Atomic(9.0 + sides.1, 10.0, 8.0)),
                    8 => tree.add(parent, Node::Break),
                    _ => tree.add(parent, Node::Boxed(sides.0, sides.1)),
                };
            }
            match kind {
                9.. => open.push((trees[0].nodes.len() - 1) as u32),
                _ if open.len() > 1 && pick(3) == 0 => drop(open.pop()),
                _ => {}
            }
        }
        trees[1].clones = true;
        let indent = [0.0, 0.0, 0.0, 6.0, -3.0][pick(5)];
        let [short, long] = [0, 1].map(|at| breaker_of(&trees[at], f64::INFINITY, indent).widest_segment());
        assert_eq!(short, long, "round {round}");
        let breaker = breaker_of(&trees[0], f64::INFINITY, indent);
        let (measured, put) = (breaker.measure(), breaker.lay_out(&mut Collect::default()));
        assert_eq!(measured, put, "round {round}");
    }
}

/// `text-indent`'s `hanging` and `each-line`: which lines start in, and the room it leaves them (Edge 159).
#[test]
fn the_lines_an_indent_says_start_in() {
    let mut tree = Tree::new();
    let style = TextStyle { white_space: WhiteSpace::PreLine, ..STYLE };
    let text = tree.add(0, Node::Text("ab cd ef\ngh ij kl", style));
    let starts = |tree: &Tree, indent: f64| {
        let mut collect = Collect::default();
        let lines = breaker_of(tree, 50.0, indent).lay_out(&mut collect);
        let mut starts: Vec<(f64, f64)> = Vec::new();
        for word in &collect.words {
            assert_eq!(word.0, text);
            if starts.last().is_none_or(|last| last.0 != word.3) {
                starts.push((word.3, word.2));
            }
        }
        (lines.count, starts.into_iter().map(|(_, x)| x).collect::<Vec<_>>())
    };
    let plain = starts(&tree, 0.0);
    assert!(plain.1.iter().all(|x| *x == 0.0));
    // hanging: all but the first; each-line: the first and the one after the break; both: the others.
    tree.later = [8.0, 8.0];
    let (count, hanging) = starts(&tree, 0.0);
    assert_eq!((count, hanging[0]), (hanging.len(), 0.0));
    assert!(hanging[1..].iter().all(|x| *x == 8.0), "{hanging:?}");
    tree.later = [8.0, 0.0];
    let (_, each) = starts(&tree, 8.0);
    assert_eq!(each.iter().filter(|x| **x == 8.0).count(), 2, "{each:?}");
    tree.later = [0.0, 8.0];
    let (_, both) = starts(&tree, 0.0);
    assert_eq!(both.iter().filter(|x| **x == 0.0).count(), 2, "{both:?}");
    // The widest content has the indent of its own line.
    tree.later = [8.0, 8.0];
    let widest = breaker_of(&tree, f64::INFINITY, 0.0).measure().widest;
    tree.later = [0.0; 2];
    assert_eq!(widest, breaker_of(&tree, f64::INFINITY, 0.0).measure().widest + 8.0);
}
