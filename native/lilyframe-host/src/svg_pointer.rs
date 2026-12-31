//! The pointer on what an inline svg draws: its shapes have no box of their own (the svg's picture draws them all), and each
//! is an element for `:hover`, `:active` and the page's scripts (SVG 2 §13.5). The svg engine finds the one at a point
//! (`lilyframe_svg::part_at`), the compiler says which element it is (`CompiledPage::drawn_in_svg`).

use crate::view::View;
use lilyframe_compiler::html::ElementId;

/// The last cursor asked of what an svg draws, and when.
pub(crate) type Cursor = ((ElementId, u64, u64, [Option<ElementId>; 2]), u8);

/// The start of an inline svg's address (`Compilation::inline_svg`), and of one whose overflow is visible.
const INLINE: &str = "data:image/svg+xml,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22";
const OVERFLOWS: &str = "%20overflow%3D%22visible%22";

/// An svg asked of, opened, and what was found in it lately.
pub(crate) struct Lately {
    address: Box<str>,
    text: std::rc::Rc<str>,
    moves: bool,
    /// One that moves, as it is drawn in the window's picture of that number.
    now: Option<(u64, String)>,
    /// How many elements it draws from.
    count: usize,
    /// It, opened in the size of its box (none of it where it draws nothing).
    opened: Option<([u32; 2], Option<crate::svg::Parts>)>,
    /// Its shapes' places by the point asked, in the size of its box.
    found: Vec<([u32; 4], Option<usize>)>,
    /// Its elements in the page, as that was at a revision for its box.
    order: Option<((u64, u64, usize), std::rc::Rc<[ElementId]>)>,
}

/// Where the svg a node shows may take the pointer (`View::reaches`).
pub(crate) struct Reaches {
    /// What its address and its box's size come to (not the address: a page made for it has hundreds of megabytes of them).
    of: (u64, usize, [u32; 2]),
    /// The least and the most, from its box's corner; None for one that moves, with nothing in it that says its own
    /// `pointer-events`: where it was drawn (`View::svg_drawn`).
    whole: Option<[f32; 4]>,
}

/// The svgs that may take the pointer where their own box does not, as the page was at a frame (`View::loose_svgs`).
pub(crate) type Loose = ((u64, u64, u64), std::rc::Rc<[usize]>);

/// Whether an address is an inline svg's with a part its CSS animates (`svg_motion`, whose attribute the compiler writes in it).
pub(crate) fn moves(address: &str) -> bool {
    address.starts_with(INLINE) && address.contains("data-lily-motion")
}

impl View {
    /// The address of the picture of an inline svg, where `n` is its box.
    fn inline_svg_at(&self, n: usize) -> Option<&str> {
        let node = self.page.nodes.get(n).filter(|node| node.tag.as_deref() == Some("svg"))?;
        node.image.as_deref().map(|image| &*image.address).filter(|address| address.starts_with(INLINE))
    }

    /// The place, among the elements of the drawing of the svg `n`, of the one at a point of the view (`deepest_at`'s); None
    /// where it draws nothing that takes the pointer.
    fn svg_part_at(&self, n: usize, x: f32, y: f32) -> Option<usize> {
        const KEPT: usize = 8;
        // (Several that are asked at each move: those over the page.)
        const OPEN: usize = 4;
        let address = self.inline_svg_at(n)?;
        // (In a plane seen in depth, the point there is not known: the svg takes it whole.)
        if self.planes.around(n).is_some() {
            return None;
        }
        let at = if self.fixed_nodes().contains(&n) { (x, y) } else { (x + self.scroll_x, y + self.scroll_y) };
        let (px, py) = self.laid_at(n, (f64::from(at.0), f64::from(at.1)), &self.moved_boxes());
        let b = self.doc.box_of(n)?;
        let whole = crate::draw::Rect::new(b.x as f32, b.y as f32, b.width as f32, b.height as f32);
        let inside = self.content_box_in(whole, n, (1.0, 1.0));
        let (px, py) = (px as f32 - inside.x, py as f32 - inside.y);
        let within = px >= 0.0 && py >= 0.0 && px < inside.w && py < inside.h;
        if !px.is_finite() || !py.is_finite() || !within && !address[INLINE.len()..].starts_with(OVERFLOWS) {
            return None;
        }
        if let Some([x0, y0, x1, y1]) = self.reaches(n, address, (inside.w, inside.h))
            && !(px >= x0 - 1.0 && py >= y0 - 1.0 && px <= x1 + 1.0 && py <= y1 + 1.0)
        {
            return None;
        }
        let mut all = self.svg_lately.borrow_mut();
        let k = all.iter().position(|l| *l.address == *address).unwrap_or_else(|| {
            let text = lilyframe_compiler::site::read_image(address).map(|bytes| lilyframe_compiler::site::decode_text(&bytes)).unwrap_or_default();
            if all.len() >= OPEN {
                all.remove(0);
            }
            let (moves, count) = (crate::svg_motion::is_moving(&text), crate::svg::part_count(&text));
            all.push(Lately { address: address.into(), text: text.as_str().into(), moves, now: None, count, opened: None, found: Vec::new(), order: None });
            all.len() - 1
        });
        let lately = &mut all[k];
        // (One that moves: where it is now, for as long as the window shows the same picture of it. A notch of the wheel asks four
        // times.)
        if lately.moves && lately.now.as_ref().is_none_or(|(frame, _)| *frame != self.frames) {
            let since = self.svg_motion_epoch.map_or(0.0, |epoch| self.motion_now() - epoch);
            lately.now = Some((self.frames, crate::svg_motion::at(&lately.text, since).0));
            (lately.opened, lately.found) = (None, Vec::new());
        }
        let key = [px, py, inside.w, inside.h].map(f32::to_bits);
        if let Some((_, found)) = lately.found.iter().find(|(asked, _)| *asked == key) {
            return *found;
        }
        let size = [key[2], key[3]];
        if lately.opened.as_ref().is_none_or(|(at, _)| *at != size) {
            let text = lately.now.as_ref().map_or(&*lately.text, |(_, now)| now.as_str());
            lately.opened = Some((size, crate::svg::Parts::open(text, f64::from(inside.w), f64::from(inside.h))));
        }
        let found = lately.opened.as_ref().and_then(|(_, parts)| parts.as_ref()).and_then(|parts| parts.at(f64::from(px), f64::from(py)));
        if lately.found.len() >= KEPT {
            lately.found.remove(0);
        }
        lately.found.push((key, found));
        found
    }

