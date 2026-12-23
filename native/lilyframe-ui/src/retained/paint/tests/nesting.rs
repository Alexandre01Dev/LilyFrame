//! How often boxes are laid out where every level of a page asks for more than one layout of what is in it.
use super::*;
use crate::flex::{Float, FlexDirection, InitialLetter, Multicol, contain, multicol_flags, text_box};
use crate::retained::Strut;
use crate::text::{FitScale, TextFit};

/// What a level of the nest has, a bit each.
type Level = u32;
const SPAN: Level = 1 << 0;
const MARGINS: Level = 1 << 1;
const CLAMP: Level = 1 << 2;
const CLAMPS: Level = 1 << 3;
const TRIMS: Level = 1 << 4;
const FLOATS: Level = 1 << 5;
const FIRST_LINE: Level = 1 << 6;
const LETTER: Level = 1 << 7;
const PERCENT: Level = 1 << 8;
const MIN_CONTENT: Level = 1 << 9;
const FIT_CONTENT: Level = 1 << 10;
const TABLE: Level = 1 << 11;
const ROW: Level = 1 << 12;
const COLUMN: Level = 1 << 13;
const GRID: Level = 1 << 14;
const INLINE_BLOCK: Level = 1 << 15;
const SCROLL: Level = 1 << 16;
const LINES: Level = 1 << 17;
const MIN_HEIGHT: Level = 1 << 18;
const RUBY: Level = 1 << 19;
const SHORT: Level = 1 << 20;
const COLUMNS: Level = 1 << 21;
const FITS: Level = 1 << 22;
const TALL: Level = 1 << 23;
const CLEAR: Level = 1 << 24;
const NAMES: [(Level, &str); 25] = [
    (SPAN, "in an inline box"),
    (MARGINS, "margins"),
    (CLAMP, "one clamp around them all"),
    (CLAMPS, "a clamp each"),
    (TRIMS, "text-box-trim"),
    (FLOATS, "a float first"),
    (FIRST_LINE, "::first-line"),
    (LETTER, "an initial letter"),
    (PERCENT, "percentage heights"),
    (MIN_CONTENT, "min-content width"),
    (FIT_CONTENT, "fit-content width"),
    (TABLE, "a table"),
    (ROW, "a flex row"),
    (COLUMN, "a flex column"),
    (GRID, "a grid"),
    (INLINE_BLOCK, "an inline-block"),
    (SCROLL, "overflow: auto"),
    (LINES, "a line before and after"),
    (MIN_HEIGHT, "min-height: min-content"),
    (RUBY, "a ruby annotation over its first line"),
    (SHORT, "a clamp of one line around them all"),
    (COLUMNS, "two columns 40 high filled in turn"),
    (FITS, "lines grown to their room"),
    (TALL, "a float beside them all"),
    (CLEAR, "clear"),
];

fn name(level: Level) -> String {
    NAMES.iter().filter(|(bit, _)| level & bit != 0).map(|(_, name)| *name).collect::<Vec<_>>().join(" + ")
}

/// The most nodes a level adds around the next one.
fn nodes(level: Level) -> usize {
    1 + [SPAN, FIRST_LINE | LETTER | LINES, ROW | COLUMN | GRID].iter().filter(|bits| level & **bits != 0).count() + if level & TABLE != 0 { 3 } else { 0 }
}

