//! Pages of a few styles drawn at random, whatever a layout reads of them: percentages and limits, writing modes, right to left, floats,
//! margins of every kind, absolute boxes. Each is opened, then changed; after each change every box is compared with a layout made
//! from nothing (`UiDocument::verify_consistency`). A page that fails is made as small as it can be while it does, and written out.
//! `LILY_PAGES=5000` for more of them.

use super::*;
use crate::flex::{BoxSizing, Clear, Direction, Display, FlexDirection, FlexWrap, Float, Justify, JustifyAlign, Position, WritingMode};

const SAID: [&str; 4] = ["ab", "ab cd ef gh", "ab cd ef gh ij kl mn ab cd ef gh ij kl mn", "ab cd"];

/// A style of a page's few: whatever a layout reads of a child, its percentages, its margins, its flow.
fn one_of_few(random: &mut Seeded, font: u32) -> Style {
    let mut style = random_style(random, false, font, &mut String::new());
    let layout = &mut style.layout;
    let length = |random: &mut Seeded| match random.next(0, 5) {
        0 => Length::Percent(random.next(0, 120) as f64),
        1 => Length::Points(random.next(0, 90) as f64),
        _ => Length::Auto,
    };
    layout.display = [Display::Block, Display::Block, Display::Block, Display::Flex, Display::FlowRoot, Display::None, Display::Contents][random.next(0, 7) as usize];
    layout.position = [Position::Static, Position::Static, Position::Static, Position::Relative, Position::Absolute][random.next(0, 5) as usize];
    (layout.width, layout.height) = (length(random), length(random));
    let wider = std::env::var_os("LILY_WIDER").is_some();
    if wider && random.next(0, 6) == 0 {
        layout.display = Display::Grid;
    }
    for _ in 0..1 + usize::from(wider) {
        one_oddity(random, layout);
    }
    if random.next(0, 2) == 0 {
        let margin = |random: &mut Seeded| match random.next(0, 6) {
            0 => Length::Percent(random.next(0, 12) as f64),
            1 => Length::Points(-(random.next(0, 15) as f64)),
            _ => Length::Points(random.next(0, 20) as f64),
        };
        (layout.margin.top, layout.margin.bottom) = (margin(random), margin(random));
    }
    if layout.position == Position::Relative {
        (layout.inset.top, layout.inset.left) = (Length::Percent(10.0), Length::Percent(5.0));
    }
    style
}

/// What few boxes have, and what a layout has to look at.
fn one_oddity(random: &mut Seeded, layout: &mut crate::flex::Style) {
    match random.next(0, 14) {
        0 => layout.writing_mode = WritingMode::VerticalRl,
        1 => layout.text_direction = Direction::Rtl,
        2 => layout.justify_self = JustifyAlign { value: [Justify::Start, Justify::End, Justify::Center][random.next(0, 3) as usize], ..layout.justify_self },
        3 => (layout.margin.left, layout.margin.right) = (Length::Auto, [Length::Auto, Length::Points(3.0)][random.next(0, 2) as usize]),
        4 => layout.float = [Float::Left, Float::Right][random.next(0, 2) as usize],
        5 => layout.clear = [Clear::Left, Clear::Both][random.next(0, 2) as usize],
        6 => layout.aspect_ratio = Some(1.5),
        7 => layout.max_width = [Length::Percent(40.0), Length::Points(70.0)][random.next(0, 2) as usize],
        8 => (layout.min_height, layout.min_width) = (Length::Percent(20.0), Length::Percent(30.0)),
        9 => (layout.width, layout.height) = (Length::MaxContent, Length::Stretch),
        10 => layout.width = Length::Stretch,
        _ => {}
    }
}

/// A box in another (the first is the page), or the words in one.
#[derive(Clone, Copy, Debug)]
enum Node {
    Box(usize, Style),
    Words(usize, usize),
}

#[derive(Clone, Copy, Debug)]
enum Change {
    Style(usize, u32, Style),
    Words(usize, usize),
}

#[derive(Clone, Debug)]
pub(super) struct Page {
    nodes: Vec<Node>,
    changes: Vec<Change>,
}

fn words(font: u32, text: &mut String, said: usize) -> Style {
    let mut leaf = text_leaf(Style::default(), font, text, SAID[said]);
    (leaf.layout.inline, leaf.layout.display, leaf.layout.position) = (true, Display::Block, Position::Static);
    leaf
}

