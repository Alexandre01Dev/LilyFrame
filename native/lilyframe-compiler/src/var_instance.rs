//! A variable TrueType font (fvar, gvar: Inter, JetBrains Mono, Geist as Google Fonts serve them) made static at one
//! weight, as a browser sets its `wght` axis to the weight asked (CSS Fonts 4 §5.2, an @font-face's `font-weight: 100
//! 900`). The engine (FreeType) and the TrueType reader that measures text know nothing of variations: they read the
//! instance this writes, its outlines and advances those of the weight. Before, `font-weight: 500` and `600` were drawn
//! and measured as the font's default instance (400).
//!
//! What is applied: fvar's axes normalized, avar's maps, gvar's deltas (shared and private point numbers, intermediate
//! regions, the untouched points interpolated as the spec's IUP), the phantom points' deltas to each glyph's advance and
//! left side bearing. The other axes stay at their defaults. The outlines are written without hinting instructions; the
//! tables of variations (fvar, gvar, avar, HVAR, MVAR, STAT, cvar) and those of device metrics (hdmx, LTSH, VDMX) are
//! left out. CFF2 outlines are not instanced (None).

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn i16_at(b: &[u8], at: usize) -> Option<i16> {
    u16_at(b, at).map(|v| v as i16)
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?]))
}

fn fixed_at(b: &[u8], at: usize) -> Option<f64> {
    Some(u32_at(b, at)? as i32 as f64 / 65536.0)
}

fn f2dot14_at(b: &[u8], at: usize) -> Option<f64> {
    Some(i16_at(b, at)? as f64 / 16384.0)
}

/// The tables of an sfnt by tag.
fn tables(sfnt: &[u8]) -> Option<Vec<([u8; 4], &[u8])>> {
    let count = u16_at(sfnt, 4)? as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let record = 12 + 16 * i;
        let tag: [u8; 4] = sfnt.get(record..record + 4)?.try_into().ok()?;
        let (offset, length) = (u32_at(sfnt, record + 8)? as usize, u32_at(sfnt, record + 12)? as usize);
        out.push((tag, sfnt.get(offset..offset.checked_add(length)?)?));
    }
    Some(out)
}

fn table<'a>(tables: &[([u8; 4], &'a [u8])], tag: &[u8; 4]) -> Option<&'a [u8]> {
    tables.iter().find(|(t, _)| t == tag).map(|(_, d)| *d)
}

/// The font's `wght` axis: (minimum, default, maximum); None for a font that is not variable in weight.
pub fn weight_axis(sfnt: &[u8]) -> Option<(f64, f64, f64)> {
    let t = tables(sfnt)?;
    table(&t, b"gvar")?;
    let fvar = table(&t, b"fvar")?;
    axes(fvar)?.into_iter().find(|a| &a.0 == b"wght").map(|a| (a.1, a.2, a.3))
}

fn axes(fvar: &[u8]) -> Option<Vec<([u8; 4], f64, f64, f64)>> {
    let (offset, count, size) = (u16_at(fvar, 4)? as usize, u16_at(fvar, 8)? as usize, u16_at(fvar, 10)? as usize);
    (0..count)
        .map(|i| {
            let at = offset + i * size;
            Some((fvar.get(at..at + 4)?.try_into().ok()?, fixed_at(fvar, at + 4)?, fixed_at(fvar, at + 8)?, fixed_at(fvar, at + 12)?))
        })
        .collect()
}

/// The font's axis `tag`: (minimum, default, maximum); None when it has none.
pub fn axis(sfnt: &[u8], tag: &[u8; 4]) -> Option<(f64, f64, f64)> {
    let t = tables(sfnt)?;
    let fvar = table(&t, b"fvar")?;
    axes(fvar)?.into_iter().find(|a| &a.0 == tag).map(|a| (a.1, a.2, a.3))
}

/// The normalized coordinates (F2DOT14 precision) of the font's axes with each of `values` at its value (the last
/// given for a tag wins), the others at default.
fn coordinates(t: &[([u8; 4], &[u8])], values: &[([u8; 4], f64)]) -> Option<Vec<f64>> {
    let axes = axes(table(t, b"fvar")?)?;
    let mut coords: Vec<f64> = axes
        .iter()
        .map(|&(tag, min, default, max)| {
            let Some(&(_, value)) = values.iter().rev().find(|(t, _)| *t == tag) else { return 0.0 };
            let v = value.clamp(min, max);
            if v < default && default > min {
                (v - default) / (default - min)
            } else if v > default && max > default {
                (v - default) / (max - default)
            } else {
                0.0
            }
        })
        .collect();
    if let Some(avar) = table(t, b"avar") {
        let mut at = 8;
        for c in coords.iter_mut() {
            let n = u16_at(avar, at)? as usize;
            let maps: Vec<(f64, f64)> = (0..n).map(|i| Some((f2dot14_at(avar, at + 2 + 4 * i)?, f2dot14_at(avar, at + 4 + 4 * i)?))).collect::<Option<_>>()?;
            at += 2 + 4 * n;
            if let Some(i) = maps.iter().position(|m| m.0 >= *c) {
                if maps[i].0 == *c || i == 0 {
                    *c = maps[i].1;
                } else {
                    let (a, b) = (maps[i - 1], maps[i]);
                    *c = a.1 + (b.1 - a.1) * (*c - a.0) / (b.0 - a.0);
                }
            }
        }
    }
    Some(coords.into_iter().map(|c| (c * 16384.0).round() / 16384.0).collect())
}

