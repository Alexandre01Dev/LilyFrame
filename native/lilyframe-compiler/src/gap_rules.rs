//! The rules in the gaps of a grid, a flex box and columns (CSS Gap Decorations 1): what their properties say (`GapRules`),
//! and where each is drawn, from the tracks, the lines and the items of the layout (`GapRules::of_grid`, `of_flex`).
//! Chromium 159's, seen on its pictures (controle-css/drawn.js).

use crate::motion::top_level;

/// Values given to the gaps of an axis in their order: all of them again and again, or with a `repeat(auto, …)` those before
/// it, those after it for the last gaps, and its own for the ones between.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Values<T> {
    first: Vec<T>,
    again: Vec<T>,
    last: Vec<T>,
}

impl<T: Copy + Default> Values<T> {
    /// A computed list, each of its values read by `one`; None with one it does not read.
    fn read(list: &str, one: &dyn Fn(&str) -> Option<T>) -> Option<Values<T>> {
        let mut out = Values::default();
        let (mut all, mut automatic) = (Vec::new(), false);
        for part in top_level(list, ',') {
            let part = part.trim();
            let Some((times, values)) = part.strip_prefix("repeat(").and_then(|p| p.strip_suffix(')')).and_then(|p| p.split_once(',')) else {
                all.push(one(part)?);
                continue;
            };
            let values = top_level(values, ',').into_iter().map(|value| one(value.trim())).collect::<Option<Vec<T>>>()?;
            if times.trim() == "auto" {
                (out.first, out.again, automatic) = (std::mem::take(&mut all), values, true);
            } else {
                (0..times.trim().parse::<usize>().ok()?.min(1000)).for_each(|_| all.extend_from_slice(&values));
            }
        }
        if automatic { out.last = all } else { out.again = all }
        (!out.again.is_empty()).then_some(out)
    }

    /// The value of the gap `i` of `count`.
    fn of(&self, i: usize, count: usize) -> T {
        if i < self.first.len() {
            return self.first[i];
        }
        let from_end = count.saturating_sub(i);
        if from_end >= 1 && from_end <= self.last.len() {
            return self.last[self.last.len() - from_end];
        }
        self.again.get((i - self.first.len()) % self.again.len().max(1)).copied().unwrap_or_default()
    }

    /// The one value it is, for every gap.
    fn only(&self) -> Option<T> {
        (self.first.is_empty() && self.last.is_empty() && self.again.len() == 1).then(|| self.again[0])
    }
}

/// How far a rule's end is from the end of its segment: pixels, and a share of the gap it ends at, or as far past it as the
/// rule of that gap goes (`overlap-join`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inset {
    pub px: f64,
    pub share: f64,
    pub join: bool,
}

/// What `rule-break` and `rule-visibility-items` say.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Breaks {
    #[default]
    Normal,
    None,
    Intersection,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Shows {
    #[default]
    Normal,
    All,
    Around,
    Between,
}

/// The rules of an axis: between its columns, or between its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AxisRules {
    widths: Values<f64>,
    /// As `ui::column_rule` has them.
    styles: Values<u32>,
    colors: Values<u32>,
    breaks: Breaks,
    shows: Shows,
    /// At the start and at the end of the box (caps), then at a gap across (junctions).
    insets: [Inset; 4],
}

impl AxisRules {
    /// Whether any of them has a line.
    fn draws(&self) -> bool {
        let of = &self.styles;
        of.first.iter().chain(&of.again).chain(&of.last).any(|&style| style > crate::ui::column_rule::HIDDEN)
    }

    /// The line of the gap `i` of `count`: its width, its style, its colour. A width of zero without one.
    fn line(&self, i: usize, count: usize) -> (f64, u32, u32) {
        let style = self.styles.of(i, count);
        let width = if style > crate::ui::column_rule::HIDDEN { self.widths.of(i, count) } else { 0.0 };
        (width, style, self.colors.of(i, count))
    }