impl Page {
    pub(super) fn random(seed: u64) -> Page {
        let mut random = Seeded(seed * 15_485_863);
        let few: Vec<Style> = (0..random.next(1, 5)).map(|_| one_of_few(&mut random, 1)).collect();
        let mut page = sized(240.0, 300.0);
        (page.layout.display, page.layout.position) = (Display::Block, Position::Static);
        let (mut nodes, mut blocks, mut leaves) = (vec![Node::Box(0, page)], vec![0usize], Vec::new());
        for _ in 0..random.next(10, 60) {
            let parent = blocks[random.next(0, blocks.len() as u64) as usize];
            // (Lists of one kind: several of it one after the other.)
            let style = few[random.next(0, few.len() as u64) as usize];
            for _ in 0..random.next(1, 7) {
                nodes.push(Node::Box(parent, style));
                let own = nodes.len() - 1;
                if random.next(0, 6) == 0 {
                    blocks.push(own);
                } else if random.next(0, 4) > 0 {
                    nodes.push(Node::Words(own, random.next(0, 4) as usize));
                    leaves.push(nodes.len() - 1);
                }
            }
        }
        let mut changes = Vec::new();
        for _ in 0..12 {
            let at = random.next(1, nodes.len() as u64) as usize;
            match random.next(0, 5) {
                0 | 1 if !leaves.is_empty() => {
                    changes.push(Change::Words(leaves[random.next(0, leaves.len() as u64) as usize], random.next(0, 4) as usize));
                }
                // (What the percentages of its children are of.)
                2 => {
                    (page.layout.width, page.layout.height) = (Length::Points(random.next(60, 400) as f64), Length::Points(random.next(60, 400) as f64));
                    changes.push(Change::Style(0, fields::WIDTH | fields::HEIGHT, page));
                }
                _ => {
                    if let Node::Box(_, style) = &mut nodes[at].clone() {
                        style.layout.height = Length::Points(random.next(0, 50) as f64);
                        style.layout.margin = few[random.next(0, few.len() as u64) as usize].layout.margin;
                        changes.push(Change::Style(at, fields::HEIGHT | fields::MARGIN, *style));
                    }
                }
            }
        }
        Page { nodes, changes }
    }

    /// Its boxes after each change, to the bit; each commit is compared with a layout from nothing, and panics otherwise.
    pub(super) fn run(&self) -> Vec<Vec<[u64; 4]>> {
        let (mut document, font) = document();
        let mut text = String::new();
        let operations: Vec<Mutation> = self
            .nodes
            .iter()
            .enumerate()
            .map(|(at, node)| match *node {
                Node::Box(parent, style) => insert((at > 0).then_some(parent), style),
                Node::Words(parent, said) => insert(Some(parent), words(font, &mut text, said)),
            })
            .collect();
        let boxes = |document: &UiDocument| document.snapshot().rects.iter().map(|r| [r.x, r.y, r.width, r.height].map(f64::to_bits)).collect::<Vec<_>>();
        let ids = apply(&mut document, &operations, &text);
        let mut all = vec![boxes(&document)];
        for change in &self.changes {
            let mut text = String::new();
            let operation = match *change {
                Change::Style(at, fields, style) => patch(ids[at], fields, style),
                Change::Words(at, said) => patch(ids[at], fields::CONTENT, words(font, &mut text, said)),
            };
            apply(&mut document, &[operation], &text);
            all.push(boxes(&document));
        }
        all
    }

    fn fails(&self) -> bool {
        std::panic::catch_unwind(|| self.run()).is_err()
    }

    /// Without the node `gone` and what is in it.
    fn without(&self, gone: usize) -> Page {
        let (mut to, mut nodes) = (vec![None; self.nodes.len()], Vec::new());
        for (at, node) in self.nodes.iter().enumerate() {
            let parent = match *node {
                Node::Box(parent, _) | Node::Words(parent, _) => parent,
            };
            if at == gone || at > 0 && to[parent].is_none() {
                continue;
            }
            to[at] = Some(nodes.len());
            let parent = to[parent].unwrap_or(0);
            nodes.push(match *node {
                Node::Box(_, style) => Node::Box(parent, style),
                Node::Words(_, said) => Node::Words(parent, said),
            });
        }
        let changes = self.changes.iter().filter_map(|change| match *change {
            Change::Style(at, fields, style) => Some(Change::Style(to[at]?, fields, style)),
            Change::Words(at, said) => Some(Change::Words(to[at]?, said)),
        });
        Page { changes: changes.collect(), nodes }
    }

