//! CSS anchor positioning in layout (CSS Anchor Positioning 1): an absolute box's insets and sizes that read an
//! anchor's box (`anchor()`, `anchor-size()`), resolved where its containing block lays it out, from the boxes laid
//! out in that containing block (`Pass::anchored_box`); of its options (its rules as given, then each of its
//! `position-try-fallbacks` flips), the first that keeps it inside its inset-modified containing block.
//!
//! The host gives a node its record between batches (`UiDocument::set_anchors`, `lf_ui_document_set_anchors`): the
//! names it is an anchor by, its default anchor, its rules (the compiler's `AnchorSpec`, names interned as numbers)
//! and its fallbacks. A page with none pays one test per absolute box (`LayoutSource::has_anchors`).
//!
//! The layout cache. An anchored box is laid out by its containing block, and the anchors it reads are boxes laid
//! out below that block (an acceptable anchor is a descendant of the containing block, CSS Anchor Positioning 1 §2.4:
//! `anchor_scope` walks nothing else). A change to a box, or to a node's record, forgets the cached layouts of the
//! node and of every ancestor (`UiDocument::invalidate_ancestry`, `UiDocument::set_anchors`), the containing block
//! included; so a containing block answered from its cache is one below which no anchor changed, and its anchored
//! boxes are where that cached layout put them.

use super::*;

/// Most names a box is an anchor by in a record (`anchor-name`).
pub const MAX_ANCHOR_NAMES: usize = 8;
/// Most rules in a record: one an inset or a size (left, top, right, bottom, width, height), or an axis centered on
/// an anchor (`anchor-center`, x and y).
pub const MAX_ANCHOR_RULES: usize = 8;
/// Most fallbacks in a record (`position-try-fallbacks`): each an option the box is laid out in until one fits.
pub const MAX_ANCHOR_FALLBACKS: usize = 16;
/// How many anchored boxes laying out their options one inside another leave the next its options (`anchored_box`).
pub(super) const MAX_TRIED_NESTING: usize = 2;

/// A record's tags (`Anchoring::from_record`).
const TAG_NAMES: u8 = 1;
const TAG_TARGET: u8 = 2;
const TAG_RULE: u8 = 3;
const TAG_FALLBACK: u8 = 4;
const TAG_TRY: u8 = 5;
const TAG_ZONE: u8 = 6;
const TAG_SCROLL: u8 = 7;
const TAG_FORMULA: u8 = 8;
const TAG_VISIBILITY: u8 = 9;
const TAG_ORDER: u8 = 10;

/// [`Anchoring::visibility`]: the box shows wherever its default anchor is (`position-visibility` without `anchors-visible`).
pub const ANCHOR_UNSEEN_SHOWS: u8 = 1;
/// It does not where it overflows its inset-modified containing block (`no-overflow`).
pub const OVERFLOW_HIDES: u8 = 2;
/// It does not where its default anchor, which it reads, is not found (`anchor-valid`).
pub const ANCHOR_NEEDED: u8 = 8;
/// The node is not visible itself, for the boxes anchored to it.
pub const INVISIBLE: u8 = 4;
/// The lengths a try or a formula gives: the insets, the sizes, the margins, the minimums and the maximums.
const LENGTHS: usize = 14;
/// Most terms in a formula.
pub const MAX_ANCHOR_TERMS: usize = 48;

/// A fallback's flips (`position-try-fallbacks`): `flip-block` swaps the block insets, `flip-inline` the inline ones.
pub const FLIP_BLOCK: u8 = 1;
pub const FLIP_INLINE: u8 = 2;

/// An inset or a size read from an anchor's box.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnchorRule {
    /// 0 left, 1 top, 2 right, 3 bottom, 4 width, 5 height; 6 and 7 the x and y axes in which the box is centered on
    /// that point of the anchor (`anchor-center`, CSS Anchor Positioning 1 §4.1: `Pass::anchor_centered`).
    pub property: u8,
    /// The anchor's name, 0 for the box's default anchor (`position-anchor`).
    pub name: u32,
    /// An edge: how far along the anchor's axis, 0 its left or top, 1 its right or bottom. A size: 0 the anchor's
    /// width, 1 its height.
    pub along: f64,
    /// Pixels added (`calc(anchor(bottom) + 4px)`).
    pub offset: f64,
}

/// A step of a formula (`AnchorFormula`), in postfix order on a stack of pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AnchorTerm {
    /// Pixels, and a percentage of the containing block along the property's axis (a margin's, of its width).
    Length(f64, f64),
    /// An edge of an anchor (`anchor()`) as the property's inset there, or a size of it (`anchor-size()`): `name` and `along` as
    /// a rule's. The `fallback` next terms are its fallback, one value: passed over when the anchor is found, read when not;
    /// with none, the whole formula is invalid.
    Anchor { size: bool, name: u32, along: f64, fallback: u8 },
    Add,
    Subtract,
    Multiply(f64),
    Min,
    Max,
}

/// The value of a property that reads anchors in a way no rule says (`max(anchor(--a right), anchor(--b right))`,
/// `min-width: anchor-size(width)`). Invalid (an anchor not found, no fallback), the property has its initial value.
#[derive(Clone, Debug, PartialEq)]
pub struct AnchorFormula {
    /// Its place in `AnchorTry::lengths`.
    pub property: u8,
    pub terms: Vec<AnchorTerm>,
}

impl AnchorFormula {
    fn valid(&self) -> bool {
        // How many values the terms leave, each fallback one in its anchor's place.
        fn left(terms: &[AnchorTerm]) -> Option<usize> {
            let (mut at, mut values) = (0, 0usize);
            while let Some(term) = terms.get(at) {
                at += 1;
                let limit = crate::flex::LAYOUT_UNIT_MAX;
                match *term {
                    AnchorTerm::Length(px, percent) if px.abs() <= limit && percent.abs() <= 1e6 => values += 1,
                    AnchorTerm::Anchor { along, fallback, .. } if along.abs() <= 1000.0 => {
                        let rest = usize::from(fallback);
                        if rest > 0 && left(terms.get(at..at + rest)?)? != 1 {
                            return None;
                        }
                        (at, values) = (at + rest, values + 1);
                    }
                    AnchorTerm::Multiply(by) if by.abs() <= limit && values >= 1 => {}
                    AnchorTerm::Add | AnchorTerm::Subtract | AnchorTerm::Min | AnchorTerm::Max if values >= 2 => values -= 1,
                    _ => return None,
                }
            }
            Some(values)
        }
        usize::from(self.property) < LENGTHS && self.terms.len() <= MAX_ANCHOR_TERMS && left(&self.terms) == Some(1)
    }

    /// Its pixels, a percentage of `of`, each anchor's edge or size as `read` finds it (`size`, `name`, `along`).
    fn pixels(&self, of: f64, read: impl Fn(bool, u32, f64) -> Option<f64>) -> Option<f64> {
        let (mut stack, mut depth, mut at) = ([0.0; MAX_ANCHOR_TERMS], 0, 0);
        while let Some(term) = self.terms.get(at) {
            at += 1;
            let value = match *term {
                AnchorTerm::Length(px, percent) => px + percent / 100.0 * of,
                AnchorTerm::Anchor { size, name, along, fallback } => match read(size, name, along) {
                    Some(value) => {
                        at += usize::from(fallback);
                        value
                    }
                    None if fallback > 0 => continue,
                    None => return None,
                },
                AnchorTerm::Multiply(by) => {
                    stack[depth - 1] *= by;
                    continue;
                }
                ref both => {
                    depth -= 1;
                    let (a, b) = (stack[depth - 1], stack[depth]);
                    stack[depth - 1] = match both {
                        AnchorTerm::Add => a + b,
                        AnchorTerm::Subtract => a - b,
                        AnchorTerm::Min => a.min(b),
                        _ => a.max(b),
                    };
                    continue;
                }
            };
            stack[depth] = value;
            depth += 1;
        }
        Some(stack[0].clamp(-crate::flex::LAYOUT_UNIT_MAX, crate::flex::LAYOUT_UNIT_MAX))
    }
}

/// An option of an @position-try rule (CSS Anchor Positioning 1 §5.3): its flips, its default anchor and its rules, in
/// place of the box's; and what else it changes of the box's style.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AnchorTry {
    pub flips: u8,
    /// Its default anchor, 0 for none.
    pub target: u32,
    rules: [AnchorRule; MAX_ANCHOR_RULES],
    rule_count: u8,
    formulas: Vec<AnchorFormula>,
    /// Left, top, right, bottom, width, height, then the margins (left, top, right, bottom), the minimum width and height and
    /// the maximum ones: None as the style has it,
    /// `Some(None)` for auto, else pixels and a percentage of the containing block.
    pub lengths: [Option<Option<(f64, f64)>>; LENGTHS],
    /// `justify-self` and `align-self`: 1 start, 2 end, 3 center, 4 stretch, 5 normal; 0 as the style has it.
    pub alignment: [u8; 2],
    /// Its `position-area`, all zero for none.
    pub zone: AnchorZone,
}

/// A `position-area` (CSS Anchor Positioning 1 §3.1): the box's containing block is what it spans of the grid its default
/// anchor's edges and its containing block's make, and what the page wrote where the host's style has something else.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AnchorZone {
    /// The columns, then the rows it spans: a mask of 1 (left, top), 2 (center) and 4 (right, bottom).
    pub tracks: [u8; 2],
    /// The insets written `auto`, a bit by property (`AnchorRule::property`).
    pub autos: u8,
    /// Bits 0 and 1: `justify-self` and `align-self` are `normal`. Bits 2 and 3: the rules of the insets in x and in y
    /// are the area's own, for a host that places the box itself, and are not read here.
    pub ways: u8,
}

impl AnchorZone {
    fn valid(&self) -> bool {
        self.tracks.iter().all(|tracks| (1..=7).contains(tracks)) && self.autos <= 15 && self.ways <= 15
    }

    fn bytes(&self) -> [u8; 4] {
        [self.tracks[0], self.tracks[1], self.autos, self.ways]
    }

    /// The tracks an option of `flips` spans.
    fn flipped(&self, flips: u8) -> [u8; 2] {
        let turn = |tracks: u8, flip: u8| if flips & flip != 0 { tracks & 2 | tracks >> 2 | (tracks & 1) << 2 } else { tracks };
        [turn(self.tracks[0], FLIP_INLINE), turn(self.tracks[1], FLIP_BLOCK)]
    }
}

impl AnchorTry {
    /// Adds a rule (`Anchoring::add_rule`).
    pub fn add_rule(&mut self, rule: AnchorRule) -> bool {
        !self.formulas.iter().any(|own| own.property == rule.property && rule.property < 6) && add_rule(&mut self.rules, &mut self.rule_count, rule)
    }

    /// Adds a formula (`Anchoring::add_formula`).
    pub fn add_formula(&mut self, formula: AnchorFormula) -> bool {
        add_formula(&self.rules[..self.rule_count as usize], &mut self.formulas, formula)
    }
}

/// A node's anchor positioning: the names it is an anchor by, and how it is placed by anchors.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Anchoring {
    names: [u32; MAX_ANCHOR_NAMES],
    name_count: u8,
    /// The default anchor (`position-anchor`), 0 for none.
    target: u32,
    rules: [AnchorRule; MAX_ANCHOR_RULES],
    rule_count: u8,
    formulas: Option<std::sync::Arc<Vec<AnchorFormula>>>,
    fallbacks: [u8; MAX_ANCHOR_FALLBACKS],
    fallback_count: u8,
    /// Those of its fallbacks that are @position-try rules, in their order ([`TRY`] among a fallback's flips).
    tries: Option<std::sync::Arc<Vec<AnchorTry>>>,
    /// Its `position-area`, all zero for none.
    zone: AnchorZone,
    /// How far the window is scrolled, for a fixed box: it follows its default anchor by that, unless that is fixed too.
    scroll: [f64; 2],
    /// Its `position-visibility` ([`ANCHOR_UNSEEN_SHOWS`], [`OVERFLOW_HIDES`]) and whether it is [`INVISIBLE`]; 0 for the
    /// initial `anchors-visible`, on a visible node.
    visibility: u8,
    /// Its `position-try-order`: 0 for the first option that fits, 1 the one that leaves the widest room, 2 the tallest.
    order: u8,
}

/// Where the frame's edges, sizes and lengths are among a record's, which are physical (`Anchoring::framed`).
struct Framing {
    /// By physical inset (left, top, right, bottom), the frame's.
    inset: [u8; 4],
    /// The physical x and y axes run the other way.
    reversed: [bool; 2],
    vertical: bool,
}