/// A page of `depth` levels: how many boxes it has, and how many its layout laid out.
fn laid_out(depth: usize, level: Level) -> (usize, usize) {
    let (mut document, font) = document();
    let (mut text, mut operations) = (String::new(), Vec::new());
    let block = |margins: bool| {
        let mut style = Style::default();
        style.layout.display = Display::Block;
        let fit = if level & FITS != 0 { TextFit { scale: FitScale::Grow, ..TextFit::NONE } } else { TextFit::NONE };
        style.strut = Some(Strut { font, style: TextStyle { fit, ..SET } });
        if margins {
            style.layout.margin.top = Length::Points(3.0);
            style.layout.margin.bottom = Length::Points(3.0);
        }
        style
    };
    let mut root = sized(400.0, 300.0);
    root.layout.display = Display::Block;
    operations.push(insert(None, root));
    let mut outer = block(level & MARGINS != 0);
    outer.layout.line_clamp = if level & SHORT != 0 { 1 } else if level & CLAMP != 0 { 1000 } else { 0 };
    outer.layout.text_box = if level & TRIMS != 0 { text_box::BOTH } else { 0 };
    operations.push(insert(Some(0), outer));
    if level & TALL != 0 {
        let mut style = sized(30.0, 5000.0);
        style.layout.display = Display::Block;
        style.layout.float = Float::Right;
        operations.push(insert(Some(1), style));
    }
    let mut at = 1;
    for _ in 0..depth {
        let mut add = |parent: usize, style: Style| {
            operations.push(insert(Some(parent), style));
            operations.len() - 1
        };
        if level & LINES != 0 {
            add(at, inline_level(text_leaf(Style::default(), font, &mut text, "ab ")));
        }
        if level & (ROW | COLUMN | GRID) != 0 {
            let mut style = block(false);
            style.layout.display = if level & GRID != 0 { Display::Grid } else { Display::Flex };
            style.layout.direction = if level & COLUMN != 0 { FlexDirection::Column } else { FlexDirection::Row };
            at = add(at, style);
        }
        if level & TABLE != 0 {
            for display in [Display::Table, Display::TableRow, Display::TableCell] {
                let mut style = block(false);
                style.layout.display = display;
                at = add(at, style);
            }
        }
        if level & SPAN != 0 {
            let mut style = block(false);
            style.layout.inline = true;
            at = add(at, style);
        }
        let float = || {
            let mut style = sized(3.0, 3.0);
            style.layout.display = Display::Block;
            style.layout.float = Float::Left;
            style
        };
        if level & FLOATS != 0 {
            add(at, float());
        }
        let mut own = block(level & MARGINS != 0);
        let layout = &mut own.layout;
        layout.line_clamp = if level & CLAMPS != 0 { 1000 } else { 0 };
        layout.text_box = if level & TRIMS != 0 { text_box::BOTH } else { 0 };
        if level & CLEAR != 0 {
            layout.clear = crate::flex::Clear::Left;
        }
        if level & PERCENT != 0 {
            layout.height = Length::Percent(50.0);
        }
        if level & MIN_CONTENT != 0 {
            layout.width = Length::MinContent;
        }
        if level & FIT_CONTENT != 0 {
            layout.width = Length::FitContent;
        }
        if level & MIN_HEIGHT != 0 {
            layout.min_height = Length::MinContent;
        }
        if level & SCROLL != 0 {
            layout.overflow = Overflow::Auto;
            layout.scrollbar_width = 15.0;
        }
        if level & INLINE_BLOCK != 0 {
            layout.display = Display::FlowRoot;
            layout.inline = true;
        }
        // (Cut where a line or a margin above the next level pushes it past their end: laid out again in rows that go
        // on in the columns around, `multicol::Band`.)
        if level & COLUMNS != 0 {
            layout.column_gap = Length::Points(0.0);
            if layout.height == Length::Auto {
                layout.height = Length::Points(40.0);
            }
            own.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
        }
        at = add(at, own);
        if level & FIRST_LINE != 0 {
            let mut style = block(false);
            style.layout.display = Display::None;
            style.layout.contain = contain::FIRST_LINE;
            add(at, style);
        }
        if level & LETTER != 0 {
            let mut style = float();
            style.layout.display = Display::FlowRoot;
            style.layout.initial_letter = Some(InitialLetter { size_64ths: 128, sink: 1 });
            add(at, style);
        }
        if level & RUBY != 0 {
            let mut column = block(false);
            column.layout.display = Display::FlowRoot;
            column.layout.inline = true;
            column.layout.width = Length::Points(20.0);
            column.layout.margin.top = Length::Points(-12.0);
            column.layout.contain = contain::RUBY_COLUMN;
            let column = add(at, column);
            let mut annotation = sized(20.0, 12.0);
            annotation.layout.display = Display::Block;
            add(column, annotation);
            add(column, block_text(font, &mut text, "cd"));
        }
        if level & LINES != 0 {
            add(at, inline_level(text_leaf(Style::default(), font, &mut text, "cd ")));
        }
    }
    operations.push(insert(Some(at), inline_level(text_leaf(Style::default(), font, &mut text, "ef gh"))));
    let count = operations.len();
    apply(&mut document, &operations, &text);
    (count, document.engine.laid_out())
}

/// The most layouts a box may have, on average, however deep it is.
const MOST: usize = 24;

fn over(level: Level) -> Option<String> {
    let mut seen = Vec::new();
    for depth in [5, 10, 20, 40] {
        let depth = depth.min(118 / nodes(level));
        let (boxes, laid) = laid_out(depth, level);
        assert!(laid >= depth, "{}: {laid} layouts of {boxes} boxes", name(level));
        seen.push(format!("{depth} levels, {boxes} boxes: {laid}"));
        if laid > MOST * boxes {
            return Some(format!("{}: {}", name(level), seen.join("; ")));
        }
    }
    None
}

/// Every property that makes a second layout of a box, alone and by pairs, in blocks and in blocks in inline boxes: a
/// box is laid out a number of times that its depth does not make grow.
#[test]
fn boxes_are_laid_out_a_bounded_number_of_times_at_any_depth() {
    let worker = std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
        let mut found = Vec::new();
        for (index, (first, _)) in NAMES.iter().enumerate() {
            for (second, _) in &NAMES[index..] {
                for around in [0, SPAN, MARGINS, SPAN | MARGINS] {
                    let level = first | second | around;
                    if around & (first | second) == 0 {
                        found.extend(over(level));
                    }
                }
            }
        }
        assert!(found.is_empty(), "{} of them:\n{}", found.len(), found.join("\n"));
    });
    if let Err(panic) = worker.unwrap().join() {
        std::panic::resume_unwind(panic);
    }
}

/// A block in an inline box is laid out beside its container's floats after it was measured: what it holds is measured
/// once with it, not laid out among floats again at each level (four times the levels, four times the layouts).
#[test]
fn blocks_in_inline_boxes_among_floats_cost_no_more_the_deeper_they_are() {
    let worker = std::thread::Builder::new().stack_size(64 << 20).spawn(|| {
        for with in [0, MARGINS, TRIMS, MARGINS | TRIMS, CLEAR | TRIMS, LETTER, LETTER | TRIMS, COLUMNS, COLUMNS | TRIMS, SCROLL] {
            let level = SPAN | FLOATS | with;
            let [(few, less), (many, more)] = [8, 32].map(|depth| laid_out(depth, level));
            assert!(more * few <= 5 * less * many / 4, "{}: {less} layouts of {few} boxes, {more} of {many}", name(level));
        }
    });
    if let Err(panic) = worker.unwrap().join() {
        std::panic::resume_unwind(panic);
    }
}
