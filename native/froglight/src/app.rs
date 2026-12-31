//! FrogLight's window for a site shown as an installed app (`--app`, `lilyframe_host::open_app`): the window's title
//! from the page's (else the manifest's name), and with a Window Controls Overlay the window undecorated, its title
//! bar regions given to the engine each time they change (the page's `app-region` boxes, the buttons drawn over the
//! page) so the system drags, maximises, snaps and opens its menu there, and the buttons' hover, pressed, maximised and
//! focus states read back for drawing them.
//!
//! On macOS the system hit-tests nothing the page draws: the window keeps the system's own buttons (AppKit's, put in
//! the page's title bar: `window_install_system_buttons`) and its rounded corners, and FrogLight hands a press on the
//! page's title bar (`drags_at`) to the window server as a drag, or zooms or minimises the window on a double click as
//! the user's settings say (main.rs).
//!
//! An Electron window without the system's title bar (electron.rs's `TitleBar`) is such a window too: its buttons where
//! its options put them (or none), its page seeing the overlay only when they ask for one, its title its main
//! process's.

use crate::engine::{c, Engine};
use lilyframe_host::app_window::{AppWindow, TitleRegion};
use lilyframe_host::view::View;

#[derive(Default)]
pub struct AppChrome {
    /// The window's title is its main process's (an Electron window's: `setTitle`, and the page's through its
    /// `page-title-updated`), not set here from the page's.
    pub title_from_main: bool,
    title: Option<String>,
    undecorated: bool,
    /// The window is its page's whole, and its page was told that it is heard.
    borderless: bool,
    /// The regions last given to the engine, in client pixels (x, y, width, height each), and their kinds.
    rects: Vec<f32>,
    kinds: Vec<i32>,
    /// Whether the system hit-tests them (else the engine has no such export, or not on this platform).
    pub system_hit_test: bool,
    /// How many times the engine said it does not, while the window's frame may still be on its way out.
    refusals: u8,
    /// macOS: the page's title bar regions as last laid out (CSS pixels), for FrogLight's own drag (`drags_at`); the
    /// height of the bar the system's buttons were centred in (points), once they are; and whether a frame went by
    /// since the window was undecorated (the change is applied at the next event pump).
    regions: Vec<TitleRegion>,
    buttons_bar: Option<f32>,
    pumped: bool,
    /// macOS: the page's title bar is the window's (the system's buttons in it, or none wanted): it drags the window.
    placed: bool,
}

/// What FrogLight does with the engine's answer to the page's title bar regions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The system hit-tests them: the overlay stays.
    Hit,
    /// Not yet: asked again at the next frame (an engine that answers only once the window's frame is out).
    AskAgain,
    /// Not after three more frames: the window takes its frame back and the overlay goes.
    GiveUp,
}

/// The title an app's window takes from its page: the document's (its `<title>` as the page opens, then what its
/// scripts set), else its manifest's name. None when neither says anything: the window keeps the title it has.
pub fn page_title(document_title: Option<&str>, manifest_name: Option<&str>) -> Option<String> {
    document_title.filter(|t| !t.trim().is_empty()).or(manifest_name).map(str::to_owned)
}

/// The title a window of FrogLight's own is made with, so that it never shows another before its page's: an app's
/// with a manifest (`app`), the one its page gives it at every frame (`page_title`, known once the page is opened);
/// else the name the app was started as (`--app-name`); else FrogLight's, with the folder or the bundle `shown`.
pub fn opening_title(app: Option<&AppWindow>, document_title: Option<&str>, app_name: Option<&str>, shown: &str) -> String {
    app.and_then(|a| page_title(document_title, a.manifest.name.as_deref()))
        .or_else(|| app_name.map(str::to_owned))
        .unwrap_or_else(|| format!("FrogLight — {shown}"))
}

/// Per-window opt-in. The launcher can select a material before creating the
/// framebuffer. Linux composites the alpha channel using its desktop settings.
pub fn window_effect() -> Option<&'static str> {
    if !cfg!(any(target_os = "macos", target_os = "linux")) {
        return None;
    }
    match std::env::var("FROG_WINDOW_EFFECT").as_deref() {
        Ok("regular") => Some("regular"),
        Ok("clear") => Some("clear"),
        Ok("sidebar") => Some("sidebar"),
        Ok("transparent") => Some("transparent"),
        _ => None,
    }
}

