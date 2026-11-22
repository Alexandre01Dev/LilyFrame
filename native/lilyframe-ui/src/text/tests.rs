use std::sync::OnceLock;

use super::*;
use crate::flex::{MeasureAxis, tests::Seeded};
use crate::retained::{Measurer, Mutation, NodeId, NodeRef, Style, UiDocument};

/// A FrogEngine-like font at 16 px: integer advances (letters 8, digits 7, space 4, 'é' 9), ascent 12, descent -4,
/// line gap 2, so `normal` lines are 18 tall.
fn font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('0'..='9').map(|digit| (digit as u32, 7.0)));
        glyphs.extend(('A'..='Z').map(|letter| (letter as u32, 8.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        glyphs.push(('é' as u32, 9.0));
        glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
        Font::new(METRICS, &glyphs).unwrap()
    })
}

const METRICS: FontMetrics = FontMetrics {
    pixel_size: 16.0,
    ascent: 12.0,
    descent: -4.0,
    line_gap: 2.0,
    missing_advance: 0.0,
};

const STYLE: TextStyle = TextStyle {
    font_size: 16.0,
    line_height: 0.0,
    letter_spacing: 0.0,
};

fn request(mode: MeasureMode, size: f64) -> MeasureRequest {
    MeasureRequest {
        width: MeasureAxis::new(mode, size),
        height: MeasureAxis::new(MeasureMode::Undefined, 0.0),
    }
}

fn measured(text: &str, mode: MeasureMode, size: f64) -> (f64, f64) {
    let size = measure(font(), text, &STYLE, request(mode, size)).unwrap();
    (size.width, size.height)
}

#[test]
fn one_line_is_the_sum_of_advances_as_frogengine_measures_it() {
    // font_measure_text: the sum of the glyphs' integer advances, no kerning.
    assert_eq!(measured("Hello", MeasureMode::Undefined, 0.0), (40.0, 18.0));
    assert_eq!(
        measured("Hello world", MeasureMode::Undefined, 0.0),
        (84.0, 18.0)
    );
    assert_eq!(
        measured("2026 été", MeasureMode::Undefined, 0.0),
        (4.0 * 7.0 + 4.0 + 9.0 + 8.0 + 9.0, 18.0)
    );
    // A character the font lacks counts its missing advance (0 here, as FrogEngine skips it).
    assert_eq!(
        measured("a\u{1F438}b", MeasureMode::Undefined, 0.0),
        (16.0, 18.0)
    );
}

#[test]
fn white_space_collapses_and_takes_no_room_at_line_ends() {
    let reference = measured("Hello world", MeasureMode::Undefined, 0.0);
    for text in [
        "  Hello world  ",
        "Hello \t\n\r\x0C world",
        "\nHello   world\n",
    ] {
        assert_eq!(
            measured(text, MeasureMode::Undefined, 0.0),
            reference,
            "{text:?}"
        );
    }
    for text in ["", "   ", "\t\n"] {
        assert_eq!(
            measured(text, MeasureMode::Undefined, 0.0),
            (0.0, 0.0),
            "{text:?}"
        );
        assert_eq!(
            measured(text, MeasureMode::Exactly, 50.0),
            (0.0, 0.0),
            "{text:?}"
        );
    }
}