    /// Where a segment from `from` to `to` starts and ends; each end is at a gap across (`Some`: its width, and that of the
    /// rule in it), or at the box's. None when nothing is left of it.
    fn cut(&self, [from, to]: [f64; 2], at: [Option<(f64, f64)>; 2]) -> Option<[f64; 2]> {
        let by = |end: usize| match (at[end], self.insets[if at[end].is_some() { 2 + end } else { end }]) {
            (Some((gap, width)), Inset { join: true, .. }) => -(gap + width) / 2.0,
            (gap, inset) => inset.px + inset.share * gap.map_or(0.0, |(gap, _)| gap),
        };
        let cut = [from + by(0), to - by(1)];
        (cut[0] < cut[1]).then_some(cut)
    }
}

/// The rules of a box: between its columns, then between its rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GapRules {
    pub axes: [AxisRules; 2],
    /// Those of its columns are over those of its rows.
    pub columns_over: bool,
    /// Columns' (CSS Multi-column Layout): how far apart they are. None for a grid and a flex box.
    pub gap: Option<f64>,
}

/// A rule to draw: whether it is between columns, where its middle is across and from where to where it goes along, in the
/// content box and its writing mode.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drawn {
    pub columns: bool,
    pub middle: f64,
    pub along: [f64; 2],
    pub width: f64,
    pub style: u32,
    pub rgba: u32,
}

/// The longhands of an axis, after `column-rule` or `row-rule`.
pub const LONGHANDS: [&str; 9] =
    ["-width", "-style", "-color", "-break", "-visibility-items", "-inset-cap-start", "-inset-cap-end", "-inset-junction-start", "-inset-junction-end"];

impl GapRules {
    /// From the computed values of its longhands (`LONGHANDS`, of its columns then of its rows) and of `rule-overlap`, its lengths
    /// `zoom` times larger, `fade` what its colours are drawn by. None when no rule has a line.
    pub fn read(value: &mut dyn FnMut(&str) -> Option<String>, zoom: f64, fade: &dyn Fn(u32) -> u32) -> Option<GapRules> {
        let mut out = GapRules::default();
        for (axis, rules) in ["column-rule", "row-rule"].into_iter().zip(&mut out.axes) {
            let mut told = |rest: &str| value(&format!("{axis}{rest}"));
            rules.styles = Values::read(told("-style").as_deref().unwrap_or("none"), &crate::ui::column_rule::of)?;
            if !rules.draws() {
                rules.styles = Values { again: vec![0], ..Values::default() };
                continue;
            }
            rules.widths = Values::read(told("-width").as_deref().unwrap_or("3px"), &|w| px(w).map(|w| w * zoom))?;
            rules.colors = Values::read(&told("-color")?, &|color| crate::css_color::color(color).map(fade))?;
            rules.breaks = match told("-break").as_deref() {
                Some("none") => Breaks::None,
                Some("intersection") => Breaks::Intersection,
                _ => Breaks::Normal,
            };
            rules.shows = match told("-visibility-items").as_deref() {
                Some("all") => Shows::All,
                Some("around") => Shows::Around,
                Some("between") => Shows::Between,
                _ => Shows::Normal,
            };
            for (k, inset) in rules.insets.iter_mut().enumerate() {
                *inset = told(LONGHANDS[5 + k]).as_deref().map_or(Inset::default(), |v| {
                    let inset = inset_of(v);
                    Inset { px: inset.px * zoom, ..inset }
                });
            }
        }
        out.columns_over = value("rule-overlap").as_deref() == Some("column-over-row");
        out.axes.iter().any(AxisRules::draws).then_some(out)
    }

    /// Whether its columns' rules are the plain one the core draws between columns: one line, whole, and no rule of rows.
    pub fn is_plain(&self) -> bool {
        let [columns, rows] = &self.axes;
        !rows.draws()
            && columns.widths.only().is_some()
            && columns.styles.only().is_some()
            && columns.colors.only().is_some()
            && matches!(columns.shows, Shows::Normal | Shows::Between)
            && columns.insets == [Inset::default(); 4]
    }

    /// The widest of its columns' rules.
    pub fn widest(&self) -> f64 {
        let of = &self.axes[0].widths;
        of.first.iter().chain(&of.again).chain(&of.last).copied().fold(0.0, f64::max)
    }

    /// The axes in the order they are drawn.
    fn order(&self) -> [usize; 2] {
        if self.columns_over { [1, 0] } else { [0, 1] }
    }

