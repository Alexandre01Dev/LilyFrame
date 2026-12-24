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
    x_height: 0.0, cap_height: 0.0,
    pixel_size: 16.0,
    ascent: 12.0,
    descent: -4.0,
    line_gap: 2.0,
    missing_advance: 0.0,
};

const STYLE: TextStyle = TextStyle {
    orientation: crate::text::TextOrientation::Mixed,
    combine_upright: false,
    autospace: false,
    hollow: false,
    fit: crate::text::TextFit::NONE,
    hyphen: crate::text::Hyphen::DASH,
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
    align_last: crate::text::TextAlignLast::Auto,
    justify: crate::text::TextJustify::Auto,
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
        "Hello \t\n\r world",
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
        fn end_line(&mut self, _: f64, _: f64) {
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

/// A default-ignorable character takes no room, letter spacing included, though the font has a glyph for it: Edge 158
/// sets `&#x202E;xxxx` as wide as `xxxx` (WPT CSS2 `text-align-bidi-011`, where the advance the host gave the
/// override pushed a word to another line).
#[test]
fn a_default_ignorable_character_takes_no_room() {
    let glyphs = [
        (' ' as u32, 4.0),
        ('a' as u32, 8.0),
        ('b' as u32, 8.0),
        (0xAD, 5.0),
        (0x200D, 6.0),
        (0x202C, 7.0),
        (0x202E, 10.0),
        (0xFEFF, 3.0),
    ];
    let font = Font::new(METRICS, &glyphs).unwrap();
    let spaced = TextStyle { letter_spacing: 2.0, ..STYLE };
    for style in [STYLE, spaced] {
        let width = |text: &str| measure(&font, text, &style, request(MeasureMode::Undefined, 0.0)).unwrap().width;
        assert_eq!(width("\u{202E}ab a\u{AD}b\u{202C}"), width("ab ab"), "{style:?}");
        assert_eq!(width("a\u{200D}\u{FEFF}b"), width("ab"), "{style:?}");
    }
}

/// `overflow-wrap` and `word-break` (CSS Text 3 §5, document ABI 41), letters 8 wide: `break-word` breaks a word only
/// where it does not fit a line of its own ("abcdefghij" in 30: "abc", "def", "ghi", "j"; "ab" and "cd" keep their
/// line), min-content keeping it whole; `anywhere` breaks it the same and makes min-content its widest letter;
/// `break-all` breaks between any two letters to fill each line ("ab cdefgh" in 30: "ab c", "def", "gh").
#[test]
fn overflow_wrap_and_word_break_break_words() {
    let wrap = |overflow, word_break| TextStyle {
        wrap: TextWrap { overflow, word_break, ..TextWrap::NORMAL },
        ..STYLE
    };
    let measure_in = |style: &TextStyle, text: &str, mode: MeasureMode, size: f64| {
        let size = measure(font(), text, style, request(mode, size)).unwrap();
        (size.width, size.height)
    };
    let break_word = wrap(OverflowWrap::BreakWord, WordBreak::Normal);
    let anywhere = wrap(OverflowWrap::Anywhere, WordBreak::Normal);
    let break_all = wrap(OverflowWrap::Normal, WordBreak::BreakAll);
    let legacy = wrap(OverflowWrap::Normal, WordBreak::BreakWord);
    for style in [&break_word, &anywhere, &legacy] {
        assert_eq!(measure_in(style, "abcdefghij", MeasureMode::AtMost, 30.0), (24.0, 72.0), "{style:?}");
        assert_eq!(measure_in(style, "ab cd", MeasureMode::AtMost, 30.0), (16.0, 36.0), "{style:?}");
    }
    // Without it, the word overflows a line of its own.
    assert_eq!(measured("abcdefghij", MeasureMode::AtMost, 30.0), (80.0, 18.0));
    // Min-content: the word whole with break-word, its widest letter with anywhere (and word-break: break-word).
    assert_eq!(measure_in(&break_word, "abcdefghij", MeasureMode::MinContent, 0.0).0, 80.0);
    assert_eq!(measure_in(&anywhere, "abcdefghij", MeasureMode::MinContent, 0.0).0, 8.0);
    assert_eq!(measure_in(&legacy, "abcdefghij", MeasureMode::MinContent, 0.0).0, 8.0);
    // break-all fills each line, its min-content a letter.
    assert_eq!(measure_in(&break_all, "ab cdefgh", MeasureMode::AtMost, 30.0), (28.0, 54.0));
    assert_eq!(measure_in(&break_all, "abcdefghij", MeasureMode::MinContent, 0.0).0, 8.0);
    // Set: the broken word's glyphs start each line.
    struct Collect(Vec<(char, f64)>);
    impl LineSink for Collect {
        fn glyph(&mut self, character: char, x: f64) {
            self.0.push((character, x));
        }
        fn end_line(&mut self, _: f64, _: f64) {}
    }
    let mut collect = Collect(Vec::new());
    assert_eq!(set(font(), "abcdefg", &break_word, 30.0, &mut collect), 3);
    assert_eq!(xs(&collect.0), [0.0, 8.0, 16.0, 0.0, 8.0, 16.0, 0.0]);
}

/// A text leaf set alone (a field's placeholder or value) with right-to-left text is placed where the bidi algorithm
/// puts it: a Hebrew text reads right to left, its last letter leftmost, the space kept between its words; in a text
/// that starts with Latin only the Hebrew word is reversed; brackets around right-to-left text are mirrored. Letters
/// 8 wide, Hebrew ones 10, 11, 12 and 13, brackets 5, the space 4.
#[test]
fn a_lone_text_with_right_to_left_text_is_placed_in_visual_order() {
    let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0), ('(' as u32, 5.0), (')' as u32, 5.0)];
    glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
    glyphs.extend([(0x5D0, 10.0), (0x5D1, 11.0), (0x5D2, 12.0), (0x5D3, 13.0)]);
    glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
    let font = Font::new(METRICS, &glyphs).unwrap();
    struct Collect(Vec<(char, f64)>);
    impl LineSink for Collect {
        fn glyph(&mut self, character: char, x: f64) {
            self.0.push((character, x));
        }
        fn end_line(&mut self, _: f64, _: f64) {}
    }
    let placed = |text: &str| {
        let mut collect = Collect(Vec::new());
        assert_eq!(set(&font, text, &STYLE, 1000.0, &mut collect), 1);
        collect.0
    };
    let (alef, bet, gimel, dalet) = ('א', 'ב', 'ג', 'ד');
    // "אב גד": dalet, gimel, the space, bet, alef.
    assert_eq!(placed("אב גד"), [(dalet, 0.0), (gimel, 13.0), (bet, 29.0), (alef, 40.0)]);
    // "ab אב cd": the Latin words where they were, the Hebrew word reversed between them.
    assert_eq!(
        placed("ab אב cd"),
        [('a', 0.0), ('b', 8.0), (bet, 20.0), (alef, 31.0), ('c', 45.0), ('d', 53.0)]
    );
    // "א(ב)": a right-to-left line, its brackets mirrored: bet's closing bracket is drawn "(" on its left.
    assert_eq!(placed("א(ב)"), [('(', 0.0), (bet, 5.0), (')', 16.0), (alef, 21.0)]);
    // Left-to-right text is placed as before.
    assert_eq!(placed("ab cd"), [('a', 0.0), ('b', 8.0), ('c', 20.0), ('d', 28.0)]);
}

