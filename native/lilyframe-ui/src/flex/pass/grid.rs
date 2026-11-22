//! CSS Grid layout (CSS Grid 1, as Chromium lays it out): the explicit grid from the container's strings (track lists
//! with their line names and repeats, automatic repeats counted in its definite or maximum size, template areas and
//! the lines they name), the items' placement (lines by number or name, spans, then auto-placement in rows or
//! columns, sparse or dense, the implicit grid growing on either side), the track sizing algorithm (§11: intrinsic
//! contributions by span, items crossing flexible tracks, maximizing, `fr`, stretching auto tracks), content
//! distribution, and each item laid out in its area with its self-alignment and auto margins.
//!
//! The grid pools hold everything with stack discipline: an item's own grid lays out above its container's entries
//! and truncates back to them.

use super::*;
use crate::flex::GridLine;
use crate::grid::{self as strings, Breadth, Repeat, TrackSink, TrackSize};

/// A track of the grid being laid out (CSS Grid 1 §11.4).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridTrack {
    /// Its sizing function as the template gives it, and as this sizing resolves it (percentages).
    template: TrackSize,
    min: Breadth,
    max: Breadth,
    base: f64,
    limit: f64,
    /// What distributing the current group of items plans for it (§11.5.1).
    planned: f64,
    /// What the item being distributed gives it.
    increase: f64,
    /// Its growth limit was infinite until the current group's intrinsic maximums gave it one (§11.5.1).
    growable: bool,
    /// An item of the current group affects it (§11.5.1: an infinite growth limit then becomes its base size).
    touched: bool,
    /// An empty track of an `auto-fit` repeat (§7.2.3.2): no size, no gutter.
    collapsed: bool,
    /// Its start in the content box, once sized and aligned.
    position: f64,
}

impl GridTrack {
    fn new(size: TrackSize) -> GridTrack {
        GridTrack {
            template: size,
            min: size.min,
            max: size.max,
            base: 0.0,
            limit: 0.0,
            planned: 0.0,
            increase: 0.0,
            growable: false,
            touched: false,
            collapsed: false,
            position: 0.0,
        }
    }

    fn flex(&self) -> Option<f64> {
        match self.max {
            Breadth::Fr(factor) => Some(factor),
            _ => None,
        }
    }

    fn intrinsic_max(&self) -> bool {
        matches!(
            self.max,
            Breadth::MinContent
                | Breadth::MaxContent
                | Breadth::Auto
                | Breadth::FitContentLength(_)
                | Breadth::FitContentPercent(_)
        )
    }

    fn max_content_max(&self) -> bool {
        matches!(
            self.max,
            Breadth::MaxContent
                | Breadth::Auto
                | Breadth::FitContentLength(_)
                | Breadth::FitContentPercent(_)
        )
    }
}

/// A grid item (§8).
#[derive(Clone, Copy, Debug)]
pub(super) struct GridItem {
    node: u32,
    /// Its index among its container's children.
    index: u32,
    /// Its area's lines, columns then rows: origin-zero lines while it is placed (an automatic axis holds `(0, span)`),
    /// track indexes after.
    lines: [(i32, i32); 2],
    /// An axis still to be placed automatically.
    automatic: [bool; 2],
    /// Its contributions, columns then rows, NaN until asked: minimum, min-content, max-content (margin box).
    contributions: [[f64; 3]; 2],
    /// Baseline-aligned in its row: its baseline from its margin box's top (NaN when it is not), and the shim that puts
    /// it on its row's shared baseline (CSS Grid 1 §11.5 step 1).
    ascent: f64,
    shim: f64,
    /// Per axis, what clamps its automatic minimum (the fixed maximums it spans, at least its padding and border),
    /// NaN when nothing does: applied once the shim is added.
    clamp: [(f64, f64); 2],
    /// Its rows' height once they are sized, for the columns sized again (NaN before).
    row_height: f64,
}

/// A name of a line of the explicit grid: its axis, its line (from 0) and its byte range in the container's string.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridName {
    column: bool,
    line: u32,
    start: u32,
    end: u32,
}

/// A named template area: its name's byte range in the container's string and its lines.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridArea {
    start: u32,
    end: u32,
    lines: [(u32, u32); 2],
}

/// A grid being laid out: where its parts are in the pools.
#[derive(Clone, Copy, Debug)]
pub(super) struct GridFrame<'s> {
    /// The container.
    node: u32,
    /// The container's grid strings (empty without any).
    text: &'s str,
    /// The template and auto tracks: template columns, template rows, auto columns, auto rows, one after the other.
    templates: usize,
    counts: [usize; 4],
    /// Explicit tracks per axis (the templates, widened by the areas).
    explicit: [u32; 2],
    names: (usize, usize),
    areas: (usize, usize),
    items: (usize, usize),
    cells: usize,
    order: usize,
    /// The tracks: columns from `tracks`, rows after them.
    tracks: usize,
    count: [usize; 2],
    /// Implicit tracks before the explicit grid, per axis.
    leading: [i32; 2],
}

impl GridFrame<'_> {
    /// An axis's tracks: their first index in the pool and their count.
    fn axis(&self, axis: usize) -> (usize, usize) {
        if axis == 0 {
            (self.tracks, self.count[0])
        } else {
            (self.tracks + self.count[0], self.count[1])
        }
    }
}

/// The space a track sizing runs in.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Space {
    Definite(f64),
    MinContent,
    MaxContent,
}

/// A step of the intrinsic track sizing (§11.5 step 3): which tracks it grows, which of their sizes, and with which
/// contribution.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    IntrinsicMinimums,
    ContentMinimums,
    MaxContentMinimums,
    IntrinsicMaximums,
    MaxContentMaximums,
}

const STEPS: [Step; 5] = [
    Step::IntrinsicMinimums,
    Step::ContentMinimums,
    Step::MaxContentMinimums,
    Step::IntrinsicMaximums,
    Step::MaxContentMaximums,
];

impl Step {
    fn limits(self) -> bool {
        matches!(self, Step::IntrinsicMaximums | Step::MaxContentMaximums)
    }

    /// Which contribution: the minimum (0), min-content (1) or max-content (2) one.
    fn contribution(self) -> usize {
        match self {
            Step::IntrinsicMinimums => 0,
            Step::ContentMinimums | Step::IntrinsicMaximums => 1,
            Step::MaxContentMinimums | Step::MaxContentMaximums => 2,
        }
    }

    fn affects(self, track: &GridTrack) -> bool {
        match self {
            Step::IntrinsicMinimums => matches!(
                track.min,
                Breadth::MinContent | Breadth::MaxContent | Breadth::Auto
            ),
            Step::ContentMinimums => {
                matches!(track.min, Breadth::MinContent | Breadth::MaxContent)
            }
            Step::MaxContentMinimums => track.min == Breadth::MaxContent,
            Step::IntrinsicMaximums => track.intrinsic_max(),
            Step::MaxContentMaximums => track.max_content_max(),
        }
    }
}

/// The grid strings of a container, by part (empty for none).
fn parts(text: &str) -> [&str; 9] {
    let mut parts = [""; 9];
    for (index, part) in text.split('\0').enumerate().take(9) {
        parts[index] = part;
    }
    parts
}

/// A part's byte offset in the container's string.
fn offset_in(text: &str, part: &str) -> usize {
    if part.is_empty() {
        0
    } else {
        part.as_ptr() as usize - text.as_ptr() as usize
    }
}

/// Collects a track list into the pools: its tracks, its names and its automatic repeat.
struct Collect<'w> {
    tracks: &'w mut Vec<GridTrack>,
    names: &'w mut Vec<GridName>,
    column: bool,
    /// The list's byte offset in the container's string, and the list itself.
    offset: usize,
    list: &'w str,
    base: usize,
    /// A repeat being read: its count and where its tracks and names start.
    repeat: Option<(Repeat, usize, usize)>,
    /// The automatic repeat's repetitions.
    repetitions: u32,
    /// An auto-fit repeat's tracks once repeated: their first and their count.
    fit: Option<(usize, usize)>,
    failed: bool,
}

impl TrackSink for Collect<'_> {
    fn name(&mut self, name: &str) {
        let start = name.as_ptr() as usize - self.list.as_ptr() as usize + self.offset;
        let entry = GridName {
            column: self.column,
            line: (self.tracks.len() - self.base) as u32,
            start: start as u32,
            end: (start + name.len()) as u32,
        };
        self.failed |= push(self.names, entry).is_err();
    }

    fn track(&mut self, size: TrackSize) {
        self.failed |= push(self.tracks, GridTrack::new(size)).is_err();
    }

    fn repeat(&mut self, count: Repeat) {
        self.repeat = Some((count, self.tracks.len(), self.names.len()));
    }

    fn end_repeat(&mut self) {
        let Some((count, tracks, names)) = self.repeat.take() else {
            return;
        };
        let (track_count, name_count) = (self.tracks.len() - tracks, self.names.len() - names);
        let times = match count {
            Repeat::Count(times) => times,
            Repeat::AutoFill | Repeat::AutoFit => self.repetitions,
        };
        // The repeated tracks and their names once more for each further repetition.
        for time in 1..times {
            for index in 0..track_count {
                let track = self.tracks[tracks + index];
                self.failed |= push(self.tracks, track).is_err();
            }
            for index in 0..name_count {
                let mut name = self.names[names + index];
                name.line += time * track_count as u32;
                self.failed |= push(self.names, name).is_err();
            }
        }
        if count == Repeat::AutoFit {
            self.fit = Some((tracks, track_count * times as usize));
        }
    }
}

