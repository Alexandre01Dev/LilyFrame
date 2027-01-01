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
            if self.doc.refresh_paint().is_ok() {
                self.measure_edited(Some(n));
            }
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
    use crate::input::{Pointer, PointerKind};
    use crate::view::View;

    fn opened(name: &str, body: &str) -> crate::Opened {
        let dir = std::env::temp_dir().join(format!("lf-in-view-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let style = "body { margin: 0; height: 9000px; width: 3000px } body > * { position: absolute; box-sizing: border-box; width: 100px; height: 20px; margin: 0; padding: 0; border: 0; font: 10px/20px monospace }";
        std::fs::write(dir.join("index.html"), format!("<!doctype html><html><head><style>{style}</style></head><body>{body}</body></html>")).unwrap();
        let mut opened = crate::open_site(&dir.to_string_lossy(), "index.html", 400.0, 300.0, None).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        // (Before its first frame, as a host gives it: an iframe that starts without shows nothing.)
        opened.view.frame_site = Some(crate::frames::FrameSite { root: ".".into(), directory: ".".into() });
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

    /// A press, a drag, an iframe, an input method and the places given to a window are where they show: a window scrolled both
    /// ways has them as one where the same things are at its start. (Scrolled sideways, a press found the start of each
    /// line, and an iframe brought in from the right was not drawn.)
    #[test]
    fn a_window_scrolled_both_ways_finds_what_it_shows() {
        let found = |across: f32, down: f32| {
            let at = |left: f32, top: f32| format!("left: {}px; top: {}px", left + across, top + down);
            let inner = "<body style='margin: 0; width: 900px; height: 900px'><input value='abcdefghijklmnopqrst' style='border: 0; padding: 0; margin: 0; width: 200px; height: 20px; font: 10px/20px monospace'>";
            let body = format!(
                "<input value='abcdefghijklmnopqrst' style='{}; width: 200px'><p style='{}; width: 200px'>one two three four</p><iframe srcdoc=\"{inner}\" style='{}; width: 220px; height: 60px'></iframe>\
                 <div style='{}; -webkit-app-region: drag'></div><input type=date value=2026-12-24 style='{}; width: 200px'><input value='abcdefghijklmnopqrst' style='position: fixed; left: 150px; top: 200px'>",
                at(10.0, 10.0), at(10.0, 40.0), at(10.0, 70.0), at(20.0, 140.0), at(10.0, 170.0)
            );
            let mut opened = opened(&format!("both-{across}"), &body);
            let view = &mut opened.view;
            view.set_scroll_x(across);
            view.set_scroll_y(down);
            let settle = |view: &mut View| (0..3).for_each(|_| frame(view));
            settle(view);
            assert_eq!((view.scroll_x(), view.scroll_y()), (across, down));
            let to = |view: &mut View, kind: PointerKind, x: f32, y: f32| {
                view.pointer(&mut crate::test_host::FakeHost, Pointer { kind, x, y, button: 0, notches: 0.0, shift: false });
                frame(view);
            };
            let drag = |view: &mut View, from: f32, end: f32, y: f32| {
                to(view, PointerKind::Move, from, y);
                to(view, PointerKind::Down, from, y);
                to(view, PointerKind::Move, end, y);
                to(view, PointerKind::Up, end, y);
            };
            let caret = |view: &mut View| {
                let (n, place) = (view.editing, view.text_caret().map(|c| (c.place.x, c.place.y)));
                (n.map(|n| (view.fields[&n].anchor, view.fields[&n].caret)), place)
            };
            let mut said = Vec::new();
            drag(view, 34.0, 70.0, 20.0);
            said.push(format!("a field {:?}", caret(view)));
            drag(view, 164.0, 190.0, 210.0);
            said.push(format!("a fixed one {:?}", caret(view)));
            drag(view, 34.0, 80.0, 50.0);
            said.push(format!("a text {:?}, {:?}", view.selection.anchor.map(|p| p.offset), view.selection.focus.map(|p| p.offset)));
            drag(view, 34.0, 70.0, 80.0);
            said.push(format!("an iframe's field, its caret in this window {:?}", view.text_caret().map(|c| (c.place.x, c.place.y))));
            let iframe = view.iframes.values_mut().next().unwrap();
            said.push(format!("shown at {:?}", iframe.place.map(|p| (p.origin, p.visible))));
            said.push(format!("{:?}", caret(iframe.view.as_mut().unwrap()).0));
            let date = (0..view.page.nodes.len()).find(|&n| view.page.nodes[n].date_input.is_some()).unwrap();
            view.open_date_picker_for(date);
            frame(view);
            said.push(format!("a date's picker {:?}", view.date_picker.as_ref().map(|p| p.rect)));
            said.push(format!("{:?}", view.app_regions().iter().map(|r| r.rect).collect::<Vec<_>>()));
            said
        };
        let here = found(0.0, 0.0);
        assert!(here[0].starts_with("a field (Some((") && !here[0].contains("Some((0, 0))"), "{here:#?}");
        assert_eq!(found(1000.0, 500.0), here);
    }

    /// What a window or an iframe's page draws once it is scrolled sideways is what it draws of the same at its start, a box
    /// that cuts what it holds and a fixed one among it. (The clips around the page stayed where they were as the page moved: a
    /// box brought in from the right was cut to nothing.)
    #[test]
    fn a_page_scrolled_sideways_draws_what_it_shows() {
        let cut = |at: f32, top: f32, more: &str, outer: &str, inner: &str| {
            format!("<div style='{more}; left: {at}px; top: {top}px; width: 100px; height: 20px; overflow: hidden; background: {outer}'><p style='margin: 0; width: 300px; height: 10px; background: {inner}'></p></div>")
        };
        for framed in [false, true] {
            let drawn = |across: f32| {
                let boxes = cut(20.0 + across, 5.0, "position: absolute", "#112233", "#445566") + &cut(60.0, 30.0, "position: fixed", "#778899", "#aabbcc");
                let page = format!("<body style='margin: 0; width: 900px; height: 40px'>{boxes}");
                let body = if framed { format!("<iframe srcdoc=\"{page}\" style='left: 10px; top: 10px; width: 220px; height: 60px'></iframe>") } else { boxes };
                let mut opened = opened(&format!("across-{framed}-{across}"), &body);
                frame(&mut opened.view);
                let scrolled = |view: &mut View| {
                    view.set_scroll_x(across);
                    assert_eq!(view.scroll_x(), across);
                };
                match opened.view.iframes.values_mut().next() {
                    Some(f) => scrolled(f.view.as_mut().unwrap()),
                    None => scrolled(&mut opened.view),
                }
                let mut list = DrawList::new();
                opened.view.frame(&mut crate::test_host::FakeHost, &mut list, Rect::new(0.0, 0.0, 400.0, 300.0), 1.0).unwrap();
                let shows = |i: &crate::draw::Item| usize::try_from(i.clip).map_or(i.rect, |at| i.rect.intersect(&list.clips[at]));
                list.items.iter().filter(|i| [0x112233FF, 0x445566FF, 0x778899FF, 0xAABBCCFF].contains(&i.rgba)).map(|i| format!("{:08x} {:?}", i.rgba, shows(i))).collect::<Vec<_>>()
            };
            let here = drawn(0.0);
            assert_eq!(here.len(), 4, "{here:#?}");
            let at = if framed { "Rect { x: 30.0, y: 15.0, w: 100.0, h: 10.0 }" } else { "Rect { x: 20.0, y: 5.0, w: 100.0, h: 10.0 }" };
            assert!(here[1].ends_with(at), "{here:#?}");
            assert_eq!(drawn(400.0), here);
        }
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