/// Packed point numbers (gvar): None for "all points".
fn points(data: &[u8], at: &mut usize) -> Option<Option<Vec<usize>>> {
    let first = *data.get(*at)? as usize;
    *at += 1;
    let count = if first & 0x80 != 0 {
        let c = ((first & 0x7F) << 8) | *data.get(*at)? as usize;
        *at += 1;
        c
    } else {
        first
    };
    if count == 0 {
        return Some(None);
    }
    let mut out = Vec::with_capacity(count);
    let mut last = 0usize;
    while out.len() < count {
        let control = *data.get(*at)?;
        *at += 1;
        let run = (control & 0x7F) as usize + 1;
        for _ in 0..run {
            if out.len() >= count {
                break;
            }
            let delta = if control & 0x80 != 0 {
                let v = u16_at(data, *at)? as usize;
                *at += 2;
                v
            } else {
                let v = *data.get(*at)? as usize;
                *at += 1;
                v
            };
            last += delta;
            out.push(last);
        }
    }
    Some(Some(out))
}

/// `count` packed deltas (gvar).
fn deltas(data: &[u8], at: &mut usize, count: usize) -> Option<Vec<f64>> {
    let mut out = Vec::with_capacity(count);
    while out.len() < count {
        let control = *data.get(*at)?;
        *at += 1;
        let run = (control & 0x3F) as usize + 1;
        for _ in 0..run {
            let v = if control & 0x80 != 0 {
                0.0
            } else if control & 0x40 != 0 {
                let v = i16_at(data, *at)? as f64;
                *at += 2;
                v
            } else {
                let v = *data.get(*at)? as i8 as f64;
                *at += 1;
                v
            };
            out.push(v);
        }
    }
    out.truncate(count);
    Some(out)
}

/// A tuple's scalar at `coords` (OpenType's "Algorithm for interpolating instance values").
fn scalar(coords: &[f64], peak: &[f64], region: Option<(&[f64], &[f64])>) -> f64 {
    let mut s = 1.0;
    for (i, &p) in peak.iter().enumerate() {
        let v = coords.get(i).copied().unwrap_or(0.0);
        if p == 0.0 {
            continue;
        }
        if v == 0.0 {
            return 0.0;
        }
        let (start, end) = match region {
            Some((a, b)) => (a[i], b[i]),
            None => (p.min(0.0), p.max(0.0)),
        };
        if v < start || v > end {
            return 0.0;
        }
        if v < p && p != start {
            s *= (v - start) / (p - start);
        } else if v > p && p != end {
            s *= (end - v) / (end - p);
        }
    }
    s
}

/// The untouched points' deltas of a simple glyph's contour, from its touched ones (gvar's IUP).
fn interpolate(original: &[(f64, f64)], ends: &[usize], touched: &[bool], d: &mut [(f64, f64)]) {
    let mut start = 0;
    for &end in ends {
        if end < start || end >= original.len() {
            break;
        }
        let contour: Vec<usize> = (start..=end).collect();
        let refs: Vec<usize> = contour.iter().copied().filter(|&i| touched[i]).collect();
        if !refs.is_empty() {
            for &i in &contour {
                if touched[i] {
                    continue;
                }
                // The touched points before and after it, around the contour.
                let prev = refs.iter().rev().find(|&&r| r < i).copied().unwrap_or(*refs.last().unwrap());
                let next = refs.iter().find(|&&r| r > i).copied().unwrap_or(refs[0]);
                for axis in 0..2 {
                    let get = |p: (f64, f64)| if axis == 0 { p.0 } else { p.1 };
                    let (c, c1, c2) = (get(original[i]), get(original[prev]), get(original[next]));
                    let (d1, d2) = (get(d[prev]), get(d[next]));
                    let value = if c1 == c2 {
                        if d1 == d2 { d1 } else { 0.0 }
                    } else {
                        let (lo, hi, dlo, dhi) = if c1 < c2 { (c1, c2, d1, d2) } else { (c2, c1, d2, d1) };
                        if c <= lo {
                            dlo
                        } else if c >= hi {
                            dhi
                        } else {
                            dlo + (c - lo) * (dhi - dlo) / (hi - lo)
                        }
                    };
                    if axis == 0 { d[i].0 = value } else { d[i].1 = value }
                }
            }
        }
        start = end + 1;
    }
}

