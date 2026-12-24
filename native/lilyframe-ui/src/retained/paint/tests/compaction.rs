//! Between two layouts, what no later one can take up is taken out of the layout's pools and the rest moved down
//! (`Workspace::compact`): pages of every kind are laid out and painted as without it, a page that changes a little at a
//! time is never laid out whole again for it, and the pools hold no more than they may.

use super::*;
use crate::flex::pass::compact::MOVED;
use crate::retained::TEST_REST;

/// Pages whose lines, floats, tables, columns, ruby, clamps and inline boxes the painter reads from the layout's pools: each
/// is a test of its own, run again with its pools compacted after each batch, before each layout, and before each with one
/// cached layout left for each node. (Each commit is also compared with a layout made anew, `verify_consistency`; and each
/// compaction checks every index of one pool in another, `Workspace::verify_links`.) No pool is left out.
#[test]
fn pages_of_every_kind_stay_the_same_and_every_pool_is_moved() {
    let pages: [(&str, fn()); 21] = [
        ("floats", a_line_is_as_narrow_as_the_floats_beside_its_height_leave_it),
        ("a float in an inline box", a_float_inside_an_inline_box_goes_where_the_content_before_it_ends),
        ("ruby", a_line_leaves_its_room_to_the_annotations_of_the_next_block),
        ("a clamp", line_clamp_lays_out_as_edge_does),
        ("a clamp over blocks", a_clamp_that_ends_with_a_block_has_its_ellipsis_when_more_follows),
        ("a table in columns", a_table_is_broken_between_its_rows_and_inside_its_cells),
        ("a table's repeated groups", a_table_repeats_its_header_and_footer_in_each_column),
        ("lines in columns", lines_in_inline_boxes_and_beside_absolute_boxes_are_broken_between_columns),
        ("lines and atomics in columns", split_lines_carry_their_inline_boxes_and_atomics_keep_a_block_whole),
        ("spanners", spanners_split_the_columns_into_rows_as_edge_does),
        ("nested spanners", nested_columns_with_spanners_go_on_in_the_outer_columns),
        ("a cut box", a_box_broken_by_spanners_is_the_union_of_its_fragments_as_blink_s),
        ("an inline containing block", the_block_an_inline_box_is_for_its_absolute_boxes_is_read),
        ("an empty inline box", an_empty_inline_box_is_over_the_block_after_it),
        ("anonymous cells", a_row_wraps_each_run_of_other_children_in_an_anonymous_cell),
        ("subgrids", baselines_are_shared_through_two_subgrids),
        ("runs between blocks in columns", runs_between_blocks_are_drawn_in_their_columns),
        ("blocks in inline boxes", blocks_in_inline_boxes_collapse_their_margins_and_meet_floats_as_blocks),
        ("a grid and a lowered cell in columns", a_grid_and_a_lowered_cell_go_through_the_columns),
        ("refused batches", a_commit_without_layout_keeps_the_committed_era_s_tables),
        ("open rows", rows_left_open_by_a_failed_pass_are_dropped),
    ];
    MOVED.take();
    for rest in ["1", "layout", "few"] {
        for (_, page) in pages {
            TEST_REST.set(Some(rest));
            page();
        }
    }
    TEST_REST.set(None);
    let moved = MOVED.take();
    let empty: Vec<_> = moved.iter().filter(|(_, entries)| **entries == 0).map(|(pool, _)| *pool).collect();
    assert!(!moved.is_empty() && empty.is_empty(), "no page had any of {empty:?}");
}

/// Three items of 40 in a grid, then a cell of 30 at the bottom of its row of 60, in columns 100 high: the grid's third row
/// is in the second column, the table's row after it.
fn a_grid_and_a_lowered_cell_go_through_the_columns() {
    use crate::flex::{Multicol, VerticalAlign, multicol_flags};
    let part = |display: Display| {
        let mut style = Style::default();
        style.layout.display = display;
        style
    };
    let (mut page, _) = document();
    let mut root = sized(1000.0, 600.0);
    root.layout.display = Display::Block;
    let mut container = static_block(100.0, 100.0);
    container.layout.column_gap = Length::Points(0.0);
    container.multicol = Some(Multicol { count: 2, flags: multicol_flags::FILL_AUTO, ..Multicol::default() });
    // (Blocks the columns do not break.)
    let whole = |width: f64, height: f64| {
        let mut block = static_block(width, height);
        block.layout.overflow = Overflow::Hidden;
        block
    };
    let mut grid = part(Display::Grid);
    grid.layout.position = crate::flex::Position::Relative;
    let mut held = whole(10.0, 10.0);
    held.layout.position = crate::flex::Position::Absolute;
    let mut low = part(Display::TableCell);
    low.layout.vertical_align = VerticalAlign::Bottom;
    let operations = [
        insert(None, root),
        insert(Some(0), container),
        insert(Some(1), grid),
        insert(Some(2), whole(50.0, 40.0)),
        insert(Some(2), whole(50.0, 40.0)),
        insert(Some(2), whole(50.0, 40.0)),
        insert(Some(1), part(Display::Table)),
        insert(Some(6), part(Display::TableRow)),
        insert(Some(7), part(Display::TableCell)),
        insert(Some(8), whole(20.0, 60.0)),
        insert(Some(7), low),
        insert(Some(10), whole(20.0, 30.0)),
        // (One the grid contains, for the area its lines name.)
        insert(Some(2), held),
    ];
    let ids = apply(&mut page, &operations, "");
    let rects = rects_of(&page, &ids);
    assert_eq!(rects[3..6], [(0.0, 0.0, 50.0, 40.0), (0.0, 40.0, 50.0, 40.0), (50.0, 0.0, 50.0, 40.0)], "{rects:?}");
    assert_eq!((rects[9], rects[11]), ((50.0, 40.0, 20.0, 60.0), (70.0, 70.0, 20.0, 30.0)), "{rects:?}");
}

