//! The device a page is shown on, as the host says it once it knows (FrogLight on a phone at its start, a desktop window
//! by default): the platform, the form factor, whether the pointer is a finger, and the system bars' insets when the page
//! lays out under them. A page adapts to it from the same site folder (docs/mobile.md):
//! - media queries: `pointer` / `any-pointer` answer `coarse` on a touch screen and `fine` otherwise, `hover` /
//!   `any-hover` answer `none` and `hover` (cascade.rs);
//! - `env(safe-area-inset-*)`: the insets (compiler/apply.rs `environment`), 0px unless the page asked to lay out under
//!   the bars (`<meta name="viewport" content="viewport-fit=cover">`), as Chrome on Android;
//! - the root element's `data-platform` (android, ios, windows, macos, linux, web) and `data-form-factor` (mobile,
//!   tablet, desktop), set as the page is parsed unless the page set them itself (lilyframe-host's live.rs): CSS
//!   attribute selectors, JavaScript (`document.documentElement.dataset.platform`) and Froglet logic read them.
//!
//! One per process: a FrogLight process shows one window's pages on one device. The default is the platform the code
//! was built for, a desktop with a mouse on a desktop OS and a phone on Android and iOS.

use std::sync::RwLock;

/// The device pages are shown on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Device {
    /// android, ios, windows, macos, linux or web.
    pub platform: &'static str,
    /// mobile, tablet or desktop.
    pub form_factor: &'static str,
    /// The primary pointer is a finger: `pointer: coarse`, `hover: none`.
    pub touch: bool,
    /// `env(safe-area-inset-top / right / bottom / left)` in CSS px: 0 unless the page lays out under the system's bars.
    pub safe_area: [f64; 4],
    /// Pages get `data-platform` and `data-form-factor` on their root element (`mark_root`). An app's host (FrogLight)
    /// turns it on; off by default, so that test suites and benches comparing pages with a browser see the page's own
    /// attributes alone.
    pub marks_root: bool,
    /// The screen's pixels a CSS pixel covers (2 on a Retina display), the page's zoom apart: what `resolution` and
    /// `-webkit-device-pixel-ratio` answer, and the density an image's srcset and `image-set()` are chosen for.
    pub pixel_ratio: f64,
}

/// The platform names `data-platform` takes.
pub const PLATFORMS: [&str; 6] = ["android", "ios", "windows", "macos", "linux", "web"];
/// The form factors `data-form-factor` takes.
pub const FORM_FACTORS: [&str; 3] = ["mobile", "tablet", "desktop"];

impl Device {
    /// The device the code was built for: its platform, a phone on Android and iOS, a desktop with a mouse elsewhere.
    pub const fn native() -> Device {
        let platform = if cfg!(target_os = "android") {
            "android"
        } else if cfg!(target_os = "ios") {
            "ios"
        } else if cfg!(target_os = "windows") {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_family = "wasm") {
            "web"
        } else {
            "linux"
        };
        let phone = cfg!(any(target_os = "android", target_os = "ios"));
        Device { platform, form_factor: if phone { "mobile" } else { "desktop" }, touch: phone, safe_area: [0.0; 4], marks_root: false, pixel_ratio: 1.0 }
    }

    /// Not a desktop: a phone or a tablet (where a site's desktop layout may be shown scaled down).
    pub fn handheld(&self) -> bool {
        self.form_factor != "desktop"
    }
}

/// The form factor of a screen whose smaller side is `smallest` CSS px (Android's smallest width in dp): a tablet from
/// 600, as Android's own resources (`sw600dp`) and Material's breakpoints take it.
pub fn form_factor_for(smallest: f64) -> &'static str {
    if smallest >= 600.0 { "tablet" } else { "mobile" }
}

/// One of `PLATFORMS`, ignoring case; None for another word.
pub fn platform_named(name: &str) -> Option<&'static str> {
    PLATFORMS.iter().copied().find(|p| p.eq_ignore_ascii_case(name.trim()))
}

