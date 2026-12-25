//! Where items of a grid go (CSS Grid 1 §8.5), against a placement written as the specification says it, and by the
//! thousand: each looks at a few places, not at all the others.

use std::collections::{HashMap, HashSet};

use super::*;
use crate::flex::GridLine;
use crate::flex::pass::{GRID_STEPS, MOST_CELLS};
use crate::retained::grid_part;

/// An axis of an item: the line it starts at, from 0, when it has one, and its span.
type Along = (Option<i32>, i32);

fn lines((start, span): Along) -> (GridLine, GridLine) {
    let span = GridLine::Span { count: span as u32, named: false };
    match start {
        Some(start) => (GridLine::Line { number: start + 1, named: false }, span),
        None => (span, GridLine::Auto),
    }
}

/// The tracks each item takes (column, row, columns, rows), all of 10 by 10, as laid out: `items` by column and row, in a
/// grid of `columns` explicit columns filled by rows, or, `flow_column`, of as many rows filled by columns.
fn laid(columns: i32, (flow_column, dense): (bool, bool), items: &[(Along, Along)]) -> Vec<(i32, i32, i32, i32)> {
    let (mut document, _) = document();
    let mut text = String::new();
    let explicit = format!("repeat({}, 10px)", columns.max(1));
    let part = if flow_column { grid_part::TEMPLATE_ROWS } else { grid_part::TEMPLATE_COLUMNS };
    let parts = [(grid_part::AUTO_ROWS, "10px"), (grid_part::AUTO_COLUMNS, "10px"), (part, explicit.as_str())];
    let mut grid = grid_container(&mut text, 100.0, (0.0, 0.0), if columns > 0 { &parts } else { &parts[..2] });
    (grid.layout.grid.flow_column, grid.layout.grid.dense) = (flow_column, dense);
    let ids = apply(&mut document, &[insert(None, grid)], &text);
    let mut placed = Vec::new();
    for some in items.chunks(5_000) {
        let operations: Vec<_> = some
            .iter()
            .map(|&(column, row)| {
                let mut item = grid_item(0.0, lines(column), lines(row));
                (item.layout.height, item.layout.display) = (Length::Auto, Display::Block);
                Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: item }
            })
            .collect();
        GRID_STEPS.set(0);
        placed.extend(apply(&mut document, &operations, ""));
    }
    let rects: HashMap<_, _> = document.snapshot().rects.iter().map(|rect| (rect.id, *rect)).collect();
    let track = |at: f64| (at / 10.0).round() as i32;
    placed.iter().map(|id| rects[id]).map(|rect| (track(rect.x), track(rect.y), track(rect.width), track(rect.height))).collect()
}

/// The same, by the specification's steps: a set of the cells taken, and every place tried from the first.
fn written_out(columns: i32, (flow_column, dense): (bool, bool), items: &[(Along, Along)]) -> Vec<(i32, i32, i32, i32)> {
    let by_flow: Vec<(Along, Along)> = items.iter().map(|&(column, row)| if flow_column { (column, row) } else { (row, column) }).collect();
    let mut taken: HashSet<(i32, i32)> = HashSet::new();
    let mut spots: Vec<Option<(i32, i32)>> = vec![None; items.len()];
    let free = |taken: &HashSet<(i32, i32)>, (major, minor): (i32, i32), (majors, minors): (i32, i32)| {
        (major..major + majors).all(|major| (minor..minor + minors).all(|minor| !taken.contains(&(major, minor))))
    };
    let mut take = |taken: &mut HashSet<(i32, i32)>, at: usize, (major, minor): (i32, i32), (majors, minors): (i32, i32)| {
        spots[at] = Some((major, minor));
        taken.extend((major..major + majors).flat_map(|major| (minor..minor + minors).map(move |minor| (major, minor))));
    };
    let mut end = columns;
    for (at, &((major, majors), (minor, minors))) in by_flow.iter().enumerate() {
        end = end.max(minor.unwrap_or(0) + minors);
        if let (Some(major), Some(minor)) = (major, minor) {
            take(&mut taken, at, (major, minor), (majors, minors));
        }
    }
    let mut last: HashMap<i32, i32> = HashMap::new();
    for (at, &((major, majors), (minor, minors))) in by_flow.iter().enumerate() {
        if let (Some(major), None) = (major, minor) {
            let from = if dense { 0 } else { last.get(&major).copied().unwrap_or(0) };
            let minor = (from..).find(|&minor| free(&taken, (major, minor), (majors, minors))).unwrap();
            take(&mut taken, at, (major, minor), (majors, minors));
            last.insert(major, minor + minors);
            end = end.max(minor + minors);
        }
    }
    let mut cursor = (0, 0);
    for (at, &((major, majors), (minor, minors))) in by_flow.iter().enumerate() {
        if major.is_some() {
            continue;
        }
        if dense {
            cursor = (0, 0);
        }
        if let Some(minor) = minor {
            cursor = (cursor.0 + i32::from(minor < cursor.1), minor);
            while !free(&taken, cursor, (majors, minors)) {
                cursor.0 += 1;
            }
            take(&mut taken, at, cursor, (majors, minors));
        } else {
            while cursor.1 + minors > end || !free(&taken, cursor, (majors, minors)) {
                cursor = if cursor.1 + minors > end { (cursor.0 + 1, 0) } else { (cursor.0, cursor.1 + 1) };
            }
            take(&mut taken, at, cursor, (majors, minors));
            cursor.1 += minors;
        }
    }
    let spots = spots.into_iter().map(Option::unwrap).zip(items);
    spots.map(|((major, minor), &((_, columns), (_, rows)))| if flow_column { (major, minor, columns, rows) } else { (minor, major, columns, rows) }).collect()
}

