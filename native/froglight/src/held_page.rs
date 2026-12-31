//! A page host's page drawn in the breaks of its own scripts, moved to where the user has scrolled meanwhile
//! (lilyframe-host's held.rs says why and how).

use std::time::{Duration, Instant};

use lilyframe_host::held::{HeldPicture, Keeper, Scroll};
use lilyframe_host::view::View;

use crate::engine::Engine;
use crate::host::{EngineHost, FontReporter};
use crate::renderer::Renderer;
use crate::tall::Tall;
use crate::view_out::{ViewOut, premultiplied};

/// How much of the window's height the picture has past it the way the scroll goes, and the other way.
const AHEAD: f32 = 1.25;
const BEHIND: f32 = 0.25;

pub struct HeldPage<'a, 'e> {
    pub e: &'e Engine,
    pub window: i32,
    pub host: &'a mut EngineHost<'e>,
    pub renderer: &'a mut Renderer,
    pub out: &'a mut ViewOut,
    /// Where the scroll goes.
    pub scroll: Scroll,
    /// The frame's size in pixels, and how many a unit of the page.
    pub size: (i32, i32),
    pub scale: f32,
    picture: Option<HeldPicture>,
    tried: bool,
    /// The scroll drawn last; how many times one was.
    at: Option<f32>,
    pub drawn: u32,
    /// How long the picture took to make, and when (FROGLIGHT_TRACE_HELD=1).
    pub made: Option<(Duration, Duration)>,
    waited: usize,
    turns: u32,
    started: Instant,
    /// The page's window moves its picture by itself (`tall`): it is drawn again when it has gone far.
    pub tall: Option<&'a mut Tall>,
}

impl<'a, 'e> HeldPage<'a, 'e> {
    /// The page's window moves it: its picture is the last frame's, which is held already, whatever its scripts then do.
    pub fn moved_by_window(&mut self, tall: &'a mut Tall) {
        self.picture = tall.held.take();
        self.tried = self.picture.is_some();
        self.tall = Some(tall);
    }

    pub fn new(e: &'e Engine, window: i32, host: &'a mut EngineHost<'e>, renderer: &'a mut Renderer, out: &'a mut ViewOut, scroll: Scroll, size: (i32, i32), scale: f32) -> Self {
        HeldPage { e, window, host, renderer, out, scroll, size, scale, picture: None, tried: false, at: None, drawn: 0, made: None, waited: 0, turns: 0, started: Instant::now(), tall: None }
    }

    /// What the turn was, for FROGLIGHT_TRACE_HELD=1 (nothing when it was short).
    pub fn trace(&self) {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let took = ms(self.started.elapsed());
        if std::env::var_os("FROGLIGHT_TRACE_HELD").is_some() && (took >= 12.0 || self.made.is_some()) {
            let made = self.made.map_or("no picture asked".to_string(), |(after, took)| {
                format!("picture {} after {:.1} ms, in {:.2} ms", if self.picture.is_some() { "made" } else { "refused" }, ms(after), ms(took))
            });
            eprintln!("held: turn of {took:.0} ms, {made}, {} frames drawn, {} turns, {} inputs waiting, {}", self.drawn, self.turns, self.waited, self.scroll.told());
        }
    }
}

impl Keeper for HeldPage<'_, '_> {
    fn keep(&mut self, view: &mut View) {
        if std::mem::replace(&mut self.tried, true) {
            return;
        }
        let started = Instant::now();
        self.scroll.take(&self.out.input_waiting().into_iter().map(|(input, _)| input).collect::<Vec<_>>());
        let height = view.bounds.h;
        let (above, below) = if self.scroll.goes_down() { (BEHIND, AHEAD) } else { (AHEAD, BEHIND) };
        self.host.font_reporter = FontReporter::Page;
        self.picture = view.hold_picture(self.host, above * height, below * height);
        self.made = Some((started - self.started, started.elapsed()));
    }

    fn turn(&mut self) {
        let Some(picture) = self.picture.as_mut() else { return };
        let (waiting, times): (Vec<_>, Vec<u64>) = self.out.input_waiting().into_iter().unzip();
        self.waited = self.waited.max(waiting.len());
        self.turns += 1;
        self.scroll.take(&waiting);
        picture.move_to(self.scroll.now());
        if self.at.unwrap_or(self.scroll.started_at()) == picture.at() {
            return;
        }
        let (w, h) = self.size;
        if let Some(tall) = self.tall.as_deref_mut() {
            // (Held no further than this: the window goes on with the picture it has.)
            if (picture.at() - self.scroll.now()).abs() * self.scale > 1.0 {
                return;
            }
            // (A sixth of the window at a time: the picture has more than that ahead.)
            if tall.shown_at.is_some_and(|at| (at - picture.at()).abs() * self.scale < h as f32 / 6.0) {
                return;
            }
            let heard = self.scroll.taken().checked_sub(1).and_then(|last| times.get(last)).copied().unwrap_or(self.out.heard());
            let Some(drawn) = tall.draw(picture, self.scroll.goes_down(), self.size, self.scale, self.out.layout.map_or(0xFFFF_FFFF, |l| l.background), heard, true) else { return };
            let Some(fbo) = self.out.begin_held(w, drawn.height) else { return };
            let clear = premultiplied(self.out.layout.map_or(0xFFFF_FFFF, |l| l.background));
            // SAFETY: as below.
            unsafe { (self.e.engine_bind_render_target)(fbo, w, drawn.height) };
            self.renderer.output = Some(fbo).filter(|_| cfg!(target_os = "macos"));
            self.renderer.nothing_below = drawn.nothing_below;
            self.renderer.draw(self.e, &drawn.list, w, drawn.height, self.scale, clear);
            self.renderer.output = None;
            // (No `EngineHost::frame_sent`: it lets go of a canvas's pictures once enough frames went by without them, and this
            // page, held, may show one its scripts have replaced since.)
            self.out.end_moving(h, self.scale, &[], Some(drawn.moves));
            // SAFETY: as below.
            unsafe { (self.e.engine_bind_window_framebuffer)(self.window) };
            self.at = Some(picture.at());
            self.drawn += 1;
            return;
        }
        // (The things of the page given apart have their sheet under it.)
        let tall = h + self.renderer.plan_sheet(&picture.list, w, h, self.scale);
        let Some(fbo) = self.out.begin_held(w, tall) else { return };
        let clear = premultiplied(self.out.layout.map_or(0xFFFF_FFFF, |l| l.background));
        // SAFETY: the engine's context is this thread's (a page's WebGL has contexts of its own API); the surface is
        // `begin_held`'s.
        unsafe { (self.e.engine_bind_render_target)(fbo, w, tall) };
        self.renderer.output = Some(fbo).filter(|_| cfg!(target_os = "macos"));
        self.renderer.sheet_in(fbo);
        self.renderer.draw(self.e, &picture.list, w, h, self.scale, clear);
        self.renderer.output = None;
        self.out.end(h, self.scale, self.renderer.apart());
        // SAFETY: as above.
        unsafe { (self.e.engine_bind_window_framebuffer)(self.window) };
        self.at = Some(picture.at());
        self.drawn += 1;
    }
}
