//! What took the focus, or is typed in, brought in view as Blink does it: the boxes that scroll around it, innermost
//! first, then the window, once the page is laid out. For what a page's scripts do not do themselves: Tab in a page that
//! has none, and what is typed in a field in any (the bridge brings in view, at once, what a script or Tab focuses:
//! `bringIntoView`, dom/js/02-element.js).

use crate::core::{BOX_FIXED, BOX_SCROLLS};
use crate::view::View;

/// What asks to be in view, the page laid out: always of what has the focus then.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Seen {
    /// What Tab reached: in the middle of the height when none of it shows, else just to the edge.
    Focused,
    /// Its caret, that a key moved: the same.
    Moved,
    /// Its caret, after what was typed: just to the edge.
    Typed,
}

/// How far to scroll a port along one axis for it to show `start`..`start + size`. `middle`: to its middle when none of
/// it shows. Else the nearer edge (the far one for what is larger), and nothing for what shows or covers the port.
fn way(start: f64, size: f64, port_start: f64, port_size: f64, middle: bool) -> f64 {
    let (end, port_end) = (start + size, port_start + port_size);
    if middle && (end <= port_start || start >= port_end) {
        return start + size / 2.0 - (port_start + port_size / 2.0);
    }
    if (start >= port_start && end <= port_end) || (start <= port_start && end >= port_end) {
        return 0.0;
    }
    if (start < port_start) == (size > port_size) { end - port_end } else { start - port_start }
}

