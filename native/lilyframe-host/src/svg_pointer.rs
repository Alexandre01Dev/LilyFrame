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
    /// How many elements it draws from.
    count: usize,
    /// It, opened in the size of its box (none of it where it draws nothing).
    opened: Option<([u32; 2], Option<crate::svg::Parts>)>,
    /// Its shapes' places by the point asked, in the size of its box.
    found: Vec<([u32; 4], Option<usize>)>,
    /// Its elements in the page, as that was at a revision for its box.
    order: Option<((u64, u64, usize), std::rc::Rc<[ElementId]>)>,
}

/// The svgs that may take the pointer where their own box does not, as the page was at a frame (`View::loose_svgs`).
pub(crate) type Loose = ((u64, u64, u64), std::rc::Rc<[usize]>);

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
        let inside = self.content_box(whole, n);
        let (px, py) = (px as f32 - inside.x, py as f32 - inside.y);
        let within = px >= 0.0 && py >= 0.0 && px < inside.w && py < inside.h;
        if !px.is_finite() || !py.is_finite() || !within && !address[INLINE.len()..].starts_with(OVERFLOWS) {
            return None;
        }
        let mut all = self.svg_lately.borrow_mut();
        let k = all.iter().position(|l| *l.address == *address).unwrap_or_else(|| {
            let text = lilyframe_compiler::site::read_image(address).map(|bytes| lilyframe_compiler::site::decode_text(&bytes)).unwrap_or_default();
            if all.len() >= OPEN {
                all.remove(0);
            }
            let (moves, count) = (crate::svg_motion::is_moving(&text), crate::svg::part_count(&text));
            all.push(Lately { address: address.into(), text: text.as_str().into(), moves, count, opened: None, found: Vec::new(), order: None });
            all.len() - 1
        });
        let lately = &mut all[k];
        // (One that moves: where it is now, and not kept.)
        if lately.moves {
            let since = self.svg_motion_epoch.map_or(0.0, |epoch| self.motion_now() - epoch);
            let now = crate::svg_motion::at(&lately.text, since).0;
            return crate::svg::part_at(&now, f64::from(inside.w), f64::from(inside.h), f64::from(px), f64::from(py));
        }
        let key = [px, py, inside.w, inside.h].map(f32::to_bits);
        if let Some((_, found)) = lately.found.iter().find(|(asked, _)| *asked == key) {
            return *found;
        }
        let size = [key[2], key[3]];
        if lately.opened.as_ref().is_none_or(|(at, _)| *at != size) {
            lately.opened = Some((size, crate::svg::Parts::open(&lately.text, f64::from(inside.w), f64::from(inside.h))));
        }
        let found = lately.opened.as_ref().and_then(|(_, parts)| parts.as_ref()).and_then(|parts| parts.at(f64::from(px), f64::from(py)));
        if lately.found.len() >= KEPT {
            lately.found.remove(0);
        }
        lately.found.push((key, found));
        found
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
                // (Its own `pointer-events` is in its picture, on its root: another is of something in it.)
                !node.buried && (address[INLINE.len()..].starts_with(OVERFLOWS) || node.no_pointer && address.matches("pointer-events").nth(1).is_some())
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
