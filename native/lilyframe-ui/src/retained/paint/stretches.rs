//! What a box and all that is in it gave the display list, given again as it was while nothing in it changed: a page of a
//! thousand boxes where one turns is painted at the cost of that one.
//!
//! A box is painted in a few turns (`Painter::flow`'s, `Painter::positioned`'s, its layer's), and each gives one stretch of
//! the list. A stretch is told by where the box is drawn from and what of it can show (`Key`), and by what the document says
//! of the box, of what is in it and of the boxes around it (`changes::Changes`). The first paint that gives one notes it; the
//! next that finds it alike keeps its commands; those after give them again. What the last paint gave no more is let go.

use super::*;

#[cfg(test)]
thread_local! {
    /// Each paint is made again whole, and is the same.
    pub(crate) static VERIFY: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// A stretch is kept from the first paint it is in, not from the second.
    static EAGER: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
}

/// Paints are made once, and keep what they do in a program, until it goes: for the tests that count.
#[cfg(test)]
pub(crate) struct AsInAProgram(());

#[cfg(test)]
impl AsInAProgram {
    pub(crate) fn begin() -> AsInAProgram {
        (VERIFY.set(false), EAGER.set(false));
        AsInAProgram(())
    }
}

#[cfg(test)]
impl Drop for AsInAProgram {
    fn drop(&mut self) {
        (VERIFY.set(true), EAGER.set(true));
    }
}

/// The nodes a box holds at least, itself counted, for its stretches to be kept: fewer are painted as fast.
const FROM: u32 = if cfg!(test) { 1 } else { 4 };

/// A box's turn: the walk of the boxes in the flow, or that of the positioned ones and of the layers. Beside floats, that of the
/// blocks, of the floats, of what is in lines (`Phase`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum Turn {
    Flow,
    Placed,
    Blocks,
    Floats,
    Lines,
}

impl Turn {
    /// The clips around it are pushed when something of it is painted, not before (`Painter::enter_unpainted`).
    fn enters(self) -> bool {
        matches!(self, Turn::Placed | Turn::Floats | Turn::Lines)
    }
}

/// Where a box is drawn from, and what of it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Key {
    inner: Map,
    band: (f64, f64),
    held: bool,
    widths: (f64, f64),
    /// The clips it is in are pushed already: its first command pushes them otherwise, with nothing in them after it.
    pushed: bool,
}

/// The commands and glyphs of a stretch, a `Text` command's first glyph counted from the stretch's.
#[derive(Debug, Default)]
pub(super) struct Tape {
    pub(super) commands: Vec<PaintCommand>,
    pub(super) glyphs: Vec<PaintGlyph>,
    texts: usize,
    /// How many clips deeper than where it starts it goes.
    clips: usize,
}

#[derive(Debug)]
struct Stretch {
    key: Key,
    /// What was counted of the document's changes when it was painted.
    change: u32,
    /// The last paint it was in.
    paint: u64,
    /// It gave something: the clips it is in are pushed before it.
    drew: bool,
    /// It closes what is open around it: never kept.
    alone: bool,
    /// Its place among `Stretches::tapes`.
    tape: Option<u32>,
}

/// A stretch being painted.
#[derive(Debug)]
struct Open {
    of: (u32, Turn),
    key: Key,
    commands: usize,
    glyphs: usize,
    /// Where it is kept.
    tape: Option<u32>,
}

/// The stretches of a document's last paint (`UiDocument::stretches`).
#[derive(Debug, Default)]
pub(crate) struct Stretches {
    of: std::collections::HashMap<(u32, Turn), Stretch, Slots>,
    open: Vec<Open>,
    /// What is kept, and the places free among them, the room of the last ones left for the next.
    tapes: Vec<Tape>,
    free: Vec<u32>,
    paint: u64,
    /// The band and the scale they were painted at: another, and none stands.
    at: (Option<(f64, f64)>, f64),
    /// A paint inside a paint, or one that is to paint all of it, finds none.
    on: bool,
}

