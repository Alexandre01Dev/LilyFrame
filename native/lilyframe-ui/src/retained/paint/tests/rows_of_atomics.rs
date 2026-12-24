//! Where a line may break around what is no text: images and inline blocks in a row, the empty inline boxes among them, in
//! boxes that wrap their lines and in boxes that do not. Each row is as Chromium 152 breaks it, on the page of the same name.

use super::*;
use crate::flex::Position;
use crate::retained::Strut;
use crate::text::WhiteSpace;

/// One row, 120 wide: `i` is an inline block of 50 by 20, a letter is one of its text's (8 wide), `(` and `)` are around a box
/// of `white-space: nowrap`, `[` and `]` of `normal`, `<` and `>` of the same as around it, `^` is an absolute box; `u` is an
/// empty box with a padding of 30. Gives the line that each of these is on (not the texts), the first being 1, and in its own
/// order; a box is on the line of its left top corner.
fn lines(row: &str, nowrap: bool) -> String {
    let (mut document, font) = document();
    let set = |white_space| TextStyle { white_space, ..SET };
    let strut = |white_space| Some(Strut { font, style: set(white_space) });
    let around = |wraps: bool| if wraps { WhiteSpace::Normal } else { WhiteSpace::NoWrap };
    let mut root = sized(120.0, 0.0);
    root.layout.display = Display::Block;
    root.layout.height = Length::Auto;
    root.strut = strut(around(!nowrap));
    let (mut operations, mut text) = (vec![insert(None, root)], String::new());
    let mut open = vec![(0usize, !nowrap)];
    let mut letters = String::new();
    for c in row.chars().chain(['.']) {
        let &(parent, wraps) = open.last().unwrap();
        if matches!(c, 'a' | 'b' | ' ') {
            letters.push(c);
            continue;
        }
        if !letters.is_empty() {
            let mut leaf = inline_level(text_leaf(Style::default(), font, &mut text, &std::mem::take(&mut letters)));
            leaf.text.as_mut().unwrap().style.white_space = around(wraps);
            operations.push(insert(Some(parent), leaf));
        }
        let mut style = Style::default();
        match c {
            'i' => {
                style = static_block(50.0, 20.0);
                (style.layout.display, style.layout.inline) = (Display::FlowRoot, true);
            }
            '^' => {
                style = inline_level(static_block(0.0, 0.0));
                style.layout.position = Position::Absolute;
            }
            '(' | '[' | '<' | 'u' => {
                let wraps = c == '[' || c != '(' && wraps;
                style = inline_level(style);
                style.strut = strut(around(wraps));
                if c == 'u' {
                    style.layout.padding.left = Length::Points(30.0);
                } else {
                    open.push((operations.len(), wraps));
                }
            }
            ')' | ']' | '>' => {
                open.pop();
                continue;
            }
            _ => break,
        }
        operations.push(insert(Some(parent), style));
    }
    let shown: Vec<_> = operations.iter().map(|operation| !matches!(operation, Mutation::Insert { style, .. } if style.text.is_some())).collect();
    let ids = apply(&mut document, &operations, &text);
    let rects = rects_of(&document, &ids);
    rects.iter().zip(shown).skip(1).filter(|(_, shown)| *shown).map(|(rect, _)| if rect.1 < 18.0 { '1' } else if rect.1 < 40.0 { '2' } else { '3' }).collect()
}

fn check(rows: &[(&str, &str)], nowrap: bool) {
    let wrong: Vec<_> = rows.iter().map(|&(row, chromium)| (row, chromium, lines(row, nowrap))).filter(|(_, chromium, ours)| ours != chromium).collect();
    assert!(wrong.is_empty(), "row, Chromium's lines, ours: {wrong:#?}");
}

