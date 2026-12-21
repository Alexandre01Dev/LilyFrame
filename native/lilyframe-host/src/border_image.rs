//! Where a border-image goes (CSS Backgrounds 3 §6): its picture cut in nine by its slices, each part laid over the
//! border image area: the corners scaled to their corner, the edges stretched or tiled along their side, the middle
//! drawn when `fill` keeps it.

use crate::draw::Rect;
use lilyframe_compiler::node::BorderImageLength::{self, Auto, Number, Percent, Px};
use lilyframe_compiler::node::{BorderImage, BORDER_IMAGE_REPEAT, BORDER_IMAGE_ROUND, BORDER_IMAGE_SPACE};

/// The most tiles one part draws along a side: past them it is stretched (a picture of 1 px round a box 1e6 px wide).
const MAX_TILES: f32 = 1024.0;

/// The border image area: the border box grown by the outsets (numbers: times the border's widths; top first).
pub fn area(border: Rect, widths: [f32; 4], outset: &[BorderImageLength; 4]) -> Rect {
    let side = |i: usize| match outset[i] {
        Number(n) => n * widths[i],
        Px(v) => v,
        Auto | Percent(_) => 0.0,
    };
    let (top, right, bottom, left) = (side(0), side(1), side(2), side(3));
    Rect::new(border.x - left, border.y - top, border.w + left + right, border.h + top + bottom)
}

/// One part's run along an axis: from where to where on the area, and the span of the picture it shows (0 to 1).
type Run = (f32, f32, f32, f32);

/// The parts to draw, each a rectangle on the area and the part of the picture (its texture coordinates) shown in it.
/// `natural` is the picture's size (None for a gradient: the area's), `widths` the border's (top first); `snap` puts a
/// coordinate on the pixels' grid. `texel` is the size of the picture's own pixels: a part is read from the middle of
/// its first one to the middle of its last, or the filtering takes a line of the part beside it (a tile had dark edges).
pub fn parts(area: Rect, widths: [f32; 4], natural: Option<(f32, f32)>, texel: f32, b: &BorderImage, snap: &dyn Fn(f32) -> f32) -> Vec<(Rect, Rect)> {
    let mut out = Vec::new();
    let (nw, nh) = natural.unwrap_or((area.w, area.h));
    if !(area.w > 0.0 && area.h > 0.0 && nw > 0.0 && nh > 0.0) {
        return out;
    }
    // Top, right, bottom, left: a side's own picture size is a height for the top and the bottom, a width for the others.
    let upright = |i: usize| i % 2 == 0;
    let slices: [f32; 4] = std::array::from_fn(|i| {
        let of = if upright(i) { nh } else { nw };
        match b.slice[i] {
            Number(n) => n.min(of),
            Percent(p) => (of * p / 100.0).min(of),
            Auto | Px(_) => of,
        }
    });
    let mut wide: [f32; 4] = std::array::from_fn(|i| match b.width[i] {
        // (A picture without a size of its own: the border's width, §6.2.)
        Auto => if natural.is_some() { slices[i] } else { widths[i] },
        Number(n) => n * widths[i],
        Px(v) => v,
        Percent(p) => (if upright(i) { area.h } else { area.w }) * p / 100.0,
    });
    // Two sides that overlap: all four made smaller, in proportion.
    let fit = |room: f32, both: f32| if both > room { room / both } else { 1.0 };
    let f = fit(area.w, wide[1] + wide[3]).min(fit(area.h, wide[0] + wide[2]));
    wide = wide.map(|w| w * f);
    let (x0, x1, x2, x3) = (snap(area.x), snap(area.x + wide[3]), snap(area.x + area.w - wide[1]), snap(area.x + area.w));
    let (y0, y1, y2, y3) = (snap(area.y), snap(area.y + wide[0]), snap(area.y + area.h - wide[2]), snap(area.y + area.h));
    let (u1, u2) = (slices[3] / nw, 1.0 - slices[1] / nw);
    let (v1, v2) = (slices[0] / nh, 1.0 - slices[2] / nh);
    // How much larger than in the picture the edges are drawn across: a tile keeps its proportions.
    let scale = |i: usize| if slices[i] > 0.0 && wide[i] > 0.0 { Some(wide[i] / slices[i]) } else { None };
    let inside = |from: f32, to: f32, cuts: [f32; 4], half: f32| {
        // The slice it is in: cut at 0, at the two slices and at 1.
        let k = (0..3).rev().find(|&k| from >= cuts[k] - 1e-5).unwrap_or(0);
        let half = half.min((cuts[k + 1] - cuts[k]) * 0.49);
        let (first, last) = (cuts[k] + half, cuts[k + 1] - half);
        if first < last { (from.clamp(first, last), to.clamp(first, last)) } else { (from, to) }
    };
    let (columns, rows) = ([0.0, u1, u2, 1.0], [0.0, v1, v2, 1.0]);
    let mut lay = |across: &[Run], down: &[Run]| {
        for &(top, bottom, v, vb) in down {
            for &(left, right, u, ur) in across {
                if right > left && bottom > top && ur > u && vb > v {
                    let (u, ur) = inside(u, ur, columns, texel / 2.0 / nw);
                    let (v, vb) = inside(v, vb, rows, texel / 2.0 / nh);
                    out.push((Rect::new(left, top, right - left, bottom - top), Rect::new(u, v, ur - u, vb - v)));
                }
            }
        }
    };
    let (left, right) = ([(x0, x1, 0.0, u1)], [(x2, x3, 1.0 - slices[1] / nw, 1.0)]);
    let (top, bottom) = ([(y0, y1, 0.0, v1)], [(y2, y3, 1.0 - slices[2] / nh, 1.0)]);
    let row = |k: f32| runs(x1, x2, u1, u2, nw * k, b.repeat[0]);
    let column = |k: f32| runs(y1, y2, v1, v2, nh * k, b.repeat[1]);
    lay(&left, &top);
    lay(&right, &top);
    lay(&right, &bottom);
    lay(&left, &bottom);
    lay(&row(scale(0).unwrap_or(1.0)), &top);
    lay(&row(scale(2).unwrap_or(1.0)), &bottom);
    lay(&left, &column(scale(3).unwrap_or(1.0)));
    lay(&right, &column(scale(1).unwrap_or(1.0)));
    if b.fill {
        lay(&row(scale(0).or(scale(2)).unwrap_or(1.0)), &column(scale(3).or(scale(1)).unwrap_or(1.0)));
    }
    out
}