    /// As small as it can be while it fails, and told: its boxes, what each says that is not the default, its changes.
    fn smallest(mut self) -> String {
        let plain = Style::default();
        loop {
            let before = (self.nodes.len(), self.changes.len());
            for at in (0..self.changes.len()).rev() {
                let mut less = self.clone();
                less.changes.remove(at);
                if less.fails() {
                    self = less;
                }
            }
            for at in (1..self.nodes.len()).rev() {
                let less = if at < self.nodes.len() { self.without(at) } else { continue };
                if less.fails() {
                    self = less;
                }
            }
            if before == (self.nodes.len(), self.changes.len()) {
                break;
            }
        }
        macro_rules! plainer {
            ($($field:ident),*) => {$(
                for at in 1..self.nodes.len() {
                    let mut less = self.clone();
                    if let Node::Box(_, style) = &mut less.nodes[at] && style.layout.$field != plain.layout.$field {
                        style.layout.$field = plain.layout.$field;
                        if less.fails() {
                            self = less;
                        }
                    }
                }
            )*};
        }
        plainer!(padding, border, margin, inset, width, height, min_width, min_height, max_width, max_height, overflow, overflow_y, box_sizing, aspect_ratio,
            justify_self, float, clear, text_direction, writing_mode, direction, wrap, position);
        for at in 1..self.nodes.len() {
            let mut less = self.clone();
            if let Node::Box(_, style) = &mut less.nodes[at] && style.layout.display != Display::Block {
                style.layout.display = Display::Block;
                if less.fails() {
                    self = less;
                }
            }
        }
        macro_rules! says {
            ($style:expr; $($field:ident),*) => {{
                let mut out = format!("{:?}", $style.layout.display);
                $(if $style.layout.$field != plain.layout.$field { out += &format!(", {}: {:?}", stringify!($field), $style.layout.$field); })*
                out
            }};
        }
        let told = |style: &Style| says!(style; position, width, height, min_width, min_height, max_width, max_height, padding, border, margin, inset, overflow,
            box_sizing, aspect_ratio, justify_self, float, clear, text_direction, writing_mode, direction, wrap);
        let mut out = String::new();
        for (at, node) in self.nodes.iter().enumerate() {
            out += &match node {
                Node::Box(parent, style) => format!("\n  {at} in {parent}: {}", told(style)),
                Node::Words(parent, said) => format!("\n  {at} in {parent}: {:?}", SAID[*said]),
            };
        }
        for change in &self.changes {
            out += &match change {
                Change::Style(at, _, style) => format!("\n  then {at}: width {:?}, height {:?}, margin {:?}", style.layout.width, style.layout.height, style.layout.margin),
                Change::Words(at, said) => format!("\n  then {at}: {:?}", SAID[*said]),
            };
        }
        out
    }
}

/// A page 240 by 300 that then is `width` by `height`, its boxes each in the one before it, and words in the last.
fn nested(boxes: &[Style], width: f64, height: f64) -> Page {
    let mut page = sized(240.0, 300.0);
    (page.layout.display, page.layout.position) = (Display::Block, Position::Static);
    let mut nodes = vec![Node::Box(0, page)];
    nodes.extend(boxes.iter().enumerate().map(|(parent, &style)| Node::Box(parent, style)));
    nodes.push(Node::Words(boxes.len(), 2));
    (page.layout.width, page.layout.height) = (Length::Points(width), Length::Points(height));
    Page { nodes, changes: vec![Change::Style(0, fields::WIDTH | fields::HEIGHT, page)] }
}

fn block(change: impl FnOnce(&mut crate::flex::Style)) -> Style {
    let mut style = Style::default();
    style.layout.display = Display::Block;
    change(&mut style.layout);
    style
}

