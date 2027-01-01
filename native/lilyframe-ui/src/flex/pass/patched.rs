//! A block of many children in which few changed: one of five thousand rows whose text says something else was a layout of
//! the five thousand, their margins and their places worked out again and noted anew, though nothing of them moved. The
//! layouts a batch forgets because of what is in their box alone are noted (`Workspace::forget_inside`). A block laid out
//! again with the key of one of these lays out the children that changed, each as its layout before was asked for; when
//! each comes out as it was from outside (its size, its margins, its baselines), the block's layout is the one before, but
//! for what these children hold. So does a flex column as high as what it holds, whose items it stretches: it shares out no
//! room, and an item is as high as its content is at that width (`flex_column`, `patch`).

use super::*;

/// The most nodes a batch may forget the layouts of for this: a change here and there.
const MOST: usize = 64;

/// The fewest children a block has for it.
const FROM: u32 = if cfg!(test) { 2 } else { 16 };

/// A node whose layouts the batch forgot.
#[derive(Clone, Copy, Debug)]
struct Forgotten {
    node: u32,
    /// The first of its layouts, when what is in it changed and not itself.
    inside: Option<u32>,
}

#[derive(Debug, Default)]
pub(super) struct Patches {
    forgotten: Vec<Forgotten>,
    /// More than `MOST` were.
    many: bool,
    /// The blocks whose layout before was taken up, each with its children that changed (`changed`, from there, so many).
    opened: Vec<(u32, u32, u32)>,
    changed: Vec<u32>,
    /// The places of `record_children` written over since the last commit, and what they held.
    written: Vec<(u32, u32)>,
}

impl Patches {
    pub(super) fn heap_bytes(&self) -> usize {
        self.forgotten.capacity() * size_of::<Forgotten>()
            + self.opened.capacity() * size_of::<(u32, u32, u32)>()
            + self.changed.capacity() * size_of::<u32>()
            + self.written.capacity() * size_of::<(u32, u32)>()
    }

    /// Nothing is known of the layouts forgotten any more: their entries are not where they were.
    pub(super) fn forget(&mut self) {
        self.forgotten.clear();
        self.written.clear();
        self.many = true;
    }
}

impl Workspace {
    /// A batch begins; `owed` when a layout of a batch before is still to be made, of whose changes this one knows nothing.
    pub(crate) fn begin_batch(&mut self, owed: bool) {
        self.patches.forgotten.clear();
        self.patches.many = owed;
        self.patches.written.clear();
    }

    /// `node` itself changed, or its children did.
    pub(crate) fn note_changed(&mut self, node: u32) {
        let patches = &mut self.patches;
        if patches.many {
            return;
        }
        if let Some(own) = patches.forgotten.iter_mut().find(|own| own.node == node) {
            own.inside = None;
        } else if patches.forgotten.len() < MOST {
            patches.forgotten.push(Forgotten { node, inside: None });
        } else {
            patches.many = true;
        }
    }

    /// `invalidate` for a node something below which changed, and nothing of its own nor of its list of children.
    pub(crate) fn invalidate_around(&mut self, node: u32) {
        if !self.patches.many && self.patches.forgotten.iter().all(|own| own.node != node) {
            if self.patches.forgotten.len() < MOST {
                let inside = self.sources.get(node as usize).map(|slots| slots.heads.layout).filter(|&head| head != NONE);
                self.patches.forgotten.push(Forgotten { node, inside });
            } else {
                self.patches.many = true;
            }
        }
        if let Some(slots) = self.sources.get_mut(node as usize) {
            *slots = SourceSlots::EMPTY;
        }
    }

    /// The batch is not kept: the lists of children are what they were.
    pub(crate) fn take_back(&mut self) {
        while let Some((at, record)) = self.patches.written.pop() {
            if let Some(place) = self.record_children.get_mut(at as usize) {
                *place = record;
            }
        }
        self.patches.forgotten.clear();
    }

    /// The children of `node` that changed, when its layout is the one before but for them (`Pass::patched`).
    pub(crate) fn opened(&self, node: u32) -> Option<std::ops::Range<usize>> {
        let &(_, from, count) = self.patches.opened.iter().find(|own| own.0 == node)?;
        Some(from as usize..(from + count) as usize)
    }

    /// One of those children.
    pub(crate) fn changed_child(&self, at: usize) -> u32 {
        self.patches.changed[at]
    }

