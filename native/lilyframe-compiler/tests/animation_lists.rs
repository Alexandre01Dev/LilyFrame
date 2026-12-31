//! A long `animation` list costs what its animations do, each the same: the values of its element, copied for each keyframe
//! of each, had the whole list in them, and a list of 4,000 took 9 s to compile where one of 1,000 took 0.6. Held to a
//! count, the allocations a compilation makes, not to a clock.

use lilyframe_compiler::compiler::{CompileOptions, compile};
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

thread_local! {
    static MADE: Cell<usize> = const { Cell::new(0) };
}

struct Counting;

// SAFETY: the system's allocator, each call passed on as it is.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let _ = MADE.try_with(|made| made.set(made.get() + 1));
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        unsafe { System.dealloc(at, layout) }
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

/// The allocations of a page whose element has `n` animations, by the shorthand or by its longhands, and how many it has.
fn made(n: usize, longhands: bool) -> (usize, usize) {
    let list = |one: &str| vec![one; n].join(", ");
    let css = if longhands {
        format!("animation-name: {}; animation-duration: {}; animation-delay: {}", list("k"), list("1s"), list("2s"))
    } else {
        format!("animation: {}", list("k 1s 2s infinite"))
    };
    let html = format!("<!doctype html><style>@keyframes k {{ to {{ width: 9px; opacity: 0 }} }} p {{ {css} }}</style><p>x");
    let before = MADE.get();
    let page = compile(&html, CompileOptions { best_effort: true, viewport_width: 800.0, viewport_height: 600.0, ..CompileOptions::default() });
    let made = MADE.get() - before;
    let run = page.tree.descendants_and_self(page.root.unwrap()).into_iter().filter_map(|e| page.tree[e].motion.as_ref()?.animations.as_ref().map(Vec::len)).max();
    (made, run.unwrap_or(0))
}

#[test]
fn an_animation_costs_the_same_in_a_long_list_as_in_a_short_one() {
    for longhands in [false, true] {
        made(10, longhands);
        let ((none, _), (few, _), (many, run)) = (made(1, longhands), made(100, longhands), made(800, longhands));
        assert_eq!(run, 800, "each of them runs");
        let (each_of_few, each_of_many) = ((few - none) / 99, (many - none) / 799);
        assert!(each_of_many <= each_of_few * 5 / 4 + 1, "longhands {longhands}: {each_of_few} allocations for one of 100, {each_of_many} for one of 800");
    }
}