/// CJK text breaks between its letters as Edge 158 breaks it (`breaks_ideographic`): each case is what Edge sets in a
/// box three ideographs wide, ideographs, kana, Hangul and emoji 16 wide here, letters 8, ASCII quotes 4.
#[test]
fn cjk_text_breaks_between_its_letters_as_edge() {
    let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0), ('"' as u32, 4.0), ('\'' as u32, 4.0)];
    glyphs.extend(('A'..='Z').map(|letter| (letter as u32, 8.0)));
    glyphs.extend(('0'..='9').map(|digit| (digit as u32, 8.0)));
    glyphs.extend("漢字「」、。々あっアーＡＢＣＤＥＦ가나다라마바★🏠👍🏾🇯🇵%".chars().map(|c| (c as u32, 16.0)));
    glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
    glyphs.dedup_by_key(|&mut (codepoint, _)| codepoint);
    let font = Font::new(METRICS, &glyphs).unwrap();
    let lines_in = |style: &TextStyle, text: &str, limit: f64| {
        struct Lines(Vec<String>, String);
        impl LineSink for Lines {
            fn glyph(&mut self, character: char, _: f64) {
                self.1.push(character);
            }
            fn end_line(&mut self, _: f64, _: f64) {
                let line = std::mem::take(&mut self.1);
                self.0.push(line);
            }
        }
        let mut lines = Lines(Vec::new(), String::new());
        set(&font, text, style, limit, &mut lines);
        lines.0
    };
    let lines = |text: &str, limit: f64| lines_in(&STYLE, text, limit);
    // Kana, small kana and ー start lines (CSS `normal`); Hangul syllables and fullwidth letters break too.
    assert_eq!(lines("あああっあああっあああ", 48.0), ["あああ", "っああ", "あっあ", "ああ"]);
    assert_eq!(lines("ああアーあああ", 48.0), ["ああア", "ーああ", "あ"]);
    assert_eq!(lines("가나다라마바", 48.0), ["가나다", "라마바"]);
    assert_eq!(lines("ＡＢＣＤＥＦ", 48.0), ["ＡＢＣ", "ＤＥＦ"]);
    // Not before closing punctuation or an iteration mark, not after an opening bracket.
    assert_eq!(lines("漢「漢字」漢「漢字」漢「漢", 48.0), ["漢「漢", "字」漢", "「漢", "字」漢", "「漢"]);
    assert_eq!(lines("漢字、漢字。漢字", 48.0), ["漢字、", "漢字。", "漢字"]);
    assert_eq!(lines("漢々漢々漢々", 48.0), ["漢々", "漢々", "漢々"]);
    // Next to a Latin word, a number, an emoji; ASCII quotes hold to both sides.
    assert_eq!(lines("漢字ABC漢字ABC漢字", 52.0), ["漢字", "ABC漢", "字ABC", "漢字"]);
    assert_eq!(lines("漢100%漢100%漢", 52.0), ["漢", "100%", "漢", "100%", "漢"]);
    assert_eq!(lines("漢🏠漢🏠", 32.0), ["漢🏠", "漢🏠"]);
    assert_eq!(lines("漢\"漢字\"漢'漢字'漢", 60.0), ["漢\"漢", "字\"漢'漢", "字'漢"]);
    // A skin tone holds to its emoji, a flag's indicators to each other; word joiners and BMP symbols do not break.
    assert_eq!(lines("👍🏾👍🏾", 40.0), ["👍🏾", "👍🏾"]);
    assert_eq!(lines("漢🇯🇵漢", 32.0), ["漢", "🇯🇵", "漢"]);
    assert_eq!(lines("漢\u{2060}漢\u{2060}漢\u{2060}漢", 32.0).len(), 1);
    assert_eq!(lines("★★★★", 32.0), ["★★★★"]);
    // keep-all: no break between two letters; after punctuation still.
    let keep_all = TextStyle {
        wrap: TextWrap { overflow: OverflowWrap::Normal, word_break: WordBreak::KeepAll, ..TextWrap::NORMAL },
        ..STYLE
    };
    assert_eq!(lines_in(&keep_all, "漢字漢字漢字", 48.0), ["漢字漢字漢字"]);
    assert_eq!(lines_in(&keep_all, "漢字、漢字。漢字漢字", 48.0), ["漢字、", "漢字。", "漢字漢字"]);
    // Min-content: one ideograph.
    let min_content = measure(&font, "漢字漢字", &STYLE, request(MeasureMode::MinContent, 0.0)).unwrap().width;
    assert_eq!(min_content, 16.0);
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
                line_height: LineHeight::Number(1.5),
                ..STYLE
            },
            "ab"
        ),
        (16.0, 24.0)
    );
}

/// Chromium 152: a font's line spacing is its ascent, descent and gap, a negative gap too (macOS's Tamil Sangam MN: lines
/// of 101 px at 100 px, for letters of 111).
#[test]
fn a_negative_line_gap_brings_the_lines_closer() {
    let font = Font::new(FontMetrics { line_gap: -2.0, ..METRICS }, &[(97, 8.0)]).unwrap();
    let metrics = line_metrics(&font, &STYLE);
    assert_eq!(metrics.height, METRICS.ascent - METRICS.descent - 2.0);
    assert_eq!(metrics.baseline, METRICS.ascent - 1.0);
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
            line_gap: METRICS.descent - METRICS.ascent - 0.5,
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
            font_size: -1.0,
            ..STYLE
        },
        TextStyle {
            font_size: f64::INFINITY,
            ..STYLE
        },
        TextStyle {
            line_height: LineHeight::Number(-1.0),
            ..STYLE
        },
        TextStyle {
            line_height: LineHeight::Length(f64::NAN),
            ..STYLE
        },
        TextStyle {
            letter_spacing: f64::NEG_INFINITY,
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
    // A font size of 0 (CSS `font-size: 0`): no advance but the letter spacing, no line height.
    let zero = TextStyle {
        font_size: 0.0,
        ..STYLE
    };
    let size = measure(font(), "ab c", &zero, request(MeasureMode::Undefined, 0.0)).unwrap();
    assert_eq!((size.width, size.height), (0.0, 0.0));
    let spaced = TextStyle {
        letter_spacing: 1.0,
        ..zero
    };
    let size = measure(font(), "ab", &spaced, request(MeasureMode::Undefined, 0.0)).unwrap();
    assert_eq!((size.width, size.height), (2.0, 0.0));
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

/// Sets `text` within `limit`: its glyphs, and each line's start and width.
/// A set text's glyphs, and its lines' starts and widths.
type SetLines = (Vec<(char, f64)>, Vec<(f64, f64)>);

fn set_lines(text: &str, style: &TextStyle, limit: f64) -> SetLines {
    #[derive(Default)]
    struct Lines(Vec<(char, f64)>, Vec<(f64, f64)>);
    impl LineSink for Lines {
        fn glyph(&mut self, character: char, x: f64) {
            self.0.push((character, x));
        }
        fn end_line(&mut self, x: f64, width: f64) {
            self.1.push((x, width));
        }
    }
    let mut lines = Lines::default();
    let count = set(font(), text, style, limit, &mut lines);
    assert_eq!(count, lines.1.len());
    (lines.0, lines.1)
}

fn xs(glyphs: &[(char, f64)]) -> Vec<f64> {
    glyphs.iter().map(|&(_, x)| x).collect()
}

#[test]
fn nowrap_sets_one_line_whatever_the_width() {
    let nowrap = TextStyle {
        white_space: WhiteSpace::NoWrap,
        ..STYLE
    };
    let measured = |mode, size| {
        let size = measure(font(), "ab cd  ef", &nowrap, request(mode, size)).unwrap();
        (size.width, size.height)
    };
    // "ab cd ef": 16 + 4 + 16 + 4 + 16; its spaces still collapse.
    assert_eq!(measured(MeasureMode::Undefined, 0.0), (56.0, 18.0));
    assert_eq!(measured(MeasureMode::MinContent, 0.0), (56.0, 18.0));
    assert_eq!(measured(MeasureMode::AtMost, 20.0), (56.0, 18.0));
    assert_eq!(measured(MeasureMode::Exactly, 20.0), (20.0, 18.0));
    // Normal white space breaks at each space there.
    assert_eq!(
        measure(
            font(),
            "ab cd  ef",
            &STYLE,
            request(MeasureMode::AtMost, 20.0)
        )
        .unwrap(),
        Size {
            width: 16.0,
            height: 54.0
        }
    );
    // A zero-width space is no break either.
    let size = measure(
        font(),
        "ab\u{200B}cd",
        &nowrap,
        request(MeasureMode::MinContent, 0.0),
    )
    .unwrap();
    assert_eq!((size.width, size.height), (32.0, 18.0));
    let (glyphs, lines) = set_lines("ab cd  ef", &nowrap, 20.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 20.0, 28.0, 40.0, 48.0]);
    assert_eq!(lines, [(0.0, 56.0)]);
}