/// Three hundred grids of a few items drawn at random (placed, locked to a row or to a column, or neither, of one to three
/// tracks), filled by rows and by columns, sparse and dense: each item is where the specification's steps put it, in an
/// occupancy grid, against the items, and against them once the grid has its 24 cells.
#[test]
fn items_go_where_the_specification_s_steps_put_them() {
    let mut random = Seeded(77);
    for case in 0..300 {
        let columns = random.next(0, 5) as i32;
        let how = (case % 2 == 1, case % 4 >= 2);
        // (Lines come more or less often: grids of locked items only, of free ones, of both.)
        let often = random.next(1, 5);
        let items: Vec<(Along, Along)> = (0..random.next(1, 28))
            .map(|_| {
                let mut along = |last: u64| ((random.next(0, 5) < often).then(|| random.next(0, last) as i32), random.next(1, 4) as i32);
                (along(5), along(4))
            })
            .collect();
        let expected = written_out(columns, how, &items);
        for cells in [1 << 20, 0, 24] {
            MOST_CELLS.set(cells);
            let placed = laid(columns, how, &items);
            MOST_CELLS.set(1 << 20);
            assert_eq!(placed, expected, "case {case}, {cells} cells at most: {columns} columns, {how:?}, {items:?}");
        }
    }
}

/// Each item looks at a few places, however many there are and however they are placed: 40 000 items in 450 rows, without a
/// column, each went through the ones before it for the end of its row, then through all of them for each place it tried
/// (5.6 seconds); as many in thirty columns went against all of them for want of a grid of cells, thought too large.
#[test]
fn items_by_the_thousand_look_at_a_few_places_each() {
    const MANY: i32 = 3_000;
    const LINES: i32 = MANY / 89;
    const ONE: Along = (None, 1);
    let ways: [(&str, i32, bool, fn(i32) -> (Along, Along)); 8] = [
        ("in a row each", 0, false, |at| (ONE, (Some(at % LINES), 1))),
        ("in a column each, by columns", 0, true, |at| ((Some(at % LINES), 1), ONE)),
        ("in two rows each", 6, false, |at| ((None, 1 + at % 2), (Some(at % LINES), 2))),
        ("all in one row", 6, false, |_| (ONE, (Some(0), 1))),
        ("anywhere", 6, false, |at| ((None, 1 + at % 2), ONE)),
        ("anywhere in many columns", 100, false, |_| (ONE, ONE)),
        ("in a column each", 100, false, |at| ((Some(at % 100), 1), ONE)),
        ("of one row or two", 100, false, |at| (if at + 1 < MANY { ONE } else { (Some(1), 3) }, (None, 1 + at % 2))),
    ];
    let mut long = Vec::new();
    for (way, columns, flow_column, item) in ways {
        let items: Vec<_> = (0..MANY).map(item).collect();
        for dense in [false, true] {
            laid(columns, (flow_column, dense), &items);
            let steps = GRID_STEPS.get();
            if steps > 16 * MANY as usize {
                long.push((way, dense, steps));
            }
        }
    }
    assert!(long.is_empty(), "places looked at for {MANY} items: {long:?}");
}