/// A glyph's deltas at `coords` for its `n` points (its own and the four phantom points), its simple outline's points
/// and contour ends given for the interpolation of untouched points (none for a composite glyph).
fn glyph_deltas(gvar: &[u8], glyph: usize, coords: &[f64], n: usize, outline: Option<(&[(f64, f64)], &[usize])>) -> Option<Vec<(f64, f64)>> {
    let axis_count = u16_at(gvar, 4)? as usize;
    let shared_offset = u32_at(gvar, 8)? as usize;
    let glyph_count = u16_at(gvar, 12)? as usize;
    let long = u16_at(gvar, 14)? & 1 != 0;
    let array = u32_at(gvar, 16)? as usize;
    if glyph >= glyph_count {
        return Some(vec![(0.0, 0.0); n]);
    }
    let offset = |i: usize| -> Option<usize> { if long { Some(u32_at(gvar, 20 + 4 * i)? as usize) } else { Some(u16_at(gvar, 20 + 2 * i)? as usize * 2) } };
    let (from, to) = (offset(glyph)?, offset(glyph + 1)?);
    let mut total = vec![(0.0, 0.0); n];
    if to <= from {
        return Some(total);
    }
    let data = gvar.get(array + from..array + to)?;
    let header = u16_at(data, 0)?;
    let count = (header & 0x0FFF) as usize;
    let mut serialized = u16_at(data, 2)? as usize;
    let shared_points = if header & 0x8000 != 0 { points(data, &mut serialized)? } else { None };
    let mut at = 4;
    let read_tuple = |at: &mut usize| -> Option<Vec<f64>> {
        let t = (0..axis_count).map(|i| f2dot14_at(data, *at + 2 * i)).collect::<Option<Vec<f64>>>()?;
        *at += 2 * axis_count;
        Some(t)
    };
    for _ in 0..count {
        let size = u16_at(data, at)? as usize;
        let index = u16_at(data, at + 2)?;
        at += 4;
        let peak = if index & 0x8000 != 0 {
            read_tuple(&mut at)?
        } else {
            let base = shared_offset + (index & 0x0FFF) as usize * axis_count * 2;
            (0..axis_count).map(|i| f2dot14_at(gvar, base + 2 * i)).collect::<Option<Vec<f64>>>()?
        };
        let region = if index & 0x4000 != 0 { Some((read_tuple(&mut at)?, read_tuple(&mut at)?)) } else { None };
        let mut here = serialized;
        serialized += size;
        let s = scalar(coords, &peak, region.as_ref().map(|(a, b)| (a.as_slice(), b.as_slice())));
        if s == 0.0 {
            continue;
        }
        let these = if index & 0x2000 != 0 { points(data, &mut here)? } else { shared_points.clone() };
        let numbers: Vec<usize> = these.unwrap_or_else(|| (0..n).collect());
        let xs = deltas(data, &mut here, numbers.len())?;
        let ys = deltas(data, &mut here, numbers.len())?;
        let mut d = vec![(0.0, 0.0); n];
        let mut touched = vec![false; n];
        for (k, &p) in numbers.iter().enumerate() {
            if p < n {
                d[p] = (xs[k], ys[k]);
                touched[p] = true;
            }
        }
        if let Some((original, ends)) = outline
            && touched.iter().take(original.len()).any(|t| !t)
        {
            interpolate(original, ends, &touched, &mut d);
        }
        for (t, x) in total.iter_mut().zip(&d) {
            t.0 += x.0 * s;
            t.1 += x.1 * s;
        }
    }
    Some(total)
}

/// An ItemVariationStore's delta for (outer, inner) at `coords` (OpenType's common table, HVAR's advances).
fn item_delta(store: &[u8], outer: usize, inner: usize, coords: &[f64]) -> Option<f64> {
    let regions_at = u32_at(store, 2)? as usize;
    let data_count = u16_at(store, 6)? as usize;
    if outer >= data_count {
        return Some(0.0);
    }
    let data = u32_at(store, 8 + 4 * outer)? as usize;
    let axis_count = u16_at(store, regions_at)? as usize;
    let item_count = u16_at(store, data)? as usize;
    let word_field = u16_at(store, data + 2)?;
    let (long, words) = (word_field & 0x8000 != 0, (word_field & 0x7FFF) as usize);
    let region_count = u16_at(store, data + 4)? as usize;
    if inner >= item_count {
        return Some(0.0);
    }
    let indexes: Vec<usize> = (0..region_count).map(|i| u16_at(store, data + 6 + 2 * i).map(|v| v as usize)).collect::<Option<_>>()?;
    let (big, small) = if long { (4, 2) } else { (2, 1) };
    let row_size = words.min(region_count) * big + (region_count - words.min(region_count)) * small;
    let mut at = data + 6 + 2 * region_count + inner * row_size;
    let mut total = 0.0;
    for (k, &region) in indexes.iter().enumerate() {
        let delta = if k < words {
            let v = if long { u32_at(store, at)? as i32 as f64 } else { i16_at(store, at)? as f64 };
            at += big;
            v
        } else {
            let v = if long { i16_at(store, at)? as f64 } else { *store.get(at)? as i8 as f64 };
            at += small;
            v
        };
        let base = regions_at + 4 + region * axis_count * 6;
        let mut s = 1.0;
        for axis in 0..axis_count {
            let (start, peak, end) = (f2dot14_at(store, base + axis * 6)?, f2dot14_at(store, base + axis * 6 + 2)?, f2dot14_at(store, base + axis * 6 + 4)?);
            s *= scalar(&[coords.get(axis).copied().unwrap_or(0.0)], &[peak], Some((&[start], &[end])));
        }
        total += delta * s;
    }
    Some(total)
}

