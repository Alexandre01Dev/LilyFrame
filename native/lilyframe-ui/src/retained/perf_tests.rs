//! Timings of the document's layout: the core's own pass, and Taffy behind the `taffy` feature, on the same
//! documents and batches. Run each engine on demand:
//! `cargo test --offline --release perf_tests -- --ignored --nocapture --test-threads=1` and the same with
//! `--features taffy`. `LILYFRAME_PERF_ONLY=page,text` times only the scenarios whose names start so.
//!
//! Every scenario reports three medians: building the document and its first layout, a whole relayout (the root's
//! width changes, so every box can move) and a small change (one leaf's size changes). Times include the whole batch
//! (staging, layout, placement, commit); the Taffy view also converts the styles of the nodes a batch changed.
//! `paint_times` paints the same documents, laid out once: a full display list each time, its runs set again.

use std::sync::Arc;
use std::time::{Duration, Instant};

use super::*;
use crate::flex::{Align, EdgeLengths, Edges, FlexDirection, FlexWrap, JustifyContent, Length};
use crate::retained::test_documents::insert;
use crate::text::{Font, FontMetrics, TextStyle};

const RUNS: usize = 7;
const ITERATIONS: u32 = 20;

fn p(points: f64) -> Length {
    Length::Points(points)
}

fn boxed(layout: flex::Style) -> Style {
    Style {
        layout,
        ..Style::default()
    }
}

fn font() -> Arc<Font> {
    let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0), (',' as u32, 4.0)];
    glyphs.extend(('a'..='z').map(|letter| (letter as u32, 7.0 + (letter as u32 % 3) as f64)));
    let metrics = FontMetrics {
        x_height: 0.0, cap_height: 0.0,
        pixel_size: 16.0,
        ascent: 12.0,
        descent: -4.0,
        line_gap: 2.0,
        missing_advance: 0.0,
    };
    // Pairs as a book face has them: some letters kern with a few of the others, most with none.
    let kerned = |left: char| if "afkprtvwy".contains(left) { "aeot.," } else { "" };
    let mut pairs = Vec::new();
    for left in 'a'..='z' {
        let mut rights: Vec<char> = kerned(left).chars().collect();
        rights.sort();
        pairs.extend(rights.iter().map(|&right| (left as u32, right as u32, -0.25)));
    }
    Arc::new(Font::kerned(metrics, &glyphs, &pairs).unwrap())
}

const WORDS: [&str; 12] = [
    "lily", "frame", "lays", "out", "a", "page", "of", "wrapping", "text", "in", "flexbox",
    "blocks",
];

/// A document to time: its insertions, their text, and the index of the node a small change resizes (and which
/// field).
struct Scenario {
    name: &'static str,
    operations: Vec<Mutation>,
    text: String,
    leaf: usize,
    leaf_field: u32,
}

/// The study's page: 1,500 wrapping rows of five cells (9,001 nodes): fixed and growing widths, gaps, padding,
/// margins, borders.
fn page() -> Scenario {
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            width: p(1200.0),
            direction: FlexDirection::Column,
            padding: EdgeLengths::all(p(8.0)),
            row_gap: p(4.0),
            ..flex::Style::DEFAULT
        }),
    )];
    for row in 0..1500 {
        let row_index = operations.len();
        operations.push(insert(
            Some(0),
            boxed(flex::Style {
                wrap: FlexWrap::Wrap,
                padding: EdgeLengths::all(p(4.0)),
                column_gap: p(8.0),
                row_gap: p(2.0),
                border: Edges::all(1.0),
                align_items: if row % 3 == 0 {
                    Align::Center
                } else {
                    Align::Stretch
                },
                justify_content: if row % 2 == 0 {
                    JustifyContent::SpaceBetween
                } else {
                    JustifyContent::FlexStart
                },
                ..flex::Style::DEFAULT
            }),
        ));
        for cell in 0..5 {
            operations.push(insert(
                Some(row_index),
                boxed(flex::Style {
                    width: p(100.0 + ((row * 7 + cell * 13) % 90) as f64),
                    height: p(20.0 + (cell * 5) as f64),
                    grow: (cell % 2) as f64,
                    min_width: p(40.0),
                    margin: EdgeLengths::all(p(1.0)),
                    ..flex::Style::DEFAULT
                }),
            ));
        }
    }
    Scenario {
        name: "page (the study's)",
        operations,
        text: String::new(),
        leaf: 2,
        leaf_field: fields::WIDTH,
    }
}

