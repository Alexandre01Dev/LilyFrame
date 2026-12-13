//! MathML Core's layouts (MathML Core §3, document ABI 42) for `display: math` boxes.
//!
//! A MathML box lays its children out unconstrained (at their max-content width), takes each one's margin box and
//! its extent above and below its baseline, and places them as its [`MathKind`] says: side by side (a row), stacked
//! around a bar (a fraction), shifted (scripts, limits), under a radical sign. Every distance comes from the box's
//! [`MathStyle`] in points: the host resolved the font's OpenType MATH constants, `math-style` (display or compact
//! values), `math-shift` (cramped superscripts) and the operator dictionary (an embellished operator's spacing is its
//! margins). A box's own ascent and descent are its math content's; its padding and border go around it.
//!
//! The rules a fraction and a radical draw are children of their own ([`MathKind::Bar`], a box its background
//! paints), and so is a radical's sign ([`MathKind::Surd`], a token): the layout sizes and places them, the hosts paint
//! them as any box and text.

use super::*;
use crate::flex::{MathKind, MathStyle, math_flags};

/// A laid-out child: its record, its margins, and its margin box's width and extent above and below its baseline
/// (its border box's bottom when it has none).
#[derive(Clone, Copy)]
struct Part {
    node: u32,
    record: u32,
    margins: Edges,
    width: f64,
    /// A radical reserves its preferred width but starts its base at the actual glyph advance.
    surd_min_width: f64,
    ascent: f64,
    descent: f64,
    kind: Option<MathKind>,
    /// A `display: none` child: its empty boxes placed, outside every layout.
    hidden: bool,
    /// Where it goes: its margin box's left edge in the math content box, and how far its baseline is above the
    /// math baseline.
    x: f64,
    shift: f64,
}

impl Part {
    /// Not laid out by its parent's layout: a generated bar or sign (placed apart), or a hidden child.
    fn generated(&self) -> bool {
        self.hidden || matches!(self.kind, Some(MathKind::Bar | MathKind::Surd))
    }
}

/// A math content box: its width, its ascent and its descent around the math baseline.
#[derive(Clone, Copy, Default)]
struct Metrics {
    width: f64,
    ascent: f64,
    descent: f64,
}