impl Framing {
    fn of(frame: frame::Frame) -> Self {
        let own = frame::logical_edges(Edges { left: 0.0, top: 1.0, right: 2.0, bottom: 3.0 }, frame);
        let mut inset = [0; 4];
        for (slot, physical) in [own.left, own.top, own.right, own.bottom].into_iter().enumerate() {
            inset[physical as usize] = slot as u8;
        }
        let (inline, block) = (frame.inline_reversed(), frame.block_reversed());
        let vertical = frame.is_vertical();
        Self { inset, reversed: if vertical { [block, inline] } else { [inline, block] }, vertical }
    }

    fn rule(&self, rule: AnchorRule) -> AnchorRule {
        let (property, along) = match rule.property {
            inset @ 0..=3 => (self.inset[inset as usize], if self.reversed[inset as usize & 1] { 1.0 - rule.along } else { rule.along }),
            // (A size, of the anchor's width when `along` is 0, else of its height.)
            size @ 4..=5 if self.vertical => (9 - size, if rule.along == 0.0 { 1.0 } else { 0.0 }),
            // (`anchor-center` is of `justify-self` and `align-self`: the frame's axes already.)
            other => (other, rule.along),
        };
        AnchorRule { property, along, ..rule }
    }

    fn zone(&self, zone: AnchorZone) -> AnchorZone {
        let mut tracks = zone.tracks;
        for (tracks, reversed) in tracks.iter_mut().zip(self.reversed) {
            if reversed {
                *tracks = *tracks & 2 | *tracks >> 2 | (*tracks & 1) << 2;
            }
        }
        let mut ways = zone.ways;
        if self.vertical {
            tracks.swap(0, 1);
            ways = ways & 3 | (ways & 4) << 1 | (ways & 8) >> 1;
        }
        let autos = (0..4).map(|slot| (zone.autos >> slot & 1) << self.inset[slot]).sum();
        AnchorZone { tracks, autos, ways }
    }

    fn formula(&self, formula: &mut AnchorFormula) {
        let reversed = self.reversed[usize::from(formula.property & 1)];
        for term in &mut formula.terms {
            match term {
                AnchorTerm::Anchor { size: true, along, .. } if self.vertical => *along = 1.0 - *along,
                AnchorTerm::Anchor { size: false, along, .. } if reversed => *along = 1.0 - *along,
                _ => {}
            }
        }
        formula.property = self.length(usize::from(formula.property)) as u8;
    }

    fn length(&self, slot: usize) -> usize {
        match slot {
            0..=3 => usize::from(self.inset[slot]),
            4 | 5 if self.vertical => 9 - slot,
            4 | 5 => slot,
            // (The minimums, then the maximums, each across then down.)
            10.. if self.vertical => slot ^ 1,
            10.. => slot,
            margin => 6 + usize::from(self.inset[margin - 6]),
        }
    }
}

/// Among a fallback's flips, never in a record: the next of the record's tries.
const TRY: u8 = 0x80;

/// Why a record is refused (`Anchoring::from_record`): nothing of it is kept.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnchorRecordError {
    Malformed,
    TooMany,
}

impl Anchoring {
    /// The same in the terms of `frame` (`frame.rs`): its insets, its sizes, its margins and its area's tracks.
    fn framed(&self, frame: frame::Frame) -> Self {
        let mut framed = self.clone();
        if frame == frame::Frame::HORIZONTAL {
            return framed;
        }
        let to = Framing::of(frame);
        framed.rules = framed.rules.map(|rule| to.rule(rule));
        framed.formulas.as_mut().map(std::sync::Arc::make_mut).into_iter().flatten().for_each(|formula| to.formula(formula));
        framed.zone = to.zone(self.zone);
        framed.scroll = turned(self.scroll, frame);
        if to.vertical && self.order != 0 {
            framed.order = 3 - self.order;
        }
        for tried in framed.tries.as_mut().map(std::sync::Arc::make_mut).into_iter().flatten() {
            tried.rules = tried.rules.map(|rule| to.rule(rule));
            tried.formulas.iter_mut().for_each(|formula| to.formula(formula));
            tried.zone = to.zone(tried.zone);
            let lengths = tried.lengths;
            for (slot, length) in lengths.into_iter().enumerate() {
                tried.lengths[to.length(slot)] = length;
            }
        }
        framed
    }

    pub fn names(&self) -> &[u32] {
        &self.names[..self.name_count as usize]
    }

    pub fn target(&self) -> Option<u32> {
        (self.target != 0).then_some(self.target)
    }

    pub fn rules(&self) -> &[AnchorRule] {
        &self.rules[..self.rule_count as usize]
    }

    pub fn formulas(&self) -> &[AnchorFormula] {
        self.formulas.as_deref().map_or(&[], Vec::as_slice)
    }

    pub fn fallbacks(&self) -> &[u8] {
        &self.fallbacks[..self.fallback_count as usize]
    }

    /// Whether anchors place its box: it has a rule, a try that may, or a default anchor, which gives it another
    /// containing block in a scroll container (`Pass::scrollable_block`).
    pub fn places(&self) -> bool {
        self.rule_count > 0 || self.formulas.is_some() || self.target != 0 || self.tries.is_some() || self.visibility & (OVERFLOW_HIDES | ANCHOR_NEEDED) != 0
    }

    /// Its option `at`, 0 its own rules, then its fallbacks: the flips, and the try when it is one.
    fn option(&self, at: usize) -> (u8, Option<&AnchorTry>) {
        let Some(at) = at.checked_sub(1) else { return (0, None) };
        let flips = self.fallbacks()[at];
        if flips & TRY == 0 {
            return (flips, None);
        }
        let nth = self.fallbacks()[..at].iter().filter(|flips| **flips & TRY != 0).count();
        (flips & !TRY, self.tries.as_ref().and_then(|tries| tries.get(nth)))
    }

    /// Adds a try to its fallbacks; false past [`MAX_ANCHOR_FALLBACKS`].
    pub fn add_try(&mut self, tried: AnchorTry) -> bool {
        let at = self.fallback_count as usize;
        if tried.zone != AnchorZone::default() && !tried.zone.valid() || tried.flips & !(FLIP_BLOCK | FLIP_INLINE) != 0 || at >= MAX_ANCHOR_FALLBACKS {
            return false;
        }
        self.fallbacks[at] = tried.flips | TRY;
        self.fallback_count += 1;
        std::sync::Arc::make_mut(self.tries.get_or_insert_default()).push(tried);
        true
    }

    /// Adds a name it is an anchor by (not 0); false past [`MAX_ANCHOR_NAMES`].
    pub fn add_name(&mut self, name: u32) -> bool {
        let at = self.name_count as usize;
        if name == 0 || at >= MAX_ANCHOR_NAMES {
            return false;
        }
        self.names[at] = name;
        self.name_count += 1;
        true
    }

    pub fn set_target(&mut self, name: u32) {
        self.target = name;
    }

    /// Its `position-area`; false for one out of range.
    pub fn set_zone(&mut self, zone: AnchorZone) -> bool {
        if zone.valid() {
            self.zone = zone;
        }
        zone.valid()
    }

    /// How far the window is scrolled, for a fixed box anchored to boxes that are not; false when out of range.
    pub fn set_scroll(&mut self, scroll: [f64; 2]) -> bool {
        let valid = scroll.iter().all(|by| by.is_finite() && by.abs() <= crate::flex::LAYOUT_UNIT_MAX);
        if valid {
            self.scroll = scroll;
        }
        valid
    }

    /// The `position-area` of its option `at`, if it has one.
    fn zone(&self, at: usize) -> Option<AnchorZone> {
        Some(self.option(at).1.map_or(self.zone, |tried| tried.zone)).filter(AnchorZone::valid)
    }

    /// Adds a rule; false past [`MAX_ANCHOR_RULES`], for a second rule of its property, or for a property past 7 or a
    /// fraction or offset out of range.
    pub fn add_rule(&mut self, rule: AnchorRule) -> bool {
        !self.formulas().iter().any(|own| own.property == rule.property && rule.property < 6) && add_rule(&mut self.rules, &mut self.rule_count, rule)
    }

    /// Adds a formula; false for a second value of its property, or for terms that do not leave one value.
    pub fn add_formula(&mut self, formula: AnchorFormula) -> bool {
        add_formula(&self.rules[..self.rule_count as usize], std::sync::Arc::make_mut(self.formulas.get_or_insert_default()), formula)
    }

    /// Adds a fallback's flips ([`FLIP_BLOCK`], [`FLIP_INLINE`]); false past [`MAX_ANCHOR_FALLBACKS`] or for another
    /// bit.
    pub fn add_fallback(&mut self, flips: u8) -> bool {
        let at = self.fallback_count as usize;
        if flips & !(FLIP_BLOCK | FLIP_INLINE) != 0 || at >= MAX_ANCHOR_FALLBACKS {
            return false;
        }
        self.fallbacks[at] = flips;
        self.fallback_count += 1;
        true
    }

