//! What a drawing paints, as a box (Blink's visual rects): its shapes through every transformation and view box above them,
//! their strokes, its texts' glyphs, its filters' regions, less what the viewports of its nested svgs and its clip paths
//! cut. It says how far a drawing whose overflow is visible reaches (`overflow_area`): never less than what is painted, a
//! little more where a bound is enough (a path's corners, mitred or not; a clip path's box, whatever its shape).

use super::{
    get, is_container, is_unrendered, points_bbox, properties, shape, solid, stroke, through, url_reference, used_at, Context, Element, Paint, M, V2,
};

type Area = [f32; 4];

fn joined(a: Option<Area>, b: Option<Area>) -> Option<Area> {
    match (a, b) {
        (Some(a), Some(b)) => Some([a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]),
        (a, b) => a.or(b),
    }
}

/// What of `b` is in `clip` (None: no clip); None when nothing is.
fn cut(b: Area, clip: Option<Area>) -> Option<Area> {
    let Some(c) = clip else { return Some(b) };
    let b = [b[0].max(c[0]), b[1].max(c[1]), b[2].min(c[2]), b[3].min(c[3])];
    (b[2] >= b[0] && b[3] >= b[1]).then_some(b)
}

/// The box of what is in both; an empty one (nothing is drawn) where there is nothing.
fn within(a: Area, clip: Option<Area>) -> Option<Area> {
    Some(cut(a, clip).unwrap_or([f32::MAX, f32::MAX, f32::MIN, f32::MIN]))
}