/// UAX #14 class ZW: a zero-width space is a break opportunity that takes no room (Taffy's `measure_child_constraint`,
/// Chromium breaks there).
#[test]
fn a_zero_width_space_breaks_without_taking_room() {
    // "ab", "cd", "ef": 16 each, joined by nothing on a line.
    let text = "ab\u{200B}cd\u{200B}ef";
    assert_eq!(measured(text, MeasureMode::Undefined, 0.0), (48.0, 18.0));
    assert_eq!(measured(text, MeasureMode::MinContent, 0.0), (16.0, 54.0));
    assert_eq!(measured(text, MeasureMode::AtMost, 40.0), (32.0, 36.0));
    // Mixed with spaces: a space keeps its advance, the zero-width space adds none.
    assert_eq!(
        measured("ab \u{200B}cd\u{200B}ef", MeasureMode::Undefined, 0.0),
        (52.0, 18.0)
    );
    // Set: no glyph for the zero-width space, positions packed.
    struct Collect(Vec<(char, f64)>, usize);
    impl LineSink for Collect {
        fn glyph(&mut self, character: char, x: f64) {
            self.0.push((character, x));
        }
        fn end_line(&mut self, _: f64) {
            self.1 += 1;
        }
    }
    let mut collect = Collect(Vec::new(), 0);
    assert_eq!(set(font(), text, &STYLE, 40.0, &mut collect), 2);
    assert_eq!(
        collect.0,
        [
            ('a', 0.0),
            ('b', 8.0),
            ('c', 16.0),
            ('d', 24.0),
            ('e', 0.0),
            ('f', 8.0)
        ]
    );
}

#[test]
fn lines_fill_greedily_and_a_long_word_overflows_its_line() {
    // "Hello world again": 40, 40, 40 with spaces of 4.
    let text = "Hello world again";
    assert_eq!(measured(text, MeasureMode::Exactly, 128.0), (128.0, 18.0));
    assert_eq!(measured(text, MeasureMode::Exactly, 127.0), (127.0, 36.0));
    assert_eq!(measured(text, MeasureMode::Exactly, 84.0), (84.0, 36.0));
    assert_eq!(measured(text, MeasureMode::Exactly, 83.0), (83.0, 54.0));
    // At most: the widest line, not the available width.
    assert_eq!(measured(text, MeasureMode::AtMost, 100.0), (84.0, 36.0));
    assert_eq!(measured(text, MeasureMode::AtMost, 1000.0), (128.0, 18.0));
    // A word wider than the line keeps it whole; the engine then clamps an at-most width to its size.
    assert_eq!(
        measured("Supercalifragilistic", MeasureMode::AtMost, 50.0),
        (160.0, 18.0)
    );
    assert_eq!(
        measured("Supercalifragilistic go", MeasureMode::Exactly, 50.0),
        (50.0, 36.0)
    );
}

#[test]
fn min_content_is_the_widest_word_with_the_lines_that_width_needs() {
    // Widest word 7 letters = 56; "a b c" fit together within it.
    assert_eq!(
        measured("a b c display", MeasureMode::MinContent, 0.0),
        (56.0, 36.0)
    );
    assert_eq!(measured("one", MeasureMode::MinContent, 0.0), (24.0, 18.0));
}

#[test]
fn style_scales_spaces_and_sets_the_line_height() {
    let set = |style: TextStyle, text: &str| {
        let size = measure(font(), text, &style, request(MeasureMode::Undefined, 0.0)).unwrap();
        (size.width, size.height)
    };
    // Twice the font size: twice the advances and the normal line height.
    assert_eq!(
        set(
            TextStyle {
                font_size: 32.0,
                ..STYLE
            },
            "ab"
        ),
        (32.0, 36.0)
    );
    // Letter spacing after every character, spaces included.
    assert_eq!(
        set(
            TextStyle {
                letter_spacing: 1.0,
                ..STYLE
            },
            "ab c"
        ),
        (8.0 + 1.0 + 8.0 + 1.0 + 4.0 + 1.0 + 8.0 + 1.0, 18.0)
    );
    // A line height multiple of the font size instead of `normal`.
    assert_eq!(
        set(
            TextStyle {
                line_height: 1.5,
                ..STYLE
            },
            "ab"
        ),
        (16.0, 24.0)
    );
}

