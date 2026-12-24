//! Where a text's lines begin and end in a page, for the tests that compare them with Chromium's boxes.
use lilyframe_host::view::View;

/// The two ends of each line of a text, its first line first. (Not the space that hangs at a line's end, which
/// Chromium's boxes leave out.)
pub fn lines(view: &mut View, leaf: usize) -> Vec<[f64; 2]> {
    view.selection.measure_leaf(&view.page, &mut view.doc, (0.0, 0.0), leaf, 0.0);
    let mut lines = view.selection.lines_of(leaf);
    lines.sort_by(|a, b| a.top.total_cmp(&b.top));
    let ends = |line: &lilyframe_host::selection::Line| {
        let words = line.characters.iter().rposition(|c| *c != ' ').map_or(0, |last| last + 1);
        [line.starts[0] as f64, line.starts.get(words).copied().unwrap_or(line.end) as f64]
    };
    lines.iter().map(|line| ends(line)).collect()
}