impl<S: LayoutSource> Pass<'_, '_, '_, S> {
    /// A `display: math` box laid out by its [`MathStyle`] (a row without one).
    pub(super) fn math(
        &mut self,
        node: u32,
        depth: usize,
        sizes: Sizing,
        _limit_width: Option<f64>,
    ) -> Result<u32, PassError> {
        let Sizing {
            width,
            height,
            padding,
            margin,
            extra_width,
            extra_height,
            ..
        } = sizes;
        let style = self.style(node).into_owned();
        let math = self.source.math(self.source_of(node)).copied().unwrap_or_default();
        let mut parts = self.math_parts(node, depth)?;
        let p = |i: usize| f64::from(math.params[i]);
        let content = match math.kind {
            MathKind::Token | MathKind::Surd => {
                let row = math_row(&mut parts, |_| true);
                // A stretchy operator is as wide as its widest variant (its preferred inline size), its glyph centred
                // in it; its text raised (a symmetric stretched glyph centred on the math axis).
                let width = if math.kind == MathKind::Surd { row.width } else { row.width.max(p(4)) };
                for part in &mut parts {
                    part.x += (width - row.width) / 2.0;
                    part.shift = p(5);
                }
                Metrics {
                    width,
                    ascent: p(0),
                    descent: p(1),
                }
            }
            MathKind::Space => Metrics {
                width: p(0).max(0.0),
                ascent: p(1).max(0.0),
                descent: p(2).max(0.0),
            },
            MathKind::Padded => {
                let inner = math_row(&mut parts, |_| true);
                for part in &mut parts {
                    part.x += p(3).max(0.0);
                    part.shift += p(4);
                }
                let has = |flag: u32| math.flags & flag != 0;
                Metrics {
                    width: if has(math_flags::AUTO_WIDTH) { inner.width } else { p(0).max(0.0) },
                    ascent: if has(math_flags::AUTO_HEIGHT) { inner.ascent } else { p(1).max(0.0) },
                    descent: if has(math_flags::AUTO_DEPTH) { inner.descent } else { p(2).max(0.0) },
                }
            }
            MathKind::Fraction => match in_flow(&parts)[..] {
                [numerator, denominator] => fraction(&mut parts, &math, numerator, denominator),
                _ => math_row(&mut parts, |_| true),
            },
            MathKind::Sub | MathKind::Sup | MathKind::SubSup => {
                let wanted = if math.kind == MathKind::SubSup { 3 } else { 2 };
                match in_flow(&parts)[..] {
                    ref children if children.len() == wanted => scripts(&mut parts, &math, children),
                    _ => math_row(&mut parts, |_| true),
                }
            }
            MathKind::Under | MathKind::Over | MathKind::UnderOver => {
                let wanted = if math.kind == MathKind::UnderOver { 3 } else { 2 };
                match in_flow(&parts)[..] {
                    ref children if children.len() == wanted => under_over(&mut parts, &math, children),
                    _ => math_row(&mut parts, |_| true),
                }
            }
            MathKind::Sqrt => radical(&mut parts, &math, None),
            MathKind::Root => match in_flow(&parts)[..] {
                [base, index] => radical(&mut parts, &math, Some((base, index))),
                _ => math_row(&mut parts, |_| true),
            },
            // A row: also a table's own layout, which never comes here.
            MathKind::Row | MathKind::Table | MathKind::Bar => {
                math_row(&mut parts, |part| !part.generated())
            }
        };
        // Its box: the math content box inside its padding and border, as wide as given (a block `math` fills its
        // line, its content centred), else as its content.
        let used_width = width.unwrap_or(content.width + extra_width);
        let used_height = height.unwrap_or(content.ascent + content.descent + extra_height);
        let content_left = style.border.left + padding.left;
        let content_top = style.border.top + padding.top;
        let center = if math.flags & math_flags::CENTER != 0 {
            ((used_width - extra_width - content.width) / 2.0).max(0.0)
        } else {
            0.0
        };
        let result_base = self.ws.results.len();
        for part in &parts {
            let record = if part.kind == Some(MathKind::Bar) {
                self.math_bar(part, &math, &content, depth)?
            } else {
                part.record
            };
            let laid = self.ws.records[record as usize];
            let baseline = laid.first_baseline().unwrap_or(laid.height);
            let (x, y) = if part.kind == Some(MathKind::Bar) {
                (part.x, content.ascent - part.shift)
            } else {
                (part.x + part.margins.left, content.ascent - part.shift - baseline)
            };
            // A hidden child's empty boxes at the origin, as everywhere.
            let placed = if part.hidden {
                self.place(record, 0.0, 0.0, Edges::default(), None, None)?
            } else {
                self.place(record, content_left + center + x, content_top + y, part.margins, None, None)?
            };
            push(&mut self.ws.results, placed)?;
        }
        let count = self.ws.results.len() - result_base;
        let record = self.new_box(
            node,
            Size {
                width: used_width,
                height: used_height,
            },
            padding,
            margin,
            result_base,
            count,
        )?;
        self.ws.records[record as usize].baseline = content_top + content.ascent;
        self.set_last_baseline(record, None)?;
        self.ws.results.truncate(result_base);
        Ok(record)
    }

    /// Its children laid out at their max-content width (a bar is sized once the others are placed).
    fn math_parts(&mut self, node: u32, depth: usize) -> Result<Vec<Part>, PassError> {
        let mut parts = Vec::new();
        let source = self.source;
        let mut child = source.first_child(self.source_of(node));
        let mut budget = source.capacity();
        while let Some(index) = child {
            if budget == 0 {
                return Err(self.fail(node, FlexError::InvalidTree));
            }
            budget -= 1;
            child = source.next_sibling(index);
            let child_style = self.style(index);
            let hidden = child_style.display == Display::None;
            let margins = if hidden { Edges::default() } else { child_style.margin.resolve(None) };
            let math = source.math(index);
            let kind = math.map(|math| math.kind);
            let mut part = Part {
                node: index,
                record: NONE,
                margins,
                width: 0.0,
                surd_min_width: math.filter(|m| m.kind == MathKind::Surd).map_or(0.0, |m| f64::from(m.params[4])),
                ascent: 0.0,
                descent: 0.0,
                kind,
                hidden,
                x: 0.0,
                shift: 0.0,
            };
            if hidden {
                part.record = self.compute(index, depth + 1, None, None, None, None, None, None, false, false)?;
            } else if kind != Some(MathKind::Bar) {
                let record = self.compute(index, depth + 1, None, None, None, None, None, None, false, false)?;
                let laid = self.ws.records[record as usize];
                let baseline = laid.first_baseline().unwrap_or(laid.height);
                part.record = record;
                part.width = laid.width + margins.horizontal();
                part.ascent = margins.top + baseline;
                part.descent = laid.height - baseline + margins.bottom;
            }
            parts.try_reserve(1).map_err(|_| allocation_failed())?;
            parts.push(part);
        }
        Ok(parts)
    }

    /// A bar laid out at its parent's size for it: a fraction's across its content, a radical's over its base.
    fn math_bar(&mut self, part: &Part, math: &MathStyle, content: &Metrics, depth: usize) -> Result<u32, PassError> {
        let (width, thickness) = match math.kind {
            MathKind::Fraction if math.flags & math_flags::STACK == 0 => (content.width, f64::from(math.params[0])),
            MathKind::Sqrt | MathKind::Root => (part.width, f64::from(math.params[1])),
            _ => (0.0, 0.0),
        };
        self.compute(
            part.node,
            depth + 1,
            None,
            None,
            Some(width.max(0.0)),
            Some(thickness.max(0.0)),
            None,
            None,
            false,
            false,
        )
    }
}