    /// A record read whole, little-endian: entries, each a tag then its fields. 1, names: a count from 1 then each name
    /// (a `u32`, not 0); 2, the default anchor: a name; 3, a rule: its property (a byte, 0 to 7), its anchor's name (0
    /// for the default anchor), its fraction and its offset (`f64`, finite); 4, a fallback: its flips (a byte, bits 0
    /// and 1); 5, a try among the fallbacks: its flips, its default anchor's name or 0, its `justify-self` and
    /// `align-self` (`AnchorTry::alignment`, a byte each), a count of lengths then each (its place in
    /// `AnchorTry::lengths`, a byte; 0 for auto, or 1 and its pixels and percentage, `f64`), a count of rules then each
    /// as in 3 without the tag, then its area as in 6, all zero for none; 6, its `position-area` (once): the columns and the
    /// rows, the automatic insets and the ways (`AnchorZone`, a byte each); 7, how far the window is scrolled across and
    /// down (once, `f64`, not both 0), for a fixed box; 8, a formula (`AnchorFormula`): its property (a byte, 0 to 13), a count
    /// of terms then each: 0 and its pixels and percentage (`f64`), 1 (an edge) or 2 (a size) and its anchor's name, its fraction
    /// (`f64`) and how many of the next terms are its fallback (a byte), 3 add, 4 subtract, 5 and what it multiplies by (`f64`),
    /// 6 minimum, 7 maximum. A try has, after its area, a count of formulas then each as in 8 without the tag. A field cut short, an unknown tag, a name 0, a value out of range, names or a default anchor given twice,
    /// or two rules of one property are `Malformed`; more names, rules or fallbacks than the bounds `TooMany`. An empty record is an empty anchoring.
    pub fn from_record(bytes: &[u8]) -> Result<Anchoring, AnchorRecordError> {
        use AnchorRecordError::{Malformed, TooMany};
        struct Reader<'a> {
            bytes: &'a [u8],
        }
        impl Reader<'_> {
            fn take<const N: usize>(&mut self) -> Result<[u8; N], AnchorRecordError> {
                let (head, rest) = self.bytes.split_first_chunk::<N>().ok_or(Malformed)?;
                self.bytes = rest;
                Ok(*head)
            }
            fn byte(&mut self) -> Result<u8, AnchorRecordError> {
                Ok(self.take::<1>()?[0])
            }
            fn name(&mut self) -> Result<u32, AnchorRecordError> {
                Ok(u32::from_le_bytes(self.take()?))
            }
            fn float(&mut self) -> Result<f64, AnchorRecordError> {
                Ok(f64::from_le_bytes(self.take()?))
            }
            fn formula(&mut self) -> Result<AnchorFormula, AnchorRecordError> {
                let property = self.byte()?;
                let count = self.byte()?;
                if usize::from(count) > MAX_ANCHOR_TERMS {
                    return Err(TooMany);
                }
                let mut terms = Vec::with_capacity(count.into());
                for _ in 0..count {
                    terms.push(match self.byte()? {
                        0 => AnchorTerm::Length(self.float()?, self.float()?),
                        tag @ 1..=2 => AnchorTerm::Anchor { size: tag == 2, name: self.name()?, along: self.float()?, fallback: self.byte()? },
                        3 => AnchorTerm::Add,
                        4 => AnchorTerm::Subtract,
                        5 => AnchorTerm::Multiply(self.float()?),
                        6 => AnchorTerm::Min,
                        7 => AnchorTerm::Max,
                        _ => return Err(Malformed),
                    });
                }
                Ok(AnchorFormula { property, terms })
            }
        }
        let mut reader = Reader { bytes };
        let mut anchoring = Anchoring::default();
        let (mut named, mut targeted) = (false, false);
        while !reader.bytes.is_empty() {
            match reader.byte()? {
                TAG_NAMES => {
                    let count = reader.byte()? as usize;
                    if named || count == 0 {
                        return Err(Malformed);
                    }
                    if count > MAX_ANCHOR_NAMES {
                        return Err(TooMany);
                    }
                    named = true;
                    for _ in 0..count {
                        if !anchoring.add_name(reader.name()?) {
                            return Err(Malformed);
                        }
                    }
                }
                TAG_TARGET => {
                    let name = reader.name()?;
                    if targeted || name == 0 {
                        return Err(Malformed);
                    }
                    targeted = true;
                    anchoring.target = name;
                }
                TAG_RULE => {
                    let rule = AnchorRule { property: reader.byte()?, name: reader.name()?, along: reader.float()?, offset: reader.float()? };
                    if anchoring.rule_count as usize >= MAX_ANCHOR_RULES {
                        return Err(TooMany);
                    }
                    if !anchoring.add_rule(rule) {
                        return Err(Malformed);
                    }
                }
                TAG_FALLBACK => {
                    let flips = reader.byte()?;
                    if anchoring.fallback_count as usize >= MAX_ANCHOR_FALLBACKS {
                        return Err(TooMany);
                    }
                    if !anchoring.add_fallback(flips) {
                        return Err(Malformed);
                    }
                }
                TAG_TRY => {
                    let mut tried = AnchorTry { flips: reader.byte()?, target: reader.name()?, alignment: [reader.byte()?, reader.byte()?], ..AnchorTry::default() };
                    if tried.alignment.iter().any(|way| *way > 5) {
                        return Err(Malformed);
                    }
                    for _ in 0..reader.byte()? {
                        let slot = tried.lengths.get_mut(reader.byte()? as usize).filter(|slot| slot.is_none()).ok_or(Malformed)?;
                        *slot = Some(match reader.byte()? {
                            0 => None,
                            1 => Some((reader.float()?, reader.float()?)).filter(|(px, percent)| {
                                px.is_finite() && px.abs() <= crate::flex::LAYOUT_UNIT_MAX && percent.is_finite() && percent.abs() <= 1e6
                            }),
                            _ => return Err(Malformed),
                        });
                    }
                    for _ in 0..reader.byte()? {
                        let rule = AnchorRule { property: reader.byte()?, name: reader.name()?, along: reader.float()?, offset: reader.float()? };
                        if !tried.add_rule(rule) {
                            return Err(Malformed);
                        }
                    }
                    let [x, y, autos, ways] = reader.take::<4>()?;
                    tried.zone = AnchorZone { tracks: [x, y], autos, ways };
                    for _ in 0..reader.byte()? {
                        if !tried.add_formula(reader.formula()?) {
                            return Err(Malformed);
                        }
                    }
                    if anchoring.fallback_count as usize >= MAX_ANCHOR_FALLBACKS {
                        return Err(TooMany);
                    }
                    if !anchoring.add_try(tried) {
                        return Err(Malformed);
                    }
                }
                TAG_ZONE => {
                    let [x, y, autos, ways] = reader.take::<4>()?;
                    if anchoring.zone != AnchorZone::default() || !anchoring.set_zone(AnchorZone { tracks: [x, y], autos, ways }) {
                        return Err(Malformed);
                    }
                }
                TAG_SCROLL => {
                    let scroll = [reader.float()?, reader.float()?];
                    if anchoring.scroll != [0.0; 2] || scroll == [0.0; 2] || !anchoring.set_scroll(scroll) {
                        return Err(Malformed);
                    }
                }
                TAG_FORMULA => {
                    if !anchoring.add_formula(reader.formula()?) {
                        return Err(Malformed);
                    }
                }
                TAG_VISIBILITY => {
                    let visibility = reader.byte()?;
                    if anchoring.visibility != 0 || !(1..=15).contains(&visibility) {
                        return Err(Malformed);
                    }
                    anchoring.visibility = visibility;
                }
                TAG_ORDER => {
                    let order = reader.byte()?;
                    if anchoring.order != 0 || !(1..=2).contains(&order) {
                        return Err(Malformed);
                    }
                    anchoring.order = order;
                }
                _ => return Err(Malformed),
            }
        }
        Ok(anchoring)
    }

    /// Its record (`from_record` reads it back).
    pub fn to_record(&self) -> Vec<u8> {
        let mut bytes = Vec::new();
        if self.name_count > 0 {
            bytes.extend([TAG_NAMES, self.name_count]);
            for name in self.names() {
                bytes.extend(name.to_le_bytes());
            }
        }
        if self.target != 0 {
            bytes.push(TAG_TARGET);
            bytes.extend(self.target.to_le_bytes());
        }
        for rule in self.rules() {
            bytes.extend([TAG_RULE, rule.property]);
            bytes.extend(rule.name.to_le_bytes());
            bytes.extend(rule.along.to_le_bytes());
            bytes.extend(rule.offset.to_le_bytes());
        }
        let formula = |bytes: &mut Vec<u8>, formula: &AnchorFormula| {
            bytes.extend([formula.property, formula.terms.len() as u8]);
            for term in &formula.terms {
                match *term {
                    AnchorTerm::Length(px, percent) => {
                        bytes.push(0);
                        bytes.extend(px.to_le_bytes());
                        bytes.extend(percent.to_le_bytes());
                    }
                    AnchorTerm::Anchor { size, name, along, fallback } => {
                        bytes.push(1 + u8::from(size));
                        bytes.extend(name.to_le_bytes());
                        bytes.extend(along.to_le_bytes());
                        bytes.push(fallback);
                    }
                    AnchorTerm::Add => bytes.push(3),
                    AnchorTerm::Subtract => bytes.push(4),
                    AnchorTerm::Multiply(by) => {
                        bytes.push(5);
                        bytes.extend(by.to_le_bytes());
                    }
                    AnchorTerm::Min => bytes.push(6),
                    AnchorTerm::Max => bytes.push(7),
                }
            }
        };
        for own in self.formulas() {
            bytes.push(TAG_FORMULA);
            formula(&mut bytes, own);
        }
        if self.zone != AnchorZone::default() {
            bytes.push(TAG_ZONE);
            bytes.extend(self.zone.bytes());
        }
        if self.scroll != [0.0; 2] {
            bytes.push(TAG_SCROLL);
            self.scroll.iter().for_each(|by| bytes.extend(by.to_le_bytes()));
        }
        if self.visibility != 0 {
            bytes.extend([TAG_VISIBILITY, self.visibility]);
        }
        if self.order != 0 {
            bytes.extend([TAG_ORDER, self.order]);
        }
        for at in 1..=self.fallback_count as usize {
            let (flips, tried) = self.option(at);
            let Some(tried) = tried else {
                bytes.extend([TAG_FALLBACK, flips]);
                continue;
            };
            bytes.extend([TAG_TRY, flips]);
            bytes.extend(tried.target.to_le_bytes());
            bytes.extend(tried.alignment);
            bytes.push(tried.lengths.iter().flatten().count() as u8);
            for (slot, length) in tried.lengths.iter().enumerate() {
                match length {
                    None => {}
                    Some(None) => bytes.extend([slot as u8, 0]),
                    Some(Some((px, percent))) => {
                        bytes.extend([slot as u8, 1]);
                        bytes.extend(px.to_le_bytes());
                        bytes.extend(percent.to_le_bytes());
                    }
                }
            }
            bytes.push(tried.rule_count);
            for rule in &tried.rules[..tried.rule_count as usize] {
                bytes.push(rule.property);
                bytes.extend(rule.name.to_le_bytes());
                bytes.extend(rule.along.to_le_bytes());
                bytes.extend(rule.offset.to_le_bytes());
            }
            bytes.extend(tried.zone.bytes());
            bytes.push(tried.formulas.len() as u8);
            tried.formulas.iter().for_each(|own| formula(&mut bytes, own));
        }
        bytes
    }
}

/// Adds a rule to a record's or a try's (`Anchoring::add_rule`).
fn add_rule(rules: &mut [AnchorRule; MAX_ANCHOR_RULES], count: &mut u8, rule: AnchorRule) -> bool {
    let at = *count as usize;
    let valid = rule.property <= 7
        && rule.along.is_finite()
        && rule.along.abs() <= 1000.0
        && rule.offset.is_finite()
        && rule.offset.abs() <= crate::flex::LAYOUT_UNIT_MAX;
    if !valid || at >= MAX_ANCHOR_RULES || rules[..at].iter().any(|own| own.property == rule.property) {
        return false;
    }
    rules[at] = rule;
    *count += 1;
    true
}

/// Adds a formula to a record's or a try's (`Anchoring::add_formula`).
fn add_formula(rules: &[AnchorRule], formulas: &mut Vec<AnchorFormula>, formula: AnchorFormula) -> bool {
    let taken = rules.iter().any(|rule| rule.property < 6 && rule.property == formula.property) || formulas.iter().any(|own| own.property == formula.property);
    let added = !taken && formula.valid();
    if added {
        formulas.push(formula);
    }
    added
}

/// What an anchored box's option gives its insets (left, top, right, bottom) and sizes (width, height), in its
/// containing block's padding box: `None` where its style stands (no rule, or a rule whose anchor is not found: its
/// style holds the declaration's fallback), `Some(None)` for `auto` (a flipped automatic inset); the axes it flips;
/// the insets set at their anchor's center (a bit by property); the point its margin box is centered on in x and y
/// (`anchor-center`: an anchor's center, from the containing block's padding box).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct AnchorValues {
    pub values: [Option<Option<f64>>; 6],
    /// The margins (left, top, right, bottom) and the self-alignment a try gives, before the flips.
    pub margins: [Option<Option<f64>>; 4],
    /// The minimum width and height, then the maximum ones: `Some(None)` for `auto`, for `none`.
    pub limits: [Option<Option<f64>>; 4],
    pub alignment: [u8; 2],
    pub flips: u8,
    pub centered: u8,
    pub centers: [Option<f64>; 2],
    /// The containing block's edges' distances from those of the block the box is moved back inside (left, top, right,
    /// bottom, negative outside it), and that block's size: the one a `position-area` is in, the page for a fixed box; an
    /// edge a scroll container scrolls to is `UNLIMITED` away.
    pub outer: ([f64; 4], (f64, f64)),
    /// The containing block is a `position-area`.
    pub in_area: bool,
}

/// The inset (0 left, 1 top, 2 right, 3 bottom), in a containing block `cb`, of a point along an anchor's box.
fn inset_at(inset: u8, along: f64, [x, y, width, height]: [f64; 4], cb: (f64, f64)) -> f64 {
    match inset {
        0 => x + along * width,
        1 => y + along * height,
        2 => cb.0 - (x + along * width),
        _ => cb.1 - (y + along * height),
    }
}

/// Further than any box: the edge of a block on the side it scrolls to, where nothing moves a box back.
const UNLIMITED: f64 = crate::flex::LAYOUT_UNIT_MAX * 4.0;

impl AnchorValues {
    /// By its place in `AnchorTry::lengths`.
    fn slot(&mut self, slot: usize) -> &mut Option<Option<f64>> {
        match slot {
            0..=5 => &mut self.values[slot],
            6..=9 => &mut self.margins[slot - 6],
            _ => &mut self.limits[slot - 10],
        }
    }

    /// A box's style with the option's insets and sizes where it gives them (`left: 10px`, `width: 40px`); in an axis
    /// it flips, its margins swapped and its self-alignment's start and end too (CSS Anchor Positioning 1 §5.1.1: a
    /// flip swaps the inset, margin and self-alignment values of that axis).
    pub(super) fn restyled(&self, style: &Style) -> Style {
        let mut style = style.clone();
        let margins = [&mut style.margin.left, &mut style.margin.top, &mut style.margin.right, &mut style.margin.bottom];
        for (slot, value) in margins.into_iter().zip(self.margins) {
            if let Some(value) = value {
                *slot = value.map_or(Length::Auto, Length::Points);
            }
        }
        if let Some(way) = [Justify::Start, Justify::End, Justify::Center, Justify::Stretch, Justify::Normal].get(usize::from(self.alignment[0]).wrapping_sub(1)) {
            style.justify_self.value = *way;
        }
        if let Some(way) = [Align::FlexStart, Align::FlexEnd, Align::Center, Align::Stretch, Align::Normal].get(usize::from(self.alignment[1]).wrapping_sub(1)) {
            style.align_self = *way;
        }
        if self.flips & FLIP_INLINE != 0 {
            std::mem::swap(&mut style.margin.left, &mut style.margin.right);
            style.justify_self.value = match style.justify_self.value {
                Justify::Start => Justify::End,
                Justify::End => Justify::Start,
                other => other,
            };
        }
        if self.flips & FLIP_BLOCK != 0 {
            std::mem::swap(&mut style.margin.top, &mut style.margin.bottom);
            style.align_self = match style.align_self {
                Align::FlexStart => Align::FlexEnd,
                Align::FlexEnd => Align::FlexStart,
                other => other,
            };
        }
        let limits = [&mut style.min_width, &mut style.min_height, &mut style.max_width, &mut style.max_height];
        for (slot, value) in limits.into_iter().zip(self.limits) {
            if let Some(value) = value {
                *slot = value.map_or(Length::Auto, |value| Length::Points(value.max(0.0)));
            }
        }
        let slots = [
            &mut style.inset.left,
            &mut style.inset.top,
            &mut style.inset.right,
            &mut style.inset.bottom,
            &mut style.width,
            &mut style.height,
        ];
        for (slot, value) in slots.into_iter().zip(self.values) {
            if let Some(value) = value {
                *slot = value.map_or(Length::Auto, Length::Points);
            }
        }
        style
    }