#[test]
fn a_box_that_does_not_wrap_keeps_its_atomic_inlines_on_one_line() {
    check(&[("iii", "111"), ("i i i", "111"), ("i<i>i", "1111"), ("iai", "11"), ("aaaaaaaaaa i i", "11"), ("i^ii", "1111")], true);
    // A box in there that wraps its own, and the reverse.
    check(&[("i[i]i", "1112"), ("i[ii]i", "11122"), ("i[]ii", "1111")], true);
    check(&[("iii", "112"), ("(iii)", "1111"), ("(ii)i", "1112"), ("(ii)(i)", "11122"), ("i(ii)", "1222"), ("aaaaaaaaaa(i)", "22"), ("(aaa aaaaaa)i", "12")], false);
}

/// A space that offers no break joins what follows, whatever box that is in.
#[test]
fn a_space_of_a_box_that_does_not_wrap_joins_what_follows_it() {
    check(&[("(ii )i", "1111"), ("(ii )(i)", "11111"), ("(aaa aaaaaa )i", "11"), ("(aaa aaaaaa )(<>i)", "1111"), ("<(ii )>i", "11111"), ("aaaaaaaaaa( i)", "11"), ("(ii) i", "1112"), ("(ii ) i", "1112"), ("aaaaaaaaaa i", "2")], false);
}

/// An empty inline box stays on the line of what is before it, however wide its edges are; one that has more in it goes with
/// what follows.
#[test]
fn an_empty_inline_box_ends_the_line_that_breaks_after_it() {
    check(&[("ii<>i", "1112"), ("iiui", "1112"), ("ii<><>i", "11112"), ("ii<<>>i", "11112"), ("(ii)<>i", "11112"), ("ii<>(i)", "11122")], false);
    check(&[("aaaaaaaaaa <>i", "12"), ("aaaaaaaaaa ui", "12"), ("aaaaaaaaaa < >i", "12"), ("aaaaaaaaaa <<>>i", "112"), ("aaaaaaaaaa <><i>", "122")], false);
    check(&[("ii<<>i>", "11222"), ("aaaaaaaaaa<<>i>", "222"), ("aaaaaaaaaa<><i>", "122"), ("aaaaaaaaaa(<>i)", "222")], false);
}

/// An absolute box between them is where the line ends, but after an empty box: it goes then with what follows, as a box that
/// has it inside does.
#[test]
fn an_absolute_box_beside_an_empty_one_goes_with_what_follows() {
    check(&[("ii^i", "1112"), ("ii^<>i", "11112"), ("ii^^i", "11112"), ("ii<>^i", "11122"), ("aaaaaaaaaa<>^i", "122"), ("aaaaaaaaaa <>^i", "122"), ("aaaaaaaaaa ^<>i", "112")], false);
    check(&[("ii<^>i", "11222"), ("aaaaaaaaaa<^>i", "222"), ("aaaaaaaaaa <^>i", "222")], false);
}

/// The narrowest a block gets: a row that does not wrap is one piece, an empty box's edges are its line's.
#[test]
fn a_row_that_does_not_wrap_is_as_wide_as_all_of_it() {
    let narrowest = |row: &str, nowrap| {
        let (mut document, font) = document();
        let strut = Some(Strut { font, style: TextStyle { white_space: if nowrap { WhiteSpace::NoWrap } else { WhiteSpace::Normal }, ..SET } });
        let mut root = static_block(0.0, 0.0);
        (root.layout.width, root.layout.height) = (Length::MinContent, Length::Auto);
        root.strut = strut;
        let mut operations = vec![insert(None, sized(500.0, 0.0)), insert(Some(0), root)];
        for c in row.chars() {
            let mut style = static_block(50.0, 20.0);
            (style.layout.display, style.layout.inline) = (Display::FlowRoot, true);
            if c == 'u' {
                style = inline_level(Style::default());
                style.strut = strut;
                style.layout.padding.left = Length::Points(30.0);
            }
            operations.push(insert(Some(1), style));
        }
        let ids = apply(&mut document, &operations, "");
        rects_of(&document, &ids)[1].2
    };
    assert_eq!((narrowest("iii", true), narrowest("iii", false)), (150.0, 50.0));
    assert_eq!((narrowest("iui", true), narrowest("iui", false)), (130.0, 80.0));
}
