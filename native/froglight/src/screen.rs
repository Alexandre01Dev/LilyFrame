//! The screen a FrogLight window is on, as its pages see it: `screen.width`, `height`, `availLeft`, `availTop`,
//! `availWidth` and `availHeight`. Every window's, as a browser tells every page the screen its window is on: an
//! installed app's (`--app`) or not, shown or hidden (a capture shows what the window would show on this machine), the
//! window's page and its views' pages. The viewport stands for it only when the engine cannot say (an engine without
//! `window_get_screen`, a system with no monitor): the JS bridge's `screen` then answers the viewport's size.
//!
//! The engine gives the monitor and its work area in the unit of the window's own size (`window_get_size`): GLFW's
//! screen coordinates, points on macOS, desktop pixels on Windows. They become CSS pixels as the window's size does:
//! times the window's pixels per unit (the framebuffer's size over the window's: 2 on a Retina display, 1 on Windows),
//! over the page's pixel scale (that times its zoom). So the page's screen and its viewport share their unit, and
//! `innerHeight === screen.height` holds only for a window as high as its screen, which VS Code takes for a full screen
//! one (`detectFullscreen`). Over the pixel scale alone, as FrogLight did, a Retina display was halved: 756 by 491 for
//! 1512 by 982 points. On Windows, one pixel a unit, both are the same.

use crate::engine::Engine;
use lilyframe_host::view::View;

/// The monitor's rectangle and its work area's (without the menu bar, the Dock or the taskbar): x, y, width, height,
/// in the unit of the window's size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Screen {
    pub monitor: [i32; 4],
    pub work: [i32; 4],
}

impl Screen {
    /// The screen window `window` is on, as the engine says it (Windows: the window's monitor; elsewhere GLFW's primary
    /// one); None when it cannot say.
    pub fn of(e: &Engine, window: i32) -> Option<Screen> {
        let get = e.optional.window_get_screen?;
        let (mut monitor, mut work) = ([0i32; 4], [0i32; 4]);
        // SAFETY: the engine is loaded; each array holds the four values the export writes.
        let said = unsafe { get(window, monitor.as_mut_ptr(), work.as_mut_ptr()) } != 0;
        (said && monitor[2] > 0 && monitor[3] > 0).then_some(Screen { monitor, work })
    }

    /// As a page's `screen` (`View::screen`): its width and height, then its work area's left, top, width and height
    /// (the monitor's whole when the engine gave no work area), in CSS pixels of a page drawn at `scale` device pixels a
    /// CSS pixel, in a window of `pixels_per_unit` device pixels a unit of its size. Rounded, as a browser's are whole.
    pub fn css(&self, pixels_per_unit: f32, scale: f32) -> [f32; 6] {
        let factor = pixels_per_unit / scale;
        let factor = if factor.is_finite() && factor > 0.0 { factor } else { 1.0 };
        let css = |v: i32| (v as f32 * factor).round();
        let m = self.monitor;
        let w = if self.work[2] > 0 && self.work[3] > 0 { self.work } else { m };
        [css(m[2]), css(m[3]), css(w[0]), css(w[1]), css(w[2]), css(w[3])]
    }
}

/// Gives `view` the screen its window is on (`Screen::css`); true when that changed what the page sees (its scripts
/// are to hear it: `Scripts::window_changed`). A screen the engine could not say leaves the last one.
pub fn give(view: &mut View, screen: Option<Screen>, pixels_per_unit: f32, scale: f32) -> bool {
    let Some(screen) = screen else { return false };
    let css = Some(screen.css(pixels_per_unit, scale));
    let changed = css != view.screen;
    view.screen = css;
    changed
}

#[cfg(test)]
mod tests {
    use super::Screen;

    /// The display the bug was seen on (2026-12-01): a 14-inch MacBook Pro, 3024 by 1964 pixels, 1512 by 982 points;
    /// its work area below the menu bar (38 points) and above the Dock (58).
    const RETINA: Screen = Screen { monitor: [0, 0, 1512, 982], work: [0, 38, 1512, 886] };

    #[test]
    fn a_retina_display_is_its_points_not_half_of_them() {
        // Two pixels a point: the page's scale is 2 at 100 %.
        assert_eq!(RETINA.css(2.0, 2.0), [1512.0, 982.0, 0.0, 38.0, 1512.0, 886.0]);
        // (What FrogLight said before: the points over the pixel scale.)
        assert_ne!(RETINA.css(1.0, 2.0)[0], 1512.0);
        // Not wider than the window's page (1300 by 820 CSS pixels at 100 %): the screen holds the window.
        let s = RETINA.css(2.0, 2.0);
        assert!(s[0] >= 1300.0 && s[5] >= 820.0);
    }

    #[test]
    fn a_zoomed_page_sees_its_screen_in_its_own_css_pixels_as_its_viewport() {
        // At 200 %, the window's 1300 points are 650 CSS pixels, and the screen's 1512 are 756.
        assert_eq!(RETINA.css(2.0, 4.0), [756.0, 491.0, 0.0, 19.0, 756.0, 443.0]);
        // At 125 %: 1512 / 1.25 = 1209.6, rounded.
        assert_eq!(RETINA.css(2.0, 2.5)[0], 1210.0);
    }

    #[test]
    fn windows_desktop_pixels_are_as_before() {
        // A 2560 by 1440 monitor right of a 1920 pixels wide one, its taskbar 48 pixels high: one pixel a unit, so the
        // pixel scale is the page's zoom, and the conversion is what FrogLight did (the pixels over the scale).
        let s = Screen { monitor: [1920, 0, 2560, 1440], work: [1920, 0, 2560, 1392] };
        assert_eq!(s.css(1.0, 1.0), [2560.0, 1440.0, 1920.0, 0.0, 2560.0, 1392.0]);
        let old = |v: i32, scale: f32| (v as f32 / scale).round();
        for zoom in [0.5, 1.0, 1.25, 1.5, 2.0] {
            assert_eq!(s.css(1.0, zoom), [old(2560, zoom), old(1440, zoom), old(1920, zoom), 0.0, old(2560, zoom), old(1392, zoom)]);
        }
    }

    #[test]
    fn a_missing_work_area_is_the_whole_monitor_and_nonsense_scales_change_nothing() {
        let s = Screen { monitor: [0, 0, 1920, 1080], work: [0, 0, 0, 0] };
        assert_eq!(s.css(1.0, 1.0), [1920.0, 1080.0, 0.0, 0.0, 1920.0, 1080.0]);
        for (ppu, scale) in [(0.0, 1.0), (1.0, 0.0), (f32::NAN, 1.0), (1.0, f32::INFINITY), (-2.0, 2.0)] {
            assert_eq!(s.css(ppu, scale)[0], 1920.0, "{ppu} {scale}");
        }
    }
}