    /// The border box an anchored width (`row`) or height gives a box of `style` (its `restyled` one) in a containing
    /// block `cb` (CSS Anchor Positioning 1 §5.1: `anchor-size()` is the size property's value), within its minimum
    /// and maximum.
    pub(super) fn size(&self, style: &Style, row: bool, (cb_width, cb_height): (f64, f64)) -> Option<f64> {
        let size = self.values[if row { 4 } else { 5 }].flatten()?.max(0.0);
        let padding = style.padding.resolve(Some(cb_width));
        let (reference, extra) = if row {
            (cb_width, style.border.horizontal() + padding.horizontal())
        } else {
            (cb_height, style.border.vertical() + padding.vertical())
        };
        let size = dimension(Length::Points(size), Some(reference), extra, style)?;
        Some(clamp_dimension(size, style, row, Some(reference), extra))
    }
}

/// A map of points (x, y, z, 1), row by row.
type Matrix = [[f64; 4]; 4];

/// Where a box's transformation draws its points and those of what is in it, about its border box's corner
/// (`LayoutSource::drawing`): read to find where anchors are, it changes no other box's place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Drawing {
    /// Its own points.
    pub own: Matrix,
    /// Those of the boxes in it: its own map, but the depth it does not keep, seen by its `perspective`.
    pub content: Matrix,
}

/// `inner` then `outer`.
fn through(outer: &Matrix, inner: &Matrix) -> Matrix {
    std::array::from_fn(|row| std::array::from_fn(|column| (0..4).map(|k| outer[row][k] * inner[k][column]).sum()))
}

/// `map` about the point (`x`, `y`) instead of the origin.
fn about(map: &Matrix, x: f64, y: f64) -> Matrix {
    let mut map = *map;
    for row in &mut map {
        row[3] -= row[0] * x + row[1] * y;
    }
    let far = map[3];
    for column in 0..4 {
        map[0][column] += x * far[column];
        map[1][column] += y * far[column];
    }
    map
}

/// How far something moves right and down, along the axes of `frame`; and back.
fn turned([right, down]: [f64; 2], frame: frame::Frame) -> [f64; 2] {
    let (inline, block) = if frame.is_vertical() { (down, right) } else { (right, down) };
    [if frame.inline_reversed() { -inline } else { inline }, if frame.block_reversed() { -block } else { block }]
}

fn turned_back([inline, block]: [f64; 2], frame: frame::Frame) -> [f64; 2] {
    let (inline, block) = (if frame.inline_reversed() { -inline } else { inline }, if frame.block_reversed() { -block } else { block });
    if frame.is_vertical() { [block, inline] } else { [inline, block] }
}

/// The page's own block (the window), whose content goes the root element's way (the principal writing mode, CSS Writing
/// Modes 3 §8), `frame`, while the pass has it as `horizontal-tb`: where its padding box is, and its size, in physical terms.
#[derive(Clone, Copy, Debug)]
pub(super) struct PageBlock {
    frame: frame::Frame,
    origin: (f64, f64),
    size: (f64, f64),
}

/// `Pass::scrollable_block`'s answer.
type ScrollableBlock = ((f64, f64), (f64, f64), [f64; 4]);

/// The rectangle around a box's corners through a map (divided by their distance whatever its sign, as Chromium's).
fn drawn(map: &Matrix, [x, y, width, height]: [f64; 4]) -> [f64; 4] {
    let corners = [(x, y), (x + width, y), (x, y + height), (x + width, y + height)].map(|(x, y)| {
        let at = |row: usize| map[row][0] * x + map[row][1] * y + map[row][3];
        let far = if at(3) == 0.0 { 1.0 } else { at(3) };
        (at(0) / far, at(1) / far)
    });
    let around = |along: fn(&(f64, f64)) -> f64| {
        let least = corners.iter().map(along).fold(f64::INFINITY, f64::min);
        (least, corners.iter().map(along).fold(f64::NEG_INFINITY, f64::max) - least)
    };
    let ((left, width), (top, height)) = (around(|corner| corner.0), around(|corner| corner.1));
    [left, top, width, height]
}

/// A box an anchor name names among those laid out in a containing block (`Pass::anchor_scope`): its border box from
/// the containing block's border box, and its place in tree order (`AnchorScope`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorBox {
    name: u32,
    order: u64,
    rect: [f64; 4],
    /// How far left and up it is scrolled from there, by the scroll containers around it and with the anchored boxes it is
    /// or is in (`ScrolledAbsolute`).
    scroll: [f64; 2],
    /// It is fixed, or in a fixed box: the window's scroll does not move it.
    fixed: bool,
    /// Something of it shows: it is visible, in no anchored box that is not (`UNSEEN`), and not scrolled out of a
    /// scroll container below the containing block.
    seen: bool,
}

/// An anchored box placed in the containing block `cb` (its children's results from `result_base`) that its default anchor's
/// scroll moved: by how much, for those anchored to it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ScrolledAbsolute {
    cb: u32,
    result_base: u32,
    node: u32,
    scroll: [f64; 2],
}

/// A box the walk for anchors comes to (`Pass::add_anchor_boxes`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorStep {
    record: u32,
    /// Its parent's border box.
    x: f64,
    y: f64,
    /// And that one's size and frame.
    size: (f64, f64),
    frame: frame::Frame,
    /// The transformations around it (`Workspace::anchor_maps`).
    around: Option<u32>,
    /// The scroll of the containers around it: for a box in flow, and for an absolute one (up to its containing block).
    flow: [f64; 2],
    held: [f64; 2],
    fixed: bool,
    /// What the scroll containers around it leave seen (left, top, right, bottom), where it is scrolled to: for a box in
    /// flow, and for an absolute one.
    flow_clip: [f64; 4],
    held_clip: [f64; 4],
    /// It is in an anchored box that is not shown.
    unseen: bool,
}

/// No scroll container around.
const UNCLIPPED: [f64; 4] = [f64::NEG_INFINITY, f64::NEG_INFINITY, f64::INFINITY, f64::INFINITY];

/// Whether something of a box is inside a clip. An empty one is on its edge too, as an intersection observer has it (Chromium
/// 152, probed: an anchor that only touches the edge hides its box, one of no height there does not).
fn shows([x, y, width, height]: [f64; 4], [left, top, right, bottom]: [f64; 4]) -> bool {
    let (across, down) = ((x + width).min(right) - x.max(left), (y + height).min(bottom) - y.max(top));
    if width > 0.0 && height > 0.0 { across > 0.0 && down > 0.0 } else { across >= 0.0 && down >= 0.0 }
}

/// The anchor boxes of a containing block laying out its absolute boxes, from `start` in `Workspace::anchor_boxes`:
/// its node and the base of its children's results. Each box's order is the index of the child of the containing
/// block it is in, then the order it was found in: the walk finds a child's boxes in tree order, the absolute boxes
/// placed later come after the others of their child (`note_anchor_box`). Sorted by name and order up to `sorted`
/// when read; those added since follow, in the order they came, until they are more than the square root of those
/// (`anchor_scope`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct AnchorScope {
    cb: u32,
    result_base: u32,
    start: u32,
    found: u32,
    sorted: u32,
}

/// An absolute box placed in a containing block before its anchor boxes were found (`Pass::note_anchor_box`): the
/// block's node and the base of its children's results, the child of the block it is in, the box's record and the
/// border box it is placed from.
#[derive(Clone, Copy, Debug)]
pub(crate) struct PlacedAbsolute {
    cb: u32,
    result_base: u32,
    child: u32,
    record: u32,
    parent: Option<[f64; 4]>,
}

/// Where an absolute box is laid out, for its anchors: its containing block's node, the base of that block's
/// children's results and how many, the child of the block it is in (for its order among the anchors), and its
/// containing block's origin (the padding box's, or a grid area's) in the block's border box.
#[derive(Clone, Copy, Debug)]
pub(super) struct AnchorSite {
    pub cb: u32,
    pub result_base: u32,
    pub count: u32,
    pub child: u32,
    pub origin: (f64, f64),
    /// The block's padding, and its padding box's size.
    pub padding: Edges,
    pub size: (f64, f64),
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// An absolute box's anchoring when anchors place it (`Anchoring::places`).
    pub(super) fn placing_anchoring(&self, node: u32) -> Option<Anchoring> {
        if !self.source.has_anchors() || node & VARIANT != 0 {
            return None;
        }
        self.source.anchoring(node).filter(|anchoring| anchoring.places()).cloned()
    }

    /// The scope of the containing block at `site`, when its anchor boxes are found.
    fn anchor_scope_of(&self, cb: u32, result_base: u32) -> Option<usize> {
        let at = self.ws.anchor_scopes.len().checked_sub(1)?;
        let scope = self.ws.anchor_scopes[at];
        (scope.cb == cb && scope.result_base == result_base).then_some(at)
    }

    /// The start of the anchor boxes of the containing block at `site` and the end of those sorted (`AnchorScope`),
    /// found the first time one of its absolute boxes reads them by one walk of what is laid out in it: its children's
    /// boxes and everything in them, and the absolute boxes placed in it so far that its results do not hold yet
    /// (`note_anchor_box`).
    fn anchor_scope(&mut self, site: AnchorSite) -> Result<(usize, usize), PassError> {
        let at = match self.anchor_scope_of(site.cb, site.result_base) {
            Some(at) => at,
            None => {
                let start = self.ws.anchor_boxes.len() as u32;
                let scope = AnchorScope { cb: site.cb, result_base: site.result_base, start, found: 0, sorted: start };
                push(&mut self.ws.anchor_scopes, scope)?;
                let at = self.ws.anchor_scopes.len() - 1;
                for index in 0..site.count {
                    let record = self.ws.results[(site.result_base + index) as usize];
                    if record != NONE {
                        self.add_anchor_boxes(at, index, record, None)?;
                    }
                }
                for index in 0..self.ws.anchor_placed.len() {
                    let placed = self.ws.anchor_placed[index];
                    if placed.cb == site.cb && placed.result_base == site.result_base {
                        self.add_anchor_boxes(at, placed.child, placed.record, placed.parent)?;
                    }
                }
                at
            }
        };
        let scope = &mut self.ws.anchor_scopes[at];
        let (start, sorted, end) = (scope.start as usize, scope.sorted as usize, self.ws.anchor_boxes.len());
        // Each box both an anchor and anchored adds one: sorted again only when those added since are more than the
        // square root of the others, so that a read scans no more than that and the sorts of a containing block's
        // boxes cost their number to the power 1.5 at most (review of breaks-land, item 3: once each, the square).
        if (end - sorted).pow(2) > (sorted - start).max(64) {
            // (Stable, and the boxes added since the last sort are a run after sorted ones: about one pass.)
            self.ws.anchor_boxes[start..].sort_by_key(|anchor| (anchor.name, anchor.order));
            #[cfg(test)]
            {
                self.ws.anchor_sorted += end - start;
            }
            scope.sorted = end as u32;
        }
        Ok((start, scope.sorted as usize))
    }

