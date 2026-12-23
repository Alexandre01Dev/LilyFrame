//! CSS Scroll Snap 1: where a scroll container comes to rest. The compiler gives what the boxes declare
//! (`lilyframe_compiler::node::ScrollSnap`); the view finds the place once the page is laid out, again when a layout
//! moved its boxes, and once a scroll of the user or of a script is over. The core only reads the offset. A page without
//! `scroll-snap-type` asks one list whether it is empty.
//!
//! The rules are those Chromium 152 answers with (probed on some 150 small boxes):
//! - a box is a candidate along an axis where the snapport shows it across the other axis, as that one is scrolled;
//! - one that covers the snapport is where it is as long as it does, else at the nearest offset where it does;
//! - by proximity, a candidate less than a third of the snapport away;
//! - of two boxes that are not seen together, the one down the page is kept;
//! - with none on either axis, the nearest down the page of the boxes aligned along both.
//!
//! Limit: a trackpad's momentum runs to its end before the container rests. Chromium aims it at the snap position from its
//! first event; how it foresees the momentum's end could not be measured without a trackpad's events. (A finger's fling on
//! a touch screen, measured: aimed at once, each 16 ms 0.92 times as far as the one before.)
use std::time::{Duration, Instant};

use lilyframe_compiler::node::{ScrollSnap, SnapAlign};

use crate::scroll::ScrollAnimation;
use crate::view::View;

/// How long a container's offset has not changed when its scroll is over.
const AT_REST: Duration = Duration::from_millis(100);
/// The boxes looked at in a container, and the containers in a page: past them, none snaps.
const MOST_AREAS: usize = 4096;
const MOST_CONTAINERS: usize = 1024;

/// The page's snap containers and what its scrolls ask of them.
#[derive(Default)]
pub(crate) struct Snapping {
    /// As found at a `View::subtrees_version`.
    found: Option<u64>,
    containers: Vec<Container>,
    /// A script scrolled, or a link: the container rests at once.
    pub(crate) at_once: bool,
    /// The last scroll of the user was by a notch or a key: it goes on in its direction.
    pub(crate) directed: bool,
    /// A container is on its way to where it rests: the window is drawn again.
    pub(crate) gliding: bool,
}

struct Container {
    node: usize,
    /// The node that declares it: itself, but for the window, whose scrolls the root element declares.
    of: usize,
    /// The boxes it captures, in tree order.
    areas: Vec<usize>,
    /// Where it rests, None before its first layout, and the boxes it rests at along x and y.
    at: Option<[f64; 2]>,
    targets: [Option<usize>; 2],
    /// The layout it rested in.
    geometry: u64,
    /// Where it was last seen on its way, and since when.
    seen: ([f64; 2], Instant),
    glide: Option<Glide>,
}

/// A container's way to where it rests once a scroll of the user is over, as Chromium 152 goes there (measured): the
/// curve and the duration of a notch of the wheel over that distance (0.2 s up to 120 px, 0.15 s for 300), from where
/// it was let go. Another scroll, whoever's, takes the container from it.
struct Glide {
    along: [ScrollAnimation; 2],
    /// The offset it last gave the container.
    last: [f64; 2],
}

/// A scroll container's snapport and offset, along x and y.
struct Port {
    /// Its padding box, less its bars, where it is drawn, and how much larger than laid out.
    from: [f64; 2],
    size: [f64; 2],
    scale: [f64; 2],
    /// scroll-padding, at its start and its end.
    padding: [[f64; 2]; 2],
    at: [f64; 2],
    least: [f64; 2],
    most: [f64; 2],
}

impl Port {
    /// The snapport's size.
    fn inner(&self, axis: usize) -> f64 {
        self.size[axis] - self.padding[axis][0] - self.padding[axis][1]
    }
}

/// A box along x and y, in offsets of its container.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Area {
    node: usize,
    /// The offset it is aligned at, and those where it covers the snapport.
    aligned: [Option<f64>; 2],
    covers: [Option<(f64, f64)>; 2],
    /// The offsets at which the snapport shows it.
    shown: [(f64, f64); 2],
    always: bool,
}

