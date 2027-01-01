//! What is painted when the document paints a band of the page only (`UiDocument::set_paint_window`): all that can show
//! in it, each box where the whole list draws it, and not the rows a box has scrolled out of its clip.

use super::*;
use crate::retained::{PaintCommand, Transform};

fn scrolling(mut style: Style) -> Style {
    style.layout.overflow = Overflow::Scroll;
    style
}

fn row(height: f64) -> Style {
    let mut style = block_of(None, Some(height));
    style.rgba = INK;
    style
}

fn commands(document: &UiDocument) -> Vec<PaintCommand> {
    document.display_list().commands
}

/// A list of 500 rows of 40, 300 of it shown, each row with a positioned box in it: 14 rows or so are painted (those
/// within 256 of its clip), wherever it is scrolled, and all of them without a band.
#[test]
fn a_scrolling_box_paints_the_rows_near_its_clip() {
    let (mut document, _) = document();
    let mut operations = vec![insert(None, block_of(Some(1000.0), Some(600.0)))];
    operations.push(insert(Some(0), scrolling(row(300.0))));
    for relative in 0..500usize {
        let at = operations.len();
        let mut style = row(40.0);
        if relative % 2 == 0 {
            style.layout.position = Position::Relative;
        }
        operations.push(insert(Some(1), style));
        let mut badge = row(10.0);
        badge.layout.position = Position::Relative;
        operations.push(insert(Some(at), badge));
    }
    let ids = apply(&mut document, &operations, "");
    let whole = commands(&document).len();
    let filled = |document: &UiDocument| -> Vec<usize> {
        let mut nodes: Vec<usize> = commands(document)
            .iter()
            .filter_map(|c| if let PaintCommand::Fill { node, .. } = c { ids.iter().position(|id| id == node) } else { None })
            .collect();
        nodes.sort_unstable();
        nodes
    };
    document.set_paint_window(Some((-1200.0, 1800.0)));
    for scroll in [0.0, 37.0, 8000.0, 19_700.0] {
        document.set_scroll(ids[1], 0.0, scroll).unwrap();
        // The rows (and their badges) that reach from 256 above the clip to 256 below it.
        let near = |i: usize| (i as f64 + 1.0) * 40.0 >= scroll - 256.0 && i as f64 * 40.0 <= scroll + 300.0 + 256.0;
        let badge_near = |i: usize| i as f64 * 40.0 + 10.0 >= scroll - 256.0 && i as f64 * 40.0 <= scroll + 556.0;
        let mut expected = vec![1];
        for i in 0..500 {
            expected.extend(near(i).then_some(2 + 2 * i));
            expected.extend(badge_near(i).then_some(3 + 2 * i));
        }
        assert_eq!(filled(&document), expected, "scrolled to {scroll}");
    }
    document.set_paint_window(None);
    assert_eq!(commands(&document).len(), whole);
}

/// Pages made at random: the band's list is the whole one's, in its order, less commands that show nothing.
#[test]
fn a_band_leaves_out_what_no_clip_shows() {
    let mut random = Seeded(0x0ba2_d5ee);
    let (mut left_out, mut kept, mut reaches) = (0usize, 0usize, 0usize);
    for page in 0..400 {
        let (mut document, font) = document();
        let mut text = String::new();
        let count = random.next(4, 60) as usize;
        let mut parents: Vec<Option<usize>> = vec![None];
        for index in 1..count {
            // (Deep as often as wide.)
            let from = if random.next(0, 2) == 0 { 0 } else { index as u64 / 2 };
            parents.push(Some(random.next(from, index as u64) as usize));
        }
        let mut operations = Vec::new();
        for index in 0..count {
            let leaf = !parents.contains(&Some(index));
            let mut style = random_style(&mut random, leaf, font, &mut text);
            style.layout.shrink = 0.0;
            if random.next(0, 2) == 0 {
                style.layout.height = Length::Points(random.next(0, 900) as f64);
            }
            match random.next(0, 14) {
                0 => style.layout.position = Position::Fixed,
                1 => style.layout.position = Position::Sticky,
                2 | 3 => style.layout.position = Position::Absolute,
                _ => {}
            }
            if random.next(0, 4) == 0 {
                style.layout.overflow = Overflow::Scroll;
            }
            let shift = random.next(0, 1200) as f64 - 600.0;
            match random.next(0, 16) {
                0 => style.transform = Some(Transform { f: shift, ..Transform::IDENTITY }),
                1 => style.transform = Some(Transform { a: 0.5, d: 2.0, f: shift, ..Transform::IDENTITY }),
                2 => style.transform = Some(Transform { a: 0.0, b: 1.0, c: -1.0, d: 0.0, f: shift, ..Transform::IDENTITY }),
                _ => {}
            }
            style.outline = random.next(0, 6) == 0;
            if index == 0 {
                style = block_of(Some(400.0), Some(600.0));
            }
            operations.push(insert(parents[index], style));
        }
        let ids = apply(&mut document, &operations, &text);
        for _ in 0..4 {
            for &id in &ids {
                if random.next(0, 3) == 0 {
                    document.set_scroll(id, 0.0, random.next(0, 1500) as f64).unwrap();
                }
            }
            document.set_paint_window(None);
            let whole = document.display_list();
            reaches += reaches_hold(&document, &ids, &parents, &whole, page);
            // Wide enough to leave nothing out by itself, then the page's own.
            for band in [(-1e12, 1e12), (100.0, 400.0)] {
                document.set_paint_window(Some(band));
                let part = document.display_list();
                let (out, stayed) = compare(&whole, &part, band, page, &|c| trace(&document, c));
                left_out += out;
                kept += stayed;
            }
        }
    }
    assert!(left_out > 1000 && kept > 10_000, "{left_out} left out, {kept} kept");
    assert!(reaches > 5000, "{reaches} reaches said");
}

