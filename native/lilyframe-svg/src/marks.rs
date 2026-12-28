//! Markers (SVG 2 §13.3): what `marker-start`, `marker-mid` and `marker-end` put at the vertices of a path, a line, a polyline
//! or a polygon (an arrow's head, a chart's dots), each turned along it (`orient="auto"`).

use super::*;

/// A place where a shape's segments meet, and the ways they come and go there.
struct Vertex {
    at: V2,
    before: Option<V2>,
    after: Option<V2>,
}

/// Which marker a vertex takes: the shape's first, its last, or one between.
#[derive(Clone, Copy, PartialEq)]
enum Place {
    Start,
    Mid,
    End,
}

/// The way from `a` to `b`, None for the same place.
fn way(a: V2, b: V2) -> Option<V2> {
    let d = b - a;
    (d.x.abs() > 1e-6 || d.y.abs() > 1e-6).then_some(d)
}

/// For each point of a subpath, the last one before it that is elsewhere, and the first one after it (one pass each way: a
/// hundred thousand points may be at one place).
fn elsewhere(points: &[V2]) -> (Vec<Option<V2>>, Vec<Option<V2>>) {
    let (mut before, mut after) = (vec![None; points.len()], vec![None; points.len()]);
    for k in 1..points.len() {
        before[k] = way(points[k - 1], points[k]).map_or(before[k - 1], |_| Some(points[k - 1]));
    }
    for k in (1..points.len()).rev() {
        after[k - 1] = way(points[k - 1], points[k]).map_or(after[k], |_| Some(points[k]));
    }
    (before, after)
}

/// The vertices of a path's or a polygon's subpaths: `ends` where its segments end (a subpath, a point of it; past them, back at
/// its start).
fn vertices(paths: &[(Vec<V2>, bool)], ends: &[(usize, usize)]) -> Vec<Vertex> {
    let mut out: Vec<Vertex> = Vec::with_capacity(ends.len());
    // (Those of a subpath are together.)
    let mut of = (usize::MAX, (Vec::new(), Vec::new()));
    for &(s, k) in ends {
        let (points, closed) = &paths[s];
        let Some(&first) = points.first() else { continue };
        if of.0 != s {
            of = (s, elsewhere(points));
        }
        let (before, after) = &of.1;
        let last = points.len() - 1;
        // The way to the first point from the last one elsewhere: how a closed one comes back.
        let back = way(points[last], first).or_else(|| before[last].and_then(|p| way(p, first)));
        if k > last {
            // (Closed: the way back, then the first one again.)
            out.push(Vertex { at: first, before: back, after: after[0].and_then(|p| way(first, p)) });
            continue;
        }
        let at = points[k];
        out.push(Vertex {
            at,
            before: if k == 0 { back.filter(|_| *closed) } else { before[k].and_then(|p| way(p, at)) },
            after: after[k].and_then(|p| way(at, p)).or_else(|| way(at, first).filter(|_| *closed)),
        });
    }
    out
}

impl Vertex {
    /// How a marker turned along the shape is turned here, in degrees: between the way in and the way out.
    fn angle(&self) -> f32 {
        let of = |d: V2| d.y.atan2(d.x).to_degrees();
        match (self.before.map(of), self.after.map(of)) {
            (Some(a), Some(b)) => {
                let a = if (a - b).abs() > 180.0 { a + if a < b { 360.0 } else { -360.0 } } else { a };
                (a + b) / 2.0
            }
            (a, b) => a.or(b).unwrap_or(0.0),
        }
    }
}

