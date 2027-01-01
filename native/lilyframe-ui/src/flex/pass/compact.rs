//! What an era's pools hold for nothing, taken out between two layouts. Each layout leaves behind it the records and the
//! cached answers of the boxes it computed again, and the era ended once the pools held three times what its first layout
//! made: everything was dropped, and the next layout computed the whole tree (a table of 6 000 rows, one cell changed at
//! a time, stopped for its 42 000 boxes at every sixth change). Now what the next layouts can still take up is moved down
//! in its pools, and the era goes on; it ends when that is too much itself (a tree that grew).
//!
//! Every pool keeps its order, so the lists sorted by a pool's indices (`line_rooms`, the painter's tables) stay sorted,
//! and an index only goes down: all is moved in place.

use super::*;

/// Which entries of a pool are kept, and how far down each goes.
#[derive(Default)]
struct Kept {
    bits: Vec<u64>,
    /// By word of `bits`: how many are kept before it.
    before: Vec<u32>,
    len: usize,
}

impl Kept {
    /// None of `len` entries kept yet; false when there is no room to say so. (`len` itself may be kept too: a box
    /// without children has its list where the next one starts, at the end for the last.)
    fn start(&mut self, len: usize) -> bool {
        let words = len / 64 + 1;
        self.bits.clear();
        self.before.clear();
        if self.bits.try_reserve(words).is_err() || self.before.try_reserve(words).is_err() {
            return false;
        }
        self.bits.resize(words, 0);
        self.len = len;
        true
    }

    /// Keeps an entry; false when it was already, or is none of the pool's.
    fn keep(&mut self, index: u32) -> bool {
        let (word, bit) = (index as usize / 64, 1u64 << (index % 64));
        if index as usize > self.len || self.bits[word] & bit != 0 {
            return false;
        }
        self.bits[word] |= bit;
        true
    }

    fn has(&self, index: u32) -> bool {
        self.bits.get(index as usize / 64).is_some_and(|word| word & (1 << (index % 64)) != 0)
    }

    fn count(&self) -> usize {
        self.bits.iter().map(|word| word.count_ones() as usize).sum()
    }

    /// Every entry to keep is known: `to` may be asked.
    fn settle(&mut self) {
        let mut before = 0;
        self.before.clear();
        self.before.extend(self.bits.iter().map(|word| {
            let here = before;
            before += word.count_ones();
            here
        }));
    }

    /// Where a kept entry goes; [`NONE`] for one that is not (and for [`NONE`]).
    fn to(&self, index: u32) -> u32 {
        if !self.has(index) {
            return NONE;
        }
        let word = index as usize / 64;
        self.before[word] + (self.bits[word] & ((1 << (index % 64)) - 1)).count_ones()
    }

    /// The kept entries, in their order.
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.bits.iter().enumerate().flat_map(|(at, &word)| {
            let rest = |word: u64| (word != 0).then_some(word);
            std::iter::successors(rest(word), move |&word| rest(word & (word - 1))).map(move |word| at * 64 + word.trailing_zeros() as usize)
        })
    }
}

/// What a compaction works in, kept with the workspace from one to the next (`Workspace::forget_compaction`).
#[derive(Default)]
pub(super) struct Compaction {
    records: Kept,
    children: Kept,
    /// Where the children's lists of the kept boxes start, an empty list's too: what the painter's tables are by.
    starts: Kept,
    variants: Kept,
    layouts: Kept,
    intrinsics: Kept,
    collapses: Kept,
    baselines: Kept,
    /// Of a list that a painter's table holds the entries of.
    held: Kept,
    committed: Vec<(u32, u32)>,
    walk: Vec<u32>,
}

#[cfg(test)]
thread_local! {
    /// By pool, how many entries the compactions of this thread's documents left in it.
    pub(crate) static MOVED: std::cell::RefCell<std::collections::BTreeMap<&'static str, usize>> = const { std::cell::RefCell::new(std::collections::BTreeMap::new()) };
}

/// How many of a node's cached layouts and sizes are kept: all of them, or the newest when that is too much. (A box whose
/// container is dragged wider is given others at each layout, none of which is asked for again.)
const NEWEST: [usize; 2] = [usize::MAX, 3];

fn variant_of(node: u32) -> Option<u32> {
    (node & VARIANT != 0 && node < SAME).then_some(node & !VARIANT)
}

fn slide<T: Copy>(pool: &mut Pool<T>, kept: &Kept, moved: impl Fn(T) -> T) {
    let mut next = 0;
    for from in kept.iter() {
        pool[next] = moved(pool[from]);
        next += 1;
    }
    pool.truncate(next);
}

