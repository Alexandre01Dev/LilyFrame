//! FrogLight's window for a site shown as an installed app (`--app`, `lilyframe_host::open_app`): the window's title
//! from the page's (else the manifest's name), and with a Window Controls Overlay the window undecorated, its title
//! bar regions given to the engine each time they change (the page's `app-region` boxes, the buttons drawn over the
//! page) so the system drags, maximises, snaps and opens its menu there, and the buttons' hover, pressed, maximised and
//! focus states read back for drawing them.

use crate::engine::{c, Engine};
use lilyframe_host::app_window::AppWindow;
use lilyframe_host::view::View;

#[derive(Default)]
pub struct AppChrome {
    title: Option<String>,
    undecorated: bool,
    /// The regions last given to the engine, in client pixels (x, y, width, height each), and their kinds.
    rects: Vec<f32>,
    kinds: Vec<i32>,
    /// Whether the system hit-tests them (else the engine has no such export, or not on this platform).
    pub system_hit_test: bool,
    /// How many times the engine said it does not, while the window's frame may still be on its way out.
    refusals: u8,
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

impl AppChrome {
    /// The engine's answer (`window_set_title_regions`), taken: yes, or "not yet" for three more frames (window_set_decorated
    /// is applied at the next event pump; the engine of lf-window-controls 40331df on answers for the queued change, an
    /// older one only once applied), then no.
    pub fn answered(&mut self, hit_test: bool) -> Answer {
        self.system_hit_test = hit_test;
        if hit_test {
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

    /// Before each frame: what the window says to the page's title bar, and what the page's title bar says to the window.
    /// `scale` turns the page's CSS pixels into the window's client pixels. Returns true when the screen the window is
    /// on changed (the page's scripts are to hear it: `Scripts::window_changed`).
    pub fn sync(&mut self, e: &Engine, window: i32, view: &mut View, scale: f32) -> bool {
        if view.app_window.is_none() {
            return false;
        }
        // The screen the window is on, as an installed app's window sees it (not its own size: VS Code takes a window as
        // high as its screen for a full screen one).
        let mut screen_changed = false;
        if let Some(get) = e.optional.window_get_screen {
            let (mut monitor, mut work) = ([0i32; 4], [0i32; 4]);
            if unsafe { get(window, monitor.as_mut_ptr(), work.as_mut_ptr()) } != 0 && scale > 0.0 {
                let css = |v: i32| (v as f32 / scale).round();
                let screen = Some([css(monitor[2]), css(monitor[3]), css(work[0]), css(work[1]), css(work[2]), css(work[3])]);
                screen_changed = screen != view.screen;
                view.screen = screen;
            }
        }
        let Some(app) = view.app_window.as_ref() else { return screen_changed };
        let title = view.document_title.clone().filter(|t| !t.trim().is_empty()).or_else(|| app.manifest.name.clone());
        if title.is_some() && title != self.title {
            if let Some(t) = &title {
                unsafe { (e.window_set_title)(window, c(t).as_ptr()) };
            }
            self.title = title;
        }
        if app.controls.is_none() {
            return screen_changed;
        }
        if !self.undecorated {
            self.undecorated = true;
            if let Some(undecorate) = e.optional.window_set_decorated {
                unsafe { undecorate(window, 0) };
            }
        }
        let regions = app.title_regions(view);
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
                return told || screen_changed;
            }
        }
        let state = e.optional.window_title_button_state.map_or(0, |f| unsafe { f(window) });
        let maximized = e.optional.window_is_maximized.is_some_and(|f| unsafe { f(window) } != 0);
        let active = unsafe { (e.window_is_focused)(window) } != 0;
        if let Some(app) = view.app_window.as_mut() {
            (app.hovered, app.pressed) = ((state & 0xF) as u8, ((state >> 4) & 0xF) as u8);
            (app.maximized, app.active) = (maximized, active);
        }
        screen_changed
    }
}

#[cfg(test)]
mod tests {
    use super::{AppChrome, Answer};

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
}