impl Stretches {
    pub(crate) fn heap_bytes(&self) -> usize {
        let tape = |tape: &Tape| tape.commands.capacity() * size_of::<PaintCommand>() + tape.glyphs.capacity() * size_of::<PaintGlyph>();
        self.of.capacity() * size_of::<((u32, Turn), Stretch)>() + self.tapes.iter().map(tape).sum::<usize>()
    }

    /// Those of `document`, taken for a paint.
    pub(super) fn taken(document: &UiDocument) -> Stretches {
        let Ok(mut kept) = document.stretches.try_borrow_mut() else { return Stretches::default() };
        let mut all = std::mem::take(&mut *kept);
        let at = (document.paint_window.get(), document.paint_scale.get());
        #[cfg(test)]
        if LAYERS_BY_WALKS.with(|walks| walks.get()) {
            return Stretches::default();
        }
        all.on = true;
        if all.at != at {
            all.keep_only(|_| false);
            all.at = at;
        }
        all.paint += 1;
        all
    }

    /// Given back once the paint is over: `whole`, not refused.
    pub(super) fn given_back(mut self, document: &UiDocument, whole: bool) {
        if !self.on {
            return;
        }
        let paint = self.paint;
        self.keep_only(|stretch| whole && stretch.paint == paint);
        if self.of.capacity() > 256 && self.of.capacity() > 8 * self.of.len() {
            self.of.shrink_to(2 * self.of.len());
        }
        self.open.clear();
        if let Ok(mut kept) = document.stretches.try_borrow_mut() {
            *kept = self;
        }
    }

    fn keep_only(&mut self, stays: impl Fn(&Stretch) -> bool) {
        let Stretches { of, tapes, free, .. } = self;
        of.retain(|_, stretch| {
            let stays = stays(stretch);
            if !stays && let Some(tape) = stretch.tape {
                give_back(tapes, free, tape);
            }
            stays
        });
    }
}

/// The place `tape` free again, its room kept for the next: that of a few.
fn give_back(tapes: &mut [Tape], free: &mut Vec<u32>, tape: u32) {
    const ROOMS: usize = 16;
    let Some(own) = tapes.get_mut(tape as usize) else { return };
    if free.len() < ROOMS {
        own.commands.clear();
        own.glyphs.clear();
    } else {
        *own = Tape::default();
    }
    free.push(tape);
}

impl Tape {
    /// Counts what it holds, its texts' glyphs from the `first` of the list's; false when it closes a clip or a
    /// transformation it did not open, or leaves one open.
    fn closes(&mut self, first: u32) -> bool {
        let (mut open, mut turned) = (0_usize, 0_usize);
        (self.clips, self.texts) = (0, 0);
        for command in &mut self.commands {
            match command {
                PaintCommand::PushClip { .. } => {
                    open += 1;
                    self.clips = self.clips.max(open);
                }
                PaintCommand::PopClip { .. } => match open.checked_sub(1) {
                    Some(left) => open = left,
                    None => return false,
                },
                PaintCommand::PushTransform { .. } | PaintCommand::PushPlane { .. } => turned += 1,
                PaintCommand::PopTransform { .. } => match turned.checked_sub(1) {
                    Some(left) => turned = left,
                    None => return false,
                },
                PaintCommand::Text { first_glyph, .. } => {
                    self.texts += 1;
                    *first_glyph = first_glyph.wrapping_sub(first);
                }
                _ => {}
            }
        }
        open == 0 && turned == 0
    }
}

/// A slot's hash: itself, spread.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Slots(u64);

impl std::hash::BuildHasher for Slots {
    type Hasher = Slots;
    fn build_hasher(&self) -> Slots {
        Slots(0)
    }
}