/// A block of `rows` rows of a table, or of as many blocks, a text in each cell and each block.
fn many(rows: usize, table: bool) -> (UiDocument, Vec<NodeId>, Vec<usize>) {
    let (mut page, font) = document();
    let mut root = sized(600.0, 0.0);
    (root.layout.display, root.layout.height) = (Display::Block, Length::Auto);
    let part = |display: Display| {
        let mut style = Style::default();
        style.layout.display = display;
        style
    };
    let mut text = String::new();
    let mut operations = vec![insert(None, root), insert(Some(0), part(if table { Display::Table } else { Display::Block }))];
    let mut boxes = Vec::new();
    for row in 0..rows {
        let mut within = 1;
        if table {
            within = operations.len();
            operations.push(insert(Some(1), part(Display::TableRow)));
        }
        for cell in 0..if table { 2 } else { 1 } {
            boxes.push(operations.len());
            operations.push(insert(Some(within), part(if table { Display::TableCell } else { Display::Block })));
            let word = inline_level(text_leaf(Style::default(), font, &mut text, if (row + cell) % 3 == 0 { "aa bb" } else { "cc" }));
            operations.push(insert(Some(operations.len() - 1), word));
        }
    }
    let ids = apply(&mut page, &operations, &text);
    (page, ids, boxes)
}

/// One box of a large table, then of a long list, is given another height at each batch. The layout goes through the
/// table's rows, or the list alone, each time; it never computes what the other rows hold again. (It did at every sixth
/// batch or so, when the pools held three times the first layout's.) The pools hold no more than two thirds of what an era may, with what the last
/// batch added, whatever the number of batches.
#[test]
fn a_page_that_changes_a_little_at_a_time_is_not_laid_out_whole_again() {
    crate::retained::as_shipped();
    const ROWS: usize = 120;
    for (table, most) in [(true, 2 * ROWS), (false, 12)] {
        let (mut page, ids, boxes) = many(ROWS, table);
        let whole = page.engine.computed().len();
        assert!(whole >= 2 * most.min(ROWS), "{whole}");
        let mut cell = Style::default();
        cell.layout.display = if table { Display::TableCell } else { Display::Block };
        let first = page.engine.era_holds().0;
        for turn in 0..60 {
            cell.layout.height = Length::Points(30.0 + turn as f64);
            apply(&mut page, &[patch(ids[boxes[ROWS / 2]], fields::HEIGHT, cell.clone())], "");
            let computed = page.engine.computed().len();
            assert!(computed <= most, "table {table}, turn {turn}: {computed} boxes computed of {whole}");
            let (held, limit) = page.engine.era_holds();
            assert!((0..2).all(|of| held[of] <= limit[of] / 3 * 2 + first[of]), "table {table}, turn {turn}: {held:?} bytes and entries for {limit:?}");
        }
    }
}

/// A page that grows and shrinks by batches: what its pools hold follows what it is, each box computed is as a layout made
/// anew has it, and refused batches among them change nothing.
#[test]
fn the_pools_of_a_page_that_grows_and_shrinks_stay_within_their_bound() {
    let (mut page, ids, _) = many(4, false);
    let mut random = Seeded(5);
    let mut added: Vec<NodeId> = Vec::new();
    let (mut eras, mut era) = (0, page.engine.era());
    for turn in 0..240u64 {
        let grows = turn % 80 < 50;
        let mut operations = Vec::new();
        for _ in 0..random.next(1, 12) {
            if grows {
                operations.push(Mutation::Insert { parent: Some(NodeRef::Existing(ids[1])), before: None, style: flow_block(random.next(5, 40) as f64, false) });
            } else if let Some(gone) = added.pop() {
                operations.push(Mutation::RemoveSubtree { target: NodeRef::Existing(gone) });
            }
        }
        if turn % 7 == 3 {
            let mut refused = operations.clone();
            let mut far = flow_block(20.0, false);
            far.layout.position = crate::flex::Position::Relative;
            far.layout.inset.left = Length::Points(2e9);
            refused.push(Mutation::Insert { parent: Some(NodeRef::Existing(ids[0])), before: None, style: far });
            let (revision, before) = (page.document_revision(), format!("{:?}", page.display_list().commands));
            assert!(page.apply_batch_text(revision, &refused, "", Some(&mut Host)).is_err());
            assert_eq!(format!("{:?}", page.display_list().commands), before, "turn {turn}: a refused batch");
        }
        added.extend(apply(&mut page, &operations, ""));
        let (held, limit) = page.engine.era_holds();
        assert!((0..2).all(|of| held[of] <= 2 * limit[of]), "turn {turn}: {held:?} bytes and entries for {limit:?}");
        eras += u32::from(page.engine.era() != era);
        era = page.engine.era();
    }
    assert!(eras > 5, "{eras} eras or compactions");
}
