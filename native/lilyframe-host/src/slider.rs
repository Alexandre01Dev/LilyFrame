//! A slider (`input type=range`) under the pointer and the keys. Where a page's scripts run, its DOM moves it, as the
//! default action of its events (`lilyframe-jsbridge/src/dom/js/09-host.js`), and asks here where the pointer is on its
//! track (`View::slider_place`); the view moves the others, by the same numbers (`lilyframe_compiler::slider`).

use lilyframe_compiler::slider::{Move, Slider, text};
use lilyframe_compiler::ui::UiWritingMode;

use crate::input::{Pointer, PointerKind, keys};
use crate::page::Control;
use crate::view::View;

/// Half its thumb, which stays inside its track.
pub(crate) const HALF_THUMB: f64 = 8.0;

/// Where a point is on a slider.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SliderPlace {
    /// Along its track, from where its values start.
    pub along: f64,
    /// Across it, from its middle.
    pub across: f64,
    /// How long its track is.
    pub long: f64,
}

impl SliderPlace {
    /// How far into its range its thumb is with its middle there.
    fn fraction(&self) -> f64 {
        let way = self.long - 2.0 * HALF_THUMB;
        if way > 0.0 { ((self.along - HALF_THUMB) / way).clamp(0.0, 1.0) } else { 0.0 }
    }

    /// Whether the point is on its thumb, `fraction` into its range.
    fn on_thumb(&self, fraction: f64) -> bool {
        let middle = HALF_THUMB + (self.long - 2.0 * HALF_THUMB).max(0.0) * fraction;
        (self.along - middle).abs() <= HALF_THUMB && self.across.abs() <= HALF_THUMB
    }
}

impl View {
    /// Where a point of the view is on the slider `n`, through its transformations and its ancestors'; None for a node
    /// that is no slider, or is not laid out.
    pub(crate) fn slider_place(&self, n: usize, (x, y): (f32, f32)) -> Option<SliderPlace> {
        if self.page.nodes.get(n)?.control != Control::Range {
            return None;
        }
        let (laid, (b, _)) = (self.doc.box_of(n)?, self.doc.read_box(n)?);
        let still = self.fixed.as_ref().is_some_and(|f| f.contains(&n));
        let x = f64::from(x) + if still { 0.0 } else { f64::from(self.scroll_x) };
        let y = f64::from(y) - f64::from(self.shift(Some(n)));
        let (x, y) = self.laid_at(n, (x, y), &self.moved_boxes());
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let from_left = x - laid.x - b.border[0] - b.padding[0];
        let from_top = y - laid.y - b.border[1] - b.padding[1];
        let size = |full: f64, a: usize| (full - b.border[a] - b.padding[a] - b.border[a + 2] - b.padding[a + 2]).max(0.0);
        let (wide, high) = (size(b.width, 0), size(b.height, 1));
        let (vertical, back) = self.page.nodes[n].style.line_axis();
        let (along, long, across, thick) = if vertical { (from_top, high, from_left, wide) } else { (from_left, wide, from_top, high) };
        Some(SliderPlace { along: if back { long - along } else { along }, across: across - thick / 2.0, long })
    }

    /// Its numbers and its value, when it is the view that moves it: not where the page's DOM does, nor a disabled one.
    fn own_slider(&self, n: usize) -> Option<(Slider, f64)> {
        let node = self.page.nodes.get(n)?;
        let g = node.gauge.as_deref().filter(|_| node.control == Control::Range && !node.disabled && !self.dom_slides)?;
        Some((Slider { min: g.min, max: g.max, step: g.low, base: g.high }, g.value))
    }

    /// Its value as the user sets it: drawn at the next frame, and an `input` event for a Froglet page.
    fn slide(&mut self, n: usize, value: f64) {
        if let Some(g) = self.page.nodes[n].gauge.as_deref_mut().filter(|g| g.value != value) {
            (g.value, g.moved) = (value, true);
            self.field_inputs.push((n, text(value)));
        }
    }

    fn slide_to(&mut self, n: usize, local: (f32, f32)) {
        if let Some((slider, _)) = self.own_slider(n)
            && let Some(place) = self.slider_place(n, local)
        {
            self.slide(n, slider.at(place.fraction()));
        }
    }

    /// The pointer on a slider: a press on its track brings its thumb there, and one on its thumb holds it; it then
    /// follows the pointer until the release, which gives a `change` event for a value that is not the one before. (What
    /// a press does to any control, its focus with it, is the pointer's own.)
    pub(crate) fn slider_pointer(&mut self, e: &Pointer, local: (f32, f32), over: Option<usize>) {
        match e.kind {
            PointerKind::Down if e.button == 0 => {
                let Some((n, (_, value))) = over.and_then(|n| Some((n, self.own_slider(n)?))) else { return };
                let fraction = self.page.nodes[n].gauge.as_ref().map_or(0.0, |g| g.fraction());
                self.slider_held = Some((n, value));
                if self.slider_place(n, local).is_some_and(|p| !p.on_thumb(fraction)) {
                    self.slide_to(n, local);
                }
            }
            PointerKind::Move => {
                if let Some((n, _)) = self.slider_held {
                    self.slide_to(n, local);
                }
            }
            PointerKind::Up if e.button == 0 => {
                if let Some((n, before)) = self.slider_held.take()
                    && let Some((_, value)) = self.own_slider(n).filter(|&(_, v)| v != before)
                {
                    self.form_inputs.push((n, text(value)));
                }
            }
            _ => {}
        }
    }

    /// A key on the focused slider; true for one that moves sliders, whether or not it can move this one any further (it
    /// does not scroll the page then either).
    pub(crate) fn slider_key(&mut self, key: i32) -> bool {
        let Some((n, (slider, value))) = self.doc.focused().0.and_then(|n| Some((n, self.own_slider(n)?))) else { return false };
        let style = &self.page.nodes[n].style;
        let Some(by) = moved_by(key, style.line_axis(), style.writing_mode() == UiWritingMode::SidewaysLr.0) else { return false };
        let to = slider.moved(value, by);
        if to != value {
            self.slide(n, to);
            self.form_inputs.push((n, text(to)));
        }
        true
    }
}

/// What a key asks of a slider whose lines go down (`vertical`) or start at the right or the bottom (`back`), as Chromium
/// 152 has it: the arrows along its lines go with its values; across them, up is more, and right too but on lines turned
/// to the left (`sideways-lr`).
fn moved_by(key: i32, (vertical, back): (bool, bool), sideways_lr: bool) -> Option<Move> {
    let more = |more: bool| if more { Move::More } else { Move::Less };
    Some(match key {
        keys::UP => more(!vertical || back),
        keys::DOWN => more(vertical && !back),
        keys::RIGHT => more(if vertical { !sideways_lr } else { !back }),
        keys::LEFT => more(if vertical { sideways_lr } else { back }),
        keys::PAGE_UP => Move::MuchMore,
        keys::PAGE_DOWN => Move::MuchLess,
        keys::HOME => Move::Least,
        keys::END => Move::Most,
        _ => return None,
    })
}