/// Check the actual surface. Older engines and desktops without a compositor
/// retain an opaque clear instead of showing an uninitialized background.
pub fn install_effect(e: &Engine, window: i32) -> bool {
    let Some(style) = window_effect() else { return false };
    if e.optional.window_set_transparency_hint.is_none() {
        return false;
    }
    // SAFETY: the window and its GLFW handle are live on this UI thread.
    let glfw = unsafe { (e.window_get_glfw_handle)(window) };
    if glfw.is_null() {
        return false;
    }
    #[cfg(target_os = "macos")]
    {
        crate::window_motion::mac::install_glass(glfw, style)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = style;
        const GLFW_TRANSPARENT_FRAMEBUFFER: i32 = 0x0002_000A;
        e.optional.glfw_get_window_attrib.is_some_and(|get| unsafe { get(glfw, GLFW_TRANSPARENT_FRAMEBUFFER) != 0 })
    }
}

impl AppChrome {
    /// A window made with this title (`opening_title`): it is set again only when the page's becomes another.
    pub fn opened_with(title: &str) -> AppChrome {
        AppChrome { title: Some(title.to_owned()), ..AppChrome::default() }
    }

    /// The engine's answer (`window_set_title_regions`), taken: yes, or "not yet" for three more frames (window_set_decorated
    /// is applied at the next event pump; the engine of lf-window-controls 40331df on answers for the queued change, an
    /// older one only once applied), then no.
    pub fn answered(&mut self, hit_test: bool) -> Answer {
        self.system_hit_test = hit_test;
        if hit_test {
            // The count starts again: a window keeps its overlay for hours and its regions change at every resize, so
            // refusals spread over a session (a start's, then one now and then) are not an engine that never hit-tests.
            self.refusals = 0;
            Answer::Hit
        } else if self.refusals < 3 {
            self.refusals += 1;
            Answer::AskAgain
        } else {
            Answer::GiveUp
        }
    }

    /// What the engine's answer does to the window and its page: None while the overlay stays, else whether the page is
    /// to hear of it now (what `sync` returns). Not yet: no, the regions are given again at the next frame. Given up: the
    /// window takes its frame back (`decorate`) and the overlay goes, which the page hears through the window's state
    /// its scripts are told (`Scripts::window_changed`): navigator.windowControlsOverlay.visible false, geometrychange,
    /// display-mode standalone.
    pub fn take_answer(&mut self, hit_test: bool, app: &mut AppWindow, decorate: impl FnOnce()) -> Option<bool> {
        match self.answered(hit_test) {
            Answer::Hit => None,
            Answer::AskAgain => {
                (self.rects, self.kinds) = (Vec::new(), Vec::new());
                Some(false)
            }
            Answer::GiveUp => {
                eprintln!("froglight: the engine does not hit-test the page's title bar; the window keeps the system's");
                decorate();
                app.controls = None;
                Some(true)
            }
        }
    }

    /// What a borderless window's page asked of it since the last frame, done. True: that it closes.
    pub fn does_what_is_asked(&self, e: &Engine, window: i32) -> bool {
        use lilyframe_host::app_window::{CLOSE, MINIMIZE, asked};
        let Some(kind) = asked() else { return false };
        let large = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let does = match kind {
            CLOSE => return true,
            MINIMIZE => e.optional.window_iconify,
            _ if large => e.optional.window_restore,
            _ => e.optional.window_maximize,
        };
        if let Some(does) = does {
            unsafe { does(window) };
        }
        false
    }