impl Context<'_> {
    /// What `root` paints, in the space `transform` maps its user space of `viewport`'s size to; None when it paints nothing.
    pub(crate) fn ink(&self, root: &Element, transform: &M, viewport: V2) -> Option<Area> {
        self.ink_of(root, &Paint::initial(), transform, viewport, None, 0)
    }

    /// (As `draw` goes: the same transformations, the same viewports, `depth` a use or an instance deeper as there.)
    fn ink_of(&self, e: &Element, inherited: &Paint, transform: &M, viewport: V2, clip: Option<Area>, depth: u32) -> Option<Area> {
        let name = e.name.as_str();
        if !self.instance() || is_unrendered(name) {
            return None;
        }
        let p = properties(e, self.rules);
        if get(&p, "display").map(str::trim) == Some("none") {
            return None;
        }
        let paint = inherited.with(&p);
        if paint.opacity <= 0.0 {
            return None;
        }
        let mut local = match self.own_transform(e, &p, paint.font_size, viewport, || self.object_bbox(e, viewport, depth)) {
            Some(own) => own.then(transform),
            None => *transform,
        };
        if name == "use" {
            local = used_at(e).then(&local);
        }
        let clip = match get(&p, "clip-path").and_then(|value| self.clip_box(value.trim(), e, &local, viewport, depth)) {
            Some(b) => within(b, clip),
            None => clip,
        };
        // A filter paints in its region alone, whatever its element is.
        if let Some(value) = get(&p, "filter").map(str::trim).filter(|v| *v != "none")
            && let Some(f) = url_reference(value).and_then(|(id, _)| self.ids.get(id)).filter(|f| f.name == "filter")
        {
            let [x, y, w, h] = super::filter::filter_region(f, self.object_bbox(e, viewport, depth), viewport)?;
            return cut(through(&local, [x as f32, y as f32, (x + w) as f32, (y + h) as f32])?, clip);
        }
        if name == "use" {
            let target = self.used(e)?;
            if depth > 16 {
                return None;
            }
            return self.within_instance(|| {
                if target.name != "symbol" && target.name != "svg" {
                    return self.ink_of(target, &paint, &local, viewport, clip, depth + 1);
                }
                let (fit, inner) = self.used_viewport(e, target, viewport)?;
                let (at, own) = (fit.then(&local), paint.with(&properties(target, self.rules)));
                self.inks(&target.children, &own, &at, inner, clip, depth + 1)
            });
        }
        if is_container(name) {
            if name != "svg" || std::ptr::eq(e, self.root) {
                return self.inks(self.shown(e), &paint, &local, viewport, clip, depth);
            }
            let (fit, inner, corners) = self.viewport_of(e, &p, viewport)?;
            let clip = match corners {
                Some(corners) => within(points_bbox(&vec![(corners.iter().map(|&c| local.apply(c)).collect(), true)])?, clip),
                None => clip,
            };
            return self.inks(&e.children, &paint, &fit.then(&local), inner, clip, depth);
        }
        if !paint.visible && name != "text" {
            return None;
        }
        // How far its stroke reaches on each side: half its width, further at a square cap and at a mitred corner.
        let stroked = paint.stroke_width > 0.0 && (solid(&paint.stroke, &paint.color).is_some() || paint.stroke.trim().starts_with("url("));
        let corner = match (name, paint.join) {
            ("circle" | "ellipse", _) => 1.0,
            ("path" | "polygon" | "polyline", stroke::Join::Miter) => paint.miter_limit.max(std::f64::consts::SQRT_2),
            _ => std::f64::consts::SQRT_2,
        };
        let reach = if stroked { (paint.stroke_width / 2.0 * corner) as f32 * if paint.fixed_stroke { 1.0 } else { local.stretch() } } else { 0.0 };
        let b = if name == "text" {
            // (A glyph may reach a little out of its cell: an accent, a slanted letter.)
            let b = self.text_bbox(e, &paint, viewport)?;
            let around = (paint.font_size / 4.0) as f32;
            through(&local, [b[0] - around, b[1] - around, b[2] + around, b[3] + around])?
        } else {
            let points = shape(e, &p, viewport, 1.0)?;
            points_bbox(&points.into_iter().map(|(points, closed)| (points.into_iter().map(|p| local.apply(p)).collect(), closed)).collect())?
        };
        let mut all = Some([b[0] - reach, b[1] - reach, b[2] + reach, b[3] + reach]);
        for (marker, at) in self.markers_of(e, &p, &paint, &local, viewport) {
            all = joined(all, self.marker_ink(marker, viewport, depth).and_then(|b| through(&at, b)));
        }
        cut(all?, clip)
    }

    fn inks(&self, children: &[Element], paint: &Paint, local: &M, viewport: V2, clip: Option<Area>, depth: u32) -> Option<Area> {
        let level = self.drawn_depth.get();
        if level >= super::MAX_DRAWN_DEPTH {
            return None;
        }
        self.drawn_depth.set(level + 1);
        let mut all = None;
        for child in children {
            all = joined(all, self.ink_of(child, paint, local, viewport, clip, depth));
        }
        self.drawn_depth.set(level);
        all
    }

    /// What each element at `paths` (their places from `e` down, `e` the root or a group) paints, added to `out`; false when
    /// it cannot be told by itself: a group around one is faded, cut or mixed as a whole, or placed by what it holds.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn inks_at(&self, e: &Element, inherited: &Paint, transform: &M, viewport: V2, level: usize, paths: &[&[usize]], out: &mut Vec<Area>) -> bool {
        let p = properties(e, self.rules);
        if get(&p, "display").map(str::trim) == Some("none") {
            return true;
        }
        let apart = |name: &str, plain: &str| get(&p, name).is_some_and(|value| value.trim() != plain);
        if apart("opacity", "1") || apart("clip-path", "none") || apart("filter", "none") || apart("mask", "none") {
            return false;
        }
        let paint = inherited.with(&p);
        let held = std::cell::Cell::new(false);
        let own = self.own_transform(e, &p, paint.font_size, viewport, || {
            held.set(true);
            self.object_bbox(e, viewport, 0)
        });
        if held.get() {
            return false;
        }
        let local = own.map_or(*transform, |own| own.then(transform));
        let mut at = 0;
        while at < paths.len() {
            // (Those of one child follow one another.)
            let Some(&i) = paths[at].get(level) else { return false };
            let end = at + paths[at..].iter().take_while(|path| path.get(level) == Some(&i)).count();
            let Some(child) = e.children.get(i) else { return false };
            if paths[at].len() == level + 1 {
                if let Some(b) = self.ink_of(child, &paint, &local, viewport, None, 0) {
                    // (A text's letters may reach out of its cells: a line of it more on each side.)
                    let mut inside = vec![child];
                    child.descendants(&mut inside);
                    let more = if inside.iter().any(|e| matches!(e.name.as_str(), "text" | "use" | "foreignObject")) { (b[3] - b[1]).abs() } else { 0.0 };
                    out.push([b[0] - more, b[1] - more, b[2] + more, b[3] + more]);
                }
            } else if !self.inks_at(child, &paint, &local, viewport, level + 1, &paths[at..end], out) {
                return false;
            }
            at = end;
        }
        true
    }

    /// The box of the clip path `value` names, on `e` drawn in `local`; None when it names none (nothing is known of it).
    fn clip_box(&self, value: &str, e: &Element, local: &M, viewport: V2, depth: u32) -> Option<Area> {
        let (id, _) = url_reference(value)?;
        let &clip = self.ids.get(id).filter(|c| c.name == "clipPath" && depth <= 16)?;
        const NOTHING: Area = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
        let cp = properties(clip, self.rules);
        let mut space = match self.own_transform(clip, &cp, 16.0, viewport, || None) {
            Some(own) => own.then(local),
            None => *local,
        };
        if clip.attr("clipPathUnits").map(str::trim) == Some("objectBoundingBox") {
            let Some(b) = self.object_bbox(e, viewport, depth) else { return Some(NOTHING) };
            space = M::new(b[2] - b[0], 0.0, 0.0, b[3] - b[1], b[0], b[1]).then(&space);
        }
        let mut all = None;
        self.within_instance(|| {
            for child in &clip.children {
                all = joined(all, self.child_bbox(child, viewport, depth + 1).and_then(|b| through(&space, b)));
            }
        });
        Some(all.unwrap_or(NOTHING))
    }
}