/// An item across a thousand columns of other widths shares its space out in the order of their room, which is found by a
/// sort: each column was looked for among all of them.
#[test]
fn an_item_across_a_thousand_columns_sorts_them() {
    const COLUMNS: i32 = 1_000;
    let (mut document, _) = document();
    let mut text = String::new();
    let grid = grid_container(&mut text, 100.0, (0.0, 0.0), &[(grid_part::AUTO_COLUMNS, "minmax(auto, max-content)")]);
    let mut across = grid_item(10.0, lines((Some(0), COLUMNS)), lines((Some(0), 1)));
    across.layout.width = Length::Points(100_000.0);
    let mut operations = vec![insert(None, grid), insert(Some(0), across)];
    operations.extend((0..COLUMNS).map(|at| {
        let mut item = grid_item(10.0, lines((Some(at), 1)), lines((Some(1), 1)));
        item.layout.width = Length::Points(f64::from(at * 7 % COLUMNS) / 16.0);
        insert(Some(0), item)
    }));
    GRID_STEPS.set(0);
    let ids = apply(&mut document, &operations, &text);
    let steps = GRID_STEPS.get();
    let rects = rects_of(&document, &ids);
    assert_eq!(rects[1], (0.0, 0.0, 100_000.0, 10.0));
    let columns: Vec<_> = rects[2..].windows(2).map(|pair| pair[1].0 - pair[0].0).collect();
    let own = |at: i32| f64::from(at * 7 % COLUMNS) / 16.0;
    let shares: Vec<_> = (0..COLUMNS - 1).map(|at| columns[at as usize] - own(at)).collect();
    let (least, most) = shares.iter().fold((f64::INFINITY, 0.0), |(least, most): (f64, f64), &share| (least.min(share), most.max(share)));
    assert!(most - least <= 1.0 / 32.0, "shares from {least} to {most}");
    assert!(steps <= 200 * COLUMNS as usize, "{steps} comparisons for {COLUMNS} columns");
}

/// Cards of three lines, each a subgrid of the grid's rows with columns of its own: a card sizes its columns for its three
/// lines, which were looked for among those of all the cards.
#[test]
fn cards_by_the_hundred_look_at_their_own_lines() {
    const CARDS: usize = 300;
    let (mut document, _) = document();
    let mut text = String::new();
    let mut operations = vec![insert(None, grid_container(&mut text, 300.0, (0.0, 0.0), &[(grid_part::TEMPLATE_COLUMNS, "auto auto auto")]))];
    for at in 0..CARDS {
        let mut card = grid_container(&mut text, 0.0, (0.0, 0.0), &[(grid_part::TEMPLATE_ROWS, "subgrid"), (grid_part::TEMPLATE_COLUMNS, "20px 1fr")]);
        (card.layout.width, card.layout.align_self) = (Length::Auto, Align::Auto);
        (card.layout.grid.row_start, card.layout.grid.row_end) = lines((None, 3));
        operations.push(insert(Some(0), card));
        let card = operations.len() - 1;
        for line in 0..3 {
            let mut item = grid_item((10 + (at + line) % 7) as f64, lines((Some(line as i32 % 2), 1)), lines((Some(line as i32), 1)));
            item.layout.display = Display::Block;
            operations.push(insert(Some(card), item));
        }
    }
    GRID_STEPS.set(0);
    let ids = apply(&mut document, &operations, &text);
    let steps = GRID_STEPS.get();
    let rects = rects_of(&document, &ids);
    // (The first row of cards: lines as high as the highest of the three.)
    assert_eq!(rects[1..5], [(0.0, 0.0, 100.0, 39.0), (0.0, 0.0, 20.0, 10.0), (20.0, 12.0, 80.0, 11.0), (0.0, 25.0, 20.0, 12.0)]);
    assert!(steps <= 40 * CARDS, "{steps} items looked at for {CARDS} cards");
}
