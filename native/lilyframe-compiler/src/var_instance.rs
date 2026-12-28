//! A variable TrueType font (fvar, gvar: Inter, JetBrains Mono, Geist as Google Fonts serve them) made static at one
//! weight, as a browser sets its `wght` axis to the weight asked (CSS Fonts 4 §5.2, an @font-face's `font-weight: 100
//! 900`). The engine (FreeType) and the TrueType reader that measures text know nothing of variations: they read the
//! instance this writes, its outlines and advances those of the weight. Before, `font-weight: 500` and `600` were drawn
//! and measured as the font's default instance (400).
//!
//! What is applied: fvar's axes normalized, avar's maps (and its deltas, version 2), the features GSUB has at that place of
//! the axes, gvar's deltas (shared and private point numbers, intermediate
//! regions, the untouched points interpolated as the spec's IUP), the phantom points' deltas to each glyph's advance and
//! left side bearing. The other axes stay at their defaults. The outlines are written without hinting instructions; the
//! tables of variations (fvar, gvar, avar, HVAR, MVAR, STAT, cvar) and those of device metrics (hdmx, LTSH, VDMX) are
//! left out. CFF2 outlines are not instanced (None).

use crate::told_face::Step;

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
    tables_at(sfnt, 0)
}

/// `tables` of the font whose table directory is at `start` (a collection's face).
fn tables_at(sfnt: &[u8], start: usize) -> Option<Vec<([u8; 4], &[u8])>> {
    let count = u16_at(sfnt, start.checked_add(4)?)? as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let record = start.checked_add(12 + 16 * i)?;
        let tag: [u8; 4] = sfnt.get(record..record + 4)?.try_into().ok()?;
        let (offset, length) = (u32_at(sfnt, record + 8)? as usize, u32_at(sfnt, record + 12)? as usize);
        out.push((tag, sfnt.get(offset..offset.checked_add(length)?)?));
    }
    Some(out)
}

fn table<'a>(tables: &[([u8; 4], &'a [u8])], tag: &[u8; 4]) -> Option<&'a [u8]> {
    tables.iter().find(|(t, _)| t == tag).map(|(_, d)| *d)
}