#[test]
fn invalid_fonts_styles_and_requests_are_refused() {
    let glyphs = [(97, 8.0), (98, 8.0)];
    for metrics in [
        FontMetrics {
            pixel_size: 0.0,
            ..METRICS
        },
        FontMetrics {
            pixel_size: f64::NAN,
            ..METRICS
        },
        FontMetrics {
            ascent: -1.0,
            ..METRICS
        },
        FontMetrics {
            descent: 1.0,
            ..METRICS
        },
        FontMetrics {
            line_gap: f64::INFINITY,
            ..METRICS
        },
        FontMetrics {
            missing_advance: -1.0,
            ..METRICS
        },
    ] {
        assert_eq!(
            Font::new(metrics, &glyphs).unwrap_err(),
            FontError::InvalidMetrics
        );
    }
    assert_eq!(
        Font::new(METRICS, &[(97, 8.0), (97, 8.0)]).unwrap_err(),
        FontError::UnsortedGlyphs(1)
    );
    assert_eq!(
        Font::new(METRICS, &[(98, 8.0), (97, 8.0)]).unwrap_err(),
        FontError::UnsortedGlyphs(1)
    );
    assert_eq!(
        Font::new(METRICS, &[(97, f64::NAN)]).unwrap_err(),
        FontError::InvalidGlyph(0)
    );
    assert_eq!(
        Font::new(METRICS, &[(97, -1.0)]).unwrap_err(),
        FontError::InvalidGlyph(0)
    );
    assert_eq!(
        Font::new(METRICS, &[(0xD800, 8.0)]).unwrap_err(),
        FontError::InvalidGlyph(0)
    );
    assert_eq!(
        Font::new(METRICS, &[(0x11_0000, 8.0)]).unwrap_err(),
        FontError::InvalidGlyph(0)
    );
    for style in [
        TextStyle {
            font_size: 0.0,
            ..STYLE
        },
        TextStyle {
            font_size: f64::INFINITY,
            ..STYLE
        },
        TextStyle {
            line_height: -1.0,
            ..STYLE
        },
        TextStyle {
            letter_spacing: -0.5,
            ..STYLE
        },
        TextStyle {
            letter_spacing: f64::NAN,
            ..STYLE
        },
    ] {
        let error =
            measure(font(), "ab", &style, request(MeasureMode::Undefined, 0.0)).unwrap_err();
        assert_eq!(error, TextError::InvalidStyle);
    }
    for size in [-1.0, f64::NAN, f64::INFINITY] {
        let error = measure(font(), "ab", &STYLE, request(MeasureMode::Exactly, size)).unwrap_err();
        assert_eq!(error, TextError::InvalidRequest);
    }
}

#[test]
fn seeded_texts_wrap_consistently_at_every_width() {
    let mut random = Seeded(0x7e47_0001);
    let alphabet: Vec<char> = "abcdefghijklmnopqrstuvwxyzé0123456789".chars().collect();
    for _ in 0..300 {
        let mut text = String::new();
        for _ in 0..random.next(1, 20) {
            for _ in 0..random.next(0, 3) {
                text.push([' ', '\t', '\n'][random.next(0, 3) as usize]);
            }
            for _ in 0..random.next(1, 12) {
                text.push(alphabet[random.next(0, alphabet.len() as u64) as usize]);
            }
        }
        let (one_line, one_line_height) = measured(&text, MeasureMode::Undefined, 0.0);
        let (widest_word, _) = measured(&text, MeasureMode::MinContent, 0.0);
        assert_eq!(one_line_height, 18.0);
        assert!(widest_word <= one_line);
        let mut previous_lines = usize::MAX;
        let mut width = widest_word;
        while width <= one_line + 20.0 {
            let (used, height) = measured(&text, MeasureMode::AtMost, width);
            let lines = (height / 18.0) as usize;
            assert!(
                used <= width + FIT_EPSILON,
                "{text:?} at {width}: a line of {used}"
            );
            assert!(
                lines <= previous_lines,
                "{text:?}: more lines at a wider {width}"
            );
            assert_eq!(measured(&text, MeasureMode::Exactly, width).1, height);
            previous_lines = lines;
            width += 3.0;
        }
        assert_eq!(
            measured(&text, MeasureMode::AtMost, one_line),
            (one_line, 18.0)
        );
    }
}

