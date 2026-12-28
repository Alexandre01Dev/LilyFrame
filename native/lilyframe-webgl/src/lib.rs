//! WebGL 1 and 2 (registry.khronos.org/webgl/specs/latest) for LilyFrame: a page's contexts, behind one call,
//! `Pages::call(&[context, op, ...args])`, with no knowledge of any JavaScript engine or of the DOM (the bridge,
//! lilyframe-jsbridge, converts values and holds the Web IDL surface, its src/webgl.js).
//!
//! - front.rs: everything a page reaches (objects, state, validation, memory, context loss), backend-independent;
//! - graphic/: the executor trait a graphics API implements and the choice of one for the platform; graphic/angle.rs
//!   implements OpenGL ES over ANGLE (including Android's system copy where accessible). Without a working
//!   strict ANGLE context, getContext gives null;
//! - glsl.rs: GLSL ES's checks and its parsed form; formats.rs: texture formats and pixel conversions.
//!
//! A world's contexts live in one `Pages`, freed with it. Arguments arrive as `Arg`s (numbers converted as Web IDL
//! says by the bridge; views as their bytes, read during the call only); answers leave as `Ret`s.

// As std's, but a line to a stream nobody reads any more is dropped: std's stop the program there, and the browser that
// started this one may have ended (its pipe is then closed).
#[cfg(not(test))]
#[allow(unused_macros)]
macro_rules! eprintln {
    ($($arg:tt)*) => {{
        let line = ::std::format!($($arg)*) + "\n";
        let _ = ::std::io::Write::write_all(&mut ::std::io::stderr(), line.as_bytes());
    }};
}

#[cfg(feature = "ffi")]
pub mod ffi;
pub mod formats;
pub mod front;
pub mod glsl;
pub mod graphic;
pub mod shared;

use front::{Budget, Context, Op};
use std::collections::BTreeMap;

pub enum Arg {
    None,
    Num(f64),
    /// A view's (or an ArrayBuffer's) bytes, alive and unmoved during the call; its kind as formats::view_fits says.
    Bytes { ptr: *mut u8, len: usize, kind: u8 },
    Str(String),
}

#[derive(Debug, PartialEq)]
pub enum Ret {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Nums(Vec<f64>),
    List(Vec<Ret>),
}

/// A world's contexts and what they hold together.
pub struct Pages {
    contexts: BTreeMap<u32, Context>,
    next: u32,
    budget: Budget,
    /// Makes an executor for a new or restored context: the platform's (graphic::executor), or a test's.
    make: graphic::Maker,
}

impl Default for Pages {
    fn default() -> Pages {
        Pages::with_executor(graphic::executor)
    }
}

impl Pages {
    /// Contexts made by `make` instead of the platform's executor (tests, another backend).
    pub fn with_executor(make: graphic::Maker) -> Pages {
        Pages { contexts: BTreeMap::new(), next: 1, budget: Budget { used: 0, cap: front::PAGE_MEMORY }, make }
    }
    /// One call: `args[0]` the context (0 for create and ops), `args[1]` the op, its arguments after.
    pub fn call(&mut self, args: &[Arg]) -> Ret {
        if !graphic::take_turn() {
            // Another thread of the process kept the executor (ANGLE: one thread at a time) too long: no context made,
            // nothing done (once in a log).
            static TOLD: std::sync::Once = std::sync::Once::new();
            TOLD.call_once(|| eprintln!("webgl: another thread kept the GPU executor for 5 s: this call did nothing"));
            return Ret::Null;
        }
        let r = call(self, args);
        graphic::end_call();
        r
    }
    /// The page draws nothing for now: what its contexts hold for the frames to come given back (`Executor::rest`), those it
    /// made for nothing lost (`Context::is_a_probe`), and the graphics device let go of when none is left (Windows).
    pub fn rest(&mut self) {
        if self.contexts.is_empty() || !graphic::take_turn() {
            return;
        }
        let trace = std::env::var_os("FROG_TRACE_MEMORY").is_some();
        for c in self.contexts.values_mut().filter(|c| !c.lost && cfg!(windows) && c.is_a_probe()) {
            if trace {
                let (w, h) = c.size();
                eprintln!("memory: a WebGL context of {w} x {h} never seen: lost");
            }
            lose(c, &mut self.budget);
        }
        // (One device draws them all: it is asked once.)
        let mut left = self.count();
        for c in self.contexts.values_mut().filter(|c| !c.lost) {
            left -= 1;
            let given = c.rest(left == 0);
            if trace {
                let (w, h) = c.size();
                eprintln!("memory: a WebGL context of {w} x {h} at rest, its drawing buffer {}", if given { "given back" } else { "kept" });
            }
        }
        if graphic::close_unused() && trace {
            eprintln!("memory: WebGL's graphics device let go of");
        }
        graphic::end_call();
    }
    /// Bytes the world's contexts hold.
    pub fn memory(&self) -> i64 {
        self.budget.used
    }
    /// Contexts not lost.
    pub fn count(&self) -> usize {
        self.contexts.values().filter(|c| !c.lost).count()
    }
}

