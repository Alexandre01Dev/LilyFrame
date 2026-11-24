//! A trackpad pinch's magnification of a page, as Chromium's pinch-zoom (its visual viewport) and the C# host's
//! `LilyPinch`: the page keeps its layout and is drawn `scale` times larger, the view showing the part of it whose corner
//! is `offset`, in the window's units before magnification (from the view's corner). Arithmetic over the view's size
//! only, so that the view and its tests share it.

/// The most a pinch magnifies (Chromium's desktop maximum page scale).
pub const MAX_SCALE: f32 = 5.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pinch {
    scale: f32,
    offset: (f32, f32),
    raster: f32,
}

impl Default for Pinch {
    fn default() -> Self {
        Self { scale: 1.0, offset: (0.0, 0.0), raster: 1.0 }
    }
}

impl Pinch {
    /// How much the page is magnified, from 1 (not at all) to `MAX_SCALE`.
    pub fn scale(&self) -> f32 {
        self.scale
    }

    /// The corner of the part of the page shown, in the window's units before magnification.
    pub fn offset(&self) -> (f32, f32) {
        self.offset
    }

    pub fn magnified(&self) -> bool {
        self.scale != 1.0
    }

    /// The magnification text and images are made for: `scale` once the fingers lifted, the one before while they move
    /// (stretched meanwhile, as a browser's: a face made at every scale the fingers pass through is rasterized again each
    /// frame, and the C# host's kept 460 MB of them for one long pinch).
    pub fn raster_scale(&self) -> f32 {
        self.raster
    }

    /// The fingers scaled the page by `by` around `at` (in the view, from its corner): the point under them stays under
    /// them, the magnification kept from 1 to `MAX_SCALE` and the part shown within the page. Lifted (`ended`) barely
    /// magnified, the page goes back to as it is.
    pub fn pinch(&mut self, by: f32, at: (f32, f32), size: (f32, f32), ended: bool) {
        let from = self.scale;
        let to = (from * if by > 0.0 && by.is_finite() { by } else { 1.0 }).clamp(1.0, MAX_SCALE);
        let under = (self.offset.0 + at.0 / from, self.offset.1 + at.1 / from);
        self.scale = to;
        self.offset = self.clamp((under.0 - at.0 / to, under.1 - at.1 / to), size);
        if ended && self.scale < 1.01 {
            self.reset();
        } else if ended {
            self.raster = self.scale;
        }
    }

    /// The corner kept so that the part shown stays within the page: from 0 to the size less a magnified view.
    pub fn clamp(&self, offset: (f32, f32), size: (f32, f32)) -> (f32, f32) {
        let room = |s: f32| (s - s / self.scale).max(0.0);
        (offset.0.clamp(0.0, room(size.0)), offset.1.clamp(0.0, room(size.1)))
    }

    /// Kept within a view whose size changed.
    pub fn fit(&mut self, size: (f32, f32)) {
        self.offset = self.clamp(self.offset, size);
    }

    /// A point of the view (from its corner) where it is in the page as laid out, before magnification.
    pub fn unmagnify(&self, at: (f32, f32)) -> (f32, f32) {
        if !self.magnified() {
            return at;
        }
        (self.offset.0 + at.0 / self.scale, self.offset.1 + at.1 / self.scale)
    }

    /// A scroll of `delta` on the screen (the window's units): the part shown moves over the page first, as Chromium's
    /// visual viewport does; what it cannot take (at its edges, or not magnified) is returned in the window's units before
    /// magnification, for the page to scroll.
    pub fn pan(&mut self, delta: (f32, f32), size: (f32, f32)) -> (f32, f32) {
        if !self.magnified() {
            return delta;
        }
        let want = (delta.0 / self.scale, delta.1 / self.scale);
        let to = self.clamp((self.offset.0 + want.0, self.offset.1 + want.1), size);
        let took = (to.0 - self.offset.0, to.1 - self.offset.1);
        self.offset = to;
        (want.0 - took.0, want.1 - took.1)
    }

    /// The page as it is, not magnified.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIZE: (f32, f32) = (1000.0, 800.0);