#[test]
fn lines_align_in_the_width_they_are_set_in() {
    let aligned = |align| TextStyle { align, ..STYLE };
    // At 40: "ab cd" (36), then "ef" (16).
    let text = "ab cd ef";
    let (glyphs, lines) = set_lines(text, &aligned(TextAlign::Start), 40.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 20.0, 28.0, 0.0, 8.0]);
    assert_eq!(lines, [(0.0, 36.0), (0.0, 16.0)]);
    let (glyphs, lines) = set_lines(text, &aligned(TextAlign::End), 40.0);
    assert_eq!(xs(&glyphs), [4.0, 12.0, 24.0, 32.0, 24.0, 32.0]);
    assert_eq!(lines, [(4.0, 36.0), (24.0, 16.0)]);
    let (glyphs, lines) = set_lines(text, &aligned(TextAlign::Center), 40.0);
    assert_eq!(xs(&glyphs), [2.0, 10.0, 22.0, 30.0, 12.0, 20.0]);
    assert_eq!(lines, [(2.0, 36.0), (12.0, 16.0)]);
    // Justified: the first line's one space takes the 4 left over and the line fills the width; the last line is at
    // the start.
    let (glyphs, lines) = set_lines(text, &aligned(TextAlign::Justify), 40.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 24.0, 32.0, 0.0, 8.0]);
    assert_eq!(lines, [(0.0, 40.0), (0.0, 16.0)]);
    // Two spaces share the room equally; a zero-width space is no justification opportunity.
    let (glyphs, lines) = set_lines("a b c\u{200B}d e", &aligned(TextAlign::Justify), 50.0);
    // "a b cd" is 8 + 4 + 8 + 4 + 16 = 40: 5 each to the two spaces.
    assert_eq!(xs(&glyphs), [0.0, 17.0, 34.0, 42.0, 0.0]);
    assert_eq!(lines, [(0.0, 50.0), (0.0, 8.0)]);
    let (_, lines) = set_lines("ab\u{200B}cd\u{200B}ef", &aligned(TextAlign::Justify), 40.0);
    assert_eq!(lines, [(0.0, 32.0), (0.0, 16.0)]);
    // A line wider than the width is at the start, however it is aligned.
    for align in [TextAlign::End, TextAlign::Center, TextAlign::Justify] {
        let (glyphs, lines) = set_lines("abcdefgh ij", &aligned(align), 40.0);
        assert_eq!(glyphs[0], ('a', 0.0));
        assert_eq!(lines[0], (0.0, 64.0));
    }
    // One centered nowrap line in a wider box.
    let centered = TextStyle {
        white_space: WhiteSpace::NoWrap,
        ..aligned(TextAlign::Center)
    };
    assert_eq!(set_lines("ab cd", &centered, 100.0).1, [(32.0, 36.0)]);
    // Alignment never changes a measurement.
    for mode in [
        MeasureMode::Undefined,
        MeasureMode::MinContent,
        MeasureMode::AtMost,
        MeasureMode::Exactly,
    ] {
        let size = |style: &TextStyle| measure(font(), text, style, request(mode, 40.0)).unwrap();
        assert_eq!(size(&aligned(TextAlign::Justify)), size(&STYLE));
    }
    assert!(STYLE.same_layout(&aligned(TextAlign::End)));
    assert!(!STYLE.same_layout(&centered));
}

#[test]
fn negative_letter_spacing_narrows_and_never_below_nothing() {
    let spaced = |letter_spacing| TextStyle {
        letter_spacing,
        ..STYLE
    };
    let measured = |style: &TextStyle, mode, size| {
        let size = measure(font(), "ab cd", style, request(mode, size)).unwrap();
        (size.width, size.height)
    };
    // -2 after every character: 6 + 6, the space 2, 6 + 6.
    assert!(spaced(-2.0).is_valid());
    assert_eq!(
        measured(&spaced(-2.0), MeasureMode::Undefined, 0.0),
        (26.0, 18.0)
    );
    assert_eq!(
        measured(&spaced(-2.0), MeasureMode::MinContent, 0.0),
        (12.0, 36.0)
    );
    let (glyphs, lines) = set_lines("ab cd", &spaced(-2.0), 100.0);
    assert_eq!(xs(&glyphs), [0.0, 6.0, 14.0, 20.0]);
    assert_eq!(lines, [(0.0, 26.0)]);
    // So negative that every word is narrower than nothing: no room at all, on one line.
    let crushed = spaced(-20.0);
    for mode in [
        MeasureMode::Undefined,
        MeasureMode::MinContent,
        MeasureMode::AtMost,
    ] {
        assert_eq!(measured(&crushed, mode, 10.0), (0.0, 18.0));
    }
    assert_eq!(set_lines("ab cd", &crushed, 0.0).1, [(0.0, 0.0)]);
}