/// A part's tiles from `start` to `end`, each showing the picture from `u` to `v`; `whole` is the length the whole
/// picture would have at the tiles' scale.
fn runs(start: f32, end: f32, u: f32, v: f32, whole: f32, repeat: u8) -> Vec<Run> {
    let room = end - start;
    let tile = (v - u) * whole;
    if room <= 0.0 || v <= u {
        return Vec::new();
    }
    if !matches!(repeat, BORDER_IMAGE_REPEAT | BORDER_IMAGE_ROUND | BORDER_IMAGE_SPACE) || !(tile > 0.0) || room / tile > MAX_TILES {
        return vec![(start, end, u, v)];
    }
    let mut out = Vec::new();
    match repeat {
        BORDER_IMAGE_ROUND => {
            let count = (room / tile).round().max(1.0);
            let each = room / count;
            for i in 0..count as usize {
                out.push((start + i as f32 * each, start + (i + 1) as f32 * each, u, v));
            }
        }
        BORDER_IMAGE_SPACE => {
            // Whole tiles only, the room left shared around them; none fits: nothing.
            let count = (room / tile + 1e-3).floor();
            let gap = (room - count * tile) / (count + 1.0);
            for i in 0..count as usize {
                let from = start + gap + i as f32 * (tile + gap);
                out.push((from, from + tile, u, v));
            }
        }
        _ => {
            // Centred, those at the ends cut.
            let centre = start + (room - tile) / 2.0;
            let mut from = centre - ((centre - start) / tile).ceil() * tile;
            while from < end {
                let (a, b) = (from.max(start), (from + tile).min(end));
                let at = |x: f32| u + (x - from) / tile * (v - u);
                out.push((a, b, at(a), at(b)));
                from += tile;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use lilyframe_compiler::node::{Image, BORDER_IMAGE_STRETCH};

    fn image(slice: BorderImageLength, repeat: u8) -> BorderImage {
        BorderImage {
            image: Image::new("a.png"),
            slice: [slice; 4],
            fill: false,
            width: [Number(1.0); 4],
            outset: [Number(0.0); 4],
            repeat: [repeat; 2],
        }
    }

    #[test]
    fn a_top_border_shows_the_top_slice_stretched_over_it() {
        // npm's bar: `border-width: 10px 0 0; border-image: linear-gradient(...) 3` on a box of 1280 by 66 px.
        let border = Rect::new(0.0, 30.0, 1280.0, 66.0);
        let b = image(Number(3.0), BORDER_IMAGE_STRETCH);
        let parts = parts(area(border, [10.0, 0.0, 0.0, 0.0], &b.outset), [10.0, 0.0, 0.0, 0.0], None, 0.0, &b, &|v| v);
        assert_eq!(parts.len(), 1, "no corner, no other side: {parts:?}");
        assert_eq!(parts[0].0, Rect::new(0.0, 30.0, 1280.0, 10.0));
        let uv = parts[0].1;
        assert!((uv.x - 3.0 / 1280.0).abs() < 1e-6 && (uv.w - 1274.0 / 1280.0).abs() < 1e-5, "{uv:?}");
        assert!(uv.y == 0.0 && (uv.h - 3.0 / 66.0).abs() < 1e-6, "{uv:?}");
    }

    #[test]
    fn nine_parts_with_fill_and_eight_without() {
        let border = Rect::new(0.0, 0.0, 100.0, 80.0);
        let mut b = image(Number(10.0), BORDER_IMAGE_STRETCH);
        let whole = |b: &BorderImage| parts(border, [20.0; 4], Some((30.0, 30.0)), 0.0, b, &|v| v);
        assert_eq!(whole(&b).len(), 8);
        b.fill = true;
        let nine = whole(&b);
        assert_eq!(nine.len(), 9);
        assert_eq!(nine[8].0, Rect::new(20.0, 20.0, 60.0, 40.0));
        // They cover the box once.
        assert!((nine.iter().map(|p| p.0.w * p.0.h).sum::<f32>() - 8000.0).abs() < 0.01);
    }

    #[test]
    fn edges_repeat_round_and_space_along_their_side() {
        // A 30 px picture sliced at 10: tiles of 10 px at the size of the border.
        let border = Rect::new(0.0, 0.0, 65.0, 65.0);
        let top = |repeat| {
            let b = image(Number(10.0), repeat);
            let all = parts(border, [10.0; 4], Some((30.0, 30.0)), 0.0, &b, &|v| v);
            all.into_iter().filter(|p| p.0.y == 0.0 && p.0.x >= 10.0 && p.0.x + p.0.w <= 55.0).map(|p| [p.0.x, p.0.w].map(|v| (v * 100.0).round() / 100.0)).collect::<Vec<_>>()
        };
        assert_eq!(top(BORDER_IMAGE_REPEAT), [[10.0, 7.5], [17.5, 10.0], [27.5, 10.0], [37.5, 10.0], [47.5, 7.5]]);
        let round = top(BORDER_IMAGE_ROUND);
        assert!(round.len() == 5 || round.len() == 4, "{round:?}");
        assert!((round.iter().map(|r| r[1]).sum::<f32>() - 45.0).abs() < 0.05);
        assert_eq!(top(BORDER_IMAGE_SPACE), [[11.0, 10.0], [22.0, 10.0], [33.0, 10.0], [44.0, 10.0]]);
    }

    #[test]
    fn a_part_is_read_within_its_own_pixels() {
        // A 30 px picture sliced at 10: from 0.5 to 9.5, 10.5 to 19.5 and 20.5 to 29.5.
        let border = Rect::new(0.0, 0.0, 65.0, 65.0);
        let all = parts(border, [10.0; 4], Some((30.0, 30.0)), 1.0, &image(Number(10.0), BORDER_IMAGE_REPEAT), &|v| v);
        let mut spans: Vec<(i32, i32)> = all.iter().map(|p| p.1).map(|r| ((r.x * 300.0).round() as i32, ((r.x + r.w) * 300.0).round() as i32)).collect();
        spans.sort();
        spans.dedup();
        // (The two cut tiles of a side start or stop where they are cut.)
        assert_eq!(spans, [(5, 95), (105, 175), (105, 195), (125, 195), (205, 295)]);
        // Slices of one pixel: its middle.
        let thin = parts(border, [1.0; 4], Some((3.0, 3.0)), 1.0, &image(Number(1.0), BORDER_IMAGE_STRETCH), &|v| v);
        assert_eq!(thin.len(), 8);
        assert!(thin.iter().all(|p| p.1.w < 0.01 && ((p.1.x + p.1.w / 2.0) * 6.0 % 2.0 - 1.0).abs() < 0.01), "{thin:?}");
    }

    #[test]
    fn widths_that_overlap_shrink_and_outsets_grow_the_area() {
        let border = Rect::new(10.0, 10.0, 40.0, 100.0);
        let mut b = image(Percent(50.0), BORDER_IMAGE_STRETCH);
        b.width = [Px(40.0); 4];
        // 80 px across 40: halved, on every side.
        let all = parts(border, [1.0; 4], Some((20.0, 20.0)), 0.0, &b, &|v| v);
        assert_eq!(all[0].0, Rect::new(10.0, 10.0, 20.0, 20.0));
        b.outset = [Px(5.0), Number(2.0), Px(0.0), Number(0.0)];
        assert_eq!(area(border, [1.0, 3.0, 1.0, 1.0], &b.outset), Rect::new(10.0, 5.0, 46.0, 105.0));
    }
}