/// The indices of the parts a layout lays out (not the generated ones).
fn in_flow(parts: &[Part]) -> Vec<usize> {
    (0..parts.len()).filter(|&i| !parts[i].generated()).collect()
}

/// MathML Core §3.3.1: the chosen parts side by side on the math baseline.
fn math_row(parts: &mut [Part], take: impl Fn(&Part) -> bool) -> Metrics {
    let mut row = Metrics::default();
    for part in parts.iter_mut().filter(|part| take(part)) {
        part.x = row.width;
        part.shift = 0.0;
        row.width += part.width;
        row.ascent = row.ascent.max(part.ascent);
        row.descent = row.descent.max(part.descent);
    }
    row
}

/// MathML Core §3.3.2: the numerator above the bar, the denominator below, both centred; the bar across the content,
/// centred on the axis. A stack (no thickness) keeps a gap between them instead.
fn fraction(parts: &mut [Part], math: &MathStyle, numerator: usize, denominator: usize) -> Metrics {
    let p = |i: usize| f64::from(math.params[i]);
    let (num, den) = (parts[numerator], parts[denominator]);
    let (thickness, axis) = (p(0).max(0.0), p(5));
    let (up, down, ascent, descent);
    if math.flags & math_flags::STACK != 0 {
        let (mut top, mut bottom) = (p(1), p(3));
        let gap = (bottom - den.ascent) + (top - num.descent);
        let delta = p(2) - gap;
        if delta > 0.0 {
            top += delta / 2.0;
            bottom += delta - delta / 2.0;
        }
        (up, down) = (top, bottom);
        ascent = (top + num.ascent).max(-bottom + den.ascent);
        descent = (-top + num.descent).max(bottom + den.descent).max(0.0);
    } else {
        up = p(1).max(axis + thickness / 2.0 + p(2) + num.descent);
        down = p(3).max(thickness / 2.0 + p(4) + den.ascent - axis);
        ascent = (up + num.ascent)
            .max(-down + den.ascent)
            .max(axis + thickness / 2.0);
        descent = (-up + num.descent)
            .max(down + den.descent)
            .max(-axis + thickness / 2.0)
            .max(0.0);
    }
    let width = num.width.max(den.width);
    parts[numerator].x = (width - num.width) / 2.0;
    parts[numerator].shift = up;
    parts[denominator].x = (width - den.width) / 2.0;
    parts[denominator].shift = -down;
    // The bar: its top edge at the axis plus half its thickness.
    for part in parts.iter_mut().filter(|part| part.kind == Some(MathKind::Bar)) {
        part.x = 0.0;
        part.shift = axis + thickness / 2.0;
    }
    Metrics {
        width,
        ascent,
        descent,
    }
}