    /// Adds to the scope `at` the anchor boxes of the box `record` (in its containing block's child `child`; its
    /// parent's border box, in the containing block's, `parent`; None for the block itself) and of the boxes laid out in it, in tree order; not
    /// the absolute boxes it leaves to the containing block (`PENDING`, placed later). Each record once: no longer
    /// than the records. A box is where the transformations on it and around it, below the containing block, draw it:
    /// the rectangle around its corners through all of them (Chromium 152, probed: two turns of 45° give the box of one
    /// of 90°, not the box of a box; the containing block's own transformation draws the anchored box too, and does not
    /// count). It is where it is laid out, beside how far the scroll containers below that block have scrolled it
    /// (`UiDocument::set_scroll`).
    fn add_anchor_boxes(&mut self, at: usize, child: u32, record: u32, parent: Option<[f64; 4]>) -> Result<(), PassError> {
        // (A failed push fails the pass: the walk's stack, taken, is not given back then.)
        let mut stack = std::mem::take(&mut self.ws.anchor_walk);
        stack.clear();
        self.ws.anchor_maps.clear();
        // The walk is in physical terms, each record in its parent's frame; what it finds, in the pass's: from the containing
        // block's own corner there, whose size does not matter as it is turned back about the same one.
        let (x, y, width, height) = frame::physical_rect(parent.unwrap_or_default().into(), self.frame, (0.0, 0.0));
        let above = parent.filter(|_| !self.uniform).and_then(|_| self.source.parent(self.source_of(self.ws.records[record as usize].node)));
        let frame = above.map_or(self.frame, |above| self.frame_of(above));
        push(&mut stack, AnchorStep { record, x, y, size: (width, height), frame, around: None, flow: [0.0; 2], held: [0.0; 2], fixed: false, flow_clip: UNCLIPPED, held_clip: UNCLIPPED, unseen: false })?;
        let mut budget = self.ws.records.len();
        let mut found = self.ws.anchor_scopes[at].found;
        while let Some(AnchorStep { record, x, y, size, frame, around, flow, held, fixed, flow_clip, held_clip, unseen }) = stack.pop() {
            if budget == 0 {
                break;
            }
            budget -= 1;
            let laid = self.ws.records[record as usize];
            if laid.flags & PENDING != 0 {
                continue;
            }
            let source = self.source_of(laid.node);
            // (In a transformed box, it is fixed in that one.)
            let position = self.source.style(source).position;
            let own_fixed = around.is_none() && position == Position::Fixed;
            let fixed = fixed || own_fixed;
            let (mut scroll, clip) = match position {
                Position::Fixed if own_fixed => ([0.0; 2], UNCLIPPED),
                Position::Absolute | Position::Fixed => (held, held_clip),
                _ => (flow, flow_clip),
            };
            let unseen = unseen || laid.unseen();
            let AnchorScope { cb, result_base, .. } = self.ws.anchor_scopes[at];
            // (Only a box out of flow is placed by an anchor: the others look through no list.)
            let mut scrolled = self.ws.anchor_scrolled.iter().rev().filter(|_| position.out_of_flow());
            let moved = scrolled.find(|moved| (moved.cb, moved.result_base, moved.node) == (cb, result_base, laid.node));
            // (It is placed where its anchor's scroll moved it.)
            let back = moved.map_or([0.0; 2], |moved| turned_back(moved.scroll, self.frame));
            scroll = [scroll[0] + back[0], scroll[1] + back[1]];
            let (left, top, width, height) = frame::physical_rect((laid.x, laid.y, laid.width, laid.height), frame, size);
            let (x, y) = (x + left + back[0], y + top + back[1]);
            let rect = [x, y, width, height];
            let before = around.map(|at: u32| self.ws.anchor_maps[at as usize]);
            let own = self.source.drawing(source, width, height);
            let (map, content) = match (before, own) {
                (None, None) => (None, None),
                // (It keeps no depth: what is in it is flat on it.)
                (Some(before), None) => (Some(before), Some(before.map(|[x, y, _, w]| [x, y, 0.0, w]))),
                (before, Some(own)) => {
                    let [own, content] = [own.own, own.content].map(|map| {
                        let map = about(&map, x, y);
                        before.map_or(map, |before| through(&before, &map))
                    });
                    (Some(own), Some(content))
                }
            };
            // (Kept once for its children: again only where it changes.)
            let inside = match content {
                Some(content) if laid.child_count > 0 && content != before.unwrap_or_default() => {
                    push(&mut self.ws.anchor_maps, content)?;
                    Some(self.ws.anchor_maps.len() as u32 - 1)
                }
                _ => around,
            };
            if let Some(anchoring) = self.source.anchoring(source) {
                let [x, y, width, height] = map.map_or(rect, |map| drawn(&map, rect));
                let seen = !unseen && anchoring.visibility & INVISIBLE == 0 && shows([x - scroll[0], y - scroll[1], width, height], clip);
                let rect = frame::logical_rect((x, y, width, height), self.frame, (0.0, 0.0)).into();
                let scroll = turned(scroll, self.frame);
                for &name in anchoring.names() {
                    let order = (u64::from(child) << 32) | u64::from(found);
                    found = found.saturating_add(1);
                    push(&mut self.ws.anchor_boxes, AnchorBox { name, order, rect, scroll, fixed, seen })?;
                }
            }
            let style = self.source.style(source);
            let flow_clip = if laid.child_count > 0 && style.scroll_container() {
                let border = style.border;
                let room = [x + border.left, y + border.top, (width - border.left - border.right).max(0.0), (height - border.top - border.bottom).max(0.0)];
                let [left, top, across, down] = content.map_or(room, |map| drawn(&map, room));
                let (left, top) = (left - scroll[0], top - scroll[1]);
                [clip[0].max(left), clip[1].max(top), clip[2].min(left + across), clip[3].min(top + down)]
            } else {
                clip
            };
            let (across, down) = if style.scroll_container() { self.source.scrolled(source) } else { (0.0, 0.0) };
            let flow = [scroll[0] + across, scroll[1] + down];
            // (An absolute box whose containing block is around the scroll container stays.)
            let holds = position != Position::Static || self.source.contains_positioned(source);
            let (held, held_clip) = if holds { (flow, flow_clip) } else { (held, held_clip) };
            let frame = if self.uniform { frame } else { self.frame_of(laid.node) };
            // (Last first: they come off the stack in order.)
            for index in (0..laid.child_count).rev() {
                let record = self.ws.record_children[(laid.children + index) as usize];
                push(&mut stack, AnchorStep { record, x, y, size: (width, height), frame, around: inside, flow, held, fixed, flow_clip, held_clip, unseen })?;
            }
        }
        self.ws.anchor_scopes[at].found = found;
        self.ws.anchor_walk = stack;
        Ok(())
    }

    /// An absolute box `record` placed in the containing block at `site` (its parent's border box, in the
    /// block's, `parent`): its anchor boxes join the block's, for the boxes placed after it (chains of anchors laid out in one
    /// pass). Before the block's are found, only those its results will not hold when they are (`placed` false: a
    /// box below one of its children, which their copies hold once the child is resolved, `settle_anchor_boxes`).
    pub(super) fn note_anchor_box(&mut self, site: AnchorSite, record: u32, parent: Option<[f64; 4]>, placed: bool) -> Result<(), PassError> {
        if !self.source.has_anchors() {
            return Ok(());
        }
        match self.anchor_scope_of(site.cb, site.result_base) {
            Some(at) => self.add_anchor_boxes(at, site.child, record, parent),
            None if placed => Ok(()),
            None => {
                let placed = PlacedAbsolute { cb: site.cb, result_base: site.result_base, child: site.child, record, parent };
                push(&mut self.ws.anchor_placed, placed)
            }
        }
    }

    /// How many absolute boxes wait for their containing block's anchor boxes (`note_anchor_box`).
    pub(super) fn anchor_mark(&self) -> usize {
        self.ws.anchor_placed.len()
    }

    /// The child of a containing block an absolute box was placed below is resolved (its copy in the block's results
    /// holds the boxes noted since `mark`): they wait no longer.
    pub(super) fn settle_anchor_boxes(&mut self, mark: usize) {
        self.ws.anchor_placed.truncate(mark);
    }

    /// The containing block `cb` (its children's results from `result_base`) has laid out its absolute boxes, or
    /// starts to: its anchor boxes go, and the boxes it noted since `mark`.
    pub(super) fn end_anchor_scope(&mut self, cb: u32, result_base: usize, mark: usize) {
        if !self.source.has_anchors() {
            return;
        }
        self.ws.anchor_placed.truncate(mark);
        self.ws.anchor_scrolled.retain(|moved| (moved.cb, moved.result_base) != (cb, result_base as u32));
        if let Some(at) = self.anchor_scope_of(cb, result_base as u32) {
            self.ws.anchor_boxes.truncate(self.ws.anchor_scopes[at].start as usize);
            self.ws.anchor_scopes.truncate(at);
        }
    }

    /// The border box of the anchor named `name` among the boxes from `start`, sorted up to `sorted` (`anchor_scope`):
    /// the last in tree order (CSS Anchor Positioning 1 §2.4, as Chromium), in the containing block's (`origin` its
    /// origin), as if nothing had scrolled; how far it is scrolled, the window by `window` (`Anchoring::scroll`); and whether
    /// something of it shows.
    fn anchor_rect(&self, (start, sorted): (usize, usize), name: u32, origin: (f64, f64), window: [f64; 2]) -> Option<([f64; 4], [f64; 2], bool)> {
        let boxes = &self.ws.anchor_boxes[start..sorted];
        let end = boxes.partition_point(|anchor| anchor.name <= name);
        let found = boxes[..end].last().filter(|anchor| anchor.name == name);
        // (Those added since the last sort: fewer than the square root of the others.)
        let later = self.ws.anchor_boxes[sorted..].iter().filter(|anchor| anchor.name == name);
        let found = later.fold(found, |found, anchor| if found.is_some_and(|found| found.order > anchor.order) { found } else { Some(anchor) })?;
        let ([x, y, width, height], mut scroll) = (found.rect, found.scroll);
        let (x, y, width, height) = match self.page {
            Some(PageBlock { frame, origin, size }) => {
                scroll = turned(scroll, frame);
                frame::logical_rect((x - origin.0, y - origin.1, width, height), frame, size)
            }
            None => (x, y, width, height),
        };
        let window = if found.fixed { [0.0; 2] } else { window };
        Some(([x - origin.0, y - origin.1, width, height], [scroll[0] + window[0], scroll[1] + window[1]], found.seen))
    }