/// A vertical text in boxes without a height has lines as long as the window is high (CSS Writing Modes 3 §7.3.1): in a window of
/// another height it is of another width, and so is a box as wide as its content around it. The layouts kept were told of that, and
/// the widths of contents kept were not: the box kept the width it had. (The smallest of pages 249 and 87 of the random ones.)
#[test]
fn a_box_as_wide_as_a_vertical_text_follows_the_height_of_the_window() {
    let vertical = || block(|layout| layout.writing_mode = WritingMode::VerticalRl);
    let wide = |page: &Page, at: usize| page.run().iter().map(|boxes| f64::from_bits(boxes[at][2])).collect::<Vec<_>>();
    let absolute = nested(&[block(|_| {}), block(|layout| layout.position = Position::Absolute), block(|_| {}), vertical()], 330.0, 191.0);
    assert_eq!(wide(&absolute, 2), [18.0, 36.0]);
    let item = nested(&[block(|layout| layout.display = Display::Flex), block(|_| {}), block(|_| {}), vertical()], 345.0, 158.0);
    let [before, after] = wide(&item, 2)[..] else { panic!("two layouts") };
    assert!(after > before, "{before}, then {after}");
}

/// Boxes that each cross the one they are in, with a padding in percent, are measured and laid out a number of times with their number:
/// what is found of them is kept, the sizes of their contents too.
#[test]
fn a_nest_of_crossing_boxes_is_measured_in_time_with_its_depth() {
    for display in [Display::Grid, Display::Flex, Display::Block] {
        let found = |depth: usize| {
            let boxes: Vec<Style> = (0..depth)
                .map(|at| {
                    block(|layout| {
                        layout.display = display;
                        layout.writing_mode = [WritingMode::VerticalRl, WritingMode::HorizontalTb][at % 2];
                        (layout.padding.left, layout.padding.top) = (Length::Percent(3.0), Length::Percent(2.0));
                    })
                })
                .collect();
            let before = crate::flex::pass::FOUND.get();
            nested(&boxes, 330.0, 191.0).run();
            crate::flex::pass::FOUND.get() - before
        };
        let (four, eight) = (found(4), found(8));
        assert!(eight < four * 8, "{display:?}: {four} times for 4 boxes, {eight} for 8");
    }
}

/// The seeds of the pages that a test looks at: 260, or as LILY_PAGES says, `1800` or `1801-3600`.
pub(super) fn pages() -> std::ops::RangeInclusive<u64> {
    let asked = std::env::var("LILY_PAGES").unwrap_or_default();
    let (from, to) = asked.split_once('-').unwrap_or(("1", &asked));
    from.parse().unwrap_or(1)..=to.parse().unwrap_or(260)
}

#[test]
fn random_pages_of_few_styles_are_as_laid_out_from_nothing() {
    let mut failed = Vec::new();
    let tells = std::env::var_os("LILY_TELL").is_some();
    for seed in pages() {
        let page = Page::random(seed);
        let since = std::time::Instant::now();
        let fails = page.fails();
        if tells && since.elapsed().as_millis() > 400 {
            eprintln!("seed {seed}: {} ms for {} boxes", since.elapsed().as_millis(), page.nodes.len());
        }
        if fails {
            failed.push(format!("seed {seed}:{}", page.smallest()));
            // (A few say enough.)
            if failed.len() == 8 {
                break;
            }
        }
    }
    assert!(failed.is_empty(), "{} pages are not as laid out from nothing, each as small as it can be:\n{}", failed.len(), failed.join("\n"));
}

type Edit = Box<dyn Fn(&mut crate::flex::Style)>;

/// A page of these boxes, each in the one named; `words`: in which, and what. Then the change.
fn of(boxes: &[(usize, Edit)], words: &[(usize, usize)], change: Change) -> Page {
    let mut page = sized(240.0, 300.0);
    (page.layout.display, page.layout.position) = (Display::Block, Position::Static);
    let mut nodes = vec![Node::Box(0, page)];
    nodes.extend(boxes.iter().map(|(parent, edit)| Node::Box(*parent, block(|layout| edit(layout)))));
    nodes.extend(words.iter().map(|&(parent, said)| Node::Words(parent, said)));
    Page { nodes, changes: vec![change] }
}

fn window(width: f64, height: f64) -> Change {
    let mut page = sized(width, height);
    (page.layout.display, page.layout.position) = (Display::Block, Position::Static);
    Change::Style(0, fields::WIDTH | fields::HEIGHT, page)
}