/// Text: 1,500 cards of a title and four paragraphs that wrap (9,001 nodes, 7,500 measured leaves).
fn text_page(font: u32) -> Scenario {
    let mut text = String::new();
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            width: p(1200.0),
            direction: FlexDirection::Row,
            wrap: FlexWrap::Wrap,
            column_gap: p(12.0),
            row_gap: p(12.0),
            ..flex::Style::DEFAULT
        }),
    )];
    for card in 0..1500 {
        let card_index = operations.len();
        operations.push(insert(
            Some(0),
            boxed(flex::Style {
                width: p(260.0 + (card % 5) as f64 * 20.0),
                direction: FlexDirection::Column,
                padding: EdgeLengths::all(p(6.0)),
                row_gap: p(4.0),
                ..flex::Style::DEFAULT
            }),
        ));
        for paragraph in 0..5 {
            let words = if paragraph == 0 {
                3
            } else {
                14 + (card + paragraph) % 9
            };
            let start = text.len() as u32;
            for word in 0..words {
                if word > 0 {
                    text.push(' ');
                }
                text.push_str(WORDS[(card * 5 + paragraph * 3 + word) % WORDS.len()]);
            }
            operations.push(insert(
                Some(card_index),
                Style {
                    text: Some(Text {
                        font,
                        style: TextStyle {
                            orientation: crate::text::TextOrientation::Mixed,
                            combine_upright: false,
                            autospace: false,
                            hollow: false,
                            fit: crate::text::TextFit::NONE,
                            hyphen: crate::text::Hyphen::DASH,
                            font_size: 16.0,
                            line_height: crate::text::LineHeight::Normal,
                            letter_spacing: 0.0,
                            word_spacing: 0.0,
                            indent: crate::text::TextIndent::NONE,
                            kerning: crate::text::FontKerning::Auto,
                            wrap: crate::text::TextWrap::NORMAL,
                            bidi: crate::text::UnicodeBidi::Normal,
                            white_space: crate::text::WhiteSpace::Normal,
                            align: crate::text::TextAlign::Start,
                            align_last: Default::default(),
                            justify: Default::default(),
                        },
                        start,
                        length: text.len() as u32 - start,
                    }),
                    text_rgba: 0x0000_00ff,
                    ..Style::default()
                },
            ));
        }
    }
    // The small change resizes the first card: its paragraphs wrap again.
    Scenario {
        name: "text (wrapping paragraphs)",
        operations,
        text,
        leaf: 1,
        leaf_field: fields::WIDTH,
    }
}

/// Deep nesting: 90 chains of 100 nested boxes (9,001 nodes), each level padded.
fn deep() -> Scenario {
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            width: p(1200.0),
            wrap: FlexWrap::Wrap,
            ..flex::Style::DEFAULT
        }),
    )];
    let mut leaf = 0;
    for chain in 0..90 {
        let mut parent = 0;
        for level in 0..100 {
            let index = operations.len();
            let last = level == 99;
            operations.push(insert(
                Some(parent),
                boxed(flex::Style {
                    direction: if level % 2 == 0 {
                        FlexDirection::Column
                    } else {
                        FlexDirection::Row
                    },
                    padding: EdgeLengths::all(p(1.0)),
                    width: if last {
                        p(10.0 + (chain % 7) as f64)
                    } else {
                        Length::Auto
                    },
                    height: if last { p(10.0) } else { Length::Auto },
                    ..flex::Style::DEFAULT
                }),
            ));
            if chain == 0 && last {
                leaf = index;
            }
            parent = index;
        }
    }
    Scenario {
        name: "deep (90 chains of 100 levels)",
        operations,
        text: String::new(),
        leaf,
        leaf_field: fields::WIDTH,
    }
}