    /// What an option of `anchoring` (its fallback's `flips`, none for its own rules) gives its box's insets and sizes
    /// in a containing block `cb` wide and high (`AnchorValues`). A flip swaps the box's insets in that axis, its
    /// rules' edges too (`anchor(top)` for its bottom becomes `anchor(bottom)` for its top); its sizes stay. `in_area`: `cb`
    /// is its `position-area`; without its default anchor it has none, and is laid out as if it wrote no area.
    fn anchor_values(&self, child: u32, anchoring: &Anchoring, option: usize, start: (usize, usize), origin: (f64, f64), cb: (f64, f64), in_area: bool) -> AnchorValues {
        let (flips, tried) = anchoring.option(option);
        let mut values = AnchorValues { flips, ..AnchorValues::default() };
        let style = self.style(child);
        let (mut rules, mut formulas, mut target) = (anchoring.rules(), anchoring.formulas(), anchoring.target());
        // (Margins: of the width, whichever side.)
        let reference = |slot: usize| if matches!(slot, 1 | 3 | 5 | 11 | 13) { cb.1 } else { cb.0 };
        if let Some(tried) = tried {
            (rules, formulas, target) = (&tried.rules[..tried.rule_count as usize], &tried.formulas, (tried.target != 0).then_some(tried.target));
            values.alignment = tried.alignment;
            for (slot, length) in tried.lengths.iter().enumerate() {
                *values.slot(slot) = length.map(|length| length.map(|(px, percent)| px + percent / 100.0 * reference(slot)));
            }
        }
        // In a `position-area`, what the page wrote: the host's style and rules are for one that places the box itself.
        let zone = anchoring.zone(option);
        if let Some(zone) = zone {
            for slot in 0..4 {
                if zone.autos & 1 << slot != 0 {
                    values.values[slot] = Some(None);
                }
            }
            for axis in 0..2 {
                if zone.ways & 1 << axis != 0 {
                    // (`normal`: toward the anchor, or centered; `restyled` flips it with the axis.)
                    values.alignment[axis] = match zone.tracks[axis] {
                        _ if !in_area => 5,
                        1 | 3 => 2,
                        4 | 6 => 1,
                        _ => 3,
                    };
                }
            }
        }
        let own = |values: &AnchorValues, slot: usize, own: Length, of: f64| Some(values.values[slot].unwrap_or_else(|| own.resolve(Some(of))));
        if flips & FLIP_INLINE != 0 {
            let (left, right) = (own(&values, 0, style.inset.left, cb.0), own(&values, 2, style.inset.right, cb.0));
            (values.values[0], values.values[2]) = (right, left);
        }
        if flips & FLIP_BLOCK != 0 {
            let (top, bottom) = (own(&values, 1, style.inset.top, cb.1), own(&values, 3, style.inset.bottom, cb.1));
            (values.values[1], values.values[3]) = (bottom, top);
        }
        let anchor = |name: u32| {
            let name = if name != 0 { Some(name) } else { target };
            name.and_then(|name| self.anchor_rect(start, name, origin, anchoring.scroll)).map(|found| found.0)
        };
        for rule in rules {
            let (mut property, mut along) = (rule.property, rule.along);
            if property < 4 && zone.is_some_and(|zone| zone.ways & 4 << (property & 1) != 0) {
                continue;
            }
            if flips & FLIP_INLINE != 0 && (property == 0 || property == 2) {
                (property, along) = (2 - property, 1.0 - along);
            }
            if flips & FLIP_BLOCK != 0 && (property == 1 || property == 3) {
                (property, along) = (4 - property, 1.0 - along);
            }
            if property >= 6 {
                // `anchor-center`: in its inset-modified containing block, an `auto` inset 0 (Chromium 152, probed:
                // with none, a box of an automatic width is as wide as its containing block), centered on the anchor
                // once laid out, if it is found.
                let axis = usize::from(property - 6);
                let flipped = flips & if axis == 0 { FLIP_INLINE } else { FLIP_BLOCK } != 0;
                let view = self.style(child);
                let insets = if axis == 0 { [(0, view.inset.left), (2, view.inset.right)] } else { [(1, view.inset.top), (3, view.inset.bottom)] };
                for (slot, own) in insets {
                    if matches!(values.values[slot], Some(None)) || values.values[slot].is_none() && own.is_auto() {
                        values.values[slot] = Some(Some(0.0));
                    }
                }
                let along = if flipped { 1.0 - along } else { along };
                values.centers[axis] = anchor(rule.name).map(|[x, y, width, height]| {
                    (if axis == 0 { x + along * width } else { y + along * height }) + rule.offset
                });
                continue;
            }
            let Some([x, y, width, height]) = anchor(rule.name) else {
                continue;
            };
            let value = match property {
                inset @ 0..=3 => inset_at(inset, along, [x, y, width, height], cb),
                _ if along == 0.0 => width,
                _ => height,
            } + rule.offset;
            values.values[property as usize] = Some(Some(value));
            if property < 4 && along == 0.5 {
                values.centered |= 1 << property;
            }
        }
        for formula in formulas {
            let mut property = formula.property;
            // (Its margins, `restyled` flips.)
            let flipped = property < 4 && flips & if property & 1 == 0 { FLIP_INLINE } else { FLIP_BLOCK } != 0;
            if flipped {
                property = (property + 2) % 4;
            }
            let pixels = formula.pixels(reference(property.into()), |size, name, along| {
                let rect = anchor(name)?;
                Some(match size {
                    true if along == 0.0 => rect[2],
                    true => rect[3],
                    false => inset_at(property, if flipped { 1.0 - along } else { along }, rect, cb),
                })
            });
            // (Invalid, its property's initial value: no margin, else none.)
            let initial = if (6..10).contains(&property) { Some(0.0) } else { None };
            *values.slot(property.into()) = Some(pixels.or(initial));
        }
        if let Some(zone) = zone.filter(|_| in_area) {
            let insets = [style.inset.left, style.inset.top, style.inset.right, style.inset.bottom];
            for axis in 0..2 {
                let auto = [axis, axis + 2].map(|slot| values.values[slot].map_or(insets[slot].is_auto(), |inset| inset.is_none()));
                // An automatic inset is 0 in it, but beside one that is not when the box is aligned `normal`: it is at that one.
                let normal = zone.ways & 1 << axis != 0;
                if auto[0] == auto[1] || !normal {
                    for (slot, _) in [axis, axis + 2].into_iter().zip(auto).filter(|(_, auto)| *auto) {
                        values.values[slot] = Some(Some(0.0));
                    }
                    // Over the three tracks, `normal` is `anchor-center`.
                    if normal && zone.tracks[axis] == 7 && values.centers[axis].is_none() {
                        values.centers[axis] = anchor(0).map(|[x, y, width, height]| if axis == 0 { x + width / 2.0 } else { y + height / 2.0 });
                    }
                }
            }
        }
        // (An automatic margin is none in a `position-area`, nor in an axis centered on an anchor.)
        let margins = [style.margin.left, style.margin.top, style.margin.right, style.margin.bottom];
        for slot in 0..4 {
            let none = zone.is_some() && in_area || values.centers[slot & 1].is_some();
            if none && values.margins[slot].map_or(margins[slot].is_auto(), |margin| margin.is_none()) {
                values.margins[slot] = Some(Some(0.0));
            }
        }
        values
    }

    /// Whether an absolute box laid out at `x`, `y` (its border box `record`, its `margins`) in an option `values` keeps
    /// its margin box inside its inset-modified containing block (CSS Anchor Positioning 1 §5.2: an option that
    /// overflows it fails), its insets the option's or its style's, `cb` its containing block's padding box. `moved`: how far
    /// its anchor's scroll took it left and up: the edges its insets set went with it, those of its `auto` insets stay the
    /// containing block's (Chromium 152, probed on a page scrolled once shown).
    fn anchor_option_fits(&self, child: u32, values: &AnchorValues, (record, x, y, margins): (u32, f64, f64, Edges), cb: (f64, f64), moved: [f64; 2]) -> bool {
        let laid = self.ws.records[record as usize];
        let (left, right, top, bottom) = self.anchor_option_insets(child, values, cb, moved);
        let slack = crate::text::unit();
        x - margins.left >= left - slack
            && x + laid.width + margins.right <= cb.0 - right + slack
            && y - margins.top >= top - slack
            && y + laid.height + margins.bottom <= cb.1 - bottom + slack
    }

    /// What an option's insets (its own or its style's, 0 for an `auto` one) leave out of the containing block `cb`: at the left, the
    /// right, the top and the bottom.
    fn anchor_option_insets(&self, child: u32, values: &AnchorValues, cb: (f64, f64), moved: [f64; 2]) -> (f64, f64, f64, f64) {
        let style = self.style(child);
        let inset = |property: usize, own: Length, reference: f64| values.values[property].unwrap_or_else(|| own.resolve(Some(reference)));
        let edge = |property: usize, own: Length, reference: f64, moved: f64| inset(property, own, reference).map_or(0.0, |inset| inset + moved);
        let (left, right) = (edge(0, style.inset.left, cb.0, -moved[0]), edge(2, style.inset.right, cb.0, moved[0]));
        let (top, bottom) = (edge(1, style.inset.top, cb.1, -moved[1]), edge(3, style.inset.bottom, cb.1, moved[1]));
        // Both insets of an axis at their anchor's center (`position-area` over the three tracks of that axis, a box of a
        // definite size centered on its anchor: `compiler::finish::position_area`) leave it its whole containing block
        // there, the area's (WPT css-anchor-position `container-queries/anchored-fallback-color-change`: `position-area:
        // top` above an anchor at the top flips below it).
        let meet = |(start, end): (f64, f64), (a, b): (usize, usize)| {
            let both = 1 << a | 1 << b;
            if values.centered & both == both { (0.0, 0.0) } else { (start, end) }
        };
        let ((left, right), (top, bottom)) = (meet((left, right), (0, 2)), meet((top, bottom), (1, 3)));
        (left, right, top, bottom)
    }

    /// An absolute box laid out at `x`, `y` (its border box `record`, its `margins`) in an option `values`, moved in
    /// each axis whose alignment is `anchor-center` (`AnchorValues::centers`) as Chromium 152 places it (probed): its
    /// margin box centered on the anchor's center, then back inside its inset-modified containing block when it fits
    /// there, else inside its containing block `cb` when it fits there, else at its start; `unsafe`, not moved back;
    /// `safe`, only off the start of its inset-modified containing block. Logical, as the box's position and its
    /// anchor's box are (`frame.rs`), its start the inline start.
    /// In a `position-area`, whatever its alignment, the block it is moved back inside is the one the area is in; on a side
    /// that scrolls, nothing moves it back (`AnchorValues::outer`).
    fn anchor_centered(&self, child: u32, values: &AnchorValues, laid: (u32, f64, f64, Edges), cb: (f64, f64)) -> (u32, f64, f64, Edges) {
        let (record, mut x, mut y, margins) = laid;
        if values.centers == [None, None] && !values.in_area {
            return laid;
        }
        let (area, whole) = values.outer;
        let own = self.style(child);
        let style = values.restyled(&own);
        let laid_box = self.ws.records[record as usize];
        let inset = |own: Length, reference: f64| own.resolve(Some(reference));
        let across = (inset(style.inset.left, cb.0), inset(style.inset.right, cb.0));
        let down = (inset(style.inset.top, cb.1), inset(style.inset.bottom, cb.1));
        // An axis's insets from the whole block's edges.
        let from = |(start, end): (Option<f64>, Option<f64>), axis: usize| (area[axis] + start.unwrap_or(0.0), area[axis + 2] + end.unwrap_or(0.0));
        // The margin box's start from the containing block's (`outer` long in one `size` long, between the insets).
        let place = |center: f64, (start, end): (f64, f64), outer: f64, size: f64, (safe, stays): (bool, bool)| {
            let at = center - outer / 2.0;
            if stays {
                at
            } else if safe {
                at.max(start)
            } else if outer <= size - start - end {
                at.max(start).min(size - end - outer)
            } else if outer <= size {
                at.max(0.0).min(size - outer)
            } else {
                0.0
            }
        };
        let (inline, block) = abspos_alignments(&style);
        let outer = laid_box.width + margins.left + margins.right;
        if let Some(center) = values.centers[0] {
            let overflow = (own.justify_self.safe, own.justify_self_unsafe);
            x = place(center + area[0], from(across, 0), outer, whole.0, overflow) + margins.left - area[0];
        } else if let (Some(_), (Some(_), Some(_)), false) = (values.in_area.then_some(()), across, inline.0 == AbsAlign::Fill) {
            x = abspos_aligned_start(inline, from(across, 0), outer, whole.0) + margins.left - area[0];
        }
        let outer = laid_box.height + margins.top + margins.bottom;
        if let Some(center) = values.centers[1] {
            let overflow = (own.align_self_safe, own.align_self_unsafe);
            y = place(center + area[1], from(down, 1), outer, whole.1, overflow) + margins.top - area[1];
        } else if let (Some(_), (Some(_), Some(_)), false) = (values.in_area.then_some(()), down, block.0 == AbsAlign::Fill) {
            y = abspos_aligned_start(block, from(down, 1), outer, whole.1) + margins.top - area[1];
        }
        (record, x, y, margins)
    }

    /// The containing block of an absolute box whose default anchor is found, in a scroll container's or the window's
    /// padding box: what its in-flow content makes scrollable, not its scrollport (CSS Anchor Positioning 1 §3.1, "scrollable
    /// containing block"; Chromium 152, probed): the children's own boxes with their end margins and the end padding,
    /// where they are before `position: relative` moves them, not what overflows them nor the absolute boxes; to the left
    /// or up where a reversed flex container's content starts at the other end. In a grid, an axis whose area is the
    /// padding box's alone. Its start in, and its size, from `cb`'s; and how far past its edges (left, top, right, bottom)
    /// a box may be: `UNLIMITED` on the side an axis scrolls to.
    fn scrollable_block(&mut self, site: AnchorSite, cb: (f64, f64)) -> ScrollableBlock {
        let style = self.style(site.cb);
        let scrolls = site.cb == self.root || style.scroll_container();
        if !scrolls || !(style.display.is_block() || matches!(style.display, Display::Flex | Display::Grid)) {
            return ((0.0, 0.0), cb, [0.0; 4]);
        }
        let (border, padding) = (style.border, site.padding);
        let inner = ((site.size.0 - padding.horizontal()).max(0.0), Some((site.size.1 - padding.vertical()).max(0.0)));
        let (mut start, mut end) = ((0.0f64, 0.0f64), site.size);
        let (reverse_x, reverse_y) = super::flex_reversed_axes(&style);
        let mut blocks = false;
        for index in 0..site.count {
            let record = self.ws.results[(site.result_base + index) as usize];
            blocks |= record != NONE && {
                let child = self.style(self.ws.records[record as usize].node);
                !child.position.out_of_flow() && !child.inline
            };
        }
        for index in 0..site.count {
            let record = self.ws.results[(site.result_base + index) as usize];
            if record == NONE {
                continue;
            }
            let child = self.ws.records[record as usize];
            let child_style = self.style(child.node);
            if child_style.position.out_of_flow() {
                continue;
            }
            let (right, bottom) = self.in_flow_end(&child, inner, padding);
            // (Text beside blocks is in an anonymous one, no wider than the content box.)
            if !(blocks && child_style.inline && style.display.is_block()) {
                end.0 = end.0.max(right - border.left);
            }
            end.1 = end.1.max(bottom - border.top);
            let moved = child_style.relative_offset(Some(inner.0), inner.1);
            if reverse_x {
                start.0 = start.0.min(child.x - moved.0 - child.margins.left - padding.left - border.left);
            }
            if reverse_y {
                start.1 = start.1.min(child.y - moved.1 - child.margins.top - padding.top - border.top);
            }
        }
        // (An axis whose area is lines of a grid stays that area.)
        let whole = |origin: f64, border: f64, own: f64, size: f64| origin == border && own == size;
        let (mut from, mut size, mut past) = ((0.0, 0.0), cb, [0.0; 4]);
        if whole(site.origin.0, border.left, cb.0, site.size.0) {
            (from.0, size.0) = (start.0, end.0 - start.0);
            past[if reverse_x { 0 } else { 2 }] = UNLIMITED;
        }
        if whole(site.origin.1, border.top, cb.1, site.size.1) {
            (from.1, size.1) = (start.1, end.1 - start.1);
            past[if reverse_y { 1 } else { 3 }] = UNLIMITED;
        }
        (from, size, past)
    }