impl View {
    /// What asked to be in view since the last frame (`seen`), the page laid out: dropped when nothing has the focus.
    pub(crate) fn show_what_asked(&mut self) {
        let Some(seen) = self.seen.take() else { return };
        let Some(n) = self.doc.focused().0 else { return };
        self.snapping.at_once = true;
        // (A field of one line that takes the focus shows whole; its lines are measured for a caret alone.)
        let caret = if seen != Seen::Focused || self.fields.get(&n).is_some_and(|f| f.multiline()) {
            self.measure_current_lines();
            self.caret_place(n)
        } else {
            None
        };
        let Some((own, _)) = self.read_box(n) else { return };
        let (ox, oy) = (f64::from(self.bounds.x), f64::from(self.bounds.y));
        let ([mut x, mut y], [w, h]) = match caret {
            // (As wide as a pixel of the screen.)
            Some((x, top, bottom)) => ([f64::from(x) - ox - f64::from(self.across(n)), f64::from(top) - oy], [1.0 / self.doc.screen(), f64::from(bottom - top)]),
            None => ([own.drawn_x - f64::from(self.across(n)), own.drawn_y + f64::from(self.shift(Some(n)))], [own.drawn_width, own.drawn_height]),
        };
        // (What is in a fixed box moves with nothing around that box.)
        let fixed = own.flags & BOX_FIXED != 0;
        let middle = seen != Seen::Typed;
        let window = self.page.root();
        let mut at = self.page.nodes[n].parent;
        while let Some(p) = at.filter(|&p| p != window) {
            at = self.page.nodes[p].parent;
            let Some((b, _)) = self.read_box(p) else { continue };
            if fixed && b.flags & BOX_FIXED == 0 {
                return;
            }
            if b.flags & BOX_SCROLLS == 0 {
                continue;
            }
            // Its port where it is drawn; what it scrolls is in its own units.
            let scale = |drawn: f64, own: f64| if own > 0.0 { drawn / own } else { 1.0 };
            let (sx, sy) = (scale(b.drawn_width, b.width), scale(b.drawn_height, b.height));
            let bar_left = b.client_width + b.border[0] + b.border[2] < b.width && self.page.nodes[p].style.bar_on_left();
            let start = if bar_left { b.width - b.border[2] - b.client_width } else { b.border[0] };
            let top = b.drawn_y + f64::from(self.shift(Some(p))) + b.border[1] * sy;
            let dx = way(x, w, b.drawn_x - f64::from(self.across(p)) + start * sx, b.client_width * sx, false) / sx;
            let dy = way(y, h, top, b.client_height * sy, middle) / sy;
            if (dx == 0.0 && dy == 0.0) || !dx.is_finite() || !dy.is_finite() {
                continue;
            }
            if let Some(now) = self.doc.scroll(p, self.on_screen(b.scroll_x + dx), self.on_screen(b.scroll_y + dy)) {
                x -= (now.x - b.scroll_x) * sx;
                y -= (now.y - b.scroll_y) * sy;
            }
        }
        if fixed {
            return;
        }
        let ([wide, high], _) = self.scroller_size();
        let (dx, dy) = (way(x, w, 0.0, f64::from(wide), false), way(y, h, 0.0, f64::from(high), middle));
        if dx != 0.0 {
            self.set_scroll_x(self.on_screen(f64::from(self.scroll_x()) + dx) as f32);
        }
        if dy != 0.0 {
            self.set_scroll_y((self.on_screen(f64::from(self.scroll_y()) + dy) as f32).clamp(self.min_scroll_y(), self.max_scroll_y()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::way;
    use crate::draw::{DrawList, Rect};
    use crate::view::View;

    fn opened(name: &str, body: &str) -> crate::Opened {
        let dir = std::env::temp_dir().join(format!("lf-in-view-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let style = "body { margin: 0; height: 9000px; width: 3000px } body > * { position: absolute; box-sizing: border-box; width: 100px; height: 20px; margin: 0; padding: 0; border: 0; font: 10px/20px monospace }";
        std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><style>{style}</style></head><body>{body}</body></html>")).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        frame(&mut opened.view);
        opened
    }

    fn frame(view: &mut View) {
        view.frame(&mut crate::test_host::FakeHost, &mut DrawList::new(), Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
    }

    fn tab(view: &mut View) -> (f32, f32) {
        view.key(&mut crate::test_host::FakeHost, crate::keys::TAB, crate::keys::PRESS, 0);
        view.key(&mut crate::test_host::FakeHost, crate::keys::TAB, crate::keys::RELEASE, 0);
        frame(view);
        (view.scroll_x(), view.scroll_y())
    }

    #[test]
    fn the_window_scrolls_back_from_the_right() {
        let mut opened = opened("back", "<input style='top: 100px; left: 1500px'><input style='top: 120px; left: 0'><input style='top: 140px; left: 1250px'>");
        let view = &mut opened.view;
        assert_eq!((tab(view), tab(view), tab(view)), ((1200.0, 0.0), (0.0, 0.0), (950.0, 0.0)));
        let n = view.doc.focused().0.unwrap();
        assert_eq!(view.box_shown(n).map(|b| (b[0], b[1])), Some((300.0, 140.0)), "where it shows");
    }

    /// The lines of a text area were those of the page before it scrolled to it: they followed the caret from there, out of
    /// their box, and the text was not seen until something else moved them.
    #[test]
    fn the_text_of_an_area_stays_in_it_as_the_page_scrolls_to_it() {
        let mut opened = opened("area", "<textarea style='top: 3800px; height: 60px'>text</textarea>");
        let view = &mut opened.view;
        // (Its caret, 3804 to 3816, in the middle, as in Chromium: focus-scroll.test.cjs, `area`.)
        assert_eq!(tab(view), (0.0, 3660.0), "its first line in the middle");
        let n = view.doc.focused().0.unwrap();
        assert_eq!(view.field_scroll_y.get(&n), Some(&0.0));
        // As high as a line of its own font: the same distance to the edges of its line.
        view.measure_current_lines();
        let (_, top, bottom) = view.caret_place(n).unwrap();
        let line = view.box_shown(n).unwrap()[1] as f32;
        assert!(bottom - top > 8.0 && (top - line - (line + 20.0 - bottom)).abs() <= 1.0, "{top} to {bottom} in {line}");
    }

    #[test]
    fn a_scroll_is_on_a_whole_pixel_of_the_screen() {
        let mut opened = opened("whole", "");
        let view = &mut opened.view;
        let screen = view.doc.screen();
        for (asked, on_one) in [(10.3, 10.0), (10.5, 11.0), (10.75, 11.0), (-3.5, -3.0)] {
            let got = view.on_screen(asked);
            assert!((got * screen).fract() == 0.0 && (got - asked).abs() <= 0.5 / screen, "{asked}: {got}");
            assert!(screen != 1.0 || got == on_one, "{asked}: {got}");
        }
    }

    #[test]
    fn what_shows_is_left_what_is_cut_goes_to_the_edge_and_what_is_out_of_view_to_the_middle() {
        // (A port of 400 at 0; Chromium 152's own answers: unbound-electron/test/fixtures/focus-scroll.)
        let at = |start, size, middle| way(start, size, 0.0, 400.0, middle);
        assert_eq!((at(100.0, 20.0, true), at(2000.0, 20.0, true), at(2000.0, 20.0, false)), (0.0, 1810.0, 1620.0));
        assert_eq!((at(-10.0, 20.0, true), at(390.0, 20.0, true), at(400.0, 20.0, true)), (-10.0, 10.0, 210.0));
        assert_eq!((at(-20.0, 20.0, true), at(-20.0, 20.0, false)), (-210.0, -20.0));
        // Larger than the port: covering it, its top in view, out of view.
        assert_eq!((at(-400.0, 1200.0, true), at(200.0, 1200.0, true), at(5000.0, 1200.0, true)), (0.0, 200.0, 5400.0));
    }
}