    /// A grid's: its tracks (columns, then rows: each where it starts and ends) and its items (the tracks each is in, its end
    /// left out).
    pub fn of_grid(&self, tracks: &[Vec<[f64; 2]>; 2], items: &[[[u32; 2]; 2]]) -> Vec<Drawn> {
        // (A track an `auto-fit` left empty has no size, and its gaps are one.)
        let kept = tracks.each_ref().map(|all| {
            let empty = |k: usize| all[k][0] == all[k][1] && (k > 0 && all[k - 1][1] == all[k][0] || k + 1 < all.len() && all[k + 1][0] == all[k][1]);
            (0..all.len()).filter(|&k| !empty(k)).collect::<Vec<usize>>()
        });
        let count = kept.each_ref().map(Vec::len);
        // (The items in each cell of the grid: what is in a gap, and what is beside it.)
        let place = kept.each_ref().map(|kept| kept.iter().enumerate().map(|(at, &k)| (k as u32, at)).collect::<std::collections::HashMap<u32, usize>>());
        let mut covered = [vec![false; count[0] * count[1]], vec![false; count[0] * count[1]]];
        let mut held = vec![false; count[0] * count[1]];
        for item in items {
            let inside = |axis: usize| (item[axis][0]..item[axis][1]).filter_map(|k| place[axis].get(&k).copied()).collect::<Vec<usize>>();
            let (columns, rows) = (inside(0), inside(1));
            for (i, &column) in columns.iter().enumerate() {
                for (j, &row) in rows.iter().enumerate() {
                    let cell = row * count[0] + column;
                    held[cell] = true;
                    covered[0][cell] |= i + 1 < columns.len();
                    covered[1][cell] |= j + 1 < rows.len();
                }
            }
        }
        let mut out = Vec::new();
        for axis in self.order() {
            let (rules, across) = (&self.axes[axis], 1 - axis);
            let (gaps, segments) = (count[axis].saturating_sub(1), count[across]);
            if !rules.draws() || segments == 0 {
                continue;
            }
            let cell = |along: usize, at: usize| if axis == 0 { at * count[0] + along } else { along * count[0] + at };
            let track = |axis: usize, k: usize| tracks[axis][kept[axis][k]];
            for gap in 0..gaps {
                let (width, style, rgba) = rules.line(gap, gaps);
                if width <= 0.0 {
                    continue;
                }
                let middle = (track(axis, gap)[1] + track(axis, gap + 1)[0]) / 2.0;
                let is_covered = |at: usize| covered[axis][cell(gap, at)];
                let open = |at: usize| {
                    let sides = [held[cell(gap, at)], held[cell(gap + 1, at)]];
                    let shown = match rules.shows {
                        Shows::Normal | Shows::All => true,
                        Shows::Around => sides[0] || sides[1],
                        Shows::Between => sides[0] && sides[1],
                    };
                    shown && (rules.breaks == Breaks::None || !is_covered(at))
                };
                // Whether it goes on past the gap across after the track `at`: not where an item covers what follows, nor, when
                // it breaks at each, where that gap is seen on a side.
                let goes_on = |at: usize| {
                    let hidden = || covered[across][cell(gap, at)] && covered[across][cell(gap + 1, at)];
                    open(at + 1) && (rules.breaks != Breaks::Intersection || hidden())
                };
                let mut at = 0;
                while at < segments {
                    if !open(at) {
                        at += 1;
                        continue;
                    }
                    let from = at;
                    while at + 1 < segments && goes_on(at) {
                        at += 1;
                    }
                    let junction = |k: usize| (track(across, k + 1)[0] - track(across, k)[1], self.axes[across].line(k, segments - 1).0);
                    let ends = [from.checked_sub(1).map(junction), (at + 1 < segments).then(|| junction(at))];
                    if let Some(along) = rules.cut([track(across, from)[0], track(across, at)[1]], ends) {
                        out.push(Drawn { columns: axis == 0, middle, along, width, style, rgba });
                    }
                    at += 1;
                }
            }
        }
        out
    }