#[test]
fn a_zero_line_height_is_not_normal() {
    let lines = |line_height| {
        let style = TextStyle {
            line_height,
            ..STYLE
        };
        let size = measure(font(), "ab cd", &style, request(MeasureMode::AtMost, 20.0)).unwrap();
        (size.height, line_metrics(font(), &style))
    };
    // Normal: 12 + 4 + 2.
    assert_eq!(
        lines(LineHeight::Normal),
        (
            36.0,
            LineMetrics {
                height: 18.0,
                baseline: 13.0
            }
        )
    );
    // No height: the 16 of content overflow it evenly, the baseline 8 above the line's middle.
    assert_eq!(
        lines(LineHeight::Number(0.0)),
        (
            0.0,
            LineMetrics {
                height: 0.0,
                baseline: 4.0
            }
        )
    );
    assert_eq!(lines(LineHeight::Number(1.5)).0, 48.0);
    // A length, whatever the font size.
    assert_eq!(
        lines(LineHeight::Length(30.0)),
        (
            60.0,
            LineMetrics {
                height: 30.0,
                baseline: 19.0
            }
        )
    );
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
                extras: 0,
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

#[test]
fn overflow_width_is_the_widest_line_past_the_width() {
    // "abcdefgh" (64) cannot break at 40: the text is 64 wide; at 100 it fits.
    assert_eq!(
        overflow_width(font(), "abcdefgh ij", &STYLE, 40.0),
        Some(64.0)
    );
    assert_eq!(overflow_width(font(), "abcdefgh ij", &STYLE, 100.0), None);
    // A nowrap line is its whole width.
    let nowrap = TextStyle {
        white_space: WhiteSpace::NoWrap,
        ..STYLE
    };
    assert_eq!(
        overflow_width(font(), "ab cd ef", &nowrap, 20.0),
        Some(56.0)
    );
    assert_eq!(overflow_width(font(), "   ", &STYLE, 0.0), None);
}

#[test]
fn lines_break_after_a_hyphen_or_a_slash_before_a_letter() {
    // The test font has no glyph for "-" or "/" (they take no room): "well-" is 32, "known" 40. Min-content is the
    // wider part, and at 50 they take two lines.
    assert_eq!(
        measured("well-known", MeasureMode::MinContent, 0.0),
        (40.0, 36.0)
    );
    assert_eq!(
        measured("well-known", MeasureMode::AtMost, 50.0),
        (40.0, 36.0)
    );
    assert_eq!(
        measured("well-known", MeasureMode::Undefined, 0.0),
        (72.0, 18.0)
    );
    // The hyphen stays at the end of its line, nothing is added.
    let (glyphs, lines) = set_lines("and-or", &STYLE, 30.0);
    assert_eq!(glyphs.iter().map(|&(c, _)| c).collect::<String>(), "and-or");
    assert_eq!(lines, [(0.0, 24.0), (0.0, 16.0)]);
    // As Edge 158 breaks each in a box 1 px wide (probed 2026-11-25): the lines it takes (18 px each).
    let lines_of = |text: &str| measured(text, MeasureMode::MinContent, 0.0).1 / 18.0;
    for (text, lines) in [
        // After a slash, only before a letter past ASCII (not Hebrew): a URL and "and/or" stay whole.
        ("and/or", 1.0),
        ("d/decade", 1.0),
        ("a://bc/de", 1.0),
        ("a/b/c", 1.0),
        ("a/1", 1.0),
        ("1/2", 1.0),
        // After a hyphen: before a letter, and before a digit after a letter or a digit (the hyphen takes no room in
        // the test font: one that starts the word shares its line with what follows; the rule itself is below).
        ("e-mail", 2.0),
        ("a-1", 2.0),
        ("1-2", 2.0),
        // At the width of its widest part: "11-" "22-" "33"; "2020-", then "11-25" which fits in it.
        ("11-22-33", 3.0),
        ("2020-11-25", 2.0),
        ("a-b-c", 3.0),
        ("-1", 1.0),
        ("-abc", 1.0),
        ("a-", 1.0),
        ("a--b", 2.0),
        // After a question mark, before a letter or a digit.
        ("a?b", 2.0),
        ("a?1", 2.0),
        ("9?9", 2.0),
        ("x?y=z", 2.0),
        ("a?)", 1.0),
        ("a?!b", 1.0),
        ("a?/b", 1.0),
        ("a?", 1.0),
    ] {
        assert_eq!(lines_of(text), lines, "{text}");
    }
    // Letters the test font has no glyph for, on the rule itself: before, the character, after, and whether Edge
    // breaks after the character.
    for (before, character, next, breaks) in [
        ('a', '/', '\u{e8}', true),
        ('1', '/', '\u{e9}', true),
        ('\u{6f22}', '/', '\u{5b57}', true),
        ('\u{e8}', '/', 'a', false),
        ('a', '/', '\u{5d1}', false),
        ('a', '-', '\u{e9}', true),
        ('\u{e9}', '-', 'a', true),
        ('a', '?', '\u{e9}', true),
    ] {
        let word = format!("{before}{character}");
        let found = super::breaks_after(Some(before), character, next)
            || super::breaks_touching(&word, &next.to_string(), character, next, TextWrap::NORMAL);
        assert_eq!(found, breaks, "{before}{character}{next}");
    }
    // At the start of a word: a question mark and a hyphen break before a letter ("?" then "a", "-" then "a" in
    // Edge), a slash does not.
    assert!(super::breaks_after(None, '?', 'a') && super::breaks_after(None, '-', 'a'));
    assert!(!super::breaks_after(None, '/', '\u{e8}'));
    // After a hyphen (57 strings probed 2026-11-26): Edge breaks before each of these, wherever the hyphen is...
    for next in "ab-([{'\"#<=+*@&_~%>|^`".chars() {
        assert!(super::breaks_after(Some('a'), '-', next), "a-{next}");
        assert!(super::breaks_after(None, '-', next), "-{next}");
    }
    // ...and before none of these, nor before a space or past the text's ASCII before what is no letter (a digit of
    // another script among them: U+0661, U+0967).
    for next in ".,:;!?)]}/$ \t\u{a0}\u{2014}\u{661}\u{967}".chars() {
        assert!(!super::breaks_after(Some('a'), '-', next), "a-{next}");
    }
    // Before a digit, only after a letter or a digit: "1--2" is "1-" "-2", "a--1" is "a-" "-1", "(-1" whole.
    assert!(super::breaks_after(Some('1'), '-', '2') && super::breaks_after(Some('z'), '-', '0'));
    for before in [None, Some('-'), Some('('), Some('='), Some('\u{e9}')] {
        assert!(!super::breaks_after(before, '-', '1'), "{before:?}-1");
    }
    // nowrap still sets one line.
    let nowrap = TextStyle {
        white_space: WhiteSpace::NoWrap,
        ..STYLE
    };
    let size = measure(
        font(),
        "well-known",
        &nowrap,
        request(MeasureMode::MinContent, 0.0),
    )
    .unwrap();
    assert_eq!((size.width, size.height), (72.0, 18.0));
}

fn styled(white_space: WhiteSpace) -> TextStyle {
    TextStyle {
        white_space,
        ..STYLE
    }
}

fn measured_in(text: &str, white_space: WhiteSpace, mode: MeasureMode, size: f64) -> (f64, f64) {
    let size = measure(font(), text, &styled(white_space), request(mode, size)).unwrap();
    (size.width, size.height)
}

/// `pre` keeps spaces (each a space's advance, trailing ones too) and breaks lines at newlines only; a newline at the
/// very end starts no line.
#[test]
fn pre_keeps_spaces_and_newlines_and_never_wraps() {
    let text = "ab  cd\n  ef \n";
    // "ab  cd": 16 + 8 + 16; "  ef ": 8 + 16 + 4.
    assert_eq!(
        measured_in(text, WhiteSpace::Pre, MeasureMode::Undefined, 0.0),
        (40.0, 36.0)
    );
    assert_eq!(
        measured_in(text, WhiteSpace::Pre, MeasureMode::AtMost, 20.0),
        (40.0, 36.0)
    );
    assert_eq!(
        measured_in(text, WhiteSpace::Pre, MeasureMode::MinContent, 0.0),
        (40.0, 36.0)
    );
    let (glyphs, lines) = set_lines(text, &styled(WhiteSpace::Pre), 20.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 24.0, 32.0, 8.0, 16.0]);
    assert_eq!(lines, [(0.0, 40.0), (0.0, 28.0)]);
    // A tab goes to the next stop, every eight spaces (32); \r\n and \r are newlines.
    assert_eq!(
        measured_in("a\tb", WhiteSpace::Pre, MeasureMode::Undefined, 0.0),
        (40.0, 18.0)
    );
    assert_eq!(
        measured_in("ab\r\ncd\re", WhiteSpace::Pre, MeasureMode::Undefined, 0.0),
        (16.0, 54.0)
    );
}