    /// Where the svg `n` may take the pointer, from its box's corner, whatever of it is asked; None where that is not known. Known
    /// from one move of the pointer to the next: a page with a few dozen figures drawn past their boxes had every one of them
    /// read and opened four times at each notch of the wheel, half of the processor's time while froglet.run scrolls.
    fn reaches(&self, n: usize, address: &str, (w, h): (f32, f32)) -> Option<[f32; 4]> {
        const KEPT: usize = 512;
        const NOWHERE: [f32; 4] = [f32::INFINITY, f32::INFINITY, f32::NEG_INFINITY, f32::NEG_INFINITY];
        let of = (std::hash::BuildHasher::hash_one(&lilyframe_compiler::fast::Seeded::default(), address), address.len(), [w.to_bits(), h.to_bits()]);
        let mut all = self.svg_reaches.borrow_mut();
        if all.get(&n).is_none_or(|known| known.of != of) {
            let whole = if moves(address) {
                // (Its own `pointer-events` is on its root; another may make a target of what is not drawn.)
                if address.matches("pointer-events").nth(1).is_some() {
                    return None;
                }
                None
            } else {
                let text = lilyframe_compiler::site::read_image(address).map(|bytes| lilyframe_compiler::site::decode_text(&bytes)).unwrap_or_default();
                Some(crate::svg::Parts::open(&text, f64::from(w), f64::from(h)).map_or(NOWHERE, |parts| parts.whole()))
            };
            if all.len() >= KEPT {
                all.clear();
            }
            all.insert(n, Reaches { of, whole });
        }
        // (One that moves and was never drawn is nowhere in the window.)
        all[&n].whole.or_else(|| self.svg_drawn.get(&n).copied().or((self.frames > 0).then_some(NOWHERE)))
    }

    /// The inline svgs that what they draw makes the pointer's target where their own box is not: `pointer-events: none` with
    /// something in them that takes it (a graph's wires over the page), and those whose overflow is visible.
    fn loose_svgs(&self) -> std::rc::Rc<[usize]> {
        let key = (self.page_serial, self.frames, self.doc.revision());
        let mut kept = self.svg_loose.borrow_mut();
        if kept.0 != key || kept.1.is_empty() && self.frames == 0 {
            let is_loose = |&n: &usize| {
                let Some(address) = self.inline_svg_at(n) else { return false };
                let node = &self.page.nodes[n];
                // (Its own `pointer-events` is in its picture, on its root: another is of something in it. Where that is none and
                // there is no other, nothing it draws takes the pointer, past its box either: a film's figures, drawn again at each
                // picture, were opened each time for a pointer at rest.)
                let takes = if node.no_pointer { address.matches("pointer-events").nth(1).is_some() } else { address[INLINE.len()..].starts_with(OVERFLOWS) };
                takes && !node.buried
            };
            *kept = (key, (0..self.page.nodes.len()).filter(is_loose).collect());
        }
        kept.1.clone()
    }