/// The hash (`woff::fnv1a`) of a font file and its tables named in `wanted`, in one read of `file` a piece at a time. A
/// system font weighs megabytes (macOS' SFNS.ttf 7.9) and a few kilobytes of it are asked for: read whole, its room stayed
/// with the process, a third of what a small page takes. None without the table `present`, which is not kept (`gvar` is most
/// of the file), and where `tables` gives none: a table past the file's end.
fn read_tables(mut file: impl std::io::Read, wanted: &[[u8; 4]], present: &[u8; 4]) -> Option<(u64, Vec<([u8; 4], Vec<u8>)>)> {
    use std::io::Read;
    let mut piece = Vec::new();
    file.by_ref().take(12).read_to_end(&mut piece).ok()?;
    let directory = 16 * u16_at(&piece, 4)? as usize;
    file.by_ref().take(directory as u64).read_to_end(&mut piece).ok()?;
    let mut records: Vec<([u8; 4], u64, u64)> = Vec::with_capacity(directory / 16);
    for record in piece.get(12..12 + directory)?.chunks_exact(16) {
        let start = u32_at(record, 8)? as u64;
        records.push((record[..4].try_into().ok()?, start, start + u32_at(record, 12)? as u64));
    }
    if !records.iter().any(|(tag, ..)| tag == present) {
        return None;
    }
    // (The first of a tag, as `table` finds it.)
    let mut kept: Vec<([u8; 4], u64, u64, Vec<u8>)> = Vec::new();
    for &(tag, start, end) in records.iter().filter(|(tag, ..)| wanted.contains(tag)) {
        if !kept.iter().any(|k| k.0 == tag) {
            kept.push((tag, start, end, Vec::new()));
        }
    }
    let (mut hash, mut at) = (crate::woff::fnv1a(&[]), 0u64);
    while !piece.is_empty() {
        hash = crate::woff::fnv1a_after(hash, &piece);
        let next = at + piece.len() as u64;
        for (_, start, end, data) in &mut kept {
            let (from, to) = ((*start).max(at), (*end).min(next));
            if from < to {
                data.extend_from_slice(&piece[(from - at) as usize..(to - at) as usize]);
            }
        }
        at = next;
        piece.clear();
        file.by_ref().take(64 << 10).read_to_end(&mut piece).ok()?;
    }
    if records.iter().any(|&(_, _, end)| end > at) {
        return None;
    }
    Some((hash, kept.into_iter().map(|(tag, _, _, data)| (tag, data)).collect()))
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
    if size < 16 || count > fvar.len().checked_sub(offset)? / size {
        return None;
    }
    (0..count)
        .map(|i| {
            let at = offset + i * size;
            let (min, default, max) = (fixed_at(fvar, at + 4)?, fixed_at(fvar, at + 8)?, fixed_at(fvar, at + 12)?);
            (min <= default && default <= max).then_some((fvar.get(at..at + 4)?.try_into().ok()?, min, default, max))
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
        for c in coords.iter_mut().take(u16_at(avar, 6)? as usize) {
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
        // Version 2: each axis moved by its deltas at the place these maps give (OpenType 1.9.1).
        if u16_at(avar, 0)? == 2 {
            let (map, store) = (u32_at(avar, at)? as usize, u32_at(avar, at + 4)? as usize);
            if store != 0 {
                let (store, mapped) = (avar.get(store..)?, coords.clone());
                for (axis, c) in coords.iter_mut().enumerate() {
                    let (outer, inner) = if map == 0 { (0, axis) } else { delta_place(avar.get(map..)?, axis)? };
                    *c = (*c + item_delta(store, outer, inner, &mapped)? / 16384.0).clamp(-1.0, 1.0);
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
    scalar_by(coords, peak.len(), |i| peak[i], |i| region.map(|(a, b)| (a[i], b[i])))
}

/// gvar can have dozens of tuples per glyph. Borrow their checked byte ranges
/// and decode just the axes needed before a zero scalar rules out the tuple.
fn packed_scalar(coords: &[f64], peak: &[u8], region: Option<(&[u8], &[u8])>) -> f64 {
    // All three ranges come from the same axis count in glyph_deltas.
    let read = |b: &[u8], i: usize| i16::from_be_bytes([b[2 * i], b[2 * i + 1]]) as f64 / 16384.0;
    scalar_by(coords, peak.len() / 2, |i| read(peak, i), |i| region.map(|(a, b)| (read(a, i), read(b, i))))
}

fn scalar_by(coords: &[f64], axes: usize, peak: impl Fn(usize) -> f64, region: impl Fn(usize) -> Option<(f64, f64)>) -> f64 {
    let mut s = 1.0;
    for i in 0..axes {
        let p = peak(i);
        let v = coords.get(i).copied().unwrap_or(0.0);
        if p == 0.0 {
            continue;
        }
        if v == 0.0 {
            return 0.0;
        }
        let (start, end) = region(i).unwrap_or_else(|| (p.min(0.0), p.max(0.0)));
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
    let data = gvar.get(array.checked_add(from)?..array.checked_add(to)?)?;
    let header = u16_at(data, 0)?;
    let count = (header & 0x0FFF) as usize;
    let mut serialized = u16_at(data, 2)? as usize;
    let shared_points = if header & 0x8000 != 0 { points(data, &mut serialized)? } else { None };
    let mut at = 4;
    let tuple_size = 2 * axis_count;
    let read_tuple = |at: &mut usize| {
        let end = (*at).checked_add(tuple_size)?;
        let t = data.get(*at..end)?;
        *at = end;
        Some(t)
    };
    for _ in 0..count {
        let size = u16_at(data, at)? as usize;
        let index = u16_at(data, at + 2)?;
        at += 4;
        let peak = if index & 0x8000 != 0 {
            read_tuple(&mut at)?
        } else {
            let base = shared_offset.checked_add((index & 0x0FFF) as usize * tuple_size)?;
            gvar.get(base..base.checked_add(tuple_size)?)?
        };
        let region = if index & 0x4000 != 0 { Some((read_tuple(&mut at)?, read_tuple(&mut at)?)) } else { None };
        let mut here = serialized;
        serialized += size;
        let s = packed_scalar(coords, peak, region);
        if s == 0.0 {
            continue;
        }
        let private;
        let numbers = if index & 0x2000 != 0 {
            private = points(data, &mut here)?;
            private.as_deref()
        } else {
            shared_points.as_deref()
        };
        let count = numbers.map_or(n, <[usize]>::len);
        let xs = deltas(data, &mut here, count)?;
        let ys = deltas(data, &mut here, count)?;
        let Some(numbers) = numbers else {
            // All points (including the four phantom points) are explicit.
            for ((t, x), y) in total.iter_mut().zip(xs).zip(ys) {
                t.0 += x * s;
                t.1 += y * s;
            }
            continue;
        };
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

/// GPOS with its pairs' kerning at `coords`: each first advance moved by its VariationIndex (GDEF's store), which is
/// then gone. None when nothing varies in it, or it is malformed.
fn kerning_at(gpos: &[u8], gdef: &[u8], coords: &[f64]) -> Option<Vec<u8>> {
    if u16_at(gdef, 0)? != 1 || u16_at(gdef, 2)? < 3 {
        return None;
    }
    let store = gdef.get(u32_at(gdef, 14)? as usize..).filter(|s| s.len() < gdef.len())?;
    let mut out = gpos.to_vec();
    let mut changed = false;
    // (No more records than the table has bytes: a malformed one's sets lie over each other.)
    let mut left = gpos.len();
    // The record's first value at `at`, its format `format`, its device tables' offsets from `parent`.
    let mut moved = |at: usize, format: u16, parent: usize| -> Option<()> {
        left = left.checked_sub(1)?;
        let field = |bit: u16| at + 2 * (format & (bit - 1)).count_ones() as usize;
        let (advance, device) = (field(0x4), field(0x40));
        let offset = u16_at(&out, device)? as usize;
        if offset == 0 {
            return Some(());
        }
        let table = parent + offset;
        if u16_at(gpos, table + 4)? == 0x8000 {
            let delta = item_delta(store, u16_at(gpos, table)? as usize, u16_at(gpos, table + 2)? as usize, coords)?;
            let value = (i16_at(&out, advance)? as f64 + delta).round().clamp(-32768.0, 32767.0) as i16;
            out[advance..advance + 2].copy_from_slice(&value.to_be_bytes());
            out[device..device + 2].fill(0);
            changed = true;
        }
        Some(())
    };
    let list = u16_at(gpos, 8)? as usize;
    for lookup in 0..u16_at(gpos, list)? as usize {
        let lookup = list + u16_at(gpos, list + 2 + 2 * lookup)? as usize;
        for i in 0..u16_at(gpos, lookup + 4)? as usize {
            let mut kind = u16_at(gpos, lookup)?;
            let mut at = lookup + u16_at(gpos, lookup + 6 + 2 * i)? as usize;
            if kind == 9 {
                kind = u16_at(gpos, at + 2)?;
                at += u32_at(gpos, at + 4)? as usize;
            }
            if kind != 2 {
                continue;
            }
            let (format, format2) = (u16_at(gpos, at + 4)?, u16_at(gpos, at + 6)?);
            if format & 0x44 != 0x44 {
                continue;
            }
            let size = 2 * ((format & 0xFF).count_ones() + (format2 & 0xFF).count_ones()) as usize;
            if u16_at(gpos, at)? == 1 {
                for set in 0..u16_at(gpos, at + 8)? as usize {
                    let set = at + u16_at(gpos, at + 10 + 2 * set)? as usize;
                    for pair in 0..u16_at(gpos, set)? as usize {
                        moved(set + 4 + pair * (2 + size), format, set)?;
                    }
                }
            } else {
                for pair in 0..u16_at(gpos, at + 12)? as usize * u16_at(gpos, at + 14)? as usize {
                    moved(at + 16 + pair * size, format, at)?;
                }
            }
        }
    }
    changed.then_some(out)
}

/// The (outer, inner) place of `index`'s deltas in a map of delta sets, its last entry's past them all.
fn delta_place(map: &[u8], index: usize) -> Option<(usize, usize)> {
    let (format, entry) = (*map.first()?, *map.get(1)?);
    let (count, start) = if format == 1 { (u32_at(map, 2)? as usize, 6) } else { (u16_at(map, 2)? as usize, 4) };
    let size = ((entry >> 4) & 3) as usize + 1;
    let inner_bits = (entry & 0xF) as usize + 1;
    let i = index.min(count.saturating_sub(1));
    let mut v = 0u32;
    for b in 0..size {
        v = (v << 8) | *map.get(start + i * size + b)? as u32;
    }
    Some(((v >> inner_bits) as usize, (v & ((1u32 << inner_bits) - 1)) as usize))
}

/// HVAR's advance delta for a glyph at `coords` (it rules over gvar's phantom points when the font has it).
fn hvar_advance(hvar: &[u8], glyph: usize, coords: &[f64]) -> Option<f64> {
    let store = hvar.get(u32_at(hvar, 4)? as usize..)?;
    let map = u32_at(hvar, 8)? as usize;
    let (outer, inner) = if map == 0 { (0, glyph) } else { delta_place(hvar.get(map..)?, glyph)? };
    item_delta(store, outer, inner, coords)
}

/// GSUB with the features its variations put for its own at `coords` (OpenType's FeatureVariations: the first record
/// whose conditions are all met), and those of them that every text has. None when there are none there.
fn features_at(gsub: &[u8], coords: &[f64]) -> Option<(Vec<u8>, std::collections::BTreeMap<[u8; 4], u16>)> {
    let at = if u16_at(gsub, 2)? > 0 { u32_at(gsub, 10)? as usize } else { 0 };
    if at == 0 {
        return None;
    }
    // (No more conditions than the table has bytes: a malformed one's sets lie over each other.)
    let mut left = gsub.len();
    let mut met = |set: usize| -> Option<bool> {
        if set == 0 {
            return Some(true);
        }
        let set = at + set;
        for i in 0..u16_at(gsub, set)? as usize {
            left = left.checked_sub(1)?;
            let condition = set + u32_at(gsub, set + 2 + 4 * i)? as usize;
            let on = coords.get(u16_at(gsub, condition + 2)? as usize).copied().unwrap_or(0.0);
            if u16_at(gsub, condition)? != 1 || !(f2dot14_at(gsub, condition + 4)?..=f2dot14_at(gsub, condition + 6)?).contains(&on) {
                return Some(false);
            }
        }
        Some(true)
    };
    let mut record = at + 8;
    let mut last = u32_at(gsub, at + 4)?;
    while last > 0 && !met(u32_at(gsub, record)? as usize)? {
        (record, last) = (record + 8, last - 1);
    }
    let put = at + if last > 0 { u32_at(gsub, record + 4)? as usize } else { return None };
    let list = u16_at(gsub, 6)? as usize;
    let mut out = gsub.to_vec();
    out.get_mut(10..14)?.fill(0);
    let mut always = std::collections::BTreeMap::new();
    for i in 0..u16_at(gsub, put + 4)? as usize {
        let entry = put + 6 + 6 * i;
        let index = u16_at(gsub, entry)? as usize;
        if index >= u16_at(gsub, list)? as usize {
            continue;
        }
        let (named, feature) = (list + 2 + 6 * index, put + u32_at(gsub, entry + 2)? as usize);
        let (own, lookups) = (list + u16_at(gsub, named + 4)? as usize, u16_at(gsub, feature + 2)?);
        if let Some(offset) = feature.checked_sub(list).and_then(|offset| u16::try_from(offset).ok()) {
            out[named + 4..named + 6].copy_from_slice(&offset.to_be_bytes());
        } else if lookups <= u16_at(gsub, own + 2)? {
            // (Too far for the list's offsets: written over the feature's own lookups.)
            let size = 2 + 2 * lookups as usize;
            out.get_mut(own + 2..own + 2 + size)?.copy_from_slice(gsub.get(feature + 2..feature + 2 + size)?);
        } else {
            continue;
        }
        let tag: [u8; 4] = gsub.get(named..named + 4)?.try_into().ok()?;
        if matches!(&tag, b"rvrn" | b"rlig" | b"rclt" | b"ccmp") {
            always.insert(tag, 1);
        }
    }
    Some((out, always))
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

/// Each composite glyph's box, and its side bearing with it, from its components' as they are now (`loca` of 32-bit
/// offsets, four bytes of `hmtx` a glyph). It kept its default weight's, which the rasterizer cuts a glyph to: at 900
/// the i of vuejs.org's title (a dotless i and its dot, in Inter) lost both its sides, as would every accented letter.
fn composite_boxes(glyf: &mut [u8], loca: &[u8], hmtx: &mut [u8]) {
    let glyphs = (loca.len() / 4).saturating_sub(1);
    let boxes: Vec<Option<[f64; 4]>> = (0..glyphs).map(|g| composite_box(glyf, loca, g, 0)).collect();
    for (g, found) in boxes.iter().enumerate() {
        let (Some(found), Some(at)) = (found, u32_at(loca, 4 * g).map(|at| at as usize)) else { continue };
        let sides = [found[0].floor(), found[1].floor(), found[2].ceil(), found[3].ceil()].map(|v| v.clamp(-32768.0, 32767.0) as i16);
        let (Some(before), Some(bearing)) = (i16_at(glyf, at + 2), i16_at(hmtx, 4 * g + 2)) else { continue };
        for (k, side) in sides.iter().enumerate() {
            glyf[at + 2 + 2 * k..at + 4 + 2 * k].copy_from_slice(&side.to_be_bytes());
        }
        let bearing = (bearing as i32 + sides[0] as i32 - before as i32).clamp(-32768, 32767) as i16;
        hmtx[4 * g + 2..4 * g + 4].copy_from_slice(&bearing.to_be_bytes());
    }
}

/// The box (left, bottom, right, top) of the composite glyph `glyph`, the union of its components'; None for one that is
/// no composite, or whose components are placed by their points or nest too deep (its box then stays).
fn composite_box(glyf: &[u8], loca: &[u8], glyph: usize, depth: usize) -> Option<[f64; 4]> {
    let (from, to) = (u32_at(loca, 4 * glyph)? as usize, u32_at(loca, 4 * glyph + 4)? as usize);
    let g = glyf.get(from..to).filter(|g| g.len() >= 10)?;
    if i16_at(g, 0)? >= 0 || depth > 8 {
        return None;
    }
    let mut all: Option<[f64; 4]> = None;
    let mut at = 10;
    loop {
        // (As `instance_at` writes them: the offsets in words.)
        let (flags, index) = (u16_at(g, at)?, u16_at(g, at + 2)? as usize);
        if flags & 0x02 == 0 {
            return None;
        }
        let (dx, dy) = (i16_at(g, at + 4)? as f64, i16_at(g, at + 6)? as f64);
        at += 8;
        // x' = xx x + yx y, y' = xy x + yy y.
        let [xx, xy, yx, yy] = if flags & 0x08 != 0 {
            let scale = f2dot14_at(g, at)?;
            at += 2;
            [scale, 0.0, 0.0, scale]
        } else if flags & 0x40 != 0 {
            at += 4;
            [f2dot14_at(g, at - 4)?, 0.0, 0.0, f2dot14_at(g, at - 2)?]
        } else if flags & 0x80 != 0 {
            at += 8;
            [f2dot14_at(g, at - 8)?, f2dot14_at(g, at - 6)?, f2dot14_at(g, at - 4)?, f2dot14_at(g, at - 2)?]
        } else {
            [1.0, 0.0, 0.0, 1.0]
        };
        // SCALED_COMPONENT_OFFSET: the offset is the component's own, before its scale.
        let (dx, dy) = if flags & 0x800 != 0 { (dx * xx.hypot(xy), dy * yy.hypot(yx)) } else { (dx, dy) };
        let part = (u32_at(loca, 4 * index)? as usize, u32_at(loca, 4 * index + 4)? as usize);
        // (A component without an outline, a space, has no box.)
        if part.1 >= part.0 + 10 {
            let own = match composite_box(glyf, loca, index, depth + 1) {
                Some(own) => own,
                None if i16_at(glyf, part.0)? < 0 => return None,
                None => [i16_at(glyf, part.0 + 2)?, i16_at(glyf, part.0 + 4)?, i16_at(glyf, part.0 + 6)?, i16_at(glyf, part.0 + 8)?].map(f64::from),
            };
            for (x, y) in [(own[0], own[1]), (own[0], own[3]), (own[2], own[1]), (own[2], own[3])] {
                let (x, y) = (xx * x + yx * y + dx, xy * x + yy * y + dy);
                all = Some(all.map_or([x, y, x, y], |b| [b[0].min(x), b[1].min(y), b[2].max(x), b[3].max(y)]));
            }
        }
        if flags & 0x20 == 0 {
            return all;
        }
    }
}

/// How much a synthetic bold thickens, in ems, half of it on each side of an outline: Skia's fake bold, 1/24 of the size
/// up to 9 px and 1/32 from 36 px (SkScalerContext's kStdFakeBoldInterpValues), taken at 20 px, as a file has one.
const FAKE_BOLD: f64 = 1.0 / 26.5;

/// A contour's points moved outwards by `by` (its inside is on the right of its way round, as TrueType fills it): along
/// each corner's bisector, no further than the shorter of its two sides lets it (FreeType's FT_Outline_EmboldenXY).
fn thicken(contour: &[(f64, f64)], by: f64) -> Vec<(f64, f64)> {
    let n = contour.len();
    let side = |from: (f64, f64), to: (f64, f64)| {
        let (x, y) = (to.0 - from.0, to.1 - from.1);
        let length = x.hypot(y);
        (x / length, y / length, length)
    };
    (0..n)
        .map(|i| {
            let p = contour[i];
            // (Its neighbours elsewhere: some fonts repeat a point.)
            let before = (1..n).map(|k| contour[(i + n - k) % n]).find(|&q| q != p);
            let after = (1..n).map(|k| contour[(i + k) % n]).find(|&q| q != p);
            let (Some(before), Some(after)) = (before, after) else { return p };
            let (a, b) = (side(before, p), side(p, after));
            let along = a.0 * b.0 + a.1 * b.1;
            if along <= -0.9375 {
                return p;
            }
            let turn = b.1 * a.0 - b.0 * a.1;
            let shortest = a.2.min(b.2);
            let scale = if by * turn <= shortest * (1.0 + along) { by / (1.0 + along) } else { shortest / turn };
            (p.0 - (a.1 + b.1) * scale, p.1 + (a.0 + b.0) * scale)
        })
        .collect()
}

/// How far a synthetic italic leans: Skia's skew, a quarter of the height (14 degrees).
const FAKE_ITALIC: f64 = 0.25;

/// The font `sfnt` thickened and leaning, as a browser draws the bold and the italic of a family that has neither (CSS
/// Fonts 4 §2.8, its advances as they are); None for one without TrueType outlines, or that does not read.
pub fn synthesized(sfnt: &[u8], bold: bool, italic: bool) -> Option<Vec<u8>> {
    let t = tables(sfnt)?;
    let (glyf, loca, head, hhea, hmtx, maxp) =
        (table(&t, b"glyf")?, table(&t, b"loca")?, table(&t, b"head")?, table(&t, b"hhea")?, table(&t, b"hmtx")?, table(&t, b"maxp")?);
    let by = if bold { f64::from(u16_at(head, 18)?) * FAKE_BOLD / 2.0 } else { 0.0 };
    let lean = if italic { FAKE_ITALIC } else { 0.0 };
    let glyphs = u16_at(maxp, 4)? as usize;
    let long_loca = i16_at(head, 50)? != 0;
    let loca_at = |i: usize| -> Option<usize> { if long_loca { Some(u32_at(loca, 4 * i)? as usize) } else { Some(u16_at(loca, 2 * i)? as usize * 2) } };
    let metrics = (u16_at(hhea, 34)? as usize).max(1);
    let (mut new_glyf, mut new_loca, mut new_hmtx) = (Vec::with_capacity(glyf.len()), Vec::with_capacity(4 * (glyphs + 1)), Vec::with_capacity(4 * glyphs));
    for gi in 0..glyphs {
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
        let (from, to) = (loca_at(gi)?, loca_at(gi + 1)?);
        let g = if to > from { glyf.get(from..to)? } else { &[][..] };
        let at = new_glyf.len();
        if g.len() < 10 {
        } else if let contours @ 0.. = i16_at(g, 0)? {
            let (ends, on, points) = read_simple(g, contours as usize)?;
            let outlines = || ends.iter().scan(0, |from, &end| Some(std::mem::replace(from, end + 1)..end + 1));
            // (Some fonts draw their outlines the other way round: the glyph's own area says so.)
            let mut area = 0.0;
            for outline in outlines() {
                let contour = points.get(outline)?;
                area += (0..contour.len()).map(|i| (contour[i], contour[(i + 1) % contour.len()])).map(|(p, q)| p.0 * q.1 - q.0 * p.1).sum::<f64>();
            }
            let by = if area > 0.0 { -by } else { by };
            let moved: Vec<(i32, i32)> = outlines()
                .flat_map(|outline| if bold { thicken(&points[outline], by) } else { points[outline].to_vec() })
                .map(|p| ((p.0 + lean * p.1).round() as i32, p.1.round() as i32))
                .collect();
            write_simple(&mut new_glyf, &ends, &on, &moved);
        } else {
            // A composite: its components are drawn so in their own glyphs, and stand where the slant takes them.
            new_glyf.extend_from_slice(g);
            let side = |i: usize| i16_at(g, i).map(f64::from);
            let (low, high) = ((side(2)? - by, side(4)? - by), (side(6)? + by, side(8)? + by));
            for (i, v) in [low.0 + lean * low.1, low.1, high.0 + lean * high.1, high.1].into_iter().enumerate() {
                new_glyf[at + 2 + 2 * i..][..2].copy_from_slice(&(v.round() as i16).to_be_bytes());
            }
            if italic {
                let mut parts = Vec::new();
                let mut rest = 10;
                loop {
                    let flags = u16_at(g, rest)?;
                    let (words, scale) = (flags & 0x01 != 0, if flags & 0x08 != 0 { 2 } else if flags & 0x40 != 0 { 4 } else if flags & 0x80 != 0 { 8 } else { 0 });
                    let end = rest + if words { 8 } else { 6 };
                    // (Offsets, in words so that a slanted one fits; matched points are kept.)
                    if flags & 0x02 != 0 {
                        let (x, y) = if words { (i16_at(g, rest + 4)?, i16_at(g, rest + 6)?) } else { (*g.get(rest + 4)? as i8 as i16, *g.get(rest + 5)? as i8 as i16) };
                        parts.extend_from_slice(&(flags | 0x01).to_be_bytes());
                        parts.extend_from_slice(g.get(rest + 2..rest + 4)?);
                        parts.extend_from_slice(&((f64::from(x) + lean * f64::from(y)).round() as i16).to_be_bytes());
                        parts.extend_from_slice(&y.to_be_bytes());
                    } else {
                        parts.extend_from_slice(g.get(rest..end)?);
                    }
                    parts.extend_from_slice(g.get(end..end + scale)?);
                    rest = end + scale;
                    if flags & 0x20 == 0 {
                        break;
                    }
                }
                // (Its instructions, if any, follow as they were.)
                new_glyf.truncate(at + 10);
                new_glyf.extend_from_slice(&parts);
                new_glyf.extend_from_slice(g.get(rest..)?);
            }
        }
        // The outline stays where it was from its origin: its side bearing follows its new left edge.
        let mut bearing = f64::from(if gi < metrics { i16_at(hmtx, 4 * gi + 2) } else { i16_at(hmtx, 4 * metrics + 2 * (gi - metrics)) }.unwrap_or(0));
        if let (Some(old), Some(new)) = (i16_at(g, 2), i16_at(&new_glyf, at + 2)) {
            bearing += f64::from(new) - f64::from(old);
        }
        new_hmtx.extend_from_slice(&u16_at(hmtx, 4 * gi.min(metrics - 1))?.to_be_bytes());
        new_hmtx.extend_from_slice(&(bearing as i16).to_be_bytes());
        while new_glyf.len() % 4 != 0 {
            new_glyf.push(0);
        }
    }
    new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
    let mut new_head = head.to_vec();
    new_head[8..12].copy_from_slice(&[0; 4]);
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut new_hhea = hhea.to_vec();
    new_hhea[34..36].copy_from_slice(&(glyphs as u16).to_be_bytes());
    use std::borrow::Cow;
    let made = t.iter().filter_map(|&(tag, data)| {
        let table = match &tag {
            b"fvar" | b"gvar" | b"avar" | b"HVAR" | b"MVAR" | b"STAT" | b"cvar" | b"hdmx" | b"LTSH" | b"VDMX" => return None,
            b"glyf" => Cow::Borrowed(new_glyf.as_slice()),
            b"loca" => Cow::Borrowed(new_loca.as_slice()),
            b"hmtx" => Cow::Borrowed(new_hmtx.as_slice()),
            b"head" => Cow::Borrowed(new_head.as_slice()),
            b"hhea" => Cow::Borrowed(new_hhea.as_slice()),
            _ => Cow::Borrowed(data),
        };
        Some((tag, table))
    });
    write_sfnt(made.collect())
}

/// The face a browser makes of a site's `face` for a text whose family has no bold or no italic of its own
/// (`synthesized`), its unicode-range subsets' too, each made once and written to the font cache. None for a face it
/// makes none of (the platform's, a font without TrueType outlines).
pub fn synthetic_face(family: &str, face: &str, bold: bool, italic: bool) -> Option<String> {
    type Made = std::collections::HashMap<(String, bool, bool), Option<String>>;
    static MADE: std::sync::OnceLock<std::sync::Mutex<Made>> = std::sync::OnceLock::new();
    let mark = match (bold, italic) {
        (true, true) => "bold italic",
        (true, false) => "bold",
        (false, true) => "italic",
        (false, false) => return None,
    };
    // By its file: another page's face may bear its name.
    let file_of = move |face: &str| -> Option<String> {
        let file = crate::site::site_face_file(face)?;
        let mut made = MADE.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
        if let Some(known) = made.get(&(file.clone(), bold, italic)) {
            return known.clone();
        }
        let make = || {
            let sfnt = std::fs::read(&file).ok()?;
            let path = instance_path(&file, crate::woff::fnv1a(&sfnt), &format!("made-{}", mark.replace(' ', "-")))?;
            if cached(&path) { Some(path) } else { write_made(path, &synthesized(&sfnt, bold, italic)?) }
        };
        let path = make();
        made.insert((file.clone(), bold, italic), path.clone());
        path
    };
    let register = |face: &str| -> Option<String> {
        let file = file_of(face)?;
        let name = format!("{face} +{mark}");
        if crate::site::site_face_file(&name).as_deref() != Some(file.as_str()) {
            crate::site::register_site_face(&name, &file);
            crate::site::register_site_family(&name, family);
            made_from(&name, face);
        }
        Some(name)
    };
    let name = register(face)?;
    register_subsets(face, &name, &format!(" +{mark}"), family, move |face| file_of(face).or_else(|| crate::site::site_face_file(face)));
    Some(name)
}

/// The unicode-range subsets of the site's `face`, for the face `name` made of it: each its own font changed as that
/// one's was (`file`, given the subset's face), once a character of its range is drawn.
fn register_subsets(face: &str, name: &str, mark: &str, family: &str, file: impl Fn(&str) -> Option<String> + Clone + Send + Sync + 'static) {
    let Some(segments) = crate::site::face_segments(face) else { return };
    let made = segments.iter().map(|s| {
        if s.face == face {
            return (name.to_string(), s.ranges.clone());
        }
        let subset = format!("{}{mark}", s.face);
        let (from, file) = (s.face.clone(), file.clone());
        crate::site::register_site_face_later(&subset, false, move || file(&from));
        crate::site::register_site_family(&subset, family);
        made_from(&subset, &s.face);
        (subset, s.ranges.clone())
    });
    let made = made.collect();
    crate::site::register_face_segments(name, made);
}

/// A site's `face`, one of the nine weights its family has of a variable font (`add_site_faces`), at another weight of
/// that font: `font-weight: 450` in a file declared for 100 to 900, made when a text asks for it, its unicode-range
/// subsets' too. None when it is at that weight already, or is not of a variable font. Before, a weight between two
/// hundreds was drawn at one of them: nextjs.org's title, at 450, was in 500 and 1 % too wide.
pub fn face_at_weight(family: &str, face: &str, weight: i32) -> Option<String> {
    let origin = |file: &str| origins().lock().unwrap_or_else(|e| e.into_inner()).get(file).cloned();
    let at = |o: &(String, f64)| (o.1 - f64::from(weight)).abs() < 0.5;
    let register = |face: &str| -> Option<String> {
        let now = origin(&crate::site::site_face_file(face)?)?;
        if at(&now) {
            return None;
        }
        let name = format!("{face} ={weight}");
        // (By its file: another page's face may bear its name.)
        let made = crate::site::site_face_file(&name).and_then(|file| origin(&file));
        if !made.is_some_and(|made| made.0 == now.0 && at(&made)) {
            crate::site::register_site_face(&name, &instance_file(&now.0, weight)?);
            crate::site::register_site_family(&name, family);
        }
        made_from(&name, face);
        Some(name)
    };
    let name = register(face)?;
    register_subsets(face, &name, &format!(" ={weight}"), family, move |face| {
        let file = crate::site::site_face_file(face)?;
        let now = origins().lock().unwrap_or_else(|e| e.into_inner()).get(&file).cloned();
        now.and_then(|now| instance_file(&now.0, weight)).or(Some(file))
    });
    Some(name)
}

/// A simple glyph written: its ends, which points are on the curve, its points as words, no instructions.
fn write_simple(out: &mut Vec<u8>, ends: &[usize], on: &[bool], points: &[(i32, i32)]) {
    let (mut low, mut high) = (points.first().copied().unwrap_or_default(), points.first().copied().unwrap_or_default());
    for p in points {
        (low, high) = ((low.0.min(p.0), low.1.min(p.1)), (high.0.max(p.0), high.1.max(p.1)));
    }
    for v in [ends.len() as i32, low.0, low.1, high.0, high.1] {
        out.extend_from_slice(&(v as i16).to_be_bytes());
    }
    for e in ends {
        out.extend_from_slice(&(*e as u16).to_be_bytes());
    }
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend(on.iter().map(|&o| o as u8));
    for axis in [|p: &(i32, i32)| p.0, |p: &(i32, i32)| p.1] {
        let mut last = 0;
        for p in points {
            out.extend_from_slice(&((axis(p) - last) as i16).to_be_bytes());
            last = axis(p);
        }
    }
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
            let x0 = moved.iter().map(|p| p.0).min().unwrap_or(0);
            new_adv = (adv + d[n + 1].0 - d[n].0).round();
            new_side = x0 as f64 - (pp1 + d[n].0).round();
            write_simple(&mut new_glyf, &ends, &on, &moved);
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
    composite_boxes(&mut new_glyf, &new_loca, &mut new_hmtx);
    let mut new_head = head.to_vec();
    new_head[8..12].copy_from_slice(&[0; 4]);
    new_head[50..52].copy_from_slice(&1u16.to_be_bytes());
    let mut new_hhea = hhea.to_vec();
    new_hhea[10..12].copy_from_slice(&widest.to_be_bytes());
    new_hhea[34..36].copy_from_slice(&(glyphs as u16).to_be_bytes());
    let new_gpos = table(&t, b"GPOS").zip(table(&t, b"GDEF")).and_then(|(gpos, gdef)| kerning_at(gpos, gdef, &coords));
    // The glyphs it draws its letters with at this place of its axes (`rvrn`: a bold dollar whose bar is cut) are in its cmap.
    let new_gsub = table(&t, b"GSUB").and_then(|gsub| features_at(gsub, &coords));
    let new_cmap = new_gsub.as_ref().zip(table(&t, b"cmap")).and_then(|((gsub, always), cmap)| featured_cmap(gsub, cmap, always));
    use std::borrow::Cow;
    let mut out_tables: Vec<([u8; 4], Cow<'_, [u8]>)> = Vec::new();
    for (tag, data) in &t {
        let replaced = match tag {
            b"GPOS" if new_gpos.is_some() => Cow::Borrowed(new_gpos.as_deref().unwrap_or(data)),
            b"GSUB" if new_gsub.is_some() => Cow::Borrowed(new_gsub.as_ref().map_or(*data, |new| new.0.as_slice())),
            b"cmap" if new_cmap.is_some() => Cow::Borrowed(new_cmap.as_deref().unwrap_or(data)),
            b"fvar" | b"gvar" | b"avar" | b"HVAR" | b"MVAR" | b"STAT" | b"cvar" | b"hdmx" | b"LTSH" | b"VDMX" => continue,
            b"glyf" => Cow::Borrowed(new_glyf.as_slice()),
            b"loca" => Cow::Borrowed(new_loca.as_slice()),
            b"hmtx" => Cow::Borrowed(new_hmtx.as_slice()),
            b"head" => Cow::Borrowed(new_head.as_slice()),
            b"hhea" => Cow::Borrowed(new_hhea.as_slice()),
            b"OS/2" if data.len() >= 6 => {
                let mut os2 = data.to_vec();
                if let Some(&(_, weight)) = values.iter().rev().find(|(t, _)| t == b"wght") {
                    os2[4..6].copy_from_slice(&(weight.round().clamp(1.0, 1000.0) as u16).to_be_bytes());
                }
                Cow::Owned(os2)
            }
            _ => Cow::Borrowed(*data),
        };
        out_tables.push((*tag, replaced));
    }
    write_sfnt(out_tables)
}

fn checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, c| {
        let mut word = [0u8; 4];
        word[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

fn write_sfnt(mut tables: Vec<([u8; 4], std::borrow::Cow<'_, [u8]>)>) -> Option<Vec<u8>> {
    tables.sort_by_key(|t| t.0);
    let count = tables.len();
    if count == 0 || count > u16::MAX as usize / 16 {
        return None;
    }
    let power = (count as u32).ilog2();
    let range = 16u16 << power;
    let header = 12 + 16 * count;
    let mut len = header;
    for (_, data) in &tables {
        len = len.checked_add(data.len().checked_add(3)? & !3)?;
    }
    u32::try_from(len).ok()?;
    let mut out = Vec::new();
    out.try_reserve_exact(len).ok()?;
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&(count as u16).to_be_bytes());
    out.extend_from_slice(&range.to_be_bytes());
    out.extend_from_slice(&(power as u16).to_be_bytes());
    out.extend_from_slice(&((count as u16) * 16 - range).to_be_bytes());
    let mut offset = header;
    let mut sum = 0u32;
    for (tag, data) in &tables {
        let value = checksum(data);
        sum = sum.wrapping_add(value);
        out.extend_from_slice(tag);
        out.extend_from_slice(&value.to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += (data.len() + 3) & !3;
    }
    // Both the directory and every table are word-aligned, so their sums
    // already give the whole font's checksum without another pass over it.
    let total = checksum(&out).wrapping_add(sum);
    for (_, data) in &tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    if let Some(head) = tables.iter().position(|t| &t.0 == b"head") {
        let at = u32_at(&out, 12 + 16 * head + 8).unwrap_or(0) as usize + 8;
        if at + 4 <= out.len() {
            out[at..at + 4].copy_from_slice(&0xB1B0_AFBAu32.wrapping_sub(total).to_be_bytes());
        }
    }
    Some(out)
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
    let path = written(file, &sfnt, &format!("wght{weight}"), &[(*b"wght", weight as f64)])?;
    origins().lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone(), (file.to_string(), weight as f64));
    Some(path)
}

/// The instance of `sfnt`, the font of `file`, at `values` in the font cache, named by the font's bytes and `suffix`:
/// written once.
fn written(file: &str, sfnt: &[u8], suffix: &str, values: &[([u8; 4], f64)]) -> Option<String> {
    let path = instance_path(file, crate::woff::fnv1a(sfnt), suffix)?;
    if cached(&path) {
        return Some(path);
    }
    write_instance(sfnt, path, values)
}

/// Where what is made of the font of `file` is (`keep::instance_place`), by its bytes' hash.
fn instance_path(file: &str, hash: u64, suffix: &str) -> Option<String> {
    // The axis tags come from the font and CSS. Keep them inside one filename.
    if suffix.contains(['/', '\\', ':', '\0']) {
        return None;
    }
    let crate::keep::Place { folder, site } = crate::keep::instance_place(file)?;
    // (The 4: one more each time instances are made differently, for those already written to be made again.)
    let name = format!("{site}{hash:016x}-4-{suffix}.ttf");
    let path = if cfg!(windows) { crate::site::combine(&folder, &name) } else { std::path::Path::new(&folder).join(&name).to_string_lossy().into_owned() };
    Some(path)
}

fn cached(path: &str) -> bool {
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.len() > 0)
}

fn write_instance(sfnt: &[u8], path: String, values: &[([u8; 4], f64)]) -> Option<String> {
    write_made(path, &instance_at(sfnt, values)?)
}

/// The font of `file` with the measures an @font-face rule gives it (`FaceMetrics`), written once in the font cache: the
/// units of its em make it larger or smaller, its lines' measures are in its tables. None when there is nothing to change,
/// or it is not a font of one face.
pub fn with_metrics(file: &str, metrics: crate::cascade::FaceMetrics) -> Option<String> {
    if metrics == crate::cascade::FaceMetrics::NORMAL {
        return None;
    }
    let sfnt = std::fs::read(file).ok()?;
    let part = |p: Option<f64>| p.map_or("n".to_string(), |p| format!("{:.0}", p * 1e4));
    let suffix = format!("fitted2-{:.0}-{}-{}-{}", metrics.size * 1e4, part(metrics.ascent), part(metrics.descent), part(metrics.gap));
    let path = instance_path(file, crate::woff::fnv1a(&sfnt), &suffix)?;
    if cached(&path) { Some(path) } else { write_made(path, &fitted(&sfnt, metrics)?) }
}

/// `with_metrics`' font. An override is a part of the font size, which `size-adjust` scales too (Blink,
/// `SimpleFontData::PlatformInit`: the size is adjusted first): in the file's units, which are then another part of the em.
/// The head says that em in whole units, which is up to a 2000th too large or too small, and a table of our own to a
/// fraction, which texts are measured with (`lilyframe_truetype::EM`).
fn fitted(sfnt: &[u8], metrics: crate::cascade::FaceMetrics) -> Option<Vec<u8>> {
    let all = tables(sfnt)?;
    let mut head = table(&all, b"head")?.to_vec();
    let mut hhea = table(&all, b"hhea")?.to_vec();
    let mut os2 = table(&all, b"OS/2").map(<[u8]>::to_vec);
    let units = lilyframe_truetype::exact_em(table(&all, lilyframe_truetype::EM), u16_at(&head, 18)? as u16);
    let exact = units / metrics.size;
    let scaled = exact.round();
    if !(16.0..=16384.0).contains(&scaled) {
        return None;
    }
    head.get_mut(18..20)?.copy_from_slice(&(scaled as u16).to_be_bytes());
    if metrics.ascent.is_some() || metrics.descent.is_some() || metrics.gap.is_some() {
        let word = |t: &[u8], at: usize| u16_at(t, at).map(|v| f64::from(v as i16));
        // (The lines the font has by itself, where one is not said: the table's whose use the font asks for.)
        let typo = os2.clone().filter(|t| t.len() >= 78 && u16_at(t, 62).is_some_and(|f| f & 0x80 != 0));
        let own = match typo.as_deref() {
            Some(t) => [word(t, 68)?, word(t, 70)?, word(t, 72)?],
            None => [word(&hhea, 4)?, word(&hhea, 6)?, word(&hhea, 8)?],
        };
        let lines = [
            metrics.ascent.map_or(own[0], |a| a * units),
            metrics.descent.map_or(own[1], |d| -d * units),
            metrics.gap.map_or(own[2], |g| g * units),
        ]
        .map(|v| v.round().clamp(-32768.0, 32767.0) as i16);
        for (at, value) in [4, 6, 8].into_iter().zip(lines) {
            hhea.get_mut(at..at + 2)?.copy_from_slice(&value.to_be_bytes());
        }
        if let Some(os2) = os2.as_mut().filter(|t| t.len() >= 78) {
            // (Else they are not its lines': only how its em is parted, which an override leaves as it is, as in Blink.)
            if typo.is_some() {
                for (at, value) in [68, 70, 72].into_iter().zip(lines) {
                    os2[at..at + 2].copy_from_slice(&value.to_be_bytes());
                }
            }
            os2[74..76].copy_from_slice(&(lines[0].max(0) as u16).to_be_bytes());
            os2[76..78].copy_from_slice(&(lines[1].unsigned_abs()).to_be_bytes());
        }
    }
    let em = ((exact * 65536.0).round() as u32).to_be_bytes();
    let kept = all.iter().filter(|(tag, _)| !matches!(tag, b"hdmx" | b"VDMX" | b"LTSH") && tag != lilyframe_truetype::EM);
    let made = kept.map(|(tag, data)| {
        let data = match tag {
            b"head" => std::borrow::Cow::Borrowed(&head[..]),
            b"hhea" => std::borrow::Cow::Borrowed(&hhea[..]),
            b"OS/2" => std::borrow::Cow::Borrowed(os2.as_deref().unwrap_or(data)),
            _ => std::borrow::Cow::Borrowed(*data),
        };
        (*tag, data)
    });
    let made = made.chain([(*lilyframe_truetype::EM, std::borrow::Cow::Borrowed(&em[..]))]);
    let mut out = write_sfnt(made.collect())?;
    // (A font of CFF outlines keeps its kind.)
    out[..4].copy_from_slice(sfnt.get(..4)?);
    Some(out)
}

/// A made font's bytes written at `path` in the font cache, whole or not at all.
fn write_made(path: String, made: &[u8]) -> Option<String> {
    std::fs::create_dir_all(std::path::Path::new(&path).parent()?).ok()?;
    let temporary = format!("{path}.{}.tmp", std::process::id());
    std::fs::write(&temporary, made).ok()?;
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
    variable_info(&variable).is_some_and(|info| info.axis(b"opsz").is_some())
}

/// Enough to look up all sizes of a variable face without reading and hashing
/// the same multi-megabyte sfnt on every zoom step. No font bytes are retained.
struct VariableInfo {
    hash: u64,
    axes: Vec<([u8; 4], f64, f64, f64)>,
    /// Its `trak` table's normal track: sizes and what is added to each advance there, in ems (empty without one).
    tracking: Vec<(f64, f64)>,
}

impl VariableInfo {
    fn axis(&self, tag: &[u8; 4]) -> Option<(f64, f64, f64)> {
        self.axes.iter().find(|a| &a.0 == tag).map(|a| (a.1, a.2, a.3))
    }
}

/// Index the platform font and its axes on the page worker. Do not select
/// a weight or register a site face until CSS asks for it. The shared cache
/// retains the descriptor, never the font bytes.
#[cfg(target_os = "macos")]
pub fn prepare_ui_font() {
    if let Some(path) = crate::site::platform_faces().get("system-ui") {
        let _ = variable_info(path);
    }
}

/// What is known of the variable font at `path`, read again once the file changes. The bytes are not given: who makes an
/// instance of them reads them then, and names it by those (`written`), so that a replaced file never takes another's name.
fn variable_info(path: &str) -> Option<std::sync::Arc<VariableInfo>> {
    type Seen = std::collections::HashMap<String, (u64, std::time::SystemTime, Option<std::sync::Arc<VariableInfo>>)>;
    static INFO: std::sync::OnceLock<std::sync::Mutex<Seen>> = std::sync::OnceLock::new();
    let seen = INFO.get_or_init(Default::default);
    let meta = std::fs::metadata(path).ok()?;
    let stamp = meta.modified().ok();
    if let Some((len, time, found)) = seen.lock().unwrap_or_else(|e| e.into_inner()).get(path)
        && *len == meta.len() && Some(*time) == stamp
    {
        return found.clone();
    }
    let info = read_tables(std::fs::File::open(path).ok()?, &[*b"fvar", *b"trak", *b"head"], b"gvar").and_then(|(hash, t)| {
        let t: Vec<_> = t.iter().map(|(tag, data)| (*tag, data.as_slice())).collect();
        let axes = axes(table(&t, b"fvar")?)?;
        let tracking = table(&t, b"trak").and_then(|trak| normal_track(trak, u16_at(table(&t, b"head")?, 18)?)).unwrap_or_default();
        Some(std::sync::Arc::new(VariableInfo { hash, axes, tracking }))
    });
    if let Some(time) = stamp {
        let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());
        if seen.len() >= 64 { seen.clear(); }
        seen.insert(path.to_owned(), (meta.len(), time, info.clone()));
    }
    info
}

/// The platform's face `face` at `weight` when its file is variable in weight and is the family's only one for it
/// (macOS's San Francisco: SFNS.ttf holds every weight, and only `system-ui` is registered): the font instanced there,
/// registered as a face of its own ("system-ui 600"). None for any other face, or when `face` is at that weight
/// already. Before, `font-weight: 600` in the system font was drawn, and measured, at 400: GitHub's titles.
#[cfg(target_os = "macos")]
pub fn platform_weight(face: &str, weight: i32) -> Option<String> {
    let file = crate::site::platform_faces().get(face)?.clone();
    if !matches!(file.rsplit('/').next(), Some("SFNS.ttf" | "SFNSItalic.ttf")) {
        return None;
    }
    let info = variable_info(&file)?;
    let (min, default, max) = info.axis(b"wght")?;
    let at = f64::from(weight).clamp(min, max);
    if (at - default).abs() < 0.5 {
        return None;
    }
    let name = format!("{face} {weight}");
    if derived().lock().unwrap_or_else(|e| e.into_inner()).contains_key(&name) {
        return Some(name);
    }
    let suffix = format!("wght{at}");
    let path = instance_path(&file, info.hash, &suffix)?;
    let path = if cached(&path) { path } else { written(&file, &std::fs::read(&file).ok()?, &suffix, &[(*b"wght", at)])? };
    // (`optical_face` sets the optical size of the variable font again, at this weight.)
    origins().lock().unwrap_or_else(|e| e.into_inner()).insert(path.clone(), (file, at));
    crate::site::register_site_face(&name, &path);
    made_by(&name, face, Step::Weight(weight));
    Some(name)
}

#[cfg(not(target_os = "macos"))]
pub fn platform_weight(_: &str, _: i32) -> Option<String> {
    None
}

/// A `trak` table's horizontal normal track (value 0): (size, ems) by size.
fn normal_track(trak: &[u8], units_per_em: u16) -> Option<Vec<(f64, f64)>> {
    let at = u16_at(trak, 6)? as usize;
    if at == 0 || units_per_em == 0 {
        return None;
    }
    let (tracks, count, sizes) = (u16_at(trak, at)? as usize, u16_at(trak, at + 2)? as usize, u32_at(trak, at + 4)? as usize);
    let entry = (0..tracks).map(|i| at + 8 + 8 * i).find(|&e| fixed_at(trak, e) == Some(0.0))?;
    let values = u16_at(trak, entry + 6)? as usize;
    (0..count)
        .map(|i| Some((fixed_at(trak, sizes + 4 * i)?, f64::from(u16_at(trak, values + 2 * i)? as i16) / f64::from(units_per_em))))
        .collect()
}

/// What CoreText adds to each advance of `face` at `size` px, in px: the font's own tracking (its `trak` table), which
/// a browser on macOS draws the system font with (San Francisco at 16 px: -0.31 px a letter; without it, its lines were
/// 3 % too wide). 0 for a face without one.
pub fn tracking(face: &str, size: f64) -> f64 {
    if !cfg!(target_os = "macos") || !(size > 0.0) {
        return 0.0;
    }
    type Tracks = std::collections::HashMap<String, Option<std::sync::Arc<VariableInfo>>>;
    static TRACKS: std::sync::OnceLock<std::sync::Mutex<Tracks>> = std::sync::OnceLock::new();
    let mut tracks = TRACKS.get_or_init(Default::default).lock().unwrap_or_else(|e| e.into_inner());
    // (By the platform's face, which stays its file's for the process: a site's own fonts have no `trak` to speak of.)
    let base = base_face(face);
    let info = match tracks.get(&base) {
        Some(info) => info.clone(),
        None => {
            let info = crate::site::platform_faces().get(&base).and_then(|file| variable_info(file)).filter(|i| !i.tracking.is_empty());
            tracks.insert(base, info.clone());
            info
        }
    };
    let Some(info) = info else { return 0.0 };
    tracked(&info.tracking, size)
}

/// `tracking` of a face that stands in for another font (`fallback::stand_in_track`): that font's; 0 for any other face.
pub fn stand_in_tracking(face: &str, size: f64) -> f64 {
    crate::fallback::stand_in_track(face).map_or(0.0, |track| tracked(track, size))
}

/// What a track (ems at each size, by size) adds to an advance at `size` px.
fn tracked(track: &[(f64, f64)], size: f64) -> f64 {
    let after = track.partition_point(|t| t.0 < size);
    let ems = match (after.checked_sub(1).map(|i| track[i]), track.get(after)) {
        (Some(a), Some(&b)) => a.1 + (b.1 - a.1) * (size - a.0) / (b.0 - a.0),
        (Some(only), None) | (None, Some(&only)) => only.1,
        (None, None) => 0.0,
    };
    ems * size
}

/// The faces made here, each the face it was made of, and what was done to that one where it may be done again on another
/// machine (`told_face`: the platform's; None for one made of a page's own font).
type Derived = std::collections::HashMap<String, (String, Option<Step>)>;
fn derived() -> &'static std::sync::Mutex<Derived> {
    static DERIVED: std::sync::OnceLock<std::sync::Mutex<Derived>> = std::sync::OnceLock::new();
    DERIVED.get_or_init(Default::default)
}

/// `name` is made of `face`.
pub(crate) fn made_from(name: &str, face: &str) {
    derived().lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string(), (face.to_string(), None));
}

/// `name` is what `step` makes of `face`.
fn made_by(name: &str, face: &str, step: Step) {
    derived().lock().unwrap_or_else(|e| e.into_inner()).insert(name.to_string(), (face.to_string(), Some(step)));
}

/// The face `face` was made of, and what was done to it, in order; None where one of them cannot be done again.
pub(crate) fn made_of(face: &str) -> Option<(String, Vec<Step>)> {
    let derived = derived().lock().unwrap_or_else(|e| e.into_inner());
    let (mut at, mut steps) = (face, Vec::new());
    while let Some((base, step)) = derived.get(at) {
        steps.push(step.clone()?);
        at = base;
    }
    steps.reverse();
    Some((at.to_string(), steps))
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
    featured_cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    optical_cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
    derived().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

/// The face `face` stands for when it is one `optical_face` or `platform_weight` made (one of the other's too); else
/// `face`.
pub fn base_face(face: &str) -> String {
    let derived = derived().lock().unwrap_or_else(|e| e.into_inner());
    let mut at = face;
    while let Some((base, _)) = derived.get(at) {
        at = base;
    }
    at.to_string()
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

/// `font-variant-alternates` as the features it asks for, written as `font-feature-settings` is (CSS Fonts 4 §6.8): the
/// names it calls are the family's own (`values`, by kind and name).
pub fn alternate_settings(value: &str, values: impl Fn(&str, &str) -> Option<Vec<u16>>) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut rest = value.trim();
    while !rest.is_empty() {
        let end = rest.find(|c: char| c == '(' || c.is_whitespace()).unwrap_or(rest.len());
        let kind = rest[..end].to_ascii_lowercase();
        if kind == "historical-forms" {
            out.push("\"hist\" 1".into());
        }
        let mut after = end;
        if rest[end..].starts_with('(') {
            let close = rest[end..].find(')').map_or(rest.len(), |c| end + c);
            for name in rest[end + 1..close].split(',') {
                let Some(v) = values(&kind, &name.trim().to_ascii_lowercase()) else { continue };
                match kind.as_str() {
                    "styleset" => out.extend(v.iter().filter(|n| (1..=20).contains(*n)).map(|n| format!("\"ss{n:02}\" 1"))),
                    "character-variant" if (1..=99).contains(&v[0]) => out.push(format!("\"cv{:02}\" {}", v[0], v.get(1).copied().unwrap_or(1))),
                    "stylistic" => out.push(format!("\"salt\" {}", v[0])),
                    "swash" => out.push(format!("\"swsh\" {0}, \"cswh\" {0}", v[0])),
                    "ornaments" => out.push(format!("\"ornm\" {}", v[0])),
                    "annotation" => out.push(format!("\"nalt\" {}", v[0])),
                    _ => {}
                }
            }
            after = (close + 1).min(rest.len());
        }
        rest = rest[after..].trim_start();
    }
    out.join(", ")
}

/// The OpenType features a text asks for: `font-variant-numeric`'s words, then `font-feature-settings`' tags, which win
/// (CSS Fonts 4 §7.2). By tag, each with its value, 0 for off; empty for a value that does not read.
pub fn font_features(numeric: &str, settings: &str) -> std::collections::BTreeMap<[u8; 4], u16> {
    let mut out = std::collections::BTreeMap::new();
    for word in numeric.split_ascii_whitespace() {
        let tag = match word.to_ascii_lowercase().as_str() {
            "lining-nums" => b"lnum",
            "oldstyle-nums" => b"onum",
            "proportional-nums" => b"pnum",
            "tabular-nums" => b"tnum",
            "slashed-zero" => b"zero",
            _ => continue,
        };
        out.insert(*tag, 1);
    }
    for part in settings.split(',') {
        let part = part.trim();
        let Some(quote) = part.chars().next().filter(|q| matches!(q, '"' | '\'')) else { continue };
        let Some(end) = part[1..].find(quote).map(|e| e + 1) else { continue };
        let Ok(tag): Result<[u8; 4], _> = part[1..end].as_bytes().try_into() else { continue };
        let value = match part[end + 1..].trim().to_ascii_lowercase().as_str() {
            "" | "on" => 1,
            "off" => 0,
            v => match v.parse::<u16>() {
                Ok(v) => v,
                Err(_) => continue,
            },
        };
        out.insert(tag, value);
    }
    out
}

/// `font-variant-numeric`'s features as `font-feature-settings` writes them.
pub fn numeric_settings(numeric: &str) -> String {
    let tags: Vec<String> = font_features(numeric, "").into_iter().map(|(tag, on)| format!("\"{}\" {on}", String::from_utf8_lossy(&tag))).collect();
    tags.join(", ")
}

/// The glyphs a font's GSUB puts for others one for one under `features` (single and alternate substitutions, in its
/// default script's lookups, in their order): what a change of the letters' own shapes is made of (`cv11`, `ss01`,
/// `tnum`, `zero`). Ligatures and substitutions that depend on what is beside are not.
fn substitutions(gsub: &[u8], features: &std::collections::BTreeMap<[u8; 4], u16>) -> Option<Vec<(u16, Vec<usize>)>> {
    let scripts = u16_at(gsub, 4)? as usize;
    let list = u16_at(gsub, 6)? as usize;
    // Latin's default language, else the default script's, else the first's.
    let mut chosen = None;
    for i in 0..u16_at(gsub, scripts)? as usize {
        let at = scripts + 2 + 6 * i;
        let tag = gsub.get(at..at + 4)?;
        let rank = match tag {
            b"latn" => 2,
            b"DFLT" => 1,
            _ => 0,
        };
        let offset = scripts + u16_at(gsub, at + 4)? as usize;
        if chosen.is_none_or(|(best, _)| rank > best) {
            chosen = Some((rank, offset));
        }
    }
    let script = chosen?.1;
    let language = script + u16_at(gsub, script).filter(|&o| o != 0)? as usize;
    let mut wanted: std::collections::BTreeMap<usize, u16> = std::collections::BTreeMap::new();
    for i in 0..u16_at(gsub, language + 4)? as usize {
        let index = u16_at(gsub, language + 6 + 2 * i)? as usize;
        let record = list + 2 + 6 * index;
        let tag: [u8; 4] = gsub.get(record..record + 4)?.try_into().ok()?;
        let Some(&value) = features.get(&tag).filter(|&&v| v > 0) else { continue };
        let feature = list + u16_at(gsub, record + 4)? as usize;
        for k in 0..u16_at(gsub, feature + 2)? as usize {
            wanted.insert(u16_at(gsub, feature + 4 + 2 * k)? as usize, value);
        }
    }
    let lookups = u16_at(gsub, 8)? as usize;
    let mut out = Vec::new();
    for (index, value) in wanted {
        let lookup = lookups + u16_at(gsub, lookups + 2 + 2 * index)? as usize;
        let mut kind = u16_at(gsub, lookup)?;
        let mut subtables = Vec::new();
        for i in 0..u16_at(gsub, lookup + 4)? as usize {
            let mut at = lookup + u16_at(gsub, lookup + 6 + 2 * i)? as usize;
            if u16_at(gsub, lookup)? == 7 {
                kind = u16_at(gsub, at + 2)?;
                at += u32_at(gsub, at + 4)? as usize;
            }
            subtables.push(at);
        }
        if matches!(kind, 1 | 3) {
            // (The kind and the alternate wanted: 0 for a single substitution.)
            out.push((if kind == 1 { 0 } else { value }, subtables));
        }
    }
    Some(out)
}

/// A glyph's place in a coverage table.
fn covered(b: &[u8], at: usize, glyph: u16) -> Option<usize> {
    let count = u16_at(b, at + 2)? as usize;
    if u16_at(b, at)? == 1 {
        let glyphs = b.get(at + 4..at + 4 + 2 * count)?;
        let (mut low, mut high) = (0, count);
        while low < high {
            let middle = (low + high) / 2;
            match u16_at(glyphs, 2 * middle)?.cmp(&glyph) {
                std::cmp::Ordering::Equal => return Some(middle),
                std::cmp::Ordering::Less => low = middle + 1,
                std::cmp::Ordering::Greater => high = middle,
            }
        }
        return None;
    }
    for i in 0..count {
        let r = at + 4 + 6 * i;
        let (first, last) = (u16_at(b, r)?, u16_at(b, r + 2)?);
        if (first..=last).contains(&glyph) {
            return Some(u16_at(b, r + 4)? as usize + (glyph - first) as usize);
        }
    }
    None
}

fn substituted(gsub: &[u8], lookups: &[(u16, Vec<usize>)], glyph: u16) -> u16 {
    let mut now = glyph;
    for (alternate, subtables) in lookups {
        for &at in subtables {
            let next = (|| {
                let place = covered(gsub, at + u16_at(gsub, at + 2)? as usize, now)?;
                if *alternate > 0 {
                    let set = at + u16_at(gsub, at + 6 + 2 * place)? as usize;
                    return (*alternate <= u16_at(gsub, set)?).then(|| u16_at(gsub, set + 2 * *alternate as usize)).flatten();
                }
                if u16_at(gsub, at)? == 1 { Some(now.wrapping_add(u16_at(gsub, at + 4)?)) } else { u16_at(gsub, at + 6 + 2 * place) }
            })();
            if let Some(next) = next {
                now = next;
                break;
            }
        }
    }
    now
}

/// Every character a font's Unicode cmap has (its format 12 or 4 table) with its glyph, in order.
fn characters(cmap: &[u8]) -> Option<Vec<(u32, u16)>> {
    let mut best: Option<(u8, usize)> = None;
    for i in 0..u16_at(cmap, 2)? as usize {
        let r = 4 + 8 * i;
        let at = u32_at(cmap, r + 4)? as usize;
        let unicode = matches!((u16_at(cmap, r)?, u16_at(cmap, r + 2)?), (0, _) | (3, 1) | (3, 10));
        let rank = match u16_at(cmap, at) {
            Some(12) if unicode => 2,
            Some(4) if unicode => 1,
            _ => continue,
        };
        if best.is_none_or(|b| rank > b.0) {
            best = Some((rank, at));
        }
    }
    let (rank, at) = best?;
    let mut out = Vec::new();
    if rank == 2 {
        for i in 0..u32_at(cmap, at + 12)? as usize {
            let g = at + 16 + 12 * i;
            let (first, last, glyph) = (u32_at(cmap, g)?, u32_at(cmap, g + 4)?, u32_at(cmap, g + 8)?);
            if last < first || last > 0x10FFFF || out.len() + (last - first) as usize > 0x110000 {
                return None;
            }
            out.extend((first..=last).map(|c| (c, (glyph + (c - first)) as u16)));
        }
        return Some(out);
    }
    let segments = u16_at(cmap, at + 6)? as usize / 2;
    for i in 0..segments {
        let end = u16_at(cmap, at + 14 + 2 * i)?;
        let start = u16_at(cmap, at + 16 + 2 * segments + 2 * i)?;
        let delta = u16_at(cmap, at + 16 + 4 * segments + 2 * i)?;
        let place = at + 16 + 6 * segments + 2 * i;
        let range = u16_at(cmap, place)? as usize;
        if start > end {
            return None;
        }
        for c in start..=end {
            let glyph = if range == 0 {
                c.wrapping_add(delta)
            } else {
                match u16_at(cmap, place + range + 2 * (c - start) as usize) {
                    Some(0) | None => 0,
                    Some(g) => g.wrapping_add(delta),
                }
            };
            if glyph != 0 && c != 0xFFFF {
                out.push((c as u32, glyph));
            }
        }
    }
    Some(out)
}

/// A font whose characters are drawn with the glyphs `features` put for theirs (`substitutions`): its own but for its
/// cmap. None when they change none of them.
pub fn featured(sfnt: &[u8], features: &std::collections::BTreeMap<[u8; 4], u16>) -> Option<Vec<u8>> {
    let all = tables(sfnt)?;
    let cmap = featured_cmap(table(&all, b"GSUB")?, table(&all, b"cmap")?, features)?;
    let made = all.iter().map(|(tag, data)| (*tag, std::borrow::Cow::Borrowed(if tag == b"cmap" { cmap.as_slice() } else { *data })));
    let mut out = write_sfnt(made.collect())?;
    // (A font of CFF outlines keeps its kind.)
    out[..4].copy_from_slice(sfnt.get(..4)?);
    Some(out)
}

/// `cmap` with the glyphs `features` put for its own; None when they change none of them.
fn featured_cmap(gsub: &[u8], cmap: &[u8], features: &std::collections::BTreeMap<[u8; 4], u16>) -> Option<Vec<u8>> {
    let lookups = substitutions(gsub, features).filter(|l| !l.is_empty())?;
    let mut characters = characters(cmap)?;
    let mut changed = false;
    for (_, glyph) in &mut characters {
        let drawn = substituted(gsub, &lookups, *glyph);
        changed |= drawn != *glyph;
        *glyph = drawn;
    }
    if !changed {
        return None;
    }
    // One table of format 12, for Unicode's platform and for Windows'.
    let mut groups: Vec<(u32, u32, u32)> = Vec::new();
    for (c, glyph) in characters {
        match groups.last_mut() {
            Some(g) if g.1 + 1 == c && g.2 + (c - g.0) == glyph as u32 => g.1 = c,
            _ => groups.push((c, c, glyph as u32)),
        }
    }
    let mut cmap: Vec<u8> = Vec::new();
    for word in [0u16, 2, 0, 4, 0, 20, 3, 10, 0, 20, 12, 0] {
        cmap.extend_from_slice(&word.to_be_bytes());
    }
    for long in [16 + 12 * groups.len() as u32, 0, groups.len() as u32] {
        cmap.extend_from_slice(&long.to_be_bytes());
    }
    for (first, last, glyph) in groups {
        for long in [first, last, glyph] {
            cmap.extend_from_slice(&long.to_be_bytes());
        }
    }
    Some(cmap)
}

/// Whether a site's face, or one of its unicode-range subsets, puts other glyphs for its letters under an OpenType
/// feature (`substitutions`).
pub fn has_feature(face: &str, tag: [u8; 4]) -> bool {
    // (By file, once it is there: a face whose font is to come has none yet.)
    type Known = std::collections::HashMap<(String, [u8; 4]), bool>;
    static KNOWN: std::sync::OnceLock<std::sync::Mutex<Known>> = std::sync::OnceLock::new();
    let known = KNOWN.get_or_init(Default::default);
    let in_file = |face: &str| -> Option<bool> {
        let key = (crate::site::site_face_file(face)?, tag);
        if let Some(&found) = known.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
            return Some(found);
        }
        let sfnt = std::fs::read(&key.0).ok()?;
        let features = std::collections::BTreeMap::from([(tag, 1)]);
        let lookups = tables(&sfnt).and_then(|all| substitutions(table(&all, b"GSUB")?, &features));
        let found = lookups.is_some_and(|lookups| !lookups.is_empty());
        let mut known = known.lock().unwrap_or_else(|e| e.into_inner());
        if known.len() >= OPTICAL_CACHE {
            known.clear();
        }
        known.insert(key, found);
        Some(found)
    };
    in_file(face) == Some(true) || crate::site::face_segments(face).is_some_and(|all| all.iter().any(|s| in_file(&s.face) == Some(true)))
}

type FeaturedKey = (String, String);
fn featured_cache() -> &'static std::sync::Mutex<std::collections::HashMap<FeaturedKey, Option<String>>> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<FeaturedKey, Option<String>>>> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// The face a text in the face `face` is drawn in under `font-variant-numeric` and `font-feature-settings`: a
/// font of the same outlines whose characters are drawn with the glyphs those features ask for (`featured`), written
/// once to the font cache, its unicode-range subsets' too. None when they change nothing of it, or it is an installed one of
/// a file of several.
pub fn featured_face(face: &str, numeric: &str, settings: &str) -> Option<String> {
    let features = font_features(numeric, settings);
    let suffix: Vec<String> = features.iter().filter(|(_, v)| **v > 0).map(|(t, v)| format!("{}{v}", String::from_utf8_lossy(t))).collect();
    if suffix.is_empty() || !suffix.iter().all(|s| s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b' ')) {
        return None;
    }
    let suffix = suffix.join("-");
    let key = (face.to_string(), suffix.clone());
    if let Some(found) = featured_cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return found.clone();
    }
    // Its name under these features, for the font at `path`.
    let named = |face: &str, path: &str| -> String {
        let name = format!("{face} %{suffix}");
        crate::site::register_site_face(&name, path);
        if let Some(family) = crate::site::site_family(face) {
            crate::site::register_site_family(&name, &family);
        }
        made_by(&name, face, Step::Features(numeric.to_string(), settings.to_string()));
        name
    };
    let marked = suffix.replace(' ', "_");
    let file_of = move |face: &str| -> Option<String> {
        let file = crate::site::face_file(face)?;
        let sfnt = std::fs::read(&file).ok()?;
        let path = instance_path(&file, crate::woff::fnv1a(&sfnt), &format!("features-{marked}"))?;
        if cached(&path) { Some(path) } else { write_made(path, &featured(&sfnt, &features)?) }
    };
    let made = match crate::site::face_segments(face) {
        None => file_of(face).map(|file| named(face, &file)),
        // (Any subset may be the one whose letters change: known once it is read; the others stay themselves.)
        Some(_) => file_of(face).or_else(|| crate::site::site_face_file(face)).map(|file| {
            let name = named(face, &file);
            let family = crate::site::site_family(face).unwrap_or_else(|| face.to_string());
            register_subsets(face, &name, &format!(" %{suffix}"), &family, move |face| file_of(face).or_else(|| crate::site::site_face_file(face)));
            name
        }),
    };
    let mut cache = featured_cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= OPTICAL_CACHE {
        cache.clear();
    }
    cache.insert(key, made.clone());
    made
}

/// What `font-size-adjust` measures a font by (CSS Fonts 5 §4.4).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SizeBasis {
    ExHeight,
    CapHeight,
    ChWidth,
    IcWidth,
    IcHeight,
}

/// `font-size-adjust`'s value, in lower case: the measure it is of, and the part of the font size that one has to be
/// (none negative), None for `from-font`. None for `none` and for what does not read.
pub fn size_adjust(value: &str) -> Option<(SizeBasis, Option<f64>)> {
    let (first, rest) = value.split_once(char::is_whitespace).unwrap_or((value, ""));
    let basis = match first {
        "ex-height" => SizeBasis::ExHeight,
        "cap-height" => SizeBasis::CapHeight,
        "ch-width" => SizeBasis::ChWidth,
        "ic-width" => SizeBasis::IcWidth,
        "ic-height" => SizeBasis::IcHeight,
        _ => return size_part(value).map(|part| (SizeBasis::ExHeight, part)),
    };
    size_part(rest.trim()).map(|part| (basis, part))
}

fn size_part(value: &str) -> Option<Option<f64>> {
    if value == "from-font" {
        return Some(None);
    }
    crate::values::number(value).filter(|&n| n >= 0.0).map(Some)
}

/// The part of the font size that `basis` is in a face; None where its file does not say it.
pub fn aspect(face: &str, basis: SizeBasis) -> Option<f64> {
    match basis {
        SizeBasis::ExHeight => crate::site::x_height(face),
        SizeBasis::CapHeight => crate::site::cap_height(face),
        SizeBasis::ChWidth => crate::site::font_metrics(face, 1000.0).map(|m| m.0 / 1000.0),
        SizeBasis::IcWidth => Some(crate::site::water_advance(face).unwrap_or(1.0)),
        SizeBasis::IcHeight => Some(1.0),
    }
}

/// The largest font copied for a page's `font-size-adjust`, and how many a process makes: a page may ask for any number.
const ADJUSTED_FONT: usize = 8 << 20;
const ADJUSTED_FONTS: usize = 64;

/// The face a text in `face` is drawn in under `font-size-adjust`: the same font, larger or smaller at every size, for its
/// `basis` to be `part` of the font size. Its unicode-range subsets are adjusted each by its own measure. None when it has
/// that already, or when its file does not say what it has.
pub fn adjusted_face(face: &str, basis: SizeBasis, part: f64) -> Option<String> {
    let suffix = format!("size{}-{:.0}", basis as u8, part * 1e4);
    let key = (face.to_string(), suffix.clone());
    if let Some(found) = featured_cache().lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return found.clone();
    }
    let file_of = move |face: &str| -> Option<String> {
        let size = part / aspect(face, basis).filter(|a| *a > 0.0)?;
        if (size - 1.0).abs() < 1e-4 {
            return None;
        }
        let file = crate::site::face_file(face)?;
        let sfnt = one_face(&file)?;
        let (ascent, descent, gap) = crate::fallback::stand_in_lines(face).map_or((None, None, None), |l| (Some(l.0), Some(l.1), Some(l.2)));
        let metrics = crate::cascade::FaceMetrics { size, ascent, descent, gap };
        let path = instance_path(&file, crate::woff::fnv1a(&sfnt), &format!("size2-{:.0}{}", size * 1e5, if ascent.is_some() { "-stand-in" } else { "" }))?;
        if cached(&path) {
            return Some(path);
        }
        static MADE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        if sfnt.len() > ADJUSTED_FONT || MADE.fetch_add(1, std::sync::atomic::Ordering::Relaxed) >= ADJUSTED_FONTS {
            return None;
        }
        write_made(path, &fitted(&sfnt, metrics)?)
    };
    let name = format!("{face} %{suffix}");
    let family = crate::site::site_family(face);
    let register = |file: &str| {
        crate::site::register_site_face(&name, file);
        if let Some(family) = &family {
            crate::site::register_site_family(&name, family);
        }
        made_by(&name, face, Step::Adjusted(basis, part));
    };
    let made = match crate::site::face_segments(face).filter(|s| !s.is_empty()) {
        None => file_of(face).map(|file| {
            register(&file);
            name.clone()
        }),
        Some(_) => file_of(face).or_else(|| crate::site::site_face_file(face)).map(|file| {
            register(&file);
            let family = family.clone().unwrap_or_else(|| face.to_string());
            register_subsets(face, &name, &format!(" %{suffix}"), &family, move |face| file_of(face).or_else(|| crate::site::site_face_file(face)));
            name.clone()
        }),
    };
    let mut cache = featured_cache().lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() >= OPTICAL_CACHE {
        cache.clear();
    }
    cache.insert(key, made.clone());
    made
}

/// A font file's bytes, those of its one face for a collection (`path#index`): a font of its own.
fn one_face(file: &str) -> Option<Vec<u8>> {
    let (path, index) = lilyframe_truetype::split_face(file);
    let bytes = std::fs::read(path).ok()?;
    if bytes.get(..4)? != b"ttcf" {
        return Some(bytes);
    }
    if index >= u32_at(&bytes, 8)? as usize {
        return None;
    }
    let start = u32_at(&bytes, 12 + 4 * index)? as usize;
    let all = tables_at(&bytes, start)?;
    if all.iter().map(|(_, data)| data.len()).sum::<usize>() > ADJUSTED_FONT {
        return None;
    }
    let mut out = write_sfnt(all.into_iter().map(|(tag, data)| (tag, std::borrow::Cow::Borrowed(data))).collect())?;
    out[..4].copy_from_slice(bytes.get(start..start + 4)?);
    Some(out)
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
    let info = variable_info(&variable)?;
    let mut values: Vec<([u8; 4], f64)> = Vec::new();
    if let Some(w) = weight {
        values.push((*b"wght", w));
    }
    let mut changed = false;
    if auto && let Some((min, default, max)) = info.axis(b"opsz") {
        let opsz = size.clamp(min, max);
        changed |= (opsz - default).abs() >= 0.125;
        values.push((*b"opsz", opsz));
    }
    for (tag, v) in variation_settings(settings) {
        if let Some((min, default, max)) = info.axis(&tag) {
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
    let path = instance_path(&variable, info.hash, &suffix)?;
    let path = if cached(&path) {
        path
    } else {
        // The source may have changed between the lookup and the read.
        written(&variable, &std::fs::read(&variable).ok()?, &suffix, &values)?
    };
    let name = format!("{face} @{suffix}");
    crate::site::register_site_face(&name, &path);
    if let Some(family) = crate::site::site_family(face) {
        crate::site::register_site_family(&name, &family);
    }
    if let Some(segments) = crate::site::face_segments(face) {
        let renamed = segments.iter().map(|s| (if s.face == face { name.clone() } else { s.face.clone() }, s.ranges.clone())).collect();
        crate::site::register_face_segments(&name, renamed);
    }
    made_by(&name, face, Step::Optical(size, auto, settings.to_string()));
    Some(name)
}

#[cfg(test)]
mod tests {
    // One glyph with a shared peak at 1 and an embedded intermediate
    // region [0, 0.5, 1]. Both move the second horizontal phantom point.
    fn test_gvar() -> Vec<u8> {
        vec![
            0,1,0,0, 0,1, 0,1, 0,0,0,24, 0,1, 0,0, 0,0,0,26,
            0,0, 0,15, 0x40,0,
            0,2, 0,18, 0,6, 0,0, 0,6, 0xc0,0, 0x20,0, 0,0, 0x40,0,
            3,0,10,0,0,0x83, 3,0,20,0,0,0x83,
        ]
    }

    fn test_font() -> Vec<u8> {
        use std::borrow::Cow::Owned;
        let mut hhea = vec![0; 36];
        hhea[35] = 1;
        let mut fvar = vec![0,1,0,0, 0,16, 0,2, 0,1, 0,20, 0,0, 0,8];
        fvar.extend_from_slice(b"opsz");
        for value in [10_i32, 20, 40] {
            fvar.extend_from_slice(&(value << 16).to_be_bytes());
        }
        fvar.extend_from_slice(&[0,0,1,0]);
        super::write_sfnt(vec![
            (*b"head", Owned(vec![0; 54])), (*b"hhea", Owned(hhea)),
            (*b"maxp", Owned(vec![0,1,0,0,0,1])), (*b"hmtx", Owned(vec![1,244,0,0])),
            (*b"glyf", Owned(Vec::new())), (*b"loca", Owned(vec![0; 4])),
            (*b"fvar", Owned(fvar)), (*b"gvar", Owned(test_gvar())),
            (*b"test", Owned(vec![1,2,3])),
        ]).unwrap()
    }

    /// A font of two letters (`a` and `b`, format 4 cmap), whose `cv11` draws `a` with glyph 3 and whose `salt` offers `b`
    /// glyphs 4 and 5.
    fn lettered_font() -> Vec<u8> {
        use std::borrow::Cow::Owned;
        let be = |words: &[u16]| words.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        let cmap = be(&[0, 1, 3, 1, 0, 12, 4, 32, 0, 4, 4, 1, 0, 98, 0xFFFF, 0, 97, 0xFFFF, (1u16).wrapping_sub(97), 1, 0, 0]);
        // The header, the script list (at 10), the feature list (32), the lookup list (58).
        let mut gsub = be(&[1, 0, 10, 32, 58, 1]);
        gsub.extend_from_slice(b"DFLT");
        gsub.extend_from_slice(&be(&[8, 4, 0, 0, 0xFFFF, 2, 0, 1])); // the script at 18, its default language at 22
        assert_eq!(gsub.len(), 32);
        gsub.extend_from_slice(&be(&[2])); // the features, at 32
        gsub.extend_from_slice(b"cv11");
        gsub.extend_from_slice(&be(&[14]));
        gsub.extend_from_slice(b"salt");
        gsub.extend_from_slice(&be(&[20, 0, 1, 0, 0, 1, 1]));
        assert_eq!(gsub.len(), 58);
        gsub.extend_from_slice(&be(&[2, 6, 28])); // the lookups, at 58
        gsub.extend_from_slice(&be(&[1, 0, 1, 8, 2, 8, 1, 3, 1, 1, 1])); // at 64: single, format 2: glyph 1 -> 3
        assert_eq!(gsub.len(), 58 + 28);
        gsub.extend_from_slice(&be(&[3, 0, 1, 8, 1, 8, 1, 14, 1, 1, 2, 2, 4, 5])); // at 86: alternates of glyph 2: 4, 5
        super::write_sfnt(vec![(*b"cmap", Owned(cmap)), (*b"GSUB", Owned(gsub)), (*b"head", Owned(vec![0; 54]))]).unwrap()
    }

    #[test]
    fn features_draw_a_letter_with_another_glyph() {
        let font = lettered_font();
        let drawn = |settings: &str| {
            let made = super::featured(&font, &super::font_features("", settings))?;
            super::characters(super::table(&super::tables(&made)?, b"cmap")?)
        };
        assert_eq!(super::characters(super::table(&super::tables(&font).unwrap(), b"cmap").unwrap()), Some(vec![(97, 1), (98, 2)]));
        assert_eq!(drawn("\"cv11\""), Some(vec![(97, 3), (98, 2)]));
        assert_eq!(drawn("\"cv11\" off, 'salt' 2"), Some(vec![(97, 1), (98, 5)]));
        assert_eq!(drawn("\"salt\" 3"), None, "no such alternate");
        assert_eq!(drawn("\"cv10\", \"cv11\" 0"), None);
        let asked = super::font_features("tabular-nums slashed-zero", "\"tnum\" 0, 'ss01', bad, \"toolong\"");
        assert_eq!(asked.into_iter().collect::<Vec<_>>(), vec![(*b"ss01", 1), (*b"tnum", 0), (*b"zero", 1)]);
    }

    /// The features a font has at a place of its axes are those of the instance: `rvrn` in its cmap, `ss01` when asked for.
    #[test]
    fn features_vary_with_the_axes() {
        use std::borrow::Cow::Owned;
        let be = |words: &[u16]| words.iter().flat_map(|w| w.to_be_bytes()).collect::<Vec<u8>>();
        // From half of its axis, `rvrn` draws `a` with glyph 3 and `ss01` draws `b` with glyph 4; `ss01` is `a`'s 3 before.
        let font = |far: usize| {
            let variations = 110 + far as u32;
            let mut gsub = be(&[1, 1, 14, 36, 60, (variations >> 16) as u16, variations as u16, 1]);
            gsub.extend_from_slice(b"DFLT");
            gsub.extend_from_slice(&be(&[8, 4, 0, 0, 0xFFFF, 2, 0, 1]));
            assert_eq!(gsub.len(), 36);
            gsub.extend_from_slice(&be(&[2]));
            gsub.extend_from_slice(b"rvrn");
            gsub.extend_from_slice(&be(&[14]));
            gsub.extend_from_slice(b"ss01");
            gsub.extend_from_slice(&be(&[18, 0, 0, 0, 1, 0]));
            assert_eq!(gsub.len(), 60);
            gsub.extend_from_slice(&be(&[2, 6, 28, 1, 0, 1, 8, 2, 8, 1, 3, 1, 1, 1, 1, 0, 1, 8, 2, 8, 1, 4, 1, 1, 2]));
            assert_eq!(gsub.len(), 110);
            gsub.resize(110 + far, 0);
            gsub.extend_from_slice(&be(&[1, 0, 0, 1, 0, 16, 0, 30, 1, 0, 6, 1, 0, 0x2000, 0x4000])); // one record, its condition
            gsub.extend_from_slice(&be(&[1, 0, 2, 0, 0, 18, 1, 0, 24, 0, 1, 0, 0, 1, 1])); // the two features there
            let cmap = be(&[0, 1, 3, 1, 0, 12, 4, 32, 0, 4, 4, 1, 0, 98, 0xFFFF, 0, 97, 0xFFFF, (1u16).wrapping_sub(97), 1, 0, 0]);
            let plain = test_font();
            let mut tables: Vec<_> = super::tables(&plain).unwrap().into_iter().map(|(tag, data)| (tag, Owned(data.to_vec()))).collect();
            tables.extend([(*b"GSUB", Owned(gsub)), (*b"cmap", Owned(cmap))]);
            super::write_sfnt(tables).unwrap()
        };
        let drawn = |sfnt: &[u8]| super::characters(super::table(&super::tables(sfnt).unwrap(), b"cmap").unwrap()).unwrap();
        for (far, size, own, styled) in [
            (0, 25.0, [1, 2], [3, 2]),
            (0, 30.0, [3, 2], [3, 4]),
            (0, 40.0, [3, 2], [3, 4]),
            // (Too far for an offset: the feature that has as many lookups of its own takes them.)
            (70_000, 25.0, [1, 2], [3, 2]),
            (70_000, 40.0, [1, 2], [1, 4]),
        ] {
            let made = super::instance_at(&font(far), &[(*b"opsz", size)]).unwrap();
            assert_eq!(drawn(&made), vec![(97, own[0]), (98, own[1])], "{far} {size}");
            let featured = super::featured(&made, &super::font_features("", "\"ss01\"")).unwrap();
            assert_eq!(drawn(&featured), vec![(97, styled[0]), (98, styled[1])], "{far} {size}");
        }
    }

    /// `avar`'s version 2 moves an axis by its deltas at the place its maps give.
    #[test]
    fn the_second_avar_moves_an_axis_by_its_deltas() {
        use std::borrow::Cow::Owned;
        let avar = |version: u16| {
            let mut words = vec![version, 0, 0, 1, 3, 0xC000, 0xC000, 0, 0, 0x4000, 0x4000, 0, 0, 0, 30];
            words.extend([1, 0, 12, 1, 0, 22, 1, 1, 0, 0x4000, 0x4000, 1, 1, 1, 0, 0xE000]); // -0.5 at the axis's end
            words.iter().flat_map(|w: &u16| w.to_be_bytes()).collect::<Vec<u8>>()
        };
        let plain = test_font();
        let at = |version: u16, size: f64| {
            let avar = avar(version);
            let mut tables = super::tables(&plain).unwrap();
            tables.push((*b"avar", avar.as_slice()));
            super::coordinates(&tables, &[(*b"opsz", size)])
        };
        for (size, first, second) in [(20.0, 0.0, 0.0), (30.0, 0.5, 0.25), (40.0, 1.0, 0.5), (15.0, -0.5, -0.5)] {
            assert_eq!((at(1, size), at(2, size)), (Some(vec![first]), Some(vec![second])), "{size}");
        }
        let written = super::write_sfnt(vec![(*b"avar", Owned(avar(2)[..34].to_vec())), (*b"fvar", Owned(super::table(&super::tables(&plain).unwrap(), b"fvar").unwrap().to_vec()))]).unwrap();
        assert_eq!(super::coordinates(&super::tables(&written).unwrap(), &[(*b"opsz", 30.0)]), None, "cut short");
    }

    #[test]
    fn packed_tuples_keep_advances_and_table_checksums() {
        let font = test_font();
        for (size, width) in [(20.0, 500), (30.0, 525), (35.0, 518), (40.0, 510)] {
            let bytes = super::instance_at(&font, &[(*b"opsz", size)]).unwrap();
            let tables = super::tables(&bytes).unwrap();
            assert_eq!(super::u16_at(super::table(&tables, b"hmtx").unwrap(), 0), Some(width));
            assert_eq!(super::table(&tables, b"test"), Some([1u8, 2, 3].as_slice()));
            assert!(super::table(&tables, b"gvar").is_none());
            assert_eq!(super::checksum(&bytes), 0xB1B0_AFBA);
        }
        let mut bad = test_gvar();
        bad[8..12].fill(0xff);
        assert!(super::glyph_deltas(&bad, 0, &[0.0], 4, None).is_none());
        // Even when the scalar would be zero, an incomplete region is invalid.
        bad = test_gvar();
        bad[23] = 8;
        assert!(super::glyph_deltas(&bad, 0, &[0.0], 4, None).is_none());
        assert!(super::instance_path("a.ttf", 0, "opsz17-/../1").is_none());
    }

    #[test]
    fn kerning_varies_with_its_pairs_index() {
        let words = |w: &[i32]| w.iter().flat_map(|&v| (v as u16).to_be_bytes()).collect::<Vec<u8>>();
        // One axis, a region peaking at 1, two rows: -40 and 100.
        let gdef = words(&[1, 3, 0, 0, 0, 0, 0, 0, 18, 1, 0, 12, 1, 0, 22, 1, 1, 0, 0x4000, 0x4000, 2, 1, 1, 0, -40, 100]);
        // A lookup of pairs (one set, two glyphs'), and one of classes in an extension: 20 and -10 units.
        let gpos = words(&[
            1, 0, 0, 0, 10, 2, 6, 42, 2, 0, 1, 8, 1, 0, 0x44, 0, 2, 14, 14, 1, 9, 20, 8, 0, 0, 0x8000, //
            9, 0, 1, 8, 1, 2, 0, 8, 2, 0, 0x44, 0, 0, 0, 1, 2, -10, 24, 5, 0, 0, 1, 0x8000,
        ]);
        for (at, pair, class) in [(0.0, 20, -10), (0.5, 0, 40), (1.0, -20, 90)] {
            let made = super::kerning_at(&gpos, &gdef, &[at]).unwrap();
            assert_eq!((&made[42..46], &made[84..92]), (&words(&[pair, 0])[..], &words(&[class, 0, 5, 0])[..]), "{at}");
        }
        assert!(super::kerning_at(&gpos, &gdef[..4], &[1.0]).is_none());
        for cut in 0..gpos.len() {
            assert!(super::kerning_at(&gpos[..cut], &gdef, &[1.0]).is_none(), "{cut}");
        }
    }

    #[test]
    fn a_composites_box_is_its_components() {
        let simple = |sides: [i16; 4]| [&[0u8, 1][..], &sides.map(i16::to_be_bytes).concat()[..], &[0, 0][..]].concat();
        // Its components (flags, glyph, offset, scale), under the box of another weight.
        let composite = |parts: &[(u16, u16, [i16; 2], &[u8])]| {
            let mut g = [&(-1i16).to_be_bytes()[..], &[40i16, 0, 60, 90].map(i16::to_be_bytes).concat()[..]].concat();
            for (flags, glyph, offset, scale) in parts {
                g.extend([flags.to_be_bytes(), glyph.to_be_bytes()].concat());
                g.extend(offset.map(i16::to_be_bytes).concat());
                g.extend_from_slice(scale);
            }
            g
        };
        // An i: its stem, its dot; then an accented one made of it, its accent at half its size and mirrored.
        let glyphs = [
            simple([10, 0, 70, 100]),
            simple([-5, 0, 65, 60]),
            composite(&[(0x23, 0, [0, 0], &[]), (0x03, 1, [10, 120], &[])]),
            composite(&[(0x23, 2, [0, 0], &[]), (0x43, 1, [100, 200], &[0xE0, 0, 0x20, 0])]),
            Vec::new(),
            composite(&[(0x01, 0, [1, 2], &[])]),
        ];
        let (mut glyf, mut loca, mut hmtx) = (Vec::new(), vec![0u8; 4], Vec::new());
        for g in &glyphs {
            glyf.extend_from_slice(g);
            loca.extend((glyf.len() as u32).to_be_bytes());
            hmtx.extend([1, 0, 0, 40]);
        }
        super::composite_boxes(&mut glyf, &loca, &mut hmtx);
        let sides = |g: usize| {
            let at = super::u32_at(&loca, 4 * g).unwrap() as usize;
            [2, 4, 6, 8].map(|k| super::i16_at(&glyf, at + k).unwrap())
        };
        assert_eq!((sides(0), sides(2), sides(3)), ([10, 0, 70, 100], [5, 0, 75, 180], [5, 0, 103, 230]));
        // One placed by its points keeps its own.
        assert_eq!(sides(5), [40, 0, 60, 90]);
        // Drawn where they were: a bearing follows its box.
        assert_eq!([0, 2, 3, 5].map(|g| super::i16_at(&hmtx, 4 * g + 2).unwrap()), [40, 5, 5, 40]);
    }

    #[test]
    fn a_variable_font_is_read_once_and_again_after_a_change() {
        use std::io::Write;
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let path = std::env::temp_dir().join(format!("lf-variable-{}-{stamp}.ttf", std::process::id()));
        let name = path.to_str().unwrap();
        let mut file = std::fs::OpenOptions::new().create_new(true).write(true).open(&path).unwrap();
        let mut font = test_font();
        file.write_all(&font).unwrap();
        let first = super::variable_info(name).unwrap();
        assert_eq!(first.hash, crate::woff::fnv1a(&font));
        assert!(std::sync::Arc::ptr_eq(&first, &super::variable_info(name).unwrap()));
        file.write_all(&[1]).unwrap();
        font.push(1);
        drop(file);
        assert_eq!(super::variable_info(name).unwrap().hash, crate::woff::fnv1a(&font));
        std::fs::remove_file(&path).unwrap();
    }

    /// Gives at most `most` bytes a read, and says the largest room it was given to read in.
    struct Pieces<'a> {
        left: &'a [u8],
        most: usize,
        room: &'a std::cell::Cell<usize>,
    }

    impl std::io::Read for Pieces<'_> {
        fn read(&mut self, into: &mut [u8]) -> std::io::Result<usize> {
            self.room.set(self.room.get().max(into.len()));
            let count = into.len().min(self.most).min(self.left.len());
            into[..count].copy_from_slice(&self.left[..count]);
            self.left = &self.left[count..];
            Ok(count)
        }
    }

    #[test]
    fn a_fonts_tables_are_read_a_piece_at_a_time_as_from_the_whole() {
        // As a system font: megabytes after the tables asked for, then one of them past those, across two pieces.
        let mut font = test_font();
        let count = super::u16_at(&font, 4).unwrap() as usize;
        let place = (0..count).map(|i| 12 + 16 * i).find(|&r| &font[r..r + 4] == b"head").unwrap();
        let (offset, length) = (super::u32_at(&font, place + 8).unwrap() as usize, super::u32_at(&font, place + 12).unwrap() as usize);
        let head = font[offset..offset + length].to_vec();
        let far = (5 << 20) - length / 2;
        font.resize(far, 7);
        font.extend(&head);
        font[place + 8..place + 12].copy_from_slice(&(far as u32).to_be_bytes());
        let wanted = [*b"fvar", *b"head", *b"trak"];
        let whole = super::tables(&font).unwrap();
        for most in [1 << 20, 4093, 1000] {
            let room = std::cell::Cell::new(0);
            let (hash, read) = super::read_tables(Pieces { left: &font, most, room: &room }, &wanted, b"gvar").unwrap();
            assert_eq!(hash, crate::woff::fnv1a(&font));
            assert_eq!(read.len(), wanted.iter().filter(|tag| super::table(&whole, tag).is_some()).count());
            assert!(read.iter().all(|(tag, data)| super::table(&whole, tag) == Some(data.as_slice())));
            assert!(room.get() <= 128 << 10, "{} bytes asked at once", room.get());
        }
        let read = |font: &[u8], present| super::read_tables(font, &wanted, present);
        assert!(read(&font, b"none").is_none());
        // Cut anywhere: a directory or a table that is not whole.
        for end in [0, 5, 11, 12 + 16 * count - 1, 12 + 16 * count, font.len() - 1] {
            assert!(super::tables(&font[..end]).is_none() && read(&font[..end], b"gvar").is_none(), "{end}");
        }
        // A table that says four gigabytes, and one inside the directory itself.
        font[place + 12..place + 16].copy_from_slice(&u32::MAX.to_be_bytes());
        assert!(read(&font, b"gvar").is_none());
        font[place + 8..place + 16].copy_from_slice(&[0, 0, 0, 4, 0, 0, 0, 20]);
        let (_, inside) = read(&font, b"gvar").unwrap();
        assert_eq!(super::table(&super::tables(&font).unwrap(), b"head"), inside.iter().find(|(t, _)| t == b"head").map(|(_, d)| d.as_slice()));
    }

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