/// The pools of an era, each with what is in it by `$what`: those of the layouts, and the painter's tables with what they
/// hold. (`verify_links` names every field of the workspace: one added there is to be added here.)
macro_rules! of_each_pool {
    ($ws:expr, $what:expr) => {
        [
            $what($ws.records.len(), size_of::<BoxRecord>()),
            $what($ws.record_children.len(), size_of::<u32>()),
            $what($ws.variants.len(), size_of::<VariantRecord>()),
            $what($ws.layout_entries.len(), size_of::<LayoutEntry>()),
            $what($ws.intrinsic_entries.len(), size_of::<IntrinsicEntry>()),
            $what($ws.collapses.len(), size_of::<Collapse>()),
            $what($ws.last_baselines.len(), size_of::<f64>()),
            $what($ws.measures.len(), size_of::<MeasureEntry>()),
            $what($ws.line_rooms.len(), size_of::<LineRoom>()),
            $what($ws.held_layouts.len(), size_of::<HeldLayout>()),
            $what($ws.top_cells.len(), size_of::<(u32, u32)>()),
            $what($ws.contained_areas.len(), size_of::<multicol::ContainedArea>()),
            $what($ws.float_lines.len(), size_of::<float::FloatLines>()),
            $what($ws.float_rooms.len(), size_of::<float::Room>()),
            $what($ws.line_sets.len(), size_of::<multicol::LineSet>()),
            $what($ws.run_extents.len(), size_of::<multicol::RunExtent>()),
            $what($ws.line_boxes.len(), size_of::<[f64; 3]>()),
            $what($ws.grid_rows.len(), size_of::<multicol::GridRows>()),
            $what($ws.row_areas.len(), size_of::<multicol::RowArea>()),
            $what($ws.column_lines.len(), size_of::<multicol::ColumnLines>()),
            $what($ws.column_runs.len(), size_of::<multicol::ColumnRun>()),
            $what($ws.column_shifts.len(), size_of::<multicol::LineShift>()),
            $what($ws.column_rows.len(), size_of::<multicol::ColumnRows>()),
            $what($ws.row_boxes.len(), size_of::<[f64; 3]>()),
            $what($ws.inline_blocks.len(), size_of::<inline_run::InlineBlock>()),
            $what($ws.box_fragments.len(), size_of::<multicol::BoxFragments>()),
            $what($ws.fragment_runs.len(), size_of::<multicol::FragmentRun>()),
        ]
        .into_iter()
        .sum::<usize>()
    };
}

/// The painter's tables whose entries are by where their box's children start.
macro_rules! painter_tables {
    ($ws:expr, $each:ident) => {
        $each!($ws.float_lines);
        $each!($ws.line_sets);
        $each!($ws.run_extents);
        $each!($ws.grid_rows);
        $each!($ws.column_lines);
        $each!($ws.column_runs);
        $each!($ws.column_rows);
        $each!($ws.inline_blocks);
        $each!($ws.box_fragments);
    };
}

/// How many entries of its list one of a painter's table holds, from its `start`.
trait Holds {
    fn holds(&self) -> u32;
}

macro_rules! holds {
    ($($table:ty: |$of:ident| $holds:expr;)*) => {
        $(impl Holds for $table {
            fn holds(&self) -> u32 {
                let $of = self;
                $holds
            }
        })*
    };
}

holds! {
    float::FloatLines: |lines| lines.count;
    multicol::LineSet: |lines| lines.count;
    multicol::RunExtent: |run| run.count;
    multicol::GridRows: |rows| rows.count + rows.empty;
    multicol::ColumnLines: |lines| lines.count;
    multicol::ColumnRun: |run| run.count;
    multicol::ColumnRows: |rows| rows.count;
    multicol::BoxFragments: |fragments| fragments.count;
}

/// The lists where the entries of these tables have what they hold ([`Holds`]), each with its tables.
macro_rules! held_lists {
    ($ws:expr, $each:ident) => {
        $each!($ws.float_rooms, $ws.float_lines);
        $each!($ws.line_boxes, $ws.line_sets, $ws.run_extents);
        $each!($ws.row_areas, $ws.grid_rows);
        $each!($ws.column_shifts, $ws.column_lines, $ws.column_runs);
        $each!($ws.row_boxes, $ws.column_rows);
        $each!($ws.fragment_runs, $ws.box_fragments);
    };
}