/// HVAR's advance delta for a glyph at `coords` (it rules over gvar's phantom points when the font has it).
fn hvar_advance(hvar: &[u8], glyph: usize, coords: &[f64]) -> Option<f64> {
    let store = hvar.get(u32_at(hvar, 4)? as usize..)?;
    let map = u32_at(hvar, 8)? as usize;
    let (outer, inner) = if map == 0 {
        (0, glyph)
    } else {
        let m = hvar.get(map..)?;
        let (format, entry) = (*m.first()?, *m.get(1)?);
        let (count, start) = if format == 1 { (u32_at(m, 2)? as usize, 6) } else { (u16_at(m, 2)? as usize, 4) };
        let size = ((entry >> 4) & 3) as usize + 1;
        let inner_bits = (entry & 0xF) as usize + 1;
        let i = glyph.min(count.saturating_sub(1));
        let mut v = 0u32;
        for b in 0..size {
            v = (v << 8) | *m.get(start + i * size + b)? as u32;
        }
        ((v >> inner_bits) as usize, (v & ((1u32 << inner_bits) - 1)) as usize)
    };
    item_delta(store, outer, inner, coords)
}

/// A simple glyph read: contour ends, flags (on curve), points.
fn read_simple(g: &[u8], contours: usize) -> Option<(Vec<usize>, Vec<bool>, Vec<(f64, f64)>)> {
    let ends: Vec<usize> = (0..contours).map(|i| u16_at(g, 10 + 2 * i).map(|v| v as usize)).collect::<Option<_>>()?;
    let n = ends.last().map_or(0, |e| e + 1);
    let mut at = 10 + 2 * contours;
    let instructions = u16_at(g, at)? as usize;
    at += 2 + instructions;
    let mut flags = Vec::with_capacity(n);
    while flags.len() < n {
        let f = *g.get(at)?;
        at += 1;
        flags.push(f);
        if f & 0x08 != 0 {
            let repeat = *g.get(at)?;
            at += 1;
            for _ in 0..repeat {
                flags.push(f);
            }
        }
    }
    flags.truncate(n);
    let mut coord = |short: u8, same: u8| -> Option<Vec<f64>> {
        let mut v = 0i32;
        let mut out = Vec::with_capacity(n);
        for &f in &flags {
            if f & short != 0 {
                let d = *g.get(at)? as i32;
                at += 1;
                v += if f & same != 0 { d } else { -d };
            } else if f & same == 0 {
                v += i16_at(g, at)? as i32;
                at += 2;
            }
            out.push(v as f64);
        }
        Some(out)
    };
    let xs = coord(0x02, 0x10)?;
    let ys = coord(0x04, 0x20)?;
    Some((ends, flags.iter().map(|f| f & 1 != 0).collect(), xs.into_iter().zip(ys).collect()))
}

/// The font `sfnt` with `wght` at `weight`, static; None for a font it cannot instance (not TrueType outlines, no
/// gvar, a table that does not read).
pub fn instance(sfnt: &[u8], weight: f64) -> Option<Vec<u8>> {
    instance_at(sfnt, &[(*b"wght", weight)])
}