impl std::hash::Hasher for Slots {
    fn write(&mut self, bytes: &[u8]) {
        bytes.iter().for_each(|&byte| self.write_u64(byte.into()));
    }
    fn write_u32(&mut self, value: u32) {
        self.write_u64(value.into());
    }
    fn write_isize(&mut self, value: isize) {
        self.write_u64(value as u64);
    }
    fn write_u64(&mut self, value: u64) {
        self.0 = (self.0.rotate_left(5) ^ value).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    }
    fn finish(&self) -> u64 {
        self.0
    }
}

impl<S: PaintSink> Counting<'_, S> {
    /// Gives a stretch kept again; false, nothing given, when the list has no room for all of it.
    fn again(&mut self, tape: &Tape) -> bool {
        let commands = self.counts.commands + tape.commands.len();
        let texts = self.texts + tape.texts;
        if self.counts.over_budget || texts > self.budget.text || commands - texts > self.budget.others {
            return false;
        }
        let base = self.counts.glyphs as u32;
        (self.counts.commands, self.texts) = (commands, texts);
        self.counts.glyphs += tape.glyphs.len();
        self.counts.clip_depth = self.counts.clip_depth.max(self.clips + tape.clips);
        let mut given = 0;
        for &command in &tape.commands {
            let PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph, glyph_count } = command else {
                self.sink.command(command);
                continue;
            };
            // (A text comes after its glyphs.)
            let end = ((first_glyph + glyph_count) as usize).min(tape.glyphs.len());
            tape.glyphs[given.min(end)..end].iter().for_each(|&glyph| self.sink.glyph(glyph));
            given = given.max(end);
            self.sink.command(PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph: first_glyph + base, glyph_count });
        }
        tape.glyphs[given..].iter().for_each(|&glyph| self.sink.glyph(glyph));
        if let Some(own) = self.stretch.as_mut() {
            own.glyphs.extend_from_slice(&tape.glyphs);
            own.commands.extend(tape.commands.iter().map(|&command| match command {
                PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph, glyph_count } => {
                    PaintCommand::Text { node, line, baseline, font, font_size, rgba, first_glyph: first_glyph + base, glyph_count }
                }
                command => command,
            }));
        }
        true
    }
}

impl<S: PaintSink> Painter<'_, '_, S> {
    /// `current`, a child of the box at `depth`, in this turn: given again from what is kept, or painted by `paint`.
    #[inline(always)]
    pub(super) fn in_turn(&mut self, current: u32, depth: usize, turn: Turn, paint: impl FnOnce(&mut Self)) {
        match self.begin(current, depth, turn) {
            Begun::Given => {}
            Begun::Plain => paint(self),
            Begun::Open => {
                paint(self);
                self.end();
            }
        }
    }

    #[inline(never)]
    fn begin(&mut self, current: u32, depth: usize, turn: Turn) -> Begun {
        let Some(key) = self.key_of(current, depth, turn) else { return Begun::Plain };
        let of = (current, turn);
        let paint = self.stretches.paint;
        // (What pushes the clips around it is its own.)
        let commands = self.out.counts.commands;
        let mut known = None;
        if let Some(stretch) = self.stretches.of.get(&of)
            && stretch.key == key
            && self.stands(current, depth, stretch.change)
        {
            known = Some((stretch.drew, stretch.alone, stretch.tape));
        }
        if let Some((drew, alone, tape)) = known {
            if let Some(stretch) = self.stretches.of.get_mut(&of) {
                stretch.paint = paint;
            }
            if alone {
                return Begun::Plain;
            }
            // (The clips around it, which its first command would have pushed.)
            if drew && turn.enters() {
                self.flush();
            }
            if let Some(tape) = tape.and_then(|tape| self.stretches.tapes.get(tape as usize))
                && self.out.again(tape)
            {
                return Begun::Given;
            }
        }
        // (In a stretch being kept: a part of it.)
        if self.out.stretch.is_some() {
            return Begun::Plain;
        }
        #[cfg(test)]
        let eager = key.pushed && EAGER.get();
        #[cfg(not(test))]
        let eager = false;
        let tape = (known.is_some() || eager).then(|| {
            let Stretches { tapes, free, .. } = &mut self.stretches;
            let place = free.pop().unwrap_or_else(|| {
                tapes.push(Tape::default());
                tapes.len() as u32 - 1
            });
            self.out.stretch = Some(std::mem::take(&mut tapes[place as usize]));
            place
        });
        self.stretches.open.push(Open { of, key, commands, glyphs: self.out.counts.glyphs, tape });
        Begun::Open
    }