/// What a container is asked: where it is, how far along each axis it may go to snap, where from (a directed scroll).
struct Search {
    axes: [bool; 2],
    at: [f64; 2],
    least: [f64; 2],
    most: [f64; 2],
    reach: [f64; 2],
    from: Option<[f64; 2]>,
}

impl Search {
    /// An area's offset along an axis: where it is while it covers the snapport.
    fn place(&self, area: &Area, axis: usize) -> Option<f64> {
        let aligned = area.aligned[axis]?;
        let place = match area.covers[axis] {
            Some((first, last)) => self.at[axis].clamp(first, last),
            None => aligned,
        };
        Some(place.clamp(self.least[axis], self.most[axis]))
    }

    fn shown(&self, area: &Area, axis: usize, offset: f64) -> bool {
        let (first, last) = area.shown[axis];
        // (Within what the container scrolls.)
        first.clamp(self.least[axis], self.most[axis]) <= offset && offset <= last.clamp(self.least[axis], self.most[axis])
    }

    /// The nearest area along an axis, the container at `across` along the other.
    fn nearest(&self, areas: &[Area], axis: usize, across: f64) -> Option<(f64, usize)> {
        let candidates = || {
            areas.iter().filter(|a| self.shown(a, 1 - axis, across)).filter_map(|a| Some((self.place(a, axis)?, a.node, a.always)))
        };
        let least = |all: &mut dyn Iterator<Item = (f64, usize, bool)>, to: f64| {
            let mut best: Option<(f64, usize)> = None;
            for (place, node, _) in all {
                let far = (place - to).abs();
                if far < self.reach[axis] && best.is_none_or(|(b, _)| far < (b - to).abs()) {
                    best = Some((place, node));
                }
            }
            best
        };
        let to = self.at[axis];
        if let Some(from) = self.from.map(|f| f[axis]).filter(|&from| from != to) {
            let ahead = |place: f64| (place - from) * (to - from) > 0.0;
            // The first box on the way it may not pass, else the nearest ahead.
            let passed = |place: f64| ahead(place) && (place - from).abs() < (to - from).abs();
            if let Some(stop) = least(&mut candidates().filter(|c| c.2 && passed(c.0)), from).or_else(|| least(&mut candidates().filter(|c| ahead(c.0)), to)) {
                return Some(stop);
            }
        }
        least(&mut candidates(), to)
    }

    /// Where it rests along x and y, and at which boxes.
    fn rest(&self, areas: &[Area]) -> [Option<(f64, usize)>; 2] {
        let within = |axis: usize| self.at[axis].clamp(self.least[axis], self.most[axis]);
        let along = |axis: usize| if self.axes[axis] { self.nearest(areas, axis, within(1 - axis)) } else { None };
        let (x, y) = (along(0), along(1));
        match (x, y) {
            // Of the boxes aligned along both, the nearest down the page, near enough along both.
            (None, None) if self.axes == [true; 2] => {
                let mut best: Option<([f64; 2], usize)> = None;
                for area in areas {
                    let [Some(x), Some(y)] = area.aligned else { continue };
                    let to = [x.clamp(self.least[0], self.most[0]), y.clamp(self.least[1], self.most[1])];
                    let far = |to: &[f64; 2], axis: usize| (to[axis] - self.at[axis]).abs();
                    if far(&to, 0) < self.reach[0] && far(&to, 1) < self.reach[1] && best.is_none_or(|(b, _)| far(&to, 1) < far(&b, 1)) {
                        best = Some((to, area.node));
                    }
                }
                [0, 1].map(|axis| best.map(|(to, node)| (to[axis], node)))
            }
            (Some(at_x), Some(at_y)) => {
                let of = |node: usize| areas.iter().find(|a| a.node == node);
                let together = of(at_x.1).is_some_and(|a| self.shown(a, 1, at_y.0)) && of(at_y.1).is_some_and(|a| self.shown(a, 0, at_x.0));
                [if together { x } else { self.nearest(areas, 0, at_y.0) }, y]
            }
            // The other axis again, where that one takes it.
            (Some(at_x), None) if self.axes[1] => [x, self.nearest(areas, 1, at_x.0)],
            (None, Some(at_y)) if self.axes[0] => [self.nearest(areas, 0, at_y.0), y],
            _ => [x, y],
        }
    }
}