/// The font `sfnt` with each axis of `values` at its value (the others at default), static.
pub fn instance_at(sfnt: &[u8], values: &[([u8; 4], f64)]) -> Option<Vec<u8>> {
    let t = tables(sfnt)?;
    let gvar = table(&t, b"gvar")?;
    let (glyf, loca, head, hhea, hmtx, maxp) =
        (table(&t, b"glyf")?, table(&t, b"loca")?, table(&t, b"head")?, table(&t, b"hhea")?, table(&t, b"hmtx")?, table(&t, b"maxp")?);
    let coords = coordinates(&t, values)?;
    let hvar = table(&t, b"HVAR");
    let glyphs = u16_at(maxp, 4)? as usize;
    let long_loca = i16_at(head, 50)? != 0;
    let loca_at = |i: usize| -> Option<usize> { if long_loca { Some(u32_at(loca, 4 * i)? as usize) } else { Some(u16_at(loca, 2 * i)? as usize * 2) } };
    let metrics = u16_at(hhea, 34)? as usize;
    let advance = |i: usize| u16_at(hmtx, 4 * i.min(metrics.max(1) - 1));
    let lsb = |i: usize| if i < metrics { i16_at(hmtx, 4 * i + 2) } else { i16_at(hmtx, 4 * metrics + 2 * (i - metrics)) };

    let mut new_glyf: Vec<u8> = Vec::with_capacity(glyf.len());
    let mut new_loca: Vec<u8> = Vec::with_capacity(4 * (glyphs + 1));
    let mut new_hmtx: Vec<u8> = Vec::with_capacity(4 * glyphs);
    let mut widest = 0u16;
    for gi in 0..glyphs {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let (from, to) = (loca_at(gi)?, loca_at(gi + 1)?);
        let g = if to > from { glyf.get(from..to)? } else { &[][..] };
        let (adv, side) = (advance(gi)? as f64, lsb(gi)? as f64);
        let x_min = if g.len() >= 10 { i16_at(g, 2)? as f64 } else { 0.0 };
        let pp1 = x_min - side;
        let (new_adv, new_side);
        if g.len() < 10 {
            // No outline: only its phantom points move.
            let d = glyph_deltas(gvar, gi, &coords, 4, None)?;
            new_adv = (adv + d[1].0 - d[0].0).round();
            new_side = 0.0;
        } else if i16_at(g, 0)? >= 0 {
            let contours = i16_at(g, 0)? as usize;
            let (ends, on, original) = read_simple(g, contours)?;
            let n = original.len();
            let d = glyph_deltas(gvar, gi, &coords, n + 4, Some((&original, &ends)))?;
            let moved: Vec<(i32, i32)> = original.iter().zip(&d).map(|(p, q)| ((p.0 + q.0).round() as i32, (p.1 + q.1).round() as i32)).collect();
            let (x0, y0, x1, y1) = if moved.is_empty() {
                (0, 0, 0, 0)
            } else {
                (moved.iter().map(|p| p.0).min()?, moved.iter().map(|p| p.1).min()?, moved.iter().map(|p| p.0).max()?, moved.iter().map(|p| p.1).max()?)
            };
            new_adv = (adv + d[n + 1].0 - d[n].0).round();
            new_side = x0 as f64 - (pp1 + d[n].0).round();
            let mut out = Vec::with_capacity(12 + 2 * contours + 5 * n);
            for v in [contours as i16, x0 as i16, y0 as i16, x1 as i16, y1 as i16] {
                out.extend_from_slice(&v.to_be_bytes());
            }
            for e in &ends {
                out.extend_from_slice(&(*e as u16).to_be_bytes());
            }
            out.extend_from_slice(&0u16.to_be_bytes());
            out.extend(on.iter().map(|&o| o as u8));
            let mut last = (0i32, 0i32);
            let mut ys = Vec::with_capacity(2 * n);
            for p in &moved {
                out.extend_from_slice(&((p.0 - last.0) as i16).to_be_bytes());
                ys.extend_from_slice(&((p.1 - last.1) as i16).to_be_bytes());
                last = *p;
            }
            out.extend_from_slice(&ys);
            new_glyf.extend_from_slice(&out);
        } else {
            // A composite: its components' offsets move (one point each), then the phantom points.
            let mut at = 10;
            let mut components = Vec::new();
            loop {
                let flags = u16_at(g, at)?;
                let index = u16_at(g, at + 2)?;
                at += 4;
                let (a1, a2) = if flags & 0x01 != 0 {
                    let v = (i16_at(g, at)? as i32, i16_at(g, at + 2)? as i32);
                    at += 4;
                    v
                } else {
                    let v = (*g.get(at)? as i8 as i32, *g.get(at + 1)? as i8 as i32);
                    at += 2;
                    v
                };
                let scale_len = if flags & 0x08 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 };
                let scale = g.get(at..at + scale_len)?.to_vec();
                at += scale_len;
                components.push((flags, index, a1, a2, scale));
                if flags & 0x20 == 0 {
                    break;
                }
            }
            let n = components.len();
            let d = glyph_deltas(gvar, gi, &coords, n + 4, None)?;
            new_adv = (adv + d[n + 1].0 - d[n].0).round();
            new_side = side + (d[n].0 * -1.0).round();
            let mut out = g[..10].to_vec();
            for (k, (flags, index, a1, a2, scale)) in components.iter().enumerate() {
                let xy = flags & 0x02 != 0;
                let (b1, b2) = if xy { (a1 + d[k].0.round() as i32, a2 + d[k].1.round() as i32) } else { (*a1, *a2) };
                // Words always, the instructions gone (their flag cleared).
                let new_flags = (flags | 0x01) & !0x100;
                out.extend_from_slice(&new_flags.to_be_bytes());
                out.extend_from_slice(&index.to_be_bytes());
                if xy {
                    out.extend_from_slice(&(b1 as i16).to_be_bytes());
                    out.extend_from_slice(&(b2 as i16).to_be_bytes());
                } else {
                    out.extend_from_slice(&(b1 as u16).to_be_bytes());
                    out.extend_from_slice(&(b2 as u16).to_be_bytes());
                }
                out.extend_from_slice(scale);
            }
            new_glyf.extend_from_slice(&out);
        }
        while new_glyf.len() % 4 != 0 {
            new_glyf.push(0);
        }
        let new_adv = match hvar.and_then(|h| hvar_advance(h, gi, &coords)) {
            Some(d) => (adv + d).round(),
            None => new_adv,
        };
        let a = new_adv.clamp(0.0, 65535.0) as u16;
        widest = widest.max(a);
        new_hmtx.extend_from_slice(&a.to_be_bytes());
        new_hmtx.extend_from_slice(&(new_side.clamp(-32768.0, 32767.0) as i16).to_be_bytes());
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    new_head[8..12].copy_from_slice(&[0; 4]);
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut new_hhea = hhea.to_vec();
    new_hhea[10..12].copy_from_slice(&widest.to_be_bytes());
    new_hhea[34..36].copy_from_slice(&(glyphs as u16).to_be_bytes());
    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for (tag, data) in &t {
        let replaced = match tag {
            b"fvar" | b"gvar" | b"avar" | b"HVAR" | b"MVAR" | b"STAT" | b"cvar" | b"hdmx" | b"LTSH" | b"VDMX" => continue,
            b"glyf" => new_glyf.clone(),
            b"loca" => new_loca.clone(),
            b"hmtx" => new_hmtx.clone(),
            b"head" => new_head.clone(),
            b"hhea" => new_hhea.clone(),
            b"OS/2" if data.len() >= 6 => {
                let mut os2 = data.to_vec();
                if let Some(&(_, weight)) = values.iter().rev().find(|(t, _)| t == b"wght") {
                    os2[4..6].copy_from_slice(&(weight.round().clamp(1.0, 1000.0) as u16).to_be_bytes());
                }
                os2
            }
            _ => data.to_vec(),
        };
        out_tables.push((*tag, replaced));
    }
    Some(write_sfnt(out_tables))
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn write_sfnt(mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
    tables.sort_by_key(|t| t.0);
    let count = tables.len();
    let power = (count.max(1) as u32).ilog2();
    let range = 16u16 << power;
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&range.to_be_bytes());
    out.extend_from_slice(&(power as u16).to_be_bytes());
    out.extend_from_slice(&((count as u16) * 16 - range).to_be_bytes());
    let mut offset = 12 + 16 * count;
    let mut body = Vec::new();
    for (tag, data) in &tables {
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        body.extend_from_slice(data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        offset = 12 + 16 * count + body.len();
    }
    out.extend_from_slice(&body);
    // head's checkSumAdjustment: 0xB1B0AFBA less the whole font's sum.
    let total = checksum(&out);
    if let Some(head) = tables.iter().position(|t| &t.0 == b"head") {
        let at = u32_at(&out, 12 + 16 * head + 8).unwrap_or(0) as usize + 8;
        if at + 4 <= out.len() {
            out[at..at + 4].copy_from_slice(&0xB1B0_AFBAu32.wrapping_sub(total).to_be_bytes());
        }
    }
    out
}

/// The file of `file`'s font (a site's face, its sfnt) at `weight`: written once to the font cache beside the decoded
/// WOFFs (named by the font's bytes and the weight); `file` itself when it is not variable in weight or is at its
/// default there, None when it cannot be instanced.
pub fn instance_file(file: &str, weight: i32) -> Option<String> {
    let sfnt = std::fs::read(file).ok()?;
    let (_, default, _) = weight_axis(&sfnt)?;
    if (weight as f64 - default).abs() < 0.5 {
        origins().lock().unwrap_or_else(|e| e.into_inner()).insert(file.to_string(), (file.to_string(), weight as f64));
        return Some(file.to_string());
    }
    let path = written(&sfnt, &format!("wght{weight}"), &[(*b"wght", weight as f64)])?;
    origins().lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone(), (file.to_string(), weight as f64));
    Some(path)
}