impl Workspace {
    /// What the era's pools hold, all together: in bytes, and in entries.
    pub(super) fn held(&self) -> [usize; 2] {
        [of_each_pool!(self, |len: usize, size: usize| len * size), of_each_pool!(self, |len: usize, _| len)]
    }

    /// What an era may hold that opened with what the pools hold now, in bytes and in entries: for each pool `ERA_FACTOR`
    /// times that and its slack.
    pub(super) fn era_limit(&self, slack: usize) -> [usize; 2] {
        let most = |len: usize| ERA_FACTOR * len + pool_slack(len, slack);
        let variants = pool_slack(self.variants.len(), slack);
        let fewer = variants - variant_slack(variants).min(variants);
        [
            of_each_pool!(self, |len: usize, size: usize| most(len) * size) - fewer * size_of::<VariantRecord>(),
            of_each_pool!(self, |len: usize, _| most(len)) - fewer,
        ]
    }

    /// Whether the era's pools hold more than they may, all together: a few entries more of a small one weigh nothing.
    /// The era ends at its next layout, unless `compact` is done before.
    pub(crate) fn outgrown(&self) -> bool {
        self.hold_over(|baseline| self.most_held(baseline))
    }

    /// Whether they hold enough for `compact` to be tried before the next layout.
    pub(crate) fn full(&self) -> bool {
        self.hold_over(|baseline| {
            let most = self.most_held(baseline);
            std::array::from_fn(|of| baseline.full[of].min(most[of]))
        })
    }

    /// What the era may hold now, in bytes and in entries: what it might when it began, and for each box the tree has over
    /// what it had then, `ERA_FACTOR` times what one of those held, `MOST_A_BOX` at most. (It stayed that of the first
    /// layout: a page made by pieces was laid out whole again each time it had grown threefold.) A tree that shrinks back
    /// may hold less at once.
    fn most_held(&self, baseline: Baseline) -> [usize; 2] {
        let more = baseline.grown.min(self.live_nodes).saturating_sub(baseline.nodes);
        let a_box = |of: usize| baseline.held[of].checked_div(baseline.nodes).unwrap_or(0).min(MOST_A_BOX[of]);
        std::array::from_fn(|of| baseline.limit[of] + ERA_FACTOR * more * a_box(of))
    }

    /// The tree has `boxes` now: true when that is the most it had in this era. A compaction is tried at two thirds of what
    /// it may hold then.
    fn grow(&mut self, boxes: usize) -> bool {
        let boxes = boxes.min(self.live_nodes);
        let Some(mut baseline) = self.baseline.filter(|baseline| boxes > baseline.grown) else { return false };
        baseline.grown = boxes;
        let most = self.most_held(baseline);
        baseline.full = std::array::from_fn(|of| baseline.full[of].max(most[of] / 3 * 2));
        self.baseline = Some(baseline);
        true
    }

    fn hold_over(&self, most: impl Fn(Baseline) -> [usize; 2]) -> bool {
        let fragments = multicol::RUN_PASSES_AN_ERA * multicol::run_budget(self.sources.len());
        let over = |baseline: Baseline| std::iter::zip(self.held(), most(baseline)).any(|(held, most)| held > most);
        self.baseline.is_some_and(over) || self.fragment_runs.len() > fragments
    }

    /// What the era's pools hold, and may hold.
    #[cfg(test)]
    pub(crate) fn era_holds(&self) -> ([usize; 2], [usize; 2]) {
        (self.held(), self.baseline.map_or([usize::MAX; 2], |baseline| self.most_held(baseline)))
    }