impl View {
    /// Whether the page has snap containers: found once, and again when nodes moved or changed by more than colours.
    pub(crate) fn snaps(&mut self) -> bool {
        if self.snapping.found != Some(self.subtrees_version) {
            self.snapping.found = Some(self.subtrees_version);
            self.find_snap_containers();
        }
        !self.snapping.containers.is_empty()
    }

    fn find_snap_containers(&mut self) {
        let mut before = std::mem::take(&mut self.snapping.containers);
        let nodes = &self.page.nodes;
        let root = self.page.root();
        let mut containers: Vec<Container> = Vec::new();
        // (`viewport_root`: the window's box is around the root element's.)
        let html = nodes[root].children.first().copied();
        for (of, n) in nodes.iter().enumerate() {
            let node = if Some(of) == html && !scrolls(&n.style) { root } else { of };
            if n.snap.as_deref().is_some_and(|s| s.axes != [false; 2]) && (node == root || scrolls(&n.style)) && containers.len() < MOST_CONTAINERS {
                containers.push(match before.iter().position(|c| c.node == node) {
                    Some(i) => Container { of, areas: Vec::new(), geometry: 0, ..before.swap_remove(i) },
                    None => Container { node, of, areas: Vec::new(), at: None, targets: [None; 2], geometry: 0, seen: ([0.0; 2], Instant::now()), glide: None },
                });
            }
        }
        if containers.is_empty() {
            return;
        }
        for (node, n) in nodes.iter().enumerate() {
            if n.snap.as_deref().is_some_and(|s| s.align != [SnapAlign::None; 2])
                && let Some(by) = self.captured_by(node)
                && let Ok(i) = containers.binary_search_by_key(&by, |c| c.node)
                && containers[i].areas.len() < MOST_AREAS
            {
                containers[i].areas.push(node);
            }
        }
        self.snapping.containers = containers;
    }

    /// The scroll container that moves a box: the nearest around it, through its containing blocks.
    fn captured_by(&self, node: usize) -> Option<usize> {
        use crate::style::POSITION_ABSOLUTE;
        let (mut at, mut out) = (node, false);
        while let Some(parent) = self.page.nodes[at].parent {
            if self.page.nodes[at].fixed {
                return None;
            }
            out = (out || self.page.nodes[at].style.position() == POSITION_ABSOLUTE) && !self.contains_absolute(parent);
            if !out && (parent == self.page.root() || scrolls(&self.page.nodes[parent].style)) {
                return Some(parent);
            }
            at = parent;
        }
        None
    }

    fn snap_port(&self, node: usize, snap: &ScrollSnap) -> Option<Port> {
        let sides = |size: [f64; 2]| {
            let of = |side: usize, axis: usize| snap.padding[side][0] + snap.padding[side][1] / 100.0 * size[axis];
            [[of(0, 0), of(2, 0)], [of(1, 1), of(3, 1)]]
        };
        if node == self.page.root() {
            let size = self.scroller_size().0.map(f64::from);
            let at = [self.scroll_x as f64, self.scroll_y as f64];
            return Some(Port {
                // (Its scroll moves no box where the core draws it: `box_shown`.)
                from: at,
                size,
                scale: [1.0; 2],
                padding: sides(size),
                at,
                least: [self.min_scroll_x() as f64, self.min_scroll_y() as f64],
                most: [self.max_scroll_x() as f64, self.max_scroll_y() as f64],
            });
        }
        let (b, _) = self.doc.read_box(node)?;
        let state = self.doc.scroll_state(node)?;
        let size = [b.client_width, b.client_height];
        let scale = [(b.drawn_width, b.width), (b.drawn_height, b.height)].map(|(drawn, laid)| if laid > 0.0 && drawn > 0.0 { drawn / laid } else { 1.0 });
        Some(Port {
            from: [b.drawn_x + b.border[0] * scale[0], b.drawn_y + b.border[1] * scale[1]],
            size,
            scale,
            padding: sides(size),
            at: [state.x, state.y],
            least: [state.min_x, state.min_y],
            most: [state.max_x, state.max_y],
        })
    }