/// MathML Core §3.4.1: a subscript lowered, a superscript raised, after the base (a large operator's italic
/// correction pulls the subscript under it; another base's pushes the superscript out).
fn scripts(parts: &mut [Part], math: &MathStyle, children: &[usize]) -> Metrics {
    let p = |i: usize| f64::from(math.params[i]);
    let largeop = math.flags & math_flags::LARGEOP_BASE != 0;
    let (italic, largeop_italic) = if largeop { (0.0, p(9)) } else { (p(9), 0.0) };
    let base = parts[children[0]];
    let (sub, sup) = match math.kind {
        MathKind::Sub => (Some(children[1]), None),
        MathKind::Sup => (None, Some(children[1])),
        _ => (Some(children[1]), Some(children[2])),
    };
    let mut sub_shift = sub.map_or(0.0, |sub| {
        let sub = parts[sub];
        p(0).max(sub.ascent - p(1)).max(p(2) + base.descent)
    });
    let mut sup_shift = sup.map_or(0.0, |sup| {
        let sup = parts[sup];
        p(3).max(p(4) + sup.descent).max(base.ascent - p(5))
    });
    if let (Some(sub), Some(sup)) = (sub, sup) {
        let (sub, sup) = (parts[sub], parts[sup]);
        let gap = (sub_shift - sub.ascent) + (sup_shift - sup.descent);
        if gap < p(6) {
            let delta = p(7) - (sup_shift - sup.descent);
            if delta > 0.0 {
                sup_shift += delta.min(p(6) - gap);
            }
            let gap = (sub_shift - sub.ascent) + (sup_shift - sup.descent);
            let delta = p(6) - gap;
            if delta > 0.0 {
                sub_shift += delta;
            }
        }
    }
    let mut metrics = Metrics {
        width: base.width,
        ascent: base.ascent,
        descent: base.descent,
    };
    parts[children[0]].x = 0.0;
    parts[children[0]].shift = 0.0;
    let mut end = base.width;
    if let Some(index) = sub {
        let part = &mut parts[index];
        part.x = base.width - largeop_italic;
        part.shift = -sub_shift;
        end = end.max(part.x + part.width);
        metrics.ascent = metrics.ascent.max(part.ascent - sub_shift);
        metrics.descent = metrics.descent.max(part.descent + sub_shift);
    }
    if let Some(index) = sup {
        let part = &mut parts[index];
        part.x = base.width + italic;
        part.shift = sup_shift;
        end = end.max(part.x + part.width);
        metrics.ascent = metrics.ascent.max(part.ascent + sup_shift);
        metrics.descent = metrics.descent.max(part.descent - sup_shift);
    }
    metrics.width = end + p(8);
    metrics
}