    pub(super) fn begin_patches(&mut self) {
        self.patches.opened.clear();
        self.patches.changed.clear();
    }
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// The layout of `node` with that key before the batch, the children that changed since laid out again in it; None when
    /// it is to be laid out whole.
    #[inline(never)]
    pub(super) fn patched(&mut self, node: u32, depth: usize, bits: [u64; 7], present: u16) -> Result<Option<u32>, PassError> {
        let patches = &self.ws.patches;
        if patches.many || node & VARIANT != 0 {
            return Ok(None);
        }
        let Some(head) = patches.forgotten.iter().find(|own| own.node == node).and_then(|own| own.inside) else {
            return Ok(None);
        };
        // (What a layout is given besides its key, and what is noted beside its record: with any of it, laid out whole.)
        if !self.uniform
            || self.annotated
            || self.source.has_anchors()
            || self.clamp.is_some()
            || self.trims.0 == node
            || self.columns_depth > 0
            || self.banding.is_some()
            || self.span_width.is_some()
            || self.basis.is_some()
            || self.measuring_blocks.0
            || self.measuring != NONE
            || self.restricted != NONE
            || self.page.is_some()
            || self.source.multicol(node).is_some()
        {
            return Ok(None);
        }
        let style = self.own_style(node);
        // (A width that its content gives follows what its children ask for, not the boxes they get.)
        let given_width = present & 1 << 2 != 0 || matches!(style.width, Length::Points(_) | Length::Percent(_));
        let of_content = [style.width, style.min_width, style.max_width, style.height, style.min_height, style.max_height].iter().any(|length| length.is_keyword());
        let column = flex_column(&style, present) && !self.ws.tells(node);
        if !(matches!(style.display, Display::Block | Display::FlowRoot) || column) || !given_width || of_content || style.aspect_ratio.is_some() {
            return Ok(None);
        }
        let Some(entry) = self.entry_of(head, |entry| entry.key == bits && entry.present == present) else {
            return Ok(None);
        };
        let record = self.ws.layout_entries[entry as usize].record;
        let before = self.ws.records[record as usize];
        if before.child_count < FROM {
            return Ok(None);
        }
        // (The width its items are laid out in, as `flex` has it.)
        let column = column.then(|| (before.width - (before.padding.horizontal() + style.border.horizontal())).max(0.0));
        let from = self.ws.patches.changed.len();
        for at in 0..self.ws.patches.forgotten.len() {
            let own = self.ws.patches.forgotten[at];
            if own.node != node && self.source.parent(own.node) == Some(node) {
                if own.inside.is_none() {
                    self.ws.patches.changed.truncate(from);
                    return Ok(None);
                }
                push(&mut self.ws.patches.changed, own.node)?;
            }
        }
        let count = self.ws.patches.changed.len() - from;
        for at in from..from + count {
            let child = self.ws.patches.changed[at];
            // (A list written over in part is that of a layout nobody takes up any more, or has back: `take_back`.)
            let (shared, fallbacks, rooms_above) = (self.shared, self.fallbacks, self.rooms_above);
            let same = self.patch(before, child, depth, column);
            self.shared = shared;
            if !same? || self.fallbacks != fallbacks || self.rooms_above != rooms_above {
                self.rooms_above = rooms_above;
                return Ok(None);
            }
        }
        let next = self.heads(node).layout;
        let index = self.ws.layout_entries.len();
        if index >= NONE as usize {
            return Err(allocation_failed());
        }
        self.ws.layout_entries.push(LayoutEntry { key: bits, present, record, next, room: 0, band: 0 })?;
        self.heads_mut(node).layout = index as u32;
        self.note_computed(node);
        if self.ws.opened(node).is_none() {
            push(&mut self.ws.patches.opened, (node, from as u32, count as u32))?;
        }
        Ok(Some(record))
    }

    /// The first entry of a list that is as asked, given nothing that its key does not hold.
    fn entry_of(&self, head: u32, is: impl Fn(&LayoutEntry) -> bool) -> Option<u32> {
        let mut at = head;
        while (at as usize) < self.ws.layout_entries.len() {
            let entry = &self.ws.layout_entries[at as usize];
            if entry.room == 0 && entry.band == 0 && entry.present & (HELD | MEASURED) == 0 && is(entry) {
                return Some(at);
            }
            at = entry.next;
        }
        None
    }