/// What is said of how far each box reaches (`UiDocument::reach_of`) holds all that `whole` shows of it and of what is in it.
/// How many say it.
fn reaches_hold(document: &UiDocument, ids: &[NodeId], parents: &[Option<usize>], whole: &DisplayList, page: usize) -> usize {
    // From where to where each box shows, down the page; None: through a matrix, in no clip.
    let mut shown = vec![Some((f64::INFINITY, f64::NEG_INFINITY)); ids.len()];
    let mut open = vec![(f64::NEG_INFINITY, f64::INFINITY)];
    let (mut turned, mut around) = (0usize, (0.0, 0.0));
    // The matrices along the axes (an uneven scale over a text): how high they make things, and how far down they put them.
    let mut maps = vec![Some((1.0, 0.0))];
    for command in &whole.commands {
        let ends = |rect: &PaintRect| {
            let (high, down) = maps.last().unwrap().unwrap_or((1.0, 0.0));
            (high * rect.y + down, high * (rect.y + rect.height) + down)
        };
        let (node, rect) = match command {
            PaintCommand::PushClip { rect, .. } => {
                let (top, bottom) = *open.last().unwrap();
                let (from, to) = ends(rect);
                open.push((top.max(from), bottom.min(to)));
                continue;
            }
            PaintCommand::PushTransform { matrix: [_, b, c, d, _, f], .. } if turned == 0 && *b == 0.0 && *c == 0.0 && *d > 0.0 => {
                let (high, down) = maps.last().unwrap().unwrap();
                maps.push(Some((high * d, high * f + down)));
                open.push(*open.last().unwrap());
                continue;
            }
            PaintCommand::PushTransform { .. } | PaintCommand::PushPlane { .. } => {
                maps.push(None);
                if turned == 0 {
                    around = *open.last().unwrap();
                }
                turned += 1;
                open.push((f64::NEG_INFINITY, f64::INFINITY));
                continue;
            }
            PaintCommand::PopTransform { .. } => {
                turned -= usize::from(maps.pop().unwrap().is_none());
                open.pop();
                continue;
            }
            PaintCommand::PopClip { .. } => {
                open.pop();
                continue;
            }
            PaintCommand::Fill { node, rect, .. }
            | PaintCommand::Border { node, rect, .. }
            | PaintCommand::Content { node, rect, .. }
            | PaintCommand::Outline { node, rect, .. }
            | PaintCommand::ColumnRule { node, rect, .. } => (*node, *rect),
            PaintCommand::Text { node, line, .. } => (*node, *line),
        };
        let Some(at) = ids.iter().position(|id| *id == node) else { continue };
        let (top, bottom) = *open.last().unwrap();
        // (What is turned in a box that clips shows in it, wherever that is.)
        let (from, to) = ends(&rect);
        let (top, bottom) = if turned > 0 { around } else { (top.max(from), bottom.min(to)) };
        if turned > 0 && !(top.is_finite() && bottom.is_finite()) {
            shown[at] = None;
            continue;
        }
        if top < bottom {
            shown[at] = shown[at].map(|(first, last)| (first.min(top), last.max(bottom)));
        }
    }
    // (A box comes after the one it is in.)
    for at in (1..ids.len()).rev() {
        let around = parents[at].unwrap();
        shown[around] = shown[around].zip(shown[at]).map(|(a, b)| (a.0.min(b.0), a.1.max(b.1)));
    }
    let mut said = 0;
    for (at, &id) in ids.iter().enumerate() {
        let Some((top, bottom)) = document.reach_of(id) else { continue };
        said += 1;
        let Some((first, last)) = shown[at] else { panic!("page {page}, box {at}: something of it is turned, and it is said to reach from {top} to {bottom}") };
        assert!(first > last || top <= first + 1e-6 && bottom >= last - 1e-6, "page {page}, box {at}: shown from {first} to {last}, said from {top} to {bottom}");
    }
    said
}

