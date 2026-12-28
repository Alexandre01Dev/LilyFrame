//! What of a drawing is at a point (SVG 2 §13.5, `pointer-events`): the shape, the image or the words the pointer is on, the
//! last drawn first, by their fill and their stroke as they are laid out, inside every clip above them. A mask, an opacity
//! and a filter leave a shape where it is.

use super::{
    get, is_container, is_unrendered, points_bbox, properties, shape, used_at, Context, Element, Mask, Paint, Raster, M, V2, IDENTITY,
};

/// Whether a part of a shape takes the pointer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Takes {
    Never,
    /// Where it is painted, in whatever colour.
    Painted,
    Always,
}

/// `pointer-events`, inherited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pointer {
    /// Only what is not `visibility: hidden`.
    pub seen: bool,
    pub fill: Takes,
    pub stroke: Takes,
    /// `bounding-box`: anywhere in its box, a group's too.
    pub boxed: bool,
}

impl Pointer {
    pub const AUTO: Pointer = Pointer { seen: true, fill: Takes::Painted, stroke: Takes::Painted, boxed: false };

    pub fn of(value: &str) -> Option<Pointer> {
        use Takes::{Always, Never, Painted};
        let (seen, fill, stroke, boxed) = match value.trim().to_ascii_lowercase().as_str() {
            "auto" | "visiblepainted" => (true, Painted, Painted, false),
            "visiblefill" => (true, Always, Never, false),
            "visiblestroke" => (true, Never, Always, false),
            "visible" => (true, Always, Always, false),
            "painted" => (false, Painted, Painted, false),
            "fill" => (false, Always, Never, false),
            "stroke" => (false, Never, Always, false),
            "all" => (false, Always, Always, false),
            "none" => (false, Never, Never, false),
            "bounding-box" => (false, Never, Never, true),
            _ => return None,
        };
        Some(Pointer { seen, fill, stroke, boxed })
    }

    fn takes_nothing(self) -> bool {
        self.fill == Takes::Never && self.stroke == Takes::Never && !self.boxed
    }

    fn takes(what: Takes, paint: &str) -> bool {
        what == Takes::Always || what == Takes::Painted && paint.trim() != "none"
    }

    /// Whether the characters of a text do, painted with `paint`.
    pub fn takes_words(self, paint: &Paint) -> bool {
        (paint.visible || !self.seen) && (self.boxed || Pointer::takes(self.fill, &paint.fill) || Pointer::takes(self.stroke, &paint.stroke))
    }
}

/// Whether `contours` hold a point, by the winding rule or by the even-odd one.
fn holds(contours: &[Vec<V2>], even_odd: bool, at: V2) -> bool {
    let (mut winding, mut crossed) = (0i32, false);
    for c in contours {
        let Some(mut a) = c.last().copied() else { continue };
        for &b in c {
            if (a.y <= at.y) != (b.y <= at.y) && at.x < a.x + (at.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                winding += if b.y > a.y { 1 } else { -1 };
                crossed = !crossed;
            }
            a = b;
        }
    }
    if even_odd { crossed } else { winding != 0 }
}

/// Whether a box drawn in `m` holds a point.
pub(crate) fn boxed(b: [f32; 4], m: &M, at: V2) -> bool {
    let corners = [V2 { x: b[0], y: b[1] }, V2 { x: b[2], y: b[1] }, V2 { x: b[2], y: b[3] }, V2 { x: b[0], y: b[3] }];
    holds(&[corners.iter().map(|&c| m.apply(c)).collect()], false, at)
}

/// What is asked: a point, in the space the transformations go to.
#[derive(Clone, Copy)]
struct Asked {
    at: V2,
    viewport: V2,
    depth: u32,
}