    /// A flex box's: its lines (where each starts and ends across, in their order), the gaps between the items of each, in
    /// theirs (`[from, to]` along the line), and how long the box is along them. `rows`: its lines are rows.
    pub fn of_flex(&self, lines: &[[f64; 2]], gaps: &[Vec<[f64; 2]>], length: f64, rows: bool) -> Vec<Drawn> {
        let mut out = Vec::new();
        // (Between items, then between lines.)
        let axes = if rows { [0, 1] } else { [1, 0] };
        let total: usize = gaps.iter().map(Vec::len).sum();
        let between = lines.len().saturating_sub(1);
        let near = |k: usize| (lines[k + 1][0].max(lines[k][0]) - lines[k][1].min(lines[k + 1][1]), (lines[k][1].min(lines[k + 1][1]) + lines[k + 1][0].max(lines[k][0])) / 2.0);
        for axis in self.order() {
            let rules = &self.axes[axis];
            if !rules.draws() {
                continue;
            }
            if axis == axes[0] {
                let mut index = 0;
                for (k, (line, gaps)) in lines.iter().zip(gaps).enumerate() {
                    // (A line above it, a line below it, whatever the order they are in.)
                    let turned = lines.len() > 1 && lines[0][0] > lines[1][0];
                    let junction = |at: usize| (near(at).0, self.axes[axes[1]].line(at, between).0);
                    let (before, after) = (k.checked_sub(1).map(junction), (k < between).then(|| junction(k)));
                    let ends = if turned { [after, before] } else { [before, after] };
                    for gap in gaps {
                        let (width, style, rgba) = rules.line(index, total);
                        index += 1;
                        if width <= 0.0 {
                            continue;
                        }
                        if let Some(along) = rules.cut(*line, ends) {
                            out.push(Drawn { columns: axis == 0, middle: (gap[0] + gap[1]) / 2.0, along, width, style, rgba });
                        }
                    }
                }
                continue;
            }
            for k in 0..between {
                let (width, style, rgba) = rules.line(k, between);
                if width <= 0.0 {
                    continue;
                }
                let middle = near(k).1;
                // (Broken at the gaps of the lines on its two sides.)
                let mut breaks: Vec<([f64; 2], f64)> = Vec::new();
                if rules.breaks == Breaks::Intersection {
                    let mut index: usize = gaps[..k].iter().map(Vec::len).sum();
                    for gap in gaps[k].iter().chain(&gaps[k + 1]) {
                        breaks.push(([gap[0].min(gap[1]), gap[1].max(gap[0])], self.axes[axes[0]].line(index, total).0));
                        index += 1;
                    }
                    breaks.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
                }
                let mut from = (0.0, None);
                for (gap, across) in breaks.into_iter().map(|(gap, width)| (gap, (gap[1] - gap[0], width))) {
                    if let Some(along) = rules.cut([from.0, gap[0]], [from.1, Some(across)]) {
                        out.push(Drawn { columns: axis == 0, middle, along, width, style, rgba });
                    }
                    if gap[1] >= from.0 {
                        from = (gap[1], Some(across));
                    }
                }
                if let Some(along) = rules.cut([from.0, length], [from.1, None]) {
                    out.push(Drawn { columns: axis == 0, middle, along, width, style, rgba });
                }
            }
        }
        out
    }

    /// Columns': its rows of columns (where each starts and ends down the box) and the gaps between its columns, `used` how many
    /// of these have something on both sides, in each row.
    pub fn of_columns(&self, rows: &[([f64; 2], usize)], gaps: &[[f64; 2]], length: f64) -> Vec<Drawn> {
        let mut out = Vec::new();
        let between = rows.len().saturating_sub(1);
        for axis in self.order() {
            let rules = &self.axes[axis];
            if !rules.draws() {
                continue;
            }
            if axis == 1 {
                for k in 0..between {
                    let (width, style, rgba) = rules.line(k, between);
                    let middle = (rows[k].0[1] + rows[k + 1].0[0]) / 2.0;
                    if width > 0.0
                        && rows[k + 1].0[0] > rows[k].0[1]
                        && let Some(along) = rules.cut([0.0, length], [None, None])
                    {
                        out.push(Drawn { columns: false, middle, along, width, style, rgba });
                    }
                }
                continue;
            }
            for (k, &(row, used)) in rows.iter().enumerate() {
                let junction = |at: usize| (rows[at + 1].0[0] - rows[at].0[1], self.axes[1].line(at, between).0);
                let ends = [k.checked_sub(1).map(junction), (k < between).then(|| junction(k))];
                for (i, gap) in gaps.iter().enumerate().take(if rules.shows == Shows::All { gaps.len() } else { used }) {
                    let (width, style, rgba) = rules.line(i, gaps.len());
                    if width > 0.0
                        && let Some(along) = rules.cut(row, ends)
                    {
                        out.push(Drawn { columns: true, middle: (gap[0] + gap[1]) / 2.0, along, width, style, rgba });
                    }
                }
            }
        }
        out
    }