/// Collects auto tracks into the pool.
struct Sizes<'w> {
    tracks: &'w mut Vec<GridTrack>,
    failed: bool,
}

impl TrackSink for Sizes<'_> {
    fn track(&mut self, size: TrackSize) {
        self.failed |= push(self.tracks, GridTrack::new(size)).is_err();
    }
}

/// Collects template areas into the pool.
struct Areas<'w> {
    areas: &'w mut Vec<GridArea>,
    offset: usize,
    list: &'w str,
    size: (u32, u32),
    failed: bool,
}

impl strings::AreaSink for Areas<'_> {
    fn size(&mut self, rows: u32, columns: u32) {
        self.size = (rows, columns);
    }

    fn area(&mut self, name: &str, rows: (u32, u32), columns: (u32, u32)) {
        let start = name.as_ptr() as usize - self.list.as_ptr() as usize + self.offset;
        let area = GridArea {
            start: start as u32,
            end: (start + name.len()) as u32,
            lines: [columns, rows],
        };
        self.failed |= push(self.areas, area).is_err();
    }
}

/// How an end of an item's placement resolves on its own.
#[derive(Clone, Copy, Debug)]
enum End {
    Line(i32),
    Span(i32, bool),
    Auto,
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// A node's grid strings: its source's, or none.
    fn grid_text(&self, node: u32) -> &'s str {
        let source: &'s S = self.source;
        source.grid_text(self.source_of(node)).unwrap_or("")
    }

    /// Lay a grid container out (CSS Grid 1).
    pub(super) fn grid(
        &mut self,
        node: u32,
        depth: usize,
        sizes: Sizing,
        limit_width: Option<f64>,
    ) -> Result<u32, PassError> {
        let Sizing {
            cb_width,
            cb_height,
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            gutter_width,
            gutter_height,
            indefinite_height,
            ..
        } = sizes;
        let style = self.style(node);
        let (inset_width, inset_height) =
            (extra_width + gutter_width, extra_height + gutter_height);
        // Its width: given, else fit-content within the line it is in.
        let used_width = match width {
            Some(width) => width,
            None => {
                let max = self.intrinsic(node, depth, true, false, cb_width, cb_height)?;
                let min = self.intrinsic(node, depth, true, true, cb_width, cb_height)?;
                let fit = limit_width.map_or(max, |limit| max.min(limit.max(min)));
                clamp_dimension(fit, &style, true, cb_width, extra_width)
            }
        };
        let inner_width = (used_width - inset_width).max(0.0);
        let inner_height = height.map(|height| (height - inset_height).max(0.0));
        let percent_height = inner_height.filter(|_| !indefinite_height);
        let gaps = [
            style.column_gap.resolve(Some(inner_width)).unwrap_or(0.0),
            style.row_gap.resolve(percent_height).unwrap_or(0.0),
        ];
        let limits = self.grid_limits(&style, cb_width, cb_height, extra_width, extra_height);
        let (child_base, child_count) = self.push_children(node)?;
        let frame = self.grid_frame(
            node,
            (child_base, child_count),
            [Some(inner_width), inner_height],
            limits,
            gaps,
        )?;
        self.size_axis(
            &frame,
            0,
            Space::Definite(inner_width),
            gaps,
            Some(inner_width),
            depth,
        )?;
        self.baseline_shims(&frame, gaps, depth)?;
        let row_space = inner_height.map_or(Space::MaxContent, Space::Definite);
        self.size_axis(&frame, 1, row_space, gaps, percent_height, depth)?;
        // Items whose widths follow their rows' height: the columns again, then the rows (CSS Grid 2 §12.1).
        if self.rows_known(&frame, gaps) {
            let space = Space::Definite(inner_width);
            self.size_axis(&frame, 0, space, gaps, Some(inner_width), depth)?;
            self.forget_rows(&frame);
            self.baseline_shims(&frame, gaps, depth)?;
            self.size_axis(&frame, 1, row_space, gaps, percent_height, depth)?;
        }
        let rows_height = self.axis_size(&frame, 1, gaps[1]);
        let used_height = match height {
            Some(height) => height,
            None => {
                let used = clamp_dimension(
                    rows_height + inset_height,
                    &style,
                    false,
                    cb_height,
                    extra_height,
                );
                // The rows are sized again in the height they give (or a minimum height they do not fill), their
                // percentages resolved against it (§7.2.1), their fractions in it.
                let inner = (used - inset_height).max(0.0);
                self.size_axis(&frame, 1, Space::Definite(inner), gaps, Some(inner), depth)?;
                used
            }
        };
        let inner_height = (used_height - inset_height).max(0.0);
        self.align_tracks(
            &frame,
            0,
            inner_width,
            gaps[0],
            Distribute::from_justify(style.justify_content),
        );
        self.align_tracks(
            &frame,
            1,
            inner_height,
            gaps[1],
            Distribute::from_content(style.align_content),
        );
        // The items in their areas.
        let result_base = self.ws.results.len();
        for _ in 0..child_count {
            push(&mut self.ws.results, NONE)?;
        }
        let (content_left, content_top) = (
            style.border.left + padding.left,
            style.border.top + padding.top,
        );
        let mut first: Option<(i32, f64)> = None;
        let mut last: Option<(i32, f64)> = None;
        let mut aligned: Option<f64> = None;
        let row_count = frame.count[1] as i32;
        for item in frame.items.0..frame.items.0 + frame.items.1 {
            let entry = self.ws.grid_items[item];
            let (x, area_width) = self.area(&frame, entry, 0);
            let (y, area_height) = self.area(&frame, entry, 1);
            let record = self.item_record(&frame, item, area_width, Some(area_height), depth)?;
            let laid = self.ws.records[record as usize];
            let child_style = self.style(entry.node);
            let margins = child_style.margin.resolve(Some(area_width));
            let (dx, dy) = self.self_alignment(
                &style,
                &child_style,
                (area_width, area_height),
                &laid,
                margins,
            );
            let dy = if entry.ascent.is_nan() {
                dy
            } else {
                entry.shim
            };
            let top = content_top + y + margins.top + dy;
            let placed = self.place(
                record,
                content_left + x + margins.left + dx,
                top,
                margins,
                Some(area_width),
                Some(area_height),
            )?;
            self.ws.results[result_base + entry.index as usize] = placed;
            // The grid's baselines come from where its items are before their relative offsets.
            let placed = BoxRecord {
                y: top,
                ..self.ws.records[placed as usize]
            };
            // Baselines: the first row's first item's, the last row's last item's (synthesized from its border box).
            // A first row's baseline-aligned items give the grid's baseline before any other item.
            if entry.lines[1].0 == 0 && !entry.ascent.is_nan() && aligned.is_none() {
                aligned = Some(placed.y + placed.first_baseline().unwrap_or(placed.height));
            }
            if entry.lines[1].0 == 0 && first.is_none_or(|(column, _)| entry.lines[0].0 < column) {
                let baseline = placed.y + placed.first_baseline().unwrap_or(placed.height);
                first = Some((entry.lines[0].0, baseline));
            }
            if entry.lines[1].1 == row_count
                && last.is_none_or(|(column, _)| entry.lines[0].0 >= column)
            {
                let baseline = placed.y + self.ws.last_baseline(&placed).unwrap_or(placed.height);
                last = Some((entry.lines[0].0, baseline));
            }
        }
        // Absolutely positioned children: in the areas their lines name when the grid contains them (§9).
        if self.contains_absolutes(node, &style) {
            self.grid_absolute(
                &frame,
                depth,
                (child_base, child_count, result_base),
                (used_width, used_height),
                padding,
                (gutter_width, gutter_height),
            )?;
        } else {
            self.position_absolute(
                node,
                depth,
                child_base,
                child_count,
                result_base,
                used_width,
                used_height,
                padding,
                None,
                (gutter_width, gutter_height),
            )?;
        }
        self.end_grid_frame(&frame);
        self.finish(depth, child_base, child_count, result_base)?;
        if self.contains_absolutes(node, &style) {
            self.resolve_escaping(
                node,
                depth,
                result_base,
                child_count,
                (used_width, used_height),
                (gutter_width, gutter_height),
            )?;
        }
        let record = self.new_box(
            node,
            Size {
                width: used_width,
                height: used_height,
            },
            padding,
            margin,
            result_base,
            child_count,
        )?;
        let clip = |baseline: f64| {
            if style.overflow != Overflow::Visible {
                baseline.min(used_height)
            } else {
                baseline
            }
        };
        let first = aligned.or(first.map(|(_, baseline)| baseline));
        self.ws.records[record as usize].baseline = first.map_or(f64::NAN, clip);
        self.set_last_baseline(record, last.map(|(_, baseline)| clip(baseline)))?;
        self.ws.results.truncate(result_base);
        self.ws.children.truncate(child_base);
        Ok(record)
    }

    /// A grid container's content width (`row`; its columns' under a min- or max-content constraint) or height.
    pub(super) fn grid_content(
        &mut self,
        node: u32,
        depth: usize,
        row: bool,
        minimum: bool,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
    ) -> Result<f64, PassError> {
        let style = self.style(node);
        if !row {
            let record = self.compute(
                node, depth, cb_width, cb_height, None, None, cb_width, None, false, false,
            )?;
            let extra = extra_of(&style, false, cb_width) + scroll_gutter(&style);
            return Ok((self.ws.records[record as usize].height - extra).max(0.0));
        }
        let (extra_width, extra_height) = (
            extra_of(&style, true, cb_width),
            extra_of(&style, false, cb_width),
        );
        let gaps = [
            style.column_gap.resolve(None).unwrap_or(0.0),
            style.row_gap.resolve(None).unwrap_or(0.0),
        ];
        let limits = self.grid_limits(&style, cb_width, cb_height, extra_width, extra_height);
        let (child_base, child_count) = self.push_children(node)?;
        let frame = self.grid_frame(node, (child_base, child_count), [None, None], limits, gaps)?;
        let space = if minimum {
            Space::MinContent
        } else {
            Space::MaxContent
        };
        self.size_axis(&frame, 0, space, gaps, None, depth)?;
        // Items whose widths follow their rows' height: the rows, then the columns again (CSS Grid 2 §12.1).
        if self.width_follows_rows(&frame) {
            self.size_axis(&frame, 1, Space::MaxContent, gaps, None, depth)?;
            if self.rows_known(&frame, gaps) {
                self.size_axis(&frame, 0, space, gaps, None, depth)?;
            }
        }
        let width = self.axis_size(&frame, 0, gaps[0]);
        self.end_grid_frame(&frame);
        self.ws.children.truncate(child_base);
        Ok(width)
    }

    /// The content box's minimum and maximum sizes per axis, which count automatic repeats when its size is not
    /// definite.
    fn grid_limits(
        &self,
        style: &Style,
        cb_width: Option<f64>,
        cb_height: Option<f64>,
        extra_width: f64,
        extra_height: f64,
    ) -> [(Option<f64>, Option<f64>); 2] {
        let inner = |length: Length, reference: Option<f64>, extra: f64| {
            dimension(length, reference, extra, style).map(|value| (value - extra).max(0.0))
        };
        [
            (
                inner(style.min_width, cb_width, extra_width),
                inner(style.max_width, cb_width, extra_width),
            ),
            (
                inner(style.min_height, cb_height, extra_height),
                inner(style.max_height, cb_height, extra_height),
            ),
        ]
    }

    /// Truncate the grid pools back to before `frame`.
    fn end_grid_frame(&mut self, frame: &GridFrame<'s>) {
        self.ws.grid_tracks.truncate(frame.tracks);
        self.ws.grid_order.truncate(frame.order);
        self.ws.grid_cells.truncate(frame.cells);
        self.ws.grid_items.truncate(frame.items.0);
        self.ws.grid_areas.truncate(frame.areas.0);
        self.ws.grid_names.truncate(frame.names.0);
        self.ws.grid_templates.truncate(frame.templates);
    }

    // ───────────────────────────── the explicit grid and placement ─────────────────────────────

    /// Build a grid: its templates (automatic repeats counted in `inner`, the content box's definite sizes, or in
    /// its limits), its names and areas, its items placed, and its tracks, explicit and implicit.
    fn grid_frame(
        &mut self,
        node: u32,
        children: (usize, usize),
        inner: [Option<f64>; 2],
        limits: [(Option<f64>, Option<f64>); 2],
        gaps: [f64; 2],
    ) -> Result<GridFrame<'s>, PassError> {
        let text = self.grid_text(node);
        let parts = parts(text);
        let templates = self.ws.grid_templates.len();
        let names = self.ws.grid_names.len();
        let mut counts = [0usize; 4];
        let mut fits = [None; 2];
        for axis in 0..2 {
            let list = parts[axis];
            let available = inner[axis].or(limits[axis].1);
            let repetitions = auto_repetitions(list, available, limits[axis].0, gaps[axis]);
            let start = self.ws.grid_templates.len();
            let mut collect = Collect {
                tracks: &mut self.ws.grid_templates,
                names: &mut self.ws.grid_names,
                column: axis == 0,
                offset: offset_in(text, list),
                list,
                base: start,
                repeat: None,
                repetitions,
                fit: None,
                failed: false,
            };
            // The list was checked when the batch was applied.
            let _ = strings::track_list(list, &mut collect);
            if collect.failed {
                return Err(allocation_failed());
            }
            fits[axis] = collect.fit.map(|(first, count)| (first - start, count));
            counts[axis] = self.ws.grid_templates.len() - start;
        }
        for axis in 0..2 {
            let start = self.ws.grid_templates.len();
            let mut sizes = Sizes {
                tracks: &mut self.ws.grid_templates,
                failed: false,
            };
            let _ = strings::auto_tracks(parts[3 + axis], &mut sizes);
            if sizes.failed {
                return Err(allocation_failed());
            }
            counts[2 + axis] = self.ws.grid_templates.len() - start;
        }
        let areas = self.ws.grid_areas.len();
        let list = parts[2];
        let mut collect = Areas {
            areas: &mut self.ws.grid_areas,
            offset: offset_in(text, list),
            list,
            size: (0, 0),
            failed: false,
        };
        let _ = strings::areas(list, &mut collect, &mut self.ws.grid_area_scratch);
        if collect.failed {
            return Err(allocation_failed());
        }
        let (area_rows, area_columns) = collect.size;
        let mut frame = GridFrame {
            node,
            text,
            templates,
            counts,
            explicit: [
                (counts[0] as u32).max(area_columns),
                (counts[1] as u32).max(area_rows),
            ],
            names: (names, self.ws.grid_names.len() - names),
            areas: (areas, self.ws.grid_areas.len() - areas),
            items: (self.ws.grid_items.len(), 0),
            cells: self.ws.grid_cells.len(),
            order: self.ws.grid_order.len(),
            tracks: self.ws.grid_tracks.len(),
            count: [0, 0],
            leading: [0, 0],
        };
        let style = self.style(node);
        self.place_items(
            &mut frame,
            children,
            (style.grid.flow_column, style.grid.dense),
        )?;
        self.build_tracks(&mut frame, fits)?;
        Ok(frame)
    }

    /// Whether line `line` of an axis is named `name` (with `suffix`: an area's `-start` or `-end`).
    fn line_named(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        line: i32,
        name: &str,
        suffix: &str,
    ) -> bool {
        if line < 0 {
            return false;
        }
        let text = frame.text;
        let matches = |found: &str| {
            found.len() == name.len() + suffix.len()
                && found.starts_with(name)
                && found.ends_with(suffix)
        };
        let named = self.ws.grid_names[frame.names.0..frame.names.0 + frame.names.1]
            .iter()
            .any(|entry| {
                entry.column == (axis == 0)
                    && entry.line == line as u32
                    && matches(&text[entry.start as usize..entry.end as usize])
            });
        if named {
            return true;
        }
        // The lines an area names: `<area>-start` and `<area>-end`.
        self.ws.grid_areas[frame.areas.0..frame.areas.0 + frame.areas.1]
            .iter()
            .any(|area| {
                let area_name = &text[area.start as usize..area.end as usize];
                let full = |edge: &str, at: u32| {
                    at == line as u32 && found_is(name, suffix, area_name, edge)
                };
                full("-start", area.lines[axis].0) || full("-end", area.lines[axis].1)
            })
    }

    /// The `count`-th line named `name` from the start (positive) or the end (negative), lines past the explicit
    /// grid counting as named when there are too few (CSS Grid 1 §8.3.1).
    fn nth_named(&self, frame: &GridFrame<'s>, axis: usize, name: &str, count: i32) -> i32 {
        let last = frame.explicit[axis] as i32;
        let mut found = 0;
        if count > 0 {
            for line in 0..=last {
                if self.line_named(frame, axis, line, name, "") {
                    found += 1;
                    if found == count {
                        return line;
                    }
                }
            }
            last + (count - found)
        } else {
            for line in (0..=last).rev() {
                if self.line_named(frame, axis, line, name, "") {
                    found += 1;
                    if found == -count {
                        return line;
                    }
                }
            }
            -(-count - found)
        }
    }

    /// The line a span named `name` reaches from `from`: the `count`-th line so named after it (`forward`) or before
    /// it, lines past the explicit grid on that side counting as named.
    fn span_named(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        name: &str,
        from: i32,
        count: i32,
        forward: bool,
    ) -> i32 {
        let last = frame.explicit[axis] as i32;
        let mut found = 0;
        if forward {
            for line in (from + 1).max(0)..=last {
                if self.line_named(frame, axis, line, name, "") {
                    found += 1;
                    if found == count {
                        return line;
                    }
                }
            }
            from.max(last) + (count - found)
        } else {
            for line in (0..from.min(last + 1)).rev() {
                if self.line_named(frame, axis, line, name, "") {
                    found += 1;
                    if found == count {
                        return line;
                    }
                }
            }
            from.min(0) - (count - found)
        }
    }

    /// An end of an item's placement on its own: a line, a span or automatic.
    fn grid_end(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        line: GridLine,
        name: &str,
        end: bool,
    ) -> End {
        let last = frame.explicit[axis] as i32;
        match line {
            GridLine::Auto => End::Auto,
            GridLine::Line {
                number,
                named: false,
            } => End::Line(if number > 0 {
                number - 1
            } else {
                last + 1 + number
            }),
            GridLine::Line {
                number: 0,
                named: true,
            } => {
                // `<custom-ident>`: an area's edge (`<name>-start`, `<name>-end`), else the first line so named.
                let suffix = if end { "-end" } else { "-start" };
                for line in 0..=last {
                    if self.line_named(frame, axis, line, name, suffix) {
                        return End::Line(line);
                    }
                }
                End::Line(self.nth_named(frame, axis, name, 1))
            }
            GridLine::Line {
                number,
                named: true,
            } => End::Line(self.nth_named(frame, axis, name, number)),
            GridLine::Span { count, named } => End::Span((count.max(1)) as i32, named),
        }
    }

    /// An item's placement in one axis (CSS Grid 1 §8.3): definite lines, or automatic with a span.
    fn grid_axis(
        &self,
        frame: &GridFrame<'s>,
        axis: usize,
        (start, end): (GridLine, GridLine),
        (start_name, end_name): (&str, &str),
    ) -> ((i32, i32), bool) {
        let first = self.grid_end(frame, axis, start, start_name, false);
        let second = self.grid_end(frame, axis, end, end_name, true);
        match (first, second) {
            (End::Line(a), End::Line(b)) => {
                if a == b {
                    ((a, a + 1), false)
                } else {
                    ((a.min(b), a.max(b)), false)
                }
            }
            (End::Line(a), End::Span(count, false)) => ((a, a + count), false),
            (End::Line(a), End::Span(count, true)) => (
                (a, self.span_named(frame, axis, end_name, a, count, true)),
                false,
            ),
            (End::Span(count, false), End::Line(b)) => ((b - count, b), false),
            (End::Span(count, true), End::Line(b)) => (
                (self.span_named(frame, axis, start_name, b, count, false), b),
                false,
            ),
            (End::Line(a), End::Auto) => ((a, a + 1), false),
            (End::Auto, End::Line(b)) => ((b - 1, b), false),
            // Automatic: a span alone (a named span counts as 1).
            (End::Span(count, named), _) | (End::Auto, End::Span(count, named)) => {
                ((0, if named { 1 } else { count }), true)
            }
            (End::Auto, End::Auto) => ((0, 1), true),
        }
    }

    /// Place the in-flow children (CSS Grid 1 §8.5): definite positions first, then those locked to a row (or
    /// column), then the rest at the auto-placement cursor, sparse or dense.
    fn place_items(
        &mut self,
        frame: &mut GridFrame<'s>,
        (child_base, child_count): (usize, usize),
        flow: (bool, bool),
    ) -> Result<(), PassError> {
        let flow_base = self.ws.flow.len();
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            if self.in_flow(child) {
                push(&mut self.ws.flow, (child, index as u32))?;
            }
        }
        self.sort_flow(flow_base);
        let items = self.ws.grid_items.len();
        for flow in flow_base..self.ws.flow.len() {
            let (child, index) = self.ws.flow[flow];
            let style = self.style(child);
            let names = parts(self.grid_text(child));
            let grid = style.grid;
            let (columns, auto_columns) = self.grid_axis(
                frame,
                0,
                (grid.column_start, grid.column_end),
                (names[7], names[8]),
            );
            let (rows, auto_rows) = self.grid_axis(
                frame,
                1,
                (grid.row_start, grid.row_end),
                (names[5], names[6]),
            );
            push(
                &mut self.ws.grid_items,
                GridItem {
                    node: child,
                    index,
                    lines: [columns, rows],
                    automatic: [auto_columns, auto_rows],
                    contributions: [[f64::NAN; 3]; 2],
                    ascent: f64::NAN,
                    shim: 0.0,
                    clamp: [(f64::NAN, 0.0); 2],
                    row_height: f64::NAN,
                },
            )?;
        }
        self.ws.flow.truncate(flow_base);
        let count = self.ws.grid_items.len() - items;
        frame.items = (items, count);
        self.auto_place(frame, flow)
    }
}