    #[inline(never)]
    fn end(&mut self) {
        let Some(Open { of, key, commands, glyphs, tape: mut place }) = self.stretches.open.pop() else { return };
        let drew = self.out.counts.commands != commands;
        let mut alone = false;
        if let Some(at) = place {
            let mut tape = self.out.stretch.take().unwrap_or_default();
            alone = !self.stopped() && !tape.closes(glyphs as u32);
            // (Room for as much again, and a little: it grew by doubling.)
            if tape.commands.capacity() > 2 * tape.commands.len() + 32 {
                tape.commands.shrink_to_fit();
            }
            if tape.glyphs.capacity() > 2 * tape.glyphs.len() + 256 {
                tape.glyphs.shrink_to_fit();
            }
            let Stretches { tapes, free, .. } = &mut self.stretches;
            tapes[at as usize] = tape;
            if alone || self.out.counts.over_budget {
                give_back(tapes, free, at);
                place = None;
            }
        }
        if self.stopped() {
            return;
        }
        let stretch = Stretch { key, change: self.document.changes.now(), paint: self.stretches.paint, drew, alone, tape: place };
        let Stretches { of: all, tapes, free, .. } = &mut self.stretches;
        if let Some(before) = all.insert(of, stretch).and_then(|before| before.tape) {
            give_back(tapes, free, before);
        }
    }

    /// Whether nothing changed after `change` in `current`, nor of the boxes around it themselves; in a document with columns,
    /// whether nothing was laid out either.
    fn stands(&self, current: u32, depth: usize, change: u32) -> bool {
        let changes = &self.document.changes;
        (self.document.multicols == 0 || !changes.laid_out_since(change))
            && changes.within(current) <= change
            && self.frames[..=depth].iter().all(|frame| changes.own(frame.slot) <= change)
    }

    /// What tells a stretch; None for a box that has none: a small one, one of its container's lines, one drawn in depth or
    /// out of the clips it is in, one that holds columns or is in some (they draw a box in parts, the list's budgets shared out
    /// among them all).
    fn key_of(&self, current: u32, depth: usize, turn: Turn) -> Option<Key> {
        if !self.stretches.on || self.part.is_some() || self.hidden() {
            return None;
        }
        let extent = self.extents.of.get(current as usize).filter(|extent| extent.nodes >= FROM && !extent.columns)?;
        if self.space.is_some() && extent.moved || self.document.in_lines(current) {
            return None;
        }
        let holds_it_in_columns = |frame: &Frame| super::super::multicol_container(&self.document.styles[frame.slot as usize]);
        if self.document.multicols > 0 && self.frames[..=depth].iter().any(holds_it_in_columns) {
            return None;
        }
        let frame = &self.frames[depth];
        if turn == Turn::Placed {
            let absolute = self.document.styles[current as usize].layout.position == Position::Absolute;
            let out = extent.fixed || extent.loose || absolute && !self.document.contains_absolute(frame.slot);
            if out && (self.pending_len > 0 || self.frames[1..].iter().take(depth).any(|frame| frame.clipped)) {
                return None;
            }
        }
        let pushed = self.pending[self.pending_floor..self.pending_len].iter().all(|&(_, pushed, _)| pushed);
        Some(Key { inner: frame.inner, band: frame.band, held: frame.held, widths: (frame.content_width, frame.padding_width), pushed })
    }
}

/// What `Painter::begin` found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Begun {
    /// Given again.
    Given,
    /// To be painted, nothing noted of it.
    Plain,
    /// To be painted, then ended (`Painter::end`).
    Open,
}