#[cfg(test)]
mod tests {
    use crate::overflow_area;

    /// The area a drawing of 100×100 px, its view box 0 0 50 50, takes.
    fn area(content: &str) -> Option<[f64; 4]> {
        overflow_area(&format!("<svg xmlns='http://www.w3.org/2000/svg' overflow='visible' viewBox='0 0 50 50'>{content}</svg>"), 100.0, 100.0)
    }

    /// A drawing with a view box reaches past its box as one without does: it was cut there, whatever its overflow.
    #[test]
    fn a_drawing_with_a_view_box_reaches_past_its_box() {
        // Two pixels a unit; a pixel around for the antialiasing.
        assert_eq!(area("<rect x='60' y='10' width='10' height='10'/>"), Some([0.0, 0.0, 141.0, 100.0]));
        assert_eq!(area("<rect x='-20' y='-5' width='10' height='10'/>"), Some([-41.0, -11.0, 100.0, 100.0]));
        assert_eq!(area("<rect x='10' y='10' width='40' height='40'/>"), None);
        // Moved by an attribute, by CSS, by a group above, by a nested svg's place.
        for moved in [
            "<rect transform='translate(60 10)' width='10' height='10'/>",
            "<rect style='transform:translate(60px,20%)' width='10' height='10'/>",
            "<rect style='translate:60px 10px' width='10' height='10'/>",
            "<g transform='translate(50)'><rect style='transform:translate(10px,10px)' width='10' height='10'/></g>",
            "<svg x='60' y='10' width='10' height='10' viewBox='0 0 2 2'><rect width='2' height='2'/></svg>",
            "<rect style='x:60px;y:10px' width='10' height='10'/>",
        ] {
            assert_eq!(area(moved), Some([0.0, 0.0, 141.0, 100.0]), "{moved}");
        }
    }