/// `pre-wrap` wraps after spaces, and the spaces at a line's end hang, but those before a forced break or the text's
/// end count where they fit (CSS Text 3 §4.1.3; Chromium 152, WPT css-text `white-space-intrinsic-size-004`: a float of
/// "X" and two spaces is three advances wide); an empty line between two newlines is a line of its own.
#[test]
fn pre_wrap_wraps_lets_trailing_spaces_hang_and_keeps_empty_lines() {
    let text = "ab  cd  \n\nef";
    // One line each: "ab  cd  " (48), an empty line, "ef".
    assert_eq!(
        measured_in(text, WhiteSpace::PreWrap, MeasureMode::Undefined, 0.0),
        (48.0, 54.0)
    );
    // At 30, "cd  " wraps: four lines; the spaces "ab" wraps after hang.
    assert_eq!(
        measured_in(text, WhiteSpace::PreWrap, MeasureMode::AtMost, 30.0),
        (24.0, 72.0)
    );
    let (glyphs, lines) = set_lines(text, &styled(WhiteSpace::PreWrap), 30.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 0.0, 8.0, 0.0, 8.0]);
    assert_eq!(lines, [(0.0, 16.0), (0.0, 24.0), (0.0, 0.0), (0.0, 16.0)]);
    // Kept spaces at a paragraph's start indent it.
    let (glyphs, _) = set_lines("  ab", &styled(WhiteSpace::PreWrap), 100.0);
    assert_eq!(xs(&glyphs), [8.0, 16.0]);
    // A justified paragraph's last line, before its newline, is not justified.
    let justified = TextStyle {
        align: TextAlign::Justify,
        align_last: Default::default(),
        justify: Default::default(),
        ..styled(WhiteSpace::PreWrap)
    };
    let (_, lines) = set_lines("ab cd ef\ngh", &justified, 40.0);
    assert_eq!(lines, [(0.0, 40.0), (0.0, 16.0), (0.0, 16.0)]);
}

/// `pre-line` collapses spaces as `normal` but keeps newlines; `break-spaces` keeps spaces, the trailing ones
/// taking room.
#[test]
fn pre_line_collapses_spaces_and_break_spaces_counts_them() {
    let text = "  ab   cd  \n  ef";
    assert_eq!(
        measured_in(text, WhiteSpace::PreLine, MeasureMode::Undefined, 0.0),
        (36.0, 36.0)
    );
    let (glyphs, lines) = set_lines(text, &styled(WhiteSpace::PreLine), 100.0);
    assert_eq!(xs(&glyphs), [0.0, 8.0, 20.0, 28.0, 0.0, 8.0]);
    assert_eq!(lines, [(0.0, 36.0), (0.0, 16.0)]);
    // Collapsed white space after the last newline makes no line in pre-line.
    assert_eq!(
        measured_in("ab\n   ", WhiteSpace::PreLine, MeasureMode::Undefined, 0.0),
        (16.0, 18.0)
    );
    assert_eq!(
        measured_in("ab  ", WhiteSpace::BreakSpaces, MeasureMode::Undefined, 0.0),
        (24.0, 18.0)
    );
    assert_eq!(
        measured_in("ab  ", WhiteSpace::PreWrap, MeasureMode::Undefined, 0.0),
        (24.0, 18.0)
    );
    // A line of kept spaces only is a line (its spaces taking room in pre).
    assert_eq!(
        measured_in("ab\n   ", WhiteSpace::Pre, MeasureMode::Undefined, 0.0),
        (16.0, 36.0)
    );
    assert_eq!(
        measured_in("   ", WhiteSpace::Pre, MeasureMode::Undefined, 0.0),
        (12.0, 18.0)
    );
}

/// In the modes that keep newlines, an empty text is one empty line (an empty text field still has a line); a lone
/// newline is one line, two are two; in `normal` an empty text has none.
#[test]
fn an_empty_text_kept_as_pre_has_one_line() {
    for white_space in [
        WhiteSpace::Pre,
        WhiteSpace::PreWrap,
        WhiteSpace::PreLine,
        WhiteSpace::BreakSpaces,
    ] {
        assert_eq!(
            measured_in("", white_space, MeasureMode::Undefined, 0.0),
            (0.0, 18.0),
            "{white_space:?}"
        );
        assert_eq!(
            measured_in("\n", white_space, MeasureMode::Undefined, 0.0),
            (0.0, 18.0),
            "{white_space:?}"
        );
        assert_eq!(
            measured_in("a\n", white_space, MeasureMode::Undefined, 0.0),
            (8.0, 18.0),
            "{white_space:?}"
        );
        assert_eq!(
            measured_in("a\n\n", white_space, MeasureMode::Undefined, 0.0),
            (8.0, 36.0),
            "{white_space:?}"
        );
        assert_eq!(first_baseline(font(), "", &styled(white_space)), Some(13.0));
    }
    assert_eq!(
        measured_in("", WhiteSpace::Normal, MeasureMode::Undefined, 0.0),
        (0.0, 0.0)
    );
    assert_eq!(first_baseline(font(), "", &STYLE), None);
    // An empty line is set as a line (one TEXT command, no glyph), centered where it is.
    let centered = TextStyle {
        align: TextAlign::Center,
        align_last: Default::default(),
        justify: Default::default(),
        ..styled(WhiteSpace::PreWrap)
    };
    let (glyphs, lines) = set_lines("", &centered, 40.0);
    assert!(glyphs.is_empty());
    assert_eq!(lines, [(20.0, 0.0)]);
}