    /// Between layouts: what nothing reaches any more taken out of the era's pools, the others moved down. Reached: the
    /// cached layouts and sizes of the nodes (`SourceSlots`, the variants' too), the committed boxes (`committed`: where
    /// the children of each start and how many they are, by its layout identity in this era), and what all these hold.
    /// The next layouts are what they would have been. True when that was done: the era has another number, and the
    /// layout identities of the one before are to be renamed (`moved_children`).
    ///
    /// Not at rest, when two thirds of what the era may hold are still reached, it is left to end once it holds the rest: a
    /// layout then drops everything, and what the next era may hold follows the tree's size again. (Otherwise the next
    /// compaction comes a third later.) At rest, it is worth it for an eighth and a chunk of records.
    pub(crate) fn compact(&mut self, committed: impl Iterator<Item = (u32, u32)>, at_rest: bool) -> bool {
        if self.records.len() == 0 {
            return false;
        }
        let mut scratch = std::mem::take(&mut self.compaction);
        scratch.committed.clear();
        scratch.committed.extend(committed);
        if self.grow(scratch.committed.len()) && !at_rest && !self.full() {
            self.compaction = scratch;
            return false;
        }
        let tries: &[usize] = if at_rest { &NEWEST[..1] } else { &NEWEST[..] };
        #[cfg(test)]
        let tries: &[usize] = if crate::retained::test_rest() == Some("few") { &[1] } else { tries };
        let done = tries.iter().any(|&newest| self.reach(&mut scratch, newest) && self.worth(&scratch, at_rest));
        let left = if done { self.left(&scratch) } else { [usize::MAX; 2] };
        let most = self.baseline.map_or([0; 2], |baseline| self.most_held(baseline));
        if let Some(baseline) = self.baseline.as_mut().filter(|_| done || !at_rest) {
            baseline.full = std::array::from_fn(|of| left[of].saturating_add(most[of] / 3).min(most[of]));
        }
        if done {
            for kept in [&mut scratch.records, &mut scratch.children, &mut scratch.starts, &mut scratch.variants, &mut scratch.layouts, &mut scratch.intrinsics, &mut scratch.collapses, &mut scratch.baselines] {
                kept.settle();
            }
            self.slide_all(&mut scratch);
            self.patches.forget();
            // (What was kept by an identity of before is not taken for one given since.)
            let before = self.era;
            self.era = before.wrapping_add(1);
            if self.committed_era == Some(before) {
                self.committed_era = Some(self.era);
            }
            #[cfg(test)]
            self.verify_links();
        }
        self.compaction = scratch;
        done
    }

    /// After `compact`: where the children's list of a committed box went, by where it was.
    pub(crate) fn moved_children(&self, children: u32) -> u32 {
        self.compaction.children.to(children)
    }

    /// What a compaction works in given back.
    pub(crate) fn forget_compaction(&mut self) {
        self.compaction = Compaction::default();
    }

    /// Finds what is reached, by each node's `newest` answers. False when there is no room to.
    fn reach(&self, scratch: &mut Compaction, newest: usize) -> bool {
        let room = scratch.records.start(self.records.len())
            && scratch.children.start(self.record_children.len())
            && scratch.starts.start(self.record_children.len())
            && scratch.variants.start(self.variants.len())
            && scratch.layouts.start(self.layout_entries.len())
            && scratch.intrinsics.start(self.intrinsic_entries.len())
            && scratch.collapses.start(self.collapses.len())
            && scratch.baselines.start(self.last_baselines.len());
        if !room {
            return false;
        }
        scratch.walk.clear();
        for slots in &self.sources {
            self.reach_heads(scratch, slots.heads, newest);
            for variant in slots.variants.into_iter().chain([slots.cell]).filter(|variant| *variant < SAME) {
                self.reach_variant(scratch, variant, newest);
            }
        }
        for &variant in &self.line_wrappers {
            self.reach_variant(scratch, variant, newest);
        }
        for at in 0..scratch.committed.len() {
            let (children, count) = scratch.committed[at];
            self.reach_children(scratch, children, count);
        }
        while let Some(index) = scratch.walk.pop() {
            let record = self.records[index as usize];
            self.reach_children(scratch, record.children, record.child_count);
            scratch.collapses.keep(record.collapse);
            scratch.baselines.keep(record.last);
            if let Some(variant) = variant_of(record.node) {
                self.reach_variant(scratch, variant, newest);
            }
            // A cell's record with its content at its top is reached by the cell's own.
            if let Ok(at) = self.top_cells.binary_search_by_key(&index, |cell| cell.0) {
                self.reach_record(scratch, self.top_cells[at].1);
            }
        }
        true
    }

    fn reach_record(&self, scratch: &mut Compaction, record: u32) {
        if (record as usize) < self.records.len() && scratch.records.keep(record) {
            scratch.walk.push(record);
        }
    }

    /// A box's list of children. (An empty one keeps the entry where it is, which it does not count: no two lists that
    /// started apart are to start at the same one.)
    fn reach_children(&self, scratch: &mut Compaction, children: u32, count: u32) {
        scratch.starts.keep(children);
        if count == 0 {
            scratch.children.keep(children);
        }
        let start = children as usize;
        for (at, &child) in self.record_children.get(start..start + count as usize).unwrap_or_default().iter().enumerate() {
            scratch.children.keep(children + at as u32);
            self.reach_record(scratch, child);
        }
    }

    fn reach_variant(&self, scratch: &mut Compaction, variant: u32, newest: usize) {
        if (variant as usize) < self.variants.len() && scratch.variants.keep(variant) {
            self.reach_heads(scratch, self.variants[variant as usize].heads, newest);
        }
    }