    fn near(a: (f32, f32), b: (f32, f32)) -> bool {
        (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3
    }

    #[test]
    fn the_point_under_the_fingers_stays_under_them() {
        let mut p = Pinch::default();
        let fingers = (150.0, 320.0);
        let before = p.unmagnify(fingers);
        p.pinch(1.5, fingers, SIZE, false);
        p.pinch(1.6, fingers, SIZE, false);
        assert!((p.scale() - 2.4).abs() < 1e-4);
        assert!(near(before, p.unmagnify(fingers)));
        assert!(near((fingers.0 + 240.0 / 2.4, fingers.1), p.unmagnify((fingers.0 + 240.0, fingers.1))));
    }

    #[test]
    fn magnification_stays_between_one_and_the_maximum() {
        let mut p = Pinch::default();
        p.pinch(0.5, (500.0, 400.0), SIZE, false);
        assert_eq!(p, Pinch::default());
        p.pinch(40.0, (500.0, 400.0), SIZE, false);
        assert_eq!(p.scale(), MAX_SCALE);
        p.pinch(f32::NAN, (500.0, 400.0), SIZE, false);
        p.pinch(0.0, (500.0, 400.0), SIZE, false);
        assert_eq!(p.scale(), MAX_SCALE);
    }

    #[test]
    fn the_part_shown_stays_within_the_page() {
        let mut p = Pinch::default();
        p.pinch(2.0, SIZE, SIZE, false);
        assert_eq!(p.offset(), (500.0, 400.0));
        p.reset();
        p.pinch(2.0, (0.0, 0.0), SIZE, false);
        assert_eq!(p.offset(), (0.0, 0.0));
        p.pinch(1.0, SIZE, SIZE, false);
        p.fit((500.0, 400.0));
        assert!(p.offset().0 <= 250.0 && p.offset().1 <= 200.0);
    }

    #[test]
    fn lifted_barely_magnified_the_page_is_as_it_was() {
        let mut p = Pinch::default();
        p.pinch(1.3, (600.0, 300.0), SIZE, false);
        p.pinch(1.0 / 1.295, (600.0, 300.0), SIZE, true);
        assert_eq!(p, Pinch::default());
        p.pinch(1.5, (600.0, 300.0), SIZE, true);
        assert_eq!(p.scale(), 1.5);
    }

    #[test]
    fn text_is_made_for_the_magnification_once_the_fingers_lift() {
        let mut p = Pinch::default();
        p.pinch(1.5, (600.0, 300.0), SIZE, false);
        p.pinch(1.4, (600.0, 300.0), SIZE, false);
        assert_eq!(p.raster_scale(), 1.0);
        p.pinch(1.0, (600.0, 300.0), SIZE, true);
        assert!((p.raster_scale() - 2.1).abs() < 1e-4);
        // A second gesture keeps it until the fingers lift again.
        p.pinch(1.5, (600.0, 300.0), SIZE, false);
        assert!((p.raster_scale() - 2.1).abs() < 1e-4);
        p.pinch(1.0, (600.0, 300.0), SIZE, true);
        assert!((p.raster_scale() - 3.15).abs() < 1e-3);
        p.reset();
        assert_eq!(p.raster_scale(), 1.0);
    }

    #[test]
    fn not_magnified_the_scroll_is_all_the_pages() {
        let mut p = Pinch::default();
        assert_eq!(p.pan((3.0, -40.0), SIZE), (3.0, -40.0));
        assert_eq!(p.unmagnify((70.0, 80.0)), (70.0, 80.0));
    }

    #[test]
    fn magnified_the_view_moves_first_then_the_page_scrolls() {
        let mut p = Pinch::default();
        p.pinch(2.0, (0.0, 0.0), SIZE, false);
        assert_eq!(p.pan((0.0, 300.0), SIZE), (0.0, 0.0));
        assert_eq!(p.offset(), (0.0, 150.0));
        assert_eq!(p.pan((0.0, 600.0), SIZE), (0.0, 50.0));
        assert_eq!(p.offset(), (0.0, 400.0));
        assert_eq!(p.pan((0.0, -200.0), SIZE), (0.0, 0.0));
        assert_eq!(p.offset(), (0.0, 300.0));
        assert_eq!(p.pan((-20.0, 0.0), SIZE), (-10.0, 0.0));
    }
}