impl Context<'_> {
    /// The vertices of `e`, the shapes that have markers: the first and the last where `ends_alone`, and no more than are drawn.
    fn vertices_of(&self, e: &Element, p: &[(String, String)], viewport: V2, scale: f32, ends_alone: bool) -> Vec<Vertex> {
        let few = |ends: &mut Vec<(usize, usize)>| {
            let most = if ends_alone { 1 } else { MOST_MARKERS };
            if ends.len() > most + 1 {
                ends.drain(most..ends.len() - 1);
            }
        };
        if e.name == "path" {
            let mut ends = Vec::new();
            let Some(data) = path_data(e, p) else { return Vec::new() };
            // (Finer than it is drawn: a curve's first piece is its way there.)
            let paths = parse_path_marked(data, scale * 16.0, Some(&mut ends));
            few(&mut ends);
            return vertices(&paths, &ends);
        }
        let Some(shape) = shape(e, p, viewport, scale) else { return Vec::new() };
        let mut ends: Vec<(usize, usize)> = (0..shape[0].0.len()).map(|k| (0, k)).collect();
        if shape[0].1 {
            ends.push((0, usize::MAX));
        }
        few(&mut ends);
        vertices(&shape, &ends)
    }

    /// The markers of `e`, whose paint is `paint`, each with what maps its units to the canvas (`local`: `e`'s).
    pub(crate) fn markers_of(&self, e: &Element, p: &[(String, String)], paint: &Paint, local: &M, viewport: V2) -> Vec<(&Element, M)> {
        let named = |k: usize| paint.markers[k].as_deref().and_then(url_reference).and_then(|(id, _)| self.ids.get(id)).copied().filter(|m| m.name == "marker");
        let each = [named(0), named(1), named(2)];
        if each.iter().all(Option::is_none) || !matches!(e.name.as_str(), "path" | "line" | "polyline" | "polygon") {
            return Vec::new();
        }
        let vertices = self.vertices_of(e, p, viewport, local.stretch(), each[Place::Mid as usize].is_none());
        let mut out = Vec::new();
        for (i, v) in vertices.iter().enumerate() {
            // (A path of one place has both.)
            for place in [Place::Start, Place::Mid, Place::End] {
                let here = match place {
                    Place::Start => i == 0,
                    Place::End => i + 1 == vertices.len(),
                    Place::Mid => i > 0 && i + 1 < vertices.len(),
                };
                if !here || out.len() >= MOST_MARKERS {
                    continue;
                }
                if let Some(marker) = each[place as usize]
                    && let Some(at) = self.marker_at(marker, v, place, paint, viewport)
                {
                    out.push((marker, at.then(local)));
                }
            }
        }
        out
    }

    /// What maps a marker's units to those of the shape it is on, at one of its vertices; None for one that shows nothing.
    fn marker_at(&self, marker: &Element, v: &Vertex, place: Place, paint: &Paint, viewport: V2) -> Option<M> {
        let [w, h] = self.marker_size(marker, viewport);
        let units = if marker.attr("markerUnits").map(str::trim) == Some("userSpaceOnUse") { 1.0 } else { paint.stroke_width };
        if !(w > 0.0 && h > 0.0 && units > 0.0) || view_box(marker).is_some_and(empty_view_box) {
            return None;
        }
        let degrees = match marker.attr("orient").map(str::trim).unwrap_or("0") {
            "auto" => v.angle(),
            "auto-start-reverse" => v.angle() + if place == Place::Start { 180.0 } else { 0.0 },
            said => parse_float(said).or_else(|| css_transform::angle(said)).unwrap_or(0.0) as f32,
        };
        let (fit, inner) = self.marker_fit(marker, w, h);
        // Its reference point: a length in its own units, a share of its view box, or a side of it.
        let at = |name: &str, low: &str, high: &str, from: f32, size: f32| match marker.attr(name).map(str::trim) {
            Some(side) if side == low => from,
            Some(side) if side == high => from + size,
            Some("center") => from + size / 2.0,
            Some(share) if share.ends_with('%') => number(Some(share)).map_or(0.0, |f| (f * f64::from(size)) as f32),
            said => length(said).unwrap_or(0.0) as f32,
        };
        let corner = view_box(marker).map_or(v2(0.0, 0.0), |b| v2(b[0] as f32, b[1] as f32));
        let reference = fit.apply(v2(at("refX", "left", "right", corner.x, inner.x), at("refY", "top", "bottom", corner.y, inner.y)));
        // (`M::rotation` goes half a turn either way.)
        let turn = degrees.rem_euclid(360.0);
        let turned = M::rotation((if turn > 180.0 { turn - 360.0 } else { turn }).to_radians(), v2(0.0, 0.0));
        Some(M::translation(-reference.x, -reference.y).then(&M::scale(units as f32, units as f32)).then(&turned).then(&M::translation(v.at.x, v.at.y)))
    }

    fn marker_size(&self, marker: &Element, viewport: V2) -> [f64; 2] {
        let one = |name: &str, of: f32| match marker.attr(name).map(str::trim) {
            Some(share) if share.ends_with('%') => number(Some(share)).map_or(3.0, |f| f * f64::from(of)),
            said => length(said).unwrap_or(3.0),
        };
        [one("markerWidth", viewport.x), one("markerHeight", viewport.y)]
    }

    /// Its view box in its viewport of `w`×`h`, and its viewport's size in the units of what it holds.
    fn marker_fit(&self, marker: &Element, w: f64, h: f64) -> (M, V2) {
        match view_box(marker).filter(|b| b[2] > 0.0 && b[3] > 0.0) {
            Some(b) => (pattern::fit(b, w, h, marker.attr("preserveAspectRatio")), v2(b[2] as f32, b[3] as f32)),
            None => (IDENTITY, v2(w as f32, h as f32)),
        }
    }

    /// Its viewport's corners, in its own units; None where what it holds may show past it.
    pub(crate) fn marker_box(&self, marker: &Element, viewport: V2) -> Option<[V2; 4]> {
        let p = properties(marker, self.rules);
        if matches!(get(&p, "overflow").or_else(|| marker.attr("overflow")).map(str::trim), Some("visible") | Some("auto")) {
            return None;
        }
        let [w, h] = self.marker_size(marker, viewport).map(|v| v as f32);
        Some([v2(0.0, 0.0), v2(w, 0.0), v2(w, h), v2(0.0, h)])
    }

    /// The box of what a marker shows, in its own units.
    pub(crate) fn marker_ink(&self, marker: &Element, viewport: V2, depth: u32) -> Option<[f32; 4]> {
        if let Some(corners) = self.marker_box(marker, viewport) {
            return Some([corners[0].x, corners[0].y, corners[2].x, corners[2].y]);
        }
        let [w, h] = self.marker_size(marker, viewport);
        let (fit, inner) = self.marker_fit(marker, w, h);
        let mut all: Option<[f32; 4]> = None;
        for child in &marker.children {
            if let Some(b) = self.child_bbox(child, inner, depth + 1).and_then(|b| through(&fit, b)) {
                all = Some(all.map_or(b, |a| [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]));
            }
        }
        all
    }

    /// Draws the markers of a shape.
    #[inline(never)]
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn draw_markers(&self, e: &Element, p: &[(String, String)], paint: &Paint, local: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) {
        // (What a marker holds may have markers: not without end.)
        if self.nesting.get() > 3 || self.drawn_depth.get() >= MAX_DRAWN_DEPTH {
            return;
        }
        for (marker, at) in self.markers_of(e, p, paint, local, viewport) {
            self.nesting.set(self.nesting.get() + 1);
            self.within_instance(|| self.draw_marker(marker, paint, &at, canvas, viewport, clip));
            self.nesting.set(self.nesting.get() - 1);
        }
    }

    fn draw_marker(&self, marker: &Element, of: &Paint, at: &M, canvas: &mut Canvas, viewport: V2, clip: Option<&Mask>) {
        if !self.instance() {
            return;
        }
        let own = match self.marker_box(marker, viewport) {
            Some(corners) => match self.cut_to(&corners, at, canvas, clip) {
                Some(own) => own,
                None => return,
            },
            None => None,
        };
        let clip = own.as_ref().or(clip);
        if clip.is_some_and(Mask::is_empty) {
            return;
        }
        let [w, h] = self.marker_size(marker, viewport);
        let (fit, inner) = self.marker_fit(marker, w, h);
        let mut paint = self.inherited_by(marker).with(&properties(marker, self.rules));
        paint.opacity *= of.opacity;
        // (`context-fill`, `context-stroke`: the shape's, SVG 2 §13.2.)
        paint.context = Some(std::sync::Arc::new([of.in_context(&of.fill), of.in_context(&of.stroke)]));
        let local = fit.then(at);
        for child in &marker.children {
            self.draw(child, &paint, &local, canvas, inner, 1, clip);
        }
    }
}