    /// Its record's body (`record::prop::GAP_RULES`).
    pub fn to_bytes(&self) -> Vec<u8> {
        fn list<T: Copy>(out: &mut Vec<u8>, of: &Values<T>, write: fn(T) -> [u8; 4]) {
            for part in [&of.first, &of.again, &of.last] {
                out.extend((part.len() as u32).to_le_bytes());
                part.iter().for_each(|&value| out.extend(write(value)));
            }
        }
        let mut out = vec![u8::from(self.columns_over)];
        out.extend((self.gap.unwrap_or(-1.0) as f32).to_le_bytes());
        for axis in &self.axes {
            list(&mut out, &axis.widths, |w| (w as f32).to_le_bytes());
            list(&mut out, &axis.styles, u32::to_le_bytes);
            list(&mut out, &axis.colors, u32::to_le_bytes);
            out.extend([axis.breaks as u8, axis.shows as u8]);
            for inset in axis.insets {
                out.extend((inset.px as f32).to_le_bytes());
                out.extend((inset.share as f32).to_le_bytes());
                out.push(u8::from(inset.join));
            }
        }
        out
    }

    /// What `to_bytes` wrote.
    pub fn from_bytes(bytes: &[u8]) -> Option<GapRules> {
        struct Reader<'a>(&'a [u8]);
        impl Reader<'_> {
            fn four(&mut self) -> Option<[u8; 4]> {
                let (head, rest) = self.0.split_first_chunk::<4>()?;
                self.0 = rest;
                Some(*head)
            }
            fn byte(&mut self) -> Option<u8> {
                let (&head, rest) = self.0.split_first()?;
                self.0 = rest;
                Some(head)
            }
            fn float(&mut self) -> Option<f64> {
                self.four().map(f32::from_le_bytes).filter(|v| v.is_finite()).map(f64::from)
            }
            fn list<T>(&mut self, read: fn([u8; 4]) -> Option<T>) -> Option<Values<T>> {
                let mut part = || {
                    let count = u32::from_le_bytes(self.four()?) as usize;
                    (count <= self.0.len() / 4).then_some(())?;
                    (0..count).map(|_| read(self.four()?)).collect::<Option<Vec<T>>>()
                };
                Some(Values { first: part()?, again: part()?, last: part()? })
            }
        }
        let mut r = Reader(bytes);
        let mut out = GapRules { columns_over: r.byte()? != 0, gap: Some(r.float()?).filter(|gap| *gap >= 0.0), ..GapRules::default() };
        for axis in &mut out.axes {
            axis.widths = r.list(|b| Some(f64::from(f32::from_le_bytes(b))).filter(|w| w.is_finite()))?;
            axis.styles = r.list(|b| Some(u32::from_le_bytes(b)))?;
            axis.colors = r.list(|b| Some(u32::from_le_bytes(b)))?;
            axis.breaks = [Breaks::Normal, Breaks::None, Breaks::Intersection].get(usize::from(r.byte()?)).copied()?;
            axis.shows = [Shows::Normal, Shows::All, Shows::Around, Shows::Between].get(usize::from(r.byte()?)).copied()?;
            for inset in &mut axis.insets {
                *inset = Inset { px: r.float()?, share: r.float()?, join: r.byte()? != 0 };
            }
        }
        Some(out)
    }
}

fn px(value: &str) -> Option<f64> {
    value.strip_suffix("px").and_then(crate::number::parse_double)
}