    /// What is under the pointer, `found` by the boxes: the svg that draws something over it at that point where its own box
    /// takes no pointer, or does not go.
    pub(crate) fn over_drawings(&self, found: Option<usize>, x: f32, y: f32) -> Option<usize> {
        let loose = self.loose_svgs();
        if loose.is_empty() {
            return found;
        }
        let fixed = self.fixed_nodes();
        let moved = self.moved_boxes();
        let open = |n: usize| {
            let at = if fixed.contains(&n) { (x, y) } else { (x + self.scroll_x, y + self.scroll_y) };
            !self.clipped_at(n, f64::from(at.0), f64::from(at.1), &moved)
        };
        let mut all: Vec<usize> = loose.iter().copied().filter(|&n| Some(n) != found && self.svg_part_at(n, x, y).is_some() && open(n)).collect();
        if all.is_empty() {
            return found;
        }
        all.extend(found);
        all.sort_unstable_by(|a, b| b.cmp(a));
        // (`found` is seen there already.)
        self.topmost(all.into_iter(), |_| true)
    }

    /// The cursor the page gives what an inline svg draws at a point of the view; None where that names none (`auto`).
    pub(crate) fn drawn_cursor_at(&mut self, x: f32, y: f32) -> Option<u8> {
        let node = self.deepest_at(x, y);
        let element = self.drawn_element_at(node, x, y)?;
        // (Asked once while the page and its states stay as they are: a move of the pointer asks for it.)
        let key = (element, self.page_serial, self.doc.revision(), self.states_drawn);
        if self.svg_cursor.0 != key {
            self.svg_cursor = (key, self.page.cursor_in_svg(element));
        }
        Some(self.svg_cursor.1).filter(|&keyword| keyword != 0)
    }

    /// The element of an inline svg's drawing at a point of the view, `n` the node found there (`deepest_at`): None where that
    /// is no svg, or where none of its shapes is.
    pub(crate) fn drawn_element_at(&mut self, n: Option<usize>, x: f32, y: f32) -> Option<ElementId> {
        let n = n?;
        let part = self.svg_part_at(n, x, y)?;
        let key = (self.page_serial, self.doc.revision(), n);
        let k = self.inline_svg_at(n).and_then(|address| self.svg_lately.borrow().iter().position(|l| *l.address == *address))?;
        let (count, kept) = {
            let all = self.svg_lately.borrow();
            (all[k].count, all[k].order.as_ref().filter(|(at, _)| *at == key).map(|(_, order)| order.clone()))
        };
        let order = match kept {
            Some(order) => order,
            None => {
                let order: std::rc::Rc<[ElementId]> = self.page.drawn_in_svg(n).into();
                if let Some(l) = self.svg_lately.borrow_mut().get_mut(k) {
                    l.order = Some((key, order.clone()));
                }
                order
            }
        };
        // (An order that is not the drawing's names nothing.)
        order.get(part).copied().filter(|_| order.len() == count)
    }
}

#[cfg(test)]
mod tests {
    use crate::draw::{DrawList, Rect};
    use crate::test_host::FakeHost;
    use crate::view::ViewOptions;

    /// A page of drawings that may reach past their boxes: the pointer opens none that is not under it, however often it is asked
    /// (four times at each notch of a wheel), and finds the one that is, out of its svg's box.
    #[test]
    fn only_the_drawing_under_the_pointer_is_opened() {
        let svgs: String = (0..12)
            .map(|i| format!("<svg id=s{i} style='left:{}px' width=10 height=10 viewBox='0 0 10 10'><path d='M0 0H{}V20H0z'/></svg>", i * 40, 20 + i % 3))
            .collect();
        let page = format!("<!doctype html><html><head><style>body {{ margin: 0 }} svg {{ position: absolute; top: 0; overflow: visible }}</style></head><body>{svgs}</body></html>");
        let dir = std::env::temp_dir().join(format!("lf-svg-opened-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("index.html"), page).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 600.0, 300.0, Some(ViewOptions::default())).unwrap();
        let mut list = DrawList::new();
        opened.view.frame(&mut FakeHost, &mut list, Rect::new(0.0, 0.0, 600.0, 300.0), 1.0).expect("a frame");
        std::fs::remove_dir_all(&dir).ok();
        let view = &opened.view;
        let svg = |n: Option<usize>| n.and_then(|n| view.page.nodes[n].name.clone());
        for x in [30.0, 31.0, 550.0, 30.0] {
            assert!(svg(view.node_at(x, 100.0)).is_none_or(|name| !name.starts_with('s')));
        }
        assert_eq!((view.svg_reaches.borrow().len(), view.svg_lately.borrow().len()), (12, 0), "known where they are, none asked");
        assert_eq!(svg(view.node_at(135.0, 15.0)).as_deref(), Some("s3"), "past its box");
        assert_eq!(view.svg_lately.borrow().len(), 1);
    }
}