/// The most markers a shape is drawn with: a chart's line of more places shows them one over another.
const MOST_MARKERS: usize = 20_000;

#[cfg(test)]
mod tests {
    /// The colour at a place of a drawing of 100×100 px, its view box 0 0 50 50.
    fn at(content: &str, x: usize, y: usize) -> [u8; 4] {
        let rgba = crate::render(&format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 50 50'>{content}</svg>"), 100, 100).unwrap();
        let pixel: [u8; 4] = rgba[(y * 100 + x) * 4..][..4].try_into().unwrap();
        // (Nothing there has the colour of what is beside it.)
        if pixel[3] == 0 { [0; 4] } else { pixel }
    }
    const RED: [u8; 4] = [255, 0, 0, 255];
    const BLUE: [u8; 4] = [0, 0, 255, 255];

    /// A path of a hundred thousand points, most at one place, is read in one pass each way.
    #[test]
    fn many_vertices_at_one_place_are_read_once() {
        use super::vertices;
        use crate::{v2, V2};
        let mut points: Vec<V2> = vec![v2(0.0, 0.0), v2(10.0, 0.0)];
        points.extend(vec![v2(20.0, 0.0); 100_000]);
        points.push(v2(20.0, 10.0));
        let ends: Vec<(usize, usize)> = (0..points.len()).map(|k| (0, k)).collect();
        let all = vertices(&[(points.clone(), false)], &ends);
        assert_eq!([0, 1, 2, 50_000, 100_001, 100_002].map(|k: usize| all[k].angle()), [0.0, 0.0, 45.0, 45.0, 45.0, 90.0]);
        let closed = vertices(&[(points, true)], &[(0, 0), (0, usize::MAX)]);
        assert_eq!(closed[0].before.map(|d| (d.x, d.y)), Some((-20.0, -10.0)));
        assert_eq!(closed[1].after.map(|d| (d.x, d.y)), Some((10.0, 0.0)));
    }

    #[test]
    fn a_marker_is_drawn_at_the_vertices_it_is_for() {
        let dot = |more: &str| format!("<marker id='m' markerWidth='4' markerHeight='4' refX='2' refY='2' {more}><rect width='4' height='4' fill='red'/></marker>");
        let line = |more: &str, marks: &str| format!("{}<path d='M10 25H25H40' fill='none' stroke='blue' stroke-width='2' {marks}/>", dot(more));
        // Of the stroke's width, 4 times: 8 units a side.
        assert_eq!([(20, 44), (50, 44), (80, 44)].map(|(x, y)| at(&line("", "marker-end='url(#m)'"), x, y)), [[0; 4], [0; 4], RED]);
        assert_eq!([(20, 44), (50, 44), (80, 44)].map(|(x, y)| at(&line("", "marker-mid='url(#m)'"), x, y)), [[0; 4], RED, [0; 4]]);
        assert_eq!([(20, 44), (50, 44), (80, 44)].map(|(x, y)| at(&line("", "style='marker: url(#m)'"), x, y)), [RED; 3]);
        // In the shape's own units, smaller.
        assert_eq!(at(&line("markerUnits='userSpaceOnUse'", "marker-end='url(#m)'"), 80, 44), [0; 4]);
        assert_eq!(at(&line("markerUnits='userSpaceOnUse'", "marker-end='url(#m)'"), 80, 47), RED);
        // Turned along the path; cut to its box, or not.
        let bar = "<marker id='m' markerWidth='6' markerHeight='6' refX='1' refY='1' orient='auto'><rect width='6' height='2' fill='red'/></marker><path d='M25 10V40' stroke='blue' stroke-width='2' marker-end='url(#m)'/>";
        assert_eq!((at(bar, 50, 88), at(bar, 58, 80)), (RED, [0; 4]));
        // The colour of the line it is on.
        let same = dot("").replace("red", "context-stroke") + "<path d='M10 25H40' stroke='blue' stroke-width='2' marker-end='url(#m)'/>";
        assert_eq!(at(&same, 80, 44), BLUE);
        // One in itself, or in a circle of them, ends.
        assert_eq!(at("<marker id='m' overflow='visible'><path d='M0 0H9' stroke='red' marker-end='url(#m)'/></marker><path d='M10 25H40' stroke='blue' marker-end='url(#m)'/>", 4, 4), [0; 4]);
    }

    #[test]
    fn a_shape_is_painted_in_the_order_asked() {
        let shape = |more: &str| at(&format!("<rect x='10' y='10' width='30' height='30' fill='red' stroke='blue' stroke-width='10' {more}/>"), 24, 50);
        assert_eq!([shape(""), shape("paint-order='stroke'"), shape("style='paint-order: markers stroke'"), shape("paint-order='fill'")], [BLUE, RED, RED, BLUE]);
    }

    #[test]
    fn a_stroke_that_does_not_scale_keeps_its_width() {
        let line = |more: &str| at(&format!("<g transform='scale(5)'><path d='M1 5H9' stroke='red' stroke-width='2' {more}/></g>"), 50, 44);
        assert_eq!([line(""), line("vector-effect='non-scaling-stroke'")], [RED, [0; 4]]);
        assert_eq!(at("<g transform='scale(5)'><path d='M1 5H9' stroke='red' stroke-width='2' vector-effect='non-scaling-stroke'/></g>", 50, 50), RED);
    }

    #[test]
    fn a_switch_shows_the_first_that_may_be() {
        let first = |children: &str| at(&format!("<switch>{children}<rect width='50' height='50' fill='blue'/></switch>"), 50, 50);
        let red = |conditions: &str| first(&format!("<rect width='50' height='50' fill='red' {conditions}/>"));
        assert_eq!([red(""), red("systemLanguage='en-GB, zz'"), red("systemLanguage='zz'"), red("requiredExtensions='urn:none'")], [RED, RED, BLUE, BLUE]);
    }
}