/// One of `FORM_FACTORS`, ignoring case (`phone` is `mobile`); None for another word.
pub fn form_factor_named(name: &str) -> Option<&'static str> {
    let name = name.trim();
    if name.eq_ignore_ascii_case("phone") {
        return Some("mobile");
    }
    FORM_FACTORS.iter().copied().find(|f| f.eq_ignore_ascii_case(name))
}

static DEVICE: RwLock<Device> = RwLock::new(Device::native());

// Separate from the viewport state the render thread writes: the UI thread reports a change while the page runs.
#[cfg(target_os = "android")]
pub(crate) static ANDROID_NIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Reports Android's current night mode. An explicit colour scheme still takes precedence in `site::platform_dark`.
#[cfg(target_os = "android")]
pub fn set_android_night(night: bool) {
    ANDROID_NIGHT.store(night, std::sync::atomic::Ordering::Relaxed);
}

/// The device pages are shown on.
pub fn get() -> Device {
    *DEVICE.read().unwrap_or_else(|e| e.into_inner())
}

/// Says the device (the host, as it learns it: before the first page for the platform and form factor; at each frame for
/// the safe area, which a rotation changes).
pub fn set(device: Device) {
    *DEVICE.write().unwrap_or_else(|e| e.into_inner()) = device;
}

/// The largest safe-area inset taken, in CSS px: past a screen's size, far past any system bar. The C ABI refuses a
/// larger one; set here, it is brought down to it.
pub const MAX_INSET: f64 = 10_000.0;

/// Says the safe area's insets alone (top, right, bottom, left, CSS px); whether they changed. A negative or non-finite
/// inset is 0, one past `MAX_INSET` is `MAX_INSET`: env() never gives a page a length it cannot lay out.
pub fn set_safe_area(insets: [f64; 4]) -> bool {
    let insets = insets.map(|v| if v.is_finite() { v.clamp(0.0, MAX_INSET) } else { 0.0 });
    let mut d = DEVICE.write().unwrap_or_else(|e| e.into_inner());
    let changed = d.safe_area != insets;
    d.safe_area = insets;
    changed
}

/// Says the screen's pixels a CSS pixel covers (the host, before its first page and at each frame). One that is no
/// scale of a screen is not taken.
pub fn set_pixel_ratio(ratio: f64) {
    // (A window's framebuffer over its rounded size: 2.0008 is 2.)
    let ratio = (ratio * 100.0).round() / 100.0;
    if ratio.is_finite() && (0.1..=16.0).contains(&ratio) && get().pixel_ratio != ratio {
        DEVICE.write().unwrap_or_else(|e| e.into_inner()).pixel_ratio = ratio;
    }
}

/// While it is held, what this thread measures (a line, a border, a marker) is measured for a page styled for a density of
/// `ratio`: on the pixels of the screen its zoom gives it (`lilyframe_truetype::set_zoom`), then as before.
pub(crate) struct Measured(f64);
impl Measured {
    pub(crate) fn at(ratio: f64) -> Measured {
        Measured(lilyframe_truetype::set_zoom(ratio / get().pixel_ratio))
    }
}
impl Drop for Measured {
    fn drop(&mut self) {
        lilyframe_truetype::set_zoom(self.0);
    }
}

/// Gives a parsed page's root element `data-platform` and `data-form-factor` from the device, when the host asked for
/// them (`Device::marks_root`) and unless the page set them itself (an author's value wins, which also lets a page be
/// tried as another platform's).
pub fn mark_root(dom: &mut crate::html::Dom) {
    mark_root_as(dom, &get());
}

/// `mark_root` for a given device.
pub fn mark_root_as(dom: &mut crate::html::Dom, device: &Device) {
    if !device.marks_root {
        return;
    }
    let Some(document) = dom.nodes.first() else { return };
    let root = document.children.iter().copied().find(|&id| dom.nodes.get(id).is_some_and(|e| !e.is_text() && e.tag.eq_ignore_ascii_case("html")));
    if let Some(element) = root.and_then(|id| dom.nodes.get_mut(id)) {
        element.try_add_attr("data-platform", device.platform.to_string());
        element.try_add_attr("data-form-factor", device.form_factor.to_string());
    }
}