#[test]
fn measuring_allocates_nothing() {
    let text = "Hello world, the document asks its host to measure each leaf";
    let requests = [
        request(MeasureMode::Undefined, 0.0),
        request(MeasureMode::MinContent, 0.0),
        request(MeasureMode::Exactly, 120.0),
        request(MeasureMode::AtMost, 300.0),
    ];
    let font = font();
    let before = crate::test_alloc::allocations();
    let mut total = 0.0;
    for _ in 0..1000 {
        for request in requests {
            total += measure(font, text, &STYLE, request).unwrap().height;
        }
    }
    assert_eq!(crate::test_alloc::allocations() - before, 0);
    assert!(total > 0.0);
}

// ───────────────────────────── through the retained document ─────────────────────────────

const TEXTS: [&str; 6] = [
    "LilyFrame lays out text",
    "The document asks its host to measure each leaf and keeps the answers until the text changes",
    "Short",
    "Flexbox wraps these tags",
    "tag",
    "another, longer tag",
];

fn text_of(content: u64) -> &'static str {
    TEXTS[content as usize]
}

fn measure_content(content: u64, request: MeasureRequest) -> Size {
    measure(font(), text_of(content), &STYLE, request).unwrap()
}

struct Texts;

impl Measurer for Texts {
    fn measure(&mut self, _: NodeId, content: u64, request: MeasureRequest) -> Option<Size> {
        measure(font(), text_of(content), &STYLE, request).ok()
    }
}

#[test]
fn a_document_of_paragraphs_lays_out_like_the_stateless_engine_through_resizes() {
    let mut document = UiDocument::new().unwrap();
    // The verifier lays every commit out again with the same text measurement.
    document.verify_measurer = Some(measure_content);
    let column = crate::flex::Style {
        width: crate::flex::Length::Points(320.0),
        direction: crate::flex::FlexDirection::Column,
        row_gap: crate::flex::Length::Points(6.0),
        ..crate::flex::Style::DEFAULT
    };
    let tags = crate::flex::Style {
        wrap: crate::flex::FlexWrap::Wrap,
        column_gap: crate::flex::Length::Points(6.0),
        ..crate::flex::Style::DEFAULT
    };
    let leaf = |content: u64| Style {
        layout: crate::flex::Style::DEFAULT,
        rgba: 0,
        content: Some(content),
        ..Style::default()
    };
    let insert = |parent: Option<usize>, style: Style| Mutation::Insert {
        parent: parent.map(NodeRef::Inserted),
        before: None,
        style,
    };
    let block = |layout| Style {
        layout,
        rgba: 0,
        content: None,
        ..Style::default()
    };
    let operations = [
        insert(None, block(column)),
        insert(Some(0), leaf(0)),
        insert(Some(0), leaf(1)),
        insert(Some(0), leaf(2)),
        insert(Some(0), block(tags)),
        insert(Some(4), leaf(3)),
        insert(Some(4), leaf(4)),
        insert(Some(4), leaf(5)),
    ];
    let result = document
        .apply_batch_with(0, &operations, Some(&mut Texts))
        .unwrap();
    let root = result.inserted_ids[0].unwrap();
    let rects = document.snapshot().rects.to_vec();
    // The long paragraph wraps within the 320-point column: 11 words of up to 7 letters.
    assert_eq!(rects[2].width, 320.0);
    assert!(rects[2].height > 18.0);
    for width in [260.0, 200.0, 140.0, 320.0] {
        let patch = Mutation::Patch {
            target: NodeRef::Existing(root),
            fields: crate::retained::StylePatch {
                fields: crate::retained::fields::WIDTH,
                semantics: 0,
                style: block(crate::flex::Style {
                    width: crate::flex::Length::Points(width),
                    ..crate::flex::Style::DEFAULT
                }),
            },
        };
        document
            .apply_batch_with(document.document_revision(), &[patch], Some(&mut Texts))
            .unwrap();
    }
    // Back at 320, the same boxes as at first.
    assert_eq!(document.snapshot().rects, rects.as_slice());
}