    fn snap_area(&self, container: usize, port: &Port, node: usize) -> Option<Area> {
        let snap = self.page.nodes[node].snap.as_deref()?;
        let (b, _) = self.doc.read_box(node)?;
        let mut area = Area { node, always: snap.always, ..Area::default() };
        for (axis, (from, size, sides)) in [(b.drawn_x, b.drawn_width, [0, 2]), (b.drawn_y, b.drawn_height, [1, 3])].into_iter().enumerate() {
            let start = (from - port.from[axis]) / port.scale[axis] + port.at[axis] - snap.margin[sides[0]];
            let end = start + size / port.scale[axis] + snap.margin[sides[0]] + snap.margin[sides[1]];
            let (first, last) = (port.padding[axis][0], port.size[axis] - port.padding[axis][1]);
            // Whose axes: the container's, or the box's own where the container cannot show all of it.
            let of = if end - start > port.size[axis] { node } else { container };
            let (vertical, inline_reversed, block_reversed) = self.page.nodes[of].style.axes();
            let block = (axis == 1) != vertical;
            let align = match (snap.align[!block as usize], if block { block_reversed } else { inline_reversed }) {
                (SnapAlign::Start, true) => SnapAlign::End,
                (SnapAlign::End, true) => SnapAlign::Start,
                (align, _) => align,
            };
            // (Offsets are whole pixels.)
            let whole = |v: f64| (v + 0.5).floor();
            area.aligned[axis] = match align {
                SnapAlign::None => None,
                SnapAlign::Start => Some(whole(start - first)),
                SnapAlign::End => Some(whole(end - last)),
                SnapAlign::Center => Some(whole((start + end - first - last) / 2.0)),
            };
            area.covers[axis] = (end - start >= port.inner(axis)).then(|| (start - first, (end - last).max(start - first)));
            area.shown[axis] = (start - last, end - first);
        }
        Some(area)
    }

    /// Whether the user is still scrolling a container: by the fingers, by its bar, on its way.
    fn scroll_held(&self, node: usize) -> bool {
        use crate::input::scroll_phase::{BEGAN, CHANGED, STATIONARY};
        let fingers = self.precise_phase.1 == 0 && matches!(self.precise_phase.0, BEGAN | CHANGED | STATIONARY);
        fingers
            || self.box_drag.is_some()
            || node == self.page.root() && (self.motion.running || self.bounce.is_some() || self.bar.dragging || self.hbar.dragging)
    }

    /// Scrolls a container, the window too, to `to`: where that leaves it.
    fn rest_at(&mut self, node: usize, to: [f64; 2]) -> [f64; 2] {
        if node == self.page.root() {
            self.set_scroll_x(to[0] as f32);
            self.set_scroll_y(to[1] as f32);
            // (As the view keeps it.)
            return [self.scroll_x as f64, self.scroll_y as f64];
        }
        self.doc.scroll(node, to[0], to[1]).map_or(to, |state| [state.x, state.y])
    }