    /// The frame of the page's block when it is not the pass's: that of the root element (`PageBlock`).
    fn principal(&self, cb: u32) -> Option<frame::Frame> {
        if self.uniform || cb != self.root || self.frame != frame::Frame::HORIZONTAL || !scroll_container(&self.style(cb)) {
            return None;
        }
        let root = self.source.first_child(self.root)?;
        Some(self.frame_of(root)).filter(|&frame| frame != self.frame)
    }

    /// Lays out the anchored absolute box `child` in its containing block (`anchored_box_in`), in that one's terms: its
    /// record, its border box's position in the block and its used margins, in the pass's; in which axes it stays at its
    /// static position; and whether its `position-visibility` hides it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn anchored_box(
        &mut self,
        child: u32,
        depth: usize,
        cb: (f64, f64),
        parent_style: &Style,
        static_frame: StaticFrame,
        site: AnchorSite,
        anchoring: Anchoring,
    ) -> Result<(u32, f64, f64, Edges, (bool, bool), bool), PassError> {
        let start = self.anchor_scope(site)?;
        let Some(frame) = self.principal(site.cb) else {
            let page = self.page.take();
            let laid = self.anchored_box_in(child, depth, cb, parent_style, static_frame, site, &anchoring.framed(self.frame), start, None);
            self.page = page;
            return laid;
        };
        let vertical = frame.is_vertical();
        // (The page goes on from its start, whichever side that is.)
        let (_, size, past) = self.scrollable_block(site, cb);
        let past = swapped_if(vertical, (past[0].max(past[2]), past[1].max(past[3])));
        let scrollable = ((0.0, 0.0), swapped_if(vertical, size), [0.0, 0.0, past.0, past.1]);
        let (x, y, width, height) = frame::logical_rect((static_frame.x, static_frame.y, static_frame.width, static_frame.height), frame, cb);
        let static_frame = StaticFrame {
            x,
            y,
            width,
            height,
            // (Along the root element's axes, `turned_absolute` puts it where its parent's flow has it.)
            block_y: static_frame.block_y.filter(|_| !vertical),
            inline_x: None,
            rooms: static_frame.rooms.map(|rooms| swapped_if(vertical, rooms)),
        };
        let turned_site = AnchorSite { origin: (0.0, 0.0), padding: frame::logical_edges(site.padding, frame), size: swapped_if(vertical, site.size), ..site };
        let outer = std::mem::replace(&mut self.frame, frame);
        let page = self.page.replace(PageBlock { frame, origin: site.origin, size: cb });
        let laid = self.anchored_box_in(child, depth, swapped_if(vertical, cb), parent_style, static_frame, turned_site, &anchoring.framed(frame), start, Some(scrollable));
        (self.frame, self.page) = (outer, page);
        let (record, x, y, margins, statics, unseen) = laid?;
        let laid = self.ws.records[record as usize];
        let (x, y, ..) = frame::physical_rect((x, y, laid.width, laid.height), frame, cb);
        let record = self.turned_record(record, frame, outer)?;
        Ok((record, x, y, frame::physical_edges(margins, frame), swapped_if(vertical, statics), unseen))
    }

    /// Lays out the anchored absolute box `child` as `absolute_box` does, in each of its options in turn until one fits
    /// (`anchor_option_fits`), else in its own rules (CSS Anchor Positioning 1 §5.2: with no option that fits, the box
    /// keeps its base style); its anchors read from the boxes laid out in its containing block (`anchor_scope`).
    ///
    /// Each option is laid out once (four flips at most: one already tried is not tried again; sixteen options with the
    /// tries), and only the first, its
    /// base rules, inside `MAX_TRIED_NESTING` anchored boxes already laying out theirs: each layout of a box lays its
    /// subtree out again, so boxes with fallbacks inside one another would multiply (four to the power of their depth).
    #[allow(clippy::too_many_arguments)]
    fn anchored_box_in(
        &mut self,
        child: u32,
        depth: usize,
        (cb_width, cb_height): (f64, f64),
        parent_style: &Style,
        frame: StaticFrame,
        site: AnchorSite,
        anchoring: &Anchoring,
        start: (usize, usize),
        mut scrollable: Option<ScrollableBlock>,
    ) -> Result<(u32, f64, f64, Edges, (bool, bool), bool), PassError> {
        let port = (cb_width, cb_height);
        let tries = !anchoring.fallbacks().is_empty() && self.ws.anchor_trying < MAX_TRIED_NESTING;
        self.ws.anchor_trying += tries as usize;
        let mut first = None;
        let mut tried = 0u8;
        let mut laid_out = Ok(None);
        // (`position-try-order`: of those that fit, the one with the most room, the first of them.)
        let mut roomiest: Option<(f64, _)> = None;
        for option in 0..=if tries { anchoring.fallbacks().len() } else { 0 } {
            if let (flips, None) = anchoring.option(option) {
                if tried & 1 << flips != 0 {
                    continue;
                }
                tried |= 1 << flips;
            }
            let target = anchoring.option(option).1.map_or(anchoring.target(), |own| (own.target != 0).then_some(own.target));
            let found = target.and_then(|name| self.anchor_rect(start, name, site.origin, anchoring.scroll));
            let ((block, mut cb, past), page) = if found.is_none() {
                (((0.0, 0.0), port, [0.0; 4]), None)
            } else {
                let whole = *scrollable.get_or_insert_with(|| self.scrollable_block(site, port));
                // (A fixed box's containing block is the window, but it is moved back inside the whole page.)
                if self.style(child).position == Position::Fixed { (((0.0, 0.0), port, [0.0; 4]), (site.cb == self.root).then_some(whole)) } else { (whole, None) }
            };
            // Laid out as if nothing had scrolled, then moved with its default anchor, in the axes placed by it.
            let zone = anchoring.zone(option).filter(|_| found.is_some());
            let rules = anchoring.option(option).1.map_or(anchoring.rules(), |own| &own.rules[..own.rule_count as usize]);
            let formulas = anchoring.option(option).1.map_or(anchoring.formulas(), |own| &own.formulas);
            let follows = |axis: u8| {
                let named = |name: u32| name == 0 || Some(name) == target;
                let read = |formula: &AnchorFormula| {
                    let edge = |term: &AnchorTerm| matches!(*term, AnchorTerm::Anchor { size: false, name, .. } if named(name));
                    formula.property < 4 && formula.property & 1 == axis && formula.terms.iter().any(edge)
                };
                let by = |rule: &AnchorRule| (rule.property < 4 && rule.property & 1 == axis || rule.property == 6 + axis) && named(rule.name);
                zone.is_some() || rules.iter().any(by) || formulas.iter().any(read)
            };
            let follows = [follows(0), follows(1)];
            let scroll = found.map_or([0.0; 2], |(_, scroll, _)| [if follows[0] { scroll[0] } else { 0.0 }, if follows[1] { scroll[1] } else { 0.0 }]);
            // Not shown where its default anchor, which places it, is out of sight (CSS Anchor Positioning 1 §6; Chromium 152,
            // probed: a box that reads that anchor's size alone, or no more than names it, shows).
            let lost = anchoring.visibility & ANCHOR_UNSEEN_SHOWS == 0 && (follows[0] || follows[1]) && found.is_some_and(|(.., seen)| !seen)
                || anchoring.visibility & ANCHOR_NEEDED != 0 && found.is_none();
            let mut from = (block.0 - scroll[0], block.1 - scroll[1]);
            // Where an option must keep it: that block as it is seen, the anchor scrolled.
            let mut seen = (block, cb);
            // The block it is moved back inside, from the containing block's edges.
            let (page_from, page_size) = page.map_or(((0.0, 0.0), cb), |(from, size, _)| (from, size));
            let mut outer = [-page_from.0, -page_from.1, page_from.0 + page_size.0 - cb.0, page_from.1 + page_size.1 - cb.1];
            for (edge, past) in outer.iter_mut().zip(past) {
                *edge += past;
            }
            // (A grid area's: the whole padding box of its grid, not the area, and past the end of one that scrolls; Chromium
            // 152, probed.)
            if page.is_none() && self.page.is_none() && self.style(site.cb).display == Display::Grid {
                let border = self.style(site.cb).border;
                let (left, top) = (site.origin.0 - border.left, site.origin.1 - border.top);
                let far = if self.style(site.cb).scroll_container() { UNLIMITED } else { 0.0 };
                let room = [left, top, site.size.0 - left - port.0 + far, site.size.1 - top - port.1 + far];
                for (axis, whole) in [port.0 == site.size.0, port.1 == site.size.1].into_iter().enumerate() {
                    if !whole {
                        (outer[axis], outer[axis + 2]) = (room[axis], room[axis + 2]);
                    }
                }
            }
            // Its `position-area`: the tracks between the block's edges and the anchor's, those of an anchor outside the
            // block moving out with it.
            if let Some((zone, ([x, y, width, height], ..))) = zone.zip(found) {
                let [columns, rows] = zone.flipped(anchoring.option(option).0);
                let span = |tracks: u8, (from, length): (f64, f64), size: f64| {
                    let (near, far) = (from, from + length);
                    let lines = [near.min(0.0), near, far, far.max(size)];
                    (lines[tracks.trailing_zeros() as usize], lines[8 - tracks.leading_zeros() as usize])
                };
                let (left, right) = span(columns, (x - block.0, width), cb.0);
                let (top, bottom) = span(rows, (y - block.1, height), cb.1);
                let (seen_left, seen_right) = span(columns, (x - block.0 - scroll[0], width), cb.0);
                let (seen_top, seen_bottom) = span(rows, (y - block.1 - scroll[1], height), cb.1);
                seen = ((block.0 + seen_left, block.1 + seen_top), (seen_right - seen_left, seen_bottom - seen_top));
                for (edge, by) in outer.iter_mut().zip([left, top, cb.0 - right, cb.1 - bottom]) {
                    *edge += by;
                }
                cb = (right - left, bottom - top);
                from = (from.0 + left, from.1 + top);
            }
            let outer = (outer, (outer[0] + cb.0 + outer[2], outer[1] + cb.1 + outer[3]));
            let frame = StaticFrame {
                x: frame.x - from.0,
                y: frame.y - from.1,
                block_y: frame.block_y.map(|y| y - from.1),
                inline_x: frame.inline_x.map(|place| place.moved(-from.0)),
                ..frame
            };
            let origin = (site.origin.0 + from.0, site.origin.1 + from.1);
            // (Its anchors are where they are laid out; `origin` is where the box is, scrolled.)
            let origin = (origin.0 + scroll[0], origin.1 + scroll[1]);
            let mut values = self.anchor_values(child, anchoring, option, start, origin, cb, zone.is_some());
            (values.outer, values.in_area) = (outer, zone.is_some());
            #[cfg(test)]
            {
                self.ws.anchor_layouts += 1;
            }
            let laid = match self.absolute_box_in(child, depth, cb, parent_style, frame, Some(&values)) {
                Ok(laid) => self.anchor_centered(child, &values, laid, cb),
                Err(error) => {
                    laid_out = Err(error);
                    break;
                }
            };
            // In which axes it is at its static position all the same.
            let own = self.style(child);
            let set = |slot: usize, own: Length| values.values[slot].map_or(!own.is_auto(), |inset| inset.is_some());
            let statics = (!set(0, own.inset.left) && !set(2, own.inset.right), !set(1, own.inset.top) && !set(3, own.inset.bottom));
            let laid = (laid.0, laid.1 + from.0, laid.2 + from.1, laid.3);
            let in_seen = (laid.0, laid.1 - seen.0.0, laid.2 - seen.0.1, laid.3);
            // (An area is where it is seen already.)
            let moved = if zone.is_some() { [0.0; 2] } else { scroll };
            let hides = anchoring.visibility & OVERFLOW_HIDES != 0;
            let fits = !(tries || hides) || self.anchor_option_fits(child, &values, in_seen, seen.1, moved);
            // (Nor, with `no-overflow`, where it overflows.)
            let unseen = lost || hides && !fits;
            if tries && fits && anchoring.order != 0 {
                let (left, right, top, bottom) = self.anchor_option_insets(child, &values, seen.1, moved);
                let room = if anchoring.order == 1 { seen.1.0 - left - right } else { seen.1.1 - top - bottom };
                if roomiest.is_none_or(|(most, _)| room > most) {
                    roomiest = Some((room, (laid, scroll, statics, unseen)));
                }
                continue;
            }
            if !tries || fits {
                laid_out = Ok(Some((laid, scroll, statics, unseen)));
                break;
            }
            first.get_or_insert((laid, scroll, statics, unseen));
        }
        self.ws.anchor_trying -= tries as usize;
        // (Else its first layout's record: a record never changes once made.)
        let (laid, scroll, statics, unseen) = laid_out?.or(roomiest.map(|(_, laid)| laid)).or(first).unwrap_or_default();
        if scroll != [0.0; 2] {
            // (In the containing block's terms as the pass has them.)
            let scroll = if self.page.is_some() { turned_back(scroll, self.frame) } else { scroll };
            push(&mut self.ws.anchor_scrolled, ScrolledAbsolute { cb: site.cb, result_base: site.result_base, node: child, scroll })?;
        }
        Ok((laid.0, laid.1, laid.2, laid.3, statics, unseen))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Anchoring {
        let mut anchoring = Anchoring::default();
        assert!(anchoring.add_name(7) && anchoring.add_name(9));
        anchoring.set_target(9);
        assert!(anchoring.add_rule(AnchorRule { property: 1, name: 0, along: 1.0, offset: 4.0 }));
        assert!(anchoring.add_rule(AnchorRule { property: 4, name: 7, along: 0.0, offset: 0.0 }));
        assert!(anchoring.add_fallback(FLIP_BLOCK) && anchoring.add_fallback(FLIP_BLOCK | FLIP_INLINE));
        anchoring
    }

    /// The order its options are tried in is of the page's axes, turned with the frame.
    #[test]
    fn the_order_of_an_anchored_box_s_options_is_in_its_record() {
        let mut anchoring = record();
        anchoring.order = 1;
        assert_eq!(Anchoring::from_record(&anchoring.to_record()), Ok(anchoring.clone()));
        assert_eq!(anchoring.framed(frame::Frame::HORIZONTAL).order, 1);
        assert_eq!(Anchoring::from_record(&[TAG_ORDER, 3]), Err(AnchorRecordError::Malformed));
        assert_eq!(Anchoring::from_record(&[TAG_ORDER, 1, TAG_ORDER, 1]), Err(AnchorRecordError::Malformed));
    }

    /// A record is read whole or refused: each entry checked before the next, any field cut short refuses it.
    #[test]
    fn an_anchor_record_is_read_whole_or_refused() {
        let anchoring = record();
        let bytes = anchoring.to_record();
        assert_eq!(Anchoring::from_record(&bytes), Ok(anchoring));
        assert_eq!(Anchoring::from_record(&[]), Ok(Anchoring::default()));
        // Cut anywhere: a whole record of the entries before the cut (it ends between two), else refused.
        let boundaries = [10usize, 15, 37, 59, 61, 63];
        for cut in 0..bytes.len() {
            let read = Anchoring::from_record(&bytes[..cut]);
            if boundaries.contains(&cut) || cut == 0 {
                assert_eq!(read.map(|read| read.to_record()), Ok(bytes[..cut].to_vec()), "{cut}");
            } else {
                assert_eq!(read, Err(AnchorRecordError::Malformed), "{cut}");
            }
        }
        let refused = |bytes: &[u8]| Anchoring::from_record(bytes).unwrap_err();
        // What shows it: once, of its four bits.
        let hidden = [9u8, 14];
        assert!(Anchoring::from_record(&hidden).is_ok_and(|read| read.places() && read.to_record() == hidden));
        for bytes in [&[9u8][..], &[9, 0], &[9, 16], &[9, 1, 9, 1]] {
            assert_eq!(refused(bytes), AnchorRecordError::Malformed, "{bytes:?}");
        }
        // An unknown tag, a name 0, names or a default anchor twice, a property past 7, two rules of one property, a
        // fraction not finite, another flip.
        assert_eq!(refused(&[8, 0]), AnchorRecordError::Malformed);
        // The window's scroll: read whole, once, finite and not 0 both ways.
        let scroll = |x: f64, y: f64| [&[7u8][..], &x.to_le_bytes(), &y.to_le_bytes()].concat();
        let scrolled = scroll(0.0, 120.0);
        assert!(Anchoring::from_record(&scrolled).is_ok_and(|read| read.to_record() == scrolled));
        for bytes in [scroll(0.0, 0.0), scroll(f64::NAN, 1.0), scroll(1.0, f64::INFINITY), scrolled[..16].to_vec(), scrolled.repeat(2)] {
            assert_eq!(refused(&bytes), AnchorRecordError::Malformed, "{bytes:?}");
        }
        // A formula: read whole; refused with no term, a step short of values, more than one left, a fallback past its end, a
        // property past 13, a second value of a property (a rule's too), a number out of range, or too many terms.
        let edge = |fallback: u8| AnchorTerm::Anchor { size: false, name: 1, along: 0.0, fallback };
        let record = |formulas: &[(u8, Vec<AnchorTerm>)]| Anchoring { formulas: Some(std::sync::Arc::new(formulas.iter().map(|(property, terms)| AnchorFormula { property: *property, terms: terms.clone() }).collect())), ..Anchoring::default() }.to_record();
        let whole = record(&[(0, vec![edge(1), AnchorTerm::Length(1.0, 2.0), AnchorTerm::Multiply(3.0)]), (13, vec![edge(0), edge(0), AnchorTerm::Max])]);
        assert!(Anchoring::from_record(&whole).is_ok_and(|read| read.to_record() == whole));
        let first = record(&[(0, vec![edge(1), AnchorTerm::Length(1.0, 2.0), AnchorTerm::Multiply(3.0)])]).len();
        for cut in (1..whole.len()).filter(|cut| *cut != first) {
            assert_eq!(refused(&whole[..cut]), AnchorRecordError::Malformed, "{cut}");
        }
        let one = |terms: Vec<AnchorTerm>| record(&[(0, terms)]);
        for bytes in [
            one(vec![]),
            one(vec![edge(0), AnchorTerm::Add]),
            one(vec![AnchorTerm::Multiply(1.0)]),
            one(vec![edge(0), edge(0)]),
            one(vec![edge(1)]),
            one(vec![edge(2), edge(0), edge(0)]),
            one(vec![AnchorTerm::Length(f64::NAN, 0.0)]),
            one(vec![AnchorTerm::Length(0.0, f64::INFINITY)]),
            record(&[(14, vec![edge(0)])]),
            record(&[(0, vec![edge(0)]), (0, vec![edge(0)])]),
            [bytes[15..37].to_vec(), record(&[(1, vec![edge(0)])])].concat(),
        ] {
            assert_eq!(refused(&bytes), AnchorRecordError::Malformed, "{bytes:?}");
        }
        assert_eq!(refused(&one(vec![edge(0); MAX_ANCHOR_TERMS + 1])), AnchorRecordError::TooMany);
        // An area of no column, past the bits it has, cut short, or twice.
        assert!(Anchoring::from_record(&[6, 1, 7, 15, 15]).is_ok_and(|read| read.to_record() == [6, 1, 7, 15, 15]));
        for bytes in [&[6, 0, 1, 0, 0][..], &[6, 1, 8, 0, 0], &[6, 1, 1, 16, 0], &[6, 1, 1, 0, 16], &[6, 1, 1, 0], &[6, 1, 1, 0, 0, 6, 1, 1, 0, 0]] {
            assert_eq!(refused(bytes), AnchorRecordError::Malformed, "{bytes:?}");
        }
        assert_eq!(refused(&[1, 1, 0, 0, 0, 0]), AnchorRecordError::Malformed);
        assert_eq!(refused(&[1, 0]), AnchorRecordError::Malformed);
        assert_eq!(refused(&[1, 1, 1, 0, 0, 0, 1, 1, 2, 0, 0, 0]), AnchorRecordError::Malformed);
        assert_eq!(refused(&[2, 1, 0, 0, 0, 2, 1, 0, 0, 0]), AnchorRecordError::Malformed);
        let rule = |property: u8, along: f64| {
            let mut bytes = vec![3, property, 1, 0, 0, 0];
            bytes.extend(along.to_le_bytes());
            bytes.extend(0f64.to_le_bytes());
            bytes
        };
        assert_eq!(refused(&rule(8, 0.0)), AnchorRecordError::Malformed);
        assert_eq!(refused(&[rule(2, 0.0), rule(2, 1.0)].concat()), AnchorRecordError::Malformed);
        assert_eq!(refused(&rule(0, f64::NAN)), AnchorRecordError::Malformed);
        assert_eq!(refused(&[4, 4]), AnchorRecordError::Malformed);
        // Past the bounds: nine names, nine rules (the ninth, whatever it is), seventeen fallbacks.
        let mut names = vec![1, 9];
        for name in 1..=9u32 {
            names.extend(name.to_le_bytes());
        }
        assert_eq!(refused(&names), AnchorRecordError::TooMany);
        let rules: Vec<u8> = (0..9).flat_map(|property| rule(property % 8, 0.5)).collect();
        assert_eq!(refused(&rules), AnchorRecordError::TooMany);
        // Eight, one of each property (`anchor-center`'s two included), are read.
        let rules: Vec<u8> = (0..8).flat_map(|property| rule(property, 0.5)).collect();
        assert_eq!(Anchoring::from_record(&rules).map(|read| read.rules().len()), Ok(8));
        let fallbacks: Vec<u8> = (0..17).flat_map(|_| [4, FLIP_BLOCK]).collect();
        assert_eq!(refused(&fallbacks), AnchorRecordError::TooMany);
        let fallbacks: Vec<u8> = (0..16).flat_map(|_| [4, FLIP_BLOCK]).collect();
        assert_eq!(Anchoring::from_record(&fallbacks).map(|read| read.fallbacks().len()), Ok(16));
    }

    /// A try is read whole or refused too: its lengths each once and of a known place, its numbers finite, its alignment
    /// known; and it counts among the fallbacks.
    #[test]
    fn a_try_is_read_whole_or_refused() {
        let mut tried = AnchorTry { flips: FLIP_INLINE, target: 9, alignment: [2, 0], ..AnchorTry::default() };
        tried.zone = AnchorZone { tracks: [4, 2], autos: 3, ways: 1 };
        tried.lengths[0] = Some(None);
        tried.lengths[7] = Some(Some((3.0, 50.0)));
        assert!(tried.add_rule(AnchorRule { property: 1, name: 0, along: 1.0, offset: 4.0 }));
        let mut anchoring = Anchoring::default();
        assert!(anchoring.add_fallback(FLIP_BLOCK) && anchoring.add_try(tried.clone()));
        assert!(anchoring.places());
        assert_eq!(anchoring.option(1), (FLIP_BLOCK, None));
        assert_eq!(anchoring.option(2), (FLIP_INLINE, Some(&tried)));
        let bytes = anchoring.to_record();
        assert_eq!(Anchoring::from_record(&bytes), Ok(anchoring));
        for cut in 3..bytes.len() {
            assert_eq!(Anchoring::from_record(&bytes[..cut]), Err(AnchorRecordError::Malformed), "{cut}");
        }
        // Without its last byte, its count of formulas (as before formulas): refused whole, alone or before another entry.
        let old = &bytes[3..bytes.len() - 1];
        assert_eq!(Anchoring::from_record(old), Err(AnchorRecordError::Malformed));
        assert_eq!(Anchoring::from_record(&[old, &[2, 7, 0, 0, 0]].concat()), Err(AnchorRecordError::Malformed));
        // Its flips, its alignment, a length's place, one given twice, its kind.
        for bytes in [
            &[5, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0][..],
            &[5, 0, 0, 0, 0, 0, 6, 0, 0, 0, 0, 0, 0, 0],
            &[5, 0, 0, 0, 0, 0, 0, 0, 1, 10, 0, 0, 0, 0, 0, 0],
            &[5, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0, 1, 0, 0, 0, 0, 0, 0],
            &[5, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 0, 0, 0, 0, 0],
            // An area with columns and no row.
            &[5, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0],
        ] {
            assert_eq!(Anchoring::from_record(bytes), Err(AnchorRecordError::Malformed), "{bytes:?}");
        }
        let empty = [5u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        assert!(Anchoring::from_record(&empty.repeat(16)).is_ok());
        assert_eq!(Anchoring::from_record(&empty.repeat(17)), Err(AnchorRecordError::TooMany));
    }
}