/// A box a long way down, in a list scrolled and in one twice as high: where it is, with what is in it; and nothing once the
/// document changed, until it is painted again.
#[test]
fn how_far_a_box_reaches_is_said_of_the_page_as_painted_alone() {
    let (mut document, _) = document();
    let mut taller = row(400.0);
    taller.transform = Some(Transform { d: 2.0, ..Transform::IDENTITY });
    let operations = [
        insert(None, block_of(Some(1000.0), Some(600.0))),
        insert(Some(0), scrolling(row(300.0))),
        insert(Some(1), row(1000.0)),
        insert(Some(1), row(50.0)),
        insert(Some(3), row(120.0)),
        insert(Some(0), taller),
        insert(Some(5), row(30.0)),
    ];
    let ids = apply(&mut document, &operations, "");
    assert_eq!(document.reach_of(ids[3]), None, "not painted yet");
    document.display_list();
    // (What hangs under the row counts, not the row's own height alone; the list shows no more than its box.)
    let below = (1000.0, 1120.0);
    assert_eq!((document.reach_of(ids[4]), document.reach_of(ids[3])), (Some(below), Some(below)));
    assert_eq!(document.reach_of(ids[1]), Some((0.0, 300.0)));
    assert_eq!(document.reach_of(ids[6]), Some((300.0, 360.0)), "twice as high as laid out");
    // A scroll needs no new list.
    document.set_scroll(ids[1], 0.0, 250.0).unwrap();
    assert_eq!(document.reach_of(ids[4]), Some((below.0 - 250.0, below.1 - 250.0)));
    apply(&mut document, &[patch(ids[2], fields::RGBA, Style { rgba: 0x1122_33ff, ..Style::default() })], "");
    assert!(ids.iter().all(|&id| document.reach_of(id).is_none()), "out of date");
    document.display_list();
    assert_eq!(document.reach_of(ids[4]), Some((below.0 - 250.0, below.1 - 250.0)));
    apply(&mut document, &[Mutation::RemoveSubtree { target: NodeRef::Existing(ids[4]) }], "");
    document.display_list();
    assert_eq!(document.reach_of(ids[4]), None, "it went");
}