/// The instance of `sfnt` at `values` in the font cache, named by the font's bytes and `suffix`: written once.
fn written(sfnt: &[u8], suffix: &str, values: &[([u8; 4], f64)]) -> Option<String> {
    let folder = crate::woff::cache_folder()?;
    let name = format!("{:016x}-{suffix}.ttf", crate::woff::fnv1a(sfnt));
    let path = if cfg!(windows) { crate::site::combine(&folder, &name) } else { std::path::Path::new(&folder).join(&name).to_string_lossy().into_owned() };
    if std::fs::metadata(&path).is_ok_and(|m| m.is_file() && m.len() > 0) {
        return Some(path);
    }
    let made = instance_at(sfnt, values)?;
    std::fs::create_dir_all(&folder).ok()?;
    let temporary = format!("{path}.{}.tmp", std::process::id());
    std::fs::write(&temporary, &made).ok()?;
    if std::fs::rename(&temporary, &path).is_err() {
        let _ = std::fs::remove_file(&temporary);
        if !std::fs::metadata(&path).is_ok_and(|m| m.len() == made.len() as u64) {
            return None;
        }
    }
    Some(path)
}

/// Each weight's instance file (and a variable font's own file at its default weight): the variable font it was made
/// of and its weight, which an optical size or `font-variation-settings` instances again.
fn origins() -> &'static std::sync::Mutex<std::collections::HashMap<String, (String, f64)>> {
    static ORIGINS: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, (String, f64)>>> = std::sync::OnceLock::new();
    ORIGINS.get_or_init(Default::default)
}