    /// Brings the page's snap containers to rest: those laid out for the first time or again, and those a scroll left
    /// elsewhere, once it is over.
    pub(crate) fn snap(&mut self) {
        if !self.snaps() {
            return;
        }
        let geometry = self.doc.geometry_revision();
        let (at_once, directed) = (std::mem::take(&mut self.snapping.at_once) || self.motion_virtual_clock, self.snapping.directed);
        let mut containers = std::mem::take(&mut self.snapping.containers);
        self.snapping.gliding = false;
        for c in &mut containers {
            let Some(snap) = self.page.nodes[c.of].snap.as_deref().copied() else { continue };
            let Some(port) = self.snap_port(c.node, &snap) else { continue };
            // On its way, unless something else moved it or the user holds it.
            if let Some(mut glide) = c.glide.take().filter(|glide| glide.last == port.at && !at_once && !self.scroll_held(c.node)) {
                let at = [glide.along[0].position(), glide.along[1].position()];
                glide.last = self.rest_at(c.node, at);
                if glide.along.iter().any(|along| along.running) {
                    c.glide = Some(glide);
                    self.snapping.gliding = true;
                } else {
                    // (A layout on the way is answered at the next frame.)
                    c.at = Some(glide.last);
                    self.snapping.gliding |= c.geometry != geometry;
                }
                continue;
            }
            let moved = c.at.is_some_and(|at| at != port.at);
            if !moved && c.at.is_some() && c.geometry == geometry {
                continue;
            }
            if moved && !at_once {
                let now = Instant::now();
                if c.seen.0 != port.at {
                    c.seen = (port.at, now);
                }
                let over = c.seen.1 + AT_REST;
                if now < over || self.scroll_held(c.node) {
                    let next = over.max(now + Duration::from_millis(16));
                    self.wake = Some(self.wake.map_or(next, |w| w.min(next)));
                    continue;
                }
            }
            // (Its direction was that scroll's.)
            self.snapping.directed &= !moved;
            c.geometry = geometry;
            let areas: Vec<Area> = c.areas.iter().filter_map(|&n| self.snap_area(c.of, &port, n)).collect();
            let search = Search {
                axes: snap.axes,
                at: port.at,
                least: port.least,
                most: port.most,
                reach: [0, 1].map(|axis| if snap.mandatory { f64::INFINITY } else { port.inner(axis) / 3.0 }),
                from: c.at.filter(|_| moved && directed && !at_once),
            };
            // A layout alone: with the boxes it rested at, wherever they are now.
            let kept = |axis: usize| areas.iter().find(|a| !moved && c.targets[axis] == Some(a.node)).and_then(|a| Some((search.place(a, axis)?, a.node)));
            let rest = match [kept(0), kept(1)] {
                [None, None] => search.rest(&areas),
                kept => kept,
            };
            let to = [0, 1].map(|axis| rest[axis].map_or(port.at[axis], |r| r.0));
            c.targets = rest.map(|r| r.map(|r| r.1));
            c.at = Some(to);
            if to == port.at {
                continue;
            }
            let behavior = &self.options.behavior;
            if moved && !at_once && behavior.smooth_wheel && !lilyframe_compiler::motion_preference::reduced_motion() {
                let duration = behavior.wheel_duration(f64::hypot(to[0] - port.at[0], to[1] - port.at[1]));
                let along = [0, 1].map(|axis| {
                    let mut along = ScrollAnimation::default();
                    along.start(port.at[axis], to[axis], duration);
                    along
                });
                c.glide = Some(Glide { along, last: port.at });
                self.snapping.gliding = true;
                continue;
            }
            c.at = Some(self.rest_at(c.node, to));
        }
        self.snapping.containers = containers;
    }
}

/// Whether a box is a scroll container (CSS Overflow 3 §3).
fn scrolls(style: &crate::style::Style) -> bool {
    use crate::style::{OVERFLOW_AUTO, OVERFLOW_HIDDEN, OVERFLOW_SCROLL};
    [style.overflow(), style.overflow_y()].iter().any(|o| matches!(*o, OVERFLOW_HIDDEN | OVERFLOW_SCROLL | OVERFLOW_AUTO))
}

#[cfg(test)]
mod tests {
    use crate::view::View;

    const CSS: &str = "body { margin: 0 } .s { position: relative; width: 100px; height: 100px; overflow: scroll; scrollbar-width: none }\
        .s > * { position: absolute } b { width: 900px; height: 900px } i { width: 40px; height: 40px; scroll-snap-align: start }";

    fn opened(tag: &str, css: &str, body: &str) -> crate::Opened {
        let dir = std::env::temp_dir().join(format!("lf-snap-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><style>{CSS} {css}</style></head><body>{body}</body></html>")).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        opened.view.lay_out_in_motion(400.0, 300.0).unwrap();
        opened
    }

    fn node(view: &View, id: &str) -> usize {
        view.page.nodes.iter().position(|n| n.name.as_deref() == Some(id)).unwrap()
    }

    fn offset(view: &View, id: &str) -> (f64, f64) {
        let state = view.doc.scroll_state(node(view, id)).unwrap();
        (state.x, state.y)
    }