impl Drop for Pages {
    fn drop(&mut self) {
        if self.contexts.is_empty() {
            return;
        }
        let turn = graphic::take_turn();
        // Each executor made current as it goes (its own Drop releases it). (Without the turn: lost all the same.)
        for c in self.contexts.values_mut() {
            if let Some(e) = c.executor() {
                e.make_current();
            }
            c.lose();
        }
        if turn {
            graphic::release_turn();
        }
    }
}

fn num(a: Option<&Arg>) -> f64 {
    match a {
        Some(Arg::Num(v)) => *v,
        _ => 0.0,
    }
}

fn surface_of(c: &Context) -> graphic::Surface {
    let (width, height) = c.size();
    graphic::Surface { width, height, alpha: c.attrs.alpha, depth: c.attrs.depth, stencil: c.attrs.stencil, antialias: c.attrs.antialias }
}

fn lose(c: &mut Context, budget: &mut Budget) {
    if c.lost {
        return;
    }
    if let Some(e) = c.executor() {
        e.make_current();
    }
    let (w, h) = c.size();
    budget.used -= c.lose() + Context::surface_bytes(w, h, &c.attrs);
}

fn call(p: &mut Pages, args: &[Arg]) -> Ret {
    let make = p.make;
    let id = num(args.first()) as u32;
    let Some(op) = Op::from(num(args.get(1)) as u32) else { return Ret::Null };
    let rest = if args.len() > 2 { &args[2..] } else { &[] };
    match op {
        Op::ops => return Ret::List(front::OP_NAMES.iter().map(|s| Ret::Str((*s).to_string())).collect()),
        Op::create => return create(p, rest),
        _ => {}
    }
    if op == Op::destroy {
        if let Some(mut c) = p.contexts.remove(&id) {
            lose(&mut c, &mut p.budget);
        }
        return Ret::Undefined;
    }
    let budget = &mut p.budget;
    let Some(c) = p.contexts.get_mut(&id) else { return Ret::Null };
    c.used = std::time::Instant::now();
    match op {
        Op::lose => {
            lose(c, budget);
            Ret::Undefined
        }
        Op::restore => {
            if !c.lost {
                return Ret::Bool(false);
            }
            let Some(e) = make(c.version, &surface_of(c)) else { return Ret::Bool(false) };
            c.restore(e);
            budget.used += c.memory();
            Ret::Bool(true)
        }
        // A lost context keeps its canvas's size for when it is restored.
        Op::resize if c.lost => {
            c.resize(num(rest.first()) as i32, num(rest.get(1)) as i32);
            Ret::Null
        }
        _ if c.lost => c.call(op, &front::Args(rest), budget),
        _ => {
            if !c.executor().is_some_and(|e| e.make_current()) {
                // The device went: the context is lost (webgl.js tells the page at its next look).
                lose(c, budget);
                return Ret::Null;
            }
            match op {
                Op::resize => {
                    let before = c.memory();
                    let (w, h) = (num(rest.first()) as i32, num(rest.get(1)) as i32);
                    // What the page may still take bounds the buffer.
                    let (cw, ch) = c.size();
                    let room = (budget.cap - budget.used + Context::surface_bytes(cw, ch, &c.attrs)) / Context::pixel_bytes(&c.attrs);
                    c.max_pixels = room.clamp(1, front::MAX_PIXELS);
                    let ok = c.resize(w, h);
                    budget.used += c.memory() - before;
                    if ok {
                        let (w, h) = c.size();
                        Ret::Nums(vec![w as f64, h as f64])
                    } else {
                        Ret::Null
                    }
                }
                Op::present => match rest.first() {
                    Some(Arg::Bytes { ptr, len, .. }) => {
                        // SAFETY: the view's bytes, alive during the call, nothing else of it read in the call.
                        let out = if *len == 0 { &mut [][..] } else { unsafe { std::slice::from_raw_parts_mut(*ptr, *len) } };
                        // (`out` for the canvas's box alone, no script's to read: a texture may stand for it. 2: a box in the
                        // page.)
                        let shown = num(rest.get(2)) >= 1.0;
                        c.seen |= num(rest.get(2)) >= 2.0;
                        if shown && c.marks_only(out) {
                            // (A number: ask again with room for the pixels.)
                            return c.present_marked(out, num(rest.get(1)).clamp(1.0, 2.0) as u8).map_or(Ret::Num(1.0), Ret::Bool);
                        }
                        Ret::Bool(if shown { c.present_shown(out, num(rest.get(1)).clamp(1.0, 2.0) as u8) } else { c.present(out, num(rest.get(1)).clamp(0.0, 2.0) as u8) })
                    }
                    _ => Ret::Null,
                },
                _ => c.call(op, &front::Args(rest), budget),
            }
        }
    }
}