/// `rule-inset-…`, computed: `overlap-join`, a length, a percentage or a `calc()` of both.
fn inset_of(value: &str) -> Inset {
    if value == "overlap-join" {
        return Inset { join: true, ..Inset::default() };
    }
    let mut inset = Inset::default();
    let inside = value.strip_prefix("calc(").and_then(|v| v.strip_suffix(')')).unwrap_or(value);
    let mut sign = 1.0;
    for word in inside.split_ascii_whitespace() {
        match word {
            "+" => sign = 1.0,
            "-" => sign = -1.0,
            _ => {
                if let Some(v) = px(word) {
                    inset.px += sign * v;
                } else if let Some(v) = word.strip_suffix('%').and_then(crate::number::parse_double) {
                    inset.share += sign * v / 100.0;
                }
            }
        }
    }
    inset
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rules(css: &[(&str, &str)]) -> GapRules {
        GapRules::read(&mut |name| css.iter().find(|(n, _)| *n == name).map(|(_, v)| v.to_string()), 1.0, &|c| c).unwrap()
    }

    /// Three tracks of 20 with gaps of 10.
    fn tracks() -> Vec<[f64; 2]> {
        vec![[0.0, 20.0], [30.0, 50.0], [60.0, 80.0]]
    }

    fn at(drawn: &[Drawn], columns: bool) -> Vec<(f64, f64, f64)> {
        drawn.iter().filter(|d| d.columns == columns).map(|d| (d.middle, d.along[0], d.along[1])).collect()
    }

    const LINES: [(&str, &str); 6] = [
        ("column-rule-style", "solid"), ("column-rule-width", "4px"), ("column-rule-color", "rgb(255, 0, 0)"),
        ("row-rule-style", "solid"), ("row-rule-width", "2px"), ("row-rule-color", "rgb(0, 0, 255)"),
    ];

    #[test]
    fn a_list_goes_on_again_or_around_its_automatic_part() {
        let px = |v: &str| super::px(v);
        let list = |text: &str| { let v = Values::read(text, &px).unwrap(); (0..6).map(|i| v.of(i, 6)).collect::<Vec<_>>() };
        assert_eq!(list("1px, 2px"), [1.0, 2.0, 1.0, 2.0, 1.0, 2.0]);
        assert_eq!(list("1px, repeat(auto, 3px, 4px), 6px"), [1.0, 3.0, 4.0, 3.0, 4.0, 6.0]);
        assert_eq!(list("repeat(2, 1px, 5px)"), [1.0, 5.0, 1.0, 5.0, 1.0, 5.0]);
        assert!(Values::read("red", &px).is_none());
    }

    #[test]
    fn a_grid_s_rules_stop_at_what_spans_their_gap() {
        // (The first item over two columns, one alone in each other cell.)
        let mut items = vec![[[0, 2], [0, 1]], [[2, 3], [0, 1]]];
        for row in 1..3 { for column in 0..3 { items.push([[column, column + 1], [row, row + 1]]); } }
        let of = |more: &[(&str, &str)]| { let all: Vec<_> = LINES.iter().chain(more).copied().collect(); rules(&all).of_grid(&[tracks(), tracks()], &items) };
        let normal = of(&[]);
        assert_eq!(at(&normal, true), [(25.0, 30.0, 80.0), (55.0, 0.0, 80.0)]);
        assert_eq!(at(&normal, false), [(25.0, 0.0, 80.0), (55.0, 0.0, 80.0)]);
        assert_eq!((normal[0].width, normal[0].rgba, normal.last().unwrap().width), (4.0, 0xFF0000FF, 2.0));
        assert_eq!(at(&of(&[("column-rule-break", "none")]), true)[0], (25.0, 0.0, 80.0));
        assert_eq!(at(&of(&[("row-rule-break", "intersection")]), false)[..3], [(25.0, 0.0, 20.0), (25.0, 30.0, 50.0), (25.0, 60.0, 80.0)]);
        // (An inset at the box's edge, half of the gap at a junction, and the two rules met.)
        let insets = [("column-rule-inset-cap-start", "3px"), ("column-rule-inset-junction-start", "50%"), ("column-rule-inset-cap-end", "-2px")];
        assert_eq!(at(&of(&insets), true), [(25.0, 35.0, 82.0), (55.0, 3.0, 82.0)]);
        assert_eq!(at(&of(&[("column-rule-inset-junction-start", "overlap-join")]), true)[0], (25.0, 30.0 - 6.0, 80.0));
        assert!(of(&[("rule-overlap", "column-over-row")]).last().unwrap().columns);
    }

    #[test]
    fn a_gap_hidden_on_both_sides_does_not_break_a_rule() {
        let items = [[[0, 2], [0, 1]], [[2, 3], [0, 1]], [[0, 2], [1, 2]], [[2, 3], [1, 2]]];
        let mut all = LINES.to_vec();
        all.push(("row-rule-break", "intersection"));
        let drawn = rules(&all).of_grid(&[tracks(), tracks()[..2].to_vec()], &items);
        assert_eq!(at(&drawn, false), [(25.0, 0.0, 50.0), (25.0, 60.0, 80.0)]);
    }

    #[test]
    fn rules_show_by_the_items_beside_them_and_not_around_an_empty_automatic_track() {
        let items = [[[0, 1], [0, 1]], [[1, 2], [1, 2]]];
        let of = |shows: &str| at(&rules(&[&LINES[..], &[("column-rule-visibility-items", shows)]].concat()).of_grid(&[tracks()[..2].to_vec(), tracks()], &items), true);
        assert_eq!(of("all"), [(25.0, 0.0, 80.0)]);
        assert_eq!(of("around"), [(25.0, 0.0, 50.0)]);
        assert!(of("between").is_empty());
        let fitted = vec![[0.0, 20.0], [30.0, 50.0], [50.0, 50.0]];
        assert_eq!(at(&rules(&LINES).of_grid(&[fitted, vec![[0.0, 9.0]]], &items[..1]), true), [(25.0, 0.0, 9.0)]);
    }

    #[test]
    fn a_flex_box_s_rules_are_in_its_lines_and_between_them() {
        let mut all = LINES.to_vec();
        all[2] = ("column-rule-color", "rgb(1, 1, 1), rgb(2, 2, 2)");
        let (lines, gaps) = ([[0.0, 20.0], [30.0, 40.0]], [vec![[10.0, 20.0]], vec![[30.0, 40.0]]]);
        let drawn = rules(&all).of_flex(&lines, &gaps, 100.0, true);
        assert_eq!((at(&drawn, true), at(&drawn, false)), (vec![(15.0, 0.0, 20.0), (35.0, 30.0, 40.0)], vec![(25.0, 0.0, 100.0)]));
        assert_eq!((drawn[0].rgba, drawn[1].rgba), (0x010101FF, 0x020202FF), "counted from a line to the next");
        all.extend([("row-rule-break", "intersection"), ("column-rule-inset-junction-start", "overlap-join"), ("column-rule-inset-junction-end", "overlap-join")]);
        let drawn = rules(&all).of_flex(&lines, &gaps, 100.0, true);
        assert_eq!(at(&drawn, true), [(15.0, 0.0, 26.0), (35.0, 24.0, 40.0)]);
        assert_eq!(at(&drawn, false), [(25.0, 0.0, 10.0), (25.0, 20.0, 30.0), (25.0, 40.0, 100.0)]);
    }

    #[test]
    fn they_go_through_a_record() {
        let all = [&LINES[..], &[("rule-overlap", "column-over-row"), ("row-rule-break", "none"), ("column-rule-inset-cap-end", "calc(10% + 2px)")]].concat();
        let one = rules(&all);
        assert_eq!(one.axes[0].insets[1], Inset { px: 2.0, share: 0.1, join: false });
        let back = GapRules::from_bytes(&one.to_bytes()).unwrap();
        assert_eq!((back.columns_over, back.axes[1].breaks, back.axes[0].widths.of(3, 9)), (true, Breaks::None, 4.0));
        assert!(GapRules::from_bytes(&one.to_bytes()[..20]).is_none());
        assert!(!one.is_plain() && rules(&LINES[..3]).is_plain());
    }
}