    fn reach_heads(&self, scratch: &mut Compaction, heads: Heads, newest: usize) {
        let entry = |entry: u32| (entry != NONE).then_some(entry);
        for at in std::iter::successors(entry(heads.layout), |&at| entry(self.layout_entries[at as usize].next)).take(newest) {
            scratch.layouts.keep(at);
            self.reach_record(scratch, self.layout_entries[at as usize].record);
        }
        for at in std::iter::successors(entry(heads.intrinsic), |&at| entry(self.intrinsic_entries[at as usize].next)).take(newest) {
            scratch.intrinsics.keep(at);
        }
    }

    /// How many of the measurer's answers the leaves hold.
    fn live_measures(&self) -> usize {
        self.sources.iter().map(|slots| slots.measure_count as usize).sum()
    }

    /// What the pools would hold after a compaction: in bytes, and in entries.
    fn left(&self, scratch: &Compaction) -> [usize; 2] {
        let mut left = [0; 2];
        let mut add = |entries: usize, size: usize| {
            left[0] += entries * size;
            left[1] += entries;
        };
        add(scratch.records.count(), size_of::<BoxRecord>());
        add(scratch.children.count(), size_of::<u32>());
        add(scratch.variants.count(), size_of::<VariantRecord>());
        add(scratch.layouts.count(), size_of::<LayoutEntry>());
        add(scratch.intrinsics.count(), size_of::<IntrinsicEntry>());
        add(scratch.collapses.count(), size_of::<Collapse>());
        add(scratch.baselines.count(), size_of::<f64>());
        add(self.live_measures(), size_of::<MeasureEntry>());
        add(self.held_layouts.iter().filter(|held| scratch.layouts.has(held.entry)).count(), size_of::<HeldLayout>());
        add(self.line_rooms.iter().filter(|room| scratch.records.has(room.record)).count(), size_of::<LineRoom>());
        add(self.top_cells.iter().filter(|cell| scratch.records.has(cell.0)).count(), size_of::<(u32, u32)>());
        let areas = self.contained_areas.iter().filter(|area| scratch.starts.has(area.children) && variant_of(area.node).is_none_or(|variant| scratch.variants.has(variant)));
        add(areas.count(), size_of::<multicol::ContainedArea>());
        macro_rules! entries {
            ($table:expr) => {
                add($table.iter().filter(|entry| scratch.starts.has(entry.children)).count(), $table.first().map_or(0, size_of_val));
            };
        }
        painter_tables!(self, entries);
        macro_rules! lists {
            ($list:expr, $($table:expr),*) => {
                let size = $list.first().map_or(0, size_of_val);
                $(add($table.iter().filter(|entry| scratch.starts.has(entry.children)).map(|entry| entry.holds() as usize).sum(), size);)*
            };
        }
        held_lists!(self, lists);
        left
    }

    fn worth(&self, scratch: &Compaction, at_rest: bool) -> bool {
        let left = self.left(scratch);
        if at_rest {
            cfg!(test) || self.held()[0].saturating_sub(left[0]) >= (CHUNK * size_of::<BoxRecord>()).max(self.held()[0] / 8)
        } else {
            self.baseline.is_some_and(|baseline| std::iter::zip(left, self.most_held(baseline)).all(|(left, most)| left <= most / 3 * 2))
        }
    }