    #[test]
    fn what_is_cut_or_not_painted_does_not_count() {
        for none in [
            "<svg width='10' height='10'><rect x='60' y='9' width='10' height='10'/></svg>",
            "<clipPath id='c'><rect width='50' height='50'/></clipPath><g clip-path='url(#c)'><rect x='60' y='9' width='10' height='10'/></g>",
            "<rect x='60' y='9' width='10' height='10' display='none'/>",
            "<rect x='60' y='9' width='10' height='10' visibility='hidden'/>",
            "<g opacity='0'><rect x='60' y='9' width='10' height='10'/></g>",
            "<defs><rect id='r' x='60' y='9' width='10' height='10'/></defs>",
        ] {
            assert_eq!(area(none), None, "{none}");
        }
        assert_eq!(area("<svg overflow='visible' width='10' height='10'><rect x='60' y='9' width='10' height='10'/></svg>"), Some([0.0, 0.0, 141.0, 100.0]));
        assert_eq!(area("<defs><rect id='r' width='10' height='10'/></defs><use href='#r' x='60' y='9'/>"), Some([0.0, 0.0, 141.0, 100.0]));
    }

    #[test]
    fn a_stroke_a_text_and_a_filter_reach_further_than_the_shape() {
        // A stroke of 4 units on a circle: 2 more on each side, 4 px.
        assert_eq!(area("<circle cx='45' cy='25' r='5' stroke='red' stroke-width='4'/>"), Some([0.0, 0.0, 105.0, 100.0]));
        assert_eq!(area("<circle cx='45' cy='25' r='5' stroke='none' stroke-width='4'/>"), None);
        // The stroke of a scaled group is scaled with it.
        assert_eq!(area("<g transform='scale(5)'><circle cx='9' cy='5' r='1' stroke='red' stroke-width='.8'/></g>"), Some([0.0, 0.0, 105.0, 100.0]));
        // A filter's region: a tenth of the box around it, or its own.
        assert_eq!(area("<filter id='f'/><rect x='30' y='10' width='20' height='20' filter='url(#f)'/>"), Some([0.0, 0.0, 105.0, 100.0]));
        let wide = "<filter id='f' x='-1' y='-1' width='3' height='3'><feOffset dx='10'/></filter><rect x='30' y='20' width='10' height='10' filter='url(#f)'/>";
        assert_eq!(area(wide), None);
        assert!(area("<text x='60' y='20' font-size='10'>frog</text>").is_some_and(|a| a[2] > 140.0 && a[3] == 100.0));
        assert!(area("<text x='5' y='20' font-size='4'>a</text>").is_none());
    }

    /// As deep as drawing goes, on a thread's stack, and no deeper.
    #[test]
    fn a_deep_drawing_is_measured() {
        let deep = |n: usize| format!("{}<rect x='60' y='9' width='10' height='10'/>{}", "<g transform='translate(0)'>".repeat(n), "</g>".repeat(n));
        assert_eq!(area(&deep(200)), Some([0.0, 0.0, 141.0, 100.0]));
        assert_eq!(area(&deep(400)), None);
    }

    /// The preserveAspectRatio places the drawing in its box: what a `slice` leaves out of it is past it.
    #[test]
    fn a_slice_shows_what_it_leaves_out() {
        let slice = "<svg xmlns='http://www.w3.org/2000/svg' overflow='visible' viewBox='0 0 50 50' preserveAspectRatio='xMidYMid slice'><rect width='50' height='50'/></svg>";
        assert_eq!(overflow_area(slice, 200.0, 100.0), Some([-1.0, -51.0, 201.0, 151.0]));
        assert_eq!(overflow_area(&slice.replace("slice", "meet"), 200.0, 100.0), None);
    }
}