/// Whether `name` with `suffix` is an area's edge line, `area` with `edge`.
fn found_is(name: &str, suffix: &str, area: &str, edge: &str) -> bool {
    // `name` + `suffix` == `area` + `edge`, without building either.
    let left = name.len() + suffix.len();
    let right = area.len() + edge.len();
    if left != right {
        return false;
    }
    let joined = |index: usize, first: &str, second: &str| {
        if index < first.len() {
            first.as_bytes()[index]
        } else {
            second.as_bytes()[index - first.len()]
        }
    };
    (0..left).all(|index| joined(index, name, suffix) == joined(index, area, edge))
}

/// The repetitions of a list's automatic repeat in `available` (or at least `minimum`), CSS Grid 1 §7.2.3.2: as many
/// as fit, at least one; 1 when neither is definite.
fn auto_repetitions(list: &str, available: Option<f64>, minimum: Option<f64>, gap: f64) -> u32 {
    struct Measure {
        others: f64,
        other_count: u32,
        repeated: f64,
        repeated_count: u32,
        inside: bool,
        reference: Option<f64>,
    }
    impl TrackSink for Measure {
        fn track(&mut self, size: TrackSize) {
            // Each track as its maximum when that is definite, else as its minimum.
            let fixed = |breadth: Breadth| match breadth {
                Breadth::Length(value) => Some(value),
                Breadth::Percent(value) => {
                    self.reference.map(|reference| reference * value / 100.0)
                }
                _ => None,
            };
            let size = fixed(size.max).or(fixed(size.min)).unwrap_or(0.0);
            if self.inside {
                self.repeated += size;
                self.repeated_count += 1;
            } else {
                self.others += size;
                self.other_count += 1;
            }
        }
        fn repeat(&mut self, count: Repeat) {
            self.inside = matches!(count, Repeat::AutoFill | Repeat::AutoFit);
        }
        fn end_repeat(&mut self) {
            self.inside = false;
        }
    }
    if !list.contains("auto-fill") && !list.contains("auto-fit") {
        return 1;
    }
    let mut measure = Measure {
        others: 0.0,
        other_count: 0,
        repeated: 0.0,
        repeated_count: 0,
        inside: false,
        reference: available.or(minimum),
    };
    let _ = strings::track_list(list, &mut measure);
    if measure.repeated_count == 0 {
        return 1;
    }
    // f(n) = others + n * repeated + (other_count + n * repeated_count - 1) * gap, within `available`.
    let per = measure.repeated + gap * measure.repeated_count as f64;
    let fixed = measure.others + (measure.other_count as f64 - 1.0) * gap;
    let most = (strings::MAX_GRID_LINE / measure.repeated_count).max(1);
    let count = match (available, minimum) {
        (Some(available), _) if per > 0.0 => ((available - fixed) / per).floor(),
        (None, Some(minimum)) if per > 0.0 => ((minimum - fixed) / per).ceil(),
        _ => 1.0,
    };
    (count.max(1.0) as u32).min(most)
}