/// The faces whose font has no opsz axis to set (not variable, or variable without one).
fn plain_faces() -> &'static std::sync::Mutex<std::collections::HashSet<String>> {
    static PLAIN: std::sync::OnceLock<std::sync::Mutex<std::collections::HashSet<String>>> = std::sync::OnceLock::new();
    PLAIN.get_or_init(Default::default)
}

/// Whether the variable font behind `face` has an opsz axis (its file read; false for a face that is not variable).
fn has_opsz(face: &str) -> bool {
    let Some(file) = crate::site::face_file(face) else { return false };
    let variable = origins().lock().unwrap_or_else(|e| e.into_inner()).get(&file).map(|o| o.0.clone()).unwrap_or(file);
    if variables().lock().unwrap_or_else(|e| e.into_inner()).get(&variable) == Some(&false) {
        return false;
    }
    std::fs::read(&variable).ok().is_some_and(|sfnt| axis(&sfnt, b"opsz").is_some())
}

/// Whether a font file is variable (fvar and gvar), for each file `optical_face` read.
fn variables() -> &'static std::sync::Mutex<std::collections::HashMap<String, bool>> {
    static VARIABLES: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, bool>>> = std::sync::OnceLock::new();
    VARIABLES.get_or_init(Default::default)
}

/// The faces `optical_face` made, each the face it was made of.
fn derived() -> &'static std::sync::Mutex<std::collections::HashMap<String, String>> {
    static DERIVED: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, String>>> = std::sync::OnceLock::new();
    DERIVED.get_or_init(Default::default)
}

type OpticalKey = (String, i64, bool, String);

/// `optical_face`'s answers (at most `OPTICAL_CACHE`; forgotten all at once past it).
fn optical_cache() -> &'static std::sync::Mutex<std::collections::HashMap<OpticalKey, Option<String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<OpticalKey, Option<String>>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}
const OPTICAL_CACHE: usize = 512;

/// Forgets the faces made and what was told of faces by name (`site::forget_site_faces`: the next page's faces may
/// bear the same names).
pub fn forget_faces() {
    plain_faces().lock().unwrap_or_else(|e| e.into_inner()).clear();
    optical_cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    derived().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The face `face` stands for when it is one `optical_face` made; else `face`.
pub fn base_face(face: &str) -> String {
    derived().lock().unwrap_or_else(|e| e.into_inner()).get(face).cloned().unwrap_or_else(|| face.to_string())
}

/// `font-variation-settings`' axes: `"wght" 650, "opsz" 20` (quoted four-letter tags and numbers); empty for `normal`
/// or a value that does not read (dropped as a browser drops it).
pub fn variation_settings(value: &str) -> Vec<([u8; 4], f64)> {
    let value = value.trim();
    if value.is_empty() || value == "normal" {
        return Vec::new();
    }
    let mut out = Vec::new();
    for part in value.split(',') {
        let part = part.trim();
        let quote = match part.chars().next() {
            Some(q @ ('"' | '\'')) => q,
            _ => return Vec::new(),
        };
        let Some(end) = part[1..].find(quote).map(|e| e + 1) else { return Vec::new() };
        let tag = &part[1..end];
        let Ok(tag): Result<[u8; 4], _> = tag.as_bytes().try_into() else { return Vec::new() };
        let Ok(v) = part[end + 1..].trim().parse::<f64>() else { return Vec::new() };
        out.push((tag, v));
    }
    out
}

/// The face a text in the site's face `face` at `size` px is drawn in, as Chromium sets a variable font's axes: `opsz`
/// at the size when `auto` (font-optical-sizing: auto, CSS Fonts 4 §7.1), clamped to the axis, then the axes of
/// `settings` (font-variation-settings, which win). The face is a weight's instance (`instance_file`) or a variable
/// font: the variable font is instanced again with its weight and those axes, registered as a face of its own (its
/// family and segments the face's). None when nothing changes (not a variable font, no such axis, the axes at the
/// instance's), and the face is drawn as it is. Before, Inter (opsz 14 to 32) was drawn at opsz 14 at every size, its
/// text at 16 px about 1 % wider than Edge's.
pub fn optical_face(face: &str, size: f64, auto: bool, settings: &str) -> Option<String> {
    if face.is_empty() || (!auto && settings.trim().is_empty()) {
        return None;
    }
    // (Most texts' faces have no axis to set: told apart without a key made, as face_of is asked for each text.)
    if settings.is_empty() && plain_faces().lock().unwrap_or_else(|e| e.into_inner()).contains(face) {
        return None;
    }
    // (A quarter pixel apart: the instances a page's sizes make stay few.)
    let quarter = (size * 4.0).round() as i64;
    let key: OpticalKey = (face.to_string(), quarter, auto, settings.to_string());
    if let Some(found) = optical_cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return found.clone();
    }
    let made = optical_made(face, quarter as f64 / 4.0, auto, settings);
    if made.is_none() && settings.is_empty() && !has_opsz(face) {
        plain_faces().lock().unwrap_or_else(|e| e.into_inner()).insert(face.to_string());
    }
    let mut cache = optical_cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= OPTICAL_CACHE {
        cache.clear();
    }
    cache.insert(key, made.clone());
    made
}