/// Block flow: 1,500 sections of five blocks, vertical margins that collapse (9,001 nodes).
fn blocks() -> Scenario {
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            display: flex::Display::Block,
            width: p(1200.0),
            ..flex::Style::DEFAULT
        }),
    )];
    for section in 0..1500 {
        let section_index = operations.len();
        operations.push(insert(
            Some(0),
            boxed(flex::Style {
                display: flex::Display::Block,
                margin: EdgeLengths {
                    top: p(8.0),
                    bottom: p(12.0),
                    left: p((section % 4) as f64 * 5.0),
                    right: p(0.0),
                },
                ..flex::Style::DEFAULT
            }),
        ));
        for block in 0..5 {
            operations.push(insert(
                Some(section_index),
                boxed(flex::Style {
                    display: flex::Display::Block,
                    height: p(10.0 + block as f64),
                    width: if block == 4 { p(300.0) } else { Length::Auto },
                    margin: EdgeLengths {
                        top: p(4.0 + block as f64),
                        bottom: p(6.0),
                        left: p(0.0),
                        right: p(0.0),
                    },
                    ..flex::Style::DEFAULT
                }),
            ));
        }
    }
    Scenario {
        name: "blocks (margin collapsing)",
        operations,
        text: String::new(),
        leaf: 2,
        leaf_field: fields::HEIGHT,
    }
}

/// Wrapping lines: 300 rows of 30 growing items that wrap at the page's width (9,301 nodes).
fn wrapping() -> Scenario {
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            width: p(1200.0),
            direction: FlexDirection::Column,
            ..flex::Style::DEFAULT
        }),
    )];
    for row in 0..300 {
        let row_index = operations.len();
        operations.push(insert(
            Some(0),
            boxed(flex::Style {
                wrap: FlexWrap::Wrap,
                column_gap: p(4.0),
                row_gap: p(4.0),
                align_content: flex::AlignContent::SpaceBetween,
                ..flex::Style::DEFAULT
            }),
        ));
        for item in 0..30 {
            operations.push(insert(
                Some(row_index),
                boxed(flex::Style {
                    basis: p(40.0 + ((row * 11 + item * 17) % 120) as f64),
                    height: p(16.0 + (item % 4) as f64 * 4.0),
                    grow: (item % 3) as f64,
                    shrink: 1.0,
                    ..flex::Style::DEFAULT
                }),
            ));
        }
    }
    Scenario {
        name: "wrapping lines (300 x 30)",
        operations,
        text: String::new(),
        leaf: 2,
        leaf_field: fields::WIDTH,
    }
}

/// Absolute boxes: 1,400 rows whose static wrapper holds four cells and a badge laid out in the row (9,801 nodes).
fn absolute() -> Scenario {
    let mut operations = vec![insert(
        None,
        boxed(flex::Style {
            width: p(1200.0),
            direction: FlexDirection::Column,
            row_gap: p(2.0),
            ..flex::Style::DEFAULT
        }),
    )];
    for row in 0..1400 {
        let row_index = operations.len();
        operations.push(insert(
            Some(0),
            boxed(flex::Style {
                padding: EdgeLengths::all(p(4.0)),
                ..flex::Style::DEFAULT
            }),
        ));
        let wrapper = operations.len();
        operations.push(insert(
            Some(row_index),
            boxed(flex::Style {
                position: flex::Position::Static,
                grow: 1.0,
                column_gap: p(6.0),
                ..flex::Style::DEFAULT
            }),
        ));
        for cell in 0..4 {
            operations.push(insert(
                Some(wrapper),
                boxed(flex::Style {
                    width: p(120.0 + ((row + cell * 31) % 60) as f64),
                    height: p(24.0),
                    ..flex::Style::DEFAULT
                }),
            ));
        }
        operations.push(insert(
            Some(wrapper),
            boxed(flex::Style {
                position: flex::Position::Absolute,
                inset: EdgeLengths {
                    right: p(4.0),
                    top: p(2.0),
                    ..EdgeLengths::AUTO
                },
                width: Length::Percent(5.0),
                height: p(12.0),
                ..flex::Style::DEFAULT
            }),
        ));
    }
    Scenario {
        name: "absolute (through static boxes)",
        operations,
        text: String::new(),
        leaf: 3,
        leaf_field: fields::WIDTH,
    }
}