/// create(width, height, version, alpha, depth, stencil, antialias, premultipliedAlpha, preserveDrawingBuffer):
/// [the context's id, the one lost to make room or 0], or null (no executor here, no memory left).
fn create(p: &mut Pages, a: &[Arg]) -> Ret {
    let n = |i: usize| num(a.get(i));
    let version = if n(2) == 2.0 { 2 } else { 1 };
    let attrs = front::Attrs { alpha: n(3) != 0.0, depth: n(4) != 0.0, stencil: n(5) != 0.0, antialias: n(6) != 0.0, premultiplied: n(7) != 0.0, preserve: n(8) != 0.0 };
    // Past the bound, the oldest context is lost (as browsers do), not the page's new one refused.
    let mut lost = 0;
    if p.count() >= front::PAGE_CONTEXTS
        && let Some(old) = p.contexts.iter().find(|(_, c)| !c.lost).map(|(k, _)| *k)
        && let Some(c) = p.contexts.get_mut(&old)
    {
        lose(c, &mut p.budget);
        lost = old;
    }
    let asked = (n(0).clamp(0.0, i32::MAX as f64) as i32, n(1).clamp(0.0, i32::MAX as f64) as i32);
    let room = (p.budget.cap - p.budget.used) / Context::pixel_bytes(&attrs);
    if room < 1 {
        return Ret::Null;
    }
    let max_pixels = room.min(front::MAX_PIXELS);
    let (w, h) = Context::buffer_size(asked.0, asked.1, front::MAX_SIDE, max_pixels);
    let s = graphic::Surface { width: w, height: h, alpha: attrs.alpha, depth: attrs.depth, stencil: attrs.stencil, antialias: attrs.antialias };
    let Some(e) = (p.make)(version, &s) else { return Ret::Null };
    let c = Context::new(version, attrs, e, asked, max_pixels);
    p.budget.used += c.memory();
    let id = p.next;
    p.next += 1;
    p.contexts.insert(id, c);
    Ret::Nums(vec![id as f64, lost as f64])
}