/// The half-leading above the content area is floored to a whole pixel, the rest below, as Chromium's LayoutNG does: a
/// 17 px line of 16 px text has its baseline 12 down (not 12.5), a 15 px one 11 down (half of -1, floored, above).
#[test]
fn the_half_leading_above_is_floored_to_a_whole_pixel() {
    let at = |height: f64| {
        let style = TextStyle {
            line_height: LineHeight::Length(height),
            ..STYLE
        };
        line_metrics(font(), &style)
    };
    assert_eq!(
        at(18.0),
        LineMetrics {
            height: 18.0,
            baseline: 13.0
        }
    );
    assert_eq!(
        at(17.0),
        LineMetrics {
            height: 17.0,
            baseline: 12.0
        }
    );
    assert_eq!(
        at(15.0),
        LineMetrics {
            height: 15.0,
            baseline: 11.0
        }
    );
    assert_eq!(
        first_baseline(
            font(),
            "ab",
            &TextStyle {
                line_height: LineHeight::Length(17.0),
                ..STYLE
            }
        ),
        Some(12.0)
    );
}

/// The test font with kerning pairs (at 16 px): A V -2, T o -1.5, a space -0.25, space A -0.5, - V -1.
fn kerned_font() -> &'static Font {
    static FONT: OnceLock<Font> = OnceLock::new();
    FONT.get_or_init(|| {
        let mut glyphs: Vec<(u32, f64)> = vec![(' ' as u32, 4.0)];
        glyphs.extend(('0'..='9').map(|digit| (digit as u32, 7.0)));
        glyphs.extend(('A'..='Z').map(|letter| (letter as u32, 8.0)));
        glyphs.extend(('a'..='z').map(|letter| (letter as u32, 8.0)));
        glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
        let pairs = [
            (' ' as u32, 'A' as u32, -0.5),
            ('-' as u32, 'V' as u32, -1.0),
            ('A' as u32, 'V' as u32, -2.0),
            ('T' as u32, 'o' as u32, -1.5),
            ('a' as u32, ' ' as u32, -0.25),
        ];
        Font::kerned(METRICS, &glyphs, &pairs).unwrap()
    })
}

fn kerned_width(text: &str, font_size: f64) -> f64 {
    let style = TextStyle { font_size, ..STYLE };
    measure(
        kerned_font(),
        text,
        &style,
        request(MeasureMode::Undefined, 0.0),
    )
    .unwrap()
    .width
}

/// Kerning pairs adjust the advance between two characters of a word, across a collapsed space and across a break
/// after a hyphen, scaled with the font size; glyphs are placed with them; a font without them is unchanged.
#[test]
fn kerning_pairs_adjust_advances_between_characters() {
    assert_eq!(kerned_width("AV", 16.0), 14.0);
    assert_eq!(kerned_width("To", 16.0), 14.5);
    assert_eq!(kerned_width("VA", 16.0), 16.0);
    // Twice the size, twice the adjustment.
    assert_eq!(kerned_width("AV", 32.0), 28.0);
    // "a A": a, its pair with the space, the space, the space's pair with A, A.
    assert_eq!(kerned_width("a A", 16.0), 8.0 - 0.25 + 4.0 - 0.5 + 8.0);
    // "a-Vb" breaks after the hyphen (no glyph here), its pair with V kept.
    assert_eq!(kerned_width("a-Vb", 16.0), 8.0 + 0.0 - 1.0 + 8.0 + 8.0);
    let mut glyphs = Vec::new();
    struct Glyphs<'a>(&'a mut Vec<(char, f64)>);
    impl LineSink for Glyphs<'_> {
        fn glyph(&mut self, character: char, x: f64) {
            self.0.push((character, x));
        }
        fn end_line(&mut self, _x: f64, _width: f64) {}
    }
    set(
        kerned_font(),
        "AVa A",
        &STYLE,
        1000.0,
        &mut Glyphs(&mut glyphs),
    );
    assert_eq!(glyphs, [('A', 0.0), ('V', 6.0), ('a', 14.0), ('A', 25.5)]);
    // `font-kerning: none` sets the text without them, measured and placed.
    let unkerned = TextStyle {
        kerning: crate::text::FontKerning::None,
        wrap: crate::text::TextWrap::NORMAL,
        bidi: crate::text::UnicodeBidi::Normal,
        ..STYLE
    };
    let width = |text: &str| {
        measure(
            kerned_font(),
            text,
            &unkerned,
            request(MeasureMode::Undefined, 0.0),
        )
        .unwrap()
        .width
    };
    assert_eq!(
        (width("AV"), width("a A"), width("a-Vb")),
        (16.0, 20.0, 24.0)
    );
    glyphs.clear();
    set(
        kerned_font(),
        "AVa A",
        &unkerned,
        1000.0,
        &mut Glyphs(&mut glyphs),
    );
    assert_eq!(glyphs, [('A', 0.0), ('V', 8.0), ('a', 16.0), ('A', 28.0)]);
    // Without pairs, nothing changes.
    assert_eq!(measured("AV", MeasureMode::Undefined, 0.0), (16.0, 18.0));
    assert_eq!(font().kern('A', 'V'), 0.0);
    assert_eq!(kerned_font().kern('A', 'V'), -2.0);
    // Which characters a pair may start with: A and the space do, B does not, nothing in a font without pairs; past
    // ASCII it is not known.
    let starts = |font: &Font, left| font.kerns_after(left);
    assert_eq!(
        [
            starts(kerned_font(), 'A'),
            starts(kerned_font(), ' '),
            starts(kerned_font(), 'B'),
            starts(kerned_font(), 'é'),
            starts(font(), 'A'),
        ],
        [true, true, false, true, false]
    );
}

/// Kerning pairs are refused unless strictly increasing (by left, then right), with valid codepoints and finite
/// adjustments.
#[test]
fn kerning_pairs_are_validated() {
    let glyphs = [(' ' as u32, 4.0)];
    let kerned = |pairs: &[(u32, u32, f64)]| Font::kerned(METRICS, &glyphs, pairs).err();
    assert_eq!(
        kerned(&[(65, 86, -1.0), (65, 87, -1.0), (84, 111, 2.0)]),
        None
    );
    assert_eq!(
        kerned(&[(65, 87, -1.0), (65, 86, -1.0)]),
        Some(FontError::UnsortedKerning(1))
    );
    assert_eq!(
        kerned(&[(65, 86, -1.0), (65, 86, -2.0)]),
        Some(FontError::UnsortedKerning(1))
    );
    assert_eq!(
        kerned(&[(0xD800, 86, -1.0)]),
        Some(FontError::InvalidKerning(0))
    );
    assert_eq!(
        kerned(&[(65, 86, f64::NAN)]),
        Some(FontError::InvalidKerning(0))
    );
}