/// Checks `part` against `whole`, and counts the drawing commands left out and kept.
fn compare(whole: &DisplayList, part: &DisplayList, band: (f64, f64), page: usize, describe: &dyn Fn(&PaintCommand)) -> (usize, usize) {
    let same = |a: &PaintCommand, b: &PaintCommand| match (a, b) {
        // (Their glyphs are numbered from the list's start.)
        (
            PaintCommand::Text { node: n, line: l, baseline: y, first_glyph: f, glyph_count: c, .. },
            PaintCommand::Text { node: m, line: k, baseline: z, first_glyph: g, glyph_count: d, .. },
        ) => {
            let glyphs = |list: &DisplayList, from: u32, count: u32| list.glyphs[from as usize..(from + count) as usize].to_vec();
            n == m && l == k && y == z && c == d && glyphs(whole, *f, *c) == glyphs(part, *g, *d)
        }
        _ => a == b,
    };
    // What shows at each command: the clips open, in the space of the last matrix pushed; None: nothing.
    type Shows = Option<[f64; 4]>;
    let all: Shows = Some([f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY]);
    let cut = |shows: Shows, r: PaintRect| -> Shows {
        let s = shows?;
        let to = [s[0].max(r.x), s[1].max(r.y), s[2].min(r.x + r.width), s[3].min(r.y + r.height)];
        (to[0] < to[2] && to[1] < to[3]).then_some(to)
    };
    let mut open = vec![all];
    let mut turned = 0usize;
    let mut next = part.commands.iter().peekable();
    let (mut out, mut kept) = (0, 0);
    for command in &whole.commands {
        let here = next.peek().is_some_and(|c| same(command, c));
        if here {
            next.next();
        }
        let shows = *open.last().unwrap();
        let rect = match command {
            PaintCommand::PushClip { rect, .. } => {
                open.push(cut(shows, *rect));
                continue;
            }
            PaintCommand::PushTransform { .. } | PaintCommand::PushPlane { .. } => {
                turned += 1;
                // (In a box out of the page's band, nothing shows, whatever its own space.)
                let in_page = turned > 1 || shows.is_some_and(|s| s[3] >= band.0 && s[1] <= band.1);
                open.push(if shows.is_some() && in_page { all } else { None });
                continue;
            }
            PaintCommand::PopTransform { .. } => {
                turned -= 1;
                open.pop();
                continue;
            }
            PaintCommand::PopClip { .. } => {
                open.pop();
                continue;
            }
            PaintCommand::Fill { rect, .. }
            | PaintCommand::Border { rect, .. }
            | PaintCommand::Content { rect, .. }
            | PaintCommand::Outline { rect, .. }
            | PaintCommand::ColumnRule { rect, .. } => *rect,
            PaintCommand::Text { line, .. } => *line,
        };
        if here {
            kept += 1;
            continue;
        }
        out += 1;
        // What its clips show of it, out of the page's band or nothing.
        let shown = cut(shows, rect);
        let out_of_page = turned == 0 && shown.is_some_and(|s| s[3] < band.0 || s[1] > band.1);
        if !(out_of_page || shown.is_none()) {
            describe(command);
            panic!("page {page}, band {band:?}: {command:?} shows in {shows:?}, left out");
        }
    }
    assert!(next.peek().is_none(), "page {page}, band {band:?}: {:?} is not in the whole list, or not there", next.peek());
    // Its clips and matrices nest as the whole list's do.
    for (list, name) in [(whole, "the whole list"), (part, "the band's")] {
        let Some(at) = unnested(list) else { continue };
        describe(&list.commands[at]);
        let steps = list.commands.iter().enumerate().take(at + 1);
        for (n, c) in steps.filter(|(_, c)| {
            matches!(
                c,
                PaintCommand::PushClip { .. }
                    | PaintCommand::PopClip { .. }
                    | PaintCommand::PushTransform { .. }
                    | PaintCommand::PushPlane { .. }
                    | PaintCommand::PopTransform { .. }
            )
        }) {
            eprintln!("{n}: {c:?}");
        }
        panic!("page {page}, band {band:?}: in {name}, command {at} closes what is not the last open");
    }
    (out, kept)
}

/// The boxes around what `command` draws, from it to the root, for a page that fails.
fn trace(document: &UiDocument, command: &PaintCommand) {
    let id = match command {
        PaintCommand::Fill { node, .. }
        | PaintCommand::Border { node, .. }
        | PaintCommand::Content { node, .. }
        | PaintCommand::Outline { node, .. }
        | PaintCommand::ColumnRule { node, .. }
        | PaintCommand::PushClip { node, .. }
        | PaintCommand::PushTransform { node, .. }
        | PaintCommand::PushPlane { node, .. }
        | PaintCommand::PopClip { node }
        | PaintCommand::PopTransform { node }
        | PaintCommand::Text { node, .. } => *node,
    };
    let mut slot = Some(id.slot());
    while let Some(at) = slot {
        let style = &document.styles[at as usize];
        eprintln!(
            "slot {at}: {:?} {:?} {:?} z {:?} transform {:?} at {:?} scrolled {:?} {:?}",
            style.layout.display,
            style.layout.position,
            style.layout.overflow,
            style.z_index,
            style.transform.map(|t| (t.a, t.b, t.d, t.f)),
            document.slots[at as usize].node.and_then(|n| n.rect),
            document.scroll_of(at),
            document.extents().of[at as usize],
        );
        slot = document.slots[at as usize].node.and_then(|n| n.parent);
    }
}

/// The first command that closes a clip or a matrix other than the last open one.
fn unnested(list: &DisplayList) -> Option<usize> {
    let mut open = Vec::new();
    for (at, command) in list.commands.iter().enumerate() {
        match command {
            PaintCommand::PushClip { node, .. } => open.push((*node, false)),
            PaintCommand::PushTransform { node, .. } | PaintCommand::PushPlane { node, .. } => open.push((*node, true)),
            PaintCommand::PopClip { node } if open.pop() != Some((*node, false)) => return Some(at),
            PaintCommand::PopTransform { node } if open.pop() != Some((*node, true)) => return Some(at),
            _ => {}
        }
    }
    (!open.is_empty()).then_some(list.commands.len().saturating_sub(1))
}