/// Whether cells of the occupancy grid are taken: `rows` from the grid's first major line, `columns` from its first
/// minor line, cells past the rows held so far free.
fn occupied(cells: &[u8], width: usize, rows: (usize, usize), columns: (usize, usize)) -> bool {
    let held = cells.len() / width.max(1);
    (rows.0..rows.1.min(held))
        .any(|row| (columns.0..columns.1.min(width)).any(|column| cells[row * width + column] != 0))
}

impl<'s, S: LayoutSource> Pass<'s, '_, '_, S> {
    /// Take cells of the occupancy grid (it grows by whole rows).
    fn occupy(
        &mut self,
        base: usize,
        width: usize,
        rows: (usize, usize),
        columns: (usize, usize),
    ) -> Result<(), PassError> {
        while self.ws.grid_cells.len() < base + rows.1 * width {
            push(&mut self.ws.grid_cells, 0)?;
        }
        for row in rows.0..rows.1 {
            for column in columns.0..columns.1.min(width) {
                self.ws.grid_cells[base + row * width + column] = 1;
            }
        }
        Ok(())
    }

    /// Auto-placement (CSS Grid 1 §8.5) in rows (or columns, `flow.0`), sparse (or dense, `flow.1`).
    fn auto_place(
        &mut self,
        frame: &mut GridFrame<'s>,
        (column_flow, dense): (bool, bool),
    ) -> Result<(), PassError> {
        let (items, count) = frame.items;
        let (major, minor) = if column_flow { (0, 1) } else { (1, 0) };
        // The minor axis: the explicit grid, the definite placements and the widest automatic span.
        let (mut lo, mut hi, mut major_lo) = (0i32, frame.explicit[minor] as i32, 0i32);
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[minor] {
                lo = lo.min(entry.lines[minor].0);
                hi = hi.max(entry.lines[minor].1);
            }
            if !entry.automatic[major] {
                major_lo = major_lo.min(entry.lines[major].0);
            }
        }
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.automatic[minor] {
                hi = hi.max(lo + entry.lines[minor].1);
            }
        }
        let width = (hi - lo).max(1) as usize;
        let base = frame.cells;
        let cell =
            |line: (i32, i32), from: i32| ((line.0 - from) as usize, (line.1 - from) as usize);
        // 1. Definite positions.
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[major] && !entry.automatic[minor] {
                let (rows, columns) = (entry.lines[major], entry.lines[minor]);
                self.occupy(base, width, cell(rows, major_lo), cell(columns, lo))?;
            }
        }
        // 2. Locked to a major line: the first free minor place, after the previous ones in that line when sparse.
        let order = self.ws.grid_order.len();
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.automatic[major] || !entry.automatic[minor] {
                continue;
            }
            let rows = entry.lines[major];
            let span = entry.lines[minor].1;
            let mut start = lo;
            if !dense {
                for index in order..self.ws.grid_order.len() {
                    let other = self.ws.grid_items[self.ws.grid_order[index] as usize];
                    if other.lines[major].0 == rows.0 {
                        start = start.max(other.lines[minor].1);
                    }
                }
            }
            let mut column = start;
            while column + span <= hi
                && occupied(
                    &self.ws.grid_cells[base..],
                    width,
                    cell(rows, major_lo),
                    cell((column, column + span), lo),
                )
            {
                column += 1;
            }
            let entry = &mut self.ws.grid_items[item];
            entry.lines[minor] = (column, column + span);
            entry.automatic[minor] = false;
            self.occupy(
                base,
                width,
                cell(rows, major_lo),
                cell((column, column + span), lo),
            )?;
            push(&mut self.ws.grid_order, item as u32)?;
        }
        self.ws.grid_order.truncate(order);
        // 3. The rest, at the cursor.
        let (mut cursor_major, mut cursor_minor) = (major_lo, lo);
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if !entry.automatic[major] {
                continue;
            }
            let major_span = entry.lines[major].1;
            let (row, columns) = if !entry.automatic[minor] {
                let columns = entry.lines[minor];
                if dense {
                    cursor_major = major_lo;
                } else if columns.0 < cursor_minor {
                    cursor_major += 1;
                }
                let mut row = cursor_major;
                while occupied(
                    &self.ws.grid_cells[base..],
                    width,
                    cell((row, row + major_span), major_lo),
                    cell(columns, lo),
                ) {
                    row += 1;
                }
                if !dense {
                    cursor_major = row;
                    cursor_minor = columns.0;
                }
                (row, columns)
            } else {
                let span = entry.lines[minor].1;
                if dense {
                    cursor_major = major_lo;
                    cursor_minor = lo;
                }
                loop {
                    if cursor_minor + span > hi {
                        cursor_major += 1;
                        cursor_minor = lo;
                        continue;
                    }
                    let rows = cell((cursor_major, cursor_major + major_span), major_lo);
                    let columns = cell((cursor_minor, cursor_minor + span), lo);
                    if !occupied(&self.ws.grid_cells[base..], width, rows, columns) {
                        break;
                    }
                    cursor_minor += 1;
                }
                let placed = (cursor_major, (cursor_minor, cursor_minor + span));
                if !dense {
                    cursor_minor += span;
                }
                placed
            };
            let rows = (row, row + major_span);
            let entry = &mut self.ws.grid_items[item];
            entry.lines[major] = rows;
            entry.lines[minor] = columns;
            entry.automatic = [false, false];
            self.occupy(base, width, cell(rows, major_lo), cell(columns, lo))?;
        }
        self.ws.grid_cells.truncate(base);
        Ok(())
    }

    /// The tracks of both axes: the explicit ones and the implicit ones the items reach, before (cycling the auto
    /// tracks backwards) and after the explicit grid; the items' lines become track indexes. An auto-fit repeat's
    /// tracks no item spans stay collapsed.
    fn build_tracks(
        &mut self,
        frame: &mut GridFrame<'s>,
        fits: [Option<(usize, usize)>; 2],
    ) -> Result<(), PassError> {
        let (items, count) = frame.items;
        let template_base = [frame.templates, frame.templates + frame.counts[0]];
        let auto_base = [
            frame.templates + frame.counts[0] + frame.counts[1],
            frame.templates + frame.counts[0] + frame.counts[1] + frame.counts[2],
        ];
        for axis in 0..2 {
            let (mut lo, mut hi) = (0i32, frame.explicit[axis] as i32);
            for item in items..items + count {
                let lines = self.ws.grid_items[item].lines[axis];
                lo = lo.min(lines.0);
                hi = hi.max(lines.1);
            }
            frame.leading[axis] = -lo;
            frame.count[axis] = (hi - lo) as usize;
            let templates = frame.counts[axis] as i32;
            let autos = frame.counts[2 + axis].max(1) as i32;
            for line in lo..hi {
                let source = if (0..templates).contains(&line) {
                    template_base[axis] + line as usize
                } else if line >= templates {
                    auto_base[axis] + ((line - templates) % autos) as usize
                } else {
                    auto_base[axis] + ((autos - (-line % autos)) % autos) as usize
                };
                let track = self.ws.grid_templates[source];
                push(&mut self.ws.grid_tracks, track)?;
            }
        }
        for (axis, fit) in fits.iter().enumerate() {
            let (first, _) = frame.axis(axis);
            if let Some((start, length)) = *fit {
                let start = first + frame.leading[axis] as usize + start;
                for track in &mut self.ws.grid_tracks[start..start + length] {
                    track.collapsed = true;
                }
            }
        }
        for item in items..items + count {
            for axis in 0..2 {
                let (first, _) = frame.axis(axis);
                let lines = &mut self.ws.grid_items[item].lines[axis];
                lines.0 += frame.leading[axis];
                lines.1 += frame.leading[axis];
                let (start, end) = (lines.0 as usize, lines.1 as usize);
                for track in &mut self.ws.grid_tracks[first + start..first + end] {
                    track.collapsed = false;
                }
            }
        }
        Ok(())
    }

    // ───────────────────────────── track sizing ─────────────────────────────

    /// The gutters between an axis's tracks `range` that are not collapsed.
    fn gutters(&self, first: usize, range: (usize, usize), gap: f64) -> f64 {
        let live = self.ws.grid_tracks[first + range.0..first + range.1]
            .iter()
            .filter(|track| !track.collapsed)
            .count();
        gap * live.saturating_sub(1) as f64
    }

    /// An axis's size: its tracks' and the gutters between them.
    fn axis_size(&self, frame: &GridFrame<'s>, axis: usize, gap: f64) -> f64 {
        let (first, count) = frame.axis(axis);
        let tracks: f64 = self.ws.grid_tracks[first..first + count]
            .iter()
            .map(|track| track.base)
            .sum();
        tracks + self.gutters(first, (0, count), gap)
    }

    /// The track sizing algorithm for one axis (CSS Grid 1 §11.3–§11.8), in `space`; `percent` is what percentages
    /// refer to (none: they are `auto`).
    fn size_axis(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        space: Space,
        gaps: [f64; 2],
        percent: Option<f64>,
        depth: usize,
    ) -> Result<(), PassError> {
        let (first, count) = frame.axis(axis);
        let gap = gaps[axis];
        let container = self.style(frame.node);
        let stretch = if axis == 0 {
            container.justify_content == JustifyContent::Stretch
        } else {
            container.align_content == AlignContent::Stretch
        };
        // 1. Initialize (§11.4): fixed sizes, intrinsic ones from 0 and infinity.
        for track in &mut self.ws.grid_tracks[first..first + count] {
            let resolve = |breadth: Breadth| match breadth {
                Breadth::Percent(value) => percent.map_or(Breadth::Auto, |basis| {
                    Breadth::Length(basis * value / 100.0)
                }),
                Breadth::FitContentPercent(value) => percent.map_or(Breadth::MaxContent, |basis| {
                    Breadth::FitContentLength(basis * value / 100.0)
                }),
                other => other,
            };
            track.min = resolve(track.template.min);
            track.max = resolve(track.template.max);
            track.planned = 0.0;
            track.growable = false;
            if track.collapsed {
                track.base = 0.0;
                track.limit = 0.0;
                continue;
            }
            track.base = match track.min {
                Breadth::Length(value) => value,
                _ => 0.0,
            };
            track.limit = match track.max {
                Breadth::Length(value) => value,
                _ => f64::INFINITY,
            };
            if track.limit < track.base {
                track.limit = track.base;
            }
        }
        let (items, item_count) = frame.items;
        let order = self.ws.grid_order.len();
        let crosses_flex = |pass: &Self, item: usize| {
            let lines = pass.ws.grid_items[item].lines[axis];
            pass.ws.grid_tracks[first + lines.0 as usize..first + lines.1 as usize]
                .iter()
                .any(|track| track.flex().is_some())
        };
        // 2–3. Items crossing no flexible track, by span.
        for item in items..items + item_count {
            if !crosses_flex(self, item) {
                push(&mut self.ws.grid_order, item as u32)?;
            }
        }
        {
            let entries = &self.ws.grid_items;
            self.ws.grid_order[order..].sort_unstable_by_key(|&item| {
                let lines = entries[item as usize].lines[axis];
                (lines.1 - lines.0, item)
            });
        }
        let end = self.ws.grid_order.len();
        let span = |pass: &Self, index: usize| {
            let lines = pass.ws.grid_items[pass.ws.grid_order[index] as usize].lines[axis];
            lines.1 - lines.0
        };
        let mut group = order;
        while group < end {
            let mut group_end = group + 1;
            while group_end < end && span(self, group_end) == span(self, group) {
                group_end += 1;
            }
            for step in STEPS {
                if step == Step::IntrinsicMaximums {
                    for track in &mut self.ws.grid_tracks[first..first + count] {
                        track.growable = false;
                    }
                }
                self.distribute(
                    frame,
                    axis,
                    (group, group_end),
                    (step, space),
                    false,
                    gaps,
                    depth,
                )?;
            }
            group = group_end;
        }
        self.ws.grid_order.truncate(order);
        // 4. Items crossing flexible tracks, together: only those tracks' base sizes grow, by their factors.
        for item in items..items + item_count {
            if crosses_flex(self, item) {
                push(&mut self.ws.grid_order, item as u32)?;
            }
        }
        let end = self.ws.grid_order.len();
        if end > order {
            for step in [
                Step::IntrinsicMinimums,
                Step::ContentMinimums,
                Step::MaxContentMinimums,
            ] {
                self.distribute(frame, axis, (order, end), (step, space), true, gaps, depth)?;
            }
        }
        // 5. Growth limits still infinite are the base sizes.
        for track in &mut self.ws.grid_tracks[first..first + count] {
            if track.limit.is_infinite() {
                track.limit = track.base;
            }
        }
        // 6. Maximize (§11.6).
        match space {
            Space::Definite(available) => {
                let free = available - self.axis_size(frame, axis, gap);
                if free > 0.0 {
                    self.grow_bases(first, count, free);
                }
            }
            Space::MaxContent => {
                for track in &mut self.ws.grid_tracks[first..first + count] {
                    track.base = track.limit;
                }
            }
            Space::MinContent => {}
        }
        // 7. Flexible tracks (§11.7).
        let flexible = self.ws.grid_tracks[first..first + count]
            .iter()
            .any(|track| track.flex().is_some() && !track.collapsed);
        if flexible {
            let fraction = match space {
                Space::Definite(available) => self.find_fr(
                    first,
                    (0, count),
                    available - self.gutters(first, (0, count), gap),
                ),
                Space::MinContent => 0.0,
                Space::MaxContent => {
                    let mut fraction = 0.0f64;
                    for track in &self.ws.grid_tracks[first..first + count] {
                        if let Some(factor) = track.flex() {
                            fraction = fraction.max(if factor > 1.0 {
                                track.base / factor
                            } else {
                                track.base
                            });
                        }
                    }
                    for index in order..end {
                        let item = self.ws.grid_order[index] as usize;
                        let contribution = self.contribution(frame, item, axis, 2, gaps, depth)?;
                        let lines = self.ws.grid_items[item].lines[axis];
                        let range = (lines.0 as usize, lines.1 as usize);
                        let room = contribution - self.gutters(first, range, gap);
                        fraction = fraction.max(self.find_fr(first, range, room));
                    }
                    fraction
                }
            };
            for track in &mut self.ws.grid_tracks[first..first + count] {
                if let Some(factor) = track.flex() {
                    track.base = track.base.max(fraction * factor);
                }
            }
        }
        self.ws.grid_order.truncate(order);
        // 8. Stretch auto tracks (§11.8).
        if let (true, Space::Definite(available)) = (stretch, space) {
            let free = available - self.axis_size(frame, axis, gap);
            let autos = self.ws.grid_tracks[first..first + count]
                .iter()
                .filter(|track| track.max == Breadth::Auto && !track.collapsed)
                .count();
            if free > 0.0 && autos > 0 {
                let share = free / autos as f64;
                for track in &mut self.ws.grid_tracks[first..first + count] {
                    if track.max == Breadth::Auto && !track.collapsed {
                        track.base += share;
                    }
                }
            }
        }
        Ok(())
    }

    /// Give `free` to the base sizes, equally, each up to its growth limit (§11.6).
    fn grow_bases(&mut self, first: usize, count: usize, mut free: f64) {
        let open = |track: &GridTrack| !track.collapsed && track.limit - track.base > EPSILON;
        loop {
            let tracks = &mut self.ws.grid_tracks[first..first + count];
            let open_count = tracks.iter().filter(|track| open(track)).count();
            if open_count == 0 || free <= EPSILON {
                return;
            }
            let smallest = tracks
                .iter()
                .filter(|track| open(track))
                .map(|track| track.limit - track.base)
                .fold(f64::INFINITY, f64::min);
            let give = (free / open_count as f64).min(smallest);
            for track in tracks.iter_mut() {
                if open(track) {
                    track.base += give;
                    free -= give;
                }
            }
        }
    }

    /// The size of an `fr` filling `space` with the tracks `range` (§11.7.1): a track a flexible share would leave
    /// below its base size counts as inflexible.
    fn find_fr(&self, first: usize, range: (usize, usize), space: f64) -> f64 {
        let tracks = &self.ws.grid_tracks[first + range.0..first + range.1];
        let mut fraction = f64::INFINITY;
        loop {
            let (mut leftover, mut factors) = (space, 0.0);
            for track in tracks.iter().filter(|track| !track.collapsed) {
                match track.flex() {
                    Some(factor) if fraction * factor >= track.base => factors += factor,
                    _ => leftover -= track.base,
                }
            }
            if factors == 0.0 {
                return 0.0;
            }
            let next = leftover / f64::max(factors, 1.0);
            let changed = tracks.iter().any(|track| {
                track.flex().is_some_and(|factor| {
                    fraction * factor >= track.base && next * factor < track.base
                })
            });
            fraction = next;
            if !changed {
                return fraction.max(0.0);
            }
        }
    }

    /// Distribute the extra space one step of the intrinsic sizing needs (§11.5.1) for the items `group` (indexes of
    /// `grid_order`): to the base sizes or growth limits of the tracks the step affects (only flexible ones, by their
    /// factors, when `flex`), up to their limits, then beyond.
    #[allow(clippy::too_many_arguments)]
    fn distribute(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        group: (usize, usize),
        (step, space_kind): (Step, Space),
        flex: bool,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<(), PassError> {
        let (first, count) = frame.axis(axis);
        let gap = gaps[axis];
        let limits = step.limits();
        for track in &mut self.ws.grid_tracks[first..first + count] {
            track.planned = 0.0;
            track.touched = false;
        }
        let affected = |track: &GridTrack| {
            !track.collapsed && step.affects(track) && (!flex || track.flex().is_some())
        };
        for index in group.0..group.1 {
            let item = self.ws.grid_order[index] as usize;
            let lines = self.ws.grid_items[item].lines[axis];
            let range = (lines.0 as usize, lines.1 as usize);
            let span = (first + range.0, first + range.1);
            if !self.ws.grid_tracks[span.0..span.1].iter().any(affected) {
                continue;
            }
            for track in &mut self.ws.grid_tracks[span.0..span.1] {
                track.touched |= affected(track);
            }
            let scroller = scroll_container(&self.style(self.ws.grid_items[item].node));
            let mut contribution =
                self.contribution(frame, item, axis, step.contribution(), gaps, depth)?;
            // Under a min- or max-content constraint, an intrinsic minimum takes the item's limited min-content
            // contribution: its min-content one within the fixed maximums it spans, at least its minimum one; across
            // flexible tracks, the part beyond its inflexible tracks scaled by their factors (at most 1). Browsers keep
            // a scroll container's minimum (CSS Grid 1 §11.5, as Chromium).
            if step == Step::IntrinsicMinimums
                && !matches!(space_kind, Space::Definite(_))
                && !scroller
            {
                let min_content = self.contribution(frame, item, axis, 1, gaps, depth)?;
                let limited = match self.fixed_limit(first, range, gap) {
                    Some(limit) => min_content.min(limit),
                    None => min_content,
                }
                .max(contribution);
                contribution = if flex {
                    let tracks = &self.ws.grid_tracks[span.0..span.1];
                    let inflexible: f64 = tracks
                        .iter()
                        .filter(|track| track.flex().is_none())
                        .map(|track| track.base)
                        .sum();
                    let factors: f64 = tracks.iter().filter_map(GridTrack::flex).sum();
                    let excess = (limited - inflexible).max(0.0);
                    contribution.max(inflexible + excess * factors.min(1.0))
                } else {
                    limited
                };
            }
            let sizes: f64 = self.ws.grid_tracks[span.0..span.1]
                .iter()
                .map(|track| {
                    if limits && track.limit.is_finite() {
                        track.limit
                    } else {
                        track.base
                    }
                })
                .sum();
            let mut space = contribution - sizes - self.gutters(first, range, gap);
            if space <= 0.0 {
                continue;
            }
            let all_zero = flex
                && self.ws.grid_tracks[span.0..span.1]
                    .iter()
                    .filter(|track| affected(track))
                    .all(|track| track.flex().unwrap_or(0.0) == 0.0);
            let weight = |track: &GridTrack| {
                if flex && !all_zero {
                    track.flex().unwrap_or(0.0)
                } else {
                    1.0
                }
            };
            // Up to the limits: a base size up to its growth limit (a fit-content track's argument), a growth limit
            // not at all unless it is infinitely growable.
            let room = |track: &GridTrack| {
                if limits {
                    if track.growable || track.limit.is_infinite() {
                        f64::INFINITY
                    } else {
                        0.0
                    }
                } else {
                    // A fit-content track's argument caps it only for a scroll container (as Chromium).
                    let cap = match track.max {
                        Breadth::FitContentLength(argument) if scroller => {
                            track.limit.min(argument.max(track.base))
                        }
                        _ => track.limit,
                    };
                    (cap - track.base - track.increase).max(0.0)
                }
            };
            for track in &mut self.ws.grid_tracks[span.0..span.1] {
                track.increase = 0.0;
            }
            loop {
                let tracks = &self.ws.grid_tracks[span.0..span.1];
                let open = |track: &GridTrack| {
                    affected(track) && room(track) > EPSILON && weight(track) > 0.0
                };
                let total: f64 = tracks.iter().filter(|track| open(track)).map(weight).sum();
                if total <= 0.0 || space <= EPSILON {
                    break;
                }
                let smallest = tracks
                    .iter()
                    .filter(|track| open(track))
                    .map(|track| room(track) / weight(track))
                    .fold(f64::INFINITY, f64::min);
                let unit = (space / total).min(smallest);
                if !(unit > 0.0 && unit.is_finite()) {
                    break;
                }
                for track in &mut self.ws.grid_tracks[span.0..span.1] {
                    if open(track) {
                        let amount = unit * weight(track);
                        track.increase += amount;
                        space -= amount;
                    }
                }
            }
            // Beyond the limits: to the tracks whose maximum is intrinsic too (max-content for max-content
            // contributions), else to every affected one; for a growth limit step, to every affected one.
            if space > EPSILON {
                let beyond = |track: &GridTrack| match step {
                    Step::IntrinsicMinimums | Step::ContentMinimums => track.intrinsic_max(),
                    Step::MaxContentMinimums => track.max_content_max(),
                    _ => true,
                };
                let special = !flex
                    && self.ws.grid_tracks[span.0..span.1]
                        .iter()
                        .any(|track| affected(track) && beyond(track));
                let target = |track: &GridTrack| affected(track) && (!special || beyond(track));
                let total: f64 = self.ws.grid_tracks[span.0..span.1]
                    .iter()
                    .filter(|track| target(track))
                    .map(weight)
                    .sum();
                if total > 0.0 {
                    for track in &mut self.ws.grid_tracks[span.0..span.1] {
                        if target(track) {
                            track.increase += space * weight(track) / total;
                        }
                    }
                }
            }
            for track in &mut self.ws.grid_tracks[span.0..span.1] {
                track.planned = track.planned.max(track.increase);
            }
        }
        for track in &mut self.ws.grid_tracks[first..first + count] {
            if limits {
                if track.touched && track.limit.is_infinite() {
                    track.limit = track.base + track.planned;
                    track.growable = step == Step::IntrinsicMaximums;
                } else if track.planned > 0.0 {
                    track.limit += track.planned;
                }
                if let Breadth::FitContentLength(argument) = track.max
                    && track.limit.is_finite()
                {
                    track.limit = track.limit.min(argument.max(track.base));
                }
            } else {
                track.base += track.planned;
                if track.limit.is_finite() && track.limit < track.base {
                    track.limit = track.base;
                }
            }
        }
        Ok(())
    }

    /// The tracks `range`'s fixed maximums and the gutters between them, when they all have one.
    fn fixed_limit(&self, first: usize, range: (usize, usize), gap: f64) -> Option<f64> {
        let mut limit = 0.0;
        for track in &self.ws.grid_tracks[first + range.0..first + range.1] {
            match track.max {
                Breadth::Length(value) => limit += value,
                _ => return None,
            }
        }
        Some(limit + self.gutters(first, range, gap))
    }

    /// An item's area in an axis from its tracks' sizes (before they are placed): its tracks' sizes and the gutters
    /// between them.
    fn area_size(&self, frame: &GridFrame<'s>, entry: GridItem, axis: usize, gap: f64) -> f64 {
        let (first, _) = frame.axis(axis);
        let lines = entry.lines[axis];
        let range = (lines.0 as usize, lines.1 as usize);
        let tracks: f64 = self.ws.grid_tracks[first + range.0..first + range.1]
            .iter()
            .map(|track| track.base)
            .sum();
        tracks + self.gutters(first, range, gap)
    }

    /// An item's contribution to an axis (`kind`: its minimum, min-content or max-content one, margin box), kept once
    /// asked. Its row contributions are its height laid out at its columns' width.
    fn contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        axis: usize,
        kind: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let value = self.raw_contribution(frame, item, axis, kind, gaps, depth)?;
        // A baseline-aligned item takes the room its shim moves it down by; an automatic minimum is clamped after.
        let entry = self.ws.grid_items[item];
        let value = if axis == 1 { value + entry.shim } else { value };
        let (limit, floor) = entry.clamp[axis];
        let shim = if axis == 1 { entry.shim } else { 0.0 };
        Ok(if kind == 0 && !limit.is_nan() {
            value.min(limit.max(floor + shim))
        } else {
            value
        })
    }

    /// [`Self::contribution`] without the baseline shim, kept once asked.
    fn raw_contribution(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        axis: usize,
        kind: usize,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<f64, PassError> {
        let entry = self.ws.grid_items[item];
        let cached = entry.contributions[axis][kind];
        if !cached.is_nan() {
            return Ok(cached);
        }
        let style = self.style(entry.node);
        let preferred = if axis == 0 { style.width } else { style.height };
        let value = if kind == 0 && matches!(preferred, Length::Points(_)) {
            // A definite preferred size: the minimum contribution is the min-content one (§6.6).
            self.raw_contribution(frame, item, axis, 1, gaps, depth)?
        } else if kind == 0 {
            // The minimum contribution: its minimum size; with an automatic one (not a scroll container), its
            // content's, when it spans an auto-minimum track and no flexible one beside others (§6.6).
            let minimum = if axis == 0 {
                style.min_width
            } else {
                style.min_height
            };
            let reference = (axis == 1).then(|| self.area_size(frame, entry, 0, gaps[0]));
            let margins = style.margin.resolve(reference);
            let outer = if axis == 0 {
                margins.horizontal()
            } else {
                margins.vertical()
            };
            if !minimum.is_auto() {
                let extra = extra_of(&style, axis == 0, reference);
                dimension(minimum, None, extra, &style).unwrap_or(0.0) + outer
            } else if scroll_container(&style) {
                outer
            } else {
                let (first, _) = frame.axis(axis);
                let lines = entry.lines[axis];
                let tracks =
                    &self.ws.grid_tracks[first + lines.0 as usize..first + lines.1 as usize];
                let spans_auto = tracks.iter().any(|track| track.min == Breadth::Auto);
                let spans_flex = tracks.iter().any(|track| track.flex().is_some());
                if !spans_auto || (tracks.len() > 1 && spans_flex) {
                    outer
                } else {
                    // Its content-based minimum, within the fixed maximums it spans (§6.6), never below its own
                    // padding and border (clamped by `contribution`, after any shim).
                    let range = (lines.0 as usize, lines.1 as usize);
                    if let Some(limit) = self.fixed_limit(first, range, gaps[axis]) {
                        let floor = outer + extra_of(&style, axis == 0, reference);
                        self.ws.grid_items[item].clamp[axis] = (limit, floor);
                    }
                    self.raw_contribution(frame, item, axis, 1, gaps, depth)?
                }
            }
        } else if axis == 0 {
            let margins = style.margin.resolve(None);
            let height = (!entry.row_height.is_nan()).then_some(entry.row_height);
            self.intrinsic(entry.node, depth + 1, true, kind == 1, None, height)?
                + margins.horizontal()
        } else {
            let width = self.area_size(frame, entry, 0, gaps[0]);
            let record = self.item_record(frame, item, width, None, depth)?;
            let margins = style.margin.resolve(Some(width));
            self.ws.records[record as usize].height + margins.vertical()
        };
        self.ws.grid_items[item].contributions[axis][kind] = value;
        Ok(value)
    }

    /// Where line `line` (a track index; `count` is past the last track) starts a span and where it ends one, in the
    /// content box: the start of its track after it, the end of its track before it (the gutters stay out).
    fn line_start(&self, first: usize, count: usize, line: usize) -> f64 {
        match self.ws.grid_tracks[first..first + count].get(line) {
            Some(track) => track.position,
            None => count.checked_sub(1).map_or(0.0, |last| {
                let track = self.ws.grid_tracks[first + last];
                track.position + track.base
            }),
        }
    }

    fn line_end(&self, first: usize, count: usize, line: usize) -> f64 {
        match line.checked_sub(1) {
            Some(before) if before < count => {
                let track = self.ws.grid_tracks[first + before];
                track.position + track.base
            }
            _ => self.ws.grid_tracks[first..first + count]
                .first()
                .map_or(0.0, |track| track.position),
        }
    }

    /// The absolutely positioned children of a grid that contains them (CSS Grid 1 §9): each in the area its lines
    /// name, an `auto` line (or one past the grid's lines) the padding edge; its static position in that area, as
    /// its self-alignment places it.
    fn grid_absolute(
        &mut self,
        frame: &GridFrame<'s>,
        depth: usize,
        (child_base, child_count, result_base): (usize, usize, usize),
        (width, height): (f64, f64),
        padding: Edges,
        gutters: (f64, f64),
    ) -> Result<(), PassError> {
        let style = self.style(frame.node);
        let padding_box = [
            (width - style.border.horizontal() - gutters.0).max(0.0),
            (height - style.border.vertical() - gutters.1).max(0.0),
        ];
        for index in 0..child_count {
            let child = self.ws.children[child_base + index];
            let child_style = self.style(child);
            if child_style.position != Position::Absolute || child_style.display == Display::None {
                continue;
            }
            let names = parts(self.grid_text(child));
            let grid = child_style.grid;
            let mut area = [(0.0, padding_box[0]), (0.0, padding_box[1])];
            for (axis, (lines, line_names)) in [
                ((grid.column_start, grid.column_end), (names[7], names[8])),
                ((grid.row_start, grid.row_end), (names[5], names[6])),
            ]
            .into_iter()
            .enumerate()
            {
                let start = self.grid_end(frame, axis, lines.0, line_names.0, false);
                let end = self.grid_end(frame, axis, lines.1, line_names.1, true);
                let (a, b) = match (start, end) {
                    (End::Line(a), End::Line(b)) if a == b => (Some(a), Some(a + 1)),
                    (End::Line(a), End::Line(b)) => (Some(a.min(b)), Some(a.max(b))),
                    (End::Line(a), End::Span(count, false)) => (Some(a), Some(a + count)),
                    (End::Line(a), End::Span(count, true)) => (
                        Some(a),
                        Some(self.span_named(frame, axis, line_names.1, a, count, true)),
                    ),
                    (End::Span(count, false), End::Line(b)) => (Some(b - count), Some(b)),
                    (End::Span(count, true), End::Line(b)) => (
                        Some(self.span_named(frame, axis, line_names.0, b, count, false)),
                        Some(b),
                    ),
                    (End::Line(a), _) => (Some(a), None),
                    (_, End::Line(b)) => (None, Some(b)),
                    _ => (None, None),
                };
                let (first, count) = frame.axis(axis);
                let leading = frame.leading[axis];
                let line = |line: Option<i32>| {
                    line.map(|line| line + leading)
                        .filter(|line| (0..=count as i32).contains(line))
                        .map(|line| line as usize)
                };
                let start_padding = if axis == 0 { padding.left } else { padding.top };
                let from = line(a).map_or(0.0, |line| {
                    start_padding + self.line_start(first, count, line)
                });
                let to = line(b).map_or(padding_box[axis], |line| {
                    start_padding + self.line_end(first, count, line)
                });
                area[axis] = (from, (to - from).max(0.0));
            }
            let static_frame = StaticFrame {
                x: 0.0,
                y: 0.0,
                width: area[0].1,
                height: area[1].1,
                block_y: None,
            };
            let (record, x, y, margins) =
                self.absolute_box(child, depth, area[0].1, area[1].1, &style, static_frame)?;
            let laid_out = self.ws.records[record as usize];
            let placed = self.push_record(BoxRecord {
                x: style.border.left + area[0].0 + x,
                y: style.border.top + area[1].0 + y,
                margins,
                ..laid_out
            })?;
            self.ws.results[result_base + index] = placed;
        }
        Ok(())
    }

    /// Whether an item's width follows its rows' height: a ratio and a percentage height.
    fn width_follows_rows(&self, frame: &GridFrame<'s>) -> bool {
        let (items, count) = frame.items;
        self.ws.grid_items[items..items + count]
            .iter()
            .any(|entry| {
                let style = self.style(entry.node);
                style.aspect_ratio.is_some() && percent_of_height(&style)
            })
    }

    /// Give the items whose widths follow their rows' height that height, forgetting their column contributions;
    /// whether there is any.
    fn rows_known(&mut self, frame: &GridFrame<'s>, gaps: [f64; 2]) -> bool {
        let (items, count) = frame.items;
        let mut any = false;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            let style = self.style(entry.node);
            if style.aspect_ratio.is_some() && percent_of_height(&style) {
                let height = self.area_size(frame, entry, 1, gaps[1]);
                let entry = &mut self.ws.grid_items[item];
                entry.row_height = height;
                entry.contributions[0] = [f64::NAN; 3];
                any = true;
            }
        }
        any
    }

    /// Forget every item's row contributions and baseline (their widths changed).
    fn forget_rows(&mut self, frame: &GridFrame<'s>) {
        let (items, count) = frame.items;
        for entry in &mut self.ws.grid_items[items..items + count] {
            entry.contributions[1] = [f64::NAN; 3];
            entry.ascent = f64::NAN;
            entry.shim = 0.0;
            entry.clamp[1] = (f64::NAN, 0.0);
        }
    }

    /// Baseline alignment (CSS Grid 1 §10.6, §11.5 step 1): the items `align-self: baseline` aligns, laid out at
    /// their columns' width, share their first row's baseline (the largest of their ascents: margin and first
    /// baseline, else border box bottom); each one's shim is how far that is below its own.
    fn baseline_shims(
        &mut self,
        frame: &GridFrame<'s>,
        gaps: [f64; 2],
        depth: usize,
    ) -> Result<(), PassError> {
        let container = self.style(frame.node);
        let (items, count) = frame.items;
        let mut any = false;
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            let style = self.style(entry.node);
            if alignment(&container, &style) != Align::Baseline
                || auto_count(&style.margin, false) > 0
            {
                continue;
            }
            any = true;
            let width = self.area_size(frame, entry, 0, gaps[0]);
            let record = self.item_record(frame, item, width, None, depth)?;
            let laid = self.ws.records[record as usize];
            let margins = style.margin.resolve(Some(width));
            self.ws.grid_items[item].ascent =
                margins.top + laid.first_baseline().unwrap_or(laid.height);
        }
        if !any {
            return Ok(());
        }
        for item in items..items + count {
            let entry = self.ws.grid_items[item];
            if entry.ascent.is_nan() {
                continue;
            }
            let shared = self.ws.grid_items[items..items + count]
                .iter()
                .filter(|other| other.lines[1].0 == entry.lines[1].0 && !other.ascent.is_nan())
                .map(|other| other.ascent)
                .fold(f64::NEG_INFINITY, f64::max);
            self.ws.grid_items[item].shim = shared - entry.ascent;
        }
        Ok(())
    }

    // ───────────────────────────── alignment and the items ─────────────────────────────

    /// Place an axis's tracks in `space` (§10.5): `justify-content` or `align-content` distributes what they leave.
    fn align_tracks(
        &mut self,
        frame: &GridFrame<'s>,
        axis: usize,
        space: f64,
        gap: f64,
        alignment: Distribute,
    ) {
        let (first, count) = frame.axis(axis);
        let free = space - self.axis_size(frame, axis, gap);
        let live = self.ws.grid_tracks[first..first + count]
            .iter()
            .filter(|track| !track.collapsed)
            .count();
        let (start, between) = distribution(alignment, free, live);
        let mut position = start;
        let mut started = false;
        for track in &mut self.ws.grid_tracks[first..first + count] {
            if track.collapsed {
                track.position = position;
                continue;
            }
            if started {
                position += gap + between;
            }
            started = true;
            track.position = position;
            position += track.base;
        }
    }

    /// An item's area in an axis once its tracks are placed: its start in the content box and its size.
    fn area(&self, frame: &GridFrame<'s>, entry: GridItem, axis: usize) -> (f64, f64) {
        let (first, _) = frame.axis(axis);
        let lines = entry.lines[axis];
        let start = self.ws.grid_tracks[first + lines.0 as usize];
        let end = self.ws.grid_tracks[first + lines.1 as usize - 1];
        (start.position, end.position + end.base - start.position)
    }

    /// Lay an item out for an area `width` wide (and `height` high once rows are sized): stretched when its
    /// self-alignment stretches and its size is automatic, else at fit-content in the area's width.
    fn item_record(
        &mut self,
        frame: &GridFrame<'s>,
        item: usize,
        width: f64,
        height: Option<f64>,
        depth: usize,
    ) -> Result<u32, PassError> {
        let entry = self.ws.grid_items[item];
        let container = self.style(frame.node);
        let style = self.style(entry.node);
        let margins = style.margin.resolve(Some(width));
        let available = (width - margins.horizontal()).max(0.0);
        let justify = justification(&container, &style);
        let stretch_width = style.width.is_auto()
            && style.aspect_ratio.is_none()
            && auto_count(&style.margin, true) == 0
            && matches!(
                justify.value,
                Justify::Auto | Justify::Normal | Justify::Stretch
            );
        let forced_width = if stretch_width {
            Some(available)
        } else if style.width.is_auto() {
            let max = self.intrinsic(entry.node, depth + 1, true, false, Some(width), height)?;
            let min = self.intrinsic(entry.node, depth + 1, true, true, Some(width), height)?;
            Some(max.min(available.max(min)))
        } else {
            None
        };
        let forced_height = match height {
            Some(height)
                if style.height.is_auto()
                    && style.aspect_ratio.is_none()
                    && auto_count(&style.margin, false) == 0
                    && alignment(&container, &style) == Align::Stretch =>
            {
                Some((height - margins.vertical()).max(0.0))
            }
            _ => None,
        };
        self.compute(
            entry.node,
            depth + 1,
            Some(width),
            height,
            forced_width,
            forced_height,
            Some(available),
            None,
            false,
            false,
        )
    }

    /// Where an item laid out in its area goes in it: auto margins take the free room, else its `justify-self` and
    /// `align-self` (start, end, center; stretched items already fill their area).
    fn self_alignment(
        &self,
        container: &Style,
        style: &Style,
        (width, height): (f64, f64),
        laid: &BoxRecord,
        margins: Edges,
    ) -> (f64, f64) {
        let free_x = width - laid.width - margins.horizontal();
        let free_y = height - laid.height - margins.vertical();
        let by_margins =
            |start: Length, end: Length, free: f64| match (start.is_auto(), end.is_auto()) {
                (true, true) => Some(free.max(0.0) / 2.0),
                (true, false) => Some(free.max(0.0)),
                (false, true) => Some(0.0),
                (false, false) => None,
            };
        let dx = by_margins(style.margin.left, style.margin.right, free_x).unwrap_or_else(|| {
            let justify = justification(container, style);
            let offset = match justify.value {
                Justify::End => free_x,
                Justify::Center => free_x / 2.0,
                _ => 0.0,
            };
            if justify.safe && free_x < 0.0 {
                0.0
            } else {
                offset
            }
        });
        let dy = by_margins(style.margin.top, style.margin.bottom, free_y).unwrap_or_else(|| {
            match alignment(container, style) {
                Align::FlexEnd => free_y,
                Align::Center => free_y / 2.0,
                _ => 0.0,
            }
        });
        (dx, dy)
    }
}