fn patch(target: NodeId, field: u32, value: f64) -> Mutation {
    let layout = if field == fields::WIDTH {
        flex::Style {
            width: p(value),
            ..flex::Style::DEFAULT
        }
    } else {
        flex::Style {
            height: p(value),
            ..flex::Style::DEFAULT
        }
    };
    Mutation::Patch {
        target: NodeRef::Existing(target),
        fields: StylePatch {
            fields: field,
            semantics: 0,
            extras: 0,
            style: boxed(layout),
        },
    }
}

fn median(mut values: Vec<Duration>) -> f64 {
    values.sort();
    values[values.len() / 2].as_secs_f64() * 1000.0
}

/// A page's prose: 1,000 blocks of text with links in it, in lines (8,001 nodes), the font with kerning pairs.
fn prose(font: u32) -> Scenario {
    let mut text = String::new();
    let set = TextStyle {
        orientation: crate::text::TextOrientation::Mixed,
        combine_upright: false,
        autospace: false,
        hollow: false,
        fit: crate::text::TextFit::NONE,
        hyphen: crate::text::Hyphen::DASH,
        font_size: 16.0,
        line_height: crate::text::LineHeight::Normal,
        letter_spacing: 0.0,
        word_spacing: 0.0,
        indent: crate::text::TextIndent::NONE,
        kerning: crate::text::FontKerning::Auto,
        wrap: crate::text::TextWrap::NORMAL,
        bidi: crate::text::UnicodeBidi::Normal,
        white_space: crate::text::WhiteSpace::Normal,
        align: crate::text::TextAlign::Start,
        align_last: Default::default(),
        justify: Default::default(),
    };
    let strut = Some(crate::retained::Strut { font, style: set });
    let block = |inline| flex::Style { display: flex::Display::Block, inline, shrink: 1.0, ..flex::Style::DEFAULT };
    let mut leaf = |text: &mut String, seed: usize, words: usize| {
        let start = text.len() as u32;
        for word in 0..words {
            text.push_str(WORDS[(seed + word * 5) % WORDS.len()]);
            text.push_str(if word % 7 == 6 { ", " } else { " " });
        }
        Style {
            text: Some(Text { font, style: set, start, length: text.len() as u32 - start }),
            text_rgba: 0x0000_00ff,
            ..boxed(block(true))
        }
    };
    let mut operations = vec![insert(None, boxed(flex::Style { width: p(1200.0), ..block(false) }))];
    for paragraph in 0..1000 {
        let parent = operations.len();
        operations.push(insert(Some(0), Style { strut, ..boxed(flex::Style { margin: EdgeLengths::all(p(8.0)), ..block(false) }) }));
        operations.push(insert(Some(parent), leaf(&mut text, paragraph, 20 + paragraph % 9)));
        operations.push(insert(Some(parent), Style { strut, ..boxed(block(true)) }));
        operations.push(insert(Some(parent + 2), leaf(&mut text, paragraph * 3, 2)));
        operations.push(insert(Some(parent), leaf(&mut text, paragraph * 5, 12)));
        operations.push(insert(Some(parent), Style { strut, ..boxed(block(true)) }));
        operations.push(insert(Some(parent + 5), leaf(&mut text, paragraph * 7, 1)));
        operations.push(insert(Some(parent), leaf(&mut text, paragraph * 11, 30)));
    }
    Scenario { name: "prose (lines of text and links)", operations, text, leaf: 1, leaf_field: fields::WIDTH }
}