impl Context<'_> {
    /// The element of the drawing at a point of the space `transform` takes `root`'s to.
    pub(crate) fn hit<'e>(&'e self, root: &'e Element, transform: &M, viewport: V2, at: V2) -> Option<&'e Element> {
        self.hit_in(root, &Paint::initial(), transform, Asked { at, viewport, depth: 0 })
    }

    /// (As `draw` goes, `ink_of` too, the last child first.)
    fn hit_in<'e>(&'e self, e: &'e Element, inherited: &Paint, transform: &M, asked: Asked) -> Option<&'e Element> {
        let name = e.name.as_str();
        let Asked { at, viewport, depth } = asked;
        if !self.instance() || is_unrendered(name) {
            return None;
        }
        let p = properties(e, self.rules);
        if get(&p, "display").map(str::trim) == Some("none") {
            return None;
        }
        let paint = inherited.with(&p);
        let mut local = match self.own_transform(e, &p, paint.font_size, viewport, || self.object_bbox(e, viewport, depth)) {
            Some(own) => own.then(transform),
            None => *transform,
        };
        if name == "use" {
            local = used_at(e).then(&local);
        }
        // (Its clip on one pixel, the point in its middle.)
        if get(&p, "clip-path").is_some_and(|v| v.trim() != "none") {
            let there = local.then(&M::translation(0.5 - at.x, 0.5 - at.y));
            if self.clip_within(&p, e, &there, viewport, &mut Raster::new(1, 1), None, depth).is_some_and(|m: Mask| m.at(0, 0) < 0.5) {
                return None;
            }
        }
        if name == "use" {
            let target = self.used(e)?;
            if depth > 16 {
                return None;
            }
            // (What it draws is its own: the pointer is on the `use`.)
            return self.within_instance(|| {
                let deeper = Asked { depth: depth + 1, ..asked };
                if target.name != "symbol" && target.name != "svg" {
                    return self.hit_in(target, &paint, &local, deeper);
                }
                let (fit, inner) = self.used_viewport(e, target, viewport)?;
                let own = paint.with(&properties(target, self.rules));
                self.hits(&target.children, &own, &fit.then(&local), Asked { viewport: inner, ..deeper })
            })
            .map(|_| e);
        }
        if is_container(name) {
            let found = if name != "svg" || std::ptr::eq(e, self.root) {
                self.hits(self.shown(e), &paint, &local, asked)
            } else {
                let (fit, inner, corners) = self.viewport_of(e, &p, viewport)?;
                if corners.is_some_and(|corners| !holds(&[corners.iter().map(|&c| local.apply(c)).collect()], false, at)) {
                    return None;
                }
                self.hits(&e.children, &paint, &fit.then(&local), Asked { viewport: inner, ..asked })
            };
            let whole = || paint.pointer.boxed && !std::ptr::eq(e, self.root) && self.object_bbox(e, viewport, depth).is_some_and(|b| boxed(b, &local, at));
            return found.or_else(|| whole().then_some(e));
        }
        if name == "text" {
            return self.words_at(e, &paint, &local, viewport, at);
        }
        if paint.pointer.takes_nothing() || paint.pointer.seen && !paint.visible {
            return None;
        }
        if name == "image" {
            let b = self.image_area(e, viewport)?;
            return boxed(b, &local, at).then_some(e);
        }
        self.shape_at(e, &p, &paint, &local, viewport, at).then_some(e)
    }

    fn hits<'e>(&'e self, children: &'e [Element], paint: &Paint, local: &M, asked: Asked) -> Option<&'e Element> {
        let level = self.drawn_depth.get();
        if level >= super::MAX_DRAWN_DEPTH {
            return None;
        }
        self.drawn_depth.set(level + 1);
        let found = children.iter().rev().find_map(|child| self.hit_in(child, paint, local, asked));
        self.drawn_depth.set(level);
        found
    }

    #[inline(never)]
    fn shape_at(&self, e: &Element, p: &[(String, String)], paint: &Paint, local: &M, viewport: V2, at: V2) -> bool {
        let Some(shape) = shape(e, p, viewport, local.stretch()) else { return false };
        let drawn: super::Shape = shape.iter().map(|(points, closed)| (points.iter().map(|&p| local.apply(p)).collect(), *closed)).collect();
        // (Most are elsewhere: their box first, with what a stroke may add to it.)
        let Some(b) = points_bbox(&drawn) else { return false };
        let within = |reach: f32| at.x >= b[0] - reach && at.y >= b[1] - reach && at.x <= b[2] + reach && at.y <= b[3] + reach;
        let pointer = paint.pointer;
        if within(0.0) {
            if pointer.boxed {
                return true;
            }
            if e.name != "line" && Pointer::takes(pointer.fill, &paint.fill) {
                let contours: Vec<Vec<V2>> = drawn.into_iter().map(|(points, _)| points).filter(|c| c.len() >= 3).collect();
                if holds(&contours, paint.even_odd, at) {
                    return true;
                }
            }
        }
        if paint.stroke_width <= 0.0 || !Pointer::takes(pointer.stroke, &paint.stroke) {
            return false;
        }
        let reach = (paint.stroke_width / 2.0 * paint.miter_limit.max(std::f64::consts::SQRT_2)) as f32 * if paint.fixed_stroke { 1.0 } else { local.stretch() };
        within(reach) && holds(&self.stroke_outline(e, &shape, paint, local), false, at)
    }
}

/// The element of an svg at a point of the box it is drawn in, of `width`×`height` CSS pixels: its place among the
/// drawing's elements, in their order in the text (the svg's own is 0). None where none of what it draws is.
pub fn part_at(svg: &str, width: f64, height: f64, x: f64, y: f64) -> Option<usize> {
    let root = super::load(svg)?;
    let (fit, viewport) = super::box_fit(&root, width, height)?;
    let (rules, ids) = (super::rules(&root), super::ids(&root));
    let context = Context::new(&root, &rules, &ids, (0, 0), 0..0, 0);
    let found = context.hit(&root, &IDENTITY.then(&fit), viewport, V2 { x: x as f32, y: y as f32 })?;
    let mut all = Vec::new();
    root.descendants(&mut all);
    all.iter().position(|e| std::ptr::eq(*e, found)).map(|k| k + 1)
}