    /// Before each frame: what the window says to the page's title bar, and what the page's title bar says to the window.
    /// `scale` turns the page's CSS pixels into the window's client pixels. Returns true when the page is to hear of the
    /// window's state (`Scripts::window_changed`). (The screen the window is on is every window's, not an app's alone:
    /// screen.rs.)
    pub fn sync(&mut self, e: &Engine, window: i32, view: &mut View, scale: f32) -> bool {
        let Some(app) = view.app_window.as_ref() else { return false };
        let title = page_title(view.document_title.as_deref(), app.manifest.name.as_deref());
        if !self.title_from_main && title.is_some() && title != self.title {
            if let Some(t) = &title {
                unsafe { (e.window_set_title)(window, c(t).as_ptr()) };
            }
            self.title = title;
        }
        if app.controls.is_none() {
            return false;
        }
        if !self.undecorated {
            self.undecorated = true;
            if let Some(undecorate) = e.optional.window_set_decorated {
                unsafe { undecorate(window, 0) };
            }
        }
        if app.borderless() && !self.borderless {
            self.borderless = true;
            lilyframe_host::app_window::hears_its_page(true);
        }
        let regions = app.title_regions(view);
        if cfg!(target_os = "macos") {
            return self.sync_macos(e, window, view, regions);
        }
        let first = self.rects.is_empty() && self.kinds.is_empty();
        let mut rects = Vec::with_capacity(regions.len() * 4);
        for r in &regions {
            rects.extend([r.rect.x * scale, r.rect.y * scale, r.rect.w * scale, r.rect.h * scale]);
        }
        let kinds: Vec<i32> = regions.iter().map(|r| r.kind as i32).collect();
        if (first || rects != self.rects || kinds != self.kinds)
            && let Some(set) = e.optional.window_set_title_regions
        {
            let hit_test = unsafe { set(window, rects.as_ptr(), kinds.as_ptr(), kinds.len() as i32) } != 0;
            (self.rects, self.kinds) = (rects, kinds);
            let decorated = e.optional.window_set_decorated;
            let decorate = || {
                if let Some(decorate) = decorated {
                    unsafe { decorate(window, 1) };
                }
            };
            if let Some(app) = view.app_window.as_mut()
                && let Some(told) = self.take_answer(hit_test, app, decorate)
            {
                return told;
            }
        }
        let state = e.optional.window_title_button_state.map_or(0, |f| unsafe { f(window) });
        let maximized = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let active = unsafe { (e.window_is_focused)(window) } != 0;
        if let Some(app) = view.app_window.as_mut() {
            (app.hovered, app.pressed) = ((state & 0xF) as u8, ((state >> 4) & 0xF) as u8);
            (app.maximized, app.active) = (maximized, active);
        }
        false
    }

    /// Whether the window's buttons' hover or pressed state, or its maximised or focused state, is no longer what the
    /// page's title bar last drew. `sync` gives them to the page on a frame only, and a page at rest has a frame on its
    /// heartbeat only (half a second, 5 s once trimmed): the close button lit up long after the pointer came and stayed
    /// red after it left. Asked before each frame is decided, so that such a change draws one at once. (macOS: the
    /// system draws its own buttons.)
    pub fn buttons_changed(&self, e: &Engine, window: i32, view: &View) -> bool {
        let Some(app) = view.app_window.as_ref() else { return false };
        if app.controls.is_none() || cfg!(target_os = "macos") {
            return false;
        }
        let Some(state) = e.optional.window_title_button_state.map(|f| unsafe { f(window) }) else { return false };
        let maximized = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let active = unsafe { (e.window_is_focused)(window) } != 0;
        Self::differs(app, state, maximized, active)
    }

    /// Whether the window's state (`window_title_button_state`'s: hovered in its low four bits, pressed in the next
    /// four) differs from what the page's title bar has.
    fn differs(app: &AppWindow, state: i32, maximized: bool, active: bool) -> bool {
        (app.hovered, app.pressed, app.maximized, app.active) != ((state & 0xF) as u8, ((state >> 4) & 0xF) as u8, maximized, active)
    }