/// Glyph advances are truncated to 1/65536 px as Chromium's shaper keeps them, then the text's width rounded up to
/// 1/64 px (Edge 158): "abcde" in Times New Roman at 25.6 px (909, 1024, 909, 1024 and 909 units of 2048) is 3820
/// 64ths wide, "iiii" in Arial at 17.6 px (455 units each) 1001, where the exact advances make 3821 and 1002.
#[test]
fn advances_are_truncated_to_a_65536th_as_chromium_shapes_them() {
    let width = |units: &[(char, f64)], text: &str, size: f32| {
        let size = f64::from(size);
        let mut glyphs: Vec<(u32, f64)> =
            units.iter().map(|&(character, units)| (character as u32, units * size / 2048.0)).collect();
        glyphs.sort_unstable_by_key(|&(codepoint, _)| codepoint);
        let font = Font::new(FontMetrics { pixel_size: size, ..METRICS }, &glyphs).unwrap();
        let style = TextStyle { font_size: size, ..STYLE };
        let size = measure(&font, text, &style, request(MeasureMode::Undefined, 0.0)).unwrap();
        (size.width * 64.0).round() as i64
    };
    let times = [('a', 909.0), ('b', 1024.0), ('c', 909.0), ('d', 1024.0), ('e', 909.0)];
    assert_eq!(width(&times, "abcde", 25.6), 3820);
    assert_eq!(width(&[('i', 455.0)], "iiii", 17.6), 1001);
}

/// A text set alone: `text-align-last` places each paragraph's last line, the one before a kept newline too.
#[test]
fn a_paragraph_s_last_line_goes_where_text_align_last_says() {
    let style = |align, align_last| TextStyle {
        align,
        align_last,
        ..styled(WhiteSpace::PreWrap)
    };
    // At 40: "ab cd" (36) fills the width; "ef" (16) ends the first paragraph, "gh" (16) is the second.
    let (_, lines) = set_lines("ab cd ef\ngh", &style(TextAlign::Justify, TextAlignLast::Center), 40.0);
    assert_eq!(lines, [(0.0, 40.0), (12.0, 16.0), (12.0, 16.0)]);
    let (_, lines) = set_lines("ab cd ef\ngh", &style(TextAlign::Start, TextAlignLast::End), 40.0);
    assert_eq!(lines, [(0.0, 36.0), (24.0, 16.0), (24.0, 16.0)]);
    // `justify`: the last line fills the width at its spaces.
    let (glyphs, lines) = set_lines("ab cd", &style(TextAlign::Start, TextAlignLast::Justify), 40.0);
    assert_eq!((xs(&glyphs), lines), (vec![0.0, 8.0, 24.0, 32.0], vec![(0.0, 40.0)]));
    // The alignments are paint's alone: two styles that differ only there measure the same.
    assert!(style(TextAlign::Start, TextAlignLast::Auto).same_layout(&style(TextAlign::End, TextAlignLast::Center)));
}

/// Collapsible spaces a zero-width space parts do not collapse with each other (CSS Text 3 §4.1.1: only a space right
/// after another one collapses; Edge 158, WPT CSS2 `white-space-normal-006`).
#[test]
fn spaces_parted_by_zero_width_spaces_do_not_collapse() {
    // "a" (8), three spaces (12), "b" (8); two spaces in a row are still one.
    assert_eq!(measured("a\u{200B} \u{200B} \u{200B} \u{200B}b", MeasureMode::Undefined, 0.0), (28.0, 18.0));
    assert_eq!(measured("a  \u{200B}  b", MeasureMode::Undefined, 0.0), (24.0, 18.0));
    assert_eq!(measured("a \u{200B}b", MeasureMode::Undefined, 0.0), (20.0, 18.0));
    let mut words = run_words(font(), &STYLE, "\u{200B}a \u{200B} ");
    let word = words.next().unwrap();
    assert!(words.broke() && !word.spaced);
    assert!(words.next().is_none());
    assert_eq!(words.trailing_collapsed(), 8.0);
    assert!(words.broke());
}

/// On a Retina screen the half-leading is floored to a pixel of that screen, half a CSS pixel. Measured in Chromium 158
/// on macOS on 2026-12-21, 20 px Arial (an ascent of 18 and a descent of 4 at both scales), the baseline from the
/// line's top at a device pixel ratio of 1, then of 2.
#[test]
fn the_half_leading_is_floored_to_the_screens_pixels() {
    for (line_height, one, two) in [(20.0, 17.0, 17.0), (21.0, 17.0, 17.5), (23.0, 18.0, 18.5), (24.0, 19.0, 19.0), (25.0, 19.0, 19.5), (31.0, 22.0, 22.5)] {
        assert_eq!(18.0 + half_leading(line_height - 22.0, 1.0), one, "{line_height} at 1");
        assert_eq!(18.0 + half_leading(line_height - 22.0, 2.0), two, "{line_height} at 2");
    }
}

/// The lines and widest line of `text` set in `width` with `wrap`.
fn wrapped(text: &str, wrap: TextWrap, white_space: WhiteSpace, width: f64) -> (f64, f64) {
    let style = TextStyle { wrap, white_space, ..STYLE };
    let size = measure(font(), text, &style, request(MeasureMode::AtMost, width)).unwrap();
    (size.width, size.height / 18.0)
}

/// UAX #14 past ASCII as ICU's rules have it (Chromium 152): after a soft hyphen, an en dash or an ellipsis, on both
/// sides of an em dash; not before closing punctuation nor next to a no-break space.
#[test]
fn a_line_breaks_at_dashes_and_soft_hyphens_past_ascii() {
    let lines = |text: &str| wrapped(text, TextWrap::NORMAL, WhiteSpace::Normal, 1.0).1;
    assert_eq!(lines("ab\u{AD}cd"), 2.0);
    assert_eq!(lines("10\u{2013}20"), 2.0);
    assert_eq!(lines("wait\u{2026}what"), 2.0);
    assert_eq!(lines("ab\u{2014}cd"), 3.0);
    assert_eq!(lines("ab\u{2014}, cd"), 3.0);
    // (A no-break space is no closing punctuation: a dash breaks before it.)
    assert_eq!(lines("ab\u{2013}\u{A0}cd"), 2.0);
    // A line wide enough keeps the word whole, its soft hyphen taking no room.
    assert_eq!(wrapped("ab\u{AD}cd", TextWrap::NORMAL, WhiteSpace::Normal, 100.0), (32.0, 1.0));
}

/// `line-break: anywhere` breaks between any two characters, spaces and punctuation included (CSS Text 3 §5.3).
#[test]
fn line_break_anywhere_breaks_between_any_characters() {
    let anywhere = TextWrap { line_break: LineBreak::Anywhere, ..TextWrap::NORMAL };
    assert_eq!(wrapped("abcdef", anywhere, WhiteSpace::Normal, 16.0), (16.0, 3.0));
    assert_eq!(wrapped("abcdef", TextWrap::NORMAL, WhiteSpace::Normal, 16.0).1, 1.0);
}

/// A kept tab goes to the next tab stop, at least half a space on (CSS Text 3 §4.2, `tab-size`).
#[test]
fn kept_tabs_go_to_the_next_tab_stop() {
    let width = |text: &str, tab: TabSize| wrapped(text, TextWrap { tab, ..TextWrap::NORMAL }, WhiteSpace::Pre, 1000.0).0;
    // Stops every eight spaces of 4.
    assert_eq!(width("a\tb", TabSize::default()), 32.0 + 8.0);
    assert_eq!(width("abcde\tb", TabSize::default()), 64.0 + 8.0);
    assert_eq!(width("a\tb", TabSize::Spaces(4.0)), 16.0 + 8.0);
    assert_eq!(width("a\t\tb", TabSize::Pixels(50.0)), 100.0 + 8.0);
    assert_eq!(width("a\tb", TabSize::Spaces(2.5)), 10.0 + 8.0);
}