/// How far an underscript's baseline is below the base's bottom, and the extra space below it: a limit's gap and
/// minimum shift (no extra space), an accent right under the base, else a bar's gap and extra space.
fn under_drop(math: &MathStyle, script: &Part) -> (f64, f64) {
    let p = |i: usize| f64::from(math.params[i]);
    let has = |flag: u32| math.flags & flag != 0;
    if has(math_flags::UNDER_LIMIT) {
        return (p(0).max(p(1) + script.ascent), 0.0);
    }
    let drop = if has(math_flags::ACCENT_UNDER) {
        script.ascent
    } else {
        p(1) + script.ascent
    };
    (drop, p(2))
}

/// How far an overscript's baseline is above the base's top, and the extra space above it: a limit's gap and minimum
/// shift (no extra space), an accent by what the base leaves of the accent base height, else a bar's gap and extra
/// space.
fn over_rise(math: &MathStyle, base: &Part, script: &Part) -> (f64, f64) {
    let p = |i: usize| f64::from(math.params[i]);
    let has = |flag: u32| math.flags & flag != 0;
    if has(math_flags::OVER_LIMIT) {
        return (p(3).max(p(4) + script.descent), 0.0);
    }
    let rise = if has(math_flags::ACCENT) {
        (p(6) - base.ascent).max(0.0) + script.descent
    } else {
        p(4) + script.descent
    };
    (rise, p(5))
}

/// MathML Core §3.4.2: an underscript below the base and an overscript above it, centred on it (a large operator's
/// italic correction offsets them); limits keep a gap and a minimum shift, bars a gap and an extra space.
fn under_over(parts: &mut [Part], math: &MathStyle, children: &[usize]) -> Metrics {
    let p = |i: usize| f64::from(math.params[i]);
    let has = |flag: u32| math.flags & flag != 0;
    let base = parts[children[0]];
    let (under, over) = match math.kind {
        MathKind::Under => (Some(children[1]), None),
        MathKind::Over => (None, Some(children[1])),
        _ => (Some(children[1]), Some(children[2])),
    };
    let italic = if has(math_flags::LARGEOP_BASE) { p(7) } else { 0.0 };
    // Inline offsets around the base's middle: the largest right reach and the smallest left one.
    let (mut right, mut left) = (base.width / 2.0, -base.width / 2.0);
    if let Some(index) = under {
        let width = parts[index].width;
        right = right.max(width / 2.0 - italic / 2.0);
        left = left.min(-width / 2.0 - italic / 2.0);
    }
    let attachment = over.map(|index| {
        if has(math_flags::TOP_ACCENT) {
            p(8)
        } else {
            parts[index].width / 2.0
        }
    });
    if let (Some(index), Some(attachment)) = (over, attachment) {
        let width = parts[index].width;
        right = right.max(width - attachment + italic / 2.0);
        left = left.min(-attachment + italic / 2.0);
    }
    parts[children[0]].x = -left - base.width / 2.0;
    parts[children[0]].shift = 0.0;
    let mut metrics = Metrics {
        width: right - left,
        ascent: base.ascent,
        descent: base.descent,
    };
    if let Some(index) = under {
        let script = parts[index];
        let (drop, extra) = under_drop(math, &script);
        let part = &mut parts[index];
        part.x = -left - script.width / 2.0 - italic / 2.0;
        part.shift = -(base.descent + drop);
        metrics.descent = metrics.descent.max(base.descent + drop + script.descent + extra);
        metrics.ascent = metrics.ascent.max(script.ascent - base.descent - drop);
    }
    if let (Some(index), Some(attachment)) = (over, attachment) {
        let script = parts[index];
        let (rise, extra) = over_rise(math, &base, &script);
        let part = &mut parts[index];
        part.x = -left - attachment + italic / 2.0;
        part.shift = base.ascent + rise;
        metrics.ascent = metrics.ascent.max(base.ascent + rise + script.ascent + extra);
        metrics.descent = metrics.descent.max(script.descent - base.ascent - rise);
    }
    metrics
}