    /// macOS, each frame of an overlay: the system's own buttons centred in their bar (the app's when it says one, an
    /// Electron window's; else the page's tallest drag region from the window's top, else the overlay's height), placed
    /// again when that bar changes, taken out when the app wants none, and the window's corners rounded as the system
    /// rounds them. An engine that places no buttons (a window it did not undecorate) is asked again for three frames,
    /// then the window takes its frame back and the overlay goes (as `take_answer`). Returns true when the page is to
    /// hear of that.
    fn sync_macos(&mut self, e: &Engine, window: i32, view: &mut View, regions: Vec<TitleRegion>) -> bool {
        let Some(app) = view.app_window.as_ref() else { return false };
        let Some(height) = app.controls.map(|c| c.height) else { return false };
        let drawn = regions.iter().filter(|r| r.kind == 1 && r.rect.y <= 1.0).map(|r| r.rect.y + r.rect.h).fold(0.0f32, f32::max);
        let wanted = Self::buttons_wanted(app.options, drawn, height, view.zoom());
        self.regions = regions;
        if (!self.placed || self.buttons_bar != wanted) && std::mem::replace(&mut self.pumped, true) {
            let round = |chrome: &mut AppChrome| {
                if !chrome.placed
                    && let (Some(set), Some(default)) = (e.optional.window_set_corner_radius, e.optional.window_default_corner_radius)
                {
                    let radius = unsafe { default(window) };
                    if radius > 0.0 {
                        unsafe { set(window, radius) };
                    }
                }
                chrome.placed = true;
                // Custom corners can mark the CAMetalLayer opaque again.
                if window_effect().is_some() {
                    install_effect(e, window);
                }
            };
            let Some(bar) = wanted else {
                // (None wanted: ours taken out, if they were in.)
                if self.buttons_bar.take().is_some()
                    && let Some(install) = e.optional.window_install_system_buttons
                {
                    unsafe { install(window, 0, 0.0) };
                }
                round(self);
                return false;
            };
            let placed = e.optional.window_install_system_buttons.map_or(0, |install| unsafe { install(window, 1, bar) });
            if placed == 3 {
                eprintln!("froglight: the system's window buttons in the page's title bar ({bar} points)");
                round(self);
                self.buttons_bar = Some(bar);
            } else if !self.placed {
                let decorated = e.optional.window_set_decorated;
                let decorate = || {
                    if let Some(decorate) = decorated {
                        unsafe { decorate(window, 1) };
                    }
                };
                if let Some(app) = view.app_window.as_mut()
                    && let Some(told) = self.take_answer(false, app, decorate)
                {
                    if told {
                        self.regions.clear();
                    }
                    return told;
                }
            }
        }
        let maximized = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let active = unsafe { (e.window_is_focused)(window) } != 0;
        if let Some(app) = view.app_window.as_mut() {
            (app.maximized, app.active) = (maximized, active);
        }
        false
    }

    /// macOS: the bar (points) the system's buttons are to be centred in, or None for no buttons: an app's own options
    /// first (its buttons hidden, or their bar, which is points already), else the page's tallest drag region `drawn`
    /// from the window's top, else the overlay's `height` (both CSS pixels, at the page's `zoom`).
    fn buttons_wanted(options: Option<lilyframe_host::app_window::TitleBarOptions>, drawn: f32, height: f32, zoom: f32) -> Option<f32> {
        match options {
            Some(o) if !o.system_buttons => None,
            Some(lilyframe_host::app_window::TitleBarOptions { buttons_bar: Some(points), .. }) => Some(points.round()),
            _ => Some(((if drawn > 0.0 { drawn } else { height }) * zoom).round()),
        }
    }

    /// macOS: whether a press at this point of the page (CSS pixels) is on its title bar, the window's to drag: the last
    /// of the page's regions there (a later one over an earlier, Chromium's draggable regions) is a drag one, once the
    /// page's title bar is the window's (the system's buttons in it, or none wanted). The regions are the page's as it is
    /// laid out now: those of `sync` are the layout before the last frame's, and a page at rest has its next frame on its
    /// heartbeat only (half a second, 5 s once trimmed), so that a press on a tab just added moved the window.
    pub fn drags_at(&mut self, view: &View, x: f32, y: f32) -> bool {
        if !self.placed {
            return false;
        }
        if let Some(app) = view.app_window.as_ref() {
            self.regions = app.title_regions(view);
        }
        self.drags(x, y)
    }

    /// Whether the last of the regions known at this point is a drag one.
    fn drags(&self, x: f32, y: f32) -> bool {
        self.placed
            && self
                .regions
                .iter()
                .rev()
                .find(|r| x >= r.rect.x && y >= r.rect.y && x < r.rect.x + r.rect.w && y < r.rect.y + r.rect.h)
                .is_some_and(|r| r.kind == 1)
    }
}

#[cfg(test)]
mod tests {
    use super::{AppChrome, Answer};