    /// Where containers rest once laid out, each case as Chromium 152 answers.
    #[test]
    fn a_container_rests_at_what_it_snaps_to_once_laid_out() {
        // The container's style, its boxes' (`i`), its offset.
        let cases: &[(&str, &[&str], (f64, f64))] = &[
            ("scroll-snap-type: y mandatory", &["top: 300px"], (0.0, 300.0)),
            ("scroll-snap-type: y mandatory", &["top: 300px; scroll-snap-align: end"], (0.0, 240.0)),
            ("scroll-snap-type: y mandatory", &["top: 300px; scroll-snap-align: center"], (0.0, 270.0)),
            ("scroll-snap-type: y mandatory; scroll-padding: 10%", &["top: 300px"], (0.0, 290.0)),
            ("scroll-snap-type: y mandatory", &["top: 300px; scroll-margin: 7px"], (0.0, 293.0)),
            ("scroll-snap-type: y mandatory", &["top: 60.5px"], (0.0, 61.0)),
            ("scroll-snap-type: none", &["top: 30px"], (0.0, 0.0)),
            // By proximity, less than a third of the snapport away; out of sight across the axis, no candidate.
            ("scroll-snap-type: y", &["top: 33px"], (0.0, 33.0)),
            ("scroll-snap-type: y", &["top: 34px"], (0.0, 0.0)),
            ("scroll-snap-type: y mandatory", &["top: 60px; left: 150px"], (0.0, 0.0)),
            // The nearest place where it covers the snapport.
            ("scroll-snap-type: y mandatory", &["top: 300px; height: 400px; scroll-snap-align: end"], (0.0, 300.0)),
            // Both axes: not seen together, the one down the page; neither seen, the nearest down the page.
            ("scroll-snap-type: both mandatory", &["left: 150px; top: 0", "left: 0; top: 150px"], (0.0, 150.0)),
            ("scroll-snap-type: both mandatory", &["left: 250px; top: 300px", "left: 300px; top: 250px"], (300.0, 250.0)),
            ("scroll-snap-type: both mandatory", &["left: 150px; top: 60px"], (150.0, 60.0)),
            ("scroll-snap-type: both", &["left: 250px; top: 20px"], (0.0, 0.0)),
            // The container's writing mode names its axes.
            ("scroll-snap-type: block mandatory; writing-mode: vertical-lr", &["left: 80px; top: 20px"], (80.0, 0.0)),
        ];
        let body: String = cases
            .iter()
            .enumerate()
            .map(|(i, (style, boxes, _))| {
                let boxes: String = boxes.iter().map(|b| format!("<i style='{b}'></i>")).collect();
                format!("<div class=s id=c{i} style='{style}'><b></b>{boxes}</div>")
            })
            .collect();
        let opened = opened("cases", "", &body);
        for (i, (style, boxes, at)) in cases.iter().enumerate() {
            assert_eq!(offset(&opened.view, &format!("c{i}")), *at, "{style} {boxes:?}");
        }
    }

    /// The root element's scroll-snap-type and scroll-padding are the window's.
    #[test]
    fn the_window_snaps_as_the_root_element_says() {
        let css = "html { scroll-snap-type: y mandatory; scroll-padding-top: 20px } p { margin: 0; height: 1200px } h1 { margin: 0; height: 50px; scroll-snap-align: start }";
        let opened = opened("window", css, "<p></p><h1></h1><p></p>");
        assert_eq!(opened.view.scroll_y(), 1180.0);
    }

    /// A scroll of the user's snaps once it is over, on in its direction by a notch or a key; a script's at once.
    #[test]
    fn a_container_snaps_again_once_a_scroll_is_over() {
        let boxes = "<b></b><i style='top: 0'></i><i style='top: 200px'></i><i style='top: 400px'></i>";
        let mut opened = opened("scroll", "", &format!("<div class=s id=c style='scroll-snap-type: y mandatory'>{boxes}</div>"));
        let view = &mut opened.view;
        let c = node(view, "c");
        view.doc.scroll(c, 0.0, 130.0);
        view.snap();
        assert_eq!((offset(view, "c"), view.wake.is_some()), ((0.0, 130.0), true), "not over yet");
        let rest = |view: &mut View| {
            std::thread::sleep(super::AT_REST + std::time::Duration::from_millis(20));
            view.snap();
            std::thread::sleep(std::time::Duration::from_millis(220));
            view.snap();
        };
        rest(view);
        assert_eq!(offset(view, "c"), (0.0, 200.0), "the nearest");
        view.snapping.directed = true;
        view.doc.scroll(c, 0.0, 240.0);
        view.snap();
        rest(view);
        assert_eq!(offset(view, "c"), (0.0, 400.0), "the next on its way");
        view.snapping.at_once = true;
        view.doc.scroll(c, 0.0, 90.0);
        view.snap();
        assert_eq!(offset(view, "c"), (0.0, 0.0), "a script's");
    }