/// What a page's `<meta name="viewport" content="…">` asks (CSS Device Adaptation's viewport meta, as Chrome on Android
/// reads it): the width it lays out at and whether it lays out under the system's bars.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewportMeta {
    /// `width=<n>`: the page's desktop layout `n` CSS px wide, shown scaled to the screen's width; None for
    /// `width=device-width` or no width (laid out at the screen's width).
    pub width: Option<f64>,
    /// `viewport-fit=cover`: laid out under the status and navigation bars and the cutout, `env(safe-area-inset-*)`
    /// telling where they are.
    pub cover: bool,
}

impl ViewportMeta {
    /// The meta's content: `key=value` pairs separated by commas, semicolons or spaces, keys and keywords ignoring case.
    /// A width outside 200 to 10000 px is not taken (Chrome clamps it to 10000; below 200 is no desktop layout).
    pub fn parse(content: &str) -> ViewportMeta {
        let mut meta = ViewportMeta::default();
        for pair in content.split([',', ';']) {
            let Some((key, value)) = pair.split_once('=') else { continue };
            let (key, value) = (key.trim(), value.trim());
            if key.eq_ignore_ascii_case("width") {
                meta.width = if value.eq_ignore_ascii_case("device-width") {
                    None
                } else {
                    value.trim_end_matches("px").parse::<f64>().ok().filter(|w| w.is_finite() && (200.0..=10000.0).contains(w))
                };
            } else if key.eq_ignore_ascii_case("viewport-fit") {
                meta.cover = value.eq_ignore_ascii_case("cover");
            }
        }
        meta
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_viewport_meta_gives_a_desktop_width_or_the_devices_and_cover() {
        assert_eq!(ViewportMeta::parse("width=device-width, initial-scale=1"), ViewportMeta { width: None, cover: false });
        assert_eq!(ViewportMeta::parse("width=1280"), ViewportMeta { width: Some(1280.0), cover: false });
        assert_eq!(ViewportMeta::parse(" WIDTH = 980 ; viewport-fit = Cover "), ViewportMeta { width: Some(980.0), cover: true });
        assert_eq!(ViewportMeta::parse("width=50").width, None);
        assert_eq!(ViewportMeta::parse("width=abc").width, None);
        assert_eq!(ViewportMeta::parse("initial-scale=1").width, None);
    }

    #[test]
    fn the_root_is_marked_when_the_host_asks_and_the_pages_own_values_win() {
        let mut dom = crate::html::parse(r#"<html data-form-factor="tablet"><body>x</body></html>"#, false);
        let phone = Device { platform: "android", form_factor: "mobile", touch: true, safe_area: [0.0; 4], marks_root: false, pixel_ratio: 1.0 };
        mark_root_as(&mut dom, &phone);
        let html = |dom: &crate::html::Dom| dom.nodes.iter().find(|e| e.tag == "html").cloned().unwrap();
        assert_eq!(html(&dom).attr("data-platform"), None);
        mark_root_as(&mut dom, &Device { marks_root: true, ..phone });
        assert_eq!(html(&dom).attr("data-platform"), Some("android"));
        assert_eq!(html(&dom).attr("data-form-factor"), Some("tablet"));
    }

    #[test]
    fn names_and_form_factors() {
        assert_eq!(platform_named(" Android "), Some("android"));
        assert_eq!(platform_named("beos"), None);
        assert_eq!(form_factor_named("phone"), Some("mobile"));
        assert_eq!(form_factor_named("Tablet"), Some("tablet"));
        assert_eq!(form_factor_for(411.0), "mobile");
        assert_eq!(form_factor_for(800.0), "tablet");
    }
}