    /// The window is made with the title its page gives it a frame later (its `<title>`, else its manifest's name),
    /// so that it never shows FrogLight's own first; without a manifest it keeps the name it was started as.
    #[test]
    fn a_window_is_made_with_the_title_its_page_gives_it() {
        use super::{opening_title, page_title};
        use lilyframe_host::app_window::{AppManifest, AppWindow};
        let named = AppWindow::new(AppManifest { name: Some("Scalpel".into()), ..Default::default() });
        let unnamed = AppWindow::new(AppManifest::default());
        // An app with a manifest: its page's title, else its manifest's name, whatever name it was started as.
        assert_eq!(opening_title(Some(&named), Some("Scalpel: processes"), Some("started as"), "dist"), "Scalpel: processes");
        assert_eq!(opening_title(Some(&named), None, Some("started as"), "dist"), "Scalpel");
        assert_eq!(opening_title(Some(&named), Some("  "), None, "dist"), "Scalpel", "a blank title says nothing");
        // A manifest without a name and a page without a title: the name it was started as, else FrogLight's.
        assert_eq!(opening_title(Some(&unnamed), None, Some("started as"), "dist"), "started as");
        assert_eq!(opening_title(Some(&unnamed), None, None, "dist"), "FrogLight — dist");
        // No manifest (pond's Tadpole: `--app --app-name`, a page titled "tadpole"): the name it was started as.
        assert_eq!(opening_title(None, Some("tadpole"), Some("Tadpole"), "dist"), "Tadpole");
        assert_eq!(opening_title(None, Some("a page"), None, "site"), "FrogLight — site");
        // What `sync` sets at each frame is the same title: the window opened with it is not titled again.
        let chrome = AppChrome::opened_with("Scalpel");
        assert_eq!(chrome.title, page_title(None, Some("Scalpel")));
        assert_eq!(page_title(Some(""), None), None);
    }

    /// The engine's "no" is taken as "not yet" for three frames, then as "no" (the audit's N5): an engine answering only
    /// once the window's frame is out keeps the overlay; one that never hit-tests gives the window its frame back.
    #[test]
    fn the_engines_no_is_asked_again_three_times_then_taken() {
        let mut chrome = AppChrome::default();
        assert_eq!([chrome.answered(false), chrome.answered(true)], [Answer::AskAgain, Answer::Hit]);
        assert!(chrome.system_hit_test);
        let mut never = AppChrome::default();
        let answers: Vec<Answer> = (0..4).map(|_| never.answered(false)).collect();
        assert_eq!(answers, [Answer::AskAgain, Answer::AskAgain, Answer::AskAgain, Answer::GiveUp]);
        assert!(!never.system_hit_test);
        let mut at_once = AppChrome::default();
        assert_eq!(at_once.answered(true), Answer::Hit);
        // Three refusals at the start and three later, each run ended by a yes: never given up (a Windows window that
        // went back to the system's frame after a few resizes, 2026-12-01).
        let mut now_and_then = AppChrome::default();
        for _ in 0..3 {
            let run: Vec<Answer> = [false, false, false, true].into_iter().map(|h| now_and_then.answered(h)).collect();
            assert_eq!(run, [Answer::AskAgain, Answer::AskAgain, Answer::AskAgain, Answer::Hit]);
        }
    }

    /// macOS: a press is the window's where the page's last region under it is a drag one (a no-drag region over a drag
    /// one keeps it for the page), and nowhere before the system's buttons are in the bar.
    #[test]
    fn a_press_drags_the_window_on_the_pages_title_bar_only() {
        use lilyframe_host::app_window::TitleRegion;
        use lilyframe_host::draw::Rect;
        let region = |x, y, w, h, kind| TitleRegion { rect: Rect { x, y, w, h }, kind };
        let mut chrome = AppChrome {
            regions: vec![region(0.0, 0.0, 800.0, 35.0, 1), region(300.0, 5.0, 200.0, 25.0, 0)],
            ..AppChrome::default()
        };
        assert!(!chrome.drags(100.0, 10.0), "not before the system's buttons are in the bar");
        (chrome.buttons_bar, chrome.placed) = (Some(35.0), true);
        assert!(chrome.drags(100.0, 10.0));
        assert!(!chrome.drags(400.0, 10.0), "the search box over the bar is the page's");
        assert!(!chrome.drags(100.0, 40.0), "below the bar");
        assert!(chrome.drags(799.0, 34.0) && !chrome.drags(800.0, 34.0));
    }