/// How many elements an svg's text has, its own counted.
pub fn part_count(svg: &str) -> usize {
    let Some(root) = super::load(svg) else { return 0 };
    let mut all = Vec::new();
    root.descendants(&mut all);
    all.len() + 1
}

#[cfg(test)]
mod tests {
    use super::part_at;

    fn at(content: &str, x: f64, y: f64) -> Option<usize> {
        part_at(&format!("<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 50 50'>{content}</svg>"), 100.0, 100.0, x, y)
    }

    #[test]
    fn the_last_shape_drawn_at_a_point_is_the_pointers() {
        let two = "<rect width='30' height='30' fill='red'/><circle cx='30' cy='30' r='10' fill='blue'/>";
        assert_eq!(at(two, 20.0, 20.0), Some(1));
        assert_eq!(at(two, 55.0, 55.0), Some(2));
        assert_eq!(at(two, 95.0, 5.0), None);
        // In groups, moved, used, in an svg of its own.
        assert_eq!(at("<g transform='translate(20)'><rect width='10' height='10'/></g>", 50.0, 10.0), Some(2));
        assert_eq!(at("<defs><rect id='r' width='10' height='10'/></defs><use href='#r' x='20'/>", 50.0, 10.0), Some(3));
        assert_eq!(at("<svg x='20' width='10' height='10' viewBox='0 0 1 1'><path d='M0 0h1v1z'/></svg>", 58.0, 5.0), Some(2));
        assert_eq!(at("<svg x='20' width='10' height='10' viewBox='0 0 1 1'><path d='M0 0h1v1z'/></svg>", 42.0, 15.0), None);
    }

    #[test]
    fn pointer_events_say_what_of_a_shape_takes_it() {
        let ring = |more: &str| at(&format!("<circle cx='25' cy='25' r='20' fill='none' stroke='red' stroke-width='4' {more}/>"), 50.0, 50.0);
        assert_eq!(ring(""), None);
        assert_eq!(ring("pointer-events='all'"), Some(1));
        assert_eq!(ring("pointer-events='visibleFill'"), Some(1));
        assert_eq!(ring("pointer-events='visibleStroke'"), None);
        assert_eq!(ring("pointer-events='bounding-box'"), Some(1));
        let edge = |more: &str| at(&format!("<circle cx='25' cy='25' r='20' fill='none' stroke='red' stroke-width='4' {more}/>"), 88.0, 50.0);
        assert_eq!(edge(""), Some(1));
        assert_eq!(edge("pointer-events='none'"), None);
        assert_eq!(edge("pointer-events='fill'"), Some(1), "half its stroke is over its fill");
        assert_eq!(edge("visibility='hidden'"), None);
        assert_eq!(edge("visibility='hidden' pointer-events='painted'"), Some(1));
        assert_eq!(edge("opacity='0'"), Some(1));
        // A line, wider than it is drawn for who points at it.
        let line = |more: &str| at(&format!("<path d='M5 25H45' fill='none' stroke='red' {more}/>"), 50.0, 54.0);
        assert_eq!(line(""), None);
        assert_eq!(line("stroke-width='6'"), Some(1));
        assert_eq!(line("stroke-width='6' stroke='none' pointer-events='stroke'"), Some(1));
        // Inherited; a hole.
        assert_eq!(at("<g pointer-events='none'><rect width='50' height='50'/></g>", 50.0, 50.0), None);
        assert_eq!(at("<g pointer-events='none'><rect width='50' height='50' pointer-events='auto'/></g>", 50.0, 50.0), Some(2));
        assert_eq!(at("<path fill-rule='evenodd' d='M0 0H50V50H0zM10 10H40V40H10z'/>", 50.0, 50.0), None);
    }

    #[test]
    fn what_a_clip_leaves_out_is_not_there() {
        let clipped = "<clipPath id='c'><circle cx='25' cy='25' r='10'/></clipPath><rect width='50' height='50' clip-path='url(#c)'/>";
        assert_eq!(at(clipped, 50.0, 50.0), Some(3));
        assert_eq!(at(clipped, 10.0, 10.0), None);
        // (A mask leaves it.)
        assert_eq!(at("<mask id='m'/><rect width='50' height='50' mask='url(#m)'/>", 10.0, 10.0), Some(2));
    }

    #[test]
    fn the_words_of_a_text_are_its_cells() {
        let text = "<text x='5' y='30' font-size='20'>ab<tspan>cd</tspan></text>";
        assert_eq!(at(text, 14.0, 50.0), Some(1));
        assert_eq!(at(text, 62.0, 50.0), Some(2));
        assert_eq!(at(text, 14.0, 90.0), None);
    }
}