    fn slide_all(&mut self, scratch: &mut Compaction) {
        let Compaction { records, children, starts, variants, layouts, intrinsics, collapses, baselines, held, .. } = scratch;
        let (records, children, starts, variants) = (&*records, &*children, &*starts, &*variants);
        let (layouts, intrinsics, collapses, baselines) = (&*layouts, &*intrinsics, &*collapses, &*baselines);
        let node = |node: u32| variant_of(node).map_or(node, |variant| VARIANT | variants.to(variant));
        slide(&mut self.records, records, |record| BoxRecord {
            node: node(record.node),
            children: children.to(record.children),
            last: baselines.to(record.last),
            collapse: collapses.to(record.collapse),
            ..record
        });
        let used = self.record_children.len();
        let mut next = 0;
        for from in children.iter().filter(|&from| from < used) {
            self.record_children[next] = records.to(self.record_children[from]);
            next += 1;
        }
        self.record_children.truncate(next);
        if children.has(used as u32) {
            self.record_children.push(NONE);
        }
        slide(&mut self.layout_entries, layouts, |entry| LayoutEntry { record: records.to(entry.record), next: layouts.to(entry.next), ..entry });
        slide(&mut self.intrinsic_entries, intrinsics, |entry| IntrinsicEntry { next: intrinsics.to(entry.next), ..entry });
        slide(&mut self.collapses, collapses, |collapse| collapse);
        slide(&mut self.last_baselines, baselines, |baseline| baseline);
        let heads = |heads: Heads| Heads { layout: layouts.to(heads.layout), intrinsic: intrinsics.to(heads.intrinsic) };
        let mut next = 0;
        for from in variants.iter() {
            self.variants.swap(next, from);
            self.variants[next].heads = heads(self.variants[next].heads);
            next += 1;
        }
        self.variants.truncate(next);
        let variant = |variant: u32| if variant < SAME { variants.to(variant) } else { variant };
        for slots in &mut self.sources {
            slots.heads = heads(slots.heads);
            slots.variants = slots.variants.map(variant);
            slots.cell = variant(slots.cell);
        }
        for wrapper in &mut self.line_wrappers {
            *wrapper = variant(*wrapper);
        }
        // (Those of the grids and of the variants that go go with them.)
        self.contained_areas.retain_mut(|area| {
            let kept = starts.has(area.children) && variant_of(area.node).is_none_or(|variant| variants.has(variant));
            (area.children, area.node) = (children.to(area.children), node(area.node));
            kept
        });
        if self.live_measures() < self.measures.len() && !self.compact_measures() {
            for slots in &mut self.sources {
                (slots.measures, slots.measure_count) = (NONE, 0);
            }
        }
        // What is by record, or by cached layout.
        self.held_layouts.retain_mut(|held| {
            held.entry = layouts.to(held.entry);
            held.entry != NONE
        });
        self.line_rooms.retain_mut(|room| {
            room.record = records.to(room.record);
            room.record != NONE
        });
        self.top_cells.retain_mut(|(cell, at_top)| {
            (*cell, *at_top) = (records.to(*cell), records.to(*at_top));
            *cell != NONE
        });
        macro_rules! slide_table {
            ($table:expr) => {
                $table.retain_mut(|entry| {
                    let kept = starts.has(entry.children);
                    entry.children = children.to(entry.children);
                    kept
                });
            };
        }
        painter_tables!(self, slide_table);
        // What the entries of those tables hold. (Without the room for it, a list stays as it is.)
        macro_rules! repack {
            ($list:expr, $($table:expr),*) => {
                let len = $list.len();
                if len > 0 && held.start(len) {
                    let of = |start: u32, count: u32| start..(start + count).min(len as u32);
                    $($table.iter().flat_map(|entry| of(entry.start, entry.holds())).for_each(|at| _ = held.keep(at));)*
                    held.settle();
                    $($table.iter_mut().for_each(|entry| entry.start = if entry.holds() == 0 { 0 } else { held.to(entry.start) });)*
                    let mut next = 0;
                    for from in held.iter() {
                        $list[next] = $list[from];
                        next += 1;
                    }
                    $list.truncate(next);
                }
            };
        }
        held_lists!(self, repack);
    }