/// MathML Core §3.3.3: the sign, then its base under the overbar; a root's index raised before the sign.
fn radical(parts: &mut [Part], math: &MathStyle, root: Option<(usize, usize)>) -> Metrics {
    let p = |i: usize| f64::from(math.params[i]);
    let (gap, rule, extra) = (p(0), p(1), p(2));
    let surd = parts.iter().position(|part| part.kind == Some(MathKind::Surd));
    let sign = surd.map(|index| parts[index]);
    let (sign_width, sign_ascent, sign_descent) =
        sign.map_or((0.0, 0.0, 0.0), |sign| (sign.width, sign.ascent, sign.descent));
    // The base: a root's first child, a square root's children as a row.
    let base = match root {
        Some((base, _)) => {
            parts[base].x = 0.0;
            parts[base].shift = 0.0;
            Metrics {
                width: parts[base].width,
                ascent: parts[base].ascent,
                descent: parts[base].descent,
            }
        }
        None => math_row(parts, |part| !part.generated()),
    };
    let ascent = base.ascent.max(base.ascent + gap + rule + extra);
    let descent = base.descent.max(sign_ascent + sign_descent + extra - ascent);
    // Blink paints the overbar and the sign one gap above the base ink.
    // The rule and extra ascender contribute to the layout height only.
    let bar_top = base.ascent + gap;
    let mut radical = Metrics {
        width: sign_width.max(sign.map_or(0.0, |s| s.surd_min_width)) + base.width,
        ascent,
        descent,
    };
    let mut offset = 0.0;
    if let Some((_, index)) = root {
        let index_part = parts[index];
        let before = p(3).max(0.0);
        let after = p(4).max(-index_part.width);
        let raise = p(5) * (radical.ascent + radical.descent);
        let shift = -radical.descent + raise + index_part.descent;
        let part = &mut parts[index];
        part.x = before;
        part.shift = shift;
        offset = before + index_part.width + after;
        radical.ascent = radical.ascent.max(shift + index_part.ascent);
        radical.descent = radical.descent.max(index_part.descent - shift);
    }
    for part in parts.iter_mut() {
        match part.kind {
            Some(MathKind::Surd) => {
                part.x = offset;
                part.shift = bar_top - sign_ascent;
            }
            Some(MathKind::Bar) => {
                part.x = offset + sign_width;
                part.shift = bar_top;
                part.width = base.width;
            }
            _ => {}
        }
    }
    // The base after the sign.
    match root {
        Some((base, _)) => parts[base].x = offset + sign_width,
        None => {
            for part in parts.iter_mut().filter(|part| !part.generated()) {
                part.x += offset + sign_width;
            }
        }
    }
    radical.width += offset;
    radical
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radical_paints_at_the_glyph_advance_and_reserves_the_preferred_width() {
        let part = |kind, width, ascent, descent| Part {
            node: 0, record: NONE, margins: Edges::default(), width, surd_min_width: 0.0,
            ascent, descent, kind: Some(kind), hidden: false, x: 0.0, shift: 0.0,
        };
        let mut parts = [
            part(MathKind::Token, 9.0, 10.0, 0.0),
            part(MathKind::Surd, 11.0, 15.0, 1.0),
            part(MathKind::Bar, 0.0, 0.0, 0.0),
        ];
        parts[1].surd_min_width = 12.0;
        let mut math = MathStyle { kind: MathKind::Sqrt, ..MathStyle::default() };
        math.params[..3].copy_from_slice(&[1.25, 1.0, 1.0]);
        let result = radical(&mut parts, &math, None);
        assert_eq!((result.width, result.ascent, result.descent), (21.0, 13.25, 3.75));
        assert_eq!((parts[0].x, parts[2].x, parts[2].width), (11.0, 11.0, 9.0));
        assert_eq!(parts[2].shift, 11.25);
        assert_eq!(parts[1].shift + parts[1].ascent, parts[2].shift);
    }
}