/// One scenario's three medians, in milliseconds.
fn time(scenario: &Scenario, font: &Arc<Font>) -> (f64, f64, f64) {
    let (mut builds, mut wholes, mut ones) = (Vec::new(), Vec::new(), Vec::new());
    for _ in 0..RUNS {
        let mut document = UiDocument::new().unwrap();
        document.verify_commits = false;
        document.add_font(Arc::clone(font)).unwrap();
        let start = Instant::now();
        let result = document
            .apply_batch_text(
                document.document_revision(),
                &scenario.operations,
                &scenario.text,
                None,
            )
            .unwrap();
        builds.push(start.elapsed());
        let root = result.inserted_ids[0].unwrap();
        let leaf = result.inserted_ids[scenario.leaf].unwrap();

        let start = Instant::now();
        for i in 0..ITERATIONS {
            let width = 900.0 + (i % 10) as f64 * 37.0;
            document
                .apply_batch(
                    document.document_revision(),
                    &[patch(root, fields::WIDTH, width)],
                )
                .unwrap();
        }
        wholes.push(start.elapsed() / ITERATIONS);

        let start = Instant::now();
        for i in 0..ITERATIONS {
            let value = 60.0 + (i % 10) as f64 * 3.0;
            document
                .apply_batch(
                    document.document_revision(),
                    &[patch(leaf, scenario.leaf_field, value)],
                )
                .unwrap();
        }
        ones.push(start.elapsed() / ITERATIONS);
    }
    (median(builds), median(wholes), median(ones))
}

#[test]
#[ignore = "timings, run on demand with --release --ignored --nocapture"]
fn layout_times() {
    let engine = if cfg!(feature = "taffy") {
        "taffy"
    } else {
        "core"
    };
    let font = font();
    // Every new document gives its first font the same id.
    let font_id = UiDocument::new()
        .unwrap()
        .add_font(Arc::clone(&font))
        .unwrap();
    let scenarios = [
        page(),
        text_page(font_id),
        prose(font_id),
        deep(),
        blocks(),
        wrapping(),
        absolute(),
    ];
    eprintln!(
        "engine | scenario | nodes | build and first layout | whole relayout | one change (ms, medians of {RUNS})"
    );
    let only = std::env::var("LILYFRAME_PERF_ONLY").unwrap_or_default();
    for scenario in scenarios
        .iter()
        .filter(|s| only.is_empty() || only.split(',').any(|o| s.name.starts_with(o)))
    {
        let (build, whole, one) = time(scenario, &font);
        eprintln!(
            "{engine} | {} | {} | {build:.2} | {whole:.3} | {one:.3}",
            scenario.name,
            scenario.operations.len()
        );
    }
}

/// A full paint of a scenario's page: its display list, the cache of its runs' commands emptied first (every line set
/// again), the median of `RUNS` rounds of `ITERATIONS` each, in milliseconds; and how many commands it holds.
fn paint_time(scenario: &Scenario, font: &Arc<Font>) -> (f64, usize) {
    let mut document = UiDocument::new().unwrap();
    document.verify_commits = false;
    document.add_font(Arc::clone(font)).unwrap();
    document
        .apply_batch_text(document.document_revision(), &scenario.operations, &scenario.text, None)
        .unwrap();
    let mut commands = 0;
    let mut rounds = Vec::new();
    for _ in 0..RUNS {
        let start = Instant::now();
        for _ in 0..ITERATIONS {
            document.run_cache.borrow_mut().clear();
            commands = std::hint::black_box(document.display_list().commands.len());
        }
        rounds.push(start.elapsed() / ITERATIONS);
    }
    (median(rounds), commands)
}

/// The paint of the same documents, laid out once (`LILYFRAME_PERF_ONLY` as for `layout_times`): run it alone,
/// `perf_tests::paint_times`, to count its instructions apart from the layout's.
#[test]
#[ignore = "timings, run on demand with --release --ignored --nocapture"]
fn paint_times() {
    let font = font();
    let font_id = UiDocument::new().unwrap().add_font(Arc::clone(&font)).unwrap();
    let scenarios = [page(), text_page(font_id), prose(font_id), deep(), blocks(), wrapping(), absolute()];
    eprintln!("scenario | nodes | commands | full paint (ms, medians of {RUNS})");
    let only = std::env::var("LILYFRAME_PERF_ONLY").unwrap_or_default();
    for scenario in scenarios.iter().filter(|s| only.is_empty() || only.split(',').any(|o| s.name.starts_with(o))) {
        let (paint, commands) = paint_time(scenario, &font);
        eprintln!("{} | {} | {commands} | {paint:.3}", scenario.name, scenario.operations.len());
    }
}