    /// Every index a pool has of another is of an entry there is, and the sorted lists are sorted. Each field is named, of
    /// the workspace and of what its pools hold: one that is added does not compile here until it is known whether a
    /// compaction moves it, or what it is an index of.
    #[cfg(test)]
    #[rustfmt::skip]
    fn verify_links(&self) {
        let Workspace {
            // By node, and what a compaction moves (`slide_all`).
            sources, records, record_children, variants, line_wrappers, layout_entries, intrinsic_entries, collapses, last_baselines, measures,
            held_layouts, line_rooms, top_cells, contained_areas,
            float_lines, line_sets, run_extents, grid_rows, column_lines, column_runs, column_rows, inline_blocks, box_fragments,
            float_rooms, line_boxes, row_areas, column_shifts, row_boxes, fragment_runs,
            // What a layout works in: nothing of it is read by the next one.
            items, lines, line_items, flow, children, results, statics, unfrozen, inline_entries,
            table_groups, table_rows, table_cells, table_columns, table_spans, table_slots,
            grid_templates, grid_repeats, grid_tracks, grid_ranges, grid_items, grid_names, grid_areas, grid_cells, grid_order,
            grid_subgrids, grid_subgrid_lines, grid_carried, grid_carried_scratch,
            float_children, float_anchors, run_statics, nested_floats, line_blocks, clamped_blocks, pending_runs, pending_areas, spare_measures,
            inline_extents: _, inline_rects: _, inline_slot: _, grid_area_scratch: _, exclusions: _, shapes: _, static_xs: _, static_columns: _, run_absolute_origins: _, bands: _, split_bounds: _,
            anchor_boxes: _, anchor_scopes: _, anchor_placed: _, anchor_walk: _, anchor_scrolled: _, anchor_maps: _, anchor_trying: _,
            run_lines: _, run_baselines: _, run_places: _, run_clamp: _, run_block_margins: _, run_through: _, run_block_clear: _, run_end_blocks: _,
            balance_costs: _, balance_breaks: _, balance_sums: _, runs_left: _, compaction: _, band_nodes: _, band_outers: _,
            // By node, or counts and stamps; and the tables of an era that ended, by its own numbers.
            computed: _, computed_stamp: _, annotated: _, era: _, baseline: _, pass: _, anchor_layouts: _, anchor_sorted: _,
            committed: _, committed_era: _, patches: _, telling: _, room: _, room_stamp: _, roomed_sizes: _, band_stamps: _, live_nodes: _, content_walks: _, table_steps: _, laid_out: _,
        } = self;
        macro_rules! empty {
            ($($list:ident)*) => { $(assert!($list.is_empty(), concat!(stringify!($list), " is kept from one layout to the next"));)* };
        }
        empty!(items lines line_items flow children results statics unfrozen inline_entries
            table_groups table_rows table_cells table_columns table_spans table_slots
            grid_templates grid_repeats grid_tracks grid_ranges grid_items grid_names grid_areas grid_cells grid_order
            grid_subgrids grid_subgrid_lines grid_carried grid_carried_scratch
            float_children float_anchors run_statics nested_floats line_blocks clamped_blocks pending_runs pending_areas spare_measures);
        macro_rules! seen {
            ($($pool:ident)*) => { [$((stringify!($pool), $pool.len())),*] };
        }
        let seen = seen!(records record_children variants layout_entries intrinsic_entries collapses last_baselines measures held_layouts line_rooms
            top_cells contained_areas float_lines line_sets run_extents grid_rows column_lines column_runs column_rows inline_blocks box_fragments
            float_rooms line_boxes row_areas column_shifts row_boxes fragment_runs line_wrappers);
        MOVED.with_borrow_mut(|moved| seen.iter().for_each(|&(pool, len)| *moved.entry(pool).or_default() += len));
        let within = |index: u32, len: usize| index == NONE || (index as usize) < len;
        let made = |variant: u32| variant >= SAME || (variant as usize) < variants.len();
        let node = |node: u32| (variant_of(node).map_or(node as usize, |variant| variants[variant as usize].source as usize)) < sources.len();
        let list = |start: u32, count: u32, len: usize| start as usize + count as usize <= len;
        let heads = |Heads { layout, intrinsic }: Heads| within(layout, layout_entries.len()) && within(intrinsic, intrinsic_entries.len());
        for SourceSlots { heads: of, variants: bases, cell, measures: answers, measure_count: _, percent_height: _, floats: _, margins: _, columns: _ } in sources {
            assert!(heads(*of) && bases.iter().all(|&variant| made(variant)) && made(*cell) && within(*answers, measures.len()));
        }
        for VariantRecord { source, heads: of, style: _, frame: _, run: _ } in variants {
            assert!(heads(*of) && (*source as usize) < sources.len());
        }
        assert!(contained_areas.is_sorted_by_key(|area| (area.children, area.node)));
        for multicol::ContainedArea { children, node: of, area: _ } in contained_areas {
            assert!((*children as usize) < record_children.len() && variant_of(*of).is_none_or(|variant| (variant as usize) < variants.len()) && node(*of), "contained_areas");
        }
        assert!(line_wrappers.iter().all(|&variant| (variant as usize) < variants.len()));
        for at in 0..records.len() {
            let BoxRecord { node: of, children, child_count, x: _, y: _, width: _, height: _, padding: _, margins: _, baseline: _, last, collapse, flags: _, columns: _, marks: _ } = records[at];
            let known = node(of) && list(children, child_count, record_children.len()) && within(last, last_baselines.len()) && within(collapse, collapses.len());
            assert!(known, "record {at}: {:?}", records[at]);
        }
        assert!(record_children.iter().all(|&record| within(record, records.len())));
        for at in 0..layout_entries.len() {
            let LayoutEntry { key: _, present: _, record, next, room: _, band: _ } = layout_entries[at];
            assert!((record as usize) < records.len() && (next == NONE || (next as usize) < at), "layout {at}: {:?}", layout_entries[at]);
        }
        for at in 0..intrinsic_entries.len() {
            let IntrinsicEntry { key: _, present: _, flags: _, value: _, next } = intrinsic_entries[at];
            assert!(next == NONE || (next as usize) < at, "size {at}");
        }
        for MeasureEntry { modes: _, sizes: _, size: _, next } in measures {
            assert!(within(*next, measures.len()));
        }
        assert!(held_layouts.is_sorted_by_key(|held| held.entry) && line_rooms.is_sorted_by_key(|room| room.record) && top_cells.is_sorted_by_key(|cell| cell.0));
        assert!(held_layouts.iter().all(|HeldLayout { entry, given: _, left: _ }| (*entry as usize) < layout_entries.len()));
        assert!(line_rooms.iter().all(|LineRoom { record, moved: _, under: _ }| (*record as usize) < records.len()));
        assert!(top_cells.iter().all(|&(cell, at_top)| (cell as usize) < records.len() && (at_top as usize) < records.len()));
        // (`float_lines` is looked through whole; the others are read by the place of their children.)
        macro_rules! verify_table {
            ($table:expr) => {
                let sorted = stringify!($table) == "self.float_lines" || $table.is_sorted_by_key(|entry| entry.children);
                assert!(sorted && $table.iter().all(|entry| (entry.children as usize) < record_children.len()), stringify!($table));
            };
        }
        painter_tables!(self, verify_table);
        assert!(float_lines.iter().all(|float::FloatLines { children: _, first: _, start, count, clamped: _ }| list(*start, *count, float_rooms.len())));
        assert!(line_sets.iter().all(|multicol::LineSet { children: _, start, count }| list(*start, *count, line_boxes.len())));
        assert!(run_extents.iter().all(|multicol::RunExtent { children: _, first: _, end: _, start, count, lead: _, origin: _ }| list(*start, *count, line_boxes.len())));
        assert!(grid_rows.iter().all(|multicol::GridRows { children: _, start, count, empty }| list(*start, *count + *empty, row_areas.len())));
        assert!(column_lines.iter().all(|multicol::ColumnLines { children: _, frame: _, start, count }| list(*start, *count, column_shifts.len())));
        assert!(column_runs.iter().all(|multicol::ColumnRun { children: _, lead: _, top: _, start, count }| list(*start, *count, column_shifts.len())));
        assert!(column_rows.iter().all(|multicol::ColumnRows { children: _, child_count: _, start, count }| list(*start, *count, row_boxes.len())));
        assert!(inline_blocks.iter().all(|inline_run::InlineBlock { children: _, child_count: _, rect: _ }| true));
        assert!(box_fragments.iter().all(|multicol::BoxFragments { children: _, start, count }| list(*start, *count, fragment_runs.len())));
    }
}