/// Where lines may break around the white space `white-space: break-spaces` keeps, and after the ogham space mark, as
/// Chromium 152 breaks a box of two letters (`trailing-other-space-separators-break-spaces-*`, `trailing-ogham-*`).
#[test]
fn a_line_breaks_after_each_space_kept_and_after_a_row_of_separators() {
    let pieces = |white_space: WhiteSpace, text: &'static str| -> Vec<&'static str> {
        let style = Box::leak(Box::new(styled(white_space)));
        run_words(font(), style, text).map(|word| word.text).collect()
    };
    for (text, expected) in [
        ("xx  xx", vec!["xx ", " ", "xx"]),
        ("xx\u{2000}xx", vec!["xx\u{2000}", "xx"]),
        ("xx\u{2000}\u{2009}xx", vec!["xx\u{2000}\u{2009}", "xx"]),
        ("xx\u{3000}\u{3000}xx", vec!["xx\u{3000}", "\u{3000}", "xx"]),
        ("xx \u{2000}xx", vec!["xx ", "\u{2000}", "xx"]),
        ("xx\u{2000} xx", vec!["xx\u{2000} ", "xx"]),
        ("x\u{1680}\u{1680}x", vec!["x\u{1680}\u{1680}", "x"]),
    ] {
        assert_eq!(pieces(WhiteSpace::BreakSpaces, text), expected, "{text:?}");
    }
    assert_eq!(pieces(WhiteSpace::Normal, "x\u{1680}\u{1680}x"), ["x\u{1680}\u{1680}", "x"]);
    // Between two texts, as inside one.
    let wrap = STYLE.wrap;
    assert!(breaks_across((None, "\u{2000}"), "x", wrap, true) && breaks_across((None, " "), " ", wrap, true));
    assert!(!breaks_across((None, "x"), "\u{2000}", wrap, true) && !breaks_across((None, "\u{2000}"), "\u{2000}", wrap, true));
    assert!(!breaks_across((None, "x"), "x", wrap, true) && breaks_across((None, "\u{1680}"), "x", wrap, false));
}

/// A font's traits change none of its lines (its marks are annotations, `inline.rs`); those out of range are refused.
#[test]
fn a_font_with_traits_sets_the_same_lines() {
    let with = |over: f64, under: f64, em_ascent: f64| font().clone().with(FontTraits { over, under, em_ascent, split_kerning: false, upright: 0.0 });
    let marked = with(9.0, 5.0, 11.0).unwrap();
    assert_eq!(line_metrics(&marked, &STYLE), line_metrics(font(), &STYLE));
    assert_eq!(content_area(&marked, &STYLE), content_area(font(), &STYLE));
    let two = |font: &Font| measure(font, "ab cd", &STYLE, request(MeasureMode::AtMost, 20.0)).unwrap();
    assert_eq!(two(&marked), two(font()));
    let scaled = scaled_traits(&marked, &TextStyle { font_size: 32.0, ..STYLE });
    assert_eq!((scaled.over, scaled.under, scaled.em_ascent), (18.0, 10.0, 22.0));
    // (All of the em may be over the baseline, no more.)
    assert!(with(0.0, 0.0, 16.0).is_ok() && with(0.0, 0.0, 16.5).is_err());
    for wrong in [-1.0, f64::NAN, f64::INFINITY, 1e9] {
        for refused in [with(wrong, 0.0, 0.0), with(0.0, wrong, 0.0), with(0.0, 0.0, wrong)] {
            assert_eq!(refused.err(), Some(FontError::InvalidTraits), "{wrong}");
        }
    }
}

/// A zero width joiner, and the dashes a loose line starts with (Chromium 152 and Edge 159, the lines of boxes as narrow as may be).
#[test]
fn lines_break_at_joiners_and_dashes_as_chromium() {
    let breaks = |text: &str, wrap: TextWrap| -> Vec<usize> {
        let places = text.char_indices().skip(1).map(|(at, _)| at);
        let letters = |at: usize| text[..at].chars().count();
        places.filter(|&at| breaks_across((None, &text[..at]), &text[at..], wrap, false)).map(letters).collect()
    };
    let anywhere = TextWrap { line_break: LineBreak::Anywhere, ..TextWrap::NORMAL };
    // Before the letter after a joiner, not before the joiner: four lines for `aa`, one or two joiners, `aa`.
    assert_eq!(breaks("aa\u{200D}aa", anywhere), [1, 3, 4]);
    assert_eq!(breaks("aa\u{200D}\u{200D}aa", anywhere), [1, 4, 5]);
    assert_eq!((breaks("a\u{200D}", anywhere), breaks("\u{200D}aa", anywhere)), (vec![], vec![1, 2]));
    // Emoji, and a consonant with its virama, are joined.
    assert_eq!(breaks("a👨\u{200D}👩a", anywhere), [1, 4]);
    assert_eq!(breaks("a❤\u{FE0F}\u{200D}🔥a", anywhere), [1, 5]);
    assert_eq!(breaks("aक\u{94D}\u{200D}षa", anywhere), [1, 5]);
    let wrap = |line_break: LineBreak, word_break: WordBreak| TextWrap { line_break, word_break, ..TextWrap::NORMAL };
    use LineBreak::{Auto, Loose, LooseCjk};
    use WordBreak::{BreakAll, Normal};
    for (text, line_break, word_break, places) in [
        // Before the dash, which the word after it holds to; an ideograph does not.
        ("aa–a", Loose, BreakAll, vec![1, 2]),
        ("aa–a", LooseCjk, BreakAll, vec![1, 2]),
        ("ああ‐ああ", Loose, BreakAll, vec![1, 2, 3, 4]),
        ("ああ–ああ", Loose, BreakAll, vec![1, 2, 3, 4]),
        ("ああ‐ああ", LooseCjk, BreakAll, vec![1, 2, 3, 4]),
        ("ああ‐ああ", LooseCjk, Normal, vec![1, 2, 3, 4]),
        ("ああ‐a", LooseCjk, Normal, vec![1, 2]),
        // Not without both, in no CJK language; nor after Hangul.
        ("ああ‐ああ", Loose, Normal, vec![1, 3, 4]),
        ("ああ–ああ", Loose, Normal, vec![1, 3, 4]),
        ("aa–a", Auto, BreakAll, vec![1, 3]),
        ("ああ‐ああ", Auto, BreakAll, vec![1, 3, 4]),
        ("가‐a", Loose, BreakAll, vec![2]),
        // A hyphen-minus that a line starts with holds to a letter past ASCII.
        ("a-é", Auto, BreakAll, vec![1]),
    ] {
        assert_eq!(breaks(text, wrap(line_break, word_break)), places, "{text} {line_break:?} {word_break:?}");
    }
}