    /// Lays out `child`, one of those of `before`, as its layout there was asked for, and puts what it holds now in its
    /// place; false when it is another box from outside, or may be. `column`: in a flex column, the width inside it.
    fn patch(&mut self, before: BoxRecord, child: u32, depth: usize, column: Option<f64>) -> Result<bool, PassError> {
        let style = self.own_style(child);
        if !matches!(style.display, Display::Block | Display::FlowRoot | Display::Flex | Display::Grid)
            || style.inline
            || !matches!(style.position, Position::Static | Position::Relative)
            || self.floating(child)
        {
            return Ok(false);
        }
        let list = before.children as usize..(before.children + before.child_count) as usize;
        let of = |record: u32| self.ws.records[record as usize].node == child;
        let hint = self.source.place_among(child).map(|at| list.start + at as usize).filter(|&at| list.contains(&at) && of(self.ws.record_children[at]));
        let Some(place) = hint.or_else(|| list.clone().find(|&at| of(self.ws.record_children[at]))) else {
            return Ok(false);
        };
        let placed = self.ws.records[self.ws.record_children[place] as usize];
        let Some(head) = self.ws.patches.forgotten.iter().find(|own| own.node == child).and_then(|own| own.inside) else {
            return Ok(false);
        };
        // The layout it was placed from: the one whose list of children is its own.
        let from = self.entry_of(head, |entry| {
            let record = &self.ws.records[entry.record as usize];
            (record.children, record.child_count) == (placed.children, placed.child_count) && record.child_count > 0
        });
        let Some(from) = from else { return Ok(false) };
        let LayoutEntry { key, present, record: was, .. } = self.ws.layout_entries[from as usize];
        let given = |at: usize| (present & 1 << at != 0).then(|| f64::from_bits(key[at]));
        const AWAY: u8 = PENDING | ESCAPING | FLOATS;
        if present & (1 << 6 | ROOT) != 0 || self.ws.records[was as usize].flags & AWAY != 0 || self.holds_floats(child, depth + 1) {
            return Ok(false);
        }
        // (Kept as a block below the floats before it, which something in it may reach now: `below_floats`.)
        if self.rises(child, depth + 1) && self.holds_floats(before.node, depth) {
            return Ok(false);
        }
        let (floats, flexed) = (self.ws.exclusions.len(), self.flexed);
        if let Some(width) = column {
            // An item: as high as before when nothing says it how high to be (what the column has of it: `flex`).
            let style = self.own_style(child);
            let automatic = [style.width, style.basis, style.height, style.min_height, style.max_height].iter().all(|length| length.is_auto());
            if !automatic || style.aspect_ratio.is_some() || present & 1 << 2 == 0 || self.multicol_of(child).is_some() {
                return Ok(false);
            }
            self.shared = None;
            let natural = self.compute(child, depth + 1, Some(width), None, given(2), None, None, None, false, false)?;
            let natural = self.ws.records[natural as usize].height;
            let least = self.minimum_main(child, depth + 1, false, Some(width), None, given(2))?;
            if natural.max(least).to_bits() != placed.height.to_bits() {
                self.ws.exclusions.truncate(floats);
                return Ok(false);
            }
            self.flexed = child;
        }
        // (In its container's formatting context, as `block` has it, where no float is.)
        else if self.own_style(child).display == Display::Block && !self.avoids_floats(child) {
            self.shared = Some((child, FloatSpace { base: floats, x: 0.0, y: 0.0 }, None));
        }
        let is = self.compute(
            child,
            depth + 1,
            given(0),
            given(1),
            given(2),
            given(3),
            given(4),
            given(5),
            present & COLLAPSE != 0,
            present & INDEFINITE_HEIGHT != 0,
        );
        self.flexed = flexed;
        self.ws.exclusions.truncate(floats);
        let is = self.ws.records[is? as usize];
        if !self.same_outside(&self.ws.records[was as usize], &is) {
            return Ok(false);
        }
        if (is.children, is.child_count) != (placed.children, placed.child_count) {
            let index = self.push_record(BoxRecord { children: is.children, child_count: is.child_count, last: is.last, collapse: is.collapse, ..placed })?;
            let replaced = std::mem::replace(&mut self.ws.record_children[place], index);
            push(&mut self.ws.patches.written, (place as u32, replaced))?;
        }
        Ok(true)
    }

    /// Whether what a container reads of a child's layout is the same in both.
    fn same_outside(&self, a: &BoxRecord, b: &BoxRecord) -> bool {
        let edges = |e: &Edges| [e.left, e.top, e.right, e.bottom].map(f64::to_bits);
        let collapse = |record: &BoxRecord| (record.collapse != NONE).then(|| self.ws.collapses[record.collapse as usize]);
        a.node == b.node
            && [a.x, a.y, a.width, a.height, a.baseline].map(f64::to_bits) == [b.x, b.y, b.width, b.height, b.baseline].map(f64::to_bits)
            && edges(&a.padding) == edges(&b.padding)
            && edges(&a.margins) == edges(&b.margins)
            && self.ws.last_baseline(a).map(f64::to_bits) == self.ws.last_baseline(b).map(f64::to_bits)
            && collapse(a) == collapse(b)
            && (a.flags, a.columns, a.marks) == (b.flags, b.columns, b.marks)
    }
}

/// Whether a box of this style is a column of flex items as high as what it holds, whatever is around it, on one line
/// without a scroll bar: `present` says what its layout was given (a height, `Pass::layout_key`).
fn flex_column(style: &Style, present: u16) -> bool {
    style.display == Display::Flex
        && !is_row(style)
        && style.wrap == FlexWrap::NoWrap
        && present & 1 << 3 == 0
        && [style.height, style.min_height, style.max_height].iter().all(|length| length.is_auto())
        && style.margin_trim == 0
        && style.overflow == Overflow::Visible
        && style.overflow_y() == Overflow::Visible
}