/// The areas of the absolute boxes a grid contains are by the grid's children and by node: they go where those go, a variant's
/// where the variant goes, and with them when nothing reaches them. (Left where it was, one was another box's.)
#[test]
fn the_area_of_an_absolute_box_goes_with_its_variant() {
    let mut ws = Workspace { sources: vec![SourceSlots::EMPTY], line_wrappers: vec![1, 2], ..Workspace::default() };
    for _ in 0..3 {
        ws.variants.push(VariantRecord { source: 0, heads: Heads::EMPTY, style: Style::default(), frame: Default::default(), run: NO_RUN });
    }
    // (Two lists of children: the second is a committed box's.)
    ws.record_children = vec![NONE; 5];
    let area = |children: u32, node: u32, at: f64| multicol::ContainedArea { children, node, area: [[at, 1.0], [at, at + 1.0]] };
    ws.contained_areas = vec![area(0, 0, 8.0), area(2, 0, 9.0), area(2, VARIANT, 10.0), area(2, VARIANT | 1, 11.0), area(2, VARIANT | 2, 12.0)];
    let mut scratch = Compaction { committed: vec![(2, 3)], ..Compaction::default() };
    assert!(ws.reach(&mut scratch, usize::MAX));
    for kept in [&mut scratch.records, &mut scratch.children, &mut scratch.starts, &mut scratch.variants, &mut scratch.layouts, &mut scratch.intrinsics, &mut scratch.collapses, &mut scratch.baselines] {
        kept.settle();
    }
    ws.slide_all(&mut scratch);
    ws.verify_links();
    assert_eq!(ws.contained_areas, [area(0, 0, 9.0), area(0, VARIANT, 11.0), area(0, VARIANT | 1, 12.0)]);
}