fn sides(layout: &mut crate::flex::Style, percent: f64, top: f64) {
    (layout.padding.left, layout.padding.right, layout.padding.top) = (Length::Percent(percent), Length::Percent(percent), Length::Points(top));
}

/// What the sizes of contents kept once did not know they were of, in the smallest page of each (by its number among the random ones,
/// of the wider ones but the first): a margin or a padding in percent of a box across its container, which is of another size than the
/// one its key holds; a `stretch` height, which a ratio makes a width of, or which an item of a column takes its least height from.
#[test]
fn small_pages_of_few_styles() {
    let b = |edit: fn(&mut crate::flex::Style)| -> Edit { Box::new(edit) };
    let high = |at: usize, edit: fn(&mut crate::flex::Style)| Change::Style(at, fields::HEIGHT | fields::MARGIN, block(edit));
    let pages: Vec<(&str, Page)> = vec![
        ("3023", of(&[(0, b(|l| l.display = Display::Flex)), (1, b(|l| l.writing_mode = WritingMode::VerticalRl)), (2, b(|l| sides(l, 7.0, 0.0)))], &[], window(191.0, 231.0))),
        ("132", of(&[(0, b(|_| {})), (1, b(|_| {})), (2, b(|l| l.display = Display::Flex)), (3, b(|_| {})),
            (4, b(|l| { l.height = Length::Stretch; sides(l, 7.0, 3.0); l.border.top = 2.0; l.box_sizing = BoxSizing::BorderBox; l.aspect_ratio = Some(1.5); }))], &[],
            high(4, |l| { l.height = Length::Points(3.0); (l.margin.top, l.margin.bottom) = (Length::Points(14.0), Length::Points(5.0)); }))),
        ("213", of(&[(0, b(|_| {})), (1, b(|l| (l.display, l.writing_mode) = (Display::Grid, WritingMode::VerticalRl))), (2, b(|_| {})), (2, b(|l| sides(l, 1.0, 1.0)))], &[(3, 1)], window(68.0, 330.0))),
        ("275", of(&[(0, b(|l| l.width = Length::MaxContent)), (1, b(|l| (l.height, l.writing_mode) = (Length::Stretch, WritingMode::VerticalRl))), (2, b(|l| sides(l, 3.0, 2.0)))], &[], window(315.0, 120.0))),
        ("296", of(&[(0, b(|l| { sides(l, 5.0, 2.0); l.writing_mode = WritingMode::VerticalRl; })), (1, b(|l| { (l.display, l.position) = (Display::Grid, Position::Absolute); sides(l, 7.0, 3.0); })), (1, b(|_| {}))], &[(2, 1)],
            high(3, |l| l.height = Length::Points(4.0)))),
        ("433", of(&[(0, b(|l| (l.display, l.height, l.writing_mode) = (Display::Grid, Length::Percent(101.0), WritingMode::VerticalRl))), (1, b(|l| sides(l, 3.0, 3.0))), (1, b(|_| {}))], &[(3, 2)], window(318.0, 93.0))),
        ("613", of(&[(0, b(|_| {})), (1, b(|l| l.display = Display::Grid)), (2, b(|_| {})), (3, b(|_| {})), (4, b(|l| (l.width, l.writing_mode) = (Length::Percent(35.0), WritingMode::VerticalRl))), (5, b(|l| sides(l, 4.0, 3.0)))], &[],
            high(5, |l| { l.height = Length::Points(29.0); (l.margin.top, l.margin.bottom) = (Length::Points(14.0), Length::Percent(8.0)); }))),
        ("1458", of(&[(0, b(|l| {
            (l.display, l.position, l.direction, l.wrap) = (Display::Flex, Position::Absolute, FlexDirection::Column, FlexWrap::Wrap);
            (l.height, l.box_sizing) = (Length::Percent(8.0), BoxSizing::BorderBox);
            sides(l, 8.0, 0.0);
        })), (1, b(|l| (l.display, l.height) = (Display::Grid, Length::Stretch)))], &[], window(302.0, 108.0))),
    ];
    let failed: Vec<&str> = pages.iter().filter(|(_, page)| page.fails()).map(|(name, _)| *name).collect();
    assert!(failed.is_empty(), "not as laid out from nothing: {failed:?}");
}