fn optical_made(face: &str, size: f64, auto: bool, settings: &str) -> Option<String> {
    let file = crate::site::face_file(face)?;
    let known = origins().lock().unwrap_or_else(|e| e.into_inner()).get(&file).cloned();
    let (variable, weight) = match known {
        Some((variable, weight)) => (variable, Some(weight)),
        None => (file.clone(), None),
    };
    // (Most faces are not variable, the platform's among them: each file read once to tell.)
    if variables().lock().unwrap_or_else(|e| e.into_inner()).get(&variable) == Some(&false) {
        return None;
    }
    let sfnt = std::fs::read(&variable).ok()?;
    let is_variable = tables(&sfnt).is_some_and(|t| table(&t, b"fvar").is_some() && table(&t, b"gvar").is_some());
    variables().lock().unwrap_or_else(|e| e.into_inner()).insert(variable.clone(), is_variable);
    if !is_variable {
        return None;
    }
    let mut values: Vec<([u8; 4], f64)> = Vec::new();
    if let Some(w) = weight {
        values.push((*b"wght", w));
    }
    let mut changed = false;
    if auto && let Some((min, default, max)) = axis(&sfnt, b"opsz") {
        let opsz = size.clamp(min, max);
        changed |= (opsz - default).abs() >= 0.125;
        values.push((*b"opsz", opsz));
    }
    for (tag, v) in variation_settings(settings) {
        if let Some((min, default, max)) = axis(&sfnt, &tag) {
            let now = values.iter().rev().find(|(t, _)| *t == tag).map_or(default, |x| x.1);
            changed |= (v.clamp(min, max) - now).abs() >= 0.125;
            values.retain(|(t, _)| *t != tag);
            values.push((tag, v));
        }
    }
    if !changed {
        return None;
    }
    let suffix: Vec<String> = values.iter().map(|(t, v)| format!("{}{}", String::from_utf8_lossy(t), (v * 100.0).round() / 100.0)).collect();
    let suffix = suffix.join("-");
    let path = written(&sfnt, &suffix, &values)?;
    let name = format!("{face} @{suffix}");
    crate::site::register_site_face(&name, &path);
    if let Some(family) = crate::site::site_family(face) {
        crate::site::register_site_family(&name, &family);
    }
    if let Some(segments) = crate::site::face_segments(face) {
        let renamed = segments.iter().map(|s| (if s.face == face { name.clone() } else { s.face.clone() }, s.ranges.clone())).collect();
        crate::site::register_face_segments(&name, renamed);
    }
    derived().lock().unwrap_or_else(|e| e.into_inner()).insert(name.clone(), face.to_string());
    Some(name)
}

#[cfg(test)]
mod tests {
    #[test]
    fn packed_point_numbers_and_deltas_read_as_the_spec_writes_them() {
        // 3 points: a run of 3 bytes, 1, +2, +3 -> 1, 3, 6.
        let mut at = 0;
        assert_eq!(super::points(&[3, 0x02, 1, 2, 3], &mut at).unwrap(), Some(vec![1, 3, 6]));
        assert_eq!(at, 5);
        let mut at = 0;
        assert_eq!(super::points(&[0], &mut at).unwrap(), None, "all points");
        // Two zeros, then words 300 and -2.
        let mut at = 0;
        assert_eq!(super::deltas(&[0x81, 0x41, 0x01, 0x2C, 0xFF, 0xFE], &mut at, 4).unwrap(), vec![0.0, 0.0, 300.0, -2.0]);
    }

    #[test]
    fn a_tuples_scalar_is_its_region_tent() {
        assert_eq!(super::scalar(&[0.5], &[1.0], None), 0.5);
        assert_eq!(super::scalar(&[-0.5], &[1.0], None), 0.0);
        assert_eq!(super::scalar(&[0.75], &[0.5], Some((&[0.0], &[1.0]))), 0.5);
        assert_eq!(super::scalar(&[0.0], &[1.0], None), 0.0);
    }
}