    /// macOS: the buttons' bar: an Electron window's own (in points, whatever the page's zoom), none when it hides them,
    /// else the page's tallest drag region (the overlay's height without one), at the page's zoom.
    #[test]
    fn the_buttons_bar_is_the_apps_else_the_pages() {
        use lilyframe_host::app_window::TitleBarOptions;
        let shown = |bar| Some(TitleBarOptions { system_buttons: true, buttons_bar: bar, ..TitleBarOptions::default() });
        assert_eq!(AppChrome::buttons_wanted(shown(Some(34.0)), 35.0, 28.0, 1.5), Some(34.0));
        assert_eq!(AppChrome::buttons_wanted(Some(TitleBarOptions { system_buttons: false, buttons_bar: Some(34.0), ..TitleBarOptions::default() }), 35.0, 28.0, 1.0), None);
        assert_eq!(AppChrome::buttons_wanted(shown(None), 35.0, 28.0, 1.5), Some(53.0));
        assert_eq!(AppChrome::buttons_wanted(None, 35.0, 28.0, 1.0), Some(35.0));
        assert_eq!(AppChrome::buttons_wanted(None, 0.0, 28.0, 1.0), Some(28.0));
        // A window with no buttons drags by its page's title bar as well, once it is the window's.
        let chrome = AppChrome { regions: vec![lilyframe_host::app_window::TitleRegion { rect: lilyframe_host::draw::Rect { x: 0.0, y: 0.0, w: 800.0, h: 35.0 }, kind: 1 }], placed: true, ..AppChrome::default() };
        assert!(chrome.buttons_bar.is_none() && chrome.drags(10.0, 10.0));
    }

    /// Given up, the window takes its frame back and the page is told its overlay is gone (the audit's mutant F2: the
    /// page not told); not yet, it is told nothing and the regions go again.
    #[test]
    fn the_page_is_told_when_the_overlay_is_given_up() {
        use lilyframe_host::app_window::{AppManifest, AppWindow, Controls};
        let manifest = AppManifest { display_override: vec!["window-controls-overlay".into()], ..AppManifest::default() };
        let mut app = AppWindow::new(manifest);
        assert_eq!(app.controls, Some(Controls::platform()));
        let mut chrome = AppChrome { rects: vec![0.0, 0.0, 10.0, 10.0], kinds: vec![1], ..AppChrome::default() };
        let mut decorated = 0;
        for _ in 0..3 {
            assert_eq!(chrome.take_answer(false, &mut app, || decorated += 1), Some(false));
            assert!(chrome.rects.is_empty() && chrome.kinds.is_empty(), "given again at the next frame");
        }
        assert_eq!((decorated, app.display_mode()), (0, "window-controls-overlay"));
        assert_eq!(chrome.take_answer(false, &mut app, || decorated += 1), Some(true));
        assert_eq!(decorated, 1);
        assert_eq!(app.controls, None);
        assert_eq!(app.window_json(800.0), "{\"displayMode\":\"standalone\",\"wco\":{\"visible\":false}}");
        // An engine that hit-tests at once: the overlay stays, nothing told.
        let mut app = AppWindow::new(AppManifest { display_override: vec!["window-controls-overlay".into()], ..AppManifest::default() });
        assert_eq!(AppChrome::default().take_answer(true, &mut app, || unreachable!()), None);
        assert!(app.controls.is_some());
    }
    /// The close button hovered, then left: each a change that draws a frame at once (the hover came late and the red
    /// stayed after the pointer left while the page rested between heartbeats).
    #[test]
    fn a_button_hovered_or_left_is_a_change() {
        use lilyframe_host::app_window::{AppManifest, AppWindow};
        let mut app = AppWindow::new(AppManifest { display_override: vec!["window-controls-overlay".into()], ..AppManifest::default() });
        (app.maximized, app.active) = (false, true);
        assert!(!AppChrome::differs(&app, 0, false, true), "nothing changed");
        assert!(AppChrome::differs(&app, 4, false, true), "close hovered");
        app.hovered = 4;
        assert!(!AppChrome::differs(&app, 4, false, true));
        assert!(AppChrome::differs(&app, 0, false, true), "left");
        assert!(AppChrome::differs(&app, 4 | (4 << 4), false, true), "pressed");
        assert!(AppChrome::differs(&app, 4, true, true), "maximised");
        assert!(AppChrome::differs(&app, 4, false, false), "focus lost");
    }
}