    /// A right to left container scrolls to the left, by the wheel too, and rests there.
    #[test]
    fn a_right_to_left_container_scrolls_and_snaps_to_the_left() {
        let css = ".r { direction: rtl; display: flex; width: 100px; overflow: scroll; scrollbar-width: none; scroll-snap-type: x mandatory } .r p { flex: none; margin: 0; width: 100%; height: 20px; scroll-snap-align: start }";
        let mut opened = opened("rtl", css, "<div class=r id=c><p></p><p></p><p></p></div>");
        let view = &mut opened.view;
        let c = node(view, "c");
        let state = view.doc.scroll_state(c).unwrap();
        assert_eq!((state.x, state.max_x), (0.0, 0.0));
        let page = -state.min_x / 2.0;
        assert!(page > 0.0);
        view.doc.scroll(c, 5.0, 0.0);
        assert_eq!(offset(view, "c"), (0.0, 0.0), "nothing on the right");
        assert!(view.box_wheel((10.0, 10.0), -(page * 0.8), true, true));
        assert_eq!(offset(view, "c").0, -page * 0.8);
        view.snapping.at_once = true;
        view.snap();
        assert_eq!(offset(view, "c").0, -page);
    }

    /// Let go by the user, a container goes to where it rests as Chromium 152 does (measured: 120 px in 0.2 s, eased), the
    /// window drawn on the way; another scroll on the way takes it over, a script's place is
    /// kept and snaps at once.
    #[test]
    fn a_container_let_go_glides_to_where_it_rests() {
        let boxes = "<b></b><i style='top: 0'></i><i style='top: 200px'></i><i style='top: 400px'></i>";
        let mut opened = opened("glide", "", &format!("<div class=s id=c style='scroll-snap-type: y mandatory'>{boxes}</div>"));
        let view = &mut opened.view;
        let c = node(view, "c");
        let after = |view: &mut View, ms: u64| {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            view.snap();
            offset(view, "c").1
        };
        let let_go = |view: &mut View, y: f64| {
            view.doc.scroll(c, 0.0, y);
            view.snap();
            assert_eq!(after(view, 120), y, "from where it was let go");
            assert!(view.animating());
        };
        let_go(view, 120.0);
        let on_its_way = after(view, 60);
        assert!(on_its_way > 120.0 && on_its_way < 200.0, "{on_its_way}");
        assert_eq!(after(view, 220), 200.0);
        assert!(!view.snapping.gliding);
        // Another scroll of the user's on the way.
        let_go(view, 280.0);
        after(view, 60);
        view.doc.scroll(c, 0.0, 330.0);
        assert_eq!(after(view, 1), 330.0);
        assert!(!view.snapping.gliding);
        after(view, 120);
        assert_eq!(after(view, 220), 400.0);
        // A script's.
        let_go(view, 280.0);
        view.snapping.at_once = true;
        view.doc.scroll(c, 0.0, 90.0);
        assert_eq!(after(view, 1), 0.0);
        assert!(!view.snapping.gliding);
    }

    /// So does the window, from where its scroll left it: its boxes are found where the page has them.
    #[test]
    fn the_window_let_go_glides_to_where_it_rests() {
        let css = "html { scroll-snap-type: y mandatory } p { margin: 0 0 880px; height: 20px; scroll-snap-align: start }";
        let mut opened = opened("glide-window", css, "<p></p><p></p><p></p>");
        let view = &mut opened.view;
        assert_eq!(view.scroll_y(), 0.0);
        view.set_scroll_y(820.0);
        view.snap();
        let after = |view: &mut View, ms: u64| {
            std::thread::sleep(std::time::Duration::from_millis(ms));
            view.snap();
            view.scroll_y()
        };
        assert_eq!(after(view, 120), 820.0);
        let on_its_way = after(view, 60);
        assert!(on_its_way > 820.0 && on_its_way < 900.0, "{on_its_way}");
        assert_eq!(after(view, 220), 900.0);
    }
}
